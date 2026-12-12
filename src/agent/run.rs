//! The agent loop: model turn → tools (with your OK where needed) → model
//! turn … until it has an answer. Runs on its own thread.

use super::config::AiConfig;
use super::llm::{Effort, Request};
use super::{persona, tools, AgentCmd, AgentEv, AgentHandle, Context};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Task {
    pub prompt: String,
    /// images to show the model with the prompt (PNG/JPEG bytes, media type)
    pub images: Vec<(Vec<u8>, &'static str)>,
    /// the conversation so far (from earlier `Done` events)
    pub history: Vec<Value>,
    pub ctx: Context,
}

const MAX_STEPS: usize = 25;
/// A ✔/✖ question waits this long, then counts as ✖.
const CONFIRM_WAIT: Duration = Duration::from_secs(180);

pub fn spawn(task: Task, cfg: AiConfig) -> AgentHandle {
    let (etx, erx) = channel();
    let (ctx_tx, crx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let _ = std::thread::Builder::new().name("poko-agent".into()).spawn(move || {
        if let Err(e) = run(task, &cfg, &etx, &crx, &c2) {
            let _ = etx.send(AgentEv::Error(if c2.load(Ordering::Relaxed) { "stopped".into() } else { e }));
        }
    });
    AgentHandle { rx: erx, tx: ctx_tx, cancel }
}

fn user_message(prompt: &str, images: &[(Vec<u8>, &'static str)]) -> Value {
    let mut content: Vec<Value> = images
        .iter()
        .map(|(b, m)| json!({ "type": "image", "source": { "type": "base64", "media_type": m, "data": super::llm::b64(b) } }))
        .collect();
    content.push(json!({ "type": "text", "text": prompt }));
    json!({ "role": "user", "content": content })
}

/// Ask for a ✔ and wait for it (or ✖, timeout, stop).
fn confirm(ev: &Sender<AgentEv>, cmds: &Receiver<AgentCmd>, cancel: &AtomicBool, id: u64, what: String) -> bool {
    if ev.send(AgentEv::Confirm { id, what }).is_err() {
        return false;
    }
    let t0 = Instant::now();
    while t0.elapsed() < CONFIRM_WAIT {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        match cmds.recv_timeout(Duration::from_millis(200)) {
            Ok(AgentCmd::Confirm { id: got, ok }) if got == id => return ok,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
    false
}

pub fn run(task: Task, cfg: &AiConfig, ev: &Sender<AgentEv>, cmds: &Receiver<AgentCmd>, cancel: &AtomicBool) -> Result<(), String> {
    let provider = cfg.build()?;
    let own = provider.runs_own_tools();
    let first_party = cfg.resolved().as_deref() == Some("anthropic");
    let system = persona::system_prompt(cfg.style, &task.ctx, own);
    let specs = if own { vec![] } else { tools::specs(!first_party) };
    let mut msgs = task.history;
    msgs.push(user_message(&task.prompt, &task.images));
    let _ = ev.send(AgentEv::Anim("think"));
    let _ = ev.send(AgentEv::Status("💭 thinking…".into()));
    let mut usage = (0u64, 0u64);
    let mut cost: Option<f64> = None;
    let mut model = String::new();
    let mut answer = String::new();
    let mut confirm_id = 0u64;
    for _step in 0..MAX_STEPS {
        if cancel.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let req = Request {
            system: &system,
            messages: &msgs,
            tools: &specs,
            effort: if cfg.effort == Effort::Low && msgs.len() > 2 { Effort::Medium } else { cfg.effort },
            max_tokens: 32_000,
            web_search: first_party,
        };
        let label = provider.label();
        let reply = provider.send(&req, &mut |t| {
            let _ = ev.send(match t.strip_prefix('\0') {
                Some(status) => AgentEv::Status(status.to_string()),
                None => AgentEv::Text(t.to_string()),
            });
        }, cancel)
        .map_err(|e| if e == "stopped" { e } else { format!("{label}: {e}") })?;
        usage.0 += reply.usage.0;
        usage.1 += reply.usage.1;
        if let Some(c) = reply.cost {
            *cost.get_or_insert(0.0) += c;
        }
        model = if reply.model.is_empty() { label.clone() } else { reply.model.clone() };
        let text = reply.text();
        if !text.trim().is_empty() {
            answer = text;
        }
        let stop = reply.stop.clone();
        let calls: Vec<Value> = reply.content.iter().filter(|b| b["type"] == "tool_use").cloned().collect();
        msgs.push(json!({ "role": "assistant", "content": reply.content }));
        match stop.as_str() {
            "tool_use" if !calls.is_empty() => {
                let mut results = Vec::new();
                for c in calls {
                    let id = c["id"].clone();
                    let name = c["name"].as_str().unwrap_or("");
                    let input = &c["input"];
                    let res: Result<Vec<Value>, String> = if input["__invalid_json"] == true {
                        Err("INVALID_JSON: the tool input was cut off or malformed. Send the call again with complete, valid JSON.".into())
                    } else if let Some(spec) = specs.iter().find(|s| s.name == name) {
                        match super::llm::valid_input(spec, input) {
                            Err(e) => Err(format!("invalid input: {e}")),
                            Ok(()) => {
                                let ok = tools::tier(name, cfg.screen_ok) == 0 || {
                                    confirm_id += 1;
                                    confirm(ev, cmds, cancel, confirm_id, tools::describe(name, input))
                                };
                                if ok {
                                    let (st, anim) = tools::status(name, input);
                                    let _ = ev.send(AgentEv::Status(st));
                                    let _ = ev.send(AgentEv::Anim(anim));
                                    tools::run(name, input, &tools::Ctx { ev, cancel })
                                } else {
                                    Err("the user said no to this step. Don't retry it; ask or offer something else.".into())
                                }
                            }
                        }
                    } else {
                        Err(format!("unknown tool {name}"))
                    };
                    results.push(match res {
                        Ok(content) => json!({ "type": "tool_result", "tool_use_id": id, "content": content }),
                        Err(e) => json!({ "type": "tool_result", "tool_use_id": id, "content": e, "is_error": true }),
                    });
                }
                // all results of one turn go back in a single message
                msgs.push(json!({ "role": "user", "content": results }));
                let _ = ev.send(AgentEv::Status("💭 thinking…".into()));
            }
            "pause_turn" => {} // a long server-side step (web search): just continue
            "refusal" => {
                answer = "mrr… can't help with that one 😿".into();
                break;
            }
            "max_tokens" => {
                answer.push('…');
                break;
            }
            _ => break,
        }
    }
    let _ = ev.send(AgentEv::Done { text: answer, history: compact(msgs), usage, cost, model });
    Ok(())
}

/// Keep conversations bounded. Past a size, restart from a plain-text recap
/// of the recent exchanges (never editing turns in place: providers tie
/// thinking blocks to an unchanged history).
pub fn compact(msgs: Vec<Value>) -> Vec<Value> {
    let size: usize = msgs.iter().map(|m| m.to_string().len()).sum();
    if msgs.len() <= 40 && size <= 600_000 {
        return msgs;
    }
    let mut lines = Vec::new();
    for m in &msgs {
        let role = if m["role"] == "user" { "user" } else { "poko" };
        let text: String = match &m["content"] {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join(" "),
            _ => String::new(),
        };
        if !text.trim().is_empty() {
            lines.push(format!("{role}: {}", text.chars().take(400).collect::<String>()));
        }
    }
    let recent: Vec<String> = lines.into_iter().rev().take(16).collect::<Vec<_>>().into_iter().rev().collect();
    vec![
        json!({ "role": "user", "content": format!("(our chat so far, summarized)\n{}", recent.join("\n")) }),
        json!({ "role": "assistant", "content": "got it 🐾" }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::llm::{Provider, Reply};
    use std::sync::Mutex;

    /// A scripted model: asks to write a file (needs ✔), then answers.
    struct Script(Mutex<Vec<Reply>>);
    impl Provider for Script {
        fn label(&self) -> String {
            "script".into()
        }
        fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), _c: &AtomicBool) -> Result<Reply, String> {
            // the model always sees tool results answered in one message
            if let Some(last) = req.messages.last() {
                if last["content"][0]["type"] == "tool_result" {
                    assert!(last["content"].as_array().unwrap().iter().all(|b| b["type"] == "tool_result"));
                }
            }
            let r = self.0.lock().unwrap().remove(0);
            on_text(&r.text());
            Ok(r)
        }
    }

    fn drive(script: Vec<Reply>, approve: bool) -> (Vec<AgentEv>, Vec<Value>) {
        let p = Script(Mutex::new(script));
        let (etx, erx) = channel();
        let (ctx_tx, crx) = channel();
        let cancel = AtomicBool::new(false);
        // run the loop body with the scripted provider
        let specs = tools::specs(true);
        let mut msgs = vec![user_message("tidy my notes", &[])];
        let mut events = Vec::new();
        for _ in 0..5 {
            let reply = p.send(&Request { system: "", messages: &msgs, tools: &specs, effort: Effort::Low, max_tokens: 100, web_search: false }, &mut |_| {}, &cancel).unwrap();
            let calls: Vec<Value> = reply.content.iter().filter(|b| b["type"] == "tool_use").cloned().collect();
            let stop = reply.stop.clone();
            msgs.push(json!({ "role": "assistant", "content": reply.content }));
            if stop != "tool_use" {
                break;
            }
            let mut results = Vec::new();
            for c in calls {
                let name = c["name"].as_str().unwrap();
                let ok = tools::tier(name, false) == 0 || {
                    ctx_tx.send(AgentCmd::Confirm { id: 1, ok: approve }).unwrap();
                    confirm(&etx, &crx, &cancel, 1, tools::describe(name, &c["input"]))
                };
                results.push(json!({ "type": "tool_result", "tool_use_id": c["id"], "content": if ok { "done" } else { "the user said no" }, "is_error": !ok }));
            }
            msgs.push(json!({ "role": "user", "content": results }));
        }
        while let Ok(e) = erx.try_recv() {
            events.push(e);
        }
        (events, msgs)
    }

    fn tool_reply() -> Reply {
        Reply {
            content: vec![
                json!({"type":"text","text":"on it"}),
                json!({"type":"tool_use","id":"t1","name":"move","input":{"from":"~/a","to":"~/b"}}),
                json!({"type":"tool_use","id":"t2","name":"find_files","input":{"query":"notes"}}),
            ],
            stop: "tool_use".into(),
            usage: (1, 1),
            ..Default::default()
        }
    }

    #[test]
    fn risky_steps_ask_first_and_results_come_back_together() {
        let done = Reply { content: vec![json!({"type":"text","text":"done ✨"})], stop: "end_turn".into(), usage: (1, 1), ..Default::default() };
        let (events, msgs) = drive(vec![tool_reply(), done], false);
        assert!(events.iter().any(|e| matches!(e, AgentEv::Confirm { what, .. } if what.starts_with("move"))));
        assert!(!events.iter().any(|e| matches!(e, AgentEv::Confirm { what, .. } if what.contains("look for"))), "tier 0 needs no OK");
        let res = &msgs[2]["content"];
        assert_eq!(res.as_array().unwrap().len(), 2);
        assert_eq!(res[0]["is_error"], true, "a ✖ becomes an error result");
        assert_eq!(msgs.last().unwrap()["content"][0]["text"], "done ✨");
    }

    #[test]
    fn compacting_keeps_a_valid_conversation() {
        let mut msgs = Vec::new();
        for i in 0..50 {
            msgs.push(json!({"role":"user","content":format!("q{i}")}));
            msgs.push(json!({"role":"assistant","content":[{"type":"thinking","thinking":"","signature":"s"},{"type":"text","text":format!("a{i}")}]}));
        }
        let c = compact(msgs);
        assert_eq!(c.len(), 2);
        assert!(c[0]["content"].as_str().unwrap().contains("a49"));
        assert_eq!(c[1]["role"], "assistant");
    }
}
