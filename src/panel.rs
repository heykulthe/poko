//! Poko's control panel: a polished, macOS-style settings window.
//! Child module of `brain`, so it can trigger Poko's actions directly.

use super::*;
use crate::text::Weight;
use crate::ui::{icon, Ui};

/// Logical size in points.
pub const PW: usize = 760;
pub const PH: usize = 520;

// macOS light palette
const SIDEBAR: u32 = 0xe9e9ee;
const SIDE_LINE: u32 = 0xd6d6db;
const BG: u32 = 0xf5f5f7;
const CARD: u32 = 0xffffff;
const BORDER: u32 = 0xe3e3e8;
const TEXT: u32 = 0x1d1d1f;
const SEC: u32 = 0x86868b;
const ACCENT: u32 = 0x007aff;
const GREEN: u32 = 0x34c759;
const RED: u32 = 0xff3b30;
const FILL: u32 = 0xe8e8ed;
const HOVER: u32 = 0xf2f2f7;

const CX: f32 = 228.0;
const CW: f32 = 504.0;

#[derive(Clone, Copy)]
pub enum Hit {
    Tab(usize),
    Do(Act),
}

pub struct PanelState {
    pub tab: usize,
    pub hover: (f32, f32),
    /// rows scrolled in long lists (clipboard, memory)
    pub scroll: usize,
    pub(super) hits: Vec<((f32, f32, f32, f32), Hit)>,
    /// what you're typing in the chat
    pub draft: String,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState { tab: 0, hover: (-1.0, -1.0), scroll: 0, hits: Vec::new(), draft: String::new() }
    }
}

impl PanelState {
    /// Which hit-target (from the last render) is under a point: hover only
    /// needs a redraw when this changes.
    pub fn target_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.hits.iter().rposition(|(r, _)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3)
    }

    fn hit(&mut self, r: (f32, f32, f32, f32), h: Hit) -> bool {
        self.hits.push((r, h));
        let (x, y) = self.hover;
        x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
    }
}

pub const TAB_CHAT: usize = 0;
pub const TAB_CLIP: usize = 2;
pub const TAB_AI: usize = 7;

const TABS: [(&str, &str, u32); 10] = [
    ("Chat", "text", 0xff9500),
    ("Home", "home", 0x007aff),
    ("Clipboard", "doc", 0xaf52de),
    ("Memory", "spark", 0xffcc00),
    ("Wellness", "heart", 0xff2d55),
    ("Quick tools", "bolt", 0x5856d6),
    ("Appearance", "brush", 0x30b0c7),
    ("AI", "eye", 0x34c759),
    ("Settings", "gear", 0x8e8e93),
    ("Shortcuts", "text", 0x636366),
];

fn card(ui: &mut Ui, x: f32, y: f32, w: f32, h: f32) {
    ui.shadow(x, y, w, h, 12.0, 6.0, 0.05);
    ui.rrect(x, y, w, h, 12.0, CARD);
    ui.rstroke(x, y, w, h, 12.0, BORDER, 1.0);
}

fn button(ui: &mut Ui, st: &mut PanelState, label: &str, x: f32, y: f32, w: f32, primary: bool, act: Act) {
    let hov = st.hit((x, y, w, 28.0), Hit::Do(act));
    let (bg, fg) = if primary { (if hov { 0x0066d6 } else { ACCENT }, 0xffffff) } else { (if hov { 0xdcdce2 } else { FILL }, TEXT) };
    if primary {
        ui.shadow(x, y, w, 28.0, 8.0, 3.0, 0.12);
    }
    ui.rrect(x, y, w, 28.0, 8.0, bg);
    let tw = ui.text_w(label, 13.0, Weight::Medium);
    ui.text_mid(label, x + (w - tw) / 2.0, y, 28.0, 13.0, Weight::Medium, fg);
}

fn switch(ui: &mut Ui, st: &mut PanelState, x: f32, y: f32, on: bool, act: Act) {
    st.hit((x - 4.0, y - 4.0, 50.0, 32.0), Hit::Do(act));
    ui.rrect(x, y, 42.0, 24.0, 12.0, if on { GREEN } else { 0xe1e1e6 });
    let kx = if on { x + 30.0 } else { x + 12.0 };
    ui.shadow(kx - 10.0, y + 2.0, 20.0, 20.0, 10.0, 2.0, 0.18);
    ui.circle(kx, y + 12.0, 10.0, 0xffffff);
}

fn segmented(ui: &mut Ui, st: &mut PanelState, x: f32, y: f32, w: f32, items: &[(&str, Act)], sel: usize) {
    ui.rrect(x, y, w, 28.0, 8.0, FILL);
    let iw = w / items.len() as f32;
    for (i, (label, act)) in items.iter().enumerate() {
        let bx = x + i as f32 * iw;
        let hov = st.hit((bx, y, iw, 28.0), Hit::Do(*act));
        if i == sel {
            ui.shadow(bx + 2.0, y + 2.0, iw - 4.0, 24.0, 6.0, 2.0, 0.12);
            ui.rrect(bx + 2.0, y + 2.0, iw - 4.0, 24.0, 6.0, 0xffffff);
        } else if hov {
            ui.rrect(bx + 2.0, y + 2.0, iw - 4.0, 24.0, 6.0, 0xdedee4);
        }
        let tw = ui.text_w(label, 12.5, Weight::Medium);
        ui.text_mid(label, bx + (iw - tw) / 2.0, y, 28.0, 12.5, Weight::Medium, TEXT);
    }
}

fn bar(ui: &mut Ui, x: f32, y: f32, w: f32, v: f32, c: u32) {
    ui.rrect(x, y, w, 8.0, 4.0, FILL);
    let fw = (w * (v / 100.0).clamp(0.0, 1.0)).max(8.0);
    ui.rrect(x, y, fw, 8.0, 4.0, c);
}

/// A tile: icon circle + title + subtitle.
fn tile(ui: &mut Ui, st: &mut PanelState, x: f32, y: f32, w: f32, t: &(&str, String, &str, u32, Act)) {
    let (title, sub, ic, col, act) = t;
    let hov = st.hit((x, y, w, 56.0), Hit::Do(*act));
    ui.shadow(x, y, w, 56.0, 12.0, 5.0, if hov { 0.09 } else { 0.04 });
    ui.rrect(x, y, w, 56.0, 12.0, if hov { HOVER } else { CARD });
    ui.rstroke(x, y, w, 56.0, 12.0, BORDER, 1.0);
    ui.circle(x + 26.0, y + 28.0, 15.0, *col);
    icon(ui, ic, x + 26.0, y + 28.0, 9.0, 0xffffff);
    ui.text(title, x + 49.0, y + 11.0, 13.0, Weight::Semibold, TEXT);
    ui.text(sub, x + 49.0, y + 30.0, 11.0, Weight::Regular, SEC);
}

pub(super) fn titlecase(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut first = true;
    for c in lower.chars() {
        if first && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            first = false;
        } else {
            out.push(c);
        }
    }
    out
}

impl Brain {
    fn poko_preview(&self, ui: &mut Ui, cx: f32, ground: f32, d: f32, pose: Option<Pose>) {
        let d = (d * ui.s).round().max(1.0) as usize;
        let mut cv = Canvas::new(70, 64, d);
        let mut p = pose.unwrap_or_else(|| self.pose());
        p.dy = p.dy.clamp(-6, 0);
        if matches!(p.body, Body::Dangle | Body::Curl) {
            p.body = Body::Sit;
            p.eyes = Eyes::Open;
        }
        cat::draw(&mut cv, &p, 35, 61);
        let k = d as f32 / ui.s;
        ui.blit_canvas(&cv, cx - 35.0 * k, ground - 61.0 * k);
    }

    pub fn panel_render(&self, ui: &mut Ui, st: &mut PanelState, now: f64) {
        st.hits.clear();
        ui.fill(BG);
        // ---------------- sidebar
        ui.rrect(0.0, 0.0, 200.0, PH as f32, 0.0, SIDEBAR);
        ui.rrect(200.0, 0.0, 1.0, PH as f32, 0.0, SIDE_LINE);
        ui.shadow(16.0, 16.0, 56.0, 56.0, 14.0, 4.0, 0.08);
        ui.rrect(16.0, 16.0, 56.0, 56.0, 14.0, 0xffffff);
        let mut face = self.pose();
        face.body = Body::Sit;
        face.dy = 0;
        face.squash = 1.0;
        face.paws = Paws::Down;
        self.poko_preview(ui, 44.0, 78.0, 1.0, Some(face));
        ui.rrect(14.0, 72.0, 60.0, 12.0, 0.0, SIDEBAR);
        let lv = self.level();
        ui.text("Poko", 84.0, 22.0, 17.0, Weight::Semibold, TEXT);
        let kind = if self.is_dog() { "Corgi" } else { "Ginger cat" };
        ui.text(kind, 84.0, 44.0, 12.0, Weight::Regular, SEC);
        ui.text(&format!("Level {lv} · {}", titlecase(TITLES[(lv - 1) as usize])), 84.0, 60.0, 11.5, Weight::Medium, ACCENT);

        for (i, (name, ic, col)) in TABS.iter().enumerate() {
            let y = 100.0 + i as f32 * 34.0;
            let hov = st.hit((10.0, y, 180.0, 30.0), Hit::Tab(i));
            let sel = st.tab == i;
            if sel {
                ui.rrect(10.0, y, 180.0, 30.0, 7.0, ACCENT);
            } else if hov {
                ui.rrect(10.0, y, 180.0, 30.0, 7.0, 0xdcdce2);
            }
            ui.rrect(18.0, y + 4.0, 22.0, 22.0, 6.0, *col);
            icon(ui, ic, 29.0, y + 15.0, 7.0, 0xffffff);
            ui.text_mid(name, 50.0, y, 30.0, 13.5, Weight::Medium, if sel { 0xffffff } else { TEXT });
        }
        ui.hline(16.0, PH as f32 - 58.0, 168.0, SIDE_LINE);
        ui.text(&self.status_short(now), 18.0, PH as f32 - 46.0, 12.0, Weight::Medium, TEXT);
        ui.text(
            &format!("{} breaks · {} water today", self.st.breaks_today, self.st.waters_today),
            18.0,
            PH as f32 - 28.0,
            11.0,
            Weight::Regular,
            SEC,
        );

        // ---------------- content
        let brain = self.brain_label();
        let chat_sub = format!("Ask her anything, or ask her to do it. Brain: {brain}.");
        let (title, sub) = match st.tab {
            0 => ("Chat", chat_sub.as_str()),
            1 => ("Home", "Poko lives on her own. Hover over her to play."),
            2 => ("Clipboard", "What you copied lately. Kept in memory only, never saved."),
            3 => ("Memory", "Things you asked her to remember, and reminders."),
            4 => ("Wellness", "Little rituals so you don't burn out."),
            5 => ("Quick tools", "Small desk helpers. Her real powers are in Chat."),
            6 => ("Appearance", "Make Poko yours."),
            7 => ("AI", "The brain behind her powers."),
            8 => ("Settings", "Breaks, reminders and behaviour."),
            _ => ("Shortcuts", "Talk to her and play, without any menus."),
        };
        ui.text(title, CX, 22.0, 24.0, Weight::Semibold, TEXT);
        ui.text(sub, CX, 54.0, 13.0, Weight::Regular, SEC);
        match st.tab {
            0 => self.page_chat(ui, st),
            1 => self.page_home(ui, st, now),
            2 => self.page_clip(ui, st),
            3 => self.page_memory(ui, st, now),
            4 => self.page_well(ui, st),
            5 => self.page_tools(ui, st),
            6 => self.page_look(ui, st, now),
            7 => self.page_ai(ui, st),
            8 => self.page_settings(ui, st),
            _ => self.page_keys(ui),
        }
    }

    // ---------------------------------------------------------------- chat

    fn page_chat(&self, ui: &mut Ui, st: &mut PanelState) {
        const TOP: f32 = 80.0;
        let input_y = PH as f32 - 58.0;
        let chips_y = input_y - 34.0;
        let bottom = chips_y - 8.0;
        let maxw = 330.0;
        let p = &self.powers;
        // messages from the bottom up (newest last), plus what's happening now
        let mut items: Vec<(bool, String, bool)> = p.chat.iter().map(|m| (m.poko, crate::art::bubble_safe(&m.text), m.note)).collect();
        let mut confirm_at: Option<usize> = None;
        if let Some((_, what)) = &p.confirm {
            items.push((true, format!("can i {what}?"), false));
            confirm_at = Some(items.len() - 1);
        } else if self.agent_busy() {
            let live = crate::agent::persona::clean(&p.live);
            let t = if live.is_empty() { crate::art::bubble_safe(&p.status) } else { format!("{}  …", crate::art::bubble_safe(&live)) };
            items.push((true, if t.trim().is_empty() { "…".into() } else { t }, false));
        }
        if items.is_empty() {
            ui.text_mid("say hi to Poko", CX, 150.0, 30.0, 17.0, Weight::Semibold, TEXT);
            ui.text("She can look at your screen, find and read your files, fix errors,", CX, 190.0, 12.5, Weight::Regular, SEC);
            ui.text("tidy folders, research the web, run commands, hand coding work to", CX, 208.0, 12.5, Weight::Regular, SEC);
            ui.text("Claude Code, and remember things. Risky steps wait for your OK.", CX, 226.0, 12.5, Weight::Regular, SEC);
        }
        let n = items.len();
        let skip = st.scroll.min(n.saturating_sub(1));
        let mut y = bottom;
        for (idx, (poko, text, note)) in items.iter().enumerate().rev().skip(skip) {
            let size = if *note { 11.0 } else { 13.0 };
            let lines = wrap_px(ui, text, size, maxw);
            let lh = if *note { 15.0 } else { 18.0 };
            let extra = if confirm_at == Some(idx) { 34.0 } else { 0.0 };
            let h = lines.len() as f32 * lh + if *note { 6.0 } else { 16.0 } + extra;
            if y - h < TOP {
                break;
            }
            y -= h;
            if *note {
                for (i, l) in lines.iter().enumerate() {
                    let tw = ui.text_w(l, size, Weight::Regular);
                    ui.text(l, CX + (CW - tw) / 2.0, y + 2.0 + i as f32 * lh, size, Weight::Regular, SEC);
                }
                y -= 6.0;
                continue;
            }
            let w = lines.iter().map(|l| ui.text_w(l, size, Weight::Regular)).fold(0.0, f32::max).max(if extra > 0.0 { 170.0 } else { 0.0 }) + 24.0;
            let (bx, bg, fg) = if *poko { (CX + 30.0, 0xe9e9ee, TEXT) } else { (CX + CW - w, ACCENT, 0xffffff) };
            if *poko {
                ui.circle(CX + 11.0, y + h - 11.0, 11.0, 0xf7a55e);
                ui.circle(CX + 7.5, y + h - 13.0, 1.6, 0x1d1d1f);
                ui.circle(CX + 14.5, y + h - 13.0, 1.6, 0x1d1d1f);
            }
            ui.rrect(bx, y, w, h, 14.0, bg);
            for (i, l) in lines.iter().enumerate() {
                ui.text(l, bx + 12.0, y + 8.0 + i as f32 * lh, size, Weight::Regular, fg);
            }
            if extra > 0.0 {
                let by = y + h - 34.0;
                let yes = st.hit((bx + 12.0, by, 80.0, 24.0), Hit::Do(Act::AgentYes));
                ui.rrect(bx + 12.0, by, 80.0, 24.0, 12.0, if yes { 0x2fb350 } else { GREEN });
                ui.text_mid("✓ Do it", bx + 26.0, by, 24.0, 12.0, Weight::Semibold, 0xffffff);
                let no = st.hit((bx + 100.0, by, 70.0, 24.0), Hit::Do(Act::AgentNo));
                ui.rrect(bx + 100.0, by, 70.0, 24.0, 12.0, if no { 0xdcdce2 } else { 0xffffff });
                ui.text_mid("✗ No", bx + 118.0, by, 24.0, 12.0, Weight::Semibold, TEXT);
            }
            y -= 8.0;
        }
        if skip > 0 {
            ui.text(&format!("↓ {skip} newer"), CX + CW - 80.0, bottom - 2.0, 11.0, Weight::Medium, ACCENT);
        }
        // quick asks
        let mut x = CX;
        let chips: Vec<(String, Act)> = if self.agent_busy() {
            vec![("Stop".to_string(), Act::AgentStop)]
        } else {
            crate::brain::powers::PRESETS.iter().take(5).enumerate().map(|(i, (l, _))| (l.to_string(), Act::Ask(i as u8))).collect()
        };
        for (label, act) in chips {
            let w = ui.text_w(&label, 11.5, Weight::Medium) + 20.0;
            if x + w > CX + CW {
                break;
            }
            let hov = st.hit((x, chips_y, w, 24.0), Hit::Do(act));
            ui.rrect(x, chips_y, w, 24.0, 12.0, if hov { 0xdcdce2 } else { FILL });
            ui.text_mid(&label, x + 10.0, chips_y, 24.0, 11.5, Weight::Medium, TEXT);
            x += w + 6.0;
        }
        // the input box
        ui.rrect(CX, input_y, CW - 44.0, 38.0, 19.0, BORDER);
        ui.rrect(CX + 1.0, input_y + 1.0, CW - 46.0, 36.0, 18.0, CARD);
        let shown: String = {
            let d = crate::art::bubble_safe(&st.draft);
            let mut t = d.clone();
            while ui.text_w(&t, 13.0, Weight::Regular) > CW - 90.0 && !t.is_empty() {
                t.remove(0);
            }
            t
        };
        if st.draft.is_empty() {
            ui.text_mid("Message Poko…  (type here, Enter to send)", CX + 16.0, input_y, 38.0, 13.0, Weight::Regular, SEC);
        } else {
            ui.text_mid(&format!("{shown}|"), CX + 16.0, input_y, 38.0, 13.0, Weight::Regular, TEXT);
        }
        let send = st.hit((CX + CW - 38.0, input_y + 2.0, 34.0, 34.0), Hit::Do(Act::ChatSend));
        ui.circle(CX + CW - 21.0, input_y + 19.0, 17.0, if send { 0x0066d6 } else { ACCENT });
        ui.seg((CX + CW - 21.0, input_y + 26.0), (CX + CW - 21.0, input_y + 12.0), 2.2, 0xffffff);
        ui.seg((CX + CW - 26.5, input_y + 17.0), (CX + CW - 21.0, input_y + 11.5), 2.2, 0xffffff);
        ui.seg((CX + CW - 15.5, input_y + 17.0), (CX + CW - 21.0, input_y + 11.5), 2.2, 0xffffff);
    }

    // ---------------------------------------------------------------- AI settings

    fn page_ai(&self, ui: &mut Ui, st: &mut PanelState) {
        use crate::agent::config::Style;
        use crate::agent::llm::Effort;
        let ai = &self.powers.ai;
        card(ui, CX, 84.0, CW, 118.0);
        ui.text("Brain", CX + 16.0, 96.0, 13.0, Weight::Semibold, TEXT);
        let provs = crate::brain::powers::PROVIDERS;
        for (i, (label, v)) in provs.iter().enumerate() {
            let (col, row) = (i % 5, i / 5);
            let (x, y) = (CX + 16.0 + col as f32 * 95.0, 120.0 + row as f32 * 34.0);
            let sel = ai.provider == *v;
            let hov = st.hit((x, y, 89.0, 28.0), Hit::Do(Act::AiProvider(i as u8)));
            ui.rrect(x, y, 89.0, 28.0, 8.0, if sel { ACCENT } else if hov { 0xdcdce2 } else { FILL });
            let ready = self.provider_ready(v);
            ui.circle(x + 10.0, y + 14.0, 3.0, if ready { GREEN } else { 0xc7c7cc });
            ui.text_mid(label, x + 18.0, y, 28.0, 11.5, Weight::Medium, if sel { 0xffffff } else { TEXT });
        }
        ui.text(&format!("Now using: {}", self.brain_label()), CX + 16.0, 186.0 - 4.0, 11.5, Weight::Regular, SEC);

        card(ui, CX, 212.0, CW, 76.0);
        match self.key_slot() {
            Some(slot) => {
                let k = crate::agent::config::key(slot);
                ui.text(&format!("API key ({slot})"), CX + 16.0, 224.0, 13.0, Weight::Semibold, TEXT);
                let shown = k.as_deref().map(crate::agent::config::masked).unwrap_or_else(|| "not set. Copy your key, then press Paste".into());
                ui.text(&shown, CX + 16.0, 246.0, 12.0, Weight::Regular, SEC);
                button(ui, st, "Paste key", CX + CW - 196.0, 228.0, 96.0, true, Act::AiPasteKey);
                button(ui, st, "Remove", CX + CW - 92.0, 228.0, 76.0, false, Act::AiClearKey);
            }
            None => {
                let msg = match ai.resolved().as_deref() {
                    Some(p) if p.ends_with("-cli") => "Uses your own login for that tool. Nothing to paste.",
                    _ if ai.provider == "off" => "Her agent brain is off. Pet things still work.",
                    _ => "Nothing connected yet: pick Claude, GPT, Gemini or Bedrock and paste a key, or install the claude CLI.",
                };
                ui.text("Connection", CX + 16.0, 224.0, 13.0, Weight::Semibold, TEXT);
                ui.text(msg, CX + 16.0, 248.0, 12.0, Weight::Regular, SEC);
            }
        }

        card(ui, CX, 298.0, CW, 168.0);
        ui.text_mid("Voice", CX + 16.0, 306.0, 28.0, 13.0, Weight::Medium, TEXT);
        let style = match ai.style {
            Style::CaveCat => 0,
            Style::Chatty => 1,
            Style::Plain => 2,
        };
        segmented(ui, st, CX + 170.0, 306.0, 318.0, &[("Cave-cat", Act::AiStyle(0)), ("Chatty", Act::AiStyle(1)), ("Plain", Act::AiStyle(2))], style);
        ui.text_mid("Thinking", CX + 16.0, 342.0, 28.0, 13.0, Weight::Medium, TEXT);
        let eff = match ai.effort {
            Effort::Low => 0,
            Effort::Medium => 1,
            Effort::High => 2,
        };
        segmented(ui, st, CX + 170.0, 342.0, 318.0, &[("Quick", Act::AiEffort(0)), ("Balanced", Act::AiEffort(1)), ("Deep", Act::AiEffort(2))], eff);
        ui.text("Let her see my screen & clipboard without asking", CX + 16.0, 386.0, 12.5, Weight::Medium, TEXT);
        switch(ui, st, CX + CW - 62.0, 380.0, ai.screen_ok, Act::AiScreenOk);
        let (i, o) = self.powers.tokens;
        ui.text(&format!("This session: {} tokens in, {} out", i, o), CX + 16.0, 424.0, 11.5, Weight::Regular, SEC);
        button(ui, st, "Test", CX + CW - 216.0, 418.0, 70.0, false, Act::AiTest);
        button(ui, st, "More (ai.txt)…", CX + CW - 140.0, 418.0, 124.0, false, Act::AiOpenFile);
    }

    fn status_short(&self, now: f64) -> String {
        if self.attn_since.is_some() {
            "Break time!".into()
        } else if let Some(u) = self.break_until {
            let l = (u - now).max(0.0) as i64;
            format!("On break · {}:{:02}", l / 60, l % 60)
        } else if let Some(f) = self.focus_until {
            let l = (f - now).max(0.0) as i64;
            format!("Focusing · {}:{:02}", l / 60, l % 60)
        } else if self.quiet() {
            "Quiet hour · napping".into()
        } else {
            format!("Next break in {} min", ((self.next_break - now) / 60.0).ceil().max(0.0) as i64)
        }
    }

    fn page_home(&self, ui: &mut Ui, st: &mut PanelState, now: f64) {
        card(ui, CX, 84.0, CW, 160.0);
        let (label, big, progress) = if self.attn_since.is_some() {
            ("Poko wants a break", "Now".to_string(), 1.0)
        } else if let Some(u) = self.break_until {
            let l = (u - now).max(0.0) as i64;
            ("On a break", format!("{}:{:02}", l / 60, l % 60), 1.0 - (l as f64 / (self.cfg.break_length * 60.0)).clamp(0.0, 1.0))
        } else if let Some(f) = self.focus_until {
            let l = (f - now).max(0.0) as i64;
            ("Focus session", format!("{}:{:02}", l / 60, l % 60), 1.0 - l as f64 / 1500.0)
        } else {
            let left = ((self.next_break - now) / 60.0).ceil().max(0.0);
            let total = ((self.next_break - self.work_start) / 60.0).max(1.0);
            ("Next break in", format!("{left:.0} min"), 1.0 - left / total)
        };
        ui.text(label, CX + 20.0, 102.0, 12.5, Weight::Medium, SEC);
        ui.text(&big, CX + 20.0, 120.0, 34.0, Weight::Semibold, TEXT);
        bar(ui, CX + 20.0, 170.0, 290.0, (progress * 100.0) as f32, ACCENT);
        ui.text(&format!("Working for {} min", self.worked_min(now).max(0)), CX + 20.0, 184.0, 11.5, Weight::Regular, SEC);
        if self.attn_since.is_some() {
            button(ui, st, "Start break", CX + 20.0, 204.0, 120.0, true, Act::Break);
            button(ui, st, "Snooze 10 min", CX + 148.0, 204.0, 120.0, false, Act::Snooze);
        } else if self.break_until.is_some() {
            button(ui, st, "End break", CX + 20.0, 204.0, 120.0, false, Act::EndBreak);
        } else if self.focus_until.is_some() {
            button(ui, st, "Stop focus", CX + 20.0, 204.0, 120.0, false, Act::StopFocus);
        } else {
            button(ui, st, "Take a break", CX + 20.0, 204.0, 120.0, true, Act::Break);
            button(ui, st, "Focus 25 min", CX + 148.0, 204.0, 120.0, false, Act::Focus);
        }
        ui.circle(CX + 420.0, 164.0, 64.0, 0xfff4e8);
        self.poko_preview(ui, CX + 420.0, 234.0, 2.0, None);

        card(ui, CX, 258.0, CW, 136.0);
        ui.text("How Poko feels", CX + 20.0, 272.0, 13.5, Weight::Semibold, TEXT);
        let s = &self.st;
        let lv = self.level();
        let lo = LEVELS[(lv - 1) as usize];
        let hi = LEVELS.get(lv as usize).copied().unwrap_or(lo + 1000.0);
        let bond = ((s.xp - lo) / (hi - lo) * 100.0).clamp(0.0, 100.0);
        let rows = [("Food", s.hunger, GREEN), ("Happiness", s.joy, 0xff2d55), ("Energy", s.energy, 0xff9500), ("Bond", bond, 0xaf52de)];
        for (i, (n, v, c)) in rows.iter().enumerate() {
            let y = 298.0 + i as f32 * 22.0;
            ui.text(n, CX + 20.0, y, 12.5, Weight::Regular, TEXT);
            bar(ui, CX + 110.0, y + 4.0, 320.0, *v, *c);
            ui.text(&format!("{:.0}%", v), CX + 444.0, y, 12.0, Weight::Medium, SEC);
        }

        card(ui, CX, 408.0, CW, 100.0);
        ui.text_mid("Activity", CX + 20.0, 408.0, 48.0, 13.5, Weight::Semibold, TEXT);
        segmented(
            ui,
            st,
            CX + 164.0,
            418.0,
            320.0,
            &[("Chill", Act::SetActivity(0)), ("Normal", Act::SetActivity(1)), ("Playful", Act::SetActivity(2)), ("Hyper", Act::SetActivity(3))],
            self.st.activity.min(3) as usize,
        );
        ui.hline(CX + 20.0, 456.0, CW - 40.0, BORDER);
        ui.text_mid("Explores the screen", CX + 20.0, 456.0, 52.0, 12.5, Weight::Medium, TEXT);
        switch(ui, st, CX + 182.0, 470.0, self.st.roam, Act::ToggleRoam);
        ui.text_mid("Clipboard helper", CX + 262.0, 456.0, 52.0, 12.5, Weight::Medium, TEXT);
        switch(ui, st, CX + CW - 62.0, 470.0, self.st.clip_helper, Act::ToggleHelper);
    }

    fn page_clip(&self, ui: &mut Ui, st: &mut PanelState) {
        let n = self.clip_hist.len();
        if n == 0 {
            card(ui, CX, 84.0, CW, 120.0);
            ui.text("Nothing copied yet", CX + 20.0, 104.0, 15.0, Weight::Semibold, TEXT);
            ui.text("Copy some text anywhere and it shows up here.", CX + 20.0, 130.0, 12.5, Weight::Regular, SEC);
            ui.text("Links with trackers, JSON, timestamps, JWTs and colours get a helping paw.", CX + 20.0, 150.0, 12.5, Weight::Regular, SEC);
            ui.text("Passwords from password managers are skipped.", CX + 20.0, 170.0, 12.5, Weight::Regular, SEC);
            return;
        }
        let rows = 7usize;
        let start = st.scroll.min(n.saturating_sub(rows));
        card(ui, CX, 84.0, CW, rows.min(n) as f32 * 52.0);
        for (k, c) in self.clip_hist.iter().enumerate().skip(start).take(rows) {
            let y = 84.0 + (k - start) as f32 * 52.0;
            let one: String = c.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut line: String = one.chars().take(62).collect();
            if one.chars().count() > 62 {
                line.push('…');
            }
            let kind = if c.starts_with("http") { "Link" } else if c.contains('\n') { "Text · several lines" } else { "Text" };
            ui.text(&line, CX + 20.0, y + 9.0, 13.0, Weight::Medium, TEXT);
            ui.text(&format!("{kind} · {} chars", c.chars().count()), CX + 20.0, y + 28.0, 11.0, Weight::Regular, SEC);
            button(ui, st, "Copy", CX + CW - 86.0, y + 12.0, 66.0, k == 0, Act::ClipCopy(k));
            if k + 1 < start + rows.min(n) {
                ui.hline(CX + 20.0, y + 52.0, CW - 40.0, BORDER);
            }
        }
        let y = 84.0 + rows.min(n) as f32 * 52.0 + 12.0;
        if n > rows {
            ui.text(&format!("{}–{} of {n} · scroll for more", start + 1, (start + rows).min(n)), CX + 4.0, y + 6.0, 11.5, Weight::Regular, SEC);
        }
        button(ui, st, "Clear history", CX + CW - 120.0, y, 120.0, false, Act::ClearClips);
        button(ui, st, "Remember latest", CX + CW - 268.0, y, 140.0, false, Act::RememberClip);
    }

    fn page_memory(&self, ui: &mut Ui, st: &mut PanelState, now: f64) {
        // reminders
        let rem = &self.st.reminders;
        let rh = (rem.len().clamp(1, 3)) as f32 * 40.0 + 40.0;
        card(ui, CX, 84.0, CW, rh);
        ui.text("Reminders", CX + 20.0, 96.0, 13.5, Weight::Semibold, TEXT);
        if rem.is_empty() {
            ui.text("None. Try Ctrl+Alt+Space → “remind me to stretch in 20 min”.", CX + 20.0, 128.0, 12.0, Weight::Regular, SEC);
        }
        for (i, (due, what)) in rem.iter().enumerate().take(3) {
            let y = 120.0 + i as f32 * 40.0;
            let mins = ((due - now) / 60.0).ceil().max(0.0) as i64;
            let when = if mins < 90 { format!("in {mins} min") } else { format!("in {}h {}m", mins / 60, mins % 60) };
            ui.circle(CX + 28.0, y + 16.0, 4.0, 0xff9500);
            let t: String = what.chars().take(48).collect();
            ui.text(&t, CX + 42.0, y + 6.0, 13.0, Weight::Medium, TEXT);
            ui.text(&when, CX + CW - 170.0, y + 7.0, 12.0, Weight::Regular, SEC);
            button(ui, st, "Remove", CX + CW - 88.0, y + 2.0, 72.0, false, Act::RemindDel(i));
        }
        // notes
        let y0 = 84.0 + rh + 12.0;
        let notes = &self.st.notes;
        let rows = (((PH as f32 - 24.0 - y0 - 40.0) / 40.0) as usize).max(1);
        let n = notes.len();
        let start = st.scroll.min(n.saturating_sub(rows));
        let h = rows.min(n.max(1)) as f32 * 40.0 + 40.0;
        card(ui, CX, y0, CW, h);
        ui.text(&format!("She remembers ({n})"), CX + 20.0, y0 + 12.0, 13.5, Weight::Semibold, TEXT);
        if n == 0 {
            ui.text("Nothing yet. Say “remember the wifi password is on the fridge”.", CX + 20.0, y0 + 44.0, 12.0, Weight::Regular, SEC);
        }
        // newest first
        for (k, i) in (0..n).rev().skip(start).take(rows).enumerate() {
            let (t, txt) = &notes[i];
            let y = y0 + 36.0 + k as f32 * 40.0;
            let line: String = txt.chars().take(58).collect();
            ui.text(&line, CX + 20.0, y + 4.0, 13.0, Weight::Medium, TEXT);
            let days = ((now - t) / 86400.0).floor() as i64;
            let ago = match days {
                0 => "today".to_string(),
                1 => "yesterday".to_string(),
                d => format!("{d} days ago"),
            };
            ui.text(&ago, CX + 20.0, y + 22.0, 10.5, Weight::Regular, SEC);
            let hov = st.hit((CX + CW - 52.0, y + 2.0, 32.0, 28.0), Hit::Do(Act::NoteDel(i)));
            ui.circle(CX + CW - 36.0, y + 16.0, 11.0, if hov { 0xffd9d6 } else { FILL });
            ui.text_mid("×", CX + CW - 41.0, y + 2.0, 28.0, 15.0, Weight::Medium, if hov { RED } else { SEC });
        }
    }

    fn page_keys(&self, ui: &mut Ui) {
        let m = if cfg!(target_os = "macos") { "Ctrl + Option" } else { "Ctrl + Alt" };
        let rows: [(String, &str); 11] = [
            ("Hover over Poko".into(), "Her toys pop up: laser, ball, treat, food, outfit, talk"),
            (format!("{m} + Space"), "Tell Poko something: come here, follow me, remind me…"),
            (format!("{m} + H"), "Here, kitty! She comes to your cursor"),
            (format!("{m} + L"), "Laser pointer on / off: she chases it anywhere"),
            (format!("{m} + V"), "Clipboard history"),
            (format!("{m} + R"), "Remember what you just copied"),
            (format!("{m} + P"), "Clipboard magic: clean link, decode, format"),
            (format!("{m} + S"), "Copy text from the screen (OCR)"),
            (format!("{m} + F"), "Focus session on / off"),
            ("Drag / throw".into(), "Put her on a window, or fling her across"),
            ("Click · scroll · double-click".into(), "Pet · chin scratches · boop"),
        ];
        card(ui, CX, 84.0, CW, rows.len() as f32 * 35.0 + 8.0);
        for (i, (k, d)) in rows.iter().enumerate() {
            let y = 88.0 + i as f32 * 35.0;
            let kw = ui.text_w(k, 12.0, Weight::Semibold) + 18.0;
            ui.rrect(CX + 16.0, y + 5.0, kw, 24.0, 6.0, FILL);
            ui.text_mid(k, CX + 25.0, y + 5.0, 24.0, 12.0, Weight::Semibold, TEXT);
            ui.text_mid(d, CX + 28.0 + kw, y + 5.0, 24.0, 12.0, Weight::Regular, SEC);
        }
        ui.text("From a terminal: poko tell come here · poko do laser", CX + 4.0, PH as f32 - 30.0, 11.5, Weight::Regular, SEC);
    }

    fn grid(ui: &mut Ui, st: &mut PanelState, y0: f32, items: &[(&str, String, &str, u32, Act)]) {
        let w = (CW - 16.0) / 3.0;
        for (i, t) in items.iter().enumerate() {
            let x = CX + (i % 3) as f32 * (w + 8.0);
            let y = y0 + (i / 3) as f32 * 64.0;
            tile(ui, st, x, y, w, t);
        }
    }

    fn page_well(&self, ui: &mut Ui, st: &mut PanelState) {
        let focus = self.focus_until.is_some() || self.pomo;
        let items: Vec<(&str, String, &str, u32, Act)> = vec![
            (if focus { "Stop focus" } else { "Focus 25 min" }, "Pomodoro with Poko".into(), "clock", 0xff3b30, if focus { Act::StopFocus } else { Act::Focus }),
            ("Breathe", "Box breathing, 1 min".into(), "leaf", 0x34c759, Act::Breathe),
            ("Stretch", "8 moves, she leads".into(), "spark", 0xff9500, Act::Routine),
            ("Eye gym", "Follow her with your eyes".into(), "eye", 0x5856d6, Act::EyeGym),
            ("I drank water", format!("{} / 8 today", self.st.waters_today), "drop", 0x32ade6, Act::Drank),
            ("Today", "Breaks, water, focus".into(), "home", 0x007aff, Act::Today),
            ("Take a break", "Right now".into(), "moon", 0x30b0c7, Act::Break),
            ("Try the break hex", "See the full nag".into(), "bolt", 0x8e8e93, Act::Sabotage),
        ];
        let mut items = items;
        if crate::sound::SOUND_ENABLED {
            let noise = (if self.noise_on { "Stop noise" } else { "Focus noise" }, if self.noise_on { "Playing" } else { "Rain & brown noise" }.into(), "music", 0xaf52de, Act::PurrNoise);
            items.insert(5, noise);
        }
        Self::grid(ui, st, 84.0, &items);
    }

    fn page_tools(&self, ui: &mut Ui, st: &mut PanelState) {
        let rows: [(&str, &str, &str, u32, Act); 7] = [
            ("Clipboard magic", "Clean URLs, decode time, cron, JWT, Base64, format JSON, preview colours", "spark", 0xaf52de, Act::Alchemy),
            ("Copy text from screen", "Drag a box around any text (OCR)", "text", 0x007aff, Act::Ocr),
            ("Save a thought", "A one-line 'where was I?' note in her orb", "moon", 0xff9500, Act::Soul),
            ("Notes", "Your markdown scratchpad", "doc", 0x34c759, Act::Scroll),
            ("Stash copied file", "Move it to ~/PokoVault, neatly named", "box", 0xa2845e, Act::StashFile),
            ("Tidy screenshots", "Sweep stray screenshots into the vault", "brush", 0x30b0c7, Act::StashShots),
            ("Tidy windows", "Tile your windows side by side", "window", 0x5856d6, Act::Tile),
        ];
        card(ui, CX, 84.0, CW, rows.len() as f32 * 54.0);
        for (i, (t, d, ic, c, a)) in rows.iter().enumerate() {
            let y = 84.0 + i as f32 * 54.0;
            let hov = st.hit((CX, y, CW, 54.0), Hit::Do(*a));
            if hov {
                ui.rrect(CX + 4.0, y + 4.0, CW - 8.0, 46.0, 9.0, HOVER);
            }
            ui.rrect(CX + 16.0, y + 13.0, 28.0, 28.0, 7.0, *c);
            icon(ui, ic, CX + 30.0, y + 27.0, 9.0, 0xffffff);
            ui.text(t, CX + 56.0, y + 10.0, 13.5, Weight::Semibold, TEXT);
            ui.text(d, CX + 56.0, y + 29.0, 11.5, Weight::Regular, SEC);
            ui.text("›", CX + CW - 26.0, y + 13.0, 20.0, Weight::Regular, 0xc7c7cc);
            if i + 1 < rows.len() {
                ui.hline(CX + 56.0, y + 54.0, CW - 72.0, BORDER);
            }
        }
    }

    fn page_look(&self, ui: &mut Ui, st: &mut PanelState, now: f64) {
        card(ui, CX, 84.0, CW, 56.0);
        ui.text_mid("Pet", CX + 20.0, 84.0, 56.0, 13.5, Weight::Semibold, TEXT);
        segmented(ui, st, CX + 64.0, 98.0, 150.0, &[("Cat", Act::SetSpecies(false)), ("Dog", Act::SetSpecies(true))], self.is_dog() as usize);
        ui.text_mid("Style", CX + 250.0, 84.0, 56.0, 13.5, Weight::Semibold, TEXT);
        segmented(ui, st, CX + 300.0, 98.0, 184.0, &[("Cartoon", Act::SetStyle(true)), ("Soft", Act::SetStyle(false))], (!art::is_comic()) as usize);

        card(ui, CX, 152.0, CW, 92.0);
        ui.text("Coat", CX + 20.0, 166.0, 13.5, Weight::Semibold, TEXT);
        let coats: [(&str, u32, u8); 4] = if self.is_dog() {
            [("Corgi", 0xe2985a, 1), ("Husky", 0xb1b6c2, 0), ("Black", 0x37343c, 2), ("Arcane", 0x34f0e0, 3)]
        } else {
            [("Ginger", 0xf7a55e, 1), ("Grey", 0x9e9aa1, 0), ("Black", 0x403d46, 2), ("Arcane", 0x34f0e0, 3)]
        };
        for (i, (n, c, id)) in coats.iter().enumerate() {
            let cx = CX + 70.0 + i as f32 * 110.0;
            let hov = st.hit((cx - 40.0, 180.0, 80.0, 60.0), Hit::Do(Act::SetCoat(*id)));
            if art::coat() == *id {
                ui.ring(cx, 200.0, 19.0, ACCENT, 2.5);
            } else if hov {
                ui.ring(cx, 200.0, 19.0, 0xd1d1d6, 2.0);
            }
            ui.circle(cx, 200.0, 14.0, *c);
            let tw = ui.text_w(n, 11.5, Weight::Medium);
            ui.text(n, cx - tw / 2.0, 222.0, 11.5, Weight::Medium, SEC);
        }

        card(ui, CX, 256.0, CW, 56.0);
        ui.text_mid("Size", CX + 20.0, 256.0, 56.0, 13.5, Weight::Semibold, TEXT);
        let sel = match self.scale {
            0..=2 => 0,
            3 => 1,
            4 => 2,
            _ => 3,
        };
        segmented(
            ui,
            st,
            CX + 184.0,
            270.0,
            300.0,
            &[("Small", Act::SetSize(2)), ("Medium", Act::SetSize(3)), ("Large", Act::SetSize(4)), ("Huge", Act::SetSize(5))],
            sel,
        );

        card(ui, CX, 324.0, CW, 182.0);
        ui.text("Outfit", CX + 20.0, 338.0, 13.5, Weight::Semibold, TEXT);
        let lv = self.level();
        let dec = self.local(now).1 == 12;
        let mut chips: Vec<(String, bool, bool, Act)> = vec![
            ("Seasonal".into(), self.st.wear == "auto", true, Act::WearAuto),
            ("None".into(), self.st.wear == "none", true, Act::WearSet(Wear::None)),
        ];
        for w in Wear::ALL {
            let need = w.level(dec);
            let ok = lv >= need;
            let name = titlecase(w.name());
            chips.push((if ok { name } else { format!("{name} · Lv {need}") }, self.st.wear == w.key(), ok, if ok { Act::WearSet(w) } else { Act::Locked(need) }));
        }
        for (i, (n, on, ok, a)) in chips.iter().enumerate() {
            let x = CX + 20.0 + (i % 4) as f32 * 118.0;
            let y = 362.0 + (i / 4) as f32 * 36.0;
            let hov = st.hit((x, y, 110.0, 28.0), Hit::Do(*a));
            let bg = if *on { ACCENT } else if hov { 0xdcdce2 } else { FILL };
            ui.rrect(x, y, 110.0, 28.0, 14.0, bg);
            let size = if n.len() > 14 { 10.5 } else { 12.0 };
            let tw = ui.text_w(n, size, Weight::Medium);
            ui.text_mid(n, x + (110.0 - tw) / 2.0, y, 28.0, size, Weight::Medium, if *on { 0xffffff } else if *ok { TEXT } else { SEC });
        }
    }

    fn page_settings(&self, ui: &mut Ui, st: &mut PanelState) {
        let mut rows: Vec<(&str, &str, bool, Act)> = vec![
            ("Sounds", "Meows, purrs and barks", self.st.sound, Act::Sound),
            ("Notifications", "Desktop banners for breaks", self.cfg.notifications, Act::ToggleNotify),
            ("20-20-20 eye breaks", "Look far away every 20 minutes", self.eye_breaks_on(), Act::EyeBreaks),
            ("Posture nudges", "A gentle 'sit up straight' each hour", self.posture_on(), Act::Posture),
            ("Break hex", "Dim the screen if you ignore breaks", self.cfg.sabotage, Act::ToggleSabotage),
            ("Snow in winter", "A few flakes around Poko", self.st.snow, Act::Snow),
        ];
        if !crate::sound::SOUND_ENABLED {
            rows.remove(0);
        }
        card(ui, CX, 84.0, CW, rows.len() as f32 * 44.0);
        for (i, (t, d, on, a)) in rows.iter().enumerate() {
            let y = 84.0 + i as f32 * 44.0;
            ui.text(t, CX + 20.0, y + 7.0, 13.0, Weight::Medium, TEXT);
            ui.text(d, CX + 20.0, y + 25.0, 11.0, Weight::Regular, SEC);
            switch(ui, st, CX + CW - 62.0, y + 10.0, *on, *a);
            if i + 1 < rows.len() {
                ui.hline(CX + 20.0, y + 44.0, CW - 40.0, BORDER);
            }
        }
        card(ui, CX, 360.0, CW, 96.0);
        ui.text_mid("Remind me every", CX + 20.0, 360.0, 48.0, 13.0, Weight::Medium, TEXT);
        let every = match self.cfg.break_every_min as i32 {
            0..=22 => 0,
            23..=27 => 1,
            28..=37 => 2,
            38..=52 => 3,
            _ => 4,
        };
        segmented(
            ui,
            st,
            CX + 164.0,
            370.0,
            320.0,
            &[
                ("20–25", Act::SetEvery(0)),
                ("25–35", Act::SetEvery(1)),
                ("30–45", Act::SetEvery(2)),
                ("45–60", Act::SetEvery(3)),
                ("60–90", Act::SetEvery(4)),
            ],
            every,
        );
        ui.hline(CX + 20.0, 408.0, CW - 40.0, BORDER);
        ui.text_mid("Break length", CX + 20.0, 408.0, 48.0, 13.0, Weight::Medium, TEXT);
        let len = match self.cfg.break_length as i32 {
            0..=3 => 0,
            4..=7 => 1,
            8..=12 => 2,
            _ => 3,
        };
        segmented(
            ui,
            st,
            CX + 164.0,
            418.0,
            320.0,
            &[("3 min", Act::SetLen(0)), ("5 min", Act::SetLen(1)), ("10 min", Act::SetLen(2)), ("15 min", Act::SetLen(3))],
            len,
        );
        button(ui, st, "Call her home", CX, 472.0, 140.0, false, Act::Home);
        button(ui, st, "Hide 30 min", CX + 148.0, 472.0, 120.0, false, Act::Hide30);
        let hov = st.hit((CX + CW - 120.0, 472.0, 120.0, 28.0), Hit::Do(Act::Quit));
        ui.rrect(CX + CW - 120.0, 472.0, 120.0, 28.0, 8.0, if hov { 0xffd9d6 } else { FILL });
        let tw = ui.text_w("Quit Poko", 13.0, Weight::Medium);
        ui.text_mid("Quit Poko", CX + CW - 120.0 + (120.0 - tw) / 2.0, 472.0, 28.0, 13.0, Weight::Medium, RED);
    }

    /// Returns true if something was clicked.
    pub fn panel_click(&mut self, st: &mut PanelState, x: f32, y: f32, now: f64) -> bool {
        let hit = st.hits.iter().rev().find(|(r, _)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3).map(|h| h.1);
        match hit {
            Some(Hit::Tab(i)) => {
                st.tab = i;
                st.scroll = 0;
                true
            }
            Some(Hit::Do(Act::ChatSend)) => {
                self.chat_send(st, now);
                true
            }
            Some(Hit::Do(a)) => {
                self.close_menu();
                self.act(a, now);
                true
            }
            None => false,
        }
    }
}

/// Word-wrap to a pixel width (long words are broken).
fn wrap_px(ui: &Ui, text: &str, size: f32, maxw: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.lines() {
        let mut cur = String::new();
        for w in para.split_whitespace() {
            let trial = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
            if ui.text_w(&trial, size, Weight::Regular) <= maxw {
                cur = trial;
                continue;
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            // a word wider than the line: split it
            let mut part = String::new();
            for c in w.chars() {
                part.push(c);
                if ui.text_w(&part, size, Weight::Regular) > maxw {
                    let last = part.pop().unwrap();
                    out.push(std::mem::take(&mut part));
                    part.push(last);
                }
            }
            cur = part;
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}
