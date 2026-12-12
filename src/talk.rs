//! Talking to Poko: the "Tell Poko…" command bar, what she understands, the
//! clipboard helper, and the things she remembers for you (notes + reminders).
//! Child module of `brain`.

use super::*;
use crate::text::Weight;
use crate::ui::{icon, Ui};

/// Logical size of the command bar window.
/// The chat launcher (KRunner / Spotlight style): logical width, input row
/// height, and the most it may grow to.
pub const BAR_W: usize = 640;
pub const BAR_H: usize = 64;
const BAR_MAX_H: f32 = 500.0;
/// The tallest the chat gets (logical px): its window is made this tall once
/// and clipped to the current height, so growing never resizes a window.
pub const BAR_MAX: usize = BAR_MAX_H as usize;
const BUBBLE_TEXT_W: f32 = 400.0;

pub struct Bar {
    pub text: String,
    pub reply: Option<String>,
    pub hist: Option<usize>,
    pub opened: f64,
    /// last keypress / click (it closes itself after a quiet while)
    pub last: f64,
    /// highlighted suggestion row
    pub sel: Option<usize>,
    /// clickable areas from the last draw
    pub hits: std::cell::RefCell<Vec<((f32, f32, f32, f32), BarHit)>>,
    /// where the suggestion highlight is drawn (it glides to the selected row)
    pub sel_y: std::cell::Cell<f32>,
    pub last_draw: std::cell::Cell<f64>,
    /// the last layout and what it was made from (text wrapping is costly;
    /// size, highlight and drawing all ask for it every frame)
    layout: std::cell::RefCell<Option<(u64, Layout)>>,
}

type Layout = (f32, std::rc::Rc<Vec<(BarItem, f32, Vec<String>)>>);

#[derive(Clone, Copy, PartialEq)]
pub enum BarHit {
    Allow,
    Deny,
    Suggest(usize),
    /// a slash command row (index into slash::SLASH)
    Slash(usize),
    Send,
    Stop,
}

/// What the chat window lists under the input.
#[derive(Clone)]
enum BarItem {
    Msg { poko: bool, text: String, note: bool, at: f64 },
    Typing(String),
    Confirm(String, f64),
    Suggest(usize, String),
    Hint(String),
    /// (row, index into SLASH)
    Slash(usize, usize),
    /// "Today 14:05" between messages
    Time(String),
    /// small grey section title
    Header(String),
}

pub enum Key {
    Char(char),
    Back,
    Enter,
    Esc,
    Up,
    Down,
    Left,
    Right,
    ClearLine,
    DeleteWord,
    Paste(String),
    Tab,
}

/// A clickable action offered in her speech bubble.
#[derive(Clone)]
pub enum BubbleAct {
    Copy(String, &'static str),
    Note(String),
    /// ✔ for a step her agent wants to take
    AgentOk(u64),
    /// show the next part of a long reply
    AgentMore,
}


/// Points along a quadratic curve (for bubble tails).
fn quad(a: (f32, f32), c: (f32, f32), b: (f32, f32), n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)
        })
        .collect()
}

impl Brain {
    pub fn bar_open(&self) -> bool {
        self.bar.is_some()
    }

    pub(super) fn open_bar(&mut self, now: f64) {
        if self.bar.is_none() {
            self.bar = Some(Bar { text: String::new(), reply: None, hist: None, opened: now, last: now, sel: None, hits: Default::default(), sel_y: std::cell::Cell::new(-1.0), last_draw: std::cell::Cell::new(now), layout: Default::default() });
            self.belt = None;
            if self.mode == Mode::Idle && !self.busy() {
                self.set_mode(Mode::Curious, 2.0);
            }
        }
    }

    /// The chat shortcut toggles the window.
    pub(super) fn toggle_bar(&mut self, now: f64) {
        if self.bar.is_some() {
            self.bar = None;
        } else {
            self.open_bar(now);
        }
    }

    pub fn bar_close(&mut self) {
        self.bar = None;
    }

    /// Close a forgotten chat after a quiet while (never mid-task).
    pub(super) fn step_bar(&mut self, now: f64) {
        if let Some(b) = &self.bar {
            if now - b.last > 120.0 && !self.agent_busy() && self.powers.confirm.is_none() {
                self.bar = None;
            }
        }
    }

    fn bar_items(&self) -> Vec<BarItem> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let p = &self.powers;
        if bar.text.starts_with('/') {
            // typing a command: the list becomes the matching commands
            let m = Brain::slash_matches(&bar.text);
            if m.is_empty() {
                return vec![BarItem::Hint("no such command · /help lists them".into())];
            }
            // best match on top, right under what you're typing
            return m.into_iter().take(8).enumerate().map(|(row, i)| BarItem::Slash(row, i)).collect();
        }
        let mut v: Vec<BarItem> = Vec::new();
        let mut prev: Option<f64> = None;
        for m in &p.chat {
            // a time stamp at the start and after a quiet gap, like Messages
            if prev.map(|t| m.at - t > 15.0 * 60.0).unwrap_or(true) {
                v.push(BarItem::Time(self.clock(m.at)));
            }
            prev = Some(m.at);
            v.push(BarItem::Msg { poko: m.poko, text: crate::art::bubble_safe(&m.text), note: m.note, at: m.at });
        }
        if let Some((_, what)) = &p.confirm {
            v.push(BarItem::Confirm(format!("can i {what}?"), p.confirm_at));
        } else if self.agent_busy() && !p.testing {
            let live = crate::agent::persona::clean(&p.live);
            v.push(BarItem::Typing(crate::art::bubble_safe(if live.is_empty() { &p.status } else { &live })));
        }
        if v.is_empty() {
            if bar.text.is_empty() {
                v.push(BarItem::Header("Try".into()));
                for (i, (label, _)) in super::powers::PRESETS.iter().enumerate() {
                    v.push(BarItem::Suggest(i, label.to_string()));
                }
                v.push(BarItem::Hint("/ for commands  ·  ↑↓ pick  ·  esc close".into()));
            } else {
                v.push(BarItem::Hint(self.preview(&bar.text)));
            }
        }
        v
    }

    /// What the layout depends on.
    fn bar_sig(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let p = &self.powers;
        if let Some(bar) = &self.bar {
            bar.text.hash(&mut h);
        }
        p.chat.len().hash(&mut h);
        if let Some(m) = p.chat.back() {
            (m.text.len(), m.at.to_bits(), m.note, m.poko).hash(&mut h);
        }
        p.confirm.as_ref().map(|c| c.0).hash(&mut h);
        (self.agent_busy(), p.testing, p.live.len(), &p.status).hash(&mut h);
        self.local(self.now).0.hash(&mut h);
        h.finish()
    }

    /// (height, items with their heights) of what fits, newest at the bottom.
    fn bar_layout(&self) -> Layout {
        let sig = self.bar_sig();
        if let Some(bar) = &self.bar {
            if let Some((s, l)) = bar.layout.borrow().as_ref() {
                if *s == sig {
                    return l.clone();
                }
            }
        }
        let l = self.bar_layout_fresh();
        if let Some(bar) = &self.bar {
            *bar.layout.borrow_mut() = Some((sig, l.clone()));
        }
        l
    }

    fn bar_layout_fresh(&self) -> Layout {
        let probe = Ui::new(1, 1, 1.0);
        let mut out = Vec::new();
        let mut total = 0.0;
        let room = BAR_MAX_H - BAR_H as f32 - 20.0;
        for it in self.bar_items().into_iter().rev() {
            let (h, lines) = match &it {
                BarItem::Msg { text, note: true, .. } => {
                    let l = super::panel::wrap_px(&probe, text, 11.0, BAR_W as f32 - 80.0);
                    (l.len() as f32 * 15.0 + 4.0, l)
                }
                BarItem::Msg { text, .. } | BarItem::Typing(text) | BarItem::Confirm(text, _) => {
                    let l = if text.is_empty() { Vec::new() } else { super::panel::wrap_px(&probe, text, 14.0, BUBBLE_TEXT_W) };
                    let extra = match it {
                        BarItem::Confirm(..) => 40.0,
                        BarItem::Typing(_) => 18.0,
                        _ => 0.0,
                    };
                    (l.len().max(if matches!(it, BarItem::Typing(_)) { 0 } else { 1 }) as f32 * 19.0 + 18.0 + extra, l)
                }
                BarItem::Suggest(..) | BarItem::Hint(_) | BarItem::Slash(..) => (34.0, Vec::new()),
                BarItem::Time(_) | BarItem::Header(_) => (16.0, Vec::new()),
            };
            if total + h + 6.0 > room {
                break;
            }
            total += h + 6.0;
            out.push((it, h, lines));
        }
        out.reverse();
        (if out.is_empty() { 0.0 } else { total + 14.0 }, std::rc::Rc::new(out))
    }

    /// The window size (logical) for what's showing right now.
    pub fn bar_size(&self) -> (usize, usize) {
        let (h, _) = self.bar_layout();
        (BAR_W, BAR_H + h.ceil() as usize)
    }

    /// Focus went to another app: close like Spotlight does (the chat and her
    /// reply stay in the history; a pending ✔/✖ keeps it open).
    pub fn bar_blur(&mut self, _now: f64) {
        if self.bar.is_some() && self.powers.confirm.is_none() {
            self.bar = None;
        }
    }

    pub fn bar_key(&mut self, k: Key, now: f64) {
        let suggestions = super::powers::PRESETS.len();
        let quiet = self.powers.chat.is_empty() && !self.agent_busy();
        let Some(bar) = &mut self.bar else { return };
        bar.last = now;
        let showing_suggestions = quiet && bar.text.is_empty();
        let slash_rows = if bar.text.starts_with('/') { Brain::slash_matches(&bar.text).len().min(8) } else { 0 };
        match k {
            Key::Tab => {
                if slash_rows > 0 {
                    if let Some(t) = Brain::slash_complete(&bar.text, bar.sel) {
                        bar.text = t;
                        bar.sel = None;
                    }
                }
            }
            Key::Up | Key::Down if slash_rows > 0 => {
                // the list is drawn newest-at-bottom: row 0 is the top match
                let n = slash_rows;
                bar.sel = Some(match (bar.sel, matches!(k, Key::Up)) {
                    (None, true) => n - 1,
                    (None, false) => (1).min(n - 1),
                    (Some(i), true) => (i + n - 1) % n,
                    (Some(i), false) => (i + 1) % n,
                });
            }
            Key::Enter if slash_rows > 0 && !bar.text.trim().contains(' ') => {
                // run the highlighted command (or complete it if it needs an argument)
                let m = Brain::slash_matches(&bar.text);
                let typed = bar.text.trim().trim_start_matches('/').to_lowercase();
                let exact = m.iter().position(|&i| super::slash::SLASH[i].0 == typed);
                let row = bar.sel.or(exact).unwrap_or(0);
                if let Some(&i) = m.get(row) {
                    self.slash_pick(i, now);
                }
            }
            Key::Char(c) => {
                if bar.text.chars().count() < 2000 {
                    bar.text.push(c);
                }
                bar.reply = None;
                bar.sel = None;
            }
            Key::Back => {
                bar.text.pop();
            }
            Key::ClearLine => bar.text.clear(),
            Key::DeleteWord => {
                let t = bar.text.trim_end().to_string();
                let cut = t.rfind(' ').map(|i| i + 1).unwrap_or(0);
                bar.text.truncate(cut);
            }
            Key::Paste(s) => {
                // text only: an image or file on the clipboard pastes nothing
                let s = if s.is_empty() { crate::utils::clipboard_text().unwrap_or_default() } else { s };
                let s = if crate::utils::looks_like_text(&s) { s } else { String::new() };
                let Some(bar) = &mut self.bar else { return };
                let s: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()).take(2000).collect();
                bar.text.push_str(&s);
            }
            Key::Esc => {
                if self.powers.confirm.is_some() {
                    self.agent_confirm(false);
                } else if !bar.text.is_empty() {
                    bar.text.clear();
                } else {
                    self.bar = None;
                }
            }
            Key::Left | Key::Right => {}
            Key::Up | Key::Down if showing_suggestions => {
                let n = suggestions;
                bar.sel = Some(match (bar.sel, matches!(k, Key::Up)) {
                    (None, true) => n - 1,
                    (None, false) => 0,
                    (Some(i), true) => (i + n - 1) % n,
                    (Some(i), false) => (i + 1) % n,
                });
            }
            Key::Up | Key::Down => {
                if self.cmd_hist.is_empty() {
                    return;
                }
                let n = self.cmd_hist.len();
                let i = match (bar.hist, matches!(k, Key::Up)) {
                    (None, true) => n - 1,
                    (Some(i), true) => i.saturating_sub(1),
                    (Some(i), false) if i + 1 < n => i + 1,
                    _ => {
                        bar.hist = None;
                        bar.text.clear();
                        return;
                    }
                };
                bar.hist = Some(i);
                bar.text = self.cmd_hist[i].clone();
            }
            Key::Enter => {
                let text = bar.text.trim().to_string();
                if text.is_empty() {
                    if self.powers.confirm.is_some() {
                        self.agent_confirm(true);
                    } else if let (Some(i), true) = (bar.sel, showing_suggestions) {
                        bar.sel = None;
                        self.ask_preset(i, now);
                    } else if !self.agent_busy() {
                        self.bar = None;
                    }
                    return;
                }
                bar.text.clear();
                bar.hist = None;
                if self.cmd_hist.last() != Some(&text) {
                    self.cmd_hist.push(text.clone());
                    if self.cmd_hist.len() > 30 {
                        self.cmd_hist.remove(0);
                    }
                }
                self.chat_command(&text, now);
            }
        }
    }

    /// Something typed into the chat: pet commands run locally (and show up in
    /// the chat too), everything else goes to her agent brain.
    pub(super) fn chat_command(&mut self, text: &str, now: f64) {
        if text.trim_start().starts_with('/') && self.slash(text, now) {
            return;
        }
        let before = self.powers.chat.len();
        self.bubble = None;
        self.command(text, now);
        if self.powers.chat.len() == before {
            // handled by the pet herself
            self.chat_push(false, text, false);
            let said = self.bubble.as_ref().map(|b| crate::art::sentence_case(&b.0).replace('\n', " ")).unwrap_or_else(|| "*does it* 🐾".into());
            self.chat_push(true, &said, false);
        }
    }

    pub fn bar_click(&mut self, x: f32, y: f32, now: f64) {
        let Some(bar) = &mut self.bar else { return };
        bar.last = now;
        let hit = bar.hits.borrow().iter().rev().find(|(r, _)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3).map(|h| h.1);
        match hit {
            Some(BarHit::Allow) => self.agent_confirm(true),
            Some(BarHit::Deny) => self.agent_confirm(false),
            Some(BarHit::Suggest(i)) => self.ask_preset(i, now),
            Some(BarHit::Slash(i)) => self.slash_pick(i, now),
            Some(BarHit::Send) => self.bar_key(Key::Enter, now),
            Some(BarHit::Stop) => self.agent_stop(),
            None => {}
        }
    }

    /// "Today 14:05" / "Yesterday 09:12" / "3 Dec 18:40" for a chat time stamp.
    fn clock(&self, t: f64) -> String {
        let (days, m, d, h) = self.local(t);
        let mins = ((t as i64 + self.tz_offset).rem_euclid(3600)) / 60;
        let today = self.local(self.now).0;
        let mon = ["", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize];
        let day = if days == today { "Today".to_string() } else if days == today - 1 { "Yesterday".to_string() } else { format!("{d} {mon}") };
        format!("{day} {h:02}:{mins:02}")
    }

    /// A slash command chosen from the list: run it, or fill it in when it
    /// needs something after it (`/remind `).
    fn slash_pick(&mut self, i: usize, now: f64) {
        let (name, args, _) = super::slash::SLASH[i];
        let Some(bar) = &mut self.bar else { return };
        bar.sel = None;
        if args.starts_with('<') {
            bar.text = format!("/{name} ");
            return;
        }
        bar.text.clear();
        self.cmd_hist.push(format!("/{name}"));
        self.chat_command(&format!("/{name}"), now);
    }

    /// Something in the chat is moving (draw it at full frame rate).
    pub fn bar_animating(&self, now: f64) -> bool {
        let Some(bar) = &self.bar else { return false };
        let fresh = |t: f64| now - t < 0.4;
        fresh(bar.opened)
            || self.agent_busy()
            || self.powers.chat.back().map(|m| fresh(m.at)).unwrap_or(false)
            || (self.powers.confirm.is_some() && fresh(self.powers.confirm_at))
            || bar.sel.map(|_| (bar.sel_y.get() - self.sel_target()).abs() > 0.5).unwrap_or(false)
    }

    fn sel_target(&self) -> f32 {
        let Some(bar) = &self.bar else { return 0.0 };
        let (h, items) = self.bar_layout();
        let mut y = BAR_H as f32 + h - 10.0;
        let mut out = 0.0;
        for (it, ih, _) in items.iter().rev() {
            y -= ih;
            match it {
                BarItem::Suggest(i, _) | BarItem::Slash(i, _) if bar.sel == Some(*i) => out = y,
                _ => {}
            }
            y -= 6.0;
        }
        out
    }

    /// Her face for the chat, from what she's doing.
    fn chat_face(&self, now: f64) -> crate::pfp::Face {
        use crate::pfp::Face;
        let p = &self.powers;
        if p.confirm.is_some() {
            Face::Surprised
        } else if self.agent_busy() {
            if p.live.trim().is_empty() { Face::Thinking } else { Face::Talking }
        } else if p.chat.back().map(|m| m.poko && now - m.at < 10.0).unwrap_or(false) {
            p.mood
        } else if matches!(self.mode, Mode::Purr | Mode::SlowBlink | Mode::Knead) {
            // being petted / showing love
            Face::Love
        } else if self.mode == Mode::Sleep || self.mode == Mode::Doze {
            Face::Sleepy
        } else {
            Face::Neutral
        }
    }

    /// Draw the chat window: input on top, iMessage-style bubbles below.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn bar_render(&self, ui: &mut Ui, now: f64) {
        let h = ui.h as f32 / ui.s;
        self.bar_render_h(ui, now, h);
    }

    /// Draw into the top `h` (logical) of `ui`: the window below is clipped away.
    pub fn bar_render_h(&self, ui: &mut Ui, now: f64, h: f32) {
        let Some(bar) = &self.bar else { return };
        let dt = (now - bar.last_draw.get()).clamp(0.0, 0.1) as f32;
        bar.last_draw.set(now);
        let mut hits = bar.hits.borrow_mut();
        hits.clear();
        let w = ui.w as f32 / ui.s;
        let h = h.min(ui.h as f32 / ui.s);
        const BG: u32 = 0xfbfbfd;
        const BLUE: u32 = 0x0a84ff;
        const GREY: u32 = 0xe9e9eb;
        let ease = |t: f64| -> f32 {
            let t = t.clamp(0.0, 1.0) as f32;
            1.0 - (1.0 - t).powi(3)
        };
        let pose = self.pose();
        let (wear, pack) = (pose.wear, pose.pack);
        ui.alpha = 1.0;
        let rows = ((h * ui.s).ceil() as usize).min(ui.h);
        let uw = ui.w;
        ui.px[..rows * uw].fill(0x000000);
        ui.rrect(0.0, 0.0, w, h, 18.0, 0xc9c9cf);
        ui.rrect(1.0, 1.0, w - 2.0, h - 2.0, 17.0, BG);
        // input row (fades in as the window opens)
        let open = ease((now - bar.opened) / 0.18);
        ui.alpha = open;
        let face = crate::pfp::poko(self.chat_face(now), (40.0 * ui.s) as usize, wear, pack);
        ui.image(&face.px, face.size, 13.0, 12.0 - (1.0 - open) * 6.0);
        let size = 20.0;
        // caret: solid while typing, soft blink when idle
        let idle = now - bar.last > 0.6;
        let blink = !idle || ((now - bar.last) * 1.6) as i64 % 2 == 0;
        if bar.text.is_empty() {
            let ph = if self.powers.confirm.is_some() { "↵ allow  ·  esc deny" } else if self.agent_busy() { "she's on it…" } else { "Ask Poko anything, or ask her to do it" };
            ui.text_mid(ph, 69.0, 12.0, 40.0, size, Weight::Regular, 0xa1a1a6);
            if blink {
                ui.rrect(65.0, 21.0, 2.0, 22.0, 1.0, BLUE);
            }
        } else {
            let mut shown = crate::art::bubble_safe(&bar.text);
            while ui.text_w(&shown, size, Weight::Regular) > w - 130.0 && !shown.is_empty() {
                shown.remove(0);
            }
            ui.text_mid(&shown, 66.0, 12.0, 40.0, size, Weight::Regular, 0x1d1d1f);
            if blink {
                let cw = ui.text_w(&shown, size, Weight::Regular);
                ui.rrect(67.0 + cw, 21.0, 2.0, 22.0, 1.0, BLUE);
            }
        }
        // right side: send (typed), stop (working) or a "/" hint (empty)
        let (rx, ry) = (w - 34.0, 32.0);
        if self.agent_busy() && bar.text.is_empty() {
            ui.circle(rx, ry, 14.0, 0xe9e9eb);
            ui.rrect(rx - 5.0, ry - 5.0, 10.0, 10.0, 2.5, 0x1d1d1f);
            hits.push(((rx - 16.0, ry - 16.0, 32.0, 32.0), BarHit::Stop));
        } else if !bar.text.trim().is_empty() && !bar.text.starts_with('/') {
            let pop = ease((now - bar.last) / 0.12).max(0.6);
            ui.circle(rx, ry, 14.0 * pop, BLUE);
            icon(ui, "send", rx, ry, 9.0 * pop, 0xffffff);
            hits.push(((rx - 16.0, ry - 16.0, 32.0, 32.0), BarHit::Send));
        } else if bar.text.is_empty() {
            ui.rrect(rx - 11.0, ry - 11.0, 22.0, 22.0, 6.0, 0xeeeef0);
            ui.text_mid("/", rx - 3.0, ry - 11.0, 22.0, 13.0, Weight::Semibold, 0x8e8e93);
        }
        ui.alpha = 1.0;
        let (list_h, items) = self.bar_layout();
        if list_h <= 0.0 || h <= BAR_H as f32 + 2.0 {
            return;
        }
        ui.rrect(16.0, BAR_H as f32 - 1.0, w - 32.0, 1.0, 0.0, 0xe5e5ea);
        // suggestion highlight glides toward the selected row
        let target = self.sel_target();
        if bar.sel.is_some() {
            let cur = bar.sel_y.get();
            let next = if cur < 0.0 { target } else { cur + (target - cur) * (1.0 - (-dt * 22.0).exp()) };
            bar.sel_y.set(next);
        }
        // bottom-anchored list (older items scroll up behind the input row)
        let mut y = h - 10.0;
        let n = items.len();
        for (idx, (it, ih, lines)) in items.iter().enumerate().rev() {
            y -= ih;
            if y < BAR_H as f32 + 2.0 {
                break;
            }
            // new arrivals slide up and fade in
            let born = match it {
                BarItem::Msg { at, .. } => *at,
                BarItem::Confirm(_, at) => *at,
                _ => bar.opened,
            };
            let e = ease((now - born) / 0.28);
            ui.alpha = e;
            let yy = y + (1.0 - e) * 14.0;
            // her face sits under the last bubble of each run of her messages
            let next_is_hers = items.get(idx + 1).map(|(n, _, _)| matches!(n, BarItem::Msg { poko: true, note: false, .. } | BarItem::Typing(_) | BarItem::Confirm(..))).unwrap_or(false);
            match it {
                BarItem::Msg { note: true, .. } => {
                    for (i, l) in lines.iter().enumerate() {
                        let tw = ui.text_w(l, 11.0, Weight::Regular);
                        ui.text(l, (w - tw) / 2.0, yy + 1.0 + i as f32 * 15.0, 11.0, Weight::Regular, 0x8e8e93);
                    }
                }
                BarItem::Msg { .. } | BarItem::Typing(_) | BarItem::Confirm(..) => {
                    let poko = !matches!(it, BarItem::Msg { poko: false, .. });
                    let tw = lines.iter().map(|l| ui.text_w(l, 14.0, Weight::Regular)).fold(0.0, f32::max);
                    let bw = match it {
                        BarItem::Confirm(..) => tw.max(190.0) + 26.0,
                        BarItem::Typing(_) => tw.max(34.0) + 26.0,
                        _ => tw + 26.0,
                    };
                    let slide = if poko { -(1.0 - e) * 10.0 } else { (1.0 - e) * 10.0 };
                    let (bx, bg, fg) = if poko { (46.0 + slide, GREY, 0x1d1d1f) } else { (w - 18.0 - bw + slide, BLUE, 0xffffff) };
                    if poko && !next_is_hers {
                        let pf = crate::pfp::poko(if matches!(it, BarItem::Typing(_)) { self.chat_face(now) } else { crate::pfp::Face::Neutral }, (26.0 * ui.s) as usize, wear, pack);
                        ui.image(&pf.px, pf.size, 14.0, yy + ih - 26.0);
                    }
                    ui.rrect(bx, yy, bw, *ih, 18.0, bg);
                    // the little tail at the bottom corner (only on the last bubble of a run)
                    let tail = if poko { !next_is_hers } else { !matches!(items.get(idx + 1).map(|x| &x.0), Some(BarItem::Msg { poko: false, note: false, .. })) };
                    if tail {
                        // the Messages tail: a curved hook out of the bottom corner
                        let (ex, dir) = if poko { (bx, -1.0) } else { (bx + bw, 1.0) };
                        let b = yy + ih;
                        let mut pts = quad((ex - dir * 8.0, b - 16.0), (ex - dir * 1.0, b - 3.0), (ex + dir * 6.0, b + 0.5), 8);
                        pts.extend(quad((ex + dir * 6.0, b + 0.5), (ex - dir * 4.0, b + 0.5), (ex - dir * 14.0, b - 3.0), 8));
                        ui.poly(&pts, bg);
                    }
                    for (i, l) in lines.iter().enumerate() {
                        ui.text(l, bx + 13.0, yy + 9.0 + i as f32 * 19.0, 14.0, Weight::Regular, fg);
                    }
                    if let BarItem::Typing(_) = it {
                        // three dots bouncing in a wave
                        let dy = yy + ih - 17.0;
                        for i in 0..3 {
                            let ph = (now * 7.0 - i as f64 * 0.9).sin().max(0.0) as f32;
                            let c = if ph > 0.5 { 0x8e8e93 } else { 0xb4b4b9 };
                            ui.circle(bx + 18.0 + i as f32 * 10.0, dy - ph * 3.5, 3.6, c);
                        }
                    }
                    if let BarItem::Confirm(..) = it {
                        let by = yy + ih - 36.0;
                        let pulse = 1.0 + 0.04 * ((now * 4.0).sin() as f32).max(0.0);
                        ui.rrect(bx + 12.0, by, 96.0 * pulse, 26.0, 13.0, 0x34c759);
                        ui.text_mid("Allow  ↵", bx + 26.0, by, 26.0, 12.5, Weight::Semibold, 0xffffff);
                        hits.push(((bx + 12.0, by, 96.0, 26.0), BarHit::Allow));
                        ui.rrect(bx + 116.0, by, 84.0, 26.0, 13.0, 0xd1d1d6);
                        ui.rrect(bx + 117.0, by + 1.0, 82.0, 24.0, 12.0, 0xffffff);
                        ui.text_mid("Deny  esc", bx + 130.0, by, 26.0, 12.5, Weight::Semibold, 0x1d1d1f);
                        hits.push(((bx + 116.0, by, 84.0, 26.0), BarHit::Deny));
                    }
                }
                BarItem::Suggest(i, label) => {
                    let sel = bar.sel == Some(*i);
                    // rows cascade in one after another when the window opens
                    let e = ease((now - bar.opened - (n - 1 - idx) as f64 * 0.025) / 0.22);
                    ui.alpha = e;
                    let yy = y + (1.0 - e) * 8.0;
                    if sel && (bar.sel_y.get() - target).abs() < 0.5 {
                        ui.rrect(10.0, yy, w - 20.0, 32.0, 8.0, BLUE);
                    } else if sel {
                        ui.alpha = 1.0;
                        ui.rrect(10.0, bar.sel_y.get(), w - 20.0, 32.0, 8.0, BLUE);
                        ui.alpha = e;
                    }
                    let on = sel && (bar.sel_y.get() - yy).abs() < 12.0;
                    let ic = ["eye", "bolt", "chip", "box", "clock", "doc", "leaf"].get(*i).copied().unwrap_or("spark");
                    ui.rrect(20.0, yy + 5.0, 22.0, 22.0, 6.0, if on { 0xffffff } else { 0xffecd9 });
                    icon(ui, ic, 31.0, yy + 16.0, 7.0, if on { BLUE } else { 0xe2843a });
                    ui.text_mid(label, 52.0, yy, 32.0, 14.0, Weight::Regular, if on { 0xffffff } else { 0x1d1d1f });
                    hits.push(((10.0, y, w - 20.0, 32.0), BarHit::Suggest(*i)));
                }
                BarItem::Hint(t) if t.starts_with('/') => {
                    let tw = ui.text_w(t, 11.5, Weight::Regular);
                    ui.text_mid(t, (w - tw) / 2.0, yy, 32.0, 11.5, Weight::Regular, 0xa1a1a6);
                }
                BarItem::Hint(t) => {
                    ui.text_mid(&format!("↵  {t}"), 24.0, yy, 32.0, 13.5, Weight::Regular, 0x86868b);
                }
                BarItem::Time(t) => {
                    let tw = ui.text_w(t, 11.0, Weight::Medium);
                    ui.text_mid(t, (w - tw) / 2.0, yy, 16.0, 11.0, Weight::Medium, 0xa1a1a6);
                }
                BarItem::Header(t) => {
                    ui.text_mid(t, 22.0, yy, 16.0, 11.0, Weight::Semibold, 0x8e8e93);
                }
                BarItem::Slash(row, i) => {
                    let (name, args, desc) = super::slash::SLASH[*i];
                    let on = bar.sel.unwrap_or(0) == *row;
                    if on {
                        ui.rrect(10.0, yy, w - 20.0, 32.0, 8.0, if bar.sel.is_some() { BLUE } else { 0xe8f1ff });
                    }
                    let hot = on && bar.sel.is_some();
                    let (fg, sec) = if hot { (0xffffff, 0xdce9ff) } else { (0x1d1d1f, 0x86868b) };
                    ui.rrect(20.0, yy + 7.0, 18.0, 18.0, 5.0, if hot { 0x3d9bff } else { 0xeeeef0 });
                    ui.text_mid("/", 26.0, yy, 32.0, 12.0, Weight::Semibold, if hot { 0xffffff } else { BLUE });
                    let nm = format!("/{name}");
                    ui.text_mid(&nm, 48.0, yy, 32.0, 14.0, Weight::Semibold, fg);
                    let nw = ui.text_w(&nm, 14.0, Weight::Semibold);
                    if !args.is_empty() {
                        ui.text_mid(args, 54.0 + nw, yy, 32.0, 12.5, Weight::Regular, sec);
                    }
                    let dw = ui.text_w(desc, 12.5, Weight::Regular);
                    ui.text_mid(desc, w - 24.0 - dw, yy, 32.0, 12.5, Weight::Regular, sec);
                    hits.push(((10.0, y, w - 20.0, 32.0), BarHit::Slash(*i)));
                }
            }
            ui.alpha = 1.0;
            y -= 6.0;
        }
    }

    /// What she thinks you mean, while you type.
    fn preview(&self, t: &str) -> String {
        let t = t.to_lowercase();
        let has = |w: &str| t.contains(w);
        if has("remind") {
            "She'll remind you (try “in 10 min” or “at 15:30”)".into()
        } else if has("remember") || t.starts_with("note") {
            "She'll remember that for you".into()
        } else if has("follow") {
            "She'll follow your cursor until you say “stay”".into()
        } else if t.split_whitespace().count() <= 2 && (has("come") || has("here")) {
            "She'll come to your cursor".into()
        } else if self.resolved_brain().is_some() {
            format!("Ask Poko ({})", self.brain_label())
        } else {
            "Press ↵ and she'll do her best".into()
        }
    }

    // ------------------------------------------------------------ commands

    /// Understand a plain-English request.
    pub fn command(&mut self, raw: &str, now: f64) {
        let t = raw.trim().to_lowercase();
        let t = t.trim_start_matches("poko").trim_start_matches([',', ' ', '!']).trim_end_matches(['.', '!', '?']).trim().to_string();
        let has = |w: &str| t.split(|c: char| !c.is_alphanumeric() && c != '\'').any(|x| x == w);
        let any = |ws: &[&str]| ws.iter().any(|w| has(w));
        let starts = |p: &str| t.starts_with(p);
        let s = self.scale;
        let (lo, hi) = self.x_range();
        let floor = self.floor();
        self.belt = None;
        if self.mode == Mode::Sleep && !any(&["sleep", "nap"]) {
            self.set_mode(Mode::Idle, 0.0);
        }

        // --- her agent brain: answers, stop, undo
        if self.powers.confirm.is_some() {
            if any(&["yes", "yep", "yeah", "ok", "okay", "sure", "go", "do"]) && t.split_whitespace().count() <= 3 {
                self.agent_confirm(true);
                return;
            }
            if any(&["no", "nope", "nah", "don't", "dont", "cancel", "stop"]) {
                self.agent_confirm(false);
                return;
            }
        }
        if self.agent_busy() && (any(&["stop", "cancel", "abort", "halt"]) && t.split_whitespace().count() <= 3) {
            self.agent_stop();
            return;
        }
        // "stop" / "enough" ends a game (when her agent isn't the one working)
        if self.playing() && !self.agent_busy() && t.split_whitespace().count() <= 4 && any(&["stop", "enough", "quit", "over", "done", "halt"]) {
            self.stop_games(now);
            return;
        }
        if t == "undo" || t == "undo that" || t == "undo it" || starts("undo the last") {
            self.agent_undo();
            return;
        }
        if t == "new chat" || starts("forget our chat") || starts("start over") || t == "reset" {
            self.agent_reset();
            return;
        }
        if t == "more" && !self.powers.bursts.is_empty() {
            self.agent_more();
            return;
        }
        if let Some(q) = strip_any(&t, &["ask "]) {
            let q = raw_tail(raw, q);
            self.ask(&q, now);
            return;
        }
        // sentences (not pet commands) go to her agent brain when one is hooked up;
        // the precise memory/reminder phrasings below still work offline
        let words = t.split_whitespace().count();
        let pet_phrase = ["remind me", "remember", "note ", "forget", "timer", "set a timer", "go to", "go left", "go right", "come here", "follow me", "wear ", "be a ", "be chill", "be hyper"]
            .iter()
            .any(|p| t.starts_with(p));
        if words >= 6 && !pet_phrase && self.powers.ai.resolved().is_some() {
            self.ask(raw.trim(), now);
            return;
        }

        // --- memory
        if let Some(rest) = strip_any(&t, &["remind me to ", "remind me ", "reminder "]) {
            let rest = raw_tail(raw, rest);
            match parse_when(&rest, now, self.tz_offset) {
                Some((due, what)) => {
                    let what = if what.is_empty() { "the thing!".to_string() } else { what };
                    self.st.reminders.push((due, what.clone()));
                    self.st.save_memory();
                    let mins = ((due - now) / 60.0).round() as i64;
                    let when = if mins < 60 { format!("IN {mins} MIN") } else { format!("AT {}", hhmm(due, self.tz_offset)) };
                    self.say(&format!("OK! {when}\nI'LL REMIND YOU ♥"), 3.5);
                    self.set_mode(Mode::Happy, 1.5);
                    self.sound(Snd::Chirp);
                }
                None => self.say("WHEN THO?\n(\"IN 10 MIN\")", 3.5),
            }
            return;
        }
        if starts("what do you remember") || starts("what did i") || t == "notes" || starts("show notes") || starts("list notes") || starts("my notes") {
            if self.st.notes.is_empty() {
                self.say("NOTHING YET!\nSAY \"REMEMBER ...\"", 3.5);
            } else {
                let n = self.st.notes.len();
                let mut lines: Vec<String> = self.st.notes.iter().rev().take(3).map(|(_, x)| short(x, 26)).collect();
                lines.reverse();
                self.say(&format!("I REMEMBER ({n}):\n{}", lines.join("\n")), 8.0);
                self.queue.push_back(("ALL OF IT IS IN\nMY PANEL ♥".into(), 3.0));
            }
            self.set_mode(Mode::Curious, 2.0);
            return;
        }
        if let Some(rest) = strip_any(&t, &["forget everything", "forget all"]) {
            let _ = rest;
            self.st.notes.clear();
            self.st.save_memory();
            self.say("*BONK* MEMORY\nWIPED ★", 3.0);
            self.set_mode(Mode::HeadShake, 1.5);
            return;
        }
        if let Some(rest) = strip_any(&t, &["forget "]) {
            let before = self.st.notes.len();
            self.st.notes.retain(|(_, n)| !n.to_lowercase().contains(rest.trim()));
            let gone = before - self.st.notes.len();
            self.st.save_memory();
            self.say(&if gone > 0 { format!("FORGOT {gone}\nTHING(S) ★") } else { "I DON'T REMEMBER\nTHAT ANYWAY".into() }, 3.0);
            return;
        }
        if let Some(rest) = strip_any(&t, &["remember that ", "remember ", "note that ", "note ", "write down ", "save "]) {
            let rest = raw_tail(raw, rest);
            if rest.trim().is_empty() {
                self.say("REMEMBER WHAT?", 2.5);
                return;
            }
            self.remember(rest.trim(), now);
            return;
        }
        if let Some(rest) = strip_any(&t, &["where is ", "where are ", "where's ", "what is ", "what's ", "what was "]) {
            // search notes first
            let words: Vec<&str> = rest.split_whitespace().filter(|w| w.len() > 2 && !["the", "my", "our"].contains(w)).collect();
            let hit = self.st.notes.iter().rev().find(|(_, n)| {
                let n = n.to_lowercase();
                !words.is_empty() && words.iter().all(|w| n.contains(w))
            });
            if let Some((_, n)) = hit {
                self.say(&format!("YOU TOLD ME:\n{}", wrap(n, 24, 4)), 7.0);
                self.set_mode(Mode::Happy, 1.5);
                return;
            }
            if rest.contains("time") {
                self.say(&format!("IT'S {} ★", hhmm(now, self.tz_offset)), 3.0);
                return;
            }
        }
        if starts("timer") || starts("set a timer") || starts("set timer") {
            if let Some((due, _)) = parse_when(&t.replace("set a timer", "").replace("set timer", "").replace("timer", "in"), now, self.tz_offset) {
                self.st.reminders.push((due, "TIMER DONE! ★".into()));
                self.st.save_memory();
                self.say(&format!("TIMER SET ★\n{} MIN", ((due - now) / 60.0).round()), 3.0);
                return;
            }
        }

        // --- where to go
        if any(&["stay", "sit", "stop", "freeze", "wait", "halt"]) && !has("sitting") {
            self.follow = false;
            self.nav = None;
            self.stay_until = now + 20.0 * 60.0;
            if self.busy() {
                self.end_fun();
            }
            self.stance = Body::Sit;
            self.set_mode(Mode::Idle, 0.0);
            self.say_one(&["OK, I'LL STAY\nRIGHT HERE ♥", "*SITS*\nGOOD GIRL?"], 2.5);
            if self.air.is_none() && self.plat == 0 {
                self.st.home = Some(self.win);
            }
            return;
        }
        if has("follow") {
            self.follow = true;
            self.stay_until = 0.0;
            self.say_one(&["RIGHT BEHIND\nYOU ♥", "FOLLOWING!\n(SAY \"STAY\")"], 2.5);
            self.sound(Snd::Chirp);
            return;
        }
        if any(&["come", "here", "c'mere", "kitty", "pspsps", "puppy"]) || starts("psps") {
            self.follow = false;
            self.stay_until = 0.0;
            self.come_to_pointer();
            return;
        }
        let side = if any(&["left", "west"]) {
            Some(lo + (hi - lo) / 10)
        } else if any(&["right", "east"]) {
            Some(hi - (hi - lo) / 10)
        } else if any(&["center", "centre", "middle"]) {
            Some((lo + hi) / 2)
        } else if has("corner") || starts("go home") || t == "home" {
            Some(self.corner.0 + CAT_CX * s)
        } else {
            None
        };
        if let Some(x) = side {
            self.follow = false;
            self.stay_until = now + 10.0 * 60.0;
            // an errand ends the game outright (else a loose ball pulls her back)
            if self.playing() {
                self.stop_games(now);
            } else if self.busy() {
                self.end_fun();
            }
            let p = if any(&["up", "top", "window"]) { self.plats.iter().min_by_key(|p| p.y).copied().unwrap_or(floor) } else { floor };
            self.go_to(x, p, 3);
            self.say_one(&["ON MY WAY!", "OKIE! ★", "*TROTS OVER*"], 2.0);
            return;
        }
        if any(&["up", "climb", "window", "top", "high"]) && !any(&["wake", "give", "shut"]) {
            if let Some(p) = self.plats.iter().min_by_key(|p| p.y).copied() {
                self.stay_until = now + 10.0 * 60.0;
                self.go_to((p.x0 + p.x1) / 2, p, 4);
                self.say("UP I GO! ★", 2.0);
            } else {
                self.say("NO WINDOWS TO\nCLIMB ON :(", 3.0);
            }
            return;
        }
        if any(&["down", "floor", "ground"]) && !any(&["calm", "slow"]) {
            let (fx, _) = self.feet();
            self.go_to(fx, floor, 3);
            self.say("COMING DOWN!", 2.0);
            return;
        }
        if any(&["roam", "explore", "wander", "adventure", "go"]) {
            self.stay_until = 0.0;
            self.follow = false;
            self.explore();
            return;
        }

        // --- activity level
        if starts("activity") || starts("be ") || any(&["calm", "chill", "hyper", "playful", "lazy", "energetic"]) {
            let lvl = if any(&["chill", "calm", "lazy", "quiet", "relax"]) {
                Some(0)
            } else if any(&["hyper", "crazy", "energetic", "wild", "max"]) {
                Some(3)
            } else if any(&["playful", "fun", "active"]) {
                Some(2)
            } else if any(&["normal", "default"]) {
                Some(1)
            } else {
                None
            };
            if let Some(l) = lvl {
                self.act(Act::SetActivity(l), now);
                return;
            }
        }

        // --- games & care
        let a = if any(&["laser", "dot", "pointer"]) {
            Some(Act::Laser)
        } else if any(&["ball", "fetch", "throw"]) {
            Some(Act::Ball)
        } else if any(&["feather"]) {
            Some(Act::Feather)
        } else if any(&["fish", "fishing"]) {
            Some(Act::Fish)
        } else if any(&["hide", "seek"]) {
            Some(Act::Hide)
        } else if any(&["box"]) {
            Some(Act::Box)
        } else if any(&["yarn"]) {
            Some(Act::Yarn)
        } else if any(&["catnip"]) {
            Some(Act::Catnip)
        } else if any(&["treat", "snack", "cookie"]) {
            Some(Act::Treat)
        } else if any(&["feed", "food", "eat", "hungry", "dinner", "breakfast", "lunch"]) {
            Some(Act::Feed)
        } else if any(&["tuna"]) {
            Some(Act::Tuna)
        } else if any(&["water", "drink", "thirsty"]) {
            Some(Act::Water)
        } else if any(&["brush", "groom"]) {
            Some(Act::Brush)
        } else if any(&["bath", "wash"]) {
            Some(Act::Bath)
        } else if starts("high five") || has("highfive") {
            Some(Act::HighFive)
        } else if any(&["focus", "pomodoro", "work"]) && !any(&["stop", "end"]) {
            Some(Act::Focus)
        } else if any(&["focus", "pomodoro"]) {
            Some(Act::StopFocus)
        } else if has("break") && any(&["end", "stop", "over"]) {
            Some(Act::EndBreak)
        } else if has("break") || has("rest") {
            Some(Act::Break)
        } else if has("snooze") || has("later") {
            Some(Act::Snooze)
        } else if any(&["breathe", "breathing", "breath"]) {
            Some(Act::Breathe)
        } else if any(&["stretch", "exercise"]) {
            Some(Act::Routine)
        } else if any(&["transform", "dog", "cat", "puppy", "doggo", "kitty"]) && !has("fact") {
            Some(Act::SetSpecies(if any(&["dog", "puppy", "doggo"]) { true } else if any(&["cat", "kitty"]) { false } else { !self.is_dog() }))
        } else if any(&["settings", "panel", "options", "preferences"]) {
            Some(Act::Panel)
        } else if any(&["quiet", "shh", "shush", "silence", "mute"]) {
            Some(Act::Quiet)
        } else if any(&["clean", "decode", "prettify", "pretty", "minify", "transmute", "convert"]) {
            Some(Act::Alchemy)
        } else if any(&["ocr", "read"]) && has("screen") {
            Some(Act::Ocr)
        } else if any(&["tile", "arrange"]) {
            Some(Act::Tile)
        } else if any(&["noise", "rain", "purr"]) && !has("stop") {
            Some(Act::PurrNoise)
        } else if any(&["joke", "funny"]) {
            self.joke();
            return;
        } else if has("fact") {
            if self.is_dog() {
                self.say_one(DOG_FACTS, 5.0)
            } else {
                self.say_one(FACTS, 5.0)
            }
            return;
        } else if any(&["bye", "goodbye", "quit", "exit"]) {
            Some(Act::Quit)
        } else {
            None
        };
        if let Some(a) = a {
            self.act(a, now);
            return;
        }

        // --- outfits
        if any(&["wear", "put", "outfit", "dress", "hat", "naked", "undress"]) {
            if any(&["off", "naked", "nothing", "undress", "remove"]) {
                self.act(Act::WearSet(Wear::None), now);
                return;
            }
            for w in Wear::ALL {
                if t.contains(&w.name().to_lowercase()) || t.contains(w.key()) {
                    self.act(Act::WearSet(w), now);
                    return;
                }
            }
            self.act(Act::NextOutfit, now);
            return;
        }

        // --- moves
        let m = if any(&["sleep", "nap", "bed", "night"]) {
            Some((Mode::Sleep, 45.0, "ZZZ... ♥"))
        } else if any(&["dance", "party", "music"]) {
            Some((Mode::Dance, 6.0, "♪ ♪ ♪"))
        } else if any(&["spin", "tail", "twirl"]) {
            Some((Mode::Spin, 3.0, "WHEEE!"))
        } else if any(&["roll", "belly", "over"]) {
            Some((Mode::BellyUp, 6.0, "*ROLLS OVER*"))
        } else if any(&["jump", "hop"]) {
            Some((Mode::Hop, 2.0, "HOP! ★"))
        } else if any(&["speak", "meow", "bark", "talk", "sing"]) {
            Some((Mode::Meow, 2.0, if self.is_dog() { "WOOF!" } else { "MEOW!" }))
        } else if any(&["wave", "hello", "hi", "hey", "morning", "yo"]) {
            Some((Mode::Wave, 2.5, "HI HUMAN! ♥"))
        } else if any(&["love", "cute", "good", "best", "pretty", "beautiful", "adorable", "thanks", "thank"]) {
            self.st.joy = (self.st.joy + 6.0).min(100.0);
            self.gain(1.0);
            Some((Mode::SlowBlink, 3.0, "♥ ♥ ♥"))
        } else if any(&["bad", "naughty", "no", "stupid", "dumb"]) {
            Some((Mode::Sad, 3.0, "...SORRY :("))
        } else if any(&["zoom", "zoomies", "run"]) {
            self.say("ZOOMIES!!!", 2.0);
            self.fun = Fun::Zoomies { until: now + 6.0, dir: -1 };
            self.set_mode(Mode::Idle, 0.0);
            return;
        } else if any(&["wake", "awake", "up"]) {
            Some((Mode::Stretch, 3.0, "*BIG STRETCH*"))
        } else if any(&["blink"]) {
            Some((Mode::SlowBlink, 3.0, "*SLOW BLINK* ♥"))
        } else if any(&["how", "status", "stats", "feeling", "mood"]) {
            self.act(Act::Stats, now);
            return;
        } else {
            None
        };
        if let Some((m, d, line)) = m {
            if self.busy() {
                self.end_fun();
            }
            self.nav = None;
            self.set_mode(m, d);
            self.say(line, 2.5);
            match m {
                Mode::Meow | Mode::Wave => self.sound(Snd::Meow),
                Mode::Sad => self.sound(Snd::Sad),
                Mode::Spin | Mode::Hop => self.sound(Snd::Boing),
                Mode::SlowBlink => self.sound(Snd::Purr),
                _ => {}
            }
            return;
        }
        // not a pet command: her agent brain takes it, if one is hooked up
        if self.powers.ai.resolved().is_some() {
            self.ask(raw.trim(), now);
            return;
        }
        self.set_mode(Mode::Curious, 2.5);
        self.say_one(&["MRRP? I DON'T\nGET IT :3", "?? *HEAD TILT*", "HUH? TRY\n\"COME HERE\""], 3.0);
        self.sound(Snd::Mew);
    }

    pub(super) fn remember(&mut self, what: &str, now: f64) {
        let what: String = what.chars().take(500).collect();
        if self.st.notes.iter().any(|(_, n)| n == &what) {
            self.say("I ALREADY KNOW\nTHAT ONE ★", 2.5);
            return;
        }
        self.st.notes.push((now, what));
        if self.st.notes.len() > 200 {
            self.st.notes.remove(0);
        }
        self.st.save_memory();
        self.say_one(&["GOT IT! I'LL\nREMEMBER ♥", "NOTED ★\n*FILES IT AWAY*", "SAVED IN MY\nLITTLE BRAIN ♥"], 3.0);
        self.set_mode(Mode::Happy, 1.5);
        self.sound(Snd::Chirp);
        self.gain(1.0);
    }

    /// Fire reminders that are due (once a second is plenty).
    pub(super) fn step_reminders(&mut self, now: f64) {
        if self.st.reminders.iter().all(|r| r.0 > now) {
            return;
        }
        let (due, keep): (Vec<(f64, String)>, Vec<(f64, String)>) = std::mem::take(&mut self.st.reminders).into_iter().partition(|r| r.0 <= now);
        self.st.reminders = keep;
        self.st.save_memory();
        for (_, what) in due {
            let late = what.ends_with('★');
            let line = if late { what.clone() } else { format!("REMINDER! ★\n{}", wrap(&what, 22, 3)) };
            self.queue.push_front((line, 10.0));
            self.bubble = None;
            self.fx.push(Fx::Notify(format!("⏰ {what}")));
            self.sound(Snd::Chime);
            if self.busy() {
                self.end_fun();
            }
            self.nav = None;
            self.set_mode(Mode::Attention, 4.0);
        }
    }

    // ------------------------------------------------------------ clipboard

    /// You copied something. Keep it (RAM only) and maybe offer a hand.
    pub fn on_clip(&mut self, text: String, now: f64) {
        let text = if text.len() > 20_000 { return } else { text };
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if trimmed == self.last_set_clip.trim() {
            self.last_set_clip.clear();
            return;
        }
        self.clip_hist.retain(|c| c != &trimmed);
        self.clip_hist.push_front(trimmed.clone());
        self.clip_hist.truncate(25);
        self.copies += 1;
        if !self.st.clip_helper || self.quiet() || self.focus_until.is_some() || self.hidden_until > 0.0 || now - self.last_clip_react < 6.0 {
            return;
        }
        let Some(a) = crate::utils::transmute(&trimmed, self.tz_offset) else {
            // nothing to fix: sometimes she just sniffs it
            if self.interruptible() && self.rng.chance(0.15) {
                self.last_clip_react = now;
                self.set_mode(Mode::Sniff, 1.5);
                if trimmed.starts_with("http") && !trimmed.contains(char::is_whitespace) {
                    self.say("SAVE THIS LINK\nFOR LATER?", 5.0);
                    self.bubble_act = Some((BubbleAct::Note(trimmed), self.t + self.secs(5.0) as u64));
                }
            }
            return;
        };
        self.last_clip_react = now;
        let (line, act) = match a.kind {
            "CLEAN URL" => ("THAT LINK HAS\nTRACKERS! EW", Some(BubbleAct::Copy(a.output.clone(), "CLEAN LINK\nCOPIED ✓"))),
            "JSON PRETTY" => ("MESSY JSON!", Some(BubbleAct::Copy(a.output.clone(), "PRETTY JSON\nCOPIED ✓"))),
            "JSON MINIFY" => ("BIG JSON!", Some(BubbleAct::Copy(a.output.clone(), "MINIFIED\nCOPIED ✓"))),
            "JWT" => ("A JWT! WANT\nTO PEEK INSIDE?", Some(BubbleAct::Copy(a.output.clone(), "DECODED JWT\nCOPIED ✓"))),
            "BASE64" => ("SECRET CODE!\n(BASE64)", Some(BubbleAct::Copy(a.output.clone(), "DECODED\nCOPIED ✓"))),
            "EPOCH" | "ISO TIME" => ("THAT'S A TIME!", None),
            "CRON" => ("A CRON! ★", None),
            "COLOR" => ("OOH A COLOR!\nLOOK AT ME ★", None),
            _ => return,
        };
        self.nav = None;
        if self.interruptible() || self.mode == Mode::Sleep {
            self.set_mode(Mode::Sniff, 1.2);
        }
        self.sound(Snd::Mew);
        match act {
            Some(act) => {
                self.say(line, 10.0);
                self.bubble_act = Some((act, self.t + self.secs(10.0) as u64));
            }
            None => {
                let preview = wrap(&a.output, 24, 3);
                self.say(&format!("{line}\n{preview}"), 6.0);
                if let Some(c) = a.color {
                    art::set_custom(Some(c));
                    self.swatch_until = now + 12.0;
                }
            }
        }
    }

    /// The bubble's button label, if she's offering something.
    pub(super) fn bubble_button(&self) -> Option<&'static str> {
        let (a, until) = self.bubble_act.as_ref()?;
        if self.t >= *until {
            return None;
        }
        Some(match a {
            BubbleAct::Copy(_, d) if d.starts_with("CLEAN") => "Clean it",
            BubbleAct::Copy(_, d) if d.starts_with("PRETTY") => "Prettify",
            BubbleAct::Copy(_, d) if d.starts_with("MINI") => "Minify",
            BubbleAct::Copy(..) => "Decode",
            BubbleAct::Note(_) => "Remember it ♥",
            BubbleAct::AgentOk(_) => "✓ Do it",
            BubbleAct::AgentMore => "More ›",
        })
    }

    pub(super) fn bubble_click(&mut self, now: f64) {
        let Some((a, _)) = self.bubble_act.take() else { return };
        match a {
            BubbleAct::Copy(out, done) => {
                self.last_set_clip = out.clone();
                self.fx.push(Fx::Copy(out));
                self.say(done, 2.5);
                self.set_mode(Mode::Happy, 1.5);
                self.sound(Snd::Tada);
                self.gain(1.0);
            }
            BubbleAct::Note(n) => self.remember(&n, now),
            BubbleAct::AgentOk(id) => {
                // only the question that's still waiting (not a stale bubble)
                if self.powers.confirm.as_ref().map(|c| c.0) == Some(id) {
                    self.agent_confirm(true);
                }
            }
            BubbleAct::AgentMore => self.agent_more(),
        }
    }

    /// Copy one of the clipboard-history items back (from the panel).
    pub(super) fn clip_restore(&mut self, i: usize) {
        if let Some(c) = self.clip_hist.get(i).cloned() {
            self.last_set_clip = c.clone();
            self.fx.push(Fx::Copy(c));
            self.say("COPIED AGAIN ✓", 2.0);
        }
    }

    /// Ctrl+Alt+R: remember whatever is on the clipboard.
    pub(super) fn remember_clip(&mut self, now: f64) {
        match self.clip_hist.front().cloned() {
            Some(c) => self.remember(&c, now),
            None => self.say("COPY SOMETHING\nFIRST ★", 2.5),
        }
    }

    // ------------------------------------------------------------ browsing

    /// The focused window's title changed (every few seconds).
    pub fn on_title(&mut self, title: &str, now: f64) {
        if title == self.title {
            return;
        }
        let low = title.to_lowercase();
        let feed = ["youtube", "reddit", "twitter", " / x", "instagram", "tiktok", "facebook", "netflix", "twitch"];
        let was_feed = feed.iter().any(|f| self.title.to_lowercase().contains(f));
        let is_feed = feed.iter().any(|f| low.contains(f));
        if is_feed && !was_feed {
            self.feed_since = now;
        } else if !is_feed {
            self.feed_since = 0.0;
        }
        self.title = title.to_string();
        if !self.interruptible() || self.quiet() || self.focus_until.is_some() || now - self.last_title_react < 300.0 {
            return;
        }
        if (low.contains("netflix") || low.contains("youtube") || low.contains("prime video")) && self.rng.chance(0.25) {
            self.last_title_react = now;
            self.say_one(&["OOH WHAT ARE\nWE WATCHING?", "*WATCHES WITH\nYOU* ♥", "MOVIE NIGHT? ★"], 4.0);
            self.stance = Body::Loaf;
            self.set_mode(Mode::Look, 4.0);
        } else if (low.contains("stack overflow") || low.contains("stackoverflow")) && self.rng.chance(0.3) {
            self.last_title_react = now;
            self.say_one(&["STUCK? EXPLAIN\nIT TO ME ★", "I BELIEVE\nIN YOU ♥"], 4.0);
            self.set_mode(Mode::Curious, 2.0);
        } else if low.contains("amazon") && self.rng.chance(0.2) {
            self.last_title_react = now;
            self.say("ARE WE BUYING\nME A BOX? ♥", 4.0);
            self.set_mode(Mode::Happy, 1.5);
        }
    }

    pub(super) fn step_browsing(&mut self, now: f64) {
        if self.feed_since > 0.0 && now - self.feed_since > 25.0 * 60.0 && self.interruptible() && !self.quiet() {
            self.feed_since = now;
            self.say_one(&["THAT'S A LOT\nOF SCROLLING..", "DOOMSCROLL\nCHECK ★ BREAK?", "EYES NEED A\nREST FROM\nTHE FEED ♥"], 5.0);
            self.set_mode(Mode::Attention, 3.0);
            self.sound(Snd::Mew);
        }
    }
}

fn strip_any<'a>(t: &'a str, ps: &[&str]) -> Option<&'a str> {
    ps.iter().find_map(|p| t.strip_prefix(p))
}

/// The same tail of the original (non-lowercased) text.
fn raw_tail(raw: &str, lower_tail: &str) -> String {
    let raw = raw.trim().trim_end_matches(['.', '!']);
    let n = lower_tail.chars().count();
    let total = raw.chars().count();
    raw.chars().skip(total.saturating_sub(n)).collect()
}

fn hhmm(t: f64, tz: i64) -> String {
    let l = (t as i64 + tz).rem_euclid(86400);
    format!("{:02}:{:02}", l / 3600, (l % 3600) / 60)
}

/// "stretch in 20 min" / "call mom at 15:30" / "in 2 hours to eat" -> (due, what).
pub fn parse_when(s: &str, now: f64, tz: i64) -> Option<(f64, String)> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let lw: Vec<String> = words.iter().map(|w| w.to_lowercase().trim_matches([',', '.']).to_string()).collect();
    for i in 0..lw.len() {
        if lw[i] == "in" || lw[i] == "after" {
            // in N unit / in a minute / in half an hour
            let (n, unit_at) = match lw.get(i + 1).map(|s| s.as_str()) {
                Some("a") | Some("an") | Some("one") => (1.0, i + 2),
                Some("half") => (0.5, i + 3),
                Some(x) => {
                    let num: String = x.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                    let unit_inline: String = x.chars().skip_while(|c| c.is_ascii_digit() || *c == '.').collect();
                    match num.parse::<f64>() {
                        Ok(v) if !unit_inline.is_empty() => {
                            let secs = unit_secs(&unit_inline)?;
                            let what = join_except(&words, i, i + 2);
                            return Some((now + v * secs, what));
                        }
                        Ok(v) => (v, i + 2),
                        Err(_) => continue,
                    }
                }
                None => continue,
            };
            let unit = lw.get(unit_at).map(|s| s.as_str()).unwrap_or("min");
            let Some(secs) = unit_secs(unit) else { continue };
            let what = join_except(&words, i, unit_at + 1);
            return Some((now + n * secs, what));
        }
        if lw[i] == "at" {
            let x = lw.get(i + 1)?;
            let pm = x.ends_with("pm") || lw.get(i + 2).map(|s| s == "pm").unwrap_or(false);
            let am = x.ends_with("am") || lw.get(i + 2).map(|s| s == "am").unwrap_or(false);
            let core = x.trim_end_matches("pm").trim_end_matches("am");
            let (h, m) = match core.split_once(':') {
                Some((h, m)) => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
                None => (core.parse::<i64>().ok()?, 0),
            };
            let h = if pm && h < 12 { h + 12 } else if am && h == 12 { 0 } else { h };
            if !(0..24).contains(&h) || !(0..60).contains(&m) {
                return None;
            }
            let local = now as i64 + tz;
            let day0 = local - local.rem_euclid(86400);
            let mut due = day0 + h * 3600 + m * 60 - tz;
            if (due as f64) <= now {
                due += 86400;
            }
            let end = if lw.get(i + 2).map(|s| s == "pm" || s == "am").unwrap_or(false) { i + 3 } else { i + 2 };
            return Some((due as f64, join_except(&words, i, end)));
        }
    }
    None
}

fn unit_secs(u: &str) -> Option<f64> {
    let u = u.trim_matches([',', '.']);
    Some(match u {
        "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        _ => return None,
    })
}

fn join_except(words: &[&str], a: usize, b: usize) -> String {
    let v: Vec<&str> = words.iter().enumerate().filter(|(i, _)| *i < a || *i >= b).map(|(_, w)| *w).collect();
    v.join(" ").trim_start_matches("to ").trim().trim_end_matches(['.', ',']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_parsing() {
        let now = 1_000_000.0;
        let (d, w) = parse_when("stretch in 20 min", now, 0).unwrap();
        assert_eq!(d, now + 1200.0);
        assert_eq!(w, "stretch");
        let (d, w) = parse_when("in 2 hours to drink water", now, 0).unwrap();
        assert_eq!(d, now + 7200.0);
        assert_eq!(w, "drink water");
        let (d, _) = parse_when("call mom in 5m", now, 0).unwrap();
        assert_eq!(d, now + 300.0);
        let (d, w) = parse_when("call mom at 15:30", 0.0, 0).unwrap();
        assert_eq!(d, 15.0 * 3600.0 + 1800.0);
        assert_eq!(w, "call mom");
        assert!(parse_when("whenever", now, 0).is_none());
    }
}

#[cfg(test)]
mod preview {
    use super::*;
    /// `POKO_CHAT_PNG=/tmp/chat cargo test --release chat_preview` writes
    /// /tmp/chat-{empty,slash,talk}.png for a visual check.
    #[test]
    fn chat_preview() {
        let Some(base) = std::env::var_os("POKO_CHAT_PNG") else { return };
        let base = base.to_string_lossy().to_string();
        let mut b = Brain::for_preview();
        let now = b.now + 5.0;
        let shoot = |b: &Brain, name: &str| {
            let (w, h) = b.bar_size();
            let mut ui = Ui::new(w, h, 2.0);
            b.bar_render(&mut ui, now);
            let mut rgba = Vec::with_capacity(ui.px.len() * 4);
            for &v in &ui.px {
                rgba.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
            }
            std::fs::write(format!("{base}-{name}.png"), crate::art::png(ui.w, ui.h, &rgba)).unwrap();
        };
        b.open_bar(now - 5.0);
        shoot(&b, "empty");
        b.bar.as_mut().unwrap().text = "/".into();
        shoot(&b, "slash");
        b.bar.as_mut().unwrap().text = "/re".into();
        b.bar.as_mut().unwrap().sel = Some(1);
        shoot(&b, "slash2");
        b.bar.as_mut().unwrap().text.clear();
        b.bar.as_mut().unwrap().sel = None;
        let at = now - 4.0;
        for (poko, t) in [(false, "who are you?"), (true, "*stretches* i'm poko. ur little ginger cat, i live on ur screen and help with stuff, mrrp."), (false, "what you doing??"), (true, "just lounging on ur screen being sleepy. wanna gimme something to do?")] {
            b.powers.chat.push_back(super::powers::ChatMsg { poko, text: t.into(), note: false, at });
        }
        b.powers.chat.push_back(super::powers::ChatMsg { poko: true, text: "today: 1.2k in · 300 out · 2 reqs · <$0.01".into(), note: true, at });
        shoot(&b, "talk");
    }
}
