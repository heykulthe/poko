//! Poko's hands and eyes: the tools the model can call.
//!
//! Tier 0 tools only look, find, read or touch Poko's own things and run at
//! once. Tier 1 tools change your machine or send your data somewhere and
//! wait for your ✔ in her bubble. Every run is appended to actions.log, and
//! file moves/writes can be undone.

use super::cli;
use super::llm::{self, ToolSpec};
use super::{AgentEv, PetAct};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

/// Every tool Poko has. `web_search` is added only for providers without a
/// server-side search tool.
pub fn specs(client_web_search: bool) -> Vec<ToolSpec> {
    let s = |name, description, schema, tier| ToolSpec { name, description, schema, tier };
    let mut v = vec![
        s("look_at_screen", "Take a screenshot of the user's whole screen and look at it. Use it to see what they are looking at, read error dialogs, or understand an app before acting.", obj(json!({}), &[]), 1),
        s("read_file", "Read a text file (or extract the text of a PDF). Returns at most max_chars characters.", obj(json!({ "path": {"type": "string"}, "max_chars": {"type": "integer", "description": "default 20000"} }), &["path"]), 0),
        s("list_folder", "List a folder: names, sizes and modification dates, newest first.", obj(json!({ "path": {"type": "string"} }), &["path"]), 0),
        s("find_files", "Find files and folders by name anywhere under a folder (default: the home folder). Every word of the query must appear in the name. Newest first.", obj(json!({ "query": {"type": "string"}, "under": {"type": "string"} }), &["query"]), 0),
        s("search_text", "Search inside files for a text or regex pattern (like ripgrep). Returns matching lines with file names.", obj(json!({ "pattern": {"type": "string"}, "under": {"type": "string"} }), &["pattern", "under"]), 0),
        s("web_fetch", "Download a web page or JSON URL and return its readable text.", obj(json!({ "url": {"type": "string"} }), &["url"]), 0),
        s("system_check", "Check the computer's health: CPU load, memory, disk space, battery, temperature and the busiest processes.", obj(json!({}), &[]), 0),
        s("recent_errors", "Read the system log's recent errors (journalctl / macOS log).", obj(json!({}), &[]), 0),
        s("clipboard_read", "Read what the user last copied.", obj(json!({}), &[]), 1),
        s("clipboard_write", "Put text on the user's clipboard (they can paste it anywhere).", obj(json!({ "text": {"type": "string"} }), &["text"]), 0),
        s("save_note", "Save a Markdown note in the user's Poko vault. Use for long results: reports, drafts, comparisons, lists. Returns the file path.", obj(json!({ "title": {"type": "string"}, "markdown": {"type": "string"} }), &["title", "markdown"]), 0),
        s("remember", "Remember a fact or preference about the user for the future.", obj(json!({ "fact": {"type": "string"} }), &["fact"]), 0),
        s("forget", "Forget remembered facts that contain this text.", obj(json!({ "about": {"type": "string"} }), &["about"]), 0),
        s("remind", "Remind the user of something later (chime + bubble + notification).", obj(json!({ "in_minutes": {"type": "number"}, "what": {"type": "string"} }), &["in_minutes", "what"]), 0),
        s("notify", "Show the user a desktop notification (for things they should see even if they look away).", obj(json!({ "text": {"type": "string"} }), &["text"]), 0),
        s("open", "Open a URL, file or folder with the default app.", obj(json!({ "target": {"type": "string"} }), &["target"]), 0),
        s("pet_action", "Make Poko do something visible: one of dance, happy, think, sleep, zoomies, sad, wave, stretch.", obj(json!({ "action": {"type": "string"} }), &["action"]), 0),
        s("run_command", "Run a shell command (bash on Linux/macOS) and return its output and exit code. Use for anything the other tools can't do.", obj(json!({ "command": {"type": "string"}, "cwd": {"type": "string"}, "timeout_s": {"type": "integer", "description": "default 60, max 600"} }), &["command"]), 1),
        s("write_file", "Create or overwrite a text file (the old version is kept for undo). Set append to add to the end instead.", obj(json!({ "path": {"type": "string"}, "content": {"type": "string"}, "append": {"type": "boolean"} }), &["path", "content"]), 1),
        s("move", "Move or rename a file or folder (can be undone).", obj(json!({ "from": {"type": "string"}, "to": {"type": "string"} }), &["from", "to"]), 1),
        s("trash", "Move a file or folder to the trash (recoverable).", obj(json!({ "path": {"type": "string"} }), &["path"]), 1),
        s("type_text", "Type text into whatever app/field currently has keyboard focus, as if the user typed it.", obj(json!({ "text": {"type": "string"} }), &["text"]), 1),
        s("delegate_coding", "Hand a coding task to a coding agent (Claude Code, Codex or Gemini CLI) that works inside a project folder: it can read, edit and test the code there. Use for fixing bugs, failing tests, refactors, new features. Returns its summary and the changed files.", obj(json!({ "task": {"type": "string"}, "folder": {"type": "string"}, "agent": {"type": "string", "description": "claude | codex | gemini (default: whichever is installed)"} }), &["task", "folder"]), 1),
        s("kill_process", "Stop a running process by PID.", obj(json!({ "pid": {"type": "integer"} }), &["pid"]), 1),
    ];
    v.extend(super::hands::specs());
    if client_web_search {
        v.push(s("web_search", "Search the web. Returns titles, links and snippets; then web_fetch the best ones.", obj(json!({ "query": {"type": "string"} }), &["query"]), 0));
    }
    v
}

pub fn tier(name: &str, screen_ok: bool) -> u8 {
    match name {
        "look_at_screen" | "clipboard_read" if screen_ok => 0,
        _ => specs(true).iter().find(|t| t.name == name).map(|t| t.tier).unwrap_or(1),
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// `~/x` -> /home/me/x; relative paths are taken from home.
pub fn expand(p: &str) -> PathBuf {
    let p = p.trim();
    if p == "~" {
        return home();
    }
    if let Some(rest) = p.strip_prefix("~/") {
        return home().join(rest);
    }
    let pb = PathBuf::from(p);
    if pb.is_absolute() {
        pb
    } else {
        home().join(pb)
    }
}

pub(super) fn short_path(p: &Path) -> String {
    let h = home();
    match p.strip_prefix(&h) {
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => p.display().to_string(),
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n).collect();
        format!("{t}… [cut, {} more chars]", s.chars().count() - n)
    }
}

/// One line describing a tool call, for the ✔/✖ bubble and the log.
pub fn describe(name: &str, i: &Value) -> String {
    let p = |k| short_path(&expand(s(i, k)));
    match name {
        "look_at_screen" => "look at your screen (sends a screenshot to the AI)".into(),
        "clipboard_read" => "read your clipboard (sends it to the AI)".into(),
        "run_command" => format!("run `{}`{}", clip(s(i, "command"), 80), if s(i, "cwd").is_empty() { String::new() } else { format!(" in {}", p("cwd")) }),
        "write_file" => format!("{} {}", if i["append"] == true { "append to" } else { "write" }, p("path")),
        "move" => format!("move {} → {}", p("from"), p("to")),
        "trash" => format!("trash {}", p("path")),
        "type_text" => format!("type “{}”", clip(s(i, "text"), 60)),
        "delegate_coding" => format!("let {} work on {}: “{}”", agent_kind(s(i, "agent")).map(|k| k.name()).unwrap_or("a coding agent"), p("folder"), clip(s(i, "task"), 60)),
        "kill_process" => format!("stop process {}", i["pid"]),
        "read_file" => format!("read {}", p("path")),
        "find_files" => format!("look for “{}”", s(i, "query")),
        "web_fetch" => format!("read {}", s(i, "url")),
        other => super::hands::describe(other, i).unwrap_or_else(|| other.replace('_', " ")),
    }
}

/// Live status for her bubble while a tool runs.
pub fn status(name: &str, i: &Value) -> (String, &'static str) {
    let host = |u: &str| u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or("").to_string();
    match name {
        "look_at_screen" => ("👀 looking at ur screen…".into(), "read"),
        "read_file" => (format!("📖 reading {}…", expand(s(i, "path")).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()), "read"),
        "list_folder" | "find_files" | "search_text" => ("🔍 sniffing around…".into(), "search"),
        "web_fetch" => (format!("🌐 reading {}…", host(s(i, "url"))), "read"),
        "web_search" => (format!("🌐 searching “{}”…", clip(s(i, "query"), 24)), "search"),
        "system_check" | "recent_errors" => ("🩺 checking ur computer…".into(), "search"),
        "run_command" => (format!("⌨️ {}…", clip(s(i, "command"), 28)), "type"),
        "write_file" | "save_note" => ("✍️ writing…".into(), "type"),
        "move" | "trash" => ("📦 moving things…".into(), "type"),
        "type_text" => ("⌨️ typing…".into(), "type"),
        "delegate_coding" => ("🛠 coding agent on it…".into(), "type"),
        other => super::hands::status(other).unwrap_or(("✨ working…".into(), "think")),
    }
}

// ------------------------------------------------------------------ logs & undo

fn data_dir() -> PathBuf {
    // tests never touch the real config folder
    let d = if cfg!(test) { std::env::temp_dir().join(format!("poko-test-data-{}", std::process::id())) } else { crate::store::config_dir() };
    let _ = std::fs::create_dir_all(&d);
    d
}

fn log_action(line: &str) {
    use std::io::Write;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("actions.log")) {
        let _ = writeln!(f, "{now}\t{line}");
    }
}

pub(super) fn push_undo(entry: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("undo.log")) {
        let _ = writeln!(f, "{entry}");
    }
}

/// Undo the most recent file move/write. Returns what was undone.
/// Tests that touch the undo log take turns (it is one file per process).
#[cfg(test)]
pub(crate) static UNDO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn undo_last() -> Result<String, String> {
    let path = data_dir().join("undo.log");
    let text = std::fs::read_to_string(&path).map_err(|_| "nothing to undo".to_string())?;
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let last = lines.pop().ok_or("nothing to undo")?;
    if let Some(n) = last.strip_prefix("group\t").and_then(|n| n.trim().parse::<usize>().ok()) {
        // a batch (bulk rename): undo its moves together
        let _ = std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>());
        let mut back = 0;
        for _ in 0..n {
            if undo_last().is_ok() {
                back += 1;
            }
        }
        return Ok(format!("put {back} files back"));
    }
    let f: Vec<&str> = last.split('\t').collect();
    let msg = match f.as_slice() {
        ["move", from, to] => {
            std::fs::rename(to, from).map_err(|e| e.to_string())?;
            format!("moved {} back", short_path(Path::new(from)))
        }
        ["write", target, backup] => {
            if backup.is_empty() {
                std::fs::remove_file(target).map_err(|e| e.to_string())?;
                format!("removed {}", short_path(Path::new(target)))
            } else {
                std::fs::copy(backup, target).map_err(|e| e.to_string())?;
                format!("restored {}", short_path(Path::new(target)))
            }
        }
        _ => return Err("can't undo that one".into()),
    };
    let _ = std::fs::write(&path, lines.iter().map(|l| format!("{l}\n")).collect::<String>());
    log_action(&format!("undo\t{msg}"));
    Ok(msg)
}

// ------------------------------------------------------------------ running tools

pub struct Ctx<'a> {
    pub ev: &'a Sender<AgentEv>,
    pub cancel: &'a AtomicBool,
}

pub(super) fn text(t: impl Into<String>) -> Vec<Value> {
    vec![json!({ "type": "text", "text": t.into() })]
}

pub(super) fn sh(cmd: &str, cwd: Option<&Path>, timeout: Duration, cancel: &AtomicBool) -> Result<(i32, String), String> {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = Command::new("bash");
        c.args(["-c", cmd]);
        c
    };
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    // unique per call: watchers and the agent can run commands at the same time
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let out_path = std::env::temp_dir().join(format!("poko-cmd-{}-{n}.txt", std::process::id()));
    let f = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
    let f2 = f.try_clone().map_err(|e| e.to_string())?;
    let mut child = c.stdin(Stdio::null()).stdout(f).stderr(f2).spawn().map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let code = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st.code().unwrap_or(-1);
        }
        if cancel.load(Ordering::Relaxed) || t0.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            return Err(if cancel.load(Ordering::Relaxed) { "stopped".into() } else { format!("timed out after {}s", timeout.as_secs()) });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = std::fs::read(&out_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let s = String::from_utf8_lossy(&out);
    // keep the head and the tail: errors usually show up at the end
    let s = if s.len() > 16000 { format!("{}\n…\n{}", &s[..s.floor_char_boundary(6000)], &s[s.ceil_char_boundary(s.len() - 9000)..]) } else { s.to_string() };
    Ok((code, s))
}

/// A shell command with a timeout (for her watchers).
pub fn sh_pub(cmd: &str, timeout: Duration, cancel: &AtomicBool) -> Result<(i32, String), String> {
    sh(cmd, None, timeout, cancel)
}

pub(super) fn which(c: &str) -> bool {
    crate::sound::which(c).is_some()
}

fn agent_kind(name: &str) -> Option<cli::Kind> {
    let pick = match name.trim().to_lowercase().as_str() {
        "claude" | "claude code" => Some(cli::Kind::Claude),
        "codex" => Some(cli::Kind::Codex),
        "gemini" => Some(cli::Kind::Gemini),
        _ => None,
    };
    pick.filter(|k| k.installed()).or_else(|| [cli::Kind::Claude, cli::Kind::Codex, cli::Kind::Gemini].into_iter().find(|k| k.installed()))
}

/// Run a tool. Returns tool_result content blocks; Err means is_error.
pub fn run(name: &str, i: &Value, ctx: &Ctx) -> Result<Vec<Value>, String> {
    log_action(&format!("{name}\t{}", describe(name, i)));
    match name {
        "look_at_screen" => {
            let (bytes, media) = screenshot()?;
            Ok(vec![
                json!({ "type": "image", "source": { "type": "base64", "media_type": media, "data": llm::b64(&bytes) } }),
                json!({ "type": "text", "text": "screenshot of the user's screen just now" }),
            ])
        }
        "read_file" => {
            let p = expand(s(i, "path"));
            let max = i["max_chars"].as_u64().unwrap_or(20000).clamp(500, 200_000) as usize;
            let content = if p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false) {
                if !which("pdftotext") {
                    return Err("can't read PDFs: install poppler-utils (pdftotext)".into());
                }
                let o = Command::new("pdftotext").args(["-layout", &p.to_string_lossy(), "-"]).output().map_err(|e| e.to_string())?;
                String::from_utf8_lossy(&o.stdout).to_string()
            } else {
                let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", short_path(&p)))?;
                if b.iter().take(4096).filter(|&&c| c == 0).count() > 0 {
                    return Err(format!("{} is a binary file ({} bytes)", short_path(&p), b.len()));
                }
                String::from_utf8_lossy(&b).to_string()
            };
            Ok(text(clip(&content, max)))
        }
        "list_folder" => {
            let p = expand(s(i, "path"));
            let mut rows: Vec<(std::time::SystemTime, String)> = Vec::new();
            for e in std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", short_path(&p)))?.flatten() {
                let m = e.metadata().ok();
                let t = m.as_ref().and_then(|m| m.modified().ok()).unwrap_or(std::time::UNIX_EPOCH);
                let dir = m.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = m.as_ref().map(|m| m.len()).unwrap_or(0);
                rows.push((t, format!("{}{}\t{}\t{}", e.file_name().to_string_lossy(), if dir { "/" } else { "" }, if dir { "-".into() } else { human(size) }, ago(t))));
            }
            rows.sort_by_key(|r| std::cmp::Reverse(r.0));
            let n = rows.len();
            let mut out: Vec<String> = rows.into_iter().take(300).map(|r| r.1).collect();
            if n > 300 {
                out.push(format!("… and {} more", n - 300));
            }
            Ok(text(format!("{} ({n} entries)\n{}", short_path(&p), out.join("\n"))))
        }
        "find_files" => {
            let under = if s(i, "under").is_empty() { home() } else { expand(s(i, "under")) };
            let words: Vec<String> = s(i, "query").to_lowercase().split_whitespace().map(String::from).collect();
            let hits = find(&under, &words, ctx.cancel);
            if hits.is_empty() {
                return Ok(text(format!("nothing named like “{}” under {}", s(i, "query"), short_path(&under))));
            }
            Ok(text(hits.iter().map(|(t, p)| format!("{}\t{}", short_path(p), ago(*t))).collect::<Vec<_>>().join("\n")))
        }
        "search_text" => {
            let under = expand(s(i, "under"));
            let pat = s(i, "pattern");
            let (_, out) = if which("rg") {
                sh(&format!("rg -n --max-count 5 --max-columns 200 -S -- {} {} | head -n 120", shell_quote(pat), shell_quote(&under.to_string_lossy())), None, Duration::from_secs(30), ctx.cancel)?
            } else {
                sh(&format!("grep -rIn --exclude-dir=.git --exclude-dir=node_modules -m 5 -- {} {} | head -n 120", shell_quote(pat), shell_quote(&under.to_string_lossy())), None, Duration::from_secs(30), ctx.cancel)?
            };
            Ok(text(if out.trim().is_empty() { "no matches".into() } else { out }))
        }
        "web_fetch" => {
            let url = s(i, "url");
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err("only http(s) URLs".into());
            }
            let (status, ctype, body) = llm::get(url, &[("accept", "text/html,application/json,text/plain;q=0.9,*/*;q=0.5")], 3_000_000)?;
            let t = if ctype.contains("html") { html_text(&body) } else { body };
            Ok(text(format!("HTTP {status}\n{}", clip(&t, 40_000))))
        }
        "web_search" => {
            let q = s(i, "query");
            let url = format!("https://html.duckduckgo.com/html/?q={}", url_encode(q));
            let (_, _, body) = llm::get(&url, &[("accept", "text/html")], 1_500_000)?;
            Ok(text(ddg_results(&body)))
        }
        "system_check" => Ok(text(system_report(ctx.cancel))),
        "recent_errors" => {
            let cmd = if cfg!(target_os = "macos") {
                "log show --last 15m --style compact --predicate 'messageType == error' 2>/dev/null | tail -n 80"
            } else {
                "journalctl -p 3 -b -n 80 --no-pager -o short-iso 2>/dev/null || dmesg --level=err,crit 2>/dev/null | tail -n 60"
            };
            Ok(text(sh(cmd, None, Duration::from_secs(20), ctx.cancel)?.1))
        }
        "clipboard_read" => Ok(text(clip(&crate::utils::clipboard_get().unwrap_or_default(), 20000))),
        "clipboard_write" => {
            crate::utils::clipboard_set(s(i, "text"));
            Ok(text("on the clipboard"))
        }
        "save_note" => {
            let dir = crate::utils::vault_dir().join("notes");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let name: String = s(i, "title").chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { ' ' }).collect::<String>().trim().to_string();
            let name = if name.is_empty() { "note".into() } else { name };
            let mut p = dir.join(format!("{name}.md"));
            let mut n = 2;
            while p.exists() {
                p = dir.join(format!("{name} {n}.md"));
                n += 1;
            }
            std::fs::write(&p, s(i, "markdown")).map_err(|e| e.to_string())?;
            Ok(text(format!("saved {}", short_path(&p))))
        }
        "remember" => {
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Remember(s(i, "fact").into())));
            Ok(text("remembered"))
        }
        "forget" => {
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Forget(s(i, "about").into())));
            Ok(text("forgotten"))
        }
        "remind" => {
            let mins = i["in_minutes"].as_f64().unwrap_or(10.0).clamp(0.1, 60.0 * 24.0 * 30.0);
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Remind { in_secs: mins * 60.0, what: s(i, "what").into() }));
            Ok(text(format!("reminder set for {mins:.0} min from now")))
        }
        "open" => {
            let t = s(i, "target");
            let target = if t.contains("://") { t.to_string() } else { expand(t).to_string_lossy().to_string() };
            let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
            Command::new(opener).arg(&target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
            Ok(text(format!("opened {t}")))
        }
        "notify" => {
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Notify(s(i, "text").chars().take(300).collect())));
            Ok(text("notified"))
        }
        "pet_action" => {
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Animate(s(i, "action").into())));
            Ok(text("ok"))
        }
        "run_command" => {
            let cwd = (!s(i, "cwd").is_empty()).then(|| expand(s(i, "cwd")));
            let t = i["timeout_s"].as_u64().unwrap_or(60).clamp(1, 600);
            let (code, out) = sh(s(i, "command"), cwd.as_deref(), Duration::from_secs(t), ctx.cancel)?;
            Ok(text(format!("exit code {code}\n{out}")))
        }
        "write_file" => {
            let p = expand(s(i, "path"));
            let backup = if p.exists() {
                let b = data_dir().join("undo").join(format!("{}-{}", now_secs(), p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()));
                let _ = std::fs::create_dir_all(b.parent().unwrap());
                std::fs::copy(&p, &b).map_err(|e| e.to_string())?;
                b.to_string_lossy().to_string()
            } else {
                String::new()
            };
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            if i["append"] == true {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
                f.write_all(s(i, "content").as_bytes()).map_err(|e| e.to_string())?;
            } else {
                std::fs::write(&p, s(i, "content")).map_err(|e| e.to_string())?;
            }
            push_undo(&format!("write\t{}\t{backup}", p.display()));
            Ok(text(format!("wrote {} ({} bytes)", short_path(&p), s(i, "content").len())))
        }
        "move" => {
            let (from, mut to) = (expand(s(i, "from")), expand(s(i, "to")));
            if to.is_dir() {
                to = to.join(from.file_name().ok_or("bad source path")?);
            }
            if to.exists() {
                return Err(format!("{} already exists", short_path(&to)));
            }
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            if std::fs::rename(&from, &to).is_err() {
                // across disks: copy, then remove
                std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
                std::fs::remove_file(&from).map_err(|e| e.to_string())?;
            }
            push_undo(&format!("move\t{}\t{}", from.display(), to.display()));
            Ok(text(format!("moved to {}", short_path(&to))))
        }
        "trash" => {
            let p = expand(s(i, "path"));
            if !p.exists() {
                return Err(format!("{} doesn't exist", short_path(&p)));
            }
            if p == home() || p.parent().is_none() {
                return Err("refusing to trash the home folder or /".into());
            }
            let ok = if cfg!(target_os = "macos") {
                Command::new("osascript").args(["-e", &format!("tell application \"Finder\" to delete POSIX file \"{}\"", p.display())]).status().map(|s| s.success()).unwrap_or(false)
            } else {
                which("gio") && Command::new("gio").args(["trash", &p.to_string_lossy()]).status().map(|s| s.success()).unwrap_or(false)
            };
            if !ok {
                let t = home().join(".local/share/Trash/files");
                std::fs::create_dir_all(&t).map_err(|e| e.to_string())?;
                std::fs::rename(&p, t.join(p.file_name().unwrap_or_default())).map_err(|e| e.to_string())?;
            }
            Ok(text(format!("trashed {}", short_path(&p))))
        }
        "type_text" => type_text(s(i, "text")).map(|_| text("typed")),
        "kill_process" => {
            let pid = i["pid"].as_u64().ok_or("pid?")? as u32;
            Ok(text(if crate::utils::kill(pid, false) { format!("stopped {pid}") } else { format!("couldn't stop {pid}") }))
        }
        "delegate_coding" => {
            let kind = agent_kind(s(i, "agent")).ok_or("no coding agent installed (claude, codex or gemini CLI)")?;
            let dir = expand(s(i, "folder"));
            if !dir.is_dir() {
                return Err(format!("{} isn't a folder", short_path(&dir)));
            }
            let mut last = Instant::now() - Duration::from_secs(5);
            let out = cli::run(
                kind,
                s(i, "task"),
                "Work autonomously to finish the task. Run the tests or build when relevant. End with a 2-4 line summary of what you changed.",
                Some(&dir),
                cli::Mode::Edit,
                None,
                &mut |p| {
                    if let cli::Progress::Tool(t) = p {
                        if last.elapsed() > Duration::from_millis(700) {
                            last = Instant::now();
                            let _ = ctx.ev.send(AgentEv::Status(format!("🛠 {}", clip(&t, 30))));
                        }
                    }
                },
                ctx.cancel,
            )?;
            let diff = sh("git status --short 2>/dev/null | head -n 40", Some(&dir), Duration::from_secs(10), ctx.cancel).map(|r| r.1).unwrap_or_default();
            Ok(text(format!("{} {}:\n{}\n\nchanged files:\n{}", kind.name(), if out.ok { "finished" } else { "stopped with a problem" }, clip(&out.text, 6000), if diff.trim().is_empty() { "(none / not a git repo)" } else { &diff })))
        }
        other => super::hands::run(other, i, ctx).unwrap_or_else(|| Err(format!("unknown tool {other}"))),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn human(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.0} KB", n as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", n as f64 / 1_073_741_824.0),
    }
}

fn ago(t: std::time::SystemTime) -> String {
    let s = t.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    match s {
        0..=119 => "just now".into(),
        120..=7199 => format!("{} min ago", s / 60),
        7200..=172_799 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}

/// Walk a tree for names containing every word (skips hidden/build folders;
/// bounded in time and entries so it never hogs the machine).
pub fn find(root: &Path, words: &[String], cancel: &AtomicBool) -> Vec<(std::time::SystemTime, PathBuf)> {
    const SKIP: &[&str] = &["node_modules", "target", ".git", "__pycache__", ".cache", "venv", ".venv", "Library", ".local", ".cargo", ".rustup", ".npm", "snap"];
    let t0 = Instant::now();
    let mut hits = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    let mut seen = 0usize;
    while let Some((d, depth)) = stack.pop() {
        if seen > 400_000 || t0.elapsed() > Duration::from_secs(6) || cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            let name = e.file_name().to_string_lossy().to_string();
            let low = name.to_lowercase();
            let ft = e.file_type().ok();
            let is_dir = ft.map(|f| f.is_dir()).unwrap_or(false);
            if !words.is_empty() && words.iter().all(|w| low.contains(w.as_str())) {
                let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                hits.push((t, e.path()));
            }
            if is_dir && depth < 9 && !name.starts_with('.') && !SKIP.contains(&name.as_str()) {
                stack.push((e.path(), depth + 1));
            }
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.truncate(40);
    hits
}

/// Readable text from HTML: drop scripts/styles/tags, keep link targets.
pub fn html_text(h: &str) -> String {
    let mut out = String::with_capacity(h.len() / 3);
    let low = h.to_lowercase();
    let b = h.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            let rest = &low[i..];
            for tag in ["script", "style", "noscript", "svg", "head"] {
                if rest.starts_with(&format!("<{tag}")) {
                    if let Some(e) = rest.find(&format!("</{tag}>")) {
                        i += e + tag.len() + 3;
                        break;
                    }
                }
            }
            if i >= b.len() || b[i] != b'<' {
                continue;
            }
            let end = low[i..].find('>').map(|e| i + e + 1).unwrap_or(b.len());
            let tag = &low[i..end];
            if tag.starts_with("<a ") {
                if let Some(hp) = tag.find("href=\"") {
                    let href = &h[i + hp + 6..];
                    if let Some(q) = href.find('"') {
                        let href = &href[..q];
                        if href.starts_with("http") {
                            out.push_str(&format!(" [{href}] "));
                        }
                    }
                }
            }
            if tag.starts_with("<br") || tag.starts_with("<p") || tag.starts_with("</p") || tag.starts_with("<div") || tag.starts_with("<li") || tag.starts_with("<h") || tag.starts_with("<tr") {
                out.push('\n');
            }
            i = end;
        } else {
            let next = h[i..].find('<').map(|n| i + n).unwrap_or(b.len());
            out.push_str(&h[i..next]);
            i = next;
        }
    }
    let out = out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ");
    // collapse whitespace
    let mut lines: Vec<String> = Vec::new();
    for l in out.lines() {
        let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if !l.is_empty() {
            lines.push(l);
        }
    }
    lines.join("\n")
}

fn ddg_results(html: &str) -> String {
    let mut out = Vec::new();
    for chunk in html.split("class=\"result__a\"").skip(1).take(8) {
        let href = chunk.split("href=\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("");
        // DuckDuckGo wraps links: //duckduckgo.com/l/?uddg=<encoded>
        let link = href.split("uddg=").nth(1).map(|u| crate::utils::percent_decode(u.split('&').next().unwrap_or(""))).unwrap_or_else(|| href.to_string());
        let title = html_text(chunk.split('>').nth(1).and_then(|r| r.split("</a").next()).unwrap_or(""));
        let snip = chunk.split("result__snippet").nth(1).and_then(|r| r.split('>').nth(1)).and_then(|r| r.split("</a").next()).map(html_text).unwrap_or_default();
        out.push(format!("{title}\n{link}\n{snip}"));
    }
    if out.is_empty() {
        "no results (search may be rate-limited; try web_fetch on a known site)".into()
    } else {
        out.join("\n\n")
    }
}

fn system_report(cancel: &AtomicBool) -> String {
    let cmd = if cfg!(target_os = "macos") {
        "echo '# uptime/load'; uptime; echo '# memory'; vm_stat | head -n 10; echo '# disks'; df -h / ~ 2>/dev/null; echo '# battery'; pmset -g batt 2>/dev/null | tail -n 1; echo '# busiest (cpu%, mem%)'; ps -Ao pid,pcpu,pmem,comm -r | head -n 10"
    } else {
        "echo '# uptime/load'; uptime; echo '# cpus'; nproc; echo '# memory'; free -h; echo '# disks'; df -h -x tmpfs -x devtmpfs 2>/dev/null | head -n 12; \
         echo '# battery'; cat /sys/class/power_supply/BAT*/capacity 2>/dev/null; cat /sys/class/power_supply/BAT*/status 2>/dev/null; \
         echo '# temperature (C)'; for t in /sys/class/thermal/thermal_zone*/temp; do echo $(( $(cat $t) / 1000 )); done 2>/dev/null | sort -n | tail -n 3; \
         echo '# busiest by cpu'; ps -eo pid,pcpu,pmem,comm --sort=-pcpu | head -n 9; echo '# busiest by memory'; ps -eo pid,pmem,rss,comm --sort=-pmem | head -n 7"
    };
    sh(cmd, None, Duration::from_secs(15), cancel).map(|r| r.1).unwrap_or_else(|e| e)
}

/// The whole screen as an image (JPEG when possible), at most ~1568 px wide.
pub fn screenshot() -> Result<(Vec<u8>, &'static str), String> {
    let dir = std::env::temp_dir();
    let png = dir.join(format!("poko-shot-{}.png", std::process::id()));
    let ps = png.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&png);
    let tries: Vec<(&str, Vec<&str>)> = if cfg!(target_os = "macos") {
        vec![("screencapture", vec!["-x", "-C", &ps])]
    } else {
        vec![
            ("spectacle", vec!["-b", "-n", "-f", "-o", &ps]),
            ("grim", vec![&ps]),
            ("gnome-screenshot", vec!["-f", &ps]),
            ("maim", vec![&ps]),
            ("import", vec!["-window", "root", &ps]),
        ]
    };
    let mut ok = false;
    for (cmd, args) in &tries {
        if !which(cmd) {
            continue;
        }
        let st = Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if st.map(|s| s.success()).unwrap_or(false) && std::fs::metadata(&png).map(|m| m.len() > 0).unwrap_or(false) {
            ok = true;
            break;
        }
    }
    if !ok {
        return Err("couldn't take a screenshot (install spectacle, gnome-screenshot, grim or maim)".into());
    }
    // shrink: models see ~1568 px on the long side anyway
    let jpg = dir.join(format!("poko-shot-{}.jpg", std::process::id()));
    let shrunk = ["magick", "convert"].iter().find(|c| which(c)).map(|c| {
        Command::new(c).args([ps.as_str(), "-resize", "1568x1568>", "-quality", "80", &jpg.to_string_lossy()]).status().map(|s| s.success()).unwrap_or(false)
    });
    let out = if shrunk == Some(true) { (std::fs::read(&jpg).map_err(|e| e.to_string())?, "image/jpeg") } else { (std::fs::read(&png).map_err(|e| e.to_string())?, "image/png") };
    let _ = std::fs::remove_file(&png);
    let _ = std::fs::remove_file(&jpg);
    if out.0.len() > 4_800_000 {
        return Err("the screenshot is too big to send (install ImageMagick so Poko can shrink it)".into());
    }
    Ok(out)
}

fn type_text(t: &str) -> Result<(), String> {
    let run = |c: &str, a: &[&str]| Command::new(c).args(a).status().map(|s| s.success()).unwrap_or(false);
    let ok = if cfg!(target_os = "macos") {
        let esc = t.replace('\\', "\\\\").replace('"', "\\\"");
        run("osascript", &["-e", &format!("tell application \"System Events\" to keystroke \"{esc}\"")])
    } else if which("wtype") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        run("wtype", &["--", t])
    } else if which("ydotool") {
        run("ydotool", &["type", "--", t])
    } else if which("xdotool") {
        run("xdotool", &["type", "--delay", "8", "--", t])
    } else {
        // no typing tool: put it on the clipboard instead
        crate::utils::clipboard_set(t);
        return Err("no typing tool installed (wtype / ydotool / xdotool). i put the text on ur clipboard instead, just paste it".into());
    };
    if ok {
        Ok(())
    } else {
        Err("typing failed".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schemas_are_strict_objects() {
        for t in specs(true) {
            assert_eq!(t.schema["type"], "object", "{}", t.name);
            assert_eq!(t.schema["additionalProperties"], false, "{}", t.name);
            let props = t.schema["properties"].as_object().unwrap();
            for r in t.schema["required"].as_array().unwrap() {
                assert!(props.contains_key(r.as_str().unwrap()), "{}: required {r} missing", t.name);
            }
        }
        assert_eq!(tier("run_command", true), 1);
        assert_eq!(tier("look_at_screen", false), 1);
        assert_eq!(tier("look_at_screen", true), 0);
        assert_eq!(tier("find_files", false), 0);
        assert_eq!(tier("made_up", false), 1, "unknown tools need a confirm");
    }

    #[test]
    fn html_to_text() {
        let t = html_text("<html><head><title>x</title><script>var a=1</script></head><body><h1>Hello &amp; hi</h1><p>one <a href=\"https://e.com\">link</a></p></body></html>");
        assert!(t.contains("Hello & hi") && t.contains("[https://e.com]") && !t.contains("var a"), "{t}");
    }

    #[test]
    fn file_tools_and_undo() {
        let _g = UNDO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("poko-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let cancel = AtomicBool::new(false);
        let ctx = Ctx { ev: &tx, cancel: &cancel };
        let f = d.join("a.txt");
        run("write_file", &json!({"path": f.to_string_lossy(), "content": "v1"}), &ctx).unwrap();
        run("write_file", &json!({"path": f.to_string_lossy(), "content": "v2"}), &ctx).unwrap();
        let r = run("read_file", &json!({"path": f.to_string_lossy()}), &ctx).unwrap();
        assert_eq!(r[0]["text"], "v2");
        let g = d.join("sub");
        run("move", &json!({"from": f.to_string_lossy(), "to": g.join("b.txt").to_string_lossy()}), &ctx).unwrap();
        assert!(g.join("b.txt").exists() && !f.exists());
        let hits = find(&d, &["b.txt".into()], &cancel);
        assert_eq!(hits.len(), 1);
        let (code, out) = sh("echo hello; exit 3", None, Duration::from_secs(5), &cancel).unwrap();
        assert_eq!((code, out.trim()), (3, "hello"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
