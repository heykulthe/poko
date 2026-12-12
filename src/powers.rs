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
    /// when it arrived (for the pop-in animation)
    pub at: f64,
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
    pub confirm_at: f64,
    /// how her last task ended (for her face in the chat)
    pub mood: crate::pfp::Face,
    /// the finished reply, split into bubble-sized bursts; `shown` = current one
    pub bursts: Vec<String>,
    pub shown: usize,
    /// full text of the last reply (for "more" / the chat window)
    pub last_reply: String,
    pub tokens: (u64, u64),
    /// today / this month / all time (persisted, for the panel, /tokens and the cap)
    pub usage: agent::usage::Ledger,
    pub started: f64,
    /// the current run is the settings page's Test (kept out of the chat)
    pub testing: bool,
    /// last Test: (when started, Ok(reply)/Err(why), seconds, model)
    pub test: Option<(f64, Option<Result<String, String>>, f64, String)>,
    /// which brains are usable, and what `auto` resolves to (checked at most
    /// every few seconds: the AI page draws often)
    pub ready: std::cell::RefCell<(f64, Vec<bool>, Option<String>)>,
}

fn chat_file() -> std::path::PathBuf {
    crate::store::config_dir().join("chat.json")
}

impl Powers {
    /// Keep the chat across restarts: the last messages, her conversation
    /// memory and the CLI session (a private file, never sent anywhere).
    pub fn save_chat(&self) {
        if cfg!(test) {
            return;
        }
        let msgs: Vec<serde_json::Value> = self.chat.iter().rev().take(120).rev().map(|m| serde_json::json!({ "poko": m.poko, "text": m.text, "note": m.note, "at": m.at })).collect();
        let v = serde_json::json!({ "chat": msgs, "history": self.history, "cli": agent::cli::session() });
        let f = chat_file();
        let _ = std::fs::create_dir_all(crate::store::config_dir());
        if std::fs::write(&f, v.to_string()).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600));
            }
        }
    }

    fn load_chat(&mut self) {
        if cfg!(test) {
            return;
        }
        let Ok(t) = std::fs::read_to_string(chat_file()) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { return };
        for m in v["chat"].as_array().into_iter().flatten() {
            self.chat.push_back(ChatMsg { poko: m["poko"] == true, text: m["text"].as_str().unwrap_or("").to_string(), note: m["note"] == true, at: m["at"].as_f64().unwrap_or(0.0) });
        }
        if let Some(h) = v["history"].as_array() {
            self.history = h.clone();
        }
        if let (Some(b), Some(sid)) = (v["cli"][0].as_str(), v["cli"][1].as_str()) {
            agent::cli::restore_session(b, sid);
        }
    }

    pub fn new(ai: AiConfig) -> Powers {
        Powers { ai, chat: Default::default(), handle: None, history: Vec::new(), live: String::new(), status: String::new(), confirm: None, confirm_at: 0.0, mood: crate::pfp::Face::Neutral, bursts: Vec::new(), shown: 0, last_reply: String::new(), tokens: (0, 0), usage: agent::usage::Ledger::load(), started: 0.0, testing: false, test: None, ready: std::cell::RefCell::new((f64::MIN, Vec::new(), None)) }
            .with_saved_chat()
    }

    fn with_saved_chat(mut self) -> Powers {
        self.load_chat();
        self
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

    pub(super) fn chat_push(&mut self, poko: bool, text: &str, note: bool) {
        self.powers.chat.push_back(ChatMsg { poko, text: text.to_string(), note, at: self.now });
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
        let (_, month) = self.usage_keys(now);
        if self.powers.usage.over_cap(self.powers.ai.monthly_cap, month) {
            let cap = agent::usage::short(self.powers.ai.monthly_cap);
            self.chat_push(true, &format!("monthly AI cap reached ({cap} tokens). raise it in settings → AI"), true);
            self.say(&format!("used up this month's\n{cap} tokens 😿"), 5.0);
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
        if self.bar.is_none() {
            self.agent_say("💭 thinking…", 60.0);
        }
        if self.busy() {
            self.end_fun();
        }
        self.nav = None;
        self.set_mode(Mode::Curious, 30.0);
    }

    /// (local day number, year*12 + month) for the usage ledger.
    pub(super) fn usage_keys(&self, now: f64) -> (i64, i64) {
        let (days, m, _, _) = self.local(now);
        let (y, _, _) = civil(days);
        (days, y * 12 + m as i64)
    }

    /// Settings → AI → Test: one tiny request on its own (no chat, no history),
    /// result shown on the page.
    pub(super) fn ai_test(&mut self, now: f64) {
        if self.agent_busy() {
            self.powers.test = Some((now, Some(Err("she's busy with something, try again in a moment".into())), 0.0, String::new()));
            return;
        }
        self.powers.ai = AiConfig::load_or(&self.powers.ai);
        if self.powers.ai.resolved().is_none() {
            self.powers.test = Some((now, Some(Err("nothing connected: pick a brain and paste a key, or install the claude CLI".into())), 0.0, String::new()));
            return;
        }
        let task = Task { prompt: "Say hi in at most 8 words, in your voice, and say which model you are.".into(), images: Vec::new(), history: Vec::new(), ctx: self.ai_context(now) };
        self.powers.handle = Some(agent::run::spawn(task, self.powers.ai.clone()));
        self.powers.testing = true;
        self.powers.started = now;
        self.powers.live.clear();
        self.powers.test = Some((now, None, 0.0, String::new()));
        self.set_mode(Mode::Curious, 10.0);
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
    pub(super) fn agent_say(&mut self, text: &str, secs: f32) {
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

    pub(super) fn on_agent(&mut self, e: AgentEv, now: f64) {
        match e {
            AgentEv::Status(s) => {
                self.powers.status = s.clone();
                if self.powers.confirm.is_none() && self.bar.is_none() {
                    self.agent_say(&s, 60.0);
                }
            }
            AgentEv::Text(t) => {
                self.powers.live.push_str(&t);
                // (the chat window shows the reply; her bubble only when it's closed)
                if self.powers.confirm.is_none() && self.bar.is_none() && !self.powers.testing {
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
                self.powers.confirm_at = now;
                // "what's on my screen?" already is the yes: don't ask again
                if what.starts_with("look at your screen") && self.asked_about_screen() {
                    self.agent_confirm(true);
                    return;
                }
                let ask = format!("can i {what}?");
                if self.bar.is_none() {
                    self.agent_say(&ask, 180.0);
                    self.bubble_act = Some((talk::BubbleAct::AgentOk(id), self.t + self.secs(180.0) as u64));
                }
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
            AgentEv::Done { text, history, usage, cost, model } => {
                self.powers.handle = None;
                self.powers.confirm = None;
                self.powers.tokens.0 += usage.0;
                self.powers.tokens.1 += usage.1;
                let (day, month) = self.usage_keys(now);
                self.powers.usage.record(day, month, usage.0, usage.1, cost, &model);
                if std::mem::take(&mut self.powers.testing) {
                    // the settings page's Test: show the result there, not in the chat
                    let took = now - self.powers.started;
                    self.powers.test = Some((self.powers.started, Some(Ok(persona::clean(&text))), took, model));
                    self.set_mode(Mode::Happy, 1.5);
                    return;
                }
                self.powers.history = history;
                self.powers.save_chat();
                let clean = persona::clean(&text);
                let clean = if clean.is_empty() { "done ✨".to_string() } else { clean };
                self.powers.last_reply = clean.clone();
                self.powers.mood = crate::pfp::Face::Happy;
                self.st.tasks_done += 1;
                // the streamed text was already on screen in the typing bubble:
                // the final reply takes its place without sliding in again
                let streamed = self.bar.is_some() && !self.powers.live.trim().is_empty();
                self.chat_push(true, &clean, false);
                if streamed {
                    if let Some(m) = self.powers.chat.back_mut() {
                        m.at -= 1.0;
                    }
                }
                self.powers.bursts = persona::pages(&clean, BUBBLE_W, BUBBLE_LINES);
                self.powers.shown = 0;
                if self.bar.is_none() {
                    self.show_burst();
                } else {
                    self.bubble = None;
                }
                self.set_mode(Mode::Happy, 2.0);
                self.sound(Snd::Chirp);
                self.gain(2.0);
            }
            AgentEv::Error(e) => {
                self.powers.handle = None;
                self.powers.confirm = None;
                self.bubble_act = None;
                self.powers.live.clear();
                if std::mem::take(&mut self.powers.testing) {
                    let took = now - self.powers.started;
                    self.powers.test = Some((self.powers.started, Some(Err(e)), took, self.brain_label()));
                    self.set_mode(Mode::Sad, 1.5);
                    return;
                }
                if e == "stopped" {
                    self.chat_push(true, "stopped", true);
                    self.say("ok, stopped 🐾", 2.5);
                    self.set_mode(Mode::Idle, 0.0);
                } else {
                    self.powers.mood = crate::pfp::Face::Sad;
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

    /// `poko mcp` (Claude Code using her tools) wants your OK for a step.
    pub fn external_confirm(&mut self, id: u64, what: &str, now: f64) {
        if let Some((old, _)) = self.powers.confirm.take() {
            if old >= 1 << 40 {
                self.fx.push(Fx::ConfirmReply(old, false));
            }
        }
        self.on_agent(AgentEv::Confirm { id, what: what.to_string() }, now);
    }

    /// The user's latest chat message asks her to look at the screen.
    pub(super) fn asked_about_screen(&self) -> bool {
        let Some(m) = self.powers.chat.iter().rev().find(|m| !m.poko && !m.note) else { return false };
        let t = m.text.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
        has(&["screen", "display", "monitor", "window", "on my desktop"])
            || (has(&["look at", "see this", "see that", "what's this", "whats this", "what is this", "read this", "this error"]) && t.len() < 160)
    }

    /// Answer a pending ✔/✖ question.
    pub(super) fn agent_confirm(&mut self, ok: bool) {
        let Some((id, what)) = self.powers.confirm.take() else { return };
        if id >= 1 << 40 {
            // asked by `poko mcp`
            self.fx.push(Fx::ConfirmReply(id, ok));
        } else if let Some(h) = &self.powers.handle {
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
        match self.resolved_brain().as_deref() {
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
        agent::cli::forget_session();
        self.powers.save_chat();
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
            PetAct::Watch(v) => self.watch_add(v, now),
            PetAct::Unwatch(l) => {
                self.watch_remove(&l, now);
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
    /// Refresh the readiness cache if it's stale (never spawns processes).
    fn ready_refresh(&self) {
        use crate::agent::cli::Kind;
        use crate::agent::config::key;
        let mut r = self.powers.ready.borrow_mut();
        if self.now - r.0 < 5.0 && !r.1.is_empty() {
            return;
        }
        let cli = [Kind::Claude.installed(), Kind::Codex.installed(), Kind::Gemini.installed()];
        let has = |p: &str| key(p).is_some();
        let prof = (!self.powers.ai.aws_profile.is_empty()).then_some(self.powers.ai.aws_profile.as_str());
        let bedrock = has("bedrock") || crate::agent::sigv4::find_creds_ex(prof, false).is_some() || crate::agent::sigv4::profile_signs_in(prof);
        let v: Vec<bool> = PROVIDERS
            .iter()
            .map(|(_, p)| match *p {
                "auto" => has("anthropic") || cli.iter().any(|&c| c) || has("bedrock") || has("openai") || has("gemini"),
                "anthropic" | "openai" | "gemini" => has(p),
                "bedrock" => bedrock,
                "claude-cli" => cli[0],
                "codex-cli" => cli[1],
                "gemini-cli" => cli[2],
                _ => true,
            })
            .collect();
        *r = (self.now, v, self.powers.ai.resolved());
    }

    /// Can this brain be used right now (key present / CLI installed)?
    pub(super) fn provider_ready(&self, p: &str) -> bool {
        self.ready_refresh();
        let i = PROVIDERS.iter().position(|(_, v)| *v == p).unwrap_or(0);
        self.powers.ready.borrow().1.get(i).copied().unwrap_or(false)
    }

    /// What `auto` (or the chosen brain) resolves to, cached.
    pub(super) fn resolved_brain(&self) -> Option<String> {
        self.ready_refresh();
        self.powers.ready.borrow().2.clone()
    }

    /// Which key slot the selected provider uses.
    pub(super) fn key_slot(&self) -> Option<&'static str> {
        match self.resolved_brain().as_deref().unwrap_or(&self.powers.ai.provider) {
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
            self.powers.ready.borrow_mut().0 = f64::MIN;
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
                self.powers.ready.borrow_mut().0 = f64::MIN;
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

    /// Typing in the control panel (no text fields there yet).
    pub fn panel_key(&mut self, _st: &mut PanelState, _k: talk::Key, _now: f64) -> bool {
        false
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
