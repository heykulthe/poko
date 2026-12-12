//! Poko's utility belt. Everything heavy runs as a short-lived OS command
//! (clipboard tools, screenshot + tesseract OCR, dialogs) in a background
//! thread, so it costs 0 MB while idle.

use crate::sound::which;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn vault_dir() -> PathBuf {
    home().join("PokoVault")
}

fn run_out(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

// ------------------------------------------------------------------ clipboard

pub fn clipboard_get_type(mime: Option<&str>) -> Option<String> {
    if cfg!(target_os = "macos") {
        return run_out("pbpaste", &[]);
    }
    if wayland() && which("wl-paste").is_some() {
        let mut a = vec!["--no-newline"];
        if let Some(m) = mime {
            a.push("--type");
            a.push(m);
        }
        return run_out("wl-paste", &a);
    }
    if which("xclip").is_some() {
        let mut a = vec!["-o", "-selection", "clipboard"];
        if let Some(m) = mime {
            a.push("-t");
            a.push(m);
        }
        return run_out("xclip", &a);
    }
    if mime.is_none() && which("xsel").is_some() {
        return run_out("xsel", &["--clipboard", "--output"]);
    }
    None
}

pub fn clipboard_get() -> Option<String> {
    clipboard_get_type(None)
}

/// The clipboard as plain text, or None when it holds something else (an
/// image, files): never hands back binary data as "text".
pub fn clipboard_text() -> Option<String> {
    let t = if cfg!(target_os = "macos") {
        run_out("pbpaste", &[])
    } else if wayland() && which("wl-paste").is_some() {
        let types = run_out("wl-paste", &["--list-types"]).unwrap_or_default();
        let want = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];
        let m = want.iter().find(|w| types.lines().any(|l| l.trim() == **w))?;
        run_out("wl-paste", &["--no-newline", "--type", m])
    } else if which("xclip").is_some() {
        run_out("xclip", &["-o", "-selection", "clipboard", "-t", "UTF8_STRING"])
    } else {
        clipboard_get_type(None)
    }?;
    looks_like_text(&t).then_some(t)
}

/// Not binary: no NULs, few replacement/control characters.
pub fn looks_like_text(t: &str) -> bool {
    if t.contains('\0') {
        return false;
    }
    let n = t.chars().count().max(1);
    let bad = t.chars().filter(|&c| c == '\u{fffd}' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))).count();
    bad * 50 < n
}

pub fn clipboard_set(text: &str) -> bool {
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("pbcopy", vec![])
    } else if wayland() && which("wl-copy").is_some() {
        ("wl-copy", vec![])
    } else if which("xclip").is_some() {
        ("xclip", vec!["-selection", "clipboard"])
    } else if which("xsel").is_some() {
        ("xsel", vec!["--clipboard", "--input"])
    } else {
        return false;
    };
    let Ok(mut child) = Command::new(cmd).args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(text.as_bytes());
    }
    // xclip/wl-copy keep running to serve the selection; reap them in the background
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    true
}

// ------------------------------------------------------------------ jobs

pub enum Job {
    Alchemy,
    /// "Tell Poko…" as a native dialog (when the built-in bar can't get the keyboard)
    Tell,
    Prompt { title: String },
    Ocr,
    StashScreens,
    StashCopied,
}

pub enum JobResult {
    Alchemy(Option<Alchemy>),
    Prompt { text: Option<String>, title: String },
    Tell(Option<String>),
    Ocr(Result<String, String>),
    Stash(Result<(usize, PathBuf), String>),
}

pub fn spawn(job: Job, tz: i64, tx: Sender<JobResult>) {
    std::thread::spawn(move || {
        let r = match job {
            Job::Alchemy => JobResult::Alchemy(clipboard_get().and_then(|c| transmute(&c, tz)).inspect(|a| {
                if a.write_back {
                    clipboard_set(&a.output);
                }
            })),
            Job::Prompt { title } => JobResult::Prompt { text: prompt("Poko: save your train of thought (1 line)"), title },
            Job::Tell => JobResult::Tell(prompt("Tell Poko… (come here, follow me, remind me to … in 10 min)")),
            Job::Ocr => JobResult::Ocr(ocr()),
            Job::StashScreens => JobResult::Stash(stash_screens(tz)),
            Job::StashCopied => JobResult::Stash(stash_copied(tz)),
        };
        let _ = tx.send(r);
    });
}

/// A tiny native one-line text dialog.
fn prompt(question: &str) -> Option<String> {
    let out = if cfg!(target_os = "macos") {
        run_out(
            "osascript",
            &["-e", &format!("text returned of (display dialog \"{question}\" default answer \"\" with title \"Poko\")")],
        )
    } else if which("zenity").is_some() {
        run_out("zenity", &["--entry", "--title=Poko", &format!("--text={question}")])
    } else if which("kdialog").is_some() {
        run_out("kdialog", &["--title", "Poko", "--inputbox", question])
    } else if which("yad").is_some() {
        run_out("yad", &["--entry", "--title=Poko", &format!("--text={question}")])
    } else {
        None
    };
    out.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

// ------------------------------------------------------------------ OCR

fn ocr() -> Result<String, String> {
    if which("tesseract").is_none() {
        return Err("INSTALL\nTESSERACT".into());
    }
    let img = std::env::temp_dir().join(format!("poko-ocr-{}.png", std::process::id()));
    let ip = img.to_string_lossy().to_string();
    let ok = if cfg!(target_os = "macos") {
        Command::new("screencapture").args(["-i", "-x", &ip]).status().map(|s| s.success()).unwrap_or(false)
    } else if wayland() && which("grim").is_some() && which("slurp").is_some() {
        match run_out("slurp", &[]) {
            Some(g) => Command::new("grim").args(["-g", g.trim(), &ip]).status().map(|s| s.success()).unwrap_or(false),
            None => false,
        }
    } else if which("gnome-screenshot").is_some() && wayland() {
        Command::new("gnome-screenshot").args(["-a", "-f", &ip]).status().map(|s| s.success()).unwrap_or(false)
    } else if which("spectacle").is_some() && wayland() {
        Command::new("spectacle").args(["-r", "-b", "-n", "-o", &ip]).status().map(|s| s.success()).unwrap_or(false)
    } else if which("maim").is_some() {
        Command::new("maim").args(["-s", &ip]).status().map(|s| s.success()).unwrap_or(false)
    } else if which("import").is_some() {
        Command::new("import").arg(&ip).status().map(|s| s.success()).unwrap_or(false)
    } else {
        return Err("NO SCREENSHOT\nTOOL FOUND".into());
    };
    if !ok || !img.exists() {
        let _ = std::fs::remove_file(&img);
        return Err("CANCELLED".into());
    }
    let text = run_out("tesseract", &[&ip, "-", "--psm", "6"]);
    let _ = std::fs::remove_file(&img);
    match text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        Some(t) => {
            clipboard_set(&t);
            Ok(t)
        }
        None => Err("NO TEXT\nFOUND".into()),
    }
}

// ------------------------------------------------------------------ pocket dimension

fn stamp_name(path: &Path, tz: i64) -> String {
    let mtime = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, mo, d, h, mi, s) = local_parts(mtime, tz);
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let clean: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    format!("{y:04}-{mo:02}/{y:04}-{mo:02}-{d:02}T{h:02}-{mi:02}-{s:02}_{clean}.{ext}")
}

fn stash_one(path: &Path, tz: i64) -> std::io::Result<PathBuf> {
    let rel = stamp_name(path, tz);
    let mut dest = vault_dir().join(&rel);
    std::fs::create_dir_all(dest.parent().unwrap())?;
    let mut n = 1;
    while dest.exists() {
        dest = vault_dir().join(rel.replacen('_', &format!("_{n}_"), 1));
        n += 1;
    }
    if std::fs::rename(path, &dest).is_err() {
        std::fs::copy(path, &dest)?;
        std::fs::remove_file(path)?;
    }
    // optional lossless squeeze
    let ext = dest.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let dp = dest.to_string_lossy().to_string();
    if ext == "png" && which("oxipng").is_some() {
        let _ = Command::new("oxipng").args(["-q", "-o", "2", &dp]).status();
    } else if (ext == "jpg" || ext == "jpeg") && which("jpegoptim").is_some() {
        let _ = Command::new("jpegoptim").args(["-q", "--strip-none", &dp]).status();
    }
    Ok(dest)
}

fn stash_screens(tz: i64) -> Result<(usize, PathBuf), String> {
    let h = home();
    let dirs = [h.join("Pictures/Screenshots"), h.join("Pictures"), h.join("Desktop"), h.join("Downloads")];
    let mut last = None;
    let mut n = 0;
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let img = [".png", ".jpg", ".jpeg", ".webp"].iter().any(|x| name.ends_with(x));
            let shot = ["screenshot", "screen shot", "screencast", "bildschirmfoto", "capture d"].iter().any(|k| name.contains(k));
            if p.is_file() && img && shot {
                if let Ok(dst) = stash_one(&p, tz) {
                    n += 1;
                    last = Some(dst);
                }
            }
        }
    }
    match last {
        Some(l) => {
            clipboard_set(&l.to_string_lossy());
            Ok((n, l))
        }
        None => Err("NO SCREENSHOTS\nTO TIDY".into()),
    }
}

/// Move whatever file is on the clipboard (copied in your file manager) into the vault.
fn stash_copied(tz: i64) -> Result<(usize, PathBuf), String> {
    let raw = if cfg!(target_os = "macos") {
        run_out("osascript", &["-e", "POSIX path of (the clipboard as «class furl»)"])
    } else {
        clipboard_get_type(Some("text/uri-list")).or_else(clipboard_get)
    }
    .ok_or("CLIPBOARD\nIS EMPTY")?;
    let mut n = 0;
    let mut last = None;
    for line in raw.lines() {
        let l = line.trim();
        let p = if let Some(rest) = l.strip_prefix("file://") { percent_decode(rest) } else { l.to_string() };
        let path = PathBuf::from(p);
        if path.is_absolute() && path.is_file() {
            if let Ok(dst) = stash_one(&path, tz) {
                n += 1;
                last = Some(dst);
            }
        }
    }
    match last {
        Some(l) => {
            clipboard_set(&l.to_string_lossy());
            Ok((n, l))
        }
        None => Err("COPY A FILE\nFIRST (CTRL+C)".into()),
    }
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Open the markdown scratchpad in the user's editor.
pub fn open_void_scroll(tz: i64) {
    let p = vault_dir().join("void_scroll.md");
    let _ = std::fs::create_dir_all(vault_dir());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (y, mo, d, h, mi, _) = local_parts(now, tz);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "\n## {y:04}-{mo:02}-{d:02} {h:02}:{mi:02}\n");
    }
    let (cmd, args): (&str, Vec<String>) = if cfg!(target_os = "macos") {
        ("open", vec!["-t".into(), p.to_string_lossy().into()])
    } else {
        ("xdg-open", vec![p.to_string_lossy().into()])
    };
    if let Ok(mut c) = Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || {
            let _ = c.wait();
        });
    }
}

/// Pause desktop notification banners (GNOME) during focus sprints.
/// Open a file/folder/URL with the default app (doesn't wait).
pub fn open_path(p: &Path) {
    let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    if let Ok(mut c) = Command::new(opener).arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || {
            let _ = c.wait();
        });
    }
}

pub fn set_dnd(on: bool) -> bool {
    if cfg!(target_os = "linux") && which("gsettings").is_some() {
        return Command::new("gsettings")
            .args(["set", "org.gnome.desktop.notifications", "show-banners", if on { "false" } else { "true" }])
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    false
}

/// Is the desktop in dark mode right now? (KDE colour scheme / GNOME setting)
pub fn dark_mode_on() -> bool {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    if let Ok(t) = std::fs::read_to_string(home.join(".config/kdeglobals")) {
        if let Some(l) = t.lines().find(|l| l.starts_with("ColorScheme=")) {
            return l.to_lowercase().contains("dark");
        }
    }
    run_out("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]).map(|s| s.contains("dark")).unwrap_or(false)
}

pub fn kill(pid: u32, force: bool) -> bool {
    Command::new("kill")
        .args([if force { "-KILL" } else { "-TERM" }, &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Is some media player playing music right now? (MPRIS via playerctl)
pub fn music_playing() -> bool {
    if cfg!(target_os = "linux") && which("playerctl").is_some() {
        return run_out("playerctl", &["status"]).map(|s| s.trim() == "Playing").unwrap_or(false);
    }
    false
}

// ------------------------------------------------------------------ time helpers

pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn local_parts(epoch: i64, tz: i64) -> (i64, u32, u32, u32, u32, u32) {
    let t = epoch + tz;
    let (y, m, d) = civil(t.div_euclid(86400));
    let s = t.rem_euclid(86400);
    (y, m, d, (s / 3600) as u32, ((s / 60) % 60) as u32, (s % 60) as u32)
}

fn fmt_local(epoch: i64, tz: i64) -> String {
    let (y, m, d, h, mi, s) = local_parts(epoch, tz);
    let sign = if tz < 0 { '-' } else { '+' };
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} {sign}{:02}{:02}", tz.abs() / 3600, (tz.abs() / 60) % 60)
}

fn relative(epoch: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = epoch - now;
    let a = d.abs();
    let txt = if a < 90 {
        format!("{a}s")
    } else if a < 5400 {
        format!("{}m", a / 60)
    } else if a < 172_800 {
        format!("{}h", a / 3600)
    } else {
        format!("{}d", a / 86400)
    };
    if d >= 0 { format!("in {txt}") } else { format!("{txt} ago") }
}

// ------------------------------------------------------------------ clipboard alchemy

pub struct Alchemy {
    pub kind: &'static str,
    pub output: String,
    pub write_back: bool,
    pub color: Option<(u8, u8, u8)>,
}

pub fn transmute(input: &str, tz: i64) -> Option<Alchemy> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let one = |kind, output: String| Some(Alchemy { kind, output, write_back: true, color: None });
    if let Some(c) = parse_color(s) {
        return Some(Alchemy {
            kind: "COLOR",
            output: format!("#{:02x}{:02x}{:02x} = rgb({}, {}, {})", c.0, c.1, c.2, c.0, c.1, c.2),
            write_back: false,
            color: Some(c),
        });
    }
    if (s.starts_with("http://") || s.starts_with("https://")) && !s.contains(char::is_whitespace) {
        let clean = clean_url(s);
        return if clean != s { one("CLEAN URL", clean) } else { Some(Alchemy { kind: "URL OK", output: clean, write_back: false, color: None }) };
    }
    if s.chars().all(|c| c.is_ascii_digit()) && (s.len() == 10 || s.len() == 13) {
        let mut e: i64 = s.parse().ok()?;
        if s.len() == 13 {
            e /= 1000;
        }
        return one("EPOCH", format!("{} ({})", fmt_local(e, tz), relative(e)));
    }
    if let Some(e) = parse_iso(s) {
        return one("ISO TIME", format!("{} ({}) epoch {e}", fmt_local(e, tz), relative(e)));
    }
    if let Some(c) = describe_cron(s) {
        return Some(Alchemy { kind: "CRON", output: c, write_back: false, color: None });
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() == 3 && parts[0].starts_with("eyJ") {
        let h = b64(parts[0]).and_then(|b| String::from_utf8(b).ok())?;
        let p = b64(parts[1]).and_then(|b| String::from_utf8(b).ok())?;
        let mut out = format!("// header\n{}\n// payload\n{}", json_pretty(&h).unwrap_or(h.clone()), json_pretty(&p).unwrap_or(p.clone()));
        if let Some(exp) = json_number(&p, "exp") {
            out += &format!("\n// expires {} ({})", fmt_local(exp, tz), relative(exp));
        }
        return one("JWT", out);
    }
    if s.starts_with('{') || s.starts_with('[') {
        if s.contains('\n') {
            if let Some(m) = json_minify(s) {
                return one("JSON MINIFY", m);
            }
        } else if let Some(p) = json_pretty(s) {
            return one("JSON PRETTY", p);
        }
    }
    if s.len() >= 8 && !s.contains(char::is_whitespace) {
        if let Some(d) = b64(s).and_then(|b| String::from_utf8(b).ok()) {
            if d.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') && d.chars().any(|c| c.is_alphanumeric()) {
                return one("BASE64", d);
            }
        }
    }
    None
}

fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
            let v = u32::from_str_radix(&h, 16).ok()?;
            return Some(((v >> 16) as u8, (v >> 8) as u8, v as u8));
        }
    }
    if let Some(inner) = s.strip_prefix("rgb(").or_else(|| s.strip_prefix("rgba(")).and_then(|r| r.strip_suffix(')')) {
        let v: Vec<u8> = inner.split(',').take(3).filter_map(|p| p.trim().parse().ok()).collect();
        if v.len() == 3 {
            return Some((v[0], v[1], v[2]));
        }
    }
    None
}

pub fn clean_url(u: &str) -> String {
    let (base, frag) = match u.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (u, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((p, q)) => (p.to_string(), Some(q)),
        None => (base.to_string(), None),
    };
    let mut path = path;
    let host = path.split('/').nth(2).unwrap_or("").to_ascii_lowercase();
    if host.contains("amazon.") {
        if let Some(i) = path.find("/dp/") {
            let id: String = path[i + 4..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            path = format!("https://{host}/dp/{id}");
        } else if let Some(i) = path.find("/ref=") {
            path.truncate(i);
        }
    }
    const DROP: &[&str] = &[
        "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid", "igsh", "si", "ref_src", "ref_url",
        "_hsenc", "_hsmi", "yclid", "twclid", "spm", "scm", "share_id", "mkt_tok", "oly_enc_id", "oly_anon_id", "vero_id", "_ga",
    ];
    // site-specific junk (only stripped on those sites, `tag`/`feature` are legit elsewhere)
    const AMAZON: &[&str] = &["ref", "tag", "psc", "pd_rd_r", "pd_rd_w", "pd_rd_wg", "pf_rd_p", "pf_rd_r", "smid", "linkcode", "linkid", "keywords", "qid", "sr", "crid", "sprefix", "th"];
    const YOUTUBE: &[&str] = &["feature", "pp", "ab_channel"];
    let amazon = host.contains("amazon.");
    let youtube = host.contains("youtube.") || host.contains("youtu.be");
    let kept: Vec<&str> = query
        .map(|q| {
            q.split('&')
                .filter(|kv| {
                    let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
                    !(k.is_empty()
                        || k.starts_with("utm_")
                        || k.starts_with("pk_")
                        || DROP.contains(&k.as_str())
                        || (amazon && AMAZON.contains(&k.as_str()))
                        || (youtube && YOUTUBE.contains(&k.as_str())))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = path;
    if !kept.is_empty() {
        out += "?";
        out += &kept.join("&");
    }
    if let Some(f) = frag {
        if !f.is_empty() && !f.starts_with(":~:") {
            out += "#";
            out += f;
        }
    }
    out
}

fn parse_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || !(b[10] == b'T' || b[10] == b' ') || b[13] != b':' {
        return None;
    }
    let num = |a: usize, l: usize| -> Option<i64> { s.get(a..a + l)?.parse().ok() };
    let (y, mo, d, h, mi) = (num(0, 4)?, num(5, 2)? as u32, num(8, 2)? as u32, num(11, 2)?, num(14, 2)?);
    let mut i = 16;
    let mut sec = 0;
    if b.len() > 18 && b[16] == b':' {
        sec = num(17, 2)?;
        i = 19;
        while i < b.len() && (b[i] == b'.' || b[i].is_ascii_digit()) {
            i += 1;
        }
    }
    let mut off = 0i64;
    if i < b.len() {
        match b[i] {
            b'Z' | b'z' => {}
            b'+' | b'-' => {
                let sign = if b[i] == b'+' { 1 } else { -1 };
                let rest = s[i + 1..].replace(':', "");
                let oh: i64 = rest.get(0..2)?.parse().ok()?;
                let om: i64 = rest.get(2..4).and_then(|x| x.parse().ok()).unwrap_or(0);
                off = sign * (oh * 3600 + om * 60);
            }
            _ => return None,
        }
    }
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + sec - off)
}

fn describe_cron(s: &str) -> Option<String> {
    let f: Vec<&str> = s.split_whitespace().collect();
    if f.len() != 5 || !f.iter().all(|x| x.chars().all(|c| c.is_ascii_digit() || "*/,-".contains(c))) {
        return None;
    }
    const DOW: [&str; 8] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MON: [&str; 13] = ["", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let name = |v: &str, unit: &str| -> String {
        match unit {
            "weekday" => v.parse::<usize>().ok().and_then(|i| DOW.get(i)).map(|s| s.to_string()).unwrap_or(v.into()),
            "month" => v.parse::<usize>().ok().and_then(|i| MON.get(i)).map(|s| s.to_string()).unwrap_or(v.into()),
            _ => v.into(),
        }
    };
    let field = |v: &str, unit: &str| -> Option<String> {
        if v == "*" {
            return None;
        }
        if let Some(step) = v.strip_prefix("*/") {
            return Some(format!("every {step} {unit}s"));
        }
        let parts: Vec<String> = v
            .split(',')
            .map(|p| match p.split_once('-') {
                Some((a, b)) => format!("{}-{}", name(a, unit), name(b, unit)),
                None => name(p, unit),
            })
            .collect();
        Some(format!("{unit} {}", parts.join(",")))
    };
    let mut out = Vec::new();
    match (f[0], f[1]) {
        (m, h) if m.chars().all(|c| c.is_ascii_digit()) && h.chars().all(|c| c.is_ascii_digit()) => {
            out.push(format!("at {:02}:{:02}", h.parse::<u32>().ok()?, m.parse::<u32>().ok()?))
        }
        _ => {
            if let Some(x) = field(f[0], "minute") {
                out.push(x);
            } else {
                out.push("every minute".into());
            }
            if let Some(x) = field(f[1], "hour") {
                out.push(x);
            }
        }
    }
    for (v, u) in [(f[2], "day"), (f[3], "month"), (f[4], "weekday")] {
        if let Some(x) = field(v, u) {
            out.push(x);
        }
    }
    Some(out.join(", "))
}

pub fn b64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Token-level JSON re-indenter (validates brackets & strings).
fn json_reflow(s: &str, pretty: bool) -> Option<String> {
    let mut out = String::with_capacity(s.len() * 2);
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut esc = false;
    let mut stack = Vec::new();
    let nl = |out: &mut String, d: i32| {
        if pretty {
            out.push('\n');
            for _ in 0..d {
                out.push_str("  ");
            }
        }
    };
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            '{' | '[' => {
                stack.push(if c == '{' { '}' } else { ']' });
                out.push(c);
                // empty containers stay inline
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && chars[j] == *stack.last().unwrap() {
                    out.push(chars[j]);
                    stack.pop();
                    i = j + 1;
                    continue;
                }
                depth += 1;
                nl(&mut out, depth);
            }
            '}' | ']' => {
                if stack.pop() != Some(c) {
                    return None;
                }
                depth -= 1;
                nl(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                nl(&mut out, depth);
            }
            ':' => {
                out.push(':');
                if pretty {
                    out.push(' ');
                }
            }
            c if c.is_whitespace() => {}
            c if c.is_ascii_alphanumeric() || "+-.eE".contains(c) => out.push(c),
            _ => return None,
        }
        i += 1;
    }
    if in_str || !stack.is_empty() {
        return None;
    }
    Some(out)
}

fn json_pretty(s: &str) -> Option<String> {
    json_reflow(s, true)
}
fn json_minify(s: &str) -> Option<String> {
    json_reflow(s, false)
}

fn json_number(s: &str, key: &str) -> Option<i64> {
    let k = format!("\"{key}\"");
    let i = s.find(&k)? + k.len();
    let rest = s[i..].trim_start().strip_prefix(':')?.trim_start();
    rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alchemy() {
        assert_eq!(
            clean_url("https://example.com/a?utm_source=x&id=5&fbclid=abc#top"),
            "https://example.com/a?id=5#top"
        );
        assert_eq!(
            clean_url("https://www.amazon.com/Some-Thing/dp/B000123ABC/ref=sr_1_1?keywords=x&tag=y"),
            "https://www.amazon.com/dp/B000123ABC"
        );
        assert_eq!(clean_url("https://youtu.be/abc?si=XYZ"), "https://youtu.be/abc");
        assert_eq!(clean_url("https://blog.dev/p?tag=rust&utm_medium=x"), "https://blog.dev/p?tag=rust");
        assert!(transmute("1797000000", 0).unwrap().output.starts_with("2026-12-11"));
        assert_eq!(parse_iso("1970-01-02T00:00:00Z"), Some(86400));
        assert_eq!(parse_iso("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(describe_cron("0 */4 * * 1-5").unwrap(), "minute 0, every 4 hours, weekday Mon-Fri");
        assert_eq!(describe_cron("30 9 * * *").unwrap(), "at 09:30");
        assert_eq!(json_minify("{\n \"a\": [1, 2],\n \"b\": \"x y\"\n}").unwrap(), "{\"a\":[1,2],\"b\":\"x y\"}");
        assert_eq!(json_pretty("{\"a\":{}}").unwrap(), "{\n  \"a\": {}\n}");
        assert_eq!(transmute("aGVsbG8gd29ybGQ=", 0).unwrap().output, "hello world");
        assert_eq!(parse_color("#f80"), Some((255, 136, 0)));
        assert_eq!(parse_color("rgb(1, 2, 3)"), Some((1, 2, 3)));
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjMiLCJleHAiOjE3OTcwMDAwMDB9.sig";
        let a = transmute(jwt, 0).unwrap();
        assert_eq!(a.kind, "JWT");
        assert!(a.output.contains("\"sub\": \"123\""));
    }
}
