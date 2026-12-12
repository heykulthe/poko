//! The pet side of Poko's superpowers: starting agent tasks, showing their
//! progress in her bubble and body language, ✔/✖ confirmations, and the
//! things only the pet can do for the agent (reminders, memory, moods).

use super::*;
use crate::agent::{self, config::AiConfig, persona, run::Task, AgentCmd, AgentEv, PetAct};

/// Ready-made superpower requests (menu ▸ Powers): label, prompt.
pub(super) const PRESETS: &[(&str, &str)] = &[
    ("What's on my screen?", "Look at my screen and tell me briefly what's going on, and whether anything needs my attention. If there's an error, explain it in one line and offer to fix it."),
    ("Fix the error I'm looking at", "Look at my screen: there's an error or a problem on it. Work out the cause and fix it if you can (ask before risky steps), or tell me the exact fix."),
    ("Why is my computer slow?", "Check my computer's health: CPU, memory, disk, temperature, battery and recent system errors. Tell me in 2-3 short lines what's wrong, if anything, and offer to fix it."),
    ("Tidy my Downloads", "Organize ~/Downloads: sort the loose files into subfolders by kind (Documents, Images, Videos, Audio, Archives, Installers, Code, Other) and move files older than 90 days into Downloads/Old. Tell me the plan in one line first, then do it."),
    ("Brief me", "Give me a quick brief in 3 short lines: today and my reminders, my computer's health, and anything that needs my attention."),
    ("Explain what I copied", "Read my clipboard and explain it in 2-3 short lines. If it's code or an error, say what it does or how to fix it."),
    ("Free up disk space", "Find what's using the most disk space in my home folder (big folders, caches, old downloads, trash). Show me the top 5 in one short list in a note, then offer to clean the safe ones."),
];

/// Width/lines of AI text in her bubble.
const BUBBLE_W: usize = 26;
const BUBBLE_LINES: usize = 3;

/// One line of the chat with her.
#[derive(Clone)]
pub(super) struct ChatMsg {
    pub poko: bool,
    pub text: String,
    /// small grey system line (✓ allowed …, stopped)
    pub note: bool,
}

pub(super) struct Powers {
    pub ai: AiConfig,
    /// the chat (RAM only)
    pub chat: std::collections::VecDeque<ChatMsg>,
    pub handle: Option<agent::AgentHandle>,
    /// conversation so far (kept across asks, compacted by the agent)
    pub history: Vec<serde_json::Value>,
    /// the reply streaming in right now
    pub live: String,
    pub status: String,
    /// a step waiting for ✔: (id, what)
    pub confirm: Option<(u64, String)>,
    /// the finished reply, split into bubble-sized bursts; `shown` = current one
    pub bursts: Vec<String>,
    pub shown: usize,
    /// full text of the last reply (for "more" / the chat window)
    pub last_reply: String,
    pub tokens: (u64, u64),
    pub started: f64,
}

impl Powers {
    pub fn new(ai: AiConfig) -> Powers {
        Powers { ai, chat: Default::default(), handle: None, history: Vec::new(), live: String::new(), status: String::new(), confirm: None, bursts: Vec::new(), shown: 0, last_reply: String::new(), tokens: (0, 0), started: 0.0 }
    }
}

impl Brain {
    pub fn agent_busy(&self) -> bool {
        self.powers.handle.is_some()
    }

    /// Hand a request to her agent brain.
    pub(super) fn ask(&mut self, prompt: &str, now: f64) {
        self.ask_with(prompt, Vec::new(), now);
    }

    pub(super) fn ask_with(&mut self, prompt: &str, images: Vec<(Vec<u8>, &'static str)>, now: f64) {
        self.ask_shown(prompt, prompt, images, now);
    }

    fn chat_push(&mut self, poko: bool, text: &str, note: bool) {
        self.powers.chat.push_back(ChatMsg { poko, text: text.to_string(), note });
        while self.powers.chat.len() > 200 {
            self.powers.chat.pop_front();
        }
    }

    /// `shown` is what appears in the chat as your message (a menu preset shows its label).
    pub(super) fn ask_shown(&mut self, shown: &str, prompt: &str, images: Vec<(Vec<u8>, &'static str)>, now: f64) {
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return;
        }
        if self.agent_busy() {
            self.say("one thing at a time 🐾\n(still on the last one)", 3.0);
            return;
        }
        self.powers.ai = AiConfig::load_or(&self.powers.ai);
        if self.powers.ai.resolved().is_none() {
            self.say("no brain hooked up yet 😿\nsettings → AI to connect\nclaude, gpt or gemini", 6.0);
            self.set_mode(Mode::Sad, 2.0);
            return;
        }
        self.chat_push(false, shown.trim(), false);
        let task = Task { prompt: prompt.to_string(), images, history: self.powers.history.clone(), ctx: self.ai_context(now) };
        self.powers.handle = Some(agent::run::spawn(task, self.powers.ai.clone()));
        self.powers.live.clear();
        self.powers.status = "💭 thinking…".into();
        self.powers.bursts.clear();
        self.powers.confirm = None;
        self.powers.started = now;
        self.bubble_act = None;
        self.agent_say("💭 thinking…", 60.0);
        if self.busy() {
            self.end_fun();
        }
        self.nav = None;
        self.set_mode(Mode::Curious, 30.0);
    }

    fn ai_context(&self, now: f64) -> agent::Context {
        let (days, m, d, h) = self.local(now);
        let mins = ((now as i64 + self.tz_offset).rem_euclid(3600)) / 60;
        let dow = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
        let mon = ["", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize];
        let (y, _, _) = civil(days);
        let mut mood = Vec::new();
        if self.st.energy < 30.0 {
            mood.push("sleepy");
        }
        if self.st.hunger < 30.0 {
            mood.push("hungry");
        }
        mood.push(if self.st.joy > 70.0 { "happy" } else if self.st.joy < 30.0 { "a bit lonely" } else { "okay" });
        agent::Context {
            pet_name: "Poko".into(),
            dog: self.is_dog(),
            mood: mood.join(", "),
            active_window: self.title.clone(),
            local_time: format!("{dow} {d} {mon} {y} {h:02}:{mins:02}"),
            memory: self.st.notes.iter().map(|(_, n)| n.clone()).collect(),
            os: if cfg!(target_os = "macos") { "macOS".into() } else if cfg!(windows) { "Windows".into() } else { linux_name() },
        }
    }

    /// Show AI text in her bubble (wrapped to fit).
    fn agent_say(&mut self, text: &str, secs: f32) {
        let (t, _) = persona::bubble(text, BUBBLE_W, BUBBLE_LINES);
        self.bubble = Some((t, self.t + self.secs(secs) as u64));
    }

    /// Drain agent events (called every loop pass, so replies stream smoothly).
    pub fn poll_agent(&mut self, now: f64) {
        let Some(h) = &self.powers.handle else { return };
        let mut evs = Vec::new();
        while let Ok(e) = h.rx.try_recv() {
            evs.push(e);
        }
        for e in evs {
            self.on_agent(e, now);
        }
    }

    fn on_agent(&mut self, e: AgentEv, now: f64) {
        match e {
            AgentEv::Status(s) => {
                self.powers.status = s.clone();
                if self.powers.confirm.is_none() {
                    self.agent_say(&s, 60.0);
                }
            }
            AgentEv::Text(t) => {
                self.powers.live.push_str(&t);
                if self.powers.confirm.is_none() {
                    // the newest words, as they arrive
                    let clean = persona::clean(&self.powers.live);
                    let tail: String = {
                        let words: Vec<&str> = clean.split_whitespace().collect();
                        words[words.len().saturating_sub(14)..].join(" ")
                    };
                    if !tail.is_empty() {
                        self.agent_say(&tail, 60.0);
                    }
                }
            }
            AgentEv::Confirm { id, what } => {
                self.powers.confirm = Some((id, what.clone()));
                let ask = format!("can i {what}?");
                self.agent_say(&ask, 180.0);
                self.bubble_act = Some((talk::BubbleAct::AgentOk(id), self.t + self.secs(180.0) as u64));
                self.set_mode(Mode::Attention, 4.0);
                self.sound(Snd::Mew);
            }
            AgentEv::Anim(a) => {
                let m = match a {
                    "search" => Mode::Sniff,
                    "read" => Mode::Look,
                    "type" => Mode::Knead,
                    "success" => Mode::Happy,
                    "fail" => Mode::Sad,
                    _ => Mode::Curious,
                };
                if self.powers.confirm.is_none() {
                    self.set_mode(m, 30.0);
                }
            }
            AgentEv::Pet(p) => self.agent_pet(p, now),
            AgentEv::Done { text, history, usage } => {
                self.powers.handle = None;
                self.powers.confirm = None;
                self.powers.history = history;
                self.powers.tokens.0 += usage.0;
                self.powers.tokens.1 += usage.1;
                let clean = persona::clean(&text);
                let clean = if clean.is_empty() { "done ✨".to_string() } else { clean };
                self.powers.last_reply = clean.clone();
                self.chat_push(true, &clean, false);
                self.powers.bursts = persona::pages(&clean, BUBBLE_W, BUBBLE_LINES);
                self.powers.shown = 0;
                self.show_burst();
                self.set_mode(Mode::Happy, 2.0);
                self.sound(Snd::Chirp);
                self.gain(2.0);
            }
            AgentEv::Error(e) => {
                self.powers.handle = None;
                self.powers.confirm = None;
                self.bubble_act = None;
                self.powers.live.clear();
                if e == "stopped" {
                    self.chat_push(true, "stopped", true);
                    self.say("ok, stopped 🐾", 2.5);
                    self.set_mode(Mode::Idle, 0.0);
                } else {
                    let msg: String = e.chars().take(120).collect();
                    self.chat_push(true, &format!("that broke: {e}"), true);
                    self.agent_say(&format!("mrrp… that broke: {msg}"), 9.0);
                    self.set_mode(Mode::Sad, 2.5);
                }
            }
        }
    }

    /// Show the current burst of the last reply (with "more ▸" if there are more).
    fn show_burst(&mut self) {
        let Some(b) = self.powers.bursts.get(self.powers.shown).cloned() else { return };
        let (t, cut) = persona::bubble(&b, BUBBLE_W, BUBBLE_LINES);
        let secs = 4.0 + t.split_whitespace().count() as f32 * 0.45;
        self.bubble = Some((t.clone(), self.t + self.secs(secs.min(20.0)) as u64));
        let more = cut || self.powers.shown + 1 < self.powers.bursts.len();
        self.bubble_act = if more { Some((talk::BubbleAct::AgentMore, self.t + self.secs(secs.min(20.0)) as u64)) } else { None };
        if cut {
            // the rest of this burst becomes the next one
            let shown_words = t.trim_end_matches('…').split_whitespace().count();
            let rest: Vec<&str> = b.split_whitespace().skip(shown_words).collect();
            if !rest.is_empty() {
                self.powers.bursts[self.powers.shown] = t.trim_end_matches('…').to_string();
                self.powers.bursts.insert(self.powers.shown + 1, rest.join(" "));
            }
        }
    }

    /// "more ▸" on her bubble.
    pub(super) fn agent_more(&mut self) {
        if self.powers.shown + 1 < self.powers.bursts.len() {
            self.powers.shown += 1;
            self.show_burst();
        }
    }

    /// Answer a pending ✔/✖ question.
    pub(super) fn agent_confirm(&mut self, ok: bool) {
        let Some((id, what)) = self.powers.confirm.take() else { return };
        if let Some(h) = &self.powers.handle {
            let _ = h.tx.send(AgentCmd::Confirm { id, ok });
        }
        self.chat_push(true, &format!("{} {what}", if ok { "✓ allowed:" } else { "✗ said no to:" }), true);
        self.bubble_act = None;
        if ok {
            self.agent_say("on it 🐾", 30.0);
            self.set_mode(Mode::Knead, 30.0);
        } else {
            self.agent_say("ok, won't 🙅", 3.0);
            self.set_mode(Mode::Idle, 0.0);
        }
    }

    pub(super) fn agent_stop(&mut self) {
        if let Some(h) = &self.powers.handle {
            h.stop();
            if let Some((id, _)) = self.powers.confirm.take() {
                let _ = h.tx.send(AgentCmd::Confirm { id, ok: false });
            }
        }
    }

    /// Menu ▸ Powers ▸ preset.
    pub(super) fn ask_preset(&mut self, i: usize, now: f64) {
        if let Some((label, prompt)) = PRESETS.get(i) {
            self.ask_shown(label, prompt, Vec::new(), now);
        }
    }

    /// "Claude Code (your login)" / "not connected"
    pub(super) fn brain_label(&self) -> String {
        match self.powers.ai.resolved().as_deref() {
            Some("anthropic") => "Claude".into(),
            Some("bedrock") => "Claude on Bedrock".into(),
            Some("openai") => "GPT".into(),
            Some("gemini") => "Gemini".into(),
            Some("claude-cli") => "Claude Code (your login)".into(),
            Some("codex-cli") => "Codex (your login)".into(),
            Some("gemini-cli") => "Gemini CLI (your login)".into(),
            _ => "not connected".into(),
        }
    }

    /// Forget the conversation (next ask starts fresh).
    pub(super) fn agent_reset(&mut self) {
        self.powers.history.clear();
        self.powers.chat.clear();
        self.say("fresh start ✨\n(i forgot our chat)", 2.5);
    }

    fn agent_pet(&mut self, p: PetAct, now: f64) {
        match p {
            PetAct::Remind { in_secs, what } => {
                self.st.reminders.push((now + in_secs, what));
                self.st.save_memory();
            }
            PetAct::Remember(f) => {
                let f: String = f.chars().take(500).collect();
                if !self.st.notes.iter().any(|(_, n)| n == &f) {
                    self.st.notes.push((now, f));
                    if self.st.notes.len() > 200 {
                        self.st.notes.remove(0);
                    }
                    self.st.save_memory();
                }
            }
            PetAct::Forget(x) => {
                let x = x.to_lowercase();
                self.st.notes.retain(|(_, n)| !n.to_lowercase().contains(&x));
                self.st.save_memory();
            }
            PetAct::Notify(m) => self.fx.push(Fx::Notify(m)),
            PetAct::Animate(a) => {
                let m = match a.to_lowercase().as_str() {
                    "dance" => Mode::Dance,
                    "happy" => Mode::Happy,
                    "sleep" => Mode::Doze,
                    "zoomies" => Mode::Spin,
                    "sad" => Mode::Sad,
                    "wave" => Mode::Wave,
                    "stretch" => Mode::Stretch,
                    _ => Mode::Curious,
                };
                self.set_mode(m, 3.0);
            }
        }
    }

    /// Undo her last file change (moves/writes), straight from the pet.
    pub(super) fn agent_undo(&mut self) {
        match agent::tools::undo_last() {
            Ok(m) => self.agent_say(&format!("undone ↩ {m}"), 4.0),
            Err(e) => self.agent_say(&e, 3.0),
        }
    }
}

/// The brains you can pick in the AI tab: label, config value.
pub(super) const PROVIDERS: &[(&str, &str)] = &[
    ("Auto", "auto"),
    ("Claude", "anthropic"),
    ("Bedrock", "bedrock"),
    ("GPT", "openai"),
    ("Gemini", "gemini"),
    ("Claude Code", "claude-cli"),
    ("Codex", "codex-cli"),
    ("Gemini CLI", "gemini-cli"),
    ("Off", "off"),
];

impl Brain {
    /// Can this brain be used right now (key present / CLI installed)?
    pub(super) fn provider_ready(&self, p: &str) -> bool {
        use crate::agent::cli::Kind;
        use crate::agent::config::key;
        match p {
            "auto" => AiConfig { provider: "auto".into(), ..AiConfig::default() }.resolved().is_some(),
            "anthropic" | "openai" | "gemini" => key(p).is_some(),
            "bedrock" => key("bedrock").is_some() || crate::agent::sigv4::find_creds(None).is_some(),
            "claude-cli" => Kind::Claude.installed(),
            "codex-cli" => Kind::Codex.installed(),
            "gemini-cli" => Kind::Gemini.installed(),
            _ => true,
        }
    }

    /// Which key slot the selected provider uses.
    pub(super) fn key_slot(&self) -> Option<&'static str> {
        match self.powers.ai.resolved().as_deref().unwrap_or(&self.powers.ai.provider) {
            "anthropic" => Some("anthropic"),
            "openai" => Some("openai"),
            "gemini" => Some("gemini"),
            "bedrock" => Some("bedrock"),
            _ => None,
        }
    }

    pub(super) fn ai_set_provider(&mut self, i: usize) {
        if let Some((label, v)) = PROVIDERS.get(i) {
            self.powers.ai.provider = v.to_string();
            self.powers.ai.model.clear();
            self.powers.ai.save();
            self.powers.history.clear();
            self.say(&format!("brain: {label}"), 2.0);
        }
    }

    pub(super) fn ai_paste_key(&mut self) {
        let Some(slot) = self.key_slot().or(match self.powers.ai.provider.as_str() {
            "anthropic" | "openai" | "gemini" | "bedrock" => Some(match self.powers.ai.provider.as_str() {
                "anthropic" => "anthropic",
                "openai" => "openai",
                "gemini" => "gemini",
                _ => "bedrock",
            }),
            _ => None,
        }) else {
            self.say("pick Claude, Bedrock,\nGPT or Gemini first", 3.0);
            return;
        };
        let k = crate::utils::clipboard_get().unwrap_or_default().trim().to_string();
        if k.len() < 12 || k.contains(char::is_whitespace) {
            self.say("copy your API key\nfirst, then click paste", 3.5);
            return;
        }
        match crate::agent::config::set_key(slot, &k) {
            Ok(()) => {
                // don't leave the secret on the clipboard or in the history
                self.clip_hist.retain(|c| c.trim() != k);
                self.fx.push(Fx::Copy(String::new()));
                self.say("key saved ✓\n(clipboard cleared)", 3.0);
            }
            Err(e) => self.say(&format!("couldn't save: {e}"), 3.0),
        }
    }

    pub(super) fn ai_clear_key(&mut self) {
        if let Some(slot) = self.key_slot() {
            let _ = crate::agent::config::set_key(slot, "");
            self.say("key removed", 2.0);
        }
    }

    pub(super) fn ai_style(&mut self, i: u8) {
        use crate::agent::config::Style;
        self.powers.ai.style = [Style::CaveCat, Style::Chatty, Style::Plain][i.min(2) as usize];
        self.powers.ai.save();
    }

    pub(super) fn ai_effort(&mut self, i: u8) {
        use crate::agent::llm::Effort;
        self.powers.ai.effort = [Effort::Low, Effort::Medium, Effort::High][i.min(2) as usize];
        self.powers.ai.save();
    }

    pub(super) fn ai_screen_ok(&mut self) {
        self.powers.ai.screen_ok = !self.powers.ai.screen_ok;
        self.powers.ai.save();
    }

    pub(super) fn ai_open_file(&mut self) {
        let f = crate::store::config_dir().join("ai.txt");
        if !f.exists() {
            self.powers.ai.save();
        }
        crate::utils::open_path(&f);
    }

    /// Chat input (panel): Enter sends to her agent brain, or the pet parser offline.
    pub fn panel_key(&mut self, st: &mut PanelState, k: talk::Key, now: f64) -> bool {
        use talk::Key;
        if st.tab != panel::TAB_CHAT {
            return false;
        }
        match k {
            Key::Char(c) => {
                if st.draft.chars().count() < 4000 {
                    st.draft.push(c);
                }
            }
            Key::Back => {
                st.draft.pop();
            }
            Key::DeleteWord => {
                let t = st.draft.trim_end().to_string();
                st.draft = t.rfind(' ').map(|i| t[..=i].to_string()).unwrap_or_default();
            }
            Key::ClearLine | Key::Esc => st.draft.clear(),
            Key::Paste(_) => st.draft.push_str(&crate::utils::clipboard_get().unwrap_or_default().replace('\n', " ")),
            Key::Enter => self.chat_send(st, now),
            Key::Up if st.draft.is_empty() => {
                if let Some(m) = self.powers.chat.iter().rev().find(|m| !m.poko) {
                    st.draft = m.text.clone();
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn chat_send(&mut self, st: &mut PanelState, now: f64) {
        let d = std::mem::take(&mut st.draft);
        let d = d.trim();
        if d.is_empty() {
            return;
        }
        st.scroll = 0;
        if self.powers.confirm.is_some() || self.powers.ai.resolved().is_none() {
            self.command(d, now);
        } else {
            self.ask(d, now);
        }
    }
}

fn linux_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| l[12..].trim_matches('"').to_string()))
        .unwrap_or_else(|| "Linux".into())
}

impl AiConfig {
    /// Reload settings from disk (the panel or the user may have changed them),
    /// keeping the current ones if the file can't be read.
    pub fn load_or(cur: &AiConfig) -> AiConfig {
        if !cfg!(test) && crate::store::config_dir().join("ai.txt").exists() {
            AiConfig::load()
        } else {
            cur.clone()
        }
    }
}
