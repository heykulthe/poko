//! macOS backend: a borderless, clear, floating NSWindow with an image view.
//! No Dock icon (accessory app), visible on every Space, click-through on
//! transparent pixels.

use crate::art::{rgba, Canvas, H, W};
use crate::Ev;
use objc2::rc::{autoreleasepool, Retained};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace,
    NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSImageScaling, NSImageView, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    fn CGWarpMouseCursorPosition(p: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: u8) -> i32;
}

pub struct Window {
    mtm: MainThreadMarker,
    app: Retained<NSApplication>,
    win: Retained<NSWindow>,
    view: Retained<NSImageView>,
    scale: usize,
    w_pt: f64,
    h_pt: f64,
    prev: Vec<u8>,
    ignoring: bool,
    pos: (i32, i32),
    rgba: Vec<u8>,
    overlay: Option<Retained<NSWindow>>,
    panel: Option<(Retained<NSWindow>, Retained<NSImageView>, f64)>,
    panel_prev32: Vec<u32>,
}

fn primary_height(mtm: MainThreadMarker) -> f64 {
    let screens = NSScreen::screens(mtm);
    screens.firstObject().map(|s| s.frame().size.height).unwrap_or(900.0)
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
            rgba: Vec::new(),
            overlay: None,
            panel: None,
            panel_prev32: Vec::new(),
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
            if let Some((p, _, ph)) = &self.panel {
                let on_panel = ev.window(self.mtm).map(|w| Retained::as_ptr(&w) == Retained::as_ptr(p)).unwrap_or(false);
                if on_panel {
                    let loc = ev.locationInWindow();
                    let (x, y) = (loc.x as i32, (*ph - loc.y) as i32);
                    if ty == NSEventType::LeftMouseDown {
                        out.push(Ev::PanelDown { x, y });
                    } else if ty == NSEventType::MouseMoved || ty == NSEventType::LeftMouseDragged {
                        out.push(Ev::PanelMotion { x, y });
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
                self.panel_prev32 = Vec::new();
                out.push(Ev::PanelClosed);
            }
        }
        Ok(())
    }

    pub fn present(&mut self, cv: &Canvas) {
        if self.prev == cv.px {
            return;
        }
        self.prev.clear();
        self.prev.extend_from_slice(&cv.px);
        let bs = self.win.backingScaleFactor().round().max(1.0) as usize;
        let ps = bs;
        let (pw, ph) = (cv.w * ps, cv.h * ps);
        self.rgba.resize(pw * ph * 4, 0);
        for y in 0..ph {
            for x in 0..pw {
                let c = rgba(cv.px[(y / ps) * cv.w + x / ps]);
                let i = (y * pw + x) * 4;
                // premultiplied alpha: transparent pixels must be all zero
                self.rgba[i..i + 4].copy_from_slice(if c[3] == 0 { &[0, 0, 0, 0] } else { &c });
            }
        }
        autoreleasepool(|_| unsafe {
            let Some(rep) = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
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
            ) else {
                return;
            };
            let dst = rep.bitmapData();
            if dst.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(self.rgba.as_ptr(), dst, self.rgba.len());
            let img = NSImage::initWithSize(NSImage::alloc(), NSSize::new(self.w_pt, self.h_pt));
            img.addRepresentation(&rep);
            self.view.setImage(Some(&img));
        });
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

    pub fn setup_extras(&mut self, _hotkeys: bool) {}

    pub fn needs_repaint(&self) -> bool {
        self.prev.is_empty()
    }

    /// macOS closes Poko's menu by timeout instead of grabbing the pointer.
    pub fn grab(&mut self, _on: bool) {}

    pub fn panel_scale(&self) -> f32 {
        NSScreen::mainScreen(self.mtm).map(|s| s.backingScaleFactor() as f32).unwrap_or(2.0).max(1.0)
    }

    pub fn open_panel(&mut self, w: usize, h: usize) {
        if let Some((p, _, _)) = &self.panel {
            p.makeKeyAndOrderFront(None);
            return;
        }
        let s = self.panel_scale() as f64;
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
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            p.setReleasedWhenClosed(false);
        }
        p.setTitle(&objc2_foundation::NSString::from_str("Poko Control"));
        let view = NSImageView::initWithFrame(NSImageView::alloc(self.mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, ph)));
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        p.setContentView(Some(&view));
        p.setAcceptsMouseMovedEvents(true);
        p.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        self.app.activateIgnoringOtherApps(true);
        self.panel = Some((p, view, ph));
        self.panel_prev32.clear();
    }

    pub fn close_panel(&mut self) {
        if let Some((p, _, _)) = self.panel.take() {
            p.orderOut(None);
        }
        self.panel_prev32 = Vec::new();
    }

    pub fn present_panel(&mut self, ui: &crate::ui::Ui) {
        if self.panel_prev32 == ui.px {
            return;
        }
        let Some((_, view, ph)) = &self.panel else { return };
        let (pw, phx) = (ui.w, ui.h);
        let mut rgba_px = Vec::with_capacity(pw * phx * 4);
        for &v in &ui.px {
            rgba_px.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
        }
        let pt_w = *ph * pw as f64 / phx as f64;
        autoreleasepool(|_| unsafe {
            let Some(rep) = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                pw as isize,
                phx as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                (pw * 4) as isize,
                32,
            ) else {
                return;
            };
            let dst = rep.bitmapData();
            if dst.is_null() {
                return;
            }
            std::ptr::copy_nonoverlapping(rgba_px.as_ptr(), dst, rgba_px.len());
            let img = NSImage::initWithSize(NSImage::alloc(), NSSize::new(pt_w, *ph));
            img.addRepresentation(&rep);
            view.setImage(Some(&img));
        });
        self.panel_prev32.clear();
        self.panel_prev32.extend_from_slice(&ui.px);
    }

    pub fn active_window(&mut self) -> Option<(i32, i32, i32, i32, String)> {
        None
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
