//! Which brain Poko uses, and the API keys.
//!
//! Settings live in `ai.txt` next to config.txt; keys come from the usual
//! environment variables first, then `keys.txt` (owner-only permissions).
//! Keys are never logged or shown in full.

use super::anthropic::{Auth, Claude};
use super::cli::{CliProvider, Kind};
use super::gemini::Gemini;
use super::llm::{Effort, Provider};
use super::openai::OpenAi;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// terse and playful ("found it. in downloads. open? 🐾")
    CaveCat,
    Chatty,
    /// normal concise English
    Plain,
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    /// auto | anthropic | bedrock | openai | gemini | claude-cli | codex-cli | gemini-cli | off
    pub provider: String,
    /// empty = the provider's default
    pub model: String,
    pub style: Style,
    pub effort: Effort,
    pub region: String,
    pub base_url: String,
    pub aws_profile: String,
    /// allowed to send screenshots / clipboard to the model without asking each time
    pub screen_ok: bool,
    /// stop when this many tokens were used this month (0 = no cap)
    pub monthly_cap: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig {
            provider: "auto".into(),
            model: String::new(),
            style: Style::CaveCat,
            effort: Effort::Low,
            region: "us-east-1".into(),
            base_url: String::new(),
            aws_profile: String::new(),
            screen_ok: false,
            monthly_cap: 0,
        }
    }
}

fn dir() -> PathBuf {
    crate::store::config_dir()
}

fn read_kv(name: &str) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(dir().join(name)).unwrap_or_default();
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

pub const KEY_NAMES: [(&str, &str); 4] = [
    ("anthropic", "ANTHROPIC_API_KEY"),
    ("openai", "OPENAI_API_KEY"),
    ("gemini", "GEMINI_API_KEY"),
    ("bedrock", "AWS_BEARER_TOKEN_BEDROCK"),
];

/// keys.txt, re-read only when the file changes (the UI asks often).
fn keys_file() -> BTreeMap<String, String> {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(Option<std::time::SystemTime>, BTreeMap<String, String>)>> = Mutex::new(None);
    let mtime = std::fs::metadata(dir().join("keys.txt")).and_then(|m| m.modified()).ok();
    let mut c = CACHE.lock().unwrap();
    if let Some((t, kv)) = c.as_ref() {
        if *t == mtime {
            return kv.clone();
        }
    }
    let kv = read_kv("keys.txt");
    *c = Some((mtime, kv.clone()));
    kv
}

/// An API key: environment first, then keys.txt.
pub fn key(provider: &str) -> Option<String> {
    let env = KEY_NAMES.iter().find(|(p, _)| *p == provider).map(|(_, e)| *e)?;
    let from_env = std::env::var(env).ok().or_else(|| if provider == "gemini" { std::env::var("GOOGLE_API_KEY").ok() } else { None });
    from_env.filter(|k| !k.trim().is_empty()).or_else(|| keys_file().get(provider).cloned().filter(|k| !k.is_empty()))
}

/// Save (or with an empty value, remove) a key in keys.txt, owner-only.
pub fn set_key(provider: &str, value: &str) -> std::io::Result<()> {
    let mut kv = read_kv("keys.txt");
    if value.trim().is_empty() {
        kv.remove(provider);
    } else {
        kv.insert(provider.to_string(), value.trim().to_string());
    }
    let mut s = String::from("# Poko's API keys. Keep this file private.\n");
    for (k, v) in &kv {
        s += &format!("{k} = {v}\n");
    }
    let path = dir().join("keys.txt");
    let _ = std::fs::create_dir_all(dir());
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?;
        f.write_all(s.as_bytes())?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&path, s)
    }
}

/// "sk-ant-…a1b2" for display.
pub fn masked(k: &str) -> String {
    let n = k.chars().count();
    if n <= 8 {
        return "••••".into();
    }
    let head: String = k.chars().take(6).collect();
    let tail: String = k.chars().skip(n - 4).collect();
    format!("{head}…{tail}")
}

impl AiConfig {
    pub fn load() -> AiConfig {
        // tests must never reach a real model or CLI
        if cfg!(test) {
            return AiConfig { provider: "off".into(), ..AiConfig::default() };
        }
        let kv = read_kv("ai.txt");
        let mut c = AiConfig::default();
        let get = |k: &str| kv.get(k).cloned().unwrap_or_default();
        if !get("provider").is_empty() {
            c.provider = get("provider");
        }
        c.model = get("model");
        c.style = match get("style").as_str() {
            "chatty" => Style::Chatty,
            "plain" => Style::Plain,
            _ => Style::CaveCat,
        };
        c.effort = match get("effort").as_str() {
            "medium" => Effort::Medium,
            "high" => Effort::High,
            _ => Effort::Low,
        };
        c.base_url = get("base_url");
        c.aws_profile = get("aws_profile");
        if !get("region").is_empty() {
            c.region = get("region");
        } else if let Some(r) = super::sigv4::profile_region((!c.aws_profile.is_empty()).then_some(c.aws_profile.as_str())) {
            c.region = r;
        }
        c.screen_ok = get("screen_ok") == "true";
        c.monthly_cap = get("monthly_token_cap").parse().unwrap_or(0);
        c
    }

    pub fn save(&self) {
        if cfg!(test) {
            return; // tests never touch your real ai.txt
        }
        let style = match self.style {
            Style::CaveCat => "cavecat",
            Style::Chatty => "chatty",
            Style::Plain => "plain",
        };
        let s = format!(
            "# Poko's brain. provider: auto | anthropic | bedrock | openai | gemini | claude-cli | codex-cli | gemini-cli | off\n\
             # API keys go in keys.txt (or the usual env vars), never here.\n\
             provider = {}\nmodel = {}\nstyle = {style}\neffort = {}\nregion = {}\nbase_url = {}\naws_profile = {}\nscreen_ok = {}\nmonthly_token_cap = {}\n",
            self.provider,
            self.model,
            self.effort.as_str(),
            self.region,
            self.base_url,
            self.aws_profile,
            self.screen_ok,
            self.monthly_cap
        );
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("ai.txt"), s);
    }

    /// The concrete backend `auto` resolves to (first that's usable).
    pub fn resolved(&self) -> Option<String> {
        if self.provider != "auto" {
            return (self.provider != "off").then(|| self.provider.clone());
        }
        if key("anthropic").is_some() {
            return Some("anthropic".into());
        }
        if Kind::Claude.installed() {
            return Some("claude-cli".into());
        }
        if key("bedrock").is_some() {
            return Some("bedrock".into());
        }
        if key("openai").is_some() {
            return Some("openai".into());
        }
        if key("gemini").is_some() {
            return Some("gemini".into());
        }
        if Kind::Codex.installed() {
            return Some("codex-cli".into());
        }
        if Kind::Gemini.installed() {
            return Some("gemini-cli".into());
        }
        None
    }

    fn model_or(&self, d: &str) -> String {
        if self.model.is_empty() {
            d.to_string()
        } else {
            self.model.clone()
        }
    }

    pub fn build(&self) -> Result<Box<dyn Provider>, String> {
        let Some(p) = self.resolved() else {
            return Err("no AI hooked up yet. open settings → AI and paste a key, or install the claude CLI".into());
        };
        let need = |name: &str| key(name).ok_or_else(|| format!("no {name} API key (settings → AI)"));
        Ok(match p.as_str() {
            "anthropic" => Box::new(Claude::first_party(need("anthropic")?, self.model_or("claude-opus-5-5"))),
            "bedrock" => {
                let auth = match key("bedrock") {
                    Some(k) => Auth::BedrockKey(k),
                    None => Auth::Aws(super::sigv4::find_creds((!self.aws_profile.is_empty()).then_some(self.aws_profile.as_str())).ok_or("no AWS credentials or Bedrock API key")?),
                };
                Box::new(Claude::bedrock(auth, self.region.clone(), self.model_or("anthropic.claude-opus-5-5")))
            }
            "openai" => Box::new(OpenAi {
                key: need("openai")?,
                model: self.model_or("gpt-5"),
                base: if self.base_url.is_empty() { "https://api.openai.com/v1".into() } else { self.base_url.clone() },
            }),
            "gemini" => Box::new(Gemini { key: need("gemini")?, model: self.model_or("gemini-2.5-flash") }),
            "claude-cli" => Box::new(CliProvider::new(Kind::Claude)),
            "codex-cli" => Box::new(CliProvider::new(Kind::Codex)),
            "gemini-cli" => Box::new(CliProvider::new(Kind::Gemini)),
            other => return Err(format!("unknown AI provider `{other}`")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masking() {
        assert_eq!(masked("sk-ant-api03-abcdefghijkl1234"), "sk-ant…1234");
        assert_eq!(masked("short"), "••••");
    }
}
