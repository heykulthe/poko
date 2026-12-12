//! GPT through the OpenAI Chat Completions API. The base URL is configurable,
//! so OpenRouter and any OpenAI-compatible server work too.

use super::llm::{self, Provider, Reply, Request};
use super::sse::Sse;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct OpenAi {
    pub key: String,
    pub model: String,
    /// https://api.openai.com/v1 (or https://openrouter.ai/api/v1, ...)
    pub base: String,
}

/// Neutral (Anthropic-style) conversation -> Chat Completions messages.
pub fn to_messages(system: &str, msgs: &[Value]) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system })];
    for m in msgs {
        let role = m["role"].as_str().unwrap_or("user");
        let blocks: Vec<Value> = match &m["content"] {
            Value::String(s) => vec![json!({ "type": "text", "text": s })],
            Value::Array(a) => a.clone(),
            _ => vec![],
        };
        if role == "assistant" {
            let text: String = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
            let calls: Vec<Value> = blocks
                .iter()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| json!({ "id": b["id"], "type": "function", "function": { "name": b["name"], "arguments": b["input"].to_string() } }))
                .collect();
            let mut msg = json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { Value::String(text) } });
            if !calls.is_empty() {
                msg["tool_calls"] = Value::Array(calls);
            }
            out.push(msg);
            continue;
        }
        // user turn: tool results become `tool` messages, the rest one user message
        let mut parts: Vec<Value> = Vec::new();
        for b in &blocks {
            match b["type"].as_str().unwrap_or("") {
                "tool_result" => out.push(json!({ "role": "tool", "tool_call_id": b["tool_use_id"], "content": result_text(b) })),
                "text" => parts.push(json!({ "type": "text", "text": b["text"] })),
                "image" => parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{};base64,{}", b["source"]["media_type"].as_str().unwrap_or("image/png"), b["source"]["data"].as_str().unwrap_or("")) }
                })),
                _ => {}
            }
        }
        if !parts.is_empty() {
            out.push(json!({ "role": "user", "content": parts }));
        }
    }
    out
}

/// Tool-result content as plain text (images are described, not sent: chat
/// completions don't accept images in tool messages).
pub fn result_text(b: &Value) -> String {
    match &b["content"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|p| if p["type"] == "text" { p["text"].as_str().unwrap_or("").to_string() } else { "[image]".to_string() })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

impl Provider for OpenAi {
    fn label(&self) -> String {
        format!("GPT ({})", self.model)
    }

    fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
            .collect();
        let mut body = json!({
            "model": self.model,
            "messages": to_messages(req.system, req.messages),
            "stream": true,
            "stream_options": { "include_usage": true },
            "max_completion_tokens": req.max_tokens,
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
        }
        let body = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        let url = format!("{}/chat/completions", self.base.trim_end_matches('/'));
        let auth = format!("Bearer {}", self.key);
        llm::with_retries(cancel, || {
            let (status, after, r) = llm::post(&url, &[("authorization", &auth)], &body).map_err(|e| (true, None, e))?;
            if status != 200 {
                return Err((llm::retryable(status), after, llm::error_text(status, r)));
            }
            parse_stream(r, on_text, cancel).map_err(|e| (false, None, e))
        })
    }
}

pub fn parse_stream(r: impl std::io::BufRead, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
    let mut text = String::new();
    // index -> (id, name, arguments)
    let mut calls: HashMap<u64, (String, String, String)> = HashMap::new();
    let mut reply = Reply::default();
    for ev in Sse::new(r) {
        if cancel.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let ev = ev.map_err(|e| format!("connection dropped: {e}"))?;
        if ev.data == "[DONE]" {
            break;
        }
        let Ok(d) = serde_json::from_str::<Value>(&ev.data) else { continue };
        if let Some(e) = d["error"]["message"].as_str() {
            return Err(e.to_string());
        }
        if let Some(u) = d["usage"].as_object() {
            reply.usage = (u.get("prompt_tokens").and_then(|v| v.as_u64()).unwrap_or(0), u.get("completion_tokens").and_then(|v| v.as_u64()).unwrap_or(0));
        }
        let ch = &d["choices"][0];
        if let Some(t) = ch["delta"]["content"].as_str() {
            on_text(t);
            text.push_str(t);
        }
        if let Some(tc) = ch["delta"]["tool_calls"].as_array() {
            for c in tc {
                let e = calls.entry(c["index"].as_u64().unwrap_or(0)).or_default();
                if let Some(id) = c["id"].as_str() {
                    e.0 = id.to_string();
                }
                if let Some(n) = c["function"]["name"].as_str() {
                    e.1.push_str(n);
                }
                if let Some(a) = c["function"]["arguments"].as_str() {
                    e.2.push_str(a);
                }
            }
        }
        if let Some(f) = ch["finish_reason"].as_str() {
            reply.stop = match f {
                "tool_calls" => "tool_use",
                "length" => "max_tokens",
                "content_filter" => "refusal",
                _ => "end_turn",
            }
            .to_string();
        }
    }
    if !text.is_empty() {
        reply.content.push(json!({ "type": "text", "text": text }));
    }
    let mut idx: Vec<_> = calls.into_iter().collect();
    idx.sort_by_key(|(i, _)| *i);
    for (_, (id, name, args)) in idx {
        let input = if args.trim().is_empty() { json!({}) } else { serde_json::from_str(&args).unwrap_or_else(|_| json!({ "__invalid_json": true })) };
        reply.content.push(json!({ "type": "tool_use", "id": id, "name": name, "input": input }));
    }
    if reply.content.iter().any(|b| b["type"] == "tool_use") {
        reply.stop = "tool_use".into();
    }
    if reply.stop.is_empty() {
        reply.stop = "end_turn".into();
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_and_conversion() {
        let raw = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"pa\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"th\\\":\\\"/tmp/x\\\"}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":7}}\n\n",
            "data: [DONE]\n\n",
        );
        let r = parse_stream(std::io::Cursor::new(raw), &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(r.stop, "tool_use");
        assert_eq!(r.usage, (5, 7));
        assert_eq!(r.content[1]["input"]["path"], "/tmp/x");
        let conv = vec![
            json!({"role":"user","content":"find it"}),
            json!({"role":"assistant","content": r.content}),
            json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"c1","content":"file text"}]}),
        ];
        let m = to_messages("sys", &conv);
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[2]["tool_calls"][0]["function"]["name"], "read_file");
        assert_eq!(m[3]["role"], "tool");
        assert_eq!(m[3]["tool_call_id"], "c1");
    }
}
