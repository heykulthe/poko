//! macOS backend: a borderless, clear, floating NSWindow with an image view.
//! No Dock icon (accessory app), visible on every Space, click-through on
//! transparent pixels.

use crate::art::{rgba, Canvas, H, W};
use crate::Ev;
use objc2::rc::{autoreleasepool, Retained};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace,
    NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSImageScaling, NSImageView, NSMenu, NSMenuItem, NSPasteboard,
    NSPasteboardTypeString, NSScreen, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask,
    NSWindowTitleVisibility,
};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

type CFRef = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    fn CGWarpMouseCursorPosition(p: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: u8) -> i32;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFRef, rect: *mut CGRect) -> bool;
    static kCGWindowBounds: CFRef;
    static kCGWindowLayer: CFRef;
    static kCGWindowOwnerPID: CFRef;
    static kCGWindowNumber: CFRef;
    static kCGWindowOwnerName: CFRef;
    static kCGWindowName: CFRef;
    static kCGWindowAlpha: CFRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayGetCount(a: CFRef) -> isize;
    fn CFArrayGetValueAtIndex(a: CFRef, i: isize) -> CFRef;
    fn CFDictionaryGetValue(d: CFRef, k: CFRef) -> CFRef;
    fn CFNumberGetValue(n: CFRef, ty: isize, out: *mut c_void) -> bool;
    fn CFStringGetCString(s: CFRef, buf: *mut u8, size: isize, encoding: u32) -> bool;
    fn CFRelease(p: CFRef);
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Default)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

type HandlerFn = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, handler: HandlerFn, n: u32, list: *const EventTypeSpec, user: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: EventHotKeyID, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn GetEventParameter(ev: *mut c_void, name: u32, ty: u32, out_ty: *mut u32, size: usize, out_size: *mut usize, data: *mut c_void) -> i32;
}

const fn fourcc(s: &[u8; 4]) -> u32 {
    ((s[0] as u32) << 24) | ((s[1] as u32) << 16) | ((s[2] as u32) << 8) | s[3] as u32
}

/// Ctrl+Option hotkeys: (virtual key code, action key).
const HOTKEYS: [(u32, char); 12] = [
    (49, ' '),
    (37, 'l'),
    (4, 'h'),
    (9, 'v'),
    (15, 'r'),
    (35, 'p'),
    (1, 's'),
    (3, 'f'),
    (46, 'm'),
    (17, 't'),
    (11, 'b'),
    (45, 'n'),
];

/// Hotkeys pressed since the last poll (bit i = HOTKEYS[i]).
static HOTKEY_HITS: AtomicU32 = AtomicU32::new(0);

extern "C" fn on_hotkey(_call: *mut c_void, ev: *mut c_void, _user: *mut c_void) -> i32 {
    let mut id = EventHotKeyID::default();
    let ok = unsafe {
        GetEventParameter(
            ev,
            fourcc(b"----"),
            fourcc(b"hkid"),
            std::ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>(),
            std::ptr::null_mut(),
            &mut id as *mut EventHotKeyID as *mut c_void,
        )
    };
    if ok == 0 && id.id < 32 {
        HOTKEY_HITS.fetch_or(1 << id.id, Ordering::SeqCst);
    }
    0
}

fn cf_i64(d: CFRef, key: CFRef) -> Option<i64> {
    unsafe {
        let v = CFDictionaryGetValue(d, key);
        if v.is_null() {
            return None;
        }
        let mut out: i64 = 0;
        CFNumberGetValue(v, 4, &mut out as *mut i64 as *mut c_void).then_some(out)
    }
}

fn cf_f64(d: CFRef, key: CFRef) -> Option<f64> {
    unsafe {
        let v = CFDictionaryGetValue(d, key);
        if v.is_null() {
            return None;
        }
        let mut out: f64 = 0.0;
        CFNumberGetValue(v, 13, &mut out as *mut f64 as *mut c_void).then_some(out)
    }
}

fn cf_string(d: CFRef, key: CFRef) -> String {
    unsafe {
        let v = CFDictionaryGetValue(d, key);
        if v.is_null() {
            return String::new();
        }
        let mut buf = [0u8; 512];
        if !CFStringGetCString(v, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100) {
            return String::new();
        }
        let n = buf.iter().position(|&b| b == 0).unwrap_or(0);
        String::from_utf8_lossy(&buf[..n]).to_string()
    }
}

/// On-screen normal windows of other apps, front to back: (x, y, w, h, id, owner - title).
/// On-screen app windows. Titles cost a few string conversions per window,
/// so they're only read when asked for (window tops only need geometry).
fn window_list_ex(titles: bool) -> Vec<(i32, i32, i32, i32, u32, String)> {
    let mut out = Vec::new();
    unsafe {
        // kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements
        let list = CGWindowListCopyWindowInfo(1 | 16, 0);
        if list.is_null() {
            return out;
        }
        let me = std::process::id() as i64;
        for i in 0..CFArrayGetCount(list) {
            let d = CFArrayGetValueAtIndex(list, i);
            if d.is_null() || cf_i64(d, kCGWindowLayer) != Some(0) || cf_i64(d, kCGWindowOwnerPID) == Some(me) {
                continue;
            }
            if cf_f64(d, kCGWindowAlpha).map(|a| a < 0.1).unwrap_or(false) {
                continue;
            }
            let b = CFDictionaryGetValue(d, kCGWindowBounds);
            let mut r = CGRect::default();
            if b.is_null() || !CGRectMakeWithDictionaryRepresentation(b, &mut r) {
                continue;
            }
            let id = cf_i64(d, kCGWindowNumber).unwrap_or(0) as u32;
            let title = if titles {
                let owner = cf_string(d, kCGWindowOwnerName);
                let name = cf_string(d, kCGWindowName);
                if name.is_empty() { owner } else { format!("{name} - {owner}") }
            } else {
                String::new()
            };
            out.push((r.x as i32, r.y as i32, r.w as i32, r.h as i32, id, title));
        }
        CFRelease(list);
    }
    out
}

fn window_list() -> Vec<(i32, i32, i32, i32, u32, String)> {
    window_list_ex(true)
}

/// A clear, borderless, floating window holding an image view.
fn clear_window(mtm: MainThreadMarker, rect: NSRect) -> (Retained<NSWindow>, Retained<NSImageView>) {
    let win = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
    };
    unsafe {
        win.setReleasedWhenClosed(false);
        win.setOpaque(false);
        win.setBackgroundColor(Some(&NSColor::clearColor()));
        win.setHasShadow(false);
        win.setLevel(3); // NSFloatingWindowLevel
        win.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        win.setAcceptsMouseMovedEvents(true);
    }
    let view = NSImageView::initWithFrame(NSImageView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), rect.size));
    view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
    win.setContentView(Some(&view));
    (win, view)
}

/// A bitmap that an NSImageView shows, allocated once per size: frames are
/// written straight into its pixel memory and the view is marked dirty. (The
/// old path built a new NSBitmapImageRep + NSImage and copied megabytes every
/// frame, which made macOS lag.)
struct Surface {
    rep: Retained<NSBitmapImageRep>,
    img: Retained<NSImage>,
    pw: usize,
    ph: usize,
}

impl Surface {
    fn new(pw: usize, ph: usize, w_pt: f64, h_pt: f64) -> Option<Surface> {
        unsafe {
            let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                pw as isize,
                ph as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                (pw * 4) as isize,
                32,
            )?;
            if rep.bitmapData().is_null() {
                return None;
            }
            let img = NSImage::initWithSize(NSImage::alloc(), NSSize::new(w_pt, h_pt));
            img.addRepresentation(&rep);
            // draw straight from our pixels every time (no stale cached copy)
            img.setCacheMode(objc2_app_kit::NSImageCacheMode::Never);
            Some(Surface { rep, img, pw, ph })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the rep owns a pw*ph*4 buffer for as long as it lives (we hold it)
        unsafe { std::slice::from_raw_parts_mut(self.rep.bitmapData(), self.pw * self.ph * 4) }
    }
}

/// The surface for a view at this size (recreated only when the size changes).
fn surface<'a>(slot: &'a mut Option<Surface>, view: &NSImageView, pw: usize, ph: usize, w_pt: f64, h_pt: f64) -> Option<&'a mut Surface> {
    if slot.as_ref().map(|s| s.pw != pw || s.ph != ph).unwrap_or(true) {
        *slot = Surface::new(pw, ph, w_pt, h_pt);
        if let Some(sf) = slot.as_ref() {
            view.setImage(Some(&sf.img));
        }
    }
    slot.as_mut()
}

/// Palette canvas -> premultiplied RGBA (transparent = all zero), `bs` times
/// larger for Retina, through a 256-entry lookup table.
fn fill_canvas(cv: &Canvas, bs: usize, out: &mut [u8]) {
    let mut lut = [[0u8; 4]; 256];
    for (i, e) in lut.iter_mut().enumerate() {
        let c = rgba(i as u8);
        *e = if c[3] == 0 { [0; 4] } else { c };
    }
    let pw = cv.w * bs;
    for y in 0..cv.h {
        let src = &cv.px[y * cv.w..(y + 1) * cv.w];
        let row0 = y * bs * pw * 4;
        {
            let row = &mut out[row0..row0 + pw * 4];
            for (x, &c) in src.iter().enumerate() {
                let v = lut[c as usize];
                for k in 0..bs {
                    row[(x * bs + k) * 4..(x * bs + k) * 4 + 4].copy_from_slice(&v);
                }
            }
        }
        for k in 1..bs {
            out.copy_within(row0..row0 + pw * 4, row0 + k * pw * 4);
        }
    }
}

/// Mark a view for redrawing (NSView's setNeedsDisplay:, not NSControl's).
fn redraw(view: &NSImageView) {
    let v: &objc2_app_kit::NSView = view;
    v.setNeedsDisplay(true);
}

struct Sprite {
    win: Retained<NSWindow>,
    view: Retained<NSImageView>,
    surf: Option<Surface>,
    w: usize,
    h: usize,
    prev: Vec<u8>,
    pos: (i32, i32),
    shown: bool,
}

pub struct Window {
    mtm: MainThreadMarker,
    menu_target: Option<Retained<MenuTarget>>,
    hand: bool,
    catch_mode: u8,
    catch_win: Option<Retained<NSWindow>>,
    app: Retained<NSApplication>,
    win: Retained<NSWindow>,
    view: Retained<NSImageView>,
    scale: usize,
    w_pt: f64,
    h_pt: f64,
    prev: Vec<u8>,
    ignoring: bool,
    pos: (i32, i32),
    surf: Option<Surface>,
    panel_surf: Option<Surface>,
    bar_surf: Option<Surface>,
    overlay: Option<Retained<NSWindow>>,
    panel: Option<(Retained<NSWindow>, Retained<NSImageView>, f64)>,
    panel_prev32: Vec<u32>,
    sprites: [Option<Sprite>; 2],
    bar: Option<(Retained<NSWindow>, Retained<NSImageView>, f64, Instant)>,
    bar_prev32: Vec<u32>,
    /// the control panel's pixels per point (set when it opens)
    panel_px_per_pt: f64,
    clip_count: isize,
    clip_checked: Instant,
}

// ---------------------------------------------------------- native right-click menu

/// Tag of the menu item picked during the last (modal) popup, or -1.
static MENU_PICK: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(-1);

objc2::define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PokoMenuTarget"]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            MENU_PICK.store(sender.tag(), std::sync::atomic::Ordering::Relaxed);
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { objc2::msg_send![super(this), init] }
    }
}

/// The menu tree as an NSMenu; leaf items carry their id as the tag.
fn build_menu(items: &[crate::menu::MenuItem], target: &MenuTarget, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for it in items {
        if it.separator {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            continue;
        }
        // "⌃⌥L" hints become real key equivalents (shown the native way);
        // other hints (countdowns, values) go after the title
        let (title, key) = match it.hint.strip_prefix("⌃⌥") {
            Some(k) => (it.label.clone(), if k == "Space" { " ".to_string() } else { k.to_lowercase() }),
            None if !it.hint.is_empty() => (format!("{}  ·  {}", it.label, it.hint), String::new()),
            None => (it.label.clone(), String::new()),
        };
        let action = it.id.map(|_| objc2::sel!(pick:));
        let mi = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(&title), action, &NSString::from_str(&key)) };
        if !key.is_empty() {
            mi.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Option);
        }
        if let Some(id) = it.id {
            mi.setTag(id as isize);
            let obj: &objc2::runtime::AnyObject = target.as_ref();
            unsafe { mi.setTarget(Some(obj)) };
        }
        mi.setEnabled(it.enabled);
        if it.checked {
            mi.setState(objc2_app_kit::NSControlStateValueOn);
        }
        if !it.children.is_empty() {
            mi.setSubmenu(Some(&build_menu(&it.children, target, mtm)));
        }
        menu.addItem(&mi);
    }
    menu
}

/// Keys of a KeyDown event for Poko's text fields.
fn mac_keys(ev: &NSEvent) -> Vec<crate::brain::Key> {
    use crate::brain::Key;
    let code = ev.keyCode();
    let cmd = ev.modifierFlags().contains(NSEventModifierFlags::Command);
    let chars = ev.characters().map(|c| c.to_string()).unwrap_or_default();
    match code {
        36 | 76 => vec![Key::Enter],
        48 => vec![Key::Tab],
        53 => vec![Key::Esc],
        51 => vec![if cmd { Key::ClearLine } else { Key::Back }],
        126 => vec![Key::Up],
        125 => vec![Key::Down],
        123 => vec![Key::Left],
        124 => vec![Key::Right],
        _ if cmd && chars == "v" => vec![Key::Paste(String::new())],
        _ if cmd => vec![],
        _ => chars.chars().filter(|c| !c.is_control() && (*c as u32) < 0xF700).map(Key::Char).collect(),
    }
}

/// Height of the primary screen (for flipping coordinates). Asking AppKit
/// allocates a screens array, and this runs for every event and frame, so it
/// is cached and refreshed every couple of seconds (display changes).
fn primary_height(mtm: MainThreadMarker) -> f64 {
    use std::cell::Cell;
    thread_local! {
        static CACHE: Cell<(f64, Option<Instant>)> = const { Cell::new((900.0, None)) };
    }
    CACHE.with(|c| {
        let (h, at) = c.get();
        if at.map(|t| t.elapsed().as_secs_f32() < 2.0).unwrap_or(false) {
            return h;
        }
        let screens = NSScreen::screens(mtm);
        let h = screens.firstObject().map(|s| s.frame().size.height).unwrap_or(h);
        c.set((h, Some(Instant::now())));
        h
    })
}

impl Window {
    /// Her face as the app's icon (Dock while Settings is open, notifications, ⌘-Tab).
    pub fn set_app_icon(&mut self, icons: &[crate::pfp::Pfp]) {
        let Some(big) = icons.iter().max_by_key(|p| p.size) else { return };
        let f = crate::store::cache_dir().join("app-icon.png");
        let _ = std::fs::create_dir_all(crate::store::cache_dir());
        if std::fs::write(&f, crate::pfp::png(big)).is_err() {
            return;
        }
        let path = NSString::from_str(&f.to_string_lossy());
        if let Some(img) = NSImage::initWithContentsOfFile(NSImage::alloc(), &path) {
            unsafe { self.app.setApplicationIconImage(Some(&img)) };
        }
    }
}

impl Window {
    pub fn new(scale_cfg: u32) -> Result<Window, String> {
        let mtm = MainThreadMarker::new().ok_or("must run on the main thread")?;
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        #[allow(deprecated)]
        app.finishLaunching();

        let vf = NSScreen::mainScreen(mtm).map(|s| s.visibleFrame());
        let vis_h = vf.map(|f| f.size.height).unwrap_or(900.0) as i32;
        let scale = if scale_cfg > 0 { scale_cfg as usize } else { crate::auto_scale(vis_h) };
        let (w_pt, h_pt) = ((W * scale) as f64, (H * scale) as f64);
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w_pt, h_pt));
        let win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            win.setReleasedWhenClosed(false);
            win.setOpaque(false);
            win.setBackgroundColor(Some(&NSColor::clearColor()));
            win.setHasShadow(false);
            win.setLevel(3); // NSFloatingWindowLevel
            win.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            win.setAcceptsMouseMovedEvents(true);
        }
        let view = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect);
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        win.setContentView(Some(&view));
        win.orderFrontRegardless();

        Ok(Window {
            menu_target: None,
            hand: false,
            catch_mode: 0,
            catch_win: None,
            mtm,
            app,
            win,
            view,
            scale,
            w_pt,
            h_pt,
            prev: Vec::new(),
            ignoring: false,
            pos: (i32::MIN, i32::MIN),
            surf: None,
            panel_surf: None,
            bar_surf: None,
            overlay: None,
            panel: None,
            panel_prev32: Vec::new(),
            sprites: [None, None],
            bar: None,
            bar_prev32: Vec::new(),
            panel_px_per_pt: 2.0,
            clip_count: NSPasteboard::generalPasteboard().changeCount(),
            clip_checked: Instant::now(),
        })
    }

    pub fn scale(&self) -> i32 {
        self.scale as i32
    }

    /// Visible area of the main screen (no menu bar / Dock), top-left origin.
    pub fn work_area(&self) -> (i32, i32, i32, i32) {
        let ph = primary_height(self.mtm);
        match NSScreen::mainScreen(self.mtm) {
            Some(s) => {
                let f = s.visibleFrame();
                let top = ph - (f.origin.y + f.size.height);
                (f.origin.x as i32, top as i32, f.size.width as i32, f.size.height as i32)
            }
            None => (0, 0, 1440, 900),
        }
    }

    pub fn poll(&mut self, out: &mut Vec<Ev>) -> Result<(), String> {
        let ph = primary_height(self.mtm);
        autoreleasepool(|_| loop {
            let ev = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&NSDate::distantPast()),
                unsafe { NSDefaultRunLoopMode },
                true,
            );
            let Some(ev) = ev else { break };
            let ty = ev.r#type();
            let ev_win = ev.window(self.mtm).map(|w| Retained::as_ptr(&w));
            // typing in the "Tell Poko…" bar
            if let Some((b, _, _, _)) = &self.bar {
                if ev_win == Some(Retained::as_ptr(b)) && ty == NSEventType::KeyDown {
                    out.extend(mac_keys(&ev).into_iter().map(Ev::BarKey));
                    continue;
                }
                if ev_win == Some(Retained::as_ptr(b)) && ty == NSEventType::LeftMouseDown {
                    let loc = ev.locationInWindow();
                    let ph = b.contentView().map(|v| v.frame().size.height).unwrap_or(0.0);
                    // the same ratio the chat was drawn with (see panel_px_per_pt)
                    let sc = self.panel_scale() as f64;
                    out.push(Ev::BarDown { x: (loc.x * sc) as i32, y: ((ph - loc.y) * sc) as i32 });
                }
            }
            // the ball: grab, drag, throw
            if let Some(sp) = &self.sprites[1] {
                if ev_win == Some(Retained::as_ptr(&sp.win)) {
                    let m = NSEvent::mouseLocation();
                    let (rx, ry) = (m.x as i32, (ph - m.y) as i32);
                    match ty {
                        NSEventType::LeftMouseDown => out.push(Ev::ToyDown { rx, ry }),
                        NSEventType::LeftMouseDragged => out.push(Ev::ToyMotion { rx, ry }),
                        NSEventType::LeftMouseUp => out.push(Ev::ToyUp),
                        _ => {}
                    }
                    self.app.sendEvent(&ev);
                    continue;
                }
            }
            if let Some((p, _, ph)) = &self.panel {
                let on_panel = ev.window(self.mtm).map(|w| Retained::as_ptr(&w) == Retained::as_ptr(p)).unwrap_or(false);
                if on_panel {
                    // points → pixels: the shared code divides by the panel's
                    // backing scale (it used to get points, so every click and
                    // hover landed at half the distance on Retina)
                    let loc = ev.locationInWindow();
                    let sc = self.panel_px_per_pt;
                    let (x, y) = ((loc.x * sc) as i32, ((*ph - loc.y) * sc) as i32);
                    if ty == NSEventType::LeftMouseDown {
                        out.push(Ev::PanelDown { x, y });
                    } else if ty == NSEventType::MouseMoved || ty == NSEventType::LeftMouseDragged {
                        out.push(Ev::PanelMotion { x, y });
                    } else if ty == NSEventType::KeyDown {
                        out.extend(mac_keys(&ev).into_iter().map(Ev::PanelKey));
                        continue; // typed into the panel, not beeped at by AppKit
                    } else if ty == NSEventType::ScrollWheel {
                        let dy = ev.scrollingDeltaY();
                        if dy.abs() > 0.5 {
                            out.push(Ev::PanelScroll { up: dy > 0.0 });
                        }
                    }
                    self.app.sendEvent(&ev);
                    continue;
                }
            }
            let mouse = NSEvent::mouseLocation();
            let (rx, ry) = (mouse.x as i32, (ph - mouse.y) as i32);
            let local = (mouse.x - self.pos.0 as f64, (ph - mouse.y) - self.pos.1 as f64);
            let (x, y) = (local.0 as i32, local.1 as i32);
            let ctrl = ev.modifierFlags().contains(NSEventModifierFlags::Control);
            if ty == NSEventType::LeftMouseDown {
                out.push(Ev::Down { btn: if ctrl { 3 } else { 1 }, x, y, rx, ry });
            } else if ty == NSEventType::RightMouseDown {
                out.push(Ev::Down { btn: 3, x, y, rx, ry });
            } else if ty == NSEventType::LeftMouseUp {
                out.push(Ev::Up { btn: if ctrl { 3 } else { 1 } });
            } else if ty == NSEventType::RightMouseUp {
                out.push(Ev::Up { btn: 3 });
            } else if ty == NSEventType::ScrollWheel {
                out.push(Ev::Scroll { x, y });
            } else if ty == NSEventType::OtherMouseDown {
                out.push(Ev::Down { btn: 2, x, y, rx, ry });
            } else if ty == NSEventType::LeftMouseDragged || ty == NSEventType::MouseMoved {
                out.push(Ev::Motion { x, y, rx, ry });
            }
            self.app.sendEvent(&ev);
        });
        if let Some((p, _, _)) = &self.panel {
            if !p.isVisible() && !p.isMiniaturized() {
                self.panel = None;
                self.panel_surf = None;
                self.panel_prev32 = Vec::new();
                out.push(Ev::PanelClosed);
            }
        }
        let hits = HOTKEY_HITS.swap(0, Ordering::SeqCst);
        if hits & (1 << 31) != 0 {
            out.push(Ev::Hotkey(' '));
        }
        for (i, &(_, c)) in HOTKEYS.iter().enumerate() {
            if hits & (1 << i) != 0 {
                out.push(Ev::Hotkey(c));
            }
        }
        // clicked away from the bar: it closes
        if let Some((b, _, _, t)) = &self.bar {
            if t.elapsed().as_secs_f32() > 0.6 && !b.isKeyWindow() {
                out.push(Ev::BarKey(crate::brain::Key::Esc));
            }
        }
        // clipboard: a cheap counter check, twice a second
        if self.clip_checked.elapsed().as_millis() >= 500 {
            self.clip_checked = Instant::now();
            autoreleasepool(|_| {
                let pb = NSPasteboard::generalPasteboard();
                let n = pb.changeCount();
                if n != self.clip_count {
                    self.clip_count = n;
                    // password managers mark secrets as concealed: never look at those
                    let secret = pb
                        .types()
                        .map(|t| t.iter().any(|s| { let s = s.to_string(); s.contains("ConcealedType") || s.contains("TransientType") }))
                        .unwrap_or(false);
                    if !secret {
                        if let Some(s) = pb.stringForType(unsafe { NSPasteboardTypeString }) {
                            let s = s.to_string();
                            if !s.trim().is_empty() && s.len() <= 256 * 1024 {
                                out.push(Ev::Clip(s));
                            }
                        }
                    }
                }
            });
        }
        crate::coalesce_motion(out);
        Ok(())
    }

    /// Sleep until an event arrives or `timeout` passes (the event stays queued
    /// for the next poll). Input therefore wakes Poko immediately.
    pub fn wait(&mut self, timeout: std::time::Duration, _extra: &[i32]) {
        if timeout.is_zero() {
            return;
        }
        autoreleasepool(|_| {
            let until = NSDate::dateWithTimeIntervalSinceNow(timeout.as_secs_f64());
            let _ = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::Any,
                Some(&until),
                unsafe { NSDefaultRunLoopMode },
                false,
            );
        });
    }

    /// Show sprite `k` (0 laser: click-through, 1 ball: grabbable) centred at a point, or hide it.
    pub fn sprite(&mut self, k: usize, at: Option<(i32, i32)>, cv: &Canvas, input: bool) {
        let Some((x, y)) = at else {
            if let Some(sp) = &mut self.sprites[k] {
                if sp.shown {
                    sp.shown = false;
                    sp.win.orderOut(None);
                }
            }
            return;
        };
        if self.sprites[k].as_ref().map(|s| (s.w, s.h) != (cv.w, cv.h)).unwrap_or(true) {
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(cv.w as f64, cv.h as f64));
            let (win, view) = clear_window(self.mtm, rect);
            win.setIgnoresMouseEvents(!input);
            self.sprites[k] = Some(Sprite { win, view, surf: None, w: cv.w, h: cv.h, prev: Vec::new(), pos: (i32::MIN, 0), shown: false });
        }
        let ph = primary_height(self.mtm);
        let bs = self.win.backingScaleFactor().round().max(1.0) as usize;
        let Some(sp) = &mut self.sprites[k] else { return };
        let pos = (x - sp.w as i32 / 2, y - sp.h as i32 / 2);
        if pos != sp.pos {
            sp.pos = pos;
            sp.win.setFrameOrigin(NSPoint::new(pos.0 as f64, ph - pos.1 as f64 - sp.h as f64));
        }
        if sp.prev != cv.px {
            sp.prev.clear();
            sp.prev.extend_from_slice(&cv.px);
            if let Some(sf) = surface(&mut sp.surf, &sp.view, cv.w * bs, cv.h * bs, sp.w as f64, sp.h as f64) {
                fill_canvas(cv, bs, sf.pixels());
                redraw(&sp.view);
            }
        }
        if !sp.shown {
            sp.shown = true;
            sp.win.orderFrontRegardless();
        }
    }

    // ---------------------------------------------------------- "Tell Poko…" bar

    pub fn bar_scale(&self) -> f32 {
        self.panel_scale()
    }

    pub fn open_bar(&mut self, w: usize, h: usize, _max_h: usize, s: f32) {
        if self.bar.is_some() {
            return;
        }
        let (pw, ph) = (w as f64 / s as f64, h as f64 / s as f64);
        let vf = NSScreen::mainScreen(self.mtm).map(|s| s.visibleFrame());
        let origin = vf
            .map(|f| NSPoint::new(f.origin.x + (f.size.width - pw) / 2.0, f.origin.y + f.size.height * 0.75 - ph))
            .unwrap_or(NSPoint::new(300.0, 500.0));
        let rect = NSRect::new(origin, NSSize::new(pw, ph));
        let b = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.mtm),
                rect,
                NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            b.setReleasedWhenClosed(false);
            b.setLevel(3);
        }
        b.setTitlebarAppearsTransparent(true);
        b.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        b.setMovableByWindowBackground(true);
        for btn in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            if let Some(x) = b.standardWindowButton(btn) {
                x.setHidden(true);
            }
        }
        b.setTitle(&NSString::from_str("Tell Poko"));
        let view = NSImageView::initWithFrame(NSImageView::alloc(self.mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, ph)));
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        b.setContentView(Some(&view));
        b.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        self.app.activateIgnoringOtherApps(true);
        self.bar = Some((b, view, ph, Instant::now()));
        self.bar_surf = None;
        self.bar_prev32.clear();
    }

    /// The chat grew or shrank: same top edge, new height.
    pub fn set_bar_height(&mut self, w: usize, h: usize, s: f32) {
        let Some((b, view, ph, _)) = &mut self.bar else { return };
        if (*ph * s as f64).round() as usize == h {
            return;
        }
        let (pw, nh) = (w as f64 / s as f64, h as f64 / s as f64);
        let f = b.frame();
        let top = f.origin.y + f.size.height;
        let content = NSRect::new(NSPoint::new(f.origin.x, top - nh), NSSize::new(pw, nh));
        let fr = b.frameRectForContentRect(content);
        b.setFrame_display(NSRect::new(NSPoint::new(f.origin.x, top - fr.size.height), fr.size), true);
        view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, nh)));
        *ph = nh;
        self.bar_prev32.clear();
    }

    /// Show the top `h` rows of `ui` (the window is exactly that tall).
    pub fn present_bar(&mut self, ui: &crate::ui::Ui, h: usize) {
        let h = h.min(ui.h).max(1);
        let n = ui.w * h;
        if self.bar_prev32.len() == n && self.bar_prev32[..] == ui.px[..n] {
            return;
        }
        let Some((_, view, ph, _)) = &self.bar else { return };
        let pt_w = *ph * ui.w as f64 / h as f64;
        if let Some(sf) = surface(&mut self.bar_surf, view, ui.w, h, pt_w, *ph) {
            for (o, &v) in sf.pixels().chunks_exact_mut(4).zip(&ui.px[..n]) {
                o.copy_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
            }
            redraw(view);
        }
        self.bar_prev32.clear();
        self.bar_prev32.extend_from_slice(&ui.px[..n]);
    }

    pub fn bar_failed(&self) -> bool {
        false
    }

    pub fn close_bar(&mut self) {
        self.bar_surf = None;
        if let Some((b, _, _, _)) = self.bar.take() {
            b.orderOut(None);
        }
        self.bar_prev32 = Vec::new();
    }

    /// Top edges of other apps' windows, as platforms for Poko to walk on.
    pub fn platforms(&mut self) -> Vec<crate::brain::Plat> {
        let mut rects: Vec<(i32, i32, i32, i32, u32, bool)> =
            window_list_ex(false).into_iter().filter(|w| w.2 >= 80 && w.3 >= 40).map(|w| (w.0, w.1, w.2, w.3, w.4, true)).collect();
        rects.reverse(); // CoreGraphics lists front to back
        crate::brain::top_edges(&rects)
    }

    pub fn present(&mut self, cv: &Canvas) {
        if self.prev == cv.px {
            return;
        }
        self.prev.clear();
        self.prev.extend_from_slice(&cv.px);
        let bs = self.win.backingScaleFactor().round().max(1.0) as usize;
        if let Some(sf) = surface(&mut self.surf, &self.view, cv.w * bs, cv.h * bs, self.w_pt, self.h_pt) {
            fill_canvas(cv, bs, sf.pixels());
            redraw(&self.view);
        }
    }

    /// Resize live (new point size).
    pub fn set_scale(&mut self, s: usize) {
        self.scale = s.max(1);
        self.w_pt = (W * self.scale) as f64;
        self.h_pt = (H * self.scale) as f64;
        let size = NSSize::new(self.w_pt, self.h_pt);
        self.win.setContentSize(size);
        self.view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
        self.prev.clear();
        self.pos = (i32::MIN, i32::MIN);
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if (x, y) == self.pos {
            return;
        }
        self.pos = (x, y);
        let ph = primary_height(self.mtm);
        self.win.setFrameOrigin(NSPoint::new(x as f64, ph - y as f64 - self.h_pt));
    }

    pub fn set_visible(&mut self, v: bool) {
        if v {
            self.win.orderFrontRegardless();
        } else {
            self.win.orderOut(None);
        }
    }

    pub fn raise(&mut self) {
        self.win.orderFrontRegardless();
    }

    /// Let clicks fall through transparent pixels to the apps below.
    pub fn hover_update(&mut self, cv: &Canvas) {
        let ph = primary_height(self.mtm);
        let m = NSEvent::mouseLocation();
        let lx = ((m.x - self.pos.0 as f64) / self.scale as f64).floor() as i32;
        let ly = (((ph - m.y) - self.pos.1 as f64) / self.scale as f64).floor() as i32;
        let pressed = NSEvent::pressedMouseButtons() != 0;
        let ignore = cv.get(lx, ly) == b'.' && !pressed;
        if ignore != self.ignoring {
            self.ignoring = ignore;
            self.win.setIgnoresMouseEvents(ignore);
        }
    }

    /// Global Ctrl+Option hotkeys (Carbon; needs no accessibility permission).
    pub fn setup_extras(&mut self, hotkeys: bool, chat: Option<&crate::keys::Shortcut>) {
        if !hotkeys {
            return;
        }
        unsafe {
            let target = GetApplicationEventTarget();
            let spec = EventTypeSpec { class: fourcc(b"keyb"), kind: 5 }; // kEventHotKeyPressed
            let mut handler_ref: *mut c_void = std::ptr::null_mut();
            InstallEventHandler(target, on_hotkey, 1, &spec, std::ptr::null_mut(), &mut handler_ref);
            for (i, &(code, ch)) in HOTKEYS.iter().enumerate() {
                if ch == ' ' && chat.is_some() {
                    continue; // the chat has its own shortcut
                }
                let mut r: *mut c_void = std::ptr::null_mut();
                // controlKey | optionKey
                RegisterEventHotKey(code, 0x1000 | 0x0800, EventHotKeyID { signature: fourcc(b"poko"), id: i as u32 }, target, 0, &mut r);
            }
            if let Some(k) = chat {
                if let Some(code) = k.mac_keycode() {
                    let mut r: *mut c_void = std::ptr::null_mut();
                    RegisterEventHotKey(code, k.mac_mods(), EventHotKeyID { signature: fourcc(b"poko"), id: 31 }, target, 0, &mut r);
                }
            }
        }
    }

    pub fn needs_repaint(&self) -> bool {
        self.prev.is_empty()
    }

    /// macOS closes Poko's menu by timeout instead of grabbing the pointer.
    pub fn panel_scale(&self) -> f32 {
        NSScreen::mainScreen(self.mtm).map(|s| s.backingScaleFactor() as f32).unwrap_or(2.0).max(1.0)
    }

    pub fn open_panel(&mut self, w: usize, h: usize) {
        if let Some((p, _, _)) = &self.panel {
            p.makeKeyAndOrderFront(None);
            return;
        }
        let s = self.panel_scale() as f64;
        // mouse positions are converted with this exact ratio, so clicks always
        // match the pixels it was drawn with (any screen, any scale)
        self.panel_px_per_pt = s;
        let (pw, ph) = (w as f64 / s, h as f64 / s);
        let vf = NSScreen::mainScreen(self.mtm).map(|s| s.visibleFrame());
        let origin = vf
            .map(|f| NSPoint::new(f.origin.x + (f.size.width - pw) / 2.0, f.origin.y + (f.size.height - ph) / 2.0))
            .unwrap_or(NSPoint::new(200.0, 200.0));
        let rect = NSRect::new(origin, NSSize::new(pw, ph));
        let p = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.mtm),
                rect,
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            p.setReleasedWhenClosed(false);
        }
        p.setTitle(&objc2_foundation::NSString::from_str("Poko Settings"));
        // System Settings look: the sidebar runs up under the traffic lights
        p.setTitlebarAppearsTransparent(true);
        p.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        let view = NSImageView::initWithFrame(NSImageView::alloc(self.mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, ph)));
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        p.setContentView(Some(&view));
        p.setAcceptsMouseMovedEvents(true);
        p.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        self.app.activateIgnoringOtherApps(true);
        self.panel = Some((p, view, ph));
        self.panel_surf = None;
        self.panel_prev32.clear();
    }

    pub fn close_panel(&mut self) {
        self.panel_surf = None;
        if let Some((p, _, _)) = self.panel.take() {
            p.orderOut(None);
        }
        self.panel_prev32 = Vec::new();
    }

    /// The real title bar does these on macOS.
    pub fn minimize_panel(&mut self) {}
    pub fn drag_panel(&mut self) {}

    pub fn present_panel(&mut self, ui: &crate::ui::Ui) {
        let Some((_, view, ph)) = &self.panel else { return };
        let w = ui.w;
        // only the rows that changed (a hover touches a few dozen of ~1000):
        // copying and redrawing the whole Retina bitmap per hover was the lag
        let fresh = self.panel_prev32.len() != ui.px.len() || self.panel_surf.as_ref().map(|s| s.pw != ui.w || s.ph != ui.h).unwrap_or(true);
        let (r0, r1) = if fresh {
            (0, ui.h)
        } else {
            let same = |y: usize| self.panel_prev32[y * w..(y + 1) * w] == ui.px[y * w..(y + 1) * w];
            let Some(a) = (0..ui.h).find(|&y| !same(y)) else { return };
            let b = (a..ui.h).rev().find(|&y| !same(y)).unwrap_or(a) + 1;
            (a, b)
        };
        let pt_w = *ph * ui.w as f64 / ui.h as f64;
        let ph_pt = *ph;
        if let Some(sf) = surface(&mut self.panel_surf, view, ui.w, ui.h, pt_w, ph_pt) {
            let out = &mut sf.pixels()[r0 * w * 4..r1 * w * 4];
            for (o, &v) in out.chunks_exact_mut(4).zip(&ui.px[r0 * w..r1 * w]) {
                o.copy_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
            }
            let v: &objc2_app_kit::NSView = view;
            if fresh {
                v.setNeedsDisplay(true);
            } else {
                // view coordinates: points, origin at the bottom
                let k = ph_pt / ui.h as f64;
                let rect = NSRect::new(NSPoint::new(0.0, (ui.h - r1) as f64 * k - 1.0), NSSize::new(pt_w, (r1 - r0) as f64 * k + 2.0));
                v.setNeedsDisplayInRect(rect);
            }
        }
        if fresh {
            self.panel_prev32.clear();
            self.panel_prev32.extend_from_slice(&ui.px);
        } else {
            self.panel_prev32[r0 * w..r1 * w].copy_from_slice(&ui.px[r0 * w..r1 * w]);
        }
    }

    /// The frontmost window of another app: rect + "title - app" (title needs screen-recording permission).
    pub fn active_window(&mut self) -> Option<(i32, i32, i32, i32, String)> {
        window_list().into_iter().find(|w| w.2 >= 80 && w.3 >= 40).map(|w| (w.0, w.1, w.2, w.3, w.5))
    }

    pub fn tile(&mut self, _wa: (i32, i32, i32, i32)) -> usize {
        0
    }

    pub fn warp(&mut self, x: i32, y: i32) {
        unsafe {
            CGWarpMouseCursorPosition(CGPoint { x: x as f64, y: y as f64 });
            CGAssociateMouseAndMouseCursorPosition(1);
        }
    }

    pub fn set_dim(&mut self, on: bool) -> bool {
        if !on {
            if let Some(o) = self.overlay.take() {
                o.orderOut(None);
            }
            return true;
        }
        if self.overlay.is_some() {
            return true;
        }
        let Some(screen) = NSScreen::mainScreen(self.mtm) else { return false };
        let o = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.mtm),
                screen.frame(),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            o.setReleasedWhenClosed(false);
            o.setOpaque(false);
            o.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.07, 0.03, 0.16, 0.6)));
            o.setIgnoresMouseEvents(true);
            o.setHasShadow(false);
            o.setLevel(2);
            o.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary);
        }
        o.orderFrontRegardless();
        self.win.orderFrontRegardless();
        self.overlay = Some(o);
        true
    }

    /// Global mouse position, top-left origin.
    /// Show the menu natively at a screen point (top-left origin). Blocks until
    /// it closes; returns the picked item's id.
    pub fn native_menu(&mut self, items: &[crate::menu::MenuItem], at: (i32, i32)) -> Option<Option<usize>> {
        let mtm = self.mtm;
        let target = self.menu_target.get_or_insert_with(|| MenuTarget::new(mtm)).clone();
        let menu = build_menu(items, &target, mtm);
        MENU_PICK.store(-1, std::sync::atomic::Ordering::Relaxed);
        let ph = primary_height(mtm);
        let _ = menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(at.0 as f64, ph - at.1 as f64), None);
        let v = MENU_PICK.load(std::sync::atomic::Ordering::Relaxed);
        Some((v >= 0).then_some(v as usize))
    }

    pub fn menu_scale(&self) -> f32 {
        1.0
    }

    /// Native menus draw themselves.
    pub fn menu_sync(&mut self, _levels: &[crate::menu::Level]) {}

    pub fn menu_close(&mut self) {}

    /// 0 off, 1 laser (nothing needed: macOS always knows the pointer),
    /// 2 she stole your cursor: hide it and swallow clicks with a clear
    /// full-screen window under Poko.
    pub fn set_catch(&mut self, mode: u8) {
        if mode == self.catch_mode {
            return;
        }
        if self.catch_mode == 2 {
            if let Some(w) = self.catch_win.take() {
                w.orderOut(None);
            }
            objc2_app_kit::NSCursor::unhide();
        }
        self.catch_mode = mode;
        if mode == 2 {
            let frame = NSScreen::mainScreen(self.mtm).map(|s| s.frame()).unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1440.0, 900.0)));
            let (w, _) = clear_window(self.mtm, frame);
            w.setLevel(2);
            w.setIgnoresMouseEvents(false);
            w.orderFrontRegardless();
            self.win.orderFrontRegardless();
            self.catch_win = Some(w);
            objc2_app_kit::NSCursor::hide();
        }
    }

    /// Pointing-hand cursor over clickable things (her toy belt).
    pub fn set_hand(&mut self, on: bool) {
        if on != self.hand {
            self.hand = on;
            if on {
                objc2_app_kit::NSCursor::pointingHandCursor().set();
            } else {
                objc2_app_kit::NSCursor::arrowCursor().set();
            }
        }
    }

    pub fn pointer(&mut self) -> Option<(i32, i32)> {
        let ph = primary_height(self.mtm);
        let m = NSEvent::mouseLocation();
        Some((m.x as i32, (ph - m.y) as i32))
    }

    pub fn idle_secs(&mut self) -> Option<f64> {
        // kCGEventSourceStateHIDSystemState = 1, kCGAnyInputEventType = ~0
        let s = unsafe { CGEventSourceSecondsSinceLastEventType(1, u32::MAX) };
        if s.is_finite() && s >= 0.0 {
            Some(s)
        } else {
            None
        }
    }
}
