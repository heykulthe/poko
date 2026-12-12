//! Gemini through the Google Generative Language API (streamGenerateContent).

use super::llm::{self, Provider, Reply, Request};
use super::openai::result_text;
use super::sse::Sse;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Gemini {
    pub key: String,
    pub model: String,
}

/// Gemini's schema dialect has no `additionalProperties`.
fn clean_schema(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| k.as_str() != "additionalProperties").map(|(k, v)| (k.clone(), clean_schema(v))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(clean_schema).collect()),
        x => x.clone(),
    }
}

pub fn to_contents(msgs: &[Value]) -> Vec<Value> {
    // tool results need the tool's name: remember it from the calls
    let mut names: HashMap<String, String> = HashMap::new();
    let mut out = Vec::new();
    for m in msgs {
        let role = if m["role"] == "assistant" { "model" } else { "user" };
        let blocks: Vec<Value> = match &m["content"] {
            Value::String(s) => vec![json!({ "type": "text", "text": s })],
            Value::Array(a) => a.clone(),
            _ => vec![],
        };
        let mut parts = Vec::new();
        for b in &blocks {
            match b["type"].as_str().unwrap_or("") {
                "text" => parts.push(json!({ "text": b["text"] })),
                "image" => parts.push(json!({ "inlineData": { "mimeType": b["source"]["media_type"], "data": b["source"]["data"] } })),
                "tool_use" => {
                    names.insert(b["id"].as_str().unwrap_or("").into(), b["name"].as_str().unwrap_or("").into());
                    let mut p = json!({ "functionCall": { "name": b["name"], "args": b["input"] } });
                    if let Some(sig) = b["thought_signature"].as_str() {
                        p["thoughtSignature"] = json!(sig);
                    }
                    parts.push(p);
                }
                "tool_result" => {
                    let id = b["tool_use_id"].as_str().unwrap_or("");
                    let name = names.get(id).cloned().unwrap_or_default();
                    parts.push(json!({ "functionResponse": { "name": name, "response": { "result": result_text(b) } } }));
                }
                _ => {}
            }
        }
        if !parts.is_empty() {
            out.push(json!({ "role": role, "parts": parts }));
        }
    }
    out
}

impl Provider for Gemini {
    fn label(&self) -> String {
        format!("Gemini ({})", self.model)
    }

    fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
        let mut body = json!({
            "systemInstruction": { "parts": [{ "text": req.system }] },
            "contents": to_contents(req.messages),
            "generationConfig": { "maxOutputTokens": req.max_tokens },
        });
        let decls: Vec<Value> = req.tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "parameters": clean_schema(&t.schema) })).collect();
        let mut tools = Vec::new();
        if !decls.is_empty() {
            tools.push(json!({ "functionDeclarations": decls }));
        }
        if req.web_search && decls.is_empty() {
            tools.push(json!({ "google_search": {} }));
        }
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools);
        }
        let body = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse", self.model);
        llm::with_retries(cancel, || {
            let (status, after, r) = llm::post(&url, &[("x-goog-api-key", &self.key)], &body).map_err(|e| (true, None, e))?;
            if status != 200 {
                return Err((llm::retryable(status), after, llm::error_text(status, r)));
            }
            parse_stream(r, on_text, cancel).map_err(|e| (false, None, e))
        })
    }
}

pub fn parse_stream(r: impl std::io::BufRead, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
    let mut reply = Reply::default();
    let mut text = String::new();
    let mut n = 0;
    for ev in Sse::new(r) {
        if cancel.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let ev = ev.map_err(|e| format!("connection dropped: {e}"))?;
        let Ok(d) = serde_json::from_str::<Value>(&ev.data) else { continue };
        if let Some(e) = d["error"]["message"].as_str() {
            return Err(e.to_string());
        }
        let c = &d["candidates"][0];
        for p in c["content"]["parts"].as_array().cloned().unwrap_or_default() {
            if let Some(t) = p["text"].as_str() {
                if p["thought"] != true {
                    on_text(t);
                    text.push_str(t);
                }
            } else if p["functionCall"].is_object() {
                n += 1;
                let mut b = json!({ "type": "tool_use", "id": format!("g{n}"), "name": p["functionCall"]["name"], "input": p["functionCall"]["args"] });
                if let Some(sig) = p["thoughtSignature"].as_str() {
                    b["thought_signature"] = json!(sig);
                }
                reply.content.push(b);
            }
        }
        if let Some(f) = c["finishReason"].as_str() {
            reply.stop = match f {
                "MAX_TOKENS" => "max_tokens",
                "SAFETY" | "PROHIBITED_CONTENT" | "RECITATION" => "refusal",
                _ => "end_turn",
            }
            .into();
        }
        if let Some(u) = d["usageMetadata"].as_object() {
            reply.usage = (u.get("promptTokenCount").and_then(|v| v.as_u64()).unwrap_or(0), u.get("candidatesTokenCount").and_then(|v| v.as_u64()).unwrap_or(0));
        }
    }
    if !text.is_empty() {
        reply.content.insert(0, json!({ "type": "text", "text": text }));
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
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"looking \"}]}}]}\n\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"functionCall\":{\"name\":\"find_files\",\"args\":{\"query\":\"cv\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":3,\"candidatesTokenCount\":4}}\n\n",
        );
        let r = parse_stream(std::io::Cursor::new(raw), &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(r.stop, "tool_use");
        assert_eq!(r.content[1]["input"]["query"], "cv");
        let conv = vec![json!({"role":"assistant","content": r.content}), json!({"role":"user","content":[{"type":"tool_result","tool_use_id":"g1","content":"found"}]})];
        let c = to_contents(&conv);
        assert_eq!(c[0]["role"], "model");
        assert_eq!(c[1]["parts"][0]["functionResponse"]["name"], "find_files");
        assert!(clean_schema(&json!({"type":"object","additionalProperties":false})).get("additionalProperties").is_none());
    }
}
