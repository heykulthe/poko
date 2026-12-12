// Style lints that don't fit this codebase (tick maths, rig builders with many params)
#![allow(clippy::manual_is_multiple_of, clippy::too_many_arguments, clippy::type_complexity)]
//! Poko — a tiny low-poly pixel cat that lives in the bottom-right corner of
//! your screen and pesters you into taking breaks.

mod agent;
mod art;
mod keys;
mod menu;
mod pfp;
mod supporter;
mod mcp;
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
    /// typing in the control panel (chat)
    PanelKey(brain::Key),
    PanelClosed,
    /// the ball sprite: grab, drag, throw
    ToyDown { rx: i32, ry: i32 },
    ToyMotion { rx: i32, ry: i32 },
    ToyUp,
    /// typing in the chat window
    BarKey(brain::Key),
    /// the chat lost keyboard focus (you clicked into another app)
    BarBlur,
    /// the pointer left (true) / entered (false) her window
    PointerLeft(bool),
    /// a click in the chat window (window pixels)
    BarDown { x: i32, y: i32 },
    /// you copied some text
    Clip(String),
    /// the popup menu (screen coordinates) while it is open
    MenuMotion { rx: i32, ry: i32 },
    MenuDown { rx: i32, ry: i32 },
    MenuUp { rx: i32, ry: i32 },
    MenuKey(brain::Key),
    /// a click while the laser game owns the screen (ends it)
    LaserClick,
}

/// Only the latest pointer position matters: drop a motion event when the very
/// next event is a motion of the same kind (same window).
pub fn coalesce_motion(evs: &mut Vec<Ev>) {
    let kind = |e: &Ev| match e {
        Ev::Motion { .. } => 1,
        Ev::PanelMotion { .. } => 2,
        Ev::ToyMotion { .. } => 3,
        Ev::MenuMotion { .. } => 4,
        _ => 0,
    };
    let mut i = 0;
    while i + 1 < evs.len() {
        let k = kind(&evs[i]);
        if k != 0 && k == kind(&evs[i + 1]) {
            evs.remove(i);
        } else {
            i += 1;
        }
    }
}

/// Pick a pixel size from the usable screen height: 1080p -> 4, 1440p -> 5...
pub fn auto_scale(screen_h: i32) -> usize {
    // about a tenth of the screen height
    ((screen_h as f32 / 480.0).round() as usize).clamp(2, 6)
}

const HELP: &str = "poko - a tiny desktop cat who makes you take breaks

USAGE: poko [--test] [--reset] [--coat grey|orange|black|arcane] [--sheet FILE.png]
       poko watch -- <command...>     run a command; Poko naps, then celebrates or hisses
       poko watch --port <n>          Poko tells you when localhost:<n> comes up
       poko panel                     open the control panel (starts Poko if needed)
       poko say <text>                make Poko say something
       poko tell <words...>           tell Poko something: come here, follow me,
                                      remind me to stretch in 20 min, remember ...
       poko do <action>               trigger anything (bind to a keyboard shortcut!),
                                      e.g. laser, fish, magic, ocr, thought, scroll, tile,
                                      focus, breathe, stretch, hex, gremlin, noise

  --test     breaks every ~1 minute, 30s long (to try things out)
  --reset    forget stats and position, then start
  --sheet F  render a sprite sheet of all of Poko's poses to F (PNG)

Hover over Poko = her toys (laser, ball, treats, outfits, talk, settings).
Click = pet, double click = boop, drag = carry (or throw!) her, right click = menu.
Ctrl+Alt+Space = tell Poko something, Ctrl+Alt+H = come here, Ctrl+Alt+L = laser,
Ctrl+Alt+V = clipboard history, Ctrl+Alt+R = remember what you copied.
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

pub(crate) fn socket_path() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(store::cache_dir)
        .join("poko.sock")
}

/// Send one line to a running Poko (if any).
pub(crate) fn ipc_send(line: &str) -> bool {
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
        Some("tell") => {
            let text = args[1..].join(" ");
            if !ipc_send(&format!("tell {text}")) {
                eprintln!("poko isn't running");
                return Some(1);
            }
            Some(0)
        }
        Some("icon") => {
            // `poko icon out.png [size]`: her face as an app icon, in her current look
            let Some(out) = args.get(1) else {
                eprintln!("usage: poko icon <out.png> [size]");
                return Some(1);
            };
            let size = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(256);
            let (cfg, st) = (store::Config::load(), store::State::load());
            art::set_coat(if st.coat.is_empty() { &cfg.coat } else { &st.coat });
            art::set_dog(st.species == "dog");
            art::set_style(if st.style.is_empty() { &cfg.style } else { &st.style });
            let icon = pfp::app_icon(size, cat::Wear::None, 0);
            Some(if std::fs::write(out, pfp::png(&icon)).is_ok() { 0 } else { 1 })
        }
        Some("mcp") => {
            // Poko's tools for Claude Code / Claude Desktop / Cursor (stdio MCP)
            if args.get(1).map(|a| a == "install").unwrap_or(false) {
                let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "poko".into());
                println!("Claude Code:     claude mcp add poko -- {exe} mcp");
                println!("Claude Desktop / Cursor (mcpServers):\n{}", mcp::claude_config());
                return Some(0);
            }
            Some(mcp::serve())
        }
        Some("chat") => {
            // toggle the chat window (bind this to a key on Wayland desktops)
            if !ipc_send("chat toggle") {
                let exe = std::env::current_exe().unwrap_or_else(|_| "poko".into());
                let _ = std::process::Command::new(exe).arg("--chat").spawn();
            }
            Some(0)
        }
        Some("ask") => {
            let text = args[1..].join(" ");
            if text.trim().is_empty() {
                eprintln!("usage: poko ask <anything>   e.g. poko ask why is my laptop hot");
                return Some(2);
            }
            if !ipc_send(&format!("ask {text}")) {
                eprintln!("poko isn't running");
                return Some(1);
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

/// POKO_PROF=1: where the main loop spends its time, printed every 10 s.
struct Prof {
    on: bool,
    t: [Duration; 13],
    last: Instant,
    cpu0: f64,
}
const PROF_NAMES: [&str; 13] = ["tick", "render", "present", "platforms", "telemetry", "pointer", "physics", "panel", "music", "idle", "active-win", "events", "wait"];
impl Prof {
    fn report(&mut self) {
        if !self.on || self.last.elapsed() < Duration::from_secs(10) {
            return;
        }
        let wall = self.last.elapsed().as_secs_f64();
        let cpu = proc_cpu_secs();
        let mut line = format!("prof: cpu {:.2}% |", (cpu - self.cpu0) / wall * 100.0);
        for (i, n) in PROF_NAMES.iter().enumerate() {
            if n != &"wait" {
                line += &format!(" {n} {:.2}%", self.t[i].as_secs_f64() / wall * 100.0);
            }
        }
        eprintln!("{line}");
        self.t = [Duration::ZERO; 13];
        self.last = Instant::now();
        self.cpu0 = cpu;
    }
}
fn proc_cpu_secs() -> f64 {
    // nanoseconds on-CPU, summed over all threads
    let mut total = 0.0;
    if let Ok(rd) = std::fs::read_dir("/proc/self/task") {
        for t in rd.flatten() {
            let s = std::fs::read_to_string(t.path().join("schedstat")).unwrap_or_default();
            total += s.split(' ').next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1e9;
        }
    }
    total
}
macro_rules! prof {
    ($p:expr, $i:expr, $e:expr) => {{
        if $p.on {
            let t0 = Instant::now();
            let r = $e;
            $p.t[$i] += t0.elapsed();
            r
        } else {
            $e
        }
    }};
}

/// Apply what a popup-menu interaction did.
fn menu_result(out: menu::MenuOut, popup: &mut Option<menu::Popup>, dirty: &mut bool, brain: &mut Brain, win: &mut Window, now: f64) {
    match out {
        menu::MenuOut::None => {}
        menu::MenuOut::Changed => *dirty = true,
        menu::MenuOut::Pick(id) => {
            *popup = None;
            win.menu_close();
            brain.menu_pick(id, now);
        }
        menu::MenuOut::Close => {
            *popup = None;
            win.menu_close();
            brain.set_menu_shown(false);
        }
    }
}

/// Set by SIGTERM / SIGHUP / SIGINT (logout, shutdown, `systemctl stop`, Ctrl+C):
/// the loop ends normally so everything is saved.
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, std::sync::atomic::Ordering::Relaxed);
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
    #[cfg(unix)]
    unsafe {
        let h = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, h);
        libc::signal(libc::SIGHUP, h);
        libc::signal(libc::SIGINT, h);
    }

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
    let chat_key = keys::Shortcut::parse(&cfg.chat_key).or_else(|| keys::Shortcut::parse("ctrl+alt+space"));
    win.setup_extras(cfg.hotkeys, chat_key.as_ref());
    let scale = win.scale();
    let mut s_live = scale;
    let now = now_secs();
    let mut sounds = sound::Sounds::new(store::cache_dir(), cfg.volume);
    let telemetry_on = cfg.telemetry;
    let mut brain = Brain::new(cfg, st, scale, win.work_area(), now);
    // her face (current coat) as the app icon of her windows
    win.set_app_icon(&[16, 32, 48, 64, 128].map(|n| pfp::app_icon(n, cat::Wear::None, 0)));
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
    // Linux draws its own macOS-style title bar; macOS has the real one
    panel_st.chrome = cfg!(target_os = "linux");
    let mut panel_dirty = false;
    // a hover-only change: just this logical rectangle needs redrawing
    let mut panel_partial: Option<(f32, f32, f32, f32)> = None;
    let mut panel_check = false;
    let mut panel_sig = 0u64;
    // POKO_TRACE=1: log how long input takes to reach the screen
    let trace = std::env::var_os("POKO_TRACE").is_some();
    let mut pf = Prof { on: std::env::var_os("POKO_PROF").is_some(), t: [Duration::ZERO; 13], last: Instant::now(), cpu0: proc_cpu_secs() };
    // `poko mcp` connections waiting for your ✓/✗
    let mut confirm_waiting: Vec<(u64, std::os::unix::net::UnixStream)> = Vec::new();
    let mut next_confirm = 0u64;
    let mut popup: Option<menu::Popup> = None;
    let mut popup_dirty = false;
    let render_every = Duration::from_millis(62);
    let mut next_render = Instant::now();
    let mut last_tick_at = Instant::now();
    let mut ticks: u64 = 0;
    // toys (their own tiny windows) and the "Tell Poko…" bar
    let mut laser_cv = art::Canvas::new(9, 9, scale.max(3) as usize);
    let mut ball_cv = art::Canvas::new(12, 12, scale.max(3) as usize);
    let mut laser_t: u64 = u64::MAX;
    let mut ball_key = (i32::MIN, false);
    let mut bar_ui: Option<ui::Ui> = None;
    let mut bar_dirty = false;
    let mut last_bar_draw = Instant::now();
    let mut bar_h = 0.0f32;
    let mut last_plats = Instant::now() - Duration::from_secs(60);
    if args.iter().any(|a| a == "--panel") {
        brain.fx.push(Fx::Panel);
    }
    if args.iter().any(|a| a == "--chat") {
        brain.on_hotkey(' ', now_secs());
    }

    loop {
        evs.clear();
        if let Err(e) = prof!(pf, 11, win.poll(&mut evs)) {
            eprintln!("poko: {e}");
            break;
        }
        let now = now_secs();
        let s = s_live.max(1);
        brain.touch(now);
        let sig0 = brain.ui_sig();
        let had_input = !evs.is_empty();
        let input_at = Instant::now();
        let mut menu_input = false;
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
                    // our own title bar (Linux): close, minimize, drag
                    match panel_st.chrome_req.take() {
                        Some(0) => {
                            panel_ui = None;
                            win.close_panel();
                        }
                        Some(1) => win.minimize_panel(),
                        Some(2) => win.drag_panel(),
                        _ => {}
                    }
                }
                Ev::PanelMotion { x, y } => {
                    let ps = panel_ui.as_ref().map(|u| u.s).unwrap_or(1.0);
                    let pos = (x as f32 / ps, y as f32 / ps);
                    // only the control you left and the one you're on are redrawn
                    let (old, new) = (panel_st.target_at(panel_st.hover), panel_st.target_at(pos));
                    if old != new {
                        for r in [old, new].into_iter().flatten().filter_map(|i| panel_st.target_rect(i)) {
                            // a little extra for shadows and focus rings
                            let r = (r.0 - 6.0, r.1 - 6.0, r.2 + 12.0, r.3 + 12.0);
                            panel_partial = Some(match panel_partial {
                                None => r,
                                Some(p) => {
                                    let (x0, y0) = (p.0.min(r.0), p.1.min(r.1));
                                    (x0, y0, (p.0 + p.2).max(r.0 + r.2) - x0, (p.1 + p.3).max(r.1 + r.3) - y0)
                                }
                            });
                        }
                    }
                    panel_st.hover = pos;
                }
                Ev::PanelScroll { up } => {
                    panel_st.scroll = if up { panel_st.scroll.saturating_sub(1) } else { (panel_st.scroll + 1).min(200) };
                    panel_dirty = true;
                }
                Ev::PanelKey(k) => {
                    if brain.panel_key(&mut panel_st, k, now) {
                        panel_dirty = true;
                    }
                }
                Ev::PanelClosed => {
                    panel_ui = None;
                    win.close_panel();
                }
                Ev::ToyDown { rx, ry } => brain.toy_down(rx, ry, now),
                Ev::ToyMotion { rx, ry } => brain.toy_motion(rx, ry, now),
                Ev::ToyUp => brain.toy_up(now),
                Ev::BarKey(k) => {
                    brain.bar_key(k, now);
                    bar_dirty = true;
                }
                Ev::PointerLeft(l) => brain.on_pointer_left(l),
                Ev::BarBlur => {
                    brain.bar_blur(now);
                    bar_dirty = true;
                }
                Ev::BarDown { x, y } => {
                    let bs = bar_ui.as_ref().map(|u| u.s).unwrap_or(1.0);
                    brain.bar_click(x as f32 / bs, y as f32 / bs, now);
                    bar_dirty = true;
                }
                Ev::Clip(t) => brain.on_clip(t, now),
                Ev::MenuMotion { rx, ry } | Ev::MenuDown { rx, ry } | Ev::MenuUp { rx, ry } if popup.is_some() => {
                    menu_input = true;
                    let p = popup.as_mut().unwrap();
                    let out = match ev {
                        Ev::MenuMotion { .. } => p.motion(rx, ry),
                        Ev::MenuDown { .. } => p.down(rx, ry),
                        _ => p.up(rx, ry, now),
                    };
                    menu_result(out, &mut popup, &mut popup_dirty, &mut brain, &mut win, now);
                }
                Ev::MenuKey(k) if popup.is_some() => {
                    menu_input = true;
                    let out = popup.as_mut().unwrap().key(&k);
                    menu_result(out, &mut popup, &mut popup_dirty, &mut brain, &mut win, now);
                }
                Ev::MenuMotion { .. } | Ev::MenuDown { .. } | Ev::MenuUp { .. } | Ev::MenuKey(_) => {}
                Ev::LaserClick => brain.stop_games(now),
            }
        }
        // local IPC (poko watch / poko say)
        while let Ok((stream, _)) = listener.accept() {
            use std::io::{BufRead, Read};
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
            let Ok(clone) = stream.try_clone() else { continue };
            let mut r = std::io::BufReader::new(clone.take(64 * 1024));
            let mut first = String::new();
            let _ = r.read_line(&mut first);
            if let Some(what) = first.trim().strip_prefix("confirm ") {
                // `poko mcp` asks to OK a risky step: it waits on this connection
                next_confirm += 1;
                let id = (1u64 << 40) + next_confirm;
                brain.external_confirm(id, what, now);
                confirm_waiting.push((id, stream));
                continue;
            }
            brain.on_ipc(first.trim(), now);
            for line in r.lines().map_while(Result::ok) {
                brain.on_ipc(line.trim(), now);
            }
        }
        while let Ok(r) = rx.try_recv() {
            brain.on_job(r, now);
        }
        brain.poll_agent(now);

        win.set_hand(brain.hand_cursor());
        // hover/click feedback shows up right away, not on the next tick
        let ui_changed = had_input && brain.ui_sig() != sig0;
        let mut quit = false;
        let mut drawn = false;
        if Instant::now() >= next_tick {
            next_tick += frame;
            if Instant::now() > next_tick + frame * 4 {
                next_tick = Instant::now() + frame; // we were asleep (suspend), don't fast-forward
            }
            brain.pointer = prof!(pf, 5, win.pointer());
            prof!(pf, 0, brain.tick(now));
            brain.cosmetics();
            last_tick_at = Instant::now();
            brain.frac = 0.0;
            ticks += 1;
            // asleep: redraw every other tick
            if brain.render_rate() >= 8 || ticks % 2 == 0 {
                prof!(pf, 1, brain.render(&mut cv, now));
                drawn = true;
            }
            next_render = Instant::now() + render_every;
            // every 2 s, check (cheaply, by a dry run) whether the panel content changed
            // (every tick while her agent is streaming a reply into the chat)
            if ticks % 16 == 0 || brain.agent_busy() {
                panel_check = true;
            }
        } else if ui_changed || (Instant::now() >= next_render && brain.render_rate() > 8) {
            // in-between frame: tails and particles move smoothly at 16 fps while she's active
            next_render = Instant::now() + render_every;
            brain.frac = (last_tick_at.elapsed().as_secs_f32() / frame.as_secs_f32()).min(0.95);
            prof!(pf, 1, brain.render(&mut cv, now));
            drawn = true;
        }
        if drawn && brain.belt_animating(now) {
            next_render = Instant::now() + Duration::from_millis(16);
        }
        if let Some(pui) = panel_ui.as_mut() {
            if panel_check && !panel_dirty {
                pui.begin(true);
                prof!(pf, 7, brain.panel_render(pui, &mut panel_st, now));
                pui.begin(false);
                panel_dirty = pui.sig != panel_sig;
            }
            panel_check = false;
            if let (false, Some(r)) = (panel_dirty, panel_partial) {
                let t0 = Instant::now();
                pui.set_clip(Some(r));
                brain.panel_render(pui, &mut panel_st, now);
                pui.set_clip(None);
                // keep the content signature current (else the 2 s check redraws everything)
                pui.begin(true);
                brain.panel_render(pui, &mut panel_st, now);
                panel_sig = pui.sig;
                pui.begin(false);
                let t1 = Instant::now();
                win.present_panel(pui);
                if trace {
                    eprintln!("trace: panel hover {:.2} ms render, {:.2} ms present", (t1 - t0).as_secs_f64() * 1e3, t1.elapsed().as_secs_f64() * 1e3);
                }
            }
            panel_partial = None;
            if panel_dirty {
                panel_dirty = false;
                let t0 = Instant::now();
                pui.begin(true);
                brain.panel_render(pui, &mut panel_st, now);
                panel_sig = pui.sig;
                pui.begin(false);
                let td = Instant::now();
                prof!(pf, 7, brain.panel_render(pui, &mut panel_st, now));
                let t1 = Instant::now();
                prof!(pf, 7, win.present_panel(pui));
                if trace {
                    eprintln!(
                        "trace: panel dry {:.2} ms render {:.2} ms present {:.2} ms",
                        (td - t0).as_secs_f64() * 1e3,
                        (t1 - td).as_secs_f64() * 1e3,
                        t1.elapsed().as_secs_f64() * 1e3
                    );
                }
            }
        }
        let fxs: Vec<Fx> = brain.fx.drain(..).collect();
        for fx in fxs {
            match fx {
                Fx::Sound(sn) => sounds.play(sn, art::is_dog()),
                Fx::Volume(v) => sounds.set_volume(v),
                Fx::Panel => {
                    if let Some(t) = brain.panel_tab.take() {
                        panel_st.tab = t;
                    }
                    let ps = win.panel_scale();
                    if panel_ui.is_none() {
                        panel_ui = Some(ui::Ui::new(brain::PW, brain::PH, ps));
                    }
                    let u = panel_ui.as_ref().unwrap();
                    win.open_panel(u.w, u.h);
                    panel_dirty = true;
                }
                Fx::Notify(m) => sound::notify(&m, brain.notify_icon().as_deref()),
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
                    // her drawing surface follows the new size (it used to keep the old one)
                    cv = art::Canvas::new(art::W, art::H, n.max(1) as usize);
                    laser_cv = art::Canvas::new(9, 9, n.max(3) as usize);
                    ball_cv = art::Canvas::new(12, 12, n.max(3) as usize);
                    laser_t = u64::MAX;
                    ball_key = (i32::MIN, false);
                }
                Fx::Menu(items, x, y) => {
                    win.menu_close();
                    popup = None;
                    match win.native_menu(&items, (x, y)) {
                        // macOS: a native menu that has already been used (or dismissed)
                        Some(pick) => {
                            brain.set_menu_shown(false);
                            if let Some(id) = pick {
                                brain.menu_pick(id, now_secs());
                            }
                        }
                        None => {
                            let mut p = menu::Popup::new(items, (x, y), win.work_area(), win.menu_scale(), now);
                            p.set_header(brain.menu_header(win.menu_scale()));
                            popup = Some(p);
                            popup_dirty = true;
                            brain.set_menu_shown(true);
                        }
                    }
                }
                Fx::ConfirmReply(id, ok) => {
                    if let Some(i) = confirm_waiting.iter().position(|c| c.0 == id) {
                        use std::io::Write;
                        let (_, mut s) = confirm_waiting.remove(i);
                        let _ = writeln!(s, "{}", if ok { "yes" } else { "no" });
                    }
                }
                Fx::MenuClose => {
                    popup = None;
                    win.menu_close();
                    brain.set_menu_shown(false);
                }
                Fx::Copy(t) => {
                    #[cfg(target_os = "linux")]
                    win.set_clipboard(&t);
                    #[cfg(not(target_os = "linux"))]
                    utils::clipboard_set(&t);
                }
            }
        }
        if popup_dirty {
            popup_dirty = false;
            if let Some(p) = popup.as_mut() {
                p.render();
                win.menu_sync(&p.levels);
                if trace {
                    eprintln!("trace: {} -> menu pixels {:.1} ms", if menu_input { "menu input" } else { "menu open" }, input_at.elapsed().as_secs_f64() * 1000.0);
                }
            }
        }
        // flight, ball and laser run on real time, every frame
        if brain.lively() {
            brain.pointer = prof!(pf, 5, win.pointer());
        }
        prof!(pf, 6, brain.physics(now));
        for fx in brain.fx.drain(..).collect::<Vec<_>>() {
            if let Fx::Move(x, y) = fx {
                target = (x, y);
            } else {
                brain.fx.push(fx);
            }
        }
        // the pointer catch layer: laser game (1) or she stole your cursor (2)
        win.set_catch(if brain.cursor_stolen() { 2 } else if brain.laser.is_some() { 1 } else { 0 });
        match brain.laser {
            Some((lx, ly)) => {
                let t = (ticks / 2) % 4;
                if t != laser_t {
                    laser_t = t;
                    brain::draw_laser(&mut laser_cv, ticks / 2);
                }
                win.sprite(0, Some((lx as i32, ly as i32)), &laser_cv, false);
            }
            None => {
                win.sprite(0, None, &laser_cv, false);
                laser_t = u64::MAX;
            }
        }
        match brain.ball {
            Some(b) => {
                let key = ((b.spin * 4.0) as i32, art::is_dog());
                if key != ball_key {
                    ball_key = key;
                    brain::draw_ball(&mut ball_cv, b.spin, art::is_dog());
                }
                win.sprite(1, Some((b.x as i32, b.y as i32)), &ball_cv, true);
            }
            None => win.sprite(1, None, &ball_cv, true),
        }
        if brain.bar_open() {
            let (bw, bh) = brain.bar_size();
            if bar_ui.is_none() {
                // one buffer at the tallest size: it opens at the input row's
                // height and grows/shrinks by clipping, never reallocating
                let bs = win.bar_scale();
                let u = ui::Ui::new(bw, brain::BAR_MAX, bs);
                win.open_bar(u.w, (brain::BAR_H as f32 * bs).round() as usize, u.h, bs);
                bar_ui = Some(u);
                bar_h = brain::BAR_H as f32;
                bar_dirty = true;
            }
            // ease the height toward what the conversation needs (critically damped)
            let dt = last_bar_draw.elapsed().as_secs_f32().min(0.05);
            let resizing = (bh as f32 - bar_h).abs() > 0.25;
            if resizing {
                bar_h += (bh as f32 - bar_h) * (1.0 - (-dt * 16.0).exp());
                if (bh as f32 - bar_h).abs() < 0.5 {
                    bar_h = bh as f32;
                }
                bar_dirty = true;
            }
            let fast = resizing || brain.bar_animating(now);
            let every = Duration::from_millis(if fast { 16 } else { 250 });
            if bar_dirty || last_bar_draw.elapsed() >= every {
                bar_dirty = false;
                last_bar_draw = Instant::now();
                if let Some(u) = bar_ui.as_mut() {
                    let hpx = ((bar_h * u.s).round() as usize).min(u.h);
                    win.set_bar_height(u.w, hpx, u.s);
                    brain.bar_render_h(u, now, hpx as f32 / u.s);
                    win.present_bar(u, hpx);
                }
            }
        } else if bar_ui.is_some() {
            bar_ui = None;
            win.close_bar();
        }
        if win.bar_failed() {
            // no keyboard for our own bar: ask with a native dialog instead
            brain.bar_close();
            bar_ui = None;
            win.close_bar();
            utils::spawn(utils::Job::Tell, tz, tx.clone());
        }
        // the world: window tops are platforms (refreshed often while she's up on one)
        let plat_every = if brain.on_window() { 400 } else { 2000 };
        if brain.st.roam && last_plats.elapsed() >= Duration::from_millis(plat_every) {
            last_plats = Instant::now();
            let p = prof!(pf, 3, win.platforms());
            brain.set_platforms(p);
        }

        // glide the window toward where Poko wants to be (60 fps bursts)
        let moving = shown != target;
        if moving {
            let (dx, dy) = (target.0 - shown.0, target.1 - shown.1);
            let far = dx.abs().max(dy.abs()) > 400 || brain.dragging() || brain.airborne();
            if far {
                shown = target;
            } else {
                let step = |d: i32| if d.abs() <= 2 { d } else { (d as f32 * 0.35).round() as i32 };
                shown = (shown.0 + step(dx), shown.1 + step(dy));
            }
            win.move_to(shown.0, shown.1);
        }
        if visible && (drawn || moving || win.needs_repaint()) {
            prof!(pf, 2, win.present(&cv));
            if trace && ui_changed {
                eprintln!("trace: input -> pet pixels {:.1} ms (sig {:x})", input_at.elapsed().as_secs_f64() * 1000.0, brain.ui_sig());
            }
        }
        if visible {
            win.hover_update(&cv);
        }
        if quit || STOP.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }

        if last_raise.elapsed() >= Duration::from_secs(10) && !brain.dragging() && visible && popup.is_none() {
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
            let aw = prof!(pf, 10, win.active_window());
            if let Some(w) = &aw {
                brain.on_title(&w.4, now);
            }
            brain.active_win = aw.map(|w| (w.0, w.1, w.2, w.3));
        }
        if telemetry_on && last_tele.elapsed() >= Duration::from_secs(10) {
            last_tele = Instant::now();
            let snap = prof!(pf, 4, tele.poll(now));
            brain.on_telemetry(snap, now);
        }
        if last_music.elapsed() >= Duration::from_secs(20) {
            last_music = Instant::now();
            brain.music = prof!(pf, 8, utils::music_playing());
        }
        if brain.cfg.idle_detection && last_idle.elapsed() >= Duration::from_secs(15) {
            last_idle = Instant::now();
            if let Some(idle) = prof!(pf, 9, win.idle_secs()) {
                brain.set_idle(idle, now);
            }
        }
        if last_save.elapsed() >= Duration::from_secs(60) {
            last_save = Instant::now();
            brain.save(now);
        }

        // Adaptive pacing: 60 fps while gliding/dragging, ~30 Hz input polling
        // otherwise, and long naps while Poko herself is asleep.
        let fast = brain.render_rate() > 8 || brain.belt_animating(now_secs());
        let wake = if fast { next_tick.min(next_render) } else { next_tick };
        let until = wake.saturating_duration_since(Instant::now());
        // Block until input arrives (window events or a `poko …` command on the
        // socket) or the next deadline, so clicks and hovers are handled at once.
        let cap = if moving || brain.dragging() || brain.lively() || brain.bar_animating(now_secs()) {
            Duration::from_millis(16)
        } else if brain.agent_busy() {
            // her agent streams replies from another thread
            Duration::from_millis(60)
        } else if bar_ui.is_some() {
            Duration::from_millis(250)
        } else {
            Duration::from_secs(1)
        };
        {
            use std::os::fd::AsRawFd;
            prof!(pf, 12, win.wait(until.min(cap), &[listener.as_raw_fd()]));
            #[cfg(target_os = "linux")]
            if pf.on && pf.last.elapsed() >= Duration::from_secs(10) {
                eprintln!("prof: {} presents, {} px/present uploaded, {} expose events", win.presents, win.uploaded / win.presents.max(1), win.exposes);
                win.exposes = 0;
                win.presents = 0;
                win.uploaded = 0;
            }
            pf.report();
        }
    }
    if dimmed {
        win.set_dim(false);
    }
    sounds.set_noise(false);
    utils::set_dnd(false);
    brain.save(now_secs());
}
