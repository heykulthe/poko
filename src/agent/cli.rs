//! Installed AI command-line tools as backends: Claude Code (`claude -p`),
//! Codex (`codex exec`) and Gemini CLI (`gemini -p`). They reuse your
//! existing login/subscription and bring their own tools; Poko streams what
//! they do. The same runners power "delegate this coding task".

use super::llm::{Provider, Reply, Request};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Claude,
    Codex,
    Gemini,
}

impl Kind {
    pub fn bin(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::Gemini => "gemini",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Claude => "Claude Code",
            Kind::Codex => "Codex",
            Kind::Gemini => "Gemini CLI",
        }
    }
    pub fn installed(self) -> bool {
        crate::sound::which(self.bin()).is_some()
    }
}

/// Live progress from a CLI run.
pub enum Progress {
    Text(String),
    /// it's using a tool: "Read src/main.rs", "Bash cargo test"
    Tool(String),
}

/// What a finished run produced.
pub struct Outcome {
    pub text: String,
    pub session: Option<String>,
    pub ok: bool,
}

/// How much a run may do on its own.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// look, search and answer; no edits, no commands
    ReadOnly,
    /// edit files in its working directory (you OK'd the task)
    Edit,
}

/// Run one task with a CLI agent in `dir`, streaming progress.
pub fn run(kind: Kind, prompt: &str, system: &str, dir: Option<&std::path::Path>, mode: Mode, resume: Option<&str>, on: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<Outcome, String> {
    let mut cmd = Command::new(kind.bin());
    match kind {
        Kind::Claude => {
            cmd.args(["-p", prompt, "--output-format", "stream-json", "--verbose"]);
            if !system.is_empty() {
                cmd.args(["--append-system-prompt", system]);
            }
            if let Some(s) = resume {
                cmd.args(["--resume", s]);
            }
            match mode {
                // her own tools (screen, files, commands, reminders…) come in
                // through `poko mcp`; risky ones still ask you in her chat
                Mode::ReadOnly => cmd.args([
                    "--mcp-config",
                    &crate::mcp::claude_config(),
                    "--strict-mcp-config",
                    "--allowedTools",
                    "mcp__poko Read Glob Grep WebSearch WebFetch",
                    "--permission-mode",
                    "default",
                ]),
                Mode::Edit => cmd.args(["--permission-mode", "acceptEdits"]),
            };
        }
        Kind::Codex => {
            cmd.arg("exec");
            if mode == Mode::Edit {
                cmd.arg("--full-auto");
            }
            cmd.arg(if system.is_empty() { prompt.to_string() } else { format!("{system}\n\n{prompt}") });
        }
        Kind::Gemini => {
            cmd.arg("-p").arg(if system.is_empty() { prompt.to_string() } else { format!("{system}\n\n{prompt}") });
            if mode == Mode::Edit {
                cmd.arg("--yolo");
            }
        }
    }
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("couldn't start {}: {e}", kind.bin()))?;
    let out = child.stdout.take().ok_or("no output")?;
    let mut text = String::new();
    let mut session = None;
    let mut ok = true;
    for line in BufReader::new(out).lines() {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".into());
        }
        let Ok(line) = line else { break };
        if kind != Kind::Claude {
            on(Progress::Text(format!("{line}\n")));
            text.push_str(&line);
            text.push('\n');
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        match v["type"].as_str().unwrap_or("") {
            "system" => {
                if let Some(s) = v["session_id"].as_str() {
                    session = Some(s.to_string());
                }
            }
            "assistant" => {
                for b in v["message"]["content"].as_array().cloned().unwrap_or_default() {
                    match b["type"].as_str().unwrap_or("") {
                        "text" => on(Progress::Text(b["text"].as_str().unwrap_or("").to_string())),
                        "tool_use" => on(Progress::Tool(describe_tool(&b))),
                        _ => {}
                    }
                }
            }
            "result" => {
                text = v["result"].as_str().unwrap_or("").to_string();
                ok = !v["is_error"].as_bool().unwrap_or(false);
                if let Some(s) = v["session_id"].as_str() {
                    session = Some(s.to_string());
                }
            }
            _ => {}
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() && text.trim().is_empty() {
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut err);
        }
        return Err(format!("{} failed: {}", kind.name(), err.lines().last().unwrap_or("unknown error")));
    }
    Ok(Outcome { text: text.trim().to_string(), session, ok: ok && status.success() })
}

fn describe_tool(b: &Value) -> String {
    let name = match b["name"].as_str().unwrap_or("tool") {
        "Bash" => "running",
        "Read" => "reading",
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => "editing",
        "Grep" | "Glob" | "LS" => "searching",
        "WebSearch" => "searching the web for",
        "WebFetch" => "reading",
        "TodoWrite" => "planning",
        "Task" | "Agent" => "asking a helper",
        other => other,
    };
    let i = &b["input"];
    let arg = i["file_path"].as_str().or(i["command"].as_str()).or(i["pattern"].as_str()).or(i["url"].as_str()).or(i["query"].as_str()).unwrap_or("");
    let arg: String = arg.chars().take(60).collect();
    let arg = arg.replace(&std::env::var("HOME").unwrap_or_default(), "~");
    if arg.is_empty() {
        format!("{name}…")
    } else {
        format!("{name} {arg}…")
    }
}

/// A CLI as the chat backend: each turn sends your latest message; the
/// conversation continues in the CLI's own session.
pub struct CliProvider {
    pub kind: Kind,
    session: Mutex<Option<String>>,
}

impl CliProvider {
    pub fn new(kind: Kind) -> CliProvider {
        CliProvider { kind, session: Mutex::new(None) }
    }
}

impl Provider for CliProvider {
    fn label(&self) -> String {
        format!("{} (your login)", self.kind.name())
    }
    fn runs_own_tools(&self) -> bool {
        true
    }
    fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
        let last = req.messages.last().map(|m| match &m["content"] {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
            _ => String::new(),
        });
        let prompt = last.unwrap_or_default();
        let resume = self.session.lock().unwrap().clone();
        let mut streamed = String::new();
        let out = run(
            self.kind,
            &prompt,
            req.system,
            None,
            Mode::ReadOnly,
            resume.as_deref(),
            &mut |p| match p {
                Progress::Text(t) => {
                    on_text(&t);
                    streamed.push_str(&t);
                }
                // "\0…" marks a status line (the agent loop shows it, it isn't reply text)
                Progress::Tool(t) => on_text(&format!("\0{t}")),
            },
            cancel,
        )?;
        if out.session.is_some() {
            *self.session.lock().unwrap() = out.session;
        }
        let text = if out.text.is_empty() { streamed } else { out.text };
        Ok(Reply { content: vec![json!({ "type": "text", "text": text })], stop: "end_turn".into(), usage: (0, 0) })
    }
}
