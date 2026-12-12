//! Slash commands in the chat: `/help`, `/new`, `/model …`, `/tokens`…
//! Typing `/` lists them (filtered as you type; ↑↓ pick, Tab completes,
//! Enter runs). Child module of `brain`.

use super::*;
use crate::agent::usage;

/// (name, argument hint, what it does)
pub(super) const SLASH: &[(&str, &str, &str)] = &[
    ("help", "", "What you can type here"),
    ("new", "", "New chat: she forgets this conversation"),
    ("clear", "", "Clear the window (she still remembers)"),
    ("stop", "", "Stop what she's doing"),
    ("retry", "", "Ask your last message again"),
    ("copy", "", "Copy her last reply"),
    ("undo", "", "Undo her last file change"),
    ("screen", "[question]", "Look at your screen"),
    ("tokens", "", "AI usage today and this month"),
    ("model", "[name]", "Show or switch the model"),
    ("brain", "[claude|bedrock|gpt|gemini|cli…]", "Show or switch her AI brain"),
    ("think", "quick|balanced|deep", "How hard she thinks"),
    ("voice", "cave|chatty|plain", "How she talks"),
    ("test", "", "Check her AI brain works"),
    ("remember", "<fact>", "Remember something about you"),
    ("forget", "<text>", "Forget remembered things"),
    ("remind", "<when> <what>", "e.g. /remind in 10 min stretch"),
    ("note", "<text>", "Save a note"),
    ("watches", "", "What she's keeping an eye on"),
    ("brief", "", "A quick brief: today, reminders, your computer"),
    ("settings", "", "Open her settings"),
];

impl Brain {
    /// Commands matching what's typed after `/` (all of them for a bare `/`).
    pub(super) fn slash_matches(text: &str) -> Vec<usize> {
        let Some(rest) = text.strip_prefix('/') else { return Vec::new() };
        if rest.contains(' ') {
            // typing arguments: only the command itself (for its hint)
            let name = rest.split(' ').next().unwrap_or("");
            return SLASH.iter().position(|c| c.0 == name).into_iter().collect();
        }
        let q = rest.to_lowercase();
        let mut v: Vec<usize> = (0..SLASH.len()).filter(|&i| SLASH[i].0.starts_with(&q)).collect();
        // then anything containing it ("/tok" → tokens, "/en" → screen…)
        v.extend((0..SLASH.len()).filter(|&i| !SLASH[i].0.starts_with(&q) && SLASH[i].0.contains(&q)));
        v
    }

    /// Complete `/to` to `/tokens ` (the highlighted match, else the first).
    pub(super) fn slash_complete(text: &str, sel: Option<usize>) -> Option<String> {
        let m = Brain::slash_matches(text);
        let i = sel.and_then(|s| m.get(s).copied()).or(m.first().copied())?;
        Some(format!("/{} ", SLASH[i].0))
    }

    /// Run a slash command typed in the chat. Returns false if it isn't one.
    pub(super) fn slash(&mut self, raw: &str, now: f64) -> bool {
        let Some(rest) = raw.trim().strip_prefix('/') else { return false };
        let (name, arg) = match rest.split_once(' ') {
            Some((n, a)) => (n.to_lowercase(), a.trim().to_string()),
            None => (rest.to_lowercase(), String::new()),
        };
        // an unambiguous prefix works too ("/tok")
        let name = if SLASH.iter().any(|c| c.0 == name) {
            name
        } else {
            let m: Vec<_> = SLASH.iter().filter(|c| c.0.starts_with(&name)).collect();
            match m.as_slice() {
                [one] => one.0.to_string(),
                _ => {
                    self.chat_push(false, raw.trim(), false);
                    self.chat_push(true, &format!("no /{name} command. type / to see them all"), true);
                    return true;
                }
            }
        };
        let echo = raw.trim().to_string();
        let note = |b: &mut Brain, t: &str| {
            b.chat_push(false, &echo, false);
            b.chat_push(true, t, true);
        };
        match name.as_str() {
            "help" => {
                let list: Vec<String> = SLASH.iter().map(|(n, a, d)| if a.is_empty() { format!("/{n}  {d}") } else { format!("/{n} {a}  {d}") }).collect();
                note(self, &list.join("\n"));
            }
            "new" => {
                self.agent_stop();
                self.agent_reset();
                self.chat_push(true, "new chat ✨", true);
            }
            "clear" => {
                self.powers.chat.clear();
                self.powers.save_chat();
            }
            "stop" => {
                if self.agent_busy() {
                    self.agent_stop();
                } else {
                    note(self, "nothing running");
                }
            }
            "retry" => match self.powers.chat.iter().rev().find(|m| !m.poko && !m.note && !m.text.starts_with('/')).map(|m| m.text.clone()) {
                Some(t) => self.ask_shown(&t, &t, Vec::new(), now),
                None => note(self, "nothing to retry yet"),
            },
            "copy" => {
                let r = self.powers.last_reply.clone();
                if r.is_empty() {
                    note(self, "she hasn't said anything to copy yet");
                } else {
                    self.fx.push(Fx::Copy(r));
                    note(self, "copied her last reply ✓");
                }
            }
            "undo" => {
                let m = match crate::agent::tools::undo_last() {
                    Ok(m) => format!("undone ↩ {m}"),
                    Err(e) => e,
                };
                note(self, &m);
            }
            "screen" => {
                let q = if arg.is_empty() { "tell me briefly what's going on and whether anything needs my attention" } else { arg.as_str() };
                self.ask_shown(&echo, &format!("Look at my screen and {q}"), Vec::new(), now);
            }
            "tokens" => {
                self.powers.usage.roll(self.usage_keys(now).0, self.usage_keys(now).1);
                let u = &self.powers.usage;
                let line = |label: &str, t: &usage::Tally| format!("{label}: {} in · {} out · {} reqs · {}", usage::short(t.input), usage::short(t.output), t.reqs, usage::dollars(t.cost));
                let mut s = vec![line("today", &u.today), line("this month", &u.this_month), line("all time", &u.all_time)];
                let cap = self.powers.ai.monthly_cap;
                if cap > 0 {
                    s.push(format!("monthly cap: {} of {} used", usage::short(u.this_month.tokens()), usage::short(cap)));
                }
                if u.last.0 + u.last.1 > 0 {
                    s.push(format!("last reply: {} in · {} out · {}", usage::short(u.last.0), usage::short(u.last.1), usage::dollars(u.last.2)));
                }
                note(self, &s.join("\n"));
            }
            "model" => {
                if arg.is_empty() {
                    let m = if self.powers.ai.model.is_empty() { "default".to_string() } else { self.powers.ai.model.clone() };
                    note(self, &format!("brain: {} · model: {m}", self.brain_label()));
                } else {
                    self.powers.ai.model = if arg == "default" { String::new() } else { arg.clone() };
                    self.powers.ai.save();
                    self.powers.history.clear();
                    note(self, &format!("model → {arg}"));
                }
            }
            "brain" => {
                if arg.is_empty() {
                    let names: Vec<&str> = super::powers::PROVIDERS.iter().map(|p| p.1).collect();
                    note(self, &format!("brain: {}\npick one: /brain {}", self.brain_label(), names.join(" | ")));
                } else {
                    let a = arg.to_lowercase();
                    let alias = match a.as_str() {
                        "claude" | "anthropic" | "api" => "anthropic",
                        "gpt" | "openai" | "chatgpt" => "openai",
                        "cli" | "claude-code" | "claudecode" | "code" => "claude-cli",
                        "aws" => "bedrock",
                        _ => a.as_str(),
                    };
                    match super::powers::PROVIDERS.iter().position(|p| p.1 == alias || p.0.to_lowercase() == a) {
                        Some(i) => {
                            self.ai_set_provider(i);
                            note(self, &format!("brain → {}", self.brain_label()));
                        }
                        None => note(self, &format!("don't know a brain called {arg}. try /brain")),
                    }
                }
            }
            "think" => {
                let i = match arg.to_lowercase().as_str() {
                    "quick" | "low" | "fast" => Some(0),
                    "balanced" | "medium" | "normal" => Some(1),
                    "deep" | "high" | "hard" => Some(2),
                    _ => None,
                };
                match i {
                    Some(i) => {
                        self.ai_effort(i);
                        note(self, &format!("thinking → {}", ["quick", "balanced", "deep"][i as usize]));
                    }
                    None => note(self, "/think quick | balanced | deep"),
                }
            }
            "voice" => {
                let i = match arg.to_lowercase().as_str() {
                    "cave" | "cave-cat" | "cavecat" | "cat" => Some(0),
                    "chatty" => Some(1),
                    "plain" | "normal" => Some(2),
                    _ => None,
                };
                match i {
                    Some(i) => {
                        self.ai_style(i);
                        note(self, &format!("voice → {}", ["cave-cat", "chatty", "plain"][i as usize]));
                    }
                    None => note(self, "/voice cave | chatty | plain"),
                }
            }
            "test" => self.ask_shown(&echo, "Say hi in at most 8 words, in your voice, and say which model you are.", Vec::new(), now),
            "remember" | "forget" | "note" | "remind" if arg.is_empty() => {
                let hint = SLASH.iter().find(|c| c.0 == name).map(|c| c.1).unwrap_or("");
                note(self, &format!("/{name} {hint}"));
            }
            "remember" => self.chat_command(&format!("remember {arg}"), now),
            "forget" => self.chat_command(&format!("forget {arg}"), now),
            "note" => self.chat_command(&format!("note {arg}"), now),
            "remind" => {
                let a = if arg.starts_with("me ") { arg.clone() } else { format!("me {arg}") };
                self.chat_command(&format!("remind {a}"), now);
            }
            "watches" => {
                let s = self.watches_summary(now);
                note(self, &s);
            }
            "brief" => {
                if let Some(i) = super::powers::PRESETS.iter().position(|p| p.0 == "Brief me") {
                    self.ask_preset(i, now);
                }
            }
            "settings" => {
                self.chat_push(false, &echo, false);
                self.act(Act::Panel, now);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_and_completion() {
        assert_eq!(Brain::slash_matches("/").len(), SLASH.len());
        let m = Brain::slash_matches("/to");
        assert_eq!(SLASH[m[0]].0, "tokens");
        assert_eq!(Brain::slash_complete("/to", None).as_deref(), Some("/tokens "));
        assert_eq!(SLASH[Brain::slash_matches("/model gpt-5")[0]].0, "model", "args keep the hint");
        assert!(Brain::slash_matches("hello").is_empty());
    }

    #[test]
    fn commands_run_in_the_chat() {
        let mut b = Brain::bare();
        let now = b.now;
        assert!(b.slash("/help", now));
        assert!(b.powers.chat.iter().any(|m| m.note && m.text.contains("/tokens")));
        assert!(b.slash("/tok", now), "unique prefix");
        assert!(b.powers.chat.iter().any(|m| m.note && m.text.starts_with("today:")));
        b.slash("/think deep", now);
        assert_eq!(b.powers.ai.effort, crate::agent::llm::Effort::High);
        b.slash("/clear", now);
        assert!(b.powers.chat.is_empty());
        b.slash("/zzz", now);
        assert!(b.powers.chat.iter().any(|m| m.text.contains("no /zzz")));
        assert!(!b.slash("just chatting", now));
    }
}
