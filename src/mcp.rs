//! `poko mcp`: Poko's tools as an MCP server (stdio, JSON-RPC 2.0).
//!
//! Claude Code (and Claude Desktop, Cursor, …) get every one of her powers:
//! seeing the screen, files, commands, notes, reminders, notifications. Risky
//! tools still need your OK: the server asks the running Poko, who shows her
//! Allow / Deny card, and waits for the answer.

use crate::agent::{tools, AgentEv, PetAct};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Tools Claude Code already has (and does better itself).
const SKIP: &[&str] = &["web_search", "web_fetch", "read_file", "search_text", "delegate_coding"];

fn send(line: &str) -> bool {
    // tests never talk to a real, running Poko
    !cfg!(test) && crate::ipc_send(line)
}

/// Ask the running Poko to approve a step; false if she isn't running or you said no.
fn confirm(what: &str) -> bool {
    if cfg!(test) {
        return false;
    }
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(crate::socket_path()) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(190)));
    if writeln!(s, "confirm {}", what.replace('\n', " ")).is_err() {
        return false;
    }
    let mut line = String::new();
    let _ = BufReader::new(&s).read_line(&mut line);
    line.trim() == "yes"
}

fn result(content: Vec<Value>, is_error: bool) -> Value {
    let content: Vec<Value> = content
        .into_iter()
        .map(|b| match b["type"].as_str() {
            Some("image") => json!({ "type": "image", "data": b["source"]["data"], "mimeType": b["source"]["media_type"] }),
            _ => json!({ "type": "text", "text": b["text"].as_str().unwrap_or("") }),
        })
        .collect();
    json!({ "content": content, "isError": is_error })
}

fn call(name: &str, args: &Value) -> Value {
    let specs = tools::specs(false);
    let Some(spec) = specs.iter().find(|s| s.name == name && !SKIP.contains(&s.name)) else {
        return result(vec![json!({ "type": "text", "text": format!("unknown tool {name}") })], true);
    };
    if let Err(e) = crate::agent::llm::valid_input(spec, args) {
        return result(vec![json!({ "type": "text", "text": format!("invalid input: {e}") })], true);
    }
    let screen_ok = crate::agent::config::AiConfig::load().screen_ok;
    if tools::tier(name, screen_ok) > 0 && !confirm(&tools::describe(name, args)) {
        return result(vec![json!({ "type": "text", "text": "the user said no to this step (or Poko isn't running to ask). Don't retry it; ask or offer something else." })], true);
    }
    let (st, _) = tools::status(name, args);
    send(&format!("status {st}"));
    let (tx, rx) = std::sync::mpsc::channel::<AgentEv>();
    let cancel = AtomicBool::new(false);
    let out = tools::run(name, args, &tools::Ctx { ev: &tx, cancel: &cancel });
    // things only the pet can do (reminders, memory, moods, notifications)
    while let Ok(ev) = rx.try_recv() {
        if let AgentEv::Pet(p) = ev {
            let line = match p {
                PetAct::Remind { in_secs, what } => format!("petact remind {in_secs:.0} {what}"),
                PetAct::Remember(f) => format!("petact remember {f}"),
                PetAct::Forget(f) => format!("petact forget {f}"),
                PetAct::Notify(m) => format!("petact notify {m}"),
                PetAct::Animate(a) => format!("petact animate {a}"),
                PetAct::Watch(w) => format!("petact watch {w}"),
                PetAct::Unwatch(l) => format!("petact unwatch {l}"),
            };
            send(&line.replace('\n', " "));
        }
    }
    match out {
        Ok(c) => result(c, false),
        Err(e) => result(vec![json!({ "type": "text", "text": e })], true),
    }
}

/// Answer one JSON-RPC message (None for notifications).
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned()?;
    let method = msg["method"].as_str().unwrap_or("");
    let res = match method {
        "initialize" => json!({
            "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "poko", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Poko's hands and eyes on the user's computer: look at the screen, find/list/move/trash files, run commands, check system health, clipboard, notes, reminders and notifications. Steps that change things are approved by the user in Poko's chat.",
        }),
        "ping" => json!({}),
        "tools/list" => {
            let list: Vec<Value> = tools::specs(false)
                .into_iter()
                .filter(|s| !SKIP.contains(&s.name))
                .map(|s| json!({ "name": s.name, "description": s.description, "inputSchema": s.schema }))
                .collect();
            json!({ "tools": list })
        }
        "tools/call" => call(msg["params"]["name"].as_str().unwrap_or(""), &msg["params"]["arguments"]),
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("unknown method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": res }))
}

/// `poko mcp`: serve on stdin/stdout until the client goes away.
pub fn serve() -> i32 {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let r: Vec<Value> = batch.iter().filter_map(handle).collect();
                (!r.is_empty()).then_some(Value::Array(r))
            }
            Ok(msg) => handle(&msg),
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } })),
        };
        if let Some(r) = reply {
            if writeln!(out, "{r}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    0
}

/// The MCP config that attaches Poko's tools to a Claude Code run.
pub fn claude_config() -> String {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "poko".into());
    json!({ "mcpServers": { "poko": { "type": "stdio", "command": exe, "args": ["mcp"] } } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mcp_round_trip() {
        let init = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "poko");
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none(), "notifications get no reply");
        let list = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"look_at_screen") && names.contains(&"run_command") && names.contains(&"remind"), "{names:?}");
        assert!(!names.contains(&"web_search"), "Claude Code has its own");
        // a safe tool runs
        let d = std::env::temp_dir().join(format!("poko-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("note.txt"), "hi").unwrap();
        let r = handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_folder","arguments":{"path": d.to_string_lossy()}}})).unwrap();
        assert_eq!(r["result"]["isError"], false);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("note.txt"));
        // a risky one without anyone to approve it is refused
        let r = handle(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"trash","arguments":{"path": d.join("note.txt").to_string_lossy()}}})).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(d.join("note.txt").exists(), "nothing happened without an OK");
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(handle(&json!({"jsonrpc":"2.0","id":5,"method":"nope"})).unwrap()["error"]["code"], -32601);
    }
}
