//! Claude through the Anthropic Messages API, either first-party
//! (api.anthropic.com) or on Amazon Bedrock (the `bedrock-mantle` endpoint
//! speaks the same API; auth is a Bedrock API key or SigV4).

use super::llm::{self, Provider, Reply, Request};
use super::sigv4;
use super::sse::Sse;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

pub enum Auth {
    /// first-party API key (`x-api-key`)
    ApiKey(String),
    /// Bedrock API key (`x-api-key` on bedrock-mantle)
    BedrockKey(String),
    /// AWS credentials, SigV4-signed
    Aws(sigv4::Creds),
}

pub struct Claude {
    pub model: String,
    /// https://api.anthropic.com or https://bedrock-mantle.{region}.api.aws/anthropic
    pub base: String,
    pub auth: Auth,
    pub region: String,
}

impl Claude {
    pub fn first_party(key: String, model: String) -> Claude {
        Claude { model, base: "https://api.anthropic.com".into(), auth: Auth::ApiKey(key), region: String::new() }
    }
    pub fn bedrock(auth: Auth, region: String, model: String) -> Claude {
        let base = format!("https://bedrock-mantle.{region}.api.aws/anthropic");
        Claude { model, base, auth, region }
    }
    fn on_bedrock(&self) -> bool {
        !matches!(self.auth, Auth::ApiKey(_))
    }

    pub fn body(&self, req: &Request) -> Value {
        let mut tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "input_schema": t.schema,
                    "strict": true,
                    // big inputs (file contents) stream as they are generated
                    "eager_input_streaming": true,
                })
            })
            .collect();
        if req.web_search && !self.on_bedrock() {
            tools.push(json!({ "type": "web_search_20260318", "name": "web_search", "max_uses": 6 }));
        }
        let mut b = json!({
            "model": self.model,
            "max_tokens": req.max_tokens,
            "stream": true,
            "system": req.system,
            "messages": req.messages,
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": req.effort.as_str() },
        });
        if !tools.is_empty() {
            b["tools"] = Value::Array(tools);
        }
        if !self.on_bedrock() {
            // cache the stable prefix (system + tools + earlier turns)
            b["cache_control"] = json!({ "type": "ephemeral" });
            // a refusal on one model is retried on a suitable fallback, server-side
            b["fallbacks"] = json!("default");
        }
        b
    }
}

impl Provider for Claude {
    fn label(&self) -> String {
        if self.on_bedrock() {
            format!("Claude on Bedrock ({})", self.model)
        } else {
            format!("Claude ({})", self.model)
        }
    }

    fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
        let url = format!("{}/v1/messages", self.base);
        let body = serde_json::to_vec(&self.body(req)).map_err(|e| e.to_string())?;
        llm::with_retries(cancel, || {
            let mut hdrs: Vec<(String, String)> = Vec::new();
            match &self.auth {
                Auth::ApiKey(k) => {
                    hdrs.push(("x-api-key".into(), k.clone()));
                    hdrs.push(("anthropic-version".into(), "2026-10-21".into()));
                    hdrs.push(("anthropic-beta".into(), "server-side-fallback-2026-07-01".into()));
                }
                Auth::BedrockKey(k) => {
                    hdrs.push(("x-api-key".into(), k.clone()));
                    hdrs.push(("anthropic-version".into(), "2023-06-01".into()));
                }
                Auth::Aws(c) => {
                    hdrs.push(("anthropic-version".into(), "2023-06-01".into()));
                    hdrs.extend(sigv4::sign("POST", &url, &body, c, &self.region, "bedrock", &hdrs));
                }
            }
            let h: Vec<(&str, &str)> = hdrs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let (status, after, r) = llm::post(&url, &h, &body).map_err(|e| (true, None, e))?;
            if status != 200 {
                return Err((llm::retryable(status), after, llm::error_text(status, r)));
            }
            parse_stream(r, on_text, cancel).map_err(|e| (e.starts_with("overloaded"), None, e))
        })
    }
}

/// Assemble the streamed message into complete content blocks.
pub fn parse_stream(r: impl std::io::BufRead, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String> {
    let mut reply = Reply::default();
    let mut blocks: Vec<Value> = Vec::new();
    let mut partial: Vec<String> = Vec::new();
    for ev in Sse::new(r) {
        if cancel.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let ev = ev.map_err(|e| format!("connection dropped: {e}"))?;
        let Ok(d) = serde_json::from_str::<Value>(&ev.data) else { continue };
        match d["type"].as_str().unwrap_or(&ev.event) {
            "message_start" => {
                reply.usage.0 = d["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0)
                    + d["message"]["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0)
                    + d["message"]["usage"]["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_start" => {
                let i = d["index"].as_u64().unwrap_or(blocks.len() as u64) as usize;
                while blocks.len() <= i {
                    blocks.push(Value::Null);
                    partial.push(String::new());
                }
                blocks[i] = d["content_block"].clone();
            }
            "content_block_delta" => {
                let i = d["index"].as_u64().unwrap_or(0) as usize;
                let Some(b) = blocks.get_mut(i) else { continue };
                let delta = &d["delta"];
                match delta["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let t = delta["text"].as_str().unwrap_or("");
                        on_text(t);
                        append(b, "text", t);
                    }
                    "input_json_delta" => partial[i].push_str(delta["partial_json"].as_str().unwrap_or("")),
                    "thinking_delta" => append(b, "thinking", delta["thinking"].as_str().unwrap_or("")),
                    "signature_delta" => b["signature"] = delta["signature"].clone(),
                    "citations_delta" => {
                        if !b["citations"].is_array() {
                            b["citations"] = json!([]);
                        }
                        if let Some(a) = b["citations"].as_array_mut() {
                            a.push(delta["citation"].clone());
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let i = d["index"].as_u64().unwrap_or(0) as usize;
                if let (Some(b), Some(p)) = (blocks.get_mut(i), partial.get(i)) {
                    if b["type"] == "tool_use" || b["type"] == "server_tool_use" {
                        b["input"] = if p.trim().is_empty() {
                            json!({})
                        } else {
                            // a truncated or broken input is flagged, never run
                            serde_json::from_str(p).unwrap_or_else(|_| json!({ "__invalid_json": true }))
                        };
                    }
                }
            }
            "message_delta" => {
                if let Some(s) = d["delta"]["stop_reason"].as_str() {
                    reply.stop = s.to_string();
                }
                reply.usage.1 = d["usage"]["output_tokens"].as_u64().unwrap_or(reply.usage.1);
            }
            "message_stop" => break,
            "error" => {
                let msg = d["error"]["message"].as_str().unwrap_or("stream error");
                let kind = d["error"]["type"].as_str().unwrap_or("");
                return Err(if kind == "overloaded_error" { format!("overloaded: {msg}") } else { msg.to_string() });
            }
            _ => {}
        }
    }
    reply.content = blocks.into_iter().filter(|b| !b.is_null()).collect();
    if reply.stop.is_empty() {
        return Err("the reply was cut off".into());
    }
    Ok(reply)
}

fn append(b: &mut Value, key: &str, s: &str) {
    let cur = b[key].as_str().unwrap_or("").to_string();
    b[key] = Value::String(cur + s);
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = concat!(
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12}}}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"sig\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: ping\ndata: {\"type\":\"ping\"}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"on it \"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"🐾\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"tu_1\",\"name\":\"find_files\",\"input\":{}}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"query\\\": \\\"inv\"}}\n\n",
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"oice\\\"}\"}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":40}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    );

    #[test]
    fn assembles_blocks() {
        let mut streamed = String::new();
        let r = parse_stream(std::io::Cursor::new(STREAM), &mut |t| streamed.push_str(t), &AtomicBool::new(false)).unwrap();
        assert_eq!(streamed, "on it 🐾");
        assert_eq!(r.stop, "tool_use");
        assert_eq!(r.usage, (12, 40));
        assert_eq!(r.content.len(), 3);
        assert_eq!(r.content[0]["type"], "thinking");
        assert_eq!(r.content[0]["signature"], "sig", "thinking blocks are passed back unchanged");
        assert_eq!(r.content[2]["input"]["query"], "invoice");
        assert_eq!(r.text(), "on it 🐾");
    }

    #[test]
    fn truncated_tool_input_is_flagged() {
        let s = STREAM.replace("oice\\\"}", "oi");
        let r = parse_stream(std::io::Cursor::new(s), &mut |_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(r.content[2]["input"]["__invalid_json"], true);
    }

    #[test]
    fn request_shape() {
        let c = Claude::first_party("k".into(), "claude-opus-5-5".into());
        let tools = [llm::ToolSpec { name: "t", description: "d", schema: json!({"type":"object","properties":{},"required":[],"additionalProperties":false}), tier: 0 }];
        let msgs = [json!({"role":"user","content":"hi"})];
        let b = c.body(&Request { system: "sys", messages: &msgs, tools: &tools, effort: llm::Effort::Low, max_tokens: 1000, web_search: true });
        assert_eq!(b["thinking"]["type"], "adaptive");
        assert_eq!(b["output_config"]["effort"], "low");
        assert!(b.get("temperature").is_none(), "sampling params are rejected by current models");
        assert!(b.get("tool_choice").is_none(), "forced tool choice is rejected by current models");
        assert_eq!(b["tools"][0]["strict"], true);
        assert_eq!(b["tools"][1]["type"], "web_search_20260318");
        let bed = Claude::bedrock(Auth::BedrockKey("k".into()), "us-east-1".into(), "anthropic.claude-opus-5-5".into());
        let b = bed.body(&Request { system: "sys", messages: &msgs, tools: &tools, effort: llm::Effort::Low, max_tokens: 1000, web_search: true });
        assert!(b.get("fallbacks").is_none() && b["tools"].as_array().unwrap().len() == 1);
        assert_eq!(bed.base, "https://bedrock-mantle.us-east-1.api.aws/anthropic");
    }
}

#[cfg(test)]
mod live {
    use super::*;
    /// `POKO_LIVE=1 cargo test --release bedrock_live -- --ignored --nocapture`
    /// One tiny real request to Bedrock with your AWS login (costs a fraction of a cent).
    #[test]
    #[ignore]
    fn bedrock_live() {
        if std::env::var("POKO_LIVE").is_err() {
            return;
        }
        let cfg = crate::agent::config::AiConfig::load();
        let creds = sigv4::find_creds(None).expect("aws creds");
        let model = std::env::var("POKO_MODEL").unwrap_or_else(|_| "anthropic.claude-opus-5-5".into());
        let c = Claude::bedrock(Auth::Aws(creds), cfg.region.clone(), model.clone());
        let msgs = vec![serde_json::json!({"role": "user", "content": "Reply with exactly: meow ok"})];
        let t = std::time::Instant::now();
        let r = c.send(&Request { system: "", messages: &msgs, tools: &[], effort: llm::Effort::Low, max_tokens: 64, web_search: false }, &mut |_| {}, &std::sync::atomic::AtomicBool::new(false));
        match r {
            Ok(r) => println!("OK {model} region={} {:?} usage={:?} stop={} text={:?}", cfg.region, t.elapsed(), r.usage, r.stop, r.content.iter().filter_map(|b| b["text"].as_str()).collect::<String>()),
            Err(e) => println!("ERR {model} region={} {e}", cfg.region),
        }
    }
}
