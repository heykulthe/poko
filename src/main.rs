//! Poko — a tiny low-poly pixel cat that lives in the bottom-right corner of
//! your screen and pesters you into taking breaks.

mod art;
mod brain;
mod cat;
mod sound;
mod store;
mod text;
mod ui;
mod telemetry;
mod utils;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Window;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac::Window;

use brain::{now_secs, Brain, Fx, FPS};
use std::time::{Duration, Instant};

pub enum Ev {
    Down { btn: u8, x: i32, y: i32, rx: i32, ry: i32 },
    Up { btn: u8 },
    Motion { x: i32, y: i32, rx: i32, ry: i32 },
    Scroll { x: i32, y: i32 },
    Hotkey(char),
    Key { backspace: bool },
    PanelDown { x: i32, y: i32 },
    PanelMotion { x: i32, y: i32 },
    PanelScroll { up: bool },
    PanelClosed,
}

/// Pick a pixel size from the usable screen height: 1080p -> 4, 1440p -> 5...
pub fn auto_scale(screen_h: i32) -> usize {
    // about a tenth of the screen height
    ((screen_h as f32 / 480.0).round() as usize).clamp(2, 6)
}

const HELP: &str = "poko - a tiny pixel cat that makes you take breaks

USAGE: poko [--test] [--reset] [--coat grey|orange|black|arcane] [--sheet FILE.png]
       poko watch -- <command...>     run a command; Poko naps, then celebrates or hisses
       poko watch --port <n>          Poko tells you when localhost:<n> comes up
       poko panel                     open the control panel (starts Poko if needed)
       poko say <text>                make Poko say something
       poko do <action>               trigger anything (bind to a keyboard shortcut!),
                                      e.g. laser, fish, magic, ocr, thought, scroll, tile,
                                      focus, breathe, stretch, hex, gremlin, noise

  --test     breaks every ~1 minute, 30s long (to try things out)
  --reset    forget stats and position, then start
  --sheet F  render a sprite sheet of all of Poko's poses to F (PNG)

Left click = pet, double click = boop, drag = carry Poko around,
right click (or ctrl+click on macOS) = menu.
Config: ";

fn tz_offset() -> i64 {
    // `date +%z` -> "+0530". Good enough and avoids a timezone database.
    let out = std::process::Command::new("date").arg("+%z").output();
    let Ok(out) = out else { return 0 };
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.len() != 5 {
        return 0;
    }
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let h: i64 = s[1..3].parse().unwrap_or(0);
    let m: i64 = s[3..5].parse().unwrap_or(0);
    sign * (h * 3600 + m * 60)
}

/// One Poko at a time: hold a unix socket; a stale one is cleaned up.
fn single_instance() -> Option<std::os::unix::net::UnixListener> {
    use std::os::unix::net::{UnixListener, UnixStream};
    let path = socket_path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    match UnixListener::bind(&path) {
        Ok(l) => Some(l),
        Err(_) => {
            if UnixStream::connect(&path).is_ok() {
                None
            } else {
                let _ = std::fs::remove_file(&path);
                UnixListener::bind(&path).ok()
            }
        }
    }
}

fn sheet(path: &str) {
    let names = [
        "idle", "loaf", "side sit", "walk", "stretch", "sleep", "happy", "purr", "meow", "attention", "scratch",
        "groom", "yawn", "eat", "crouch", "pounce", "treat", "boop", "grumpy", "hiss", "dangle", "knead", "belly up",
        "sneeze", "chew", "look up", "plead", "love", "angry", "unimpressed", "surprised", "bread loaf",
        "curious", "hop", "dance", "doze", "sniff", "peekaboo", "shy", "sad", "startle", "wave",
    ];
    let (cw, ch) = (64i32, 68i32);
    let cols = 8;
    let rows = names.len().div_ceil(cols) as i32;
    let d = 4;
    let mut big = art::Canvas::new((cw * cols as i32) as usize, (ch * rows) as usize, d);
    big.px.fill(b'm');
    for (i, n) in names.iter().enumerate() {
        let (ox, oy) = ((i % cols) as i32 * cw, (i / cols) as i32 * ch);
        let mut p = Brain::demo_pose(n, 0);
        p.dog = art::is_dog();
        let ground = oy + if *n == "dangle" { ch - 10 } else { ch - 4 };
        let cx = ox + 36;
        if *n == "eat" {
            art::draw_bowl(&mut big, cx - 28, ground + 1, 5);
        }
        if *n == "crouch" || *n == "pounce" {
            big.blit(&art::sprites().yarn[0], cx - 32, ground - 5);
        }
        cat::draw(&mut big, &p, cx, ground);
        if *n == "treat" {
            big.blit(&art::sprites().fish, cx - 4, ground - 24);
        }
        art::draw_text(&mut big, n, ox + 2, oy + 2, b'q');
    }
    let rgba = art::canvas_rgba(&big, 1, Some([0xf7, 0xf3, 0xee, 255]));
    std::fs::write(path, art::png(big.w, big.h, &rgba)).expect("write png");
    println!("wrote {path}");
}

fn socket_path() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(store::cache_dir)
        .join("poko.sock")
}

/// Send one line to a running Poko (if any).
fn ipc_send(line: &str) -> bool {
    use std::io::Write;
    match std::os::unix::net::UnixStream::connect(socket_path()) {
        Ok(mut s) => s.write_all(format!("{line}\n").as_bytes()).is_ok(),
        Err(_) => false,
    }
}

/// `poko watch -- cmd...` / `poko watch --port N` / `poko say text`
fn cli(args: &[String]) -> Option<i32> {
    match args.first().map(|s| s.as_str()) {
        Some("watch") => {
            if let Some(i) = args.iter().position(|a| a == "--port") {
                let port: u16 = args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(3000);
                ipc_send(&format!("port wait {port}"));
                eprintln!("poko: waiting for localhost:{port} ...");
                loop {
                    if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                        ipc_send(&format!("port up {port}"));
                        eprintln!("poko: port {port} is up");
                        return Some(0);
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            let cmd: Vec<&String> = args.iter().skip(1).skip_while(|a| *a == "--").collect();
            if cmd.is_empty() {
                eprintln!("usage: poko watch -- <command> [args]   |   poko watch --port <n>");
                return Some(2);
            }
            let label = cmd.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
            ipc_send(&format!("watch start {label}"));
            let code = std::process::Command::new(cmd[0])
                .args(&cmd[1..])
                .status()
                .map(|s| s.code().unwrap_or(1))
                .unwrap_or(127);
            ipc_send(&format!("watch {code} {label}"));
            Some(code)
        }
        Some("do") => {
            let what = args.get(1).cloned().unwrap_or_default();
            if what.is_empty() || !ipc_send(&format!("do {what}")) {
                eprintln!("usage: poko do <laser|fish|feather|hide|box|catnip|yarn|feed|tuna|treat|water|brush|bath|highfive|blink|break|focus|unfocus|breathe|stretch|eyegym|drank|magic|ocr|thought|scroll|stash|screenshots|tile|noise|hex|gremlin|size|stats|talk|quiet|quit>  (Poko must be running)");
                return Some(1);
            }
            Some(0)
        }
        Some("panel") => {
            if !ipc_send("do panel") {
                // not running yet: start Poko with her panel open
                let exe = std::env::current_exe().unwrap_or_else(|_| "poko".into());
                let _ = std::process::Command::new(exe).arg("--panel").spawn();
            }
            Some(0)
        }
        Some("say") => {
            let text = args[1..].join(" ");
            if !ipc_send(&format!("say {text}")) {
                eprintln!("poko isn't running");
                return Some(1);
            }
            Some(0)
        }
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli(&args) {
        std::process::exit(code);
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{HELP}{}", store::config_dir().join("config.txt").display());
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("poko {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--coat") {
        art::set_coat(args.get(i + 1).map(|s| s.as_str()).unwrap_or("grey"));
    }
    if args.iter().any(|a| a == "--dog") {
        art::set_dog(true);
    }
    if let Some(i) = args.iter().position(|a| a == "--style") {
        art::set_style(args.get(i + 1).map(|s| s.as_str()).unwrap_or("comic"));
    }
    if let Some(i) = args.iter().position(|a| a == "--sheet") {
        sheet(args.get(i + 1).map(|s| s.as_str()).unwrap_or("poko-sheet.png"));
        return;
    }
    if args.iter().any(|a| a == "--reset") {
        let _ = std::fs::remove_file(store::config_dir().join("state.txt"));
    }

    let listener = match single_instance() {
        Some(l) => l,
        None => {
            eprintln!("Poko is already running. =^.^=");
            return;
        }
    };
    let _ = listener.set_nonblocking(true);

    let mut cfg = store::Config::load();
    if !args.iter().any(|a| a == "--coat") {
        art::set_coat(&cfg.coat);
    }
    if args.iter().any(|a| a == "--test") {
        cfg.break_every_min = 1.0;
        cfg.break_every_max = 1.2;
        cfg.break_length = 0.5;
    }
    let st = store::State::load();

    let mut win = match Window::new(if st.scale > 0 { st.scale } else { cfg.scale }) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("poko: {e}");
            std::process::exit(1);
        }
    };
    win.setup_extras(cfg.hotkeys);
    let scale = win.scale();
    let mut s_live = scale;
    let now = now_secs();
    let mut sounds = sound::Sounds::new(store::cache_dir(), cfg.volume);
    let telemetry_on = cfg.telemetry;
    let mut brain = Brain::new(cfg, st, scale, win.work_area(), now);
    brain.tz_offset = tz_offset();
    let tz = brain.tz_offset;
    let (tx, rx) = std::sync::mpsc::channel::<utils::JobResult>();
    let mut tele = telemetry::Telemetry::new();

    // window position shown vs. where the brain wants it: glide at up to 60 fps
    let mut shown = brain.win;
    let mut target = brain.win;
    win.move_to(shown.0, shown.1);

    let mut cv = art::Canvas::new(art::W, art::H, scale as usize);
    let frame = Duration::from_millis(1000 / FPS as u64);
    let mut next_tick = Instant::now();
    let mut last_save = Instant::now();
    let mut last_raise = Instant::now();
    let mut last_idle = Instant::now();
    let mut last_wa = Instant::now();
    let mut last_tele = Instant::now() - Duration::from_secs(60);
    let mut last_win = Instant::now();
    let mut last_music = Instant::now();
    let mut evs = Vec::new();
    let mut visible = true;
    let mut dimmed = false;
    let mut panel_ui: Option<ui::Ui> = None;
    let mut panel_st = brain::PanelState::default();
    let mut panel_dirty = false;
    let mut grabbed = false;
    let render_every = Duration::from_millis(62);
    let mut next_render = Instant::now();
    let mut last_tick_at = Instant::now();
    let mut ticks: u64 = 0;
    if args.iter().any(|a| a == "--panel") {
        brain.fx.push(Fx::Panel);
    }

    loop {
        evs.clear();
        if let Err(e) = win.poll(&mut evs) {
            eprintln!("poko: {e}");
            break;
        }
        let now = now_secs();
        let s = s_live.max(1);
        for ev in evs.drain(..) {
            match ev {
                Ev::Down { btn, x, y, rx, ry } => {
                    let on_cat = cv.get_hi(x, y) != b'.';
                    if on_cat || btn != 1 {
                        brain.on_down(btn, x / s, y / s, rx, ry, on_cat, now)
                    }
                }
                Ev::Up { btn } => brain.on_up(btn, now),
                Ev::Motion { x, y, rx, ry } => {
                    let on_cat = cv.get_hi(x, y) != b'.';
                    brain.on_motion(x / s, y / s, rx, ry, on_cat)
                }
                Ev::Scroll { x, y } => brain.on_scroll(cv.get_hi(x, y) != b'.', now),
                Ev::Hotkey(c) => brain.on_hotkey(c, now),
                Ev::Key { backspace } => brain.on_key(backspace, now),
                Ev::PanelDown { x, y } => {
                    let ps = panel_ui.as_ref().map(|u| u.s).unwrap_or(1.0);
                    if brain.panel_click(&mut panel_st, x as f32 / ps, y as f32 / ps, now) {
                        panel_dirty = true;
                    }
                }
                Ev::PanelMotion { x, y } => {
                    let ps = panel_ui.as_ref().map(|u| u.s).unwrap_or(1.0);
                    panel_st.hover = (x as f32 / ps, y as f32 / ps);
                    panel_dirty = true;
                }
                Ev::PanelScroll { .. } => {}
                Ev::PanelClosed => {
                    panel_ui = None;
                    win.close_panel();
                }
            }
        }
        // local IPC (poko watch / poko say)
        while let Ok((stream, _)) = listener.accept() {
            use std::io::Read;
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
            let mut buf = String::new();
            let _ = stream.take(4096).read_to_string(&mut buf);
            for line in buf.lines() {
                brain.on_ipc(line.trim(), now);
            }
        }
        while let Ok(r) = rx.try_recv() {
            brain.on_job(r, now);
        }

        let mut quit = false;
        let mut drawn = false;
        if Instant::now() >= next_tick {
            next_tick += frame;
            if Instant::now() > next_tick + frame * 4 {
                next_tick = Instant::now() + frame; // we were asleep (suspend), don't fast-forward
            }
            brain.pointer = win.pointer();
            brain.tick(now);
            brain.cosmetics();
            last_tick_at = Instant::now();
            brain.frac = 0.0;
            ticks += 1;
            // asleep: redraw every other tick
            if brain.render_rate() >= 8 || ticks % 2 == 0 {
                brain.render(&mut cv, now);
                drawn = true;
            }
            next_render = Instant::now() + render_every;
            // the panel refreshes every 2 s (or instantly on input)
            if ticks % 16 == 0 {
                panel_dirty = true;
            }
        } else if Instant::now() >= next_render && brain.render_rate() > 8 {
            // in-between frame: tails and particles move smoothly at 16 fps while she's active
            next_render = Instant::now() + render_every;
            brain.frac = (last_tick_at.elapsed().as_secs_f32() / frame.as_secs_f32()).min(0.95);
            brain.render(&mut cv, now);
            drawn = true;
        }
        if let Some(pui) = panel_ui.as_mut() {
            if panel_dirty {
                panel_dirty = false;
                brain.panel_render(pui, &mut panel_st, now);
                win.present_panel(pui);
            }
        }
        // while the little menu is open, a click anywhere closes it
        if brain.menu_open() != grabbed {
            grabbed = brain.menu_open();
            win.grab(grabbed);
        }
        let fxs: Vec<Fx> = brain.fx.drain(..).collect();
        for fx in fxs {
            match fx {
                Fx::Sound(sn) => sounds.play(sn, art::is_dog()),
                Fx::Panel => {
                    let ps = win.panel_scale();
                    if panel_ui.is_none() {
                        panel_ui = Some(ui::Ui::new(brain::PW, brain::PH, ps));
                    }
                    let u = panel_ui.as_ref().unwrap();
                    win.open_panel(u.w, u.h);
                    panel_dirty = true;
                }
                Fx::Notify(m) => sound::notify(&m),
                Fx::Move(x, y) => target = (x, y),
                Fx::Show(v) => {
                    visible = v;
                    win.set_visible(v)
                }
                Fx::Quit => quit = true,
                Fx::Job(j) => utils::spawn(j, tz, tx.clone()),
                Fx::SoulPrompt => {
                    let title = win.active_window().map(|w| w.4).unwrap_or_default();
                    utils::spawn(utils::Job::Prompt { title }, tz, tx.clone());
                }
                Fx::Warp(x, y) => win.warp(x, y),
                Fx::Dim(on) => {
                    dimmed = on && win.set_dim(true);
                    if !on {
                        win.set_dim(false);
                    }
                }
                Fx::Tile => {
                    let n = win.tile(win.work_area());
                    brain.tile_done(n);
                }
                Fx::Dnd(on) => {
                    utils::set_dnd(on);
                }
                Fx::Kill(pid, force) => {
                    utils::kill(pid, force);
                }
                Fx::Ignore(pid) => tele.ignored.push(pid),
                Fx::Noise(on) => {
                    let ok = sounds.set_noise(on);
                    brain.noise_state(on && ok);
                }
                Fx::OpenScroll => utils::open_void_scroll(tz),
                Fx::Scale(n) => {
                    win.set_scale(n as usize);
                    brain.scale = n;
                    brain.set_work_area(win.work_area());
                    brain.win = brain.corner;
                    target = brain.win;
                    shown = brain.win;
                    win.move_to(shown.0, shown.1);
                    s_live = n;
                }
                Fx::Copy(t) => {
                    utils::clipboard_set(&t);
                }
            }
        }
        // glide the window toward where Poko wants to be (60 fps bursts)
        let moving = shown != target;
        if moving {
            let (dx, dy) = (target.0 - shown.0, target.1 - shown.1);
            let far = dx.abs().max(dy.abs()) > 400 || brain.dragging();
            if far {
                shown = target;
            } else {
                let step = |d: i32| if d.abs() <= 2 { d } else { (d as f32 * 0.35).round() as i32 };
                shown = (shown.0 + step(dx), shown.1 + step(dy));
            }
            win.move_to(shown.0, shown.1);
        }
        if visible && (drawn || moving || win.needs_repaint()) {
            win.present(&cv);
        }
        if visible {
            win.hover_update(&cv);
        }
        if quit {
            break;
        }

        if last_raise.elapsed() >= Duration::from_secs(10) && !brain.dragging() && visible && !grabbed {
            last_raise = Instant::now();
            win.raise();
            sounds.reap();
        }
        if last_wa.elapsed() >= Duration::from_secs(30) {
            last_wa = Instant::now();
            brain.set_work_area(win.work_area());
        }
        if last_win.elapsed() >= Duration::from_secs(5) {
            last_win = Instant::now();
            brain.active_win = win.active_window().map(|w| (w.0, w.1, w.2, w.3));
        }
        if telemetry_on && last_tele.elapsed() >= Duration::from_secs(10) {
            last_tele = Instant::now();
            let snap = tele.poll(now);
            brain.on_telemetry(snap, now);
        }
        if last_music.elapsed() >= Duration::from_secs(20) {
            last_music = Instant::now();
            brain.music = utils::music_playing();
        }
        if brain.cfg.idle_detection && last_idle.elapsed() >= Duration::from_secs(15) {
            last_idle = Instant::now();
            if let Some(idle) = win.idle_secs() {
                brain.set_idle(idle, now);
            }
        }
        if last_save.elapsed() >= Duration::from_secs(60) {
            last_save = Instant::now();
            brain.save(now);
        }

        // Adaptive pacing: 60 fps while gliding/dragging, ~30 Hz input polling
        // otherwise, and long naps while Poko herself is asleep.
        let wake = if brain.render_rate() > 8 { next_tick.min(next_render) } else { next_tick };
        let until = wake.saturating_duration_since(Instant::now());
        // input still arrives promptly: X queues events, and we wake for every tick.
        let cap = if moving || brain.dragging() {
            Duration::from_millis(16)
        } else if brain.menu_open() || panel_ui.is_some() {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(125)
        };
        std::thread::sleep(until.min(cap));
    }
    if dimmed {
        win.set_dim(false);
    }
    sounds.set_noise(false);
    utils::set_dnd(false);
    brain.save(now_secs());
}
