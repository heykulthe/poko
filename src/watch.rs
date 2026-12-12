//! Watchers and schedules: the agent's "tell me when…" and "every weekday
//! at 9…" powers, kept by the pet so they outlive the chat. Checks run on
//! worker threads; results come back through a channel polled once a second
//! (no cost while nothing is due). Saved in `watches.jsonl`.
//! Child module of `brain`.

use super::*;
use crate::agent::hands;
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Debug, PartialEq)]
pub enum Until {
    Changes,
    Succeeds,
    Fails,
    Contains(String),
    Lacks(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum WatchKind {
    /// run `command` every `every` seconds until the condition holds
    Check { command: String, every: f64, until: Until, message: String, repeat: bool },
    /// run `prompt` through her agent at `at_min` local time on `days` (bit 0 = Monday)
    Daily { at_min: u32, days: u8, prompt: String },
}

#[derive(Clone, Debug)]
pub struct Watch {
    pub id: u64,
    pub label: String,
    pub kind: WatchKind,
    /// next run (epoch secs)
    pub next: f64,
    /// last output of a check (for "changes")
    pub last: Option<String>,
    pub fired: u32,
}

pub struct Watcher {
    pub list: Vec<Watch>,
    tx: Sender<(u64, i32, String)>,
    rx: Receiver<(u64, i32, String)>,
    running: Vec<u64>,
    loaded: bool,
    last_step: f64,
    next_id: u64,
}

impl Default for Watcher {
    fn default() -> Watcher {
        let (tx, rx) = channel();
        Watcher { list: Vec::new(), tx, rx, running: Vec::new(), loaded: false, last_step: 0.0, next_id: 1 }
    }
}

fn until_from(v: &Value) -> Until {
    let m = v["match"].as_str().unwrap_or("").to_string();
    match v["until"].as_str().unwrap_or("changes") {
        "succeeds" => Until::Succeeds,
        "fails" => Until::Fails,
        "contains" => Until::Contains(m),
        "lacks" => Until::Lacks(m),
        _ => Until::Changes,
    }
}

impl Watch {
    fn from_json(v: &Value, id: u64, now: f64) -> Option<Watch> {
        let label = v["label"].as_str().unwrap_or("watch").chars().take(60).collect::<String>();
        let kind = match v["kind"].as_str()? {
            "check" => WatchKind::Check {
                command: v["command"].as_str()?.to_string(),
                every: v["every_min"].as_f64().unwrap_or(5.0).clamp(1.0, 1440.0) * 60.0,
                until: until_from(v),
                message: v["message"].as_str().unwrap_or("").to_string(),
                repeat: v["repeat"].as_bool().unwrap_or(false),
            },
            "daily" => WatchKind::Daily { at_min: v["at_min"].as_u64()? as u32 % 1440, days: v["days"].as_u64().unwrap_or(0x7f) as u8 & 0x7f, prompt: v["prompt"].as_str()?.to_string() },
            _ => return None,
        };
        // a check runs right away (to learn the starting state); saved ones resume
        let next = v["next"].as_f64().unwrap_or(now);
        Some(Watch { id, label, kind, next, last: v["last"].as_str().map(String::from), fired: v["fired"].as_u64().unwrap_or(0) as u32 })
    }

    fn to_json(&self) -> Value {
        match &self.kind {
            WatchKind::Check { command, every, until, message, repeat } => {
                let (u, m) = match until {
                    Until::Changes => ("changes", ""),
                    Until::Succeeds => ("succeeds", ""),
                    Until::Fails => ("fails", ""),
                    Until::Contains(m) => ("contains", m.as_str()),
                    Until::Lacks(m) => ("lacks", m.as_str()),
                };
                json!({ "kind": "check", "label": self.label, "command": command, "every_min": every / 60.0, "until": u, "match": m, "message": message, "repeat": repeat, "next": self.next, "last": self.last, "fired": self.fired })
            }
            WatchKind::Daily { at_min, days, prompt } => json!({ "kind": "daily", "label": self.label, "at_min": at_min, "days": days, "prompt": prompt, "next": self.next, "fired": self.fired }),
        }
    }

    /// Does this check result mean "it happened"?
    pub fn triggered(&self, code: i32, out: &str) -> bool {
        let WatchKind::Check { until, .. } = &self.kind else { return false };
        let has = |m: &str| out.to_lowercase().contains(&m.to_lowercase());
        match until {
            Until::Changes => self.last.as_deref().map(|l| l.trim() != out.trim()).unwrap_or(false),
            Until::Succeeds => code == 0,
            Until::Fails => code != 0,
            Until::Contains(m) => has(m),
            Until::Lacks(m) => !has(m),
        }
    }
}

impl Brain {
    fn watches_load(&mut self, now: f64) {
        if self.watcher.loaded {
            return;
        }
        self.watcher.loaded = true;
        if cfg!(test) {
            return;
        }
        let text = std::fs::read_to_string(hands::watches_file()).unwrap_or_default();
        for line in text.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                let id = self.watcher.next_id;
                if let Some(w) = Watch::from_json(&v, id, now) {
                    self.watcher.next_id += 1;
                    self.watcher.list.push(w);
                }
            }
        }
    }

    fn watches_save(&self) {
        let s: String = self.watcher.list.iter().map(|w| format!("{}\n", w.to_json())).collect();
        let _ = std::fs::create_dir_all(crate::store::config_dir());
        let _ = std::fs::write(hands::watches_file(), s);
    }

    /// Next local time at `at_min` on one of `days`, after `now`.
    fn next_daily(&self, now: f64, at_min: u32, days: u8) -> f64 {
        let local = now + self.tz_offset as f64;
        let day0 = (local / 86400.0).floor();
        for k in 0..8 {
            let d = day0 + k as f64;
            // 1970-01-01 was a Thursday: Monday-based index
            let wd = ((d as i64 + 3).rem_euclid(7)) as u8;
            let t = d * 86400.0 + at_min as f64 * 60.0 - self.tz_offset as f64;
            if days & (1 << wd) != 0 && t > now + 1.0 {
                return t;
            }
        }
        now + 86400.0
    }

    /// A watcher/schedule from her agent (or `poko mcp`).
    pub(super) fn watch_add(&mut self, v: Value, now: f64) {
        self.watches_load(now);
        let id = self.watcher.next_id;
        let Some(mut w) = Watch::from_json(&v, id, now) else { return };
        self.watcher.next_id += 1;
        if let WatchKind::Daily { at_min, days, .. } = w.kind {
            w.next = self.next_daily(now, at_min, days);
        }
        // same label replaces the old one
        self.watcher.list.retain(|o| o.label != w.label);
        self.watcher.list.push(w);
        if self.watcher.list.len() > 50 {
            self.watcher.list.remove(0);
        }
        self.watches_save();
    }

    pub(super) fn watch_remove(&mut self, label: &str, now: f64) -> usize {
        self.watches_load(now);
        let n = self.watcher.list.len();
        let l = label.trim().to_lowercase();
        self.watcher.list.retain(|w| !(l == "all" || l.is_empty() || w.label.to_lowercase().contains(&l)));
        self.watches_save();
        n - self.watcher.list.len()
    }

    pub(super) fn watches_summary(&mut self, now: f64) -> String {
        self.watches_load(now);
        if self.watcher.list.is_empty() {
            return "not watching anything. ask her: “tell me when … ” or “every weekday at 9 …”".into();
        }
        self.watcher
            .list
            .iter()
            .map(|w| {
                let mins = ((w.next - now) / 60.0).max(0.0).round() as i64;
                let when = if mins < 60 { format!("in {mins} min") } else { format!("in {}h{:02}", mins / 60, mins % 60) };
                match &w.kind {
                    WatchKind::Check { .. } => format!("👀 {} · next check {when}", w.label),
                    WatchKind::Daily { at_min, .. } => format!("⏰ {} · {:02}:{:02} · next {when}", w.label, at_min / 60, at_min % 60),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Once a second: start due checks, collect results, run due schedules.
    pub(super) fn step_watches(&mut self, now: f64) {
        if now - self.watcher.last_step < 1.0 {
            return;
        }
        self.watcher.last_step = now;
        self.watches_load(now);
        let mut changed = false;
        // finished checks
        while let Ok((id, code, out)) = self.watcher.rx.try_recv() {
            self.watcher.running.retain(|&r| r != id);
            let Some(i) = self.watcher.list.iter().position(|w| w.id == id) else { continue };
            changed = true;
            let fire = self.watcher.list[i].triggered(code, &out);
            self.watcher.list[i].last = Some(out.chars().take(4000).collect());
            if fire {
                let w = self.watcher.list[i].clone();
                self.watch_fire(&w, &out, now);
                let keep = matches!(w.kind, WatchKind::Check { repeat: true, .. });
                if keep {
                    self.watcher.list[i].fired += 1;
                } else {
                    self.watcher.list.remove(i);
                }
            }
        }
        // due ones
        let due: Vec<usize> = (0..self.watcher.list.len()).filter(|&i| self.watcher.list[i].next <= now && !self.watcher.running.contains(&self.watcher.list[i].id)).collect();
        for i in due.into_iter().rev() {
            let w = self.watcher.list[i].clone();
            match &w.kind {
                WatchKind::Check { command, every, .. } => {
                    self.watcher.list[i].next = now + every;
                    self.watcher.running.push(w.id);
                    let (tx, cmd, id) = (self.watcher.tx.clone(), command.clone(), w.id);
                    std::thread::spawn(move || {
                        let cancel = std::sync::atomic::AtomicBool::new(false);
                        let r = crate::agent::tools::sh_pub(&cmd, std::time::Duration::from_secs(60), &cancel);
                        let (code, out) = r.unwrap_or_else(|e| (-1, e));
                        let _ = tx.send((id, code, out));
                    });
                }
                WatchKind::Daily { at_min, days, prompt } => {
                    if self.agent_busy() {
                        // she's busy: try again in a minute
                        self.watcher.list[i].next = now + 60.0;
                    } else {
                        self.watcher.list[i].next = self.next_daily(now, *at_min, *days);
                        self.watcher.list[i].fired += 1;
                        self.chat_push(true, &format!("⏰ {}", w.label), true);
                        self.ask_shown(&format!("⏰ {}", w.label), prompt, Vec::new(), now);
                    }
                }
            }
            changed = true;
        }
        if changed {
            self.watches_save();
        }
    }

    fn watch_fire(&mut self, w: &Watch, out: &str, _now: f64) {
        let WatchKind::Check { message, .. } = &w.kind else { return };
        let first = out.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(80).collect::<String>();
        let msg = if message.is_empty() { if first.is_empty() { format!("{}: it happened!", w.label) } else { format!("{}: {first}", w.label) } } else { message.clone() };
        self.fx.push(Fx::Notify(format!("👀 {msg}")));
        self.chat_push(true, &format!("👀 {msg}"), false);
        self.agent_say(&format!("👀 {msg}"), 12.0);
        self.set_mode(Mode::Attention, 4.0);
        self.sound(Snd::Mew);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(until: &str, m: &str) -> Watch {
        Watch::from_json(&json!({ "kind": "check", "label": "t", "command": "true", "until": until, "match": m }), 1, 0.0).unwrap()
    }

    #[test]
    fn conditions() {
        let mut w = check("changes", "");
        assert!(!w.triggered(0, "a"), "first result only sets the baseline");
        w.last = Some("a".into());
        assert!(!w.triggered(0, "a\n") && w.triggered(0, "b"));
        assert!(check("succeeds", "").triggered(0, "") && !check("succeeds", "").triggered(1, ""));
        assert!(check("fails", "").triggered(2, ""));
        assert!(check("contains", "DONE").triggered(0, "build done ✓"));
        assert!(check("lacks", "error").triggered(0, "all good"));
    }

    #[test]
    fn schedules_and_round_trip() {
        let mut b = Brain::bare();
        let now = b.now;
        b.watch_add(json!({ "kind": "daily", "label": "brief", "at_min": 9 * 60, "days": 0x1f, "prompt": "brief me" }), now);
        let w = &b.watcher.list[0];
        assert!(w.next > now && w.next - now <= 8.0 * 86400.0);
        let back = Watch::from_json(&w.to_json(), 9, now).unwrap();
        assert_eq!(back.kind, w.kind);
        // a weekday 09:00 local
        let local = back.next + b.tz_offset as f64;
        assert_eq!(((local % 86400.0) / 60.0).round() as i64, 9 * 60);
        let wd = (((local / 86400.0).floor() as i64) + 3).rem_euclid(7);
        assert!(wd < 5, "weekday");
        // same label replaces; remove by label
        b.watch_add(json!({ "kind": "check", "label": "brief", "command": "true", "until": "succeeds" }), now);
        assert_eq!(b.watcher.list.len(), 1);
        assert_eq!(b.watch_remove("bri", now), 1);
        assert!(b.watches_summary(now).contains("not watching"));
    }

    #[test]
    fn a_check_fires_and_ends() {
        let mut b = Brain::bare();
        let now = b.now;
        b.on_agent(crate::agent::AgentEv::Pet(crate::agent::PetAct::Watch(json!({ "kind": "check", "label": "file", "command": "echo ready", "until": "contains", "match": "ready", "message": "it's ready" }))), now);
        assert_eq!(b.watcher.list.len(), 1);
        let t0 = std::time::Instant::now();
        let mut t = now;
        while !b.watcher.list.is_empty() && t0.elapsed().as_secs() < 10 {
            t += 1.5;
            b.step_watches(t);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(b.watcher.list.is_empty(), "fired once and was removed");
        assert!(b.fx.iter().any(|f| matches!(f, Fx::Notify(m) if m.contains("it's ready"))));
    }
}
