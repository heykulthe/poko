//! Linux backend: raw X11 via x11rb (pure Rust, no Xlib, no toolkit).
//! An override-redirect window, shaped with the SHAPE extension so every
//! transparent pixel is truly see-through and click-through.
//! Works on Xorg and on Wayland desktops through XWayland.

use crate::art::{rgba, Canvas, H, W};
use crate::Ev;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub struct Window {
    conn: RustConnection,
    win: u32,
    gc: u32,
    root: u32,
    depth: u8,
    scale: usize,
    prev: Vec<u8>,
    prev_rects: Vec<(i16, i16, u16, u16)>,
    row_runs: Vec<Vec<(i32, i32)>>,
    has_shape: bool,
    has_xss: bool,
    max_req: usize,
    buf: Vec<u8>,
    pos: (i32, i32),
    workarea_atom: u32,
    screen_wh: (i32, i32),
    screen: Screen,
    screen_num: usize,
    atoms: HashMap<String, u32>,
    keys: Vec<(u8, char)>,
    backspace: u8,
    overlay: Option<(u32, u32)>,
    panel: Option<u32>,
    panel_prev32: Vec<u32>,
    sprites: [Option<Sprite>; 2],
    bar: Option<u32>,
    bar_grabbed: bool,
    bar_tries: u32,
    bar_opened: Instant,
    /// _NET_WM_ICON data (w, h, ARGB… for each size) for her own windows
    icon: Vec<u32>,
    bar_prev32: Vec<u32>,
    bar_size: (usize, usize),
    keymap: Vec<[u32; 2]>,
    min_keycode: u8,
    clip_wait: u8,
    clip_own: Option<Vec<u8>>,
    /// an event read while waiting, handed out by the next poll()
    pending: Option<Event>,
    menu_wins: Vec<MenuWin>,
    dirty_rows: Vec<bool>,
    /// the chat shortcut: (keycode, modifier mask)
    chat_key: Option<(u8, u16)>,
    /// invisible full-screen input layer while the laser game runs on Wayland
    catcher: Option<u32>,
    catch_mode: u8,
    blank: u32,
    /// pixels sent to X so far (profiling)
    pub uploaded: u64,
    pub presents: u64,
    pub exposes: u64,
    /// window areas X asked us to repaint (Expose), as (x, y, w, h)
    exposed: Vec<(usize, usize, usize, usize)>,
    /// pointing-hand cursor (created on first use), and whether it's shown
    hand: (u32, bool),
}

/// One level of the popup menu.
struct MenuWin {
    id: u32,
    geo: (i32, i32, u16, u16),
    prev: Vec<u32>,
}

/// A tiny extra window: the laser dot (click-through) or the ball (grabbable).
struct Sprite {
    id: u32,
    w: u16,
    h: u16,
    prev: Vec<u8>,
    pos: (i32, i32),
    mapped: bool,
}

impl Window {
    pub fn new(scale_cfg: u32) -> Result<Window, String> {
        if std::env::var_os("DISPLAY").is_none() {
            return Err("No X11 display found ($DISPLAY is empty).\n\
                 On Wayland, Poko runs through XWayland: make sure it is enabled \
                 (it is by default on GNOME, KDE, Hyprland with xwayland, sway with xwayland)."
                .into());
        }
        let (conn, screen_num) = RustConnection::connect(None).map_err(|e| format!("X11 connect: {e}"))?;
        let screen = conn.setup().roots[screen_num].clone();
        let root = screen.root;
        let depth = screen.root_depth;
        let ok_fmt = conn.setup().pixmap_formats.iter().any(|f| f.depth == depth && f.bits_per_pixel == 32);
        if !ok_fmt || depth < 24 {
            return Err(format!("Unsupported X visual (depth {depth}); need 24/32-bit TrueColor"));
        }
        let has_shape = conn.extension_information(shape::X11_EXTENSION_NAME).ok().flatten().is_some();
        let has_xss = conn
            .extension_information(x11rb::protocol::screensaver::X11_EXTENSION_NAME)
            .ok()
            .flatten()
            .is_some();
        let workarea_atom = conn
            .intern_atom(false, b"_NET_WORKAREA")
            .map_err(|e| e.to_string())?
            .reply()
            .map(|r| r.atom)
            .unwrap_or(0);

        let screen_wh = (screen.width_in_pixels as i32, screen.height_in_pixels as i32);
        let screen_copy = screen.clone();
        let mut w = Window {
            conn,
            win: 0,
            gc: 0,
            root,
            depth,
            scale: 1,
            prev: Vec::new(),
            prev_rects: Vec::new(),
            row_runs: Vec::new(),
            has_shape,
            has_xss,
            max_req: 0,
            buf: Vec::new(),
            pos: (0, 0),
            workarea_atom,
            screen_wh,
            screen: screen_copy,
            screen_num,
            atoms: HashMap::new(),
            keys: Vec::new(),
            backspace: 0,
            overlay: None,
            panel: None,
            panel_prev32: Vec::new(),
            sprites: [None, None],
            bar: None,
            bar_grabbed: false,
            bar_tries: 0,
            bar_opened: Instant::now(),
            icon: Vec::new(),
            bar_prev32: Vec::new(),
            bar_size: (0, 0),
            keymap: Vec::new(),
            min_keycode: 8,
            clip_wait: 0,
            clip_own: None,
            pending: None,
            menu_wins: Vec::new(),
            dirty_rows: Vec::new(),
            chat_key: None,
            catcher: None,
            catch_mode: 0,
            blank: 0,
            uploaded: 0,
            presents: 0,
            exposes: 0,
            exposed: Vec::new(),
            hand: (0, false),
        };
        let wa = w.work_area();
        w.scale = if scale_cfg > 0 { scale_cfg as usize } else { crate::auto_scale(wa.3) };
        w.max_req = w.conn.maximum_request_bytes();

        let win = w.conn.generate_id().map_err(|e| e.to_string())?;
        let (ww, wh) = ((W * w.scale) as u16, (H * w.scale) as u16);
        w.conn
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                win,
                root,
                0,
                0,
                ww,
                wh,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixmap(x11rb::NONE)
                    .event_mask(
                        EventMask::EXPOSURE
                            | EventMask::BUTTON_PRESS
                            | EventMask::BUTTON_RELEASE
                            | EventMask::POINTER_MOTION
                            | EventMask::ENTER_WINDOW
                            | EventMask::LEAVE_WINDOW,
                    ),
            )
            .map_err(|e| e.to_string())?;
        let _ = w.conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Poko");
        let _ = w.conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"poko\0Poko\0");
        let gc = w.conn.generate_id().map_err(|e| e.to_string())?;
        w.conn.create_gc(gc, win, &CreateGCAux::new()).map_err(|e| e.to_string())?;
        w.win = win;
        w.gc = gc;
        if w.has_shape {
            // start fully transparent until the first frame arrives
            let _ = w.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::UNSORTED, win, 0, 0, &[]);
        }
        let _ = w.conn.map_window(win);
        let _ = w.conn.flush();
        Ok(w)
    }

    pub fn scale(&self) -> i32 {
        self.scale as i32
    }

    /// Usable desktop area (x, y, w, h), i.e. without panels/docks.
    pub fn work_area(&self) -> (i32, i32, i32, i32) {
        let full = (0, 0, self.screen_wh.0, self.screen_wh.1);
        if self.workarea_atom == 0 {
            return full;
        }
        let Ok(c) = self.conn.get_property(false, self.root, self.workarea_atom, AtomEnum::CARDINAL, 0, 4) else {
            return full;
        };
        match c.reply() {
            Ok(r) => {
                let v: Vec<u32> = r.value32().map(|i| i.collect()).unwrap_or_default();
                if v.len() >= 4 && v[2] > 100 && v[3] > 100 {
                    (v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32)
                } else {
                    full
                }
            }
            Err(_) => full,
        }
    }

    pub fn poll(&mut self, out: &mut Vec<Ev>) -> Result<(), String> {
        loop {
            let ev = match self.pending.take() {
                Some(e) => Some(e),
                None => self.conn.poll_for_event().map_err(|e| format!("X11 connection lost: {e}"))?,
            };
            let Some(ev) = ev else { break };

            let sprite = |w: u32| self.sprites[1].as_ref().map(|s| s.id) == Some(w);
            let menu_open = !self.menu_wins.is_empty();
            if let Event::ButtonPress(e) = &ev {
                if Some(e.event) == self.catcher {
                    if self.catch_mode == 1 {
                        out.push(Ev::LaserClick);
                    }
                    continue;
                }
            }
            if let Event::MotionNotify(e) = &ev {
                if Some(e.event) == self.catcher {
                    continue; // (the pointer position is read directly)
                }
            }
            // the chat shortcut wins everywhere (it also closes an open chat)
            if let Event::KeyPress(e) = &ev {
                let ignore = u16::from(ModMask::LOCK | ModMask::M2);
                if let Some((kc, m)) = self.chat_key {
                    if e.detail == kc && (u16::from(e.state) & !ignore & 0xff) == m {
                        out.push(Ev::Hotkey(' '));
                        continue;
                    }
                }
            }
            match ev {
                // while the popup menu is open it gets all pointer + key input
                Event::MotionNotify(e) if menu_open => out.push(Ev::MenuMotion { rx: e.root_x as i32, ry: e.root_y as i32 }),
                Event::ButtonPress(e) if menu_open => out.push(Ev::MenuDown { rx: e.root_x as i32, ry: e.root_y as i32 }),
                Event::ButtonRelease(e) if menu_open => out.push(Ev::MenuUp { rx: e.root_x as i32, ry: e.root_y as i32 }),
                Event::KeyPress(e) if menu_open => {
                    if let Some(k) = self.translate_key(e.detail, u16::from(e.state)) {
                        out.push(Ev::MenuKey(k));
                    }
                }
                Event::Expose(e) if self.menu_wins.iter().any(|m| m.id == e.window) => {
                    if let Some(m) = self.menu_wins.iter_mut().find(|m| m.id == e.window) {
                        m.prev.clear();
                    }
                }
                Event::KeyPress(e) if Some(e.event) == self.panel => {
                    if let Some(k) = self.translate_key(e.detail, u16::from(e.state)) {
                        out.push(Ev::PanelKey(k));
                    }
                }
                Event::KeyPress(e) if self.bar.is_some() && Some(e.event) == self.bar => {
                    if let Some(k) = self.translate_key(e.detail, u16::from(e.state)) {
                        out.push(Ev::BarKey(k));
                    }
                }
                Event::LeaveNotify(e) if e.event == self.win && e.mode == NotifyMode::NORMAL => out.push(Ev::PointerLeft(true)),
                Event::EnterNotify(e) if e.event == self.win => out.push(Ev::PointerLeft(false)),
                Event::FocusIn(e) if Some(e.event) == self.bar => {
                    // the window manager focused the chat: typing goes there
                    self.bar_grabbed = true;
                }
                Event::FocusOut(e) if Some(e.event) == self.bar => {
                    // you clicked into another app: the chat steps aside (it never
                    // keeps listening to keys meant for something else)
                    let real = e.mode == NotifyMode::NORMAL && !matches!(e.detail, NotifyDetail::INFERIOR | NotifyDetail::POINTER);
                    if real && self.bar_grabbed && self.bar_opened.elapsed() > Duration::from_millis(400) {
                        self.bar_grabbed = false;
                        out.push(Ev::BarBlur);
                    }
                }
                Event::ButtonPress(e) if Some(e.event) == self.bar => {
                    if e.detail == 1 {
                        out.push(Ev::BarDown { x: e.event_x as i32, y: e.event_y as i32 });
                    }
                }
                Event::Expose(e) if Some(e.window) == self.bar => self.bar_prev32.fill(u32::MAX),
                Event::ButtonPress(e) if sprite(e.event) && e.detail == 1 => out.push(Ev::ToyDown { rx: e.root_x as i32, ry: e.root_y as i32 }),
                Event::MotionNotify(e) if sprite(e.event) => out.push(Ev::ToyMotion { rx: e.root_x as i32, ry: e.root_y as i32 }),
                Event::ButtonRelease(e) if sprite(e.event) && e.detail == 1 => out.push(Ev::ToyUp),
                Event::ButtonPress(e) | Event::ButtonRelease(e) if sprite(e.event) => {}
                Event::XfixesSelectionNotify(e) => {
                    // someone copied something: ask what formats it offers first
                    if e.owner != self.win && e.owner != 0 {
                        let clip = self.atom("CLIPBOARD");
                        let targets = self.atom("TARGETS");
                        let prop = self.atom("POKO_SEL");
                        let _ = self.conn.convert_selection(self.win, clip, targets, prop, e.timestamp);
                        let _ = self.conn.flush();
                        self.clip_wait = 1;
                    }
                }
                Event::SelectionRequest(e) => self.serve_selection(e),
                Event::SelectionClear(_) => self.clip_own = None,
                Event::SelectionNotify(e) if e.requestor == self.win => {
                    if let Some(t) = self.on_selection(e.property, e.target, e.time) {
                        out.push(Ev::Clip(t));
                    }
                }
                Event::ButtonPress(e) if Some(e.event) == self.panel => {
                    if e.detail == 1 {
                        out.push(Ev::PanelDown { x: e.event_x as i32, y: e.event_y as i32 })
                    } else if e.detail == 4 || e.detail == 5 {
                        out.push(Ev::PanelScroll { up: e.detail == 4 })
                    }
                }
                Event::MotionNotify(e) if Some(e.event) == self.panel => {
                    out.push(Ev::PanelMotion { x: e.event_x as i32, y: e.event_y as i32 })
                }
                Event::Expose(e) if Some(e.window) == self.panel => self.panel_prev32.clear(),
                Event::ClientMessage(e) if Some(e.window) == self.panel => {
                    self.close_panel();
                    out.push(Ev::PanelClosed);
                }
                Event::DestroyNotify(e) if Some(e.window) == self.panel => {
                    self.panel = None;
                    out.push(Ev::PanelClosed);
                }
                Event::ButtonPress(e) if e.detail == 4 || e.detail == 5 => {
                    out.push(Ev::Scroll { x: e.event_x as i32, y: e.event_y as i32 })
                }
                Event::ButtonPress(e) if e.detail <= 3 => out.push(Ev::Down {
                    btn: e.detail,
                    x: e.event_x as i32,
                    y: e.event_y as i32,
                    rx: e.root_x as i32,
                    ry: e.root_y as i32,
                }),
                Event::ButtonRelease(e) if e.detail <= 3 => out.push(Ev::Up { btn: e.detail }),
                Event::KeyPress(e) => {
                    let want = u16::from(ModMask::M1 | ModMask::CONTROL);
                    if u16::from(e.state) & want != want {
                        continue;
                    }
                    if let Some(&(_, c)) = self.keys.iter().find(|k| k.0 == e.detail) {
                        out.push(Ev::Hotkey(c));
                    }
                }
                // keystroke *timing* only: we look at nothing but "was it backspace"
                Event::XinputRawKeyPress(e) => out.push(Ev::Key { backspace: e.detail == self.backspace as u32 }),
                Event::MotionNotify(e) => out.push(Ev::Motion {
                    x: e.event_x as i32,
                    y: e.event_y as i32,
                    rx: e.root_x as i32,
                    ry: e.root_y as i32,
                }),
                Event::Expose(e) => {
                    // Only the exposed area needs repainting. (Growing the shape
                    // mask exposes the newly opaque pixels every frame; wiping the
                    // whole previous frame here used to force a full re-upload.)
                    self.exposes += 1;
                    self.exposed.push((e.x as usize, e.y as usize, e.width as usize, e.height as usize));
                }
                _ => {}
            }
        }
        crate::coalesce_motion(out);
        Ok(())
    }

    /// Sleep until X has something for us, one of `extra` fds is readable, or
    /// `timeout` passes. Input therefore wakes Poko immediately.
    pub fn wait(&mut self, timeout: std::time::Duration, extra: &[i32]) {
        use std::os::fd::AsRawFd;
        let _ = self.conn.flush();
        if self.pending.is_none() {
            match self.conn.poll_for_event() {
                Ok(Some(e)) => self.pending = Some(e),
                Ok(None) => {}
                Err(_) => return, // poll() reports the error
            }
        }
        if self.pending.is_some() || timeout.is_zero() {
            return;
        }
        let mut fds: Vec<libc::pollfd> = std::iter::once(self.conn.stream().as_raw_fd())
            .chain(extra.iter().copied())
            .map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 })
            .collect();
        let ms = timeout.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: fds is a valid, initialised slice for the whole call.
        unsafe {
            libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ms);
        }
    }

    pub fn present(&mut self, cv: &Canvas) {
        let (cw, ch) = (cv.w, cv.h);
        let full = self.prev.len() != cv.px.len();
        // one pass: which rows changed?
        self.dirty_rows.clear();
        self.dirty_rows.extend((0..ch).map(|y| full || self.prev[y * cw..(y + 1) * cw] != cv.px[y * cw..(y + 1) * cw]));
        if !self.dirty_rows.iter().any(|&d| d) && self.exposed.is_empty() {
            return;
        }
        self.presents += 1;
        if let Some(path) = std::env::var_os("POKO_DIFF") {
            // debug: every 40th present, write a mask of the changed pixels
            if self.presents % 40 == 0 && !full {
                let mut rgba = crate::art::canvas_rgba(cv, 1, Some([40, 40, 48, 255]));
                for (i, (a, c)) in self.prev.iter().zip(&cv.px).enumerate() {
                    if a != c {
                        rgba[i * 4..i * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
                    }
                }
                let f = format!("{}-{}.png", path.to_string_lossy(), self.presents / 40);
                let _ = std::fs::write(f, crate::art::png(cv.w, cv.h, &rgba));
            }
        }
        // Flicker-free: 1) grow the visible shape to old ∪ new (X keeps no pixels
        // outside the shape), 2) upload the new pixels, 3) shrink it to the new
        // frame. The compositor never shows a stale or black pixel.
        // Row runs are cached; only rows that changed are rescanned.
        if self.has_shape {
            if full || self.row_runs.len() != ch {
                self.row_runs = (0..ch).map(|y| row_runs(&self.prev, cw, y, ch)).collect();
            }
            let fresh: Vec<(usize, Vec<(i32, i32)>)> = (0..ch).filter(|&y| self.dirty_rows[y]).map(|y| (y, row_runs(&cv.px, cw, y, ch))).collect();
            if !full {
                let uni: Vec<(usize, Vec<(i32, i32)>)> = fresh.iter().map(|(y, r)| (*y, union(&self.row_runs[*y], r))).collect();
                let mut rows: Vec<&[(i32, i32)]> = self.row_runs.iter().map(|r| r.as_slice()).collect();
                for (y, r) in &uni {
                    rows[*y] = r;
                }
                let rects = runs_to_rects(&rows);
                let key = rect_key(&rects);
                if key != self.prev_rects {
                    let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, self.win, 0, 0, &rects);
                    self.prev_rects = key;
                }
            }
            for (y, r) in fresh {
                self.row_runs[y] = r;
            }
        }
        // palette -> BGRX once per frame instead of once per pixel
        let mut lut = [[0u8; 4]; 256];
        for (i, e) in lut.iter_mut().enumerate() {
            let v = rgba(i as u8);
            *e = [v[2], v[1], v[0], 0];
        }
        // Damage tracking on a grid of TW x TH tiles (memcmp per tile row
        // segment). Dirty tiles in a tile row merge into spans, identical spans
        // in consecutive tile rows merge into one rectangle; only those
        // rectangles are converted and uploaded. A wagging tail and a blink no
        // longer drag the whole cat along.
        const TW: usize = 32;
        const TH: usize = 8;
        let (nx, ny) = (cw.div_ceil(TW), ch.div_ceil(TH));
        let mut spans: Vec<(usize, usize, usize, usize)> = Vec::new(); // (x0, x1, y0, y1) px
        let mut open: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut tiles = vec![false; nx];
        // tiles X asked us to repaint
        let mut forced = vec![false; nx * ny];
        for (ex, ey, ew, eh) in self.exposed.drain(..) {
            for ty in ey / TH..((ey + eh).div_ceil(TH)).min(ny) {
                for tx in ex / TW..((ex + ew).div_ceil(TW)).min(nx) {
                    forced[ty * nx + tx] = true;
                }
            }
        }
        for ty in 0..ny {
            let (y0, y1) = (ty * TH, ((ty + 1) * TH).min(ch));
            tiles.copy_from_slice(&forced[ty * nx..(ty + 1) * nx]);
            if full {
                tiles.iter_mut().for_each(|t| *t = true);
            } else if self.dirty_rows[y0..y1].iter().any(|&d| d) {
                for yy in (y0..y1).filter(|&yy| self.dirty_rows[yy]) {
                    let r = yy * cw;
                    for (tx, t) in tiles.iter_mut().enumerate() {
                        if !*t {
                            let (x0, x1) = (r + tx * TW, r + ((tx + 1) * TW).min(cw));
                            *t = self.prev[x0..x1] != cv.px[x0..x1];
                        }
                    }
                }
            }
            // spans of dirty tiles in this tile row
            let mut row_spans = Vec::new();
            let mut tx = 0;
            while tx < nx {
                if tiles[tx] {
                    let s0 = tx;
                    while tx < nx && tiles[tx] {
                        tx += 1;
                    }
                    row_spans.push((s0 * TW, (tx * TW).min(cw)));
                } else {
                    tx += 1;
                }
            }
            // extend rectangles that continue straight down, close the others
            let mut next_open = Vec::new();
            for r in open.drain(..) {
                if let Some(i) = row_spans.iter().position(|&(a, b)| a == r.0 && b == r.1) {
                    row_spans.remove(i);
                    next_open.push((r.0, r.1, r.2, y1));
                } else {
                    spans.push(r);
                }
            }
            for (a, b) in row_spans {
                next_open.push((a, b, y0, y1));
            }
            open = next_open;
        }
        spans.extend(open);
        let max_bytes = self.max_req.saturating_sub(64).max(4096);
        for (x0, x1, y0, y1) in spans {
            let bw = x1 - x0;
            self.uploaded += (bw * (y1 - y0)) as u64;
            let rows_per = (max_bytes / (bw * 4)).max(1);
            let mut ys = y0;
            while ys < y1 {
                let ye = (ys + rows_per).min(y1);
                self.buf.clear();
                for yy in ys..ye {
                    for &c in &cv.px[yy * cw + x0..yy * cw + x1] {
                        self.buf.extend_from_slice(&lut[c as usize]);
                    }
                }
                let _ = self.conn.put_image(
                    ImageFormat::Z_PIXMAP,
                    self.win,
                    self.gc,
                    bw as u16,
                    (ye - ys) as u16,
                    x0 as i16,
                    ys as i16,
                    0,
                    self.depth,
                    &self.buf,
                );
                ys = ye;
            }
        }
        self.prev.clear();
        self.prev.extend_from_slice(&cv.px);
        if self.has_shape {
            let rows: Vec<&[(i32, i32)]> = self.row_runs.iter().map(|r| r.as_slice()).collect();
            let rects = runs_to_rects(&rows);
            let key = rect_key(&rects);
            if key != self.prev_rects {
                let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, self.win, 0, 0, &rects);
                self.prev_rects = key;
            }
        }
        let _ = self.conn.flush();
        if self.buf.capacity() > 1 << 20 {
            self.buf = Vec::new();
        }
    }

    /// The pointer "catch" layer: 0 = off; 1 = laser game (Wayland: keeps the
    /// pointer visible to XWayland everywhere, a click ends the game); 2 = she
    /// stole your cursor (it's hidden and clicks only reach her).
    ///
    /// XWayland only learns where the pointer is while it's over an X11
    /// window, and a shaped window's input is clipped to its visible shape, so
    /// the layer is a genuinely transparent 32-bit (ARGB) window over the
    /// whole screen. On plain X11 a pointer grab does the job instead.
    pub fn set_catch(&mut self, mode: u8) {
        if mode == self.catch_mode {
            return;
        }
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        // tear down the old state
        if let Some(id) = self.catcher.take() {
            let _ = self.conn.destroy_window(id);
        }
        if self.catch_mode == 2 && !wayland {
            let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        }
        self.catch_mode = mode;
        if mode == 0 || (mode == 1 && !wayland) {
            let _ = self.conn.flush();
            return;
        }
        let blank = if mode == 2 { self.blank_cursor() } else { x11rb::NONE };
        if !wayland {
            // X11: the global pointer is readable; grab it so clicks only reach Poko
            let ev = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
            let _ = self.conn.grab_pointer(true, self.win, ev, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, blank, x11rb::CURRENT_TIME);
            let _ = self.conn.flush();
            return;
        }
        let Some(visual) = self.screen.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| d.visuals.iter()).find(|v| v.class == VisualClass::TRUE_COLOR).map(|v| v.visual_id) else {
            return;
        };
        let (Ok(id), Ok(cmap)) = (self.conn.generate_id(), self.conn.generate_id()) else { return };
        let _ = self.conn.create_colormap(ColormapAlloc::NONE, cmap, self.root, visual);
        let (w, h) = (self.screen_wh.0 as u16, self.screen_wh.1 as u16);
        let _ = self.conn.create_window(
            32,
            id,
            self.root,
            0,
            0,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(0)
                .border_pixel(0)
                .colormap(cmap)
                .cursor(blank)
                .event_mask(EventMask::POINTER_MOTION | EventMask::BUTTON_PRESS),
        );
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Poko catch");
        let _ = self.conn.map_window(id);
        // Poko (and her toys) stay above it, so clicking her still works
        let _ = self.conn.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        for sp in self.sprites.iter().flatten() {
            let _ = self.conn.configure_window(sp.id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        }
        let _ = self.conn.free_colormap(cmap);
        self.catcher = Some(id);
        let _ = self.conn.flush();
    }

    fn blank_cursor(&mut self) -> u32 {
        if self.blank != 0 {
            return self.blank;
        }
        let (Ok(pm), Ok(cur)) = (self.conn.generate_id(), self.conn.generate_id()) else { return x11rb::NONE };
        let _ = self.conn.create_pixmap(1, pm, self.root, 1, 1);
        let _ = self.conn.create_cursor(cur, pm, pm, 0, 0, 0, 0, 0, 0, 0, 0);
        let _ = self.conn.free_pixmap(pm);
        self.blank = cur;
        cur
    }

    /// Pointing-hand cursor over clickable things (her toy belt).
    pub fn set_hand(&mut self, on: bool) {
        if on == self.hand.1 {
            return;
        }
        self.hand.1 = on;
        if on && self.hand.0 == 0 {
            // "hand2" from the standard X cursor font
            let (Ok(font), Ok(cur)) = (self.conn.generate_id(), self.conn.generate_id()) else { return };
            let _ = self.conn.open_font(font, b"cursor");
            let _ = self.conn.create_glyph_cursor(cur, font, font, 60, 61, 0, 0, 0, 0xffff, 0xffff, 0xffff);
            let _ = self.conn.close_font(font);
            self.hand.0 = cur;
        }
        let cur = if on { self.hand.0 } else { x11rb::NONE };
        let _ = self.conn.change_window_attributes(self.win, &ChangeWindowAttributesAux::new().cursor(cur));
        let _ = self.conn.flush();
    }

    // ---------------------------------------------------------- popup menu

    /// Menu HiDPI factor (same as the panel).
    pub fn menu_scale(&self) -> f32 {
        self.panel_scale()
    }

    /// No native menus on X11: the caller draws `crate::menu::Popup` levels.
    pub fn native_menu(&mut self, _items: &[crate::menu::MenuItem], _at: (i32, i32)) -> Option<Option<usize>> {
        None
    }

    /// Make the popup windows match the menu levels (one window per level),
    /// uploading only the levels whose pixels changed.
    pub fn menu_sync(&mut self, levels: &[crate::menu::Level]) {
        // drop windows for levels that closed (or moved to a different size)
        while self.menu_wins.len() > levels.len() {
            if let Some(m) = self.menu_wins.pop() {
                let _ = self.conn.destroy_window(m.id);
            }
        }
        for (i, lv) in levels.iter().enumerate() {
            let geo = (lv.x, lv.y, lv.w as u16, lv.h as u16);
            if self.menu_wins.get(i).map(|m| m.geo != geo).unwrap_or(false) {
                let m = self.menu_wins.remove(i);
                let _ = self.conn.destroy_window(m.id);
                // keep later windows: they are re-checked below
                while self.menu_wins.len() > i {
                    if let Some(m) = self.menu_wins.pop() {
                        let _ = self.conn.destroy_window(m.id);
                    }
                }
            }
            if self.menu_wins.len() == i {
                let Ok(id) = self.conn.generate_id() else { return };
                let _ = self.conn.create_window(
                    x11rb::COPY_DEPTH_FROM_PARENT,
                    id,
                    self.root,
                    lv.x as i16,
                    lv.y as i16,
                    geo.2,
                    geo.3,
                    0,
                    WindowClass::INPUT_OUTPUT,
                    0,
                    &CreateWindowAux::new().override_redirect(1).background_pixel(0xf7f7f9).event_mask(
                        EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::KEY_PRESS,
                    ),
                );
                if self.has_shape {
                    let r = crate::menu::radius_px(lv.ui.s);
                    let rects: Vec<Rectangle> = (0..lv.h)
                        .map(|y| {
                            let (x0, w) = crate::menu::corner_inset(lv.w, lv.h, r, y);
                            Rectangle { x: x0 as i16, y: y as i16, width: w as u16, height: 1 }
                        })
                        .collect();
                    let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, id, 0, 0, &rects);
                }
                let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Poko menu");
                let _ = self.conn.map_window(id);
                let _ = self.conn.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
                self.menu_wins.push(MenuWin { id, geo, prev: Vec::new() });
                if i == 0 {
                    // a click anywhere else closes the menu; arrow keys navigate it
                    let ev = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
                    let _ = self.conn.grab_pointer(true, id, ev, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME);
                    let _ = self.conn.grab_keyboard(true, id, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
                }
            }
            let ui = &lv.ui;
            if self.menu_wins[i].prev == ui.px {
                continue;
            }
            let id = self.menu_wins[i].id;
            let max_rows = ((self.max_req.saturating_sub(64)) / (ui.w * 4)).max(1);
            let mut y0 = 0;
            while y0 < ui.h {
                let y1 = (y0 + max_rows).min(ui.h);
                self.buf.clear();
                for &v in &ui.px[y0 * ui.w..y1 * ui.w] {
                    self.buf.extend_from_slice(&[v as u8, (v >> 8) as u8, (v >> 16) as u8, 0]);
                }
                let _ = self.conn.put_image(ImageFormat::Z_PIXMAP, id, self.gc, ui.w as u16, (y1 - y0) as u16, 0, y0 as i16, 0, self.depth, &self.buf);
                y0 = y1;
            }
            self.menu_wins[i].prev.clear();
            self.menu_wins[i].prev.extend_from_slice(&ui.px);
        }
        let _ = self.conn.flush();
    }

    pub fn menu_close(&mut self) {
        if self.menu_wins.is_empty() {
            return;
        }
        let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        let _ = self.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        for m in self.menu_wins.drain(..) {
            let _ = self.conn.destroy_window(m.id);
        }
        // the talk bar (if open) needs the keyboard back
        self.bar_grabbed = false;
        let _ = self.conn.flush();
    }

    // ---------------------------------------------------------- control panel window

    /// Panel HiDPI factor.
    pub fn panel_scale(&self) -> f32 {
        if self.screen_wh.1 >= 1800 { 2.0 } else { 1.0 }
    }

    /// Her face as the icon of her windows (taskbar, alt-tab, the Settings title bar).
    pub fn set_app_icon(&mut self, icons: &[crate::pfp::Pfp]) {
        self.icon.clear();
        for p in icons {
            self.icon.push(p.size as u32);
            self.icon.push(p.size as u32);
            self.icon.extend_from_slice(&p.px);
        }
    }

    fn put_icon(&mut self, id: u32) {
        if self.icon.is_empty() {
            return;
        }
        let a = self.atom("_NET_WM_ICON");
        // big icons can exceed one request: skip sizes until it fits
        let max = self.max_req.saturating_sub(64) / 4;
        let data: &[u32] = if self.icon.len() <= max { &self.icon } else { &self.icon[..self.icon.len().min(max)] };
        let _ = self.conn.change_property32(PropMode::REPLACE, id, a, AtomEnum::CARDINAL, data);
    }

    pub fn open_panel(&mut self, pw: usize, ph: usize) {
        if let Some(p) = self.panel {
            let _ = self.conn.configure_window(p, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
            let _ = self.conn.flush();
            return;
        }
        let Ok(id) = self.conn.generate_id() else { return };
        let (pw, ph) = (pw as u16, ph as u16);
        let wa = self.work_area();
        let x = (wa.0 + (wa.2 - pw as i32) / 2).max(0) as i16;
        let y = (wa.1 + (wa.3 - ph as i32) / 2).max(0) as i16;
        let _ = self.conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            id,
            self.root,
            x,
            y,
            pw,
            ph,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(0x1a1724).event_mask(
                EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::STRUCTURE_NOTIFY | EventMask::KEY_PRESS,
            ),
        );
        let utf8 = self.atom("UTF8_STRING");
        let net_name = self.atom("_NET_WM_NAME");
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Poko Settings");
        let _ = self.conn.change_property8(PropMode::REPLACE, id, net_name, utf8, "Poko Settings".as_bytes());
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"poko\0Poko\0");
        self.put_icon(id);
        let protocols = self.atom("WM_PROTOCOLS");
        let del = self.atom("WM_DELETE_WINDOW");
        let _ = self.conn.change_property32(PropMode::REPLACE, id, protocols, AtomEnum::ATOM, &[del]);
        // fixed size
        let mut hints = [0u32; 18];
        hints[0] = 16 | 32 | 4; // PMinSize | PMaxSize | PPosition
        hints[5] = pw as u32;
        hints[6] = ph as u32;
        hints[7] = pw as u32;
        hints[8] = ph as u32;
        let _ = self.conn.change_property32(PropMode::REPLACE, id, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &hints);
        // a Mac-style window: no WM frame (we draw the traffic lights), rounded corners
        let motif = self.atom("_MOTIF_WM_HINTS");
        let _ = self.conn.change_property32(PropMode::REPLACE, id, motif, motif, &[2, 0, 0, 0, 0]);
        let s = self.panel_scale();
        self.round_rect(id, pw as usize, ph as usize, (11.0 * s) as i32);
        let _ = self.conn.map_window(id);
        let _ = self.conn.flush();
        self.panel = Some(id);
        self.panel_prev32.clear();
    }

    /// The panel's yellow button.
    pub fn minimize_panel(&mut self) {
        let Some(id) = self.panel else { return };
        let a = self.atom("WM_CHANGE_STATE");
        let ev = ClientMessageEvent::new(32, id, a, [3u32, 0, 0, 0, 0]); // IconicState
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = self.conn.flush();
    }

    /// Dragging our title bar: hand the move to the window manager.
    pub fn drag_panel(&mut self) {
        let Some(id) = self.panel else { return };
        let Ok(Ok(p)) = self.conn.query_pointer(self.root).map(|c| c.reply()) else { return };
        let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        let a = self.atom("_NET_WM_MOVERESIZE");
        // x, y, direction 8 = move, button 1, source 1 = normal app
        let ev = ClientMessageEvent::new(32, id, a, [p.root_x as u32, p.root_y as u32, 8, 1, 1]);
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = self.conn.flush();
    }

    pub fn close_panel(&mut self) {
        if let Some(p) = self.panel.take() {
            let _ = self.conn.destroy_window(p);
            let _ = self.conn.flush();
        }
        self.panel_prev32 = Vec::new();
    }

    pub fn present_panel(&mut self, ui: &crate::ui::Ui) {
        let Some(p) = self.panel else { return };
        if self.panel_prev32 == ui.px {
            return;
        }
        // upload only bands of rows that changed (hover changes a few rows)
        let full = self.panel_prev32.len() != ui.px.len();
        let w = ui.w;
        let max_rows = ((self.max_req.saturating_sub(64)) / (w * 4)).max(1);
        let mut y = 0;
        while y < ui.h {
            let same = |y: usize| !full && self.panel_prev32[y * w..(y + 1) * w] == ui.px[y * w..(y + 1) * w];
            if same(y) {
                y += 1;
                continue;
            }
            let y0 = y;
            while y < ui.h && !same(y) && y - y0 < max_rows {
                y += 1;
            }
            self.buf.clear();
            for &v in &ui.px[y0 * w..y * w] {
                self.buf.extend_from_slice(&[v as u8, (v >> 8) as u8, (v >> 16) as u8, 0]);
            }
            let _ = self.conn.put_image(ImageFormat::Z_PIXMAP, p, self.gc, w as u16, (y - y0) as u16, 0, y0 as i16, 0, self.depth, &self.buf);
        }
        self.panel_prev32.clear();
        self.panel_prev32.extend_from_slice(&ui.px);
        let _ = self.conn.flush();
    }

    /// Resize live (new pixel size).
    pub fn set_scale(&mut self, s: usize) {
        self.scale = s.max(1);
        let (w, h) = ((W * self.scale) as u32, (H * self.scale) as u32);
        let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().width(w).height(h));
        self.prev.clear();
        self.prev_rects.clear();
        self.row_runs.clear();
        let _ = self.conn.flush();
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if (x, y) != self.pos {
            self.pos = (x, y);
            let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().x(x).y(y));
            let _ = self.conn.flush();
        }
    }

    pub fn set_visible(&mut self, v: bool) {
        let _ = if v { self.conn.map_window(self.win) } else { self.conn.unmap_window(self.win) };
        self.prev.clear();
        self.row_runs.clear();
        let _ = self.conn.flush();
    }

    pub fn raise(&mut self) {
        let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        let _ = self.conn.flush();
    }

    pub fn hover_update(&mut self, _cv: &Canvas) {}

    /// True after an Expose: the window needs a full repaint.
    pub fn needs_repaint(&self) -> bool {
        self.prev.is_empty()
    }

    fn atom(&mut self, name: &str) -> u32 {
        if let Some(&a) = self.atoms.get(name) {
            return a;
        }
        let a = self.conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map(|r| r.atom).unwrap_or(0);
        self.atoms.insert(name.to_string(), a);
        a
    }

    fn prop32(&mut self, w: u32, name: &str, ty: impl Into<u32>, len: u32) -> Vec<u32> {
        let a = self.atom(name);
        self.conn
            .get_property(false, w, a, ty.into(), 0, len)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// Global hotkeys (Alt+L/P/S/B/N/F/M/T) and keystroke-cadence events.
    pub fn setup_extras(&mut self, hotkeys: bool, chat: Option<&crate::keys::Shortcut>) {
        let (min, max) = (self.conn.setup().min_keycode, self.conn.setup().max_keycode);
        if let Some(r) = self.conn.get_keyboard_mapping(min, max - min + 1).ok().and_then(|c| c.reply().ok()) {
            let per = r.keysyms_per_keycode.max(1) as usize;
            self.min_keycode = min;
            self.keymap = r.keysyms.chunks(per).map(|c| [c.first().copied().unwrap_or(0), c.get(1).copied().unwrap_or(0)]).collect();
            for (i, chunk) in r.keysyms.chunks(per).enumerate() {
                let kc = min + i as u8;
                let sym = chunk.first().copied().unwrap_or(0);
                if sym == 0xff08 && self.backspace == 0 {
                    self.backspace = kc;
                }
                if hotkeys {
                    for ch in "lpsbnfmt vhr".chars() {
                        if sym == ch as u32 && !self.keys.iter().any(|k| k.1 == ch) {
                            self.keys.push((kc, ch));
                        }
                    }
                }
            }
        }
        // the chat shortcut (any modifiers you like)
        if let Some(k) = chat {
            let sym = k.x11_keysym().unwrap_or(0x20);
            if let Some(i) = self.keymap.iter().position(|s| s[0] == sym || s[1] == sym) {
                let kc = self.min_keycode + i as u8;
                let mut m = 0u16;
                for (on, bit) in [(k.ctrl, ModMask::CONTROL), (k.alt, ModMask::M1), (k.shift, ModMask::SHIFT), (k.sup, ModMask::M4)] {
                    if on {
                        m |= u16::from(bit);
                    }
                }
                self.chat_key = Some((kc, m));
                for extra in [ModMask::from(0u16), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
                    let _ = self.conn.grab_key(false, self.root, ModMask::from(m) | extra, kc, GrabMode::ASYNC, GrabMode::ASYNC);
                }
            }
        }
        for &(kc, _) in &self.keys {
            for extra in [ModMask::from(0u16), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
                let _ = self.conn.grab_key(false, self.root, ModMask::M1 | ModMask::CONTROL | extra, kc, GrabMode::ASYNC, GrabMode::ASYNC);
            }
        }
        // clipboard changes (event driven, no polling)
        if self.conn.extension_information(xfixes::X11_EXTENSION_NAME).ok().flatten().is_some()
            && self.conn.xfixes_query_version(5, 0).ok().and_then(|c| c.reply().ok()).is_some()
        {
            let clip = self.atom("CLIPBOARD");
            let _ = self.conn.xfixes_select_selection_input(self.win, clip, xfixes::SelectionEventMask::SET_SELECTION_OWNER);
        }
        if self.conn.extension_information(xinput::X11_EXTENSION_NAME).ok().flatten().is_some()
            && self.conn.xinput_xi_query_version(2, 2).ok().and_then(|c| c.reply().ok()).is_some()
        {
            let _ = self.conn.xinput_xi_select_events(
                self.root,
                &[xinput::EventMask { deviceid: 1, mask: vec![xinput::XIEventMask::RAW_KEY_PRESS] }],
            );
        }
        let _ = self.conn.flush();
    }

    /// The focused (X11/XWayland) window: outer rect + title.
    pub fn active_window(&mut self) -> Option<(i32, i32, i32, i32, String)> {
        let root = self.root;
        let w = *self.prop32(root, "_NET_ACTIVE_WINDOW", AtomEnum::WINDOW, 1).first()?;
        if w == 0 || w == self.win {
            return None;
        }
        let g = self.conn.get_geometry(w).ok()?.reply().ok()?;
        let tr = self.conn.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
        let ext = self.prop32(w, "_NET_FRAME_EXTENTS", AtomEnum::CARDINAL, 4);
        let (l, r, t, b) = if ext.len() == 4 { (ext[0] as i32, ext[1] as i32, ext[2] as i32, ext[3] as i32) } else { (0, 0, 0, 0) };
        let name_atom = self.atom("_NET_WM_NAME");
        let utf8 = self.atom("UTF8_STRING");
        let title = self
            .conn
            .get_property(false, w, name_atom, utf8, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).to_string())
            .unwrap_or_default();
        Some((tr.dst_x as i32 - l, tr.dst_y as i32 - t, g.width as i32 + l + r, g.height as i32 + t + b, title))
    }

    /// Tile visible windows of the current desktop into halves / thirds / a grid.
    pub fn tile(&mut self, wa: (i32, i32, i32, i32)) -> usize {
        let root = self.root;
        let list = self.prop32(root, "_NET_CLIENT_LIST", AtomEnum::WINDOW, 1024);
        let desk = self.prop32(root, "_NET_CURRENT_DESKTOP", AtomEnum::CARDINAL, 1).first().copied();
        let normal = self.atom("_NET_WM_WINDOW_TYPE_NORMAL");
        let hidden = self.atom("_NET_WM_STATE_HIDDEN");
        let mut wins = Vec::new();
        for w in list {
            if w == self.win {
                continue;
            }
            let ty = self.prop32(w, "_NET_WM_WINDOW_TYPE", AtomEnum::ATOM, 8);
            if !ty.is_empty() && !ty.contains(&normal) {
                continue;
            }
            if self.prop32(w, "_NET_WM_STATE", AtomEnum::ATOM, 16).contains(&hidden) {
                continue;
            }
            let d = self.prop32(w, "_NET_WM_DESKTOP", AtomEnum::CARDINAL, 1).first().copied();
            if let (Some(cur), Some(d)) = (desk, d) {
                if d != cur && d != 0xFFFF_FFFF {
                    continue;
                }
            }
            wins.push(w);
        }
        let n = wins.len();
        if n == 0 {
            return 0;
        }
        let (cols, rows) = match n {
            1 => (1, 1),
            2 => (2, 1),
            3 => (3, 1),
            _ => {
                let c = (n as f32).sqrt().ceil() as usize;
                (c, n.div_ceil(c))
            }
        };
        let state = self.atom("_NET_WM_STATE");
        let mv = self.atom("_NET_MOVERESIZE_WINDOW");
        let (mh, mvv) = (self.atom("_NET_WM_STATE_MAXIMIZED_HORZ"), self.atom("_NET_WM_STATE_MAXIMIZED_VERT"));
        let (cw, ch) = (wa.2 / cols as i32, wa.3 / rows as i32);
        for (i, &w) in wins.iter().enumerate() {
            let (cx, cy) = ((i % cols) as i32, (i / cols) as i32);
            let ext = self.prop32(w, "_NET_FRAME_EXTENTS", AtomEnum::CARDINAL, 4);
            let (l, r, t, b) = if ext.len() == 4 { (ext[0] as i32, ext[1] as i32, ext[2] as i32, ext[3] as i32) } else { (0, 0, 0, 0) };
            let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            let un = ClientMessageEvent::new(32, w, state, [0, mh, mvv, 2, 0]);
            let _ = self.conn.send_event(false, root, mask, un);
            let flags = 1 | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (2 << 12);
            let data = [
                flags,
                (wa.0 + cx * cw) as u32,
                (wa.1 + cy * ch) as u32,
                (cw - l - r).max(50) as u32,
                (ch - t - b).max(50) as u32,
            ];
            let _ = self.conn.send_event(false, root, mask, ClientMessageEvent::new(32, w, mv, data));
        }
        let _ = self.conn.flush();
        n
    }

    pub fn warp(&mut self, x: i32, y: i32) {
        let _ = self.conn.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x as i16, y as i16);
        let _ = self.conn.flush();
    }

    /// Full-screen translucent "twilight" dim, click-through. Needs a compositor.
    pub fn set_dim(&mut self, on: bool) -> bool {
        if !on {
            if let Some((w, cmap)) = self.overlay.take() {
                let _ = self.conn.destroy_window(w);
                let _ = self.conn.free_colormap(cmap);
                let _ = self.conn.flush();
            }
            return true;
        }
        if self.overlay.is_some() {
            return true;
        }
        let cm = self.atom(&format!("_NET_WM_CM_S{}", self.screen_num));
        let owner = self.conn.get_selection_owner(cm).ok().and_then(|c| c.reply().ok()).map(|r| r.owner).unwrap_or(0);
        if owner == 0 {
            return false; // no compositor: an ARGB window would just be black
        }
        let visual = self
            .screen
            .allowed_depths
            .iter()
            .find(|d| d.depth == 32)
            .and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR))
            .map(|v| v.visual_id);
        let Some(visual) = visual else { return false };
        let (Ok(w), Ok(cmap)) = (self.conn.generate_id(), self.conn.generate_id()) else { return false };
        let _ = self.conn.create_colormap(ColormapAlloc::NONE, cmap, self.root, visual);
        let (sw, sh) = self.screen_wh;
        let _ = self.conn.create_window(
            32,
            w,
            self.root,
            0,
            0,
            sw as u16,
            sh as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .background_pixel(0x9a12_0828) // premultiplied ARGB: deep violet twilight
                .border_pixel(0)
                .colormap(cmap)
                .override_redirect(1),
        );
        let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[]);
        let _ = self.conn.map_window(w);
        let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        let _ = self.conn.flush();
        self.overlay = Some((w, cmap));
        true
    }

    // ---------------------------------------------------------- clipboard

    /// A selection conversion arrived: TARGETS first, then the text itself.
    fn on_selection(&mut self, prop: u32, target: u32, time: u32) -> Option<String> {
        if prop == 0 || self.clip_wait == 0 {
            self.clip_wait = 0;
            return None;
        }
        let r = self.conn.get_property(true, self.win, prop, AtomEnum::ANY, 0, 256 * 1024 / 4).ok()?.reply().ok()?;
        let targets = self.atom("TARGETS");
        if target == targets {
            let list: Vec<u32> = r.value32().map(|v| v.collect()).unwrap_or_default();
            // password managers mark secrets: never look at those
            for secret in ["x-kde-passwordManagerHint", "PASSWORD"] {
                let a = self.atom(secret);
                if a != 0 && list.contains(&a) {
                    self.clip_wait = 0;
                    return None;
                }
            }
            let utf8 = self.atom("UTF8_STRING");
            let want = if list.contains(&utf8) { utf8 } else if list.contains(&u32::from(AtomEnum::STRING)) { AtomEnum::STRING.into() } else { 0 };
            if want == 0 {
                self.clip_wait = 0;
                return None;
            }
            let clip = self.atom("CLIPBOARD");
            let _ = self.conn.convert_selection(self.win, clip, want, prop, time);
            let _ = self.conn.flush();
            self.clip_wait = 2;
            return None;
        }
        self.clip_wait = 0;
        let incr = self.atom("INCR");
        if r.type_ == incr || r.bytes_after > 0 {
            return None; // huge: not interesting
        }
        let t = String::from_utf8_lossy(&r.value).to_string();
        (!t.trim().is_empty()).then_some(t)
    }

    /// Put text on the clipboard ourselves (no xclip / wl-copy needed).
    pub fn set_clipboard(&mut self, text: &str) {
        let clip = self.atom("CLIPBOARD");
        self.clip_own = Some(text.as_bytes().to_vec());
        let _ = self.conn.set_selection_owner(self.win, clip, x11rb::CURRENT_TIME);
        let _ = self.conn.flush();
    }

    fn serve_selection(&mut self, e: SelectionRequestEvent) {
        let targets = self.atom("TARGETS");
        let utf8 = self.atom("UTF8_STRING");
        let text_atom = self.atom("TEXT");
        let string: u32 = AtomEnum::STRING.into();
        let prop = if e.property == 0 { e.target } else { e.property };
        let mut ok = false;
        if let Some(data) = &self.clip_own {
            if e.target == targets {
                let _ = self.conn.change_property32(PropMode::REPLACE, e.requestor, prop, AtomEnum::ATOM, &[targets, utf8, string, text_atom]);
                ok = true;
            } else if e.target == utf8 || e.target == string || e.target == text_atom {
                let ty = if e.target == string { string } else { utf8 };
                let _ = self.conn.change_property8(PropMode::REPLACE, e.requestor, prop, ty, data);
                ok = true;
            }
        }
        let ev = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: if ok { prop } else { x11rb::NONE },
        };
        let _ = self.conn.send_event(false, e.requestor, EventMask::NO_EVENT, ev);
        let _ = self.conn.flush();
    }

    // ---------------------------------------------------------- sprites (laser, ball)

    /// Show sprite `k` centred at a screen point, or hide it.
    pub fn sprite(&mut self, k: usize, at: Option<(i32, i32)>, cv: &Canvas, input: bool) {
        let Some((x, y)) = at else {
            if let Some(sp) = &mut self.sprites[k] {
                if sp.mapped {
                    sp.mapped = false;
                    let _ = self.conn.unmap_window(sp.id);
                    let _ = self.conn.flush();
                }
            }
            return;
        };
        let (w, h) = (cv.w as u16, cv.h as u16);
        if self.sprites[k].as_ref().map(|s| (s.w, s.h) != (w, h)).unwrap_or(true) {
            if let Some(old) = self.sprites[k].take() {
                let _ = self.conn.destroy_window(old.id);
            }
            let Ok(id) = self.conn.generate_id() else { return };
            let mask = if input { EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION } else { EventMask::NO_EVENT };
            let _ = self.conn.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                id,
                self.root,
                0,
                0,
                w,
                h,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().override_redirect(1).background_pixmap(x11rb::NONE).event_mask(mask),
            );
            if self.has_shape {
                let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::UNSORTED, id, 0, 0, &[]);
                if !input {
                    let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[]);
                }
            }
            self.sprites[k] = Some(Sprite { id, w, h, prev: Vec::new(), pos: (i32::MIN, 0), mapped: false });
        }
        let Some(sp) = &mut self.sprites[k] else { return };
        let id = sp.id;
        let pos = (x - w as i32 / 2, y - h as i32 / 2);
        if pos != sp.pos {
            sp.pos = pos;
            let _ = self.conn.configure_window(id, &ConfigureWindowAux::new().x(pos.0).y(pos.1).stack_mode(StackMode::ABOVE));
        }
        if sp.prev != cv.px || !sp.mapped {
            if self.has_shape {
                let runs: Vec<Vec<(i32, i32)>> = (0..cv.h).map(|y| row_runs(&cv.px, cv.w, y, cv.h)).collect();
                let rows: Vec<&[(i32, i32)]> = runs.iter().map(|r| r.as_slice()).collect();
                let rects = runs_to_rects(&rows);
                let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, id, 0, 0, &rects);
            }
            if !sp.mapped {
                sp.mapped = true;
                let _ = self.conn.map_window(id);
            }
            self.buf.clear();
            for &c in &cv.px {
                let v = rgba(c);
                self.buf.extend_from_slice(&[v[2], v[1], v[0], 0]);
            }
            let _ = self.conn.put_image(ImageFormat::Z_PIXMAP, id, self.gc, w, h, 0, 0, 0, self.depth, &self.buf);
            sp.prev.clear();
            sp.prev.extend_from_slice(&cv.px);
        }
        let _ = self.conn.flush();
    }

    // ---------------------------------------------------------- "Tell Poko…" bar

    pub fn bar_scale(&self) -> f32 {
        self.panel_scale()
    }

    /// The chat window: made `max_h` tall once and clipped (SHAPE) to the
    /// height it needs, so growing never asks the window manager to resize
    /// (that round trip each frame was the stutter). `h` = first height.
    pub fn open_bar(&mut self, w: usize, h0: usize, max_h: usize, s: f32) {
        if self.bar.is_some() {
            return;
        }
        let h = max_h;
        let Ok(id) = self.conn.generate_id() else { return };
        let wa = self.work_area();
        let x = wa.0 + (wa.2 - w as i32) / 2;
        let y = wa.1 + wa.3 / 4;
        let _ = self.conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            id,
            self.root,
            x as i16,
            y as i16,
            w as u16,
            h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            // A window the window manager manages (not override-redirect): on
            // Wayland, XWayland can only give the keyboard to a window the
            // compositor has focused, so a self-grabbing popup typed into
            // whatever app was focused instead.
            &CreateWindowAux::new()
                .background_pixel(0xfbfbfd)
                .event_mask(EventMask::KEY_PRESS | EventMask::BUTTON_PRESS | EventMask::EXPOSURE | EventMask::FOCUS_CHANGE),
        );
        self.round_corners(id, w, h, s);
        let utf8 = self.atom("UTF8_STRING");
        let net_name = self.atom("_NET_WM_NAME");
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Poko chat");
        let _ = self.conn.change_property8(PropMode::REPLACE, id, net_name, utf8, "Poko chat".as_bytes());
        let _ = self.conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"poko-chat\0Poko\0");
        self.put_icon(id);
        // a borderless dialog, kept above, out of the taskbar and switcher
        let (wtype, dialog) = (self.atom("_NET_WM_WINDOW_TYPE"), self.atom("_NET_WM_WINDOW_TYPE_DIALOG"));
        let _ = self.conn.change_property32(PropMode::REPLACE, id, wtype, AtomEnum::ATOM, &[dialog]);
        let state = self.atom("_NET_WM_STATE");
        let st: Vec<u32> = ["_NET_WM_STATE_ABOVE", "_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"].iter().map(|a| self.atom(a)).collect();
        let _ = self.conn.change_property32(PropMode::REPLACE, id, state, AtomEnum::ATOM, &st);
        let motif = self.atom("_MOTIF_WM_HINTS");
        let _ = self.conn.change_property32(PropMode::REPLACE, id, motif, motif, &[2, 0, 0, 0, 0]); // no decorations
        // where it goes (user-specified position), and that it takes input
        let mut hints = [0u32; 18];
        hints[0] = 1 | 16 | 32; // USPosition | PMinSize | PMaxSize
        hints[1] = x as u32;
        hints[2] = y as u32;
        hints[5] = w as u32;
        hints[6] = h as u32;
        hints[7] = w as u32;
        hints[8] = h as u32;
        let _ = self.conn.change_property32(PropMode::REPLACE, id, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &hints);
        let _ = self.conn.change_property32(PropMode::REPLACE, id, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, 1, 0, 0, 0, 0, 0, 0, 0]);
        let _ = self.conn.map_window(id);
        let _ = self.conn.configure_window(id, &ConfigureWindowAux::new().x(x).y(y).stack_mode(StackMode::ABOVE));
        self.activate(id);
        let _ = self.conn.flush();
        self.bar = Some(id);
        self.bar_size = (w, 0);
        self.set_bar_height(w, h0, s);
        self.bar_grabbed = false;
        self.bar_tries = 0;
        self.bar_opened = Instant::now();
        self.bar_prev32.clear();
        self.grab_bar_keyboard();
    }

    /// Ask the window manager to focus a window (as a pager request, which
    /// KWin's focus-stealing prevention lets through), and focus it ourselves.
    fn activate(&mut self, id: u32) {
        let active = self.atom("_NET_ACTIVE_WINDOW");
        let ev = ClientMessageEvent::new(32, id, active, [2u32, x11rb::CURRENT_TIME, 0, 0, 0]);
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = self.conn.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME);
    }

    fn round_corners(&mut self, id: u32, w: usize, h: usize, s: f32) {
        self.round_rect(id, w, h, (18.0 * s) as i32);
    }

    fn round_rect(&mut self, id: u32, w: usize, h: usize, r: i32) {
        if !self.has_shape {
            return;
        }
        let rects: Vec<Rectangle> = (0..h as i32)
            .map(|yy| {
                let (x0, wd) = crate::menu::corner_inset(w as i32, h as i32, r, yy);
                Rectangle { x: x0 as i16, y: yy as i16, width: wd as u16, height: 1 }
            })
            .collect();
        let _ = self.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, ClipOrdering::YX_BANDED, id, 0, 0, &rects);
    }

    /// The chat grew or shrank: only its shape changes (same top edge).
    pub fn set_bar_height(&mut self, w: usize, h: usize, s: f32) {
        let Some(id) = self.bar else { return };
        if self.bar_size == (w, h) {
            return;
        }
        self.bar_size = (w, h);
        self.round_corners(id, w, h, s);
        let _ = self.conn.flush();
    }

    fn grab_bar_keyboard(&mut self) {
        let Some(id) = self.bar else { return };
        if self.bar_grabbed {
            return;
        }
        // No XGrabKeyboard: an active grab steals every key from other X
        // (XWayland) apps until it ends. Ask the window manager to focus us,
        // a few times, and treat FocusIn as "typing comes here".
        self.bar_tries += 1;
        if self.bar_tries <= 12 && self.bar_tries % 3 == 0 {
            self.activate(id);
        }
        let focused = self.conn.get_input_focus().ok().and_then(|c| c.reply().ok()).map(|r| r.focus == id).unwrap_or(false);
        self.bar_grabbed = focused;
        let _ = self.conn.flush();
    }

    /// Upload the rows (of the top `h`) that changed since the last frame.
    pub fn present_bar(&mut self, ui: &crate::ui::Ui, h: usize) {
        let Some(id) = self.bar else { return };
        if !self.bar_grabbed {
            self.grab_bar_keyboard();
        }
        let (w, h) = (ui.w, h.min(ui.h));
        if self.bar_prev32.len() != ui.px.len() {
            self.bar_prev32 = vec![u32::MAX; ui.px.len()];
        }
        let max_rows = ((self.max_req.saturating_sub(64)) / (w * 4)).max(1);
        let mut y = 0;
        let mut sent = false;
        while y < h {
            let same = |y: usize| self.bar_prev32[y * w..(y + 1) * w] == ui.px[y * w..(y + 1) * w];
            if same(y) {
                y += 1;
                continue;
            }
            let y0 = y;
            while y < h && !same(y) && y - y0 < max_rows {
                y += 1;
            }
            self.buf.clear();
            for &v in &ui.px[y0 * w..y * w] {
                self.buf.extend_from_slice(&[v as u8, (v >> 8) as u8, (v >> 16) as u8, 0]);
            }
            let _ = self.conn.put_image(ImageFormat::Z_PIXMAP, id, self.gc, w as u16, (y - y0) as u16, 0, y0 as i16, 0, self.depth, &self.buf);
            self.bar_prev32[y0 * w..y * w].copy_from_slice(&ui.px[y0 * w..y * w]);
            sent = true;
        }
        if sent {
            let _ = self.conn.flush();
        }
    }

    /// The compositor never let us have the keyboard (some Wayland desktops).
    pub fn bar_failed(&self) -> bool {
        self.bar.is_some() && !self.bar_grabbed && self.bar_tries > 12
    }

    pub fn close_bar(&mut self) {
        if let Some(id) = self.bar.take() {
            let _ = self.conn.destroy_window(id);
            let _ = self.conn.flush();
        }
        self.bar_prev32 = Vec::new();
        self.bar_size = (0, 0);
    }

    /// Keycode + modifiers -> a key for the bar (US-style keymap lookup).
    fn translate_key(&self, kc: u8, state: u16) -> Option<crate::brain::Key> {
        use crate::brain::Key;
        let syms = *self.keymap.get(kc.checked_sub(self.min_keycode)? as usize)?;
        let shift = state & u16::from(ModMask::SHIFT) != 0;
        let lock = state & u16::from(ModMask::LOCK) != 0;
        let ctrl = state & u16::from(ModMask::CONTROL) != 0;
        let base = syms[0];
        let letter = (0x61..=0x7a).contains(&base);
        let sym = if (shift ^ (lock && letter)) && syms[1] != 0 { syms[1] } else { base };
        if ctrl {
            return match base {
                0x75 => Some(Key::ClearLine),
                0x77 | 0xff08 => Some(Key::DeleteWord),
                0x76 => Some(Key::Paste(String::new())),
                0x63 | 0x67 => Some(Key::Esc),
                _ => None,
            };
        }
        Some(match sym {
            0xff08 => Key::Back,
            0xff09 => Key::Tab,
            0xff0d | 0xff8d => Key::Enter,
            0xff1b => Key::Esc,
            0xff52 => Key::Up,
            0xff54 => Key::Down,
            0xff51 => Key::Left,
            0xff53 => Key::Right,
            0x20..=0x7e | 0xa0..=0xff => Key::Char(char::from_u32(sym)?),
            0x0100_0000..=0x0110_ffff => Key::Char(char::from_u32(sym - 0x0100_0000)?),
            _ => return None,
        })
    }

    // ---------------------------------------------------------- the world: window tops

    /// Top edges of visible windows (unobstructed parts), as walkable platforms.
    pub fn platforms(&mut self) -> Vec<crate::brain::Plat> {
        let root = self.root;
        let list = self.prop32(root, "_NET_CLIENT_LIST_STACKING", AtomEnum::WINDOW, 1024);
        if list.is_empty() {
            return Vec::new();
        }
        let desk = self.prop32(root, "_NET_CURRENT_DESKTOP", AtomEnum::CARDINAL, 1).first().copied();
        let (a_type, a_state, a_desk, a_frame, a_gtk) = (
            self.atom("_NET_WM_WINDOW_TYPE"),
            self.atom("_NET_WM_STATE"),
            self.atom("_NET_WM_DESKTOP"),
            self.atom("_NET_FRAME_EXTENTS"),
            self.atom("_GTK_FRAME_EXTENTS"),
        );
        let okty = [self.atom("_NET_WM_WINDOW_TYPE_NORMAL"), self.atom("_NET_WM_WINDOW_TYPE_DIALOG"), self.atom("_NET_WM_WINDOW_TYPE_UTILITY")];
        let hidden = self.atom("_NET_WM_STATE_HIDDEN");
        let full = self.atom("_NET_WM_STATE_FULLSCREEN");
        // pipeline every request, then read the replies (one round trip in total)
        let c = &self.conn;
        let mut pend = Vec::new();
        for &w in &list {
            if w == self.win || Some(w) == self.panel {
                continue;
            }
            pend.push((
                w,
                c.get_property(false, w, a_type, AtomEnum::ATOM, 0, 8).ok(),
                c.get_property(false, w, a_state, AtomEnum::ATOM, 0, 16).ok(),
                c.get_property(false, w, a_desk, AtomEnum::CARDINAL, 0, 1).ok(),
                c.get_property(false, w, a_frame, AtomEnum::CARDINAL, 0, 4).ok(),
                c.get_property(false, w, a_gtk, AtomEnum::CARDINAL, 0, 4).ok(),
                c.get_geometry(w).ok(),
                c.translate_coordinates(w, root, 0, 0).ok(),
                c.get_window_attributes(w).ok(),
            ));
        }
        let v32 = |r: Option<GetPropertyReply>| -> Vec<u32> { r.and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default() };
        // (x, y, w, h, id, platform?) bottom to top
        let mut rects: Vec<(i32, i32, i32, i32, u32, bool)> = Vec::new();
        for (w, ty, st, dk, fr, gtk, geo, tr, attr) in pend {
            let ty = v32(ty.and_then(|c| c.reply().ok()));
            let st = v32(st.and_then(|c| c.reply().ok()));
            let dk = v32(dk.and_then(|c| c.reply().ok()));
            let fr = v32(fr.and_then(|c| c.reply().ok()));
            let gtk = v32(gtk.and_then(|c| c.reply().ok()));
            let (Some(g), Some(t), Some(a)) = (geo.and_then(|c| c.reply().ok()), tr.and_then(|c| c.reply().ok()), attr.and_then(|c| c.reply().ok())) else { continue };
            if a.map_state != MapState::VIEWABLE || st.contains(&hidden) {
                continue;
            }
            if let (Some(cur), Some(&d)) = (desk, dk.first()) {
                if d != cur && d != 0xFFFF_FFFF {
                    continue;
                }
            }
            let (l, r, tp, b) = if fr.len() == 4 { (fr[0] as i32, fr[1] as i32, fr[2] as i32, fr[3] as i32) } else { (0, 0, 0, 0) };
            let (gl, gr, gt, gb) = if gtk.len() == 4 { (gtk[0] as i32, gtk[1] as i32, gtk[2] as i32, gtk[3] as i32) } else { (0, 0, 0, 0) };
            let x = t.dst_x as i32 - l + gl;
            let y = t.dst_y as i32 - tp + gt;
            let ww = g.width as i32 + l + r - gl - gr;
            let hh = g.height as i32 + tp + b - gt - gb;
            if ww < 80 || hh < 40 {
                continue;
            }
            let walkable = (ty.is_empty() || ty.iter().any(|t| okty.contains(t))) && !st.contains(&full);
            rects.push((x, y, ww, hh, w, walkable));
        }
        crate::brain::top_edges(&rects)
    }

    /// Global mouse position (root coordinates).
    pub fn pointer(&mut self) -> Option<(i32, i32)> {
        let r = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some((r.root_x as i32, r.root_y as i32))
    }

    /// Seconds since the user last touched keyboard/mouse, if we can know.
    pub fn idle_secs(&mut self) -> Option<f64> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").map(|s| s == "wayland").unwrap_or(false);
        if wayland {
            // XWayland only sees X11 input, so ask the compositor instead (GNOME / Mutter).
            return gnome_idle();
        }
        if !self.has_xss {
            return None;
        }
        let r = self.conn.screensaver_query_info(self.root).ok()?.reply().ok()?;
        Some(r.ms_since_user_input as f64 / 1000.0)
    }
}

/// Opaque pixels -> horizontal runs, merged vertically into bands (YX-banded order).
fn rect_key(r: &[Rectangle]) -> Vec<(i16, i16, u16, u16)> {
    r.iter().map(|r| (r.x, r.y, r.width, r.height)).collect()
}


fn row_runs(px: &[u8], w: usize, y: usize, h: usize) -> Vec<(i32, i32)> {
    let mut runs = Vec::new();
    if y >= h || px.len() < (y + 1) * w {
        return runs;
    }
    let row = &px[y * w..(y + 1) * w];
    let mut x = 0;
    while x < w {
        if row[x] != b'.' {
            let x0 = x;
            while x < w && row[x] != b'.' {
                x += 1;
            }
            runs.push((x0 as i32, (x - x0) as i32));
        } else {
            x += 1;
        }
    }
    runs
}

fn union(a: &[(i32, i32)], b: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut all: Vec<(i32, i32)> = a.iter().chain(b.iter()).map(|&(x, w)| (x, x + w)).collect();
    all.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::new();
    for (s, e) in all {
        if let Some(last) = out.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        out.push((s, e));
    }
    out.into_iter().map(|(s, e)| (s, e - s)).collect()
}

#[allow(dead_code)]
fn intersect(a: &[(i32, i32)], b: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (a0, a1) = (a[i].0, a[i].0 + a[i].1);
        let (b0, b1) = (b[j].0, b[j].0 + b[j].1);
        let (s, e) = (a0.max(b0), a1.min(b1));
        if e > s {
            out.push((s, e - s));
        }
        if a1 < b1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Merge identical consecutive rows of runs into YX-banded rectangles.
fn runs_to_rects(rows: &[&[(i32, i32)]]) -> Vec<Rectangle> {
    let mut rects: Vec<Rectangle> = Vec::new();
    let mut band_start = 0usize;
    let mut prev: Option<&[(i32, i32)]> = None;
    for (y, &runs) in rows.iter().enumerate() {
        if !runs.is_empty() && prev == Some(runs) {
            for r in &mut rects[band_start..] {
                r.height += 1;
            }
        } else {
            band_start = rects.len();
            for &(x0, w) in runs {
                rects.push(Rectangle { x: x0 as i16, y: y as i16, width: w as u16, height: 1 });
            }
        }
        prev = Some(runs);
    }
    rects
}

#[allow(dead_code)]
fn shape_rects(px: &[u8], w: usize, h: usize) -> Vec<Rectangle> {
    let mut rects: Vec<Rectangle> = Vec::new();
    let mut prev_runs: Vec<(i32, i32)> = Vec::new();
    let mut band_start = 0usize;
    for y in 0..h {
        let row = &px[y * w..(y + 1) * w];
        let mut runs = Vec::new();
        let mut x = 0;
        while x < w {
            if row[x] != b'.' {
                let x0 = x;
                while x < w && row[x] != b'.' {
                    x += 1;
                }
                runs.push((x0 as i32, (x - x0) as i32));
            } else {
                x += 1;
            }
        }
        if !runs.is_empty() && runs == prev_runs {
            for r in &mut rects[band_start..] {
                r.height += 1;
            }
        } else {
            band_start = rects.len();
            for &(x0, rw) in &runs {
                rects.push(Rectangle { x: x0 as i16, y: y as i16, width: rw as u16, height: 1 });
            }
        }
        prev_runs = runs;
    }
    rects
}

fn gnome_idle() -> Option<f64> {
    let out = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Mutter.IdleMonitor",
            "--object-path",
            "/org/gnome/Mutter/IdleMonitor/Core",
            "--method",
            "org.gnome.Mutter.IdleMonitor.GetIdletime",
        ])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let n: String = s.split("uint64").nth(1)?.chars().filter(|c| c.is_ascii_digit()).collect();
    n.parse::<f64>().ok().map(|ms| ms / 1000.0)
}
