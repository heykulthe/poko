//! What every model provider looks like to the agent loop, plus the shared
//! HTTP client.
//!
//! Conversations are kept in one neutral shape (Anthropic-style content
//! blocks: `text`, `image`, `tool_use`, `tool_result`, plus provider-specific
//! blocks such as `thinking` that are passed back unchanged). Each provider
//! converts to its own wire format.

use serde_json::Value;
use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

/// A tool the model may call.
#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the input (`type: object`, `additionalProperties: false`)
    pub schema: Value,
    /// 0 = runs right away, 1 = needs your ✔ first
    pub tier: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

pub struct Request<'a> {
    pub system: &'a str,
    pub messages: &'a [Value],
    pub tools: &'a [ToolSpec],
    pub effort: Effort,
    pub max_tokens: u32,
    /// let the provider search the web itself (server-side tool), if it can
    pub web_search: bool,
}

#[derive(Debug, Default)]
pub struct Reply {
    /// assistant content blocks, to append to the conversation as-is
    pub content: Vec<Value>,
    /// end_turn | tool_use | max_tokens | pause_turn | refusal | ...
    pub stop: String,
    /// (input, output) tokens
    pub usage: (u64, u64),
    /// $ the provider says this turn cost (CLI backends report it)
    pub cost: Option<f64>,
    /// the model that answered, when the provider says
    pub model: String,
}

impl Reply {
    pub fn text(&self) -> String {
        self.content.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("")
    }
}

pub trait Provider: Send {
    /// "Claude (claude-opus-5-5)"
    fn label(&self) -> String;
    /// One model turn. Text is streamed through `on_text` as it arrives.
    fn send(&self, req: &Request, on_text: &mut dyn FnMut(&str), cancel: &AtomicBool) -> Result<Reply, String>;
    /// CLI backends run whole tasks with their own tools.
    fn runs_own_tools(&self) -> bool {
        false
    }
}

// ------------------------------------------------------------------ http

pub fn http() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        #[cfg(target_os = "linux")]
        #[allow(deprecated)]
        {
            // pure-Rust TLS (ring); installing twice is harmless
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let b = ureq::Agent::config_builder();
        #[cfg(not(target_os = "linux"))]
        let b = b.tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build());
        b.http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(120)))
            .timeout_recv_body(Some(Duration::from_secs(600)))
            .user_agent(concat!("poko/", env!("CARGO_PKG_VERSION")))
            .max_idle_connections(4)
            .build()
            .into()
    })
}

pub type Body = BufReader<ureq::BodyReader<'static>>;

/// POST JSON. Returns the status, a retry-after hint and the body as a reader
/// (so streamed responses can be consumed as they arrive).
pub fn post(url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<(u16, Option<u64>, Body), String> {
    let mut rq = http().post(url).header("content-type", "application/json");
    for (k, v) in headers {
        rq = rq.header(*k, *v);
    }
    let resp = rq.send(body).map_err(|e| net_err(&e.to_string()))?;
    let status = resp.status().as_u16();
    let retry = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    Ok((status, retry, BufReader::new(resp.into_body().into_reader())))
}

pub fn get(url: &str, headers: &[(&str, &str)], max_bytes: usize) -> Result<(u16, String, String), String> {
    let mut rq = http().get(url);
    for (k, v) in headers {
        rq = rq.header(*k, *v);
    }
    let resp = rq.call().map_err(|e| net_err(&e.to_string()))?;
    let status = resp.status().as_u16();
    let ctype = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let mut buf = Vec::new();
    use std::io::Read;
    let _ = resp.into_body().into_reader().take(max_bytes as u64).read_to_end(&mut buf);
    Ok((status, ctype, String::from_utf8_lossy(&buf).into_owned()))
}

fn net_err(e: &str) -> String {
    if e.contains("dns") || e.contains("resolve") || e.contains("Connection refused") || e.contains("timed out") {
        format!("can't reach the server ({e})")
    } else {
        e.to_string()
    }
}

/// Read an error body and pull out a human message.
pub fn error_text(status: u16, mut body: Body) -> String {
    use std::io::Read;
    let mut s = String::new();
    let _ = (&mut body).take(16 * 1024).read_to_string(&mut s);
    let msg = serde_json::from_str::<Value>(&s)
        .ok()
        .and_then(|v| {
            v["error"]["message"].as_str().map(String::from).or_else(|| v["message"].as_str().map(String::from)).or_else(|| v[0]["error"]["message"].as_str().map(String::from))
        })
        .unwrap_or_else(|| s.chars().take(300).collect());
    match status {
        401 | 403 => format!("the API key was rejected ({status}): {msg}"),
        404 => format!("not found ({status}), check the model name: {msg}"),
        429 => format!("rate limited (429): {msg}"),
        _ => format!("HTTP {status}: {msg}"),
    }
}

/// Retry transient failures (429, 5xx, overloaded) with backoff.
pub fn with_retries<T>(cancel: &AtomicBool, mut f: impl FnMut() -> Result<T, (bool, Option<u64>, String)>) -> Result<T, String> {
    let mut wait = 2u64;
    for attempt in 0..4 {
        match f() {
            Ok(v) => return Ok(v),
            Err((retryable, after, e)) => {
                if !retryable || attempt == 3 || cancel.load(Ordering::Relaxed) {
                    return Err(e);
                }
                let secs = after.unwrap_or(wait).min(30);
                for _ in 0..secs * 10 {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("stopped".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                wait *= 2;
            }
        }
    }
    Err("gave up".into())
}

pub fn retryable(status: u16) -> bool {
    status == 429 || status == 408 || status == 529 || (500..600).contains(&status)
}

/// Accept a tool input only if it is a JSON object with the schema's required
/// fields (streamed tool inputs can arrive truncated).
pub fn valid_input(spec: &ToolSpec, input: &Value) -> Result<(), String> {
    let Some(obj) = input.as_object() else { return Err("input must be a JSON object".into()) };
    if let Some(req) = spec.schema["required"].as_array() {
        for k in req.iter().filter_map(|k| k.as_str()) {
            if !obj.contains_key(k) {
                return Err(format!("missing required field `{k}`"));
            }
        }
    }
    Ok(())
}

/// Base64 (standard alphabet, padded).
pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }
}
