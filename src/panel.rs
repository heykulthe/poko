//! Poko's control panel: a polished, macOS-style settings window.
//! Child module of `brain`, so it can trigger Poko's actions directly.

use super::*;
use crate::text::Weight;
use crate::ui::{icon, Ui};

/// Logical size in points.
pub const PW: usize = 760;
pub const PH: usize = 520;

// macOS System Settings (light)
const SIDEBAR: u32 = 0xecebef;
const SIDE_LINE: u32 = 0xd9d9dd;
const BG: u32 = 0xffffff;
const CARD: u32 = 0xf6f6f8;
const BORDER: u32 = 0xe4e4e8;
const TEXT: u32 = 0x1d1d1f;
const SEC: u32 = 0x86868b;
const ACCENT: u32 = 0x007aff;
const GREEN: u32 = 0x34c759;
const RED: u32 = 0xff3b30;
const FILL: u32 = 0xe9e9ed;
const HOVER: u32 = 0xeeeef1;

const CX: f32 = 228.0;
const CW: f32 = 504.0;

#[derive(Clone, Copy)]
pub enum Hit {
    Tab(usize),
    Do(Act),
    /// our own window chrome (Linux): 0 close, 1 minimize, 2 drag the window
    Chrome(u8),
}

pub struct PanelState {
    pub tab: usize,
    pub hover: (f32, f32),
    /// rows scrolled in long lists (clipboard, memory)
    pub scroll: usize,
    pub(super) hits: Vec<((f32, f32, f32, f32), Hit)>,
    /// draw our own macOS-style title bar (Linux; macOS has the real one)
    pub chrome: bool,
    /// what a click on the chrome asked for (main does it)
    pub chrome_req: Option<u8>,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState { tab: 0, hover: (-1.0, -1.0), scroll: 0, hits: Vec::new(), chrome: false, chrome_req: None }
    }
}

impl PanelState {
    /// Which hit-target (from the last render) is under a point: hover only
    /// needs a redraw when this changes.
    pub fn target_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.hits.iter().rposition(|(r, _)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3)
    }

    /// The rectangle of hit-target `i` (from the last render).
    pub fn target_rect(&self, i: usize) -> Option<(f32, f32, f32, f32)> {
        self.hits.get(i).map(|h| h.0)
    }

    fn hit(&mut self, r: (f32, f32, f32, f32), h: Hit) -> bool {
        self.hits.push((r, h));
        let (x, y) = self.hover;
        x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
    }
}

pub const TAB_CLIP: usize = 1;

const TABS: [(&str, &str, u32); 9] = [
    ("Home", "home", 0x007aff),
    ("Clipboard", "clip", 0xaf52de),
    ("Memory", "spark", 0xff9f0a),
    ("Wellness", "heart", 0xff2d55),
    ("Quick tools", "wrench", 0x5856d6),
    ("Appearance", "shirt", 0x30b0c7),
    ("AI", "chip", 0x34c759),
    ("Settings", "gear", 0x8e8e93),
    ("Shortcuts", "key", 0x636366),
];

/// A grouped box (System Settings' inset group).
fn card(ui: &mut Ui, x: f32, y: f32, w: f32, h: f32) {
    ui.rrect(x, y, w, h, 10.0, CARD);
    ui.rstroke(x, y, w, h, 10.0, BORDER, 1.0);
}

/// A macOS push button (white, hairline border), or the accent default button.
fn button(ui: &mut Ui, st: &mut PanelState, label: &str, x: f32, y: f32, w: f32, primary: bool, act: Act) {
    let hov = st.hit((x, y, w, 28.0), Hit::Do(act));
    let (y, h) = (y + 2.0, 24.0);
    if primary {
        ui.shadow(x, y, w, h, 6.0, 2.0, 0.14);
        ui.rrect(x, y, w, h, 6.0, if hov { 0x0a6ee0 } else { ACCENT });
    } else {
        ui.shadow(x, y, w, h, 6.0, 1.5, 0.08);
        ui.rrect(x, y, w, h, 6.0, if hov { 0xf0f0f3 } else { 0xffffff });
        ui.rstroke(x, y, w, h, 6.0, 0xd2d2d7, 1.0);
    }
    let tw = ui.text_w(label, 13.0, Weight::Regular);
    ui.text_mid(label, x + (w - tw) / 2.0, y, h, 13.0, Weight::Regular, if primary { 0xffffff } else { TEXT });
}

/// A macOS switch: accent blue when on.
fn switch(ui: &mut Ui, st: &mut PanelState, x: f32, y: f32, on: bool, act: Act) {
    st.hit((x - 4.0, y - 4.0, 50.0, 32.0), Hit::Do(act));
    let (x, y) = (x + 4.0, y + 2.0);
    ui.rrect(x, y, 38.0, 22.0, 11.0, if on { ACCENT } else { 0xe1e1e5 });
    if !on {
        ui.rstroke(x, y, 38.0, 22.0, 11.0, 0xd3d3d8, 1.0);
    }
    let kx = if on { x + 27.0 } else { x + 11.0 };
    ui.shadow(kx - 9.0, y + 2.0, 18.0, 18.0, 9.0, 1.5, 0.22);
    ui.circle(kx, y + 11.0, 9.0, 0xffffff);
}

/// A macOS segmented control.
fn segmented(ui: &mut Ui, st: &mut PanelState, x: f32, y: f32, w: f32, items: &[(&str, Act)], sel: usize) {
    let (y, h) = (y + 2.0, 24.0);
    ui.rrect(x, y, w, h, 7.0, FILL);
    let iw = w / items.len() as f32;
    for (i, (label, act)) in items.iter().enumerate() {
        let bx = x + i as f32 * iw;
        let hov = st.hit((bx, y - 2.0, iw, 28.0), Hit::Do(*act));
        if i == sel {
            ui.shadow(bx + 2.0, y + 2.0, iw - 4.0, h - 4.0, 5.0, 1.5, 0.16);
            ui.rrect(bx + 2.0, y + 2.0, iw - 4.0, h - 4.0, 5.0, 0xffffff);
        } else if hov {
            ui.rrect(bx + 2.0, y + 2.0, iw - 4.0, h - 4.0, 5.0, 0xdfdfe4);
        } else if i > 0 && i != sel + 1 {
            // hairline dividers between unselected segments
            ui.rrect(bx, y + 6.0, 1.0, h - 12.0, 0.0, 0xcfcfd4);
        }
        let tw = ui.text_w(label, 12.5, Weight::Regular);
        ui.text_mid(label, bx + (iw - tw) / 2.0, y, h, 12.5, Weight::Regular, TEXT);
    }
}

fn bar(ui: &mut Ui, x: f32, y: f32, w: f32, v: f32, c: u32) {
    ui.rrect(x, y, w, 8.0, 4.0, FILL);
    let fw = (w * (v / 100.0).clamp(0.0, 1.0)).max(8.0);
    ui.rrect(x, y, fw, 8.0, 4.0, c);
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
        // the title bar strip drags the window (Linux draws its own chrome)
        if st.chrome {
            st.hits.push(((0.0, 0.0, PW as f32, 40.0), Hit::Chrome(2)));
        }
        // ---------------- sidebar (System Settings: traffic lights, profile, grouped panes)
        ui.rrect(0.0, 0.0, 200.0, PH as f32, 0.0, SIDEBAR);
        ui.rrect(200.0, 0.0, 1.0, PH as f32, 0.0, SIDE_LINE);
        if st.chrome {
            // close · minimize · (zoom: fixed size, so greyed like a non-resizable Mac window)
            let over = st.hit((12.0, 10.0, 60.0, 20.0), Hit::Chrome(9));
            st.hits.pop();
            for (i, (c, rim)) in [(0xff5f57u32, 0xe0443eu32), (0xfebc2e, 0xdea123), (0xdcdce0, 0xc8c8cc)].iter().enumerate() {
                let cx = 20.0 + i as f32 * 20.0;
                if i < 2 {
                    st.hits.push(((cx - 8.0, 12.0, 16.0, 16.0), Hit::Chrome(i as u8)));
                }
                ui.circle(cx, 20.0, 6.0, *rim);
                ui.circle(cx, 20.0, 5.4, *c);
                if over && i == 0 {
                    ui.seg((cx - 2.2, 17.8), (cx + 2.2, 22.2), 1.2, 0x8c1a10);
                    ui.seg((cx - 2.2, 22.2), (cx + 2.2, 17.8), 1.2, 0x8c1a10);
                } else if over && i == 1 {
                    ui.seg((cx - 2.6, 20.0), (cx + 2.6, 20.0), 1.2, 0x985712);
                }
            }
        }
        let top = 30.0;
        let pose = self.pose();
        let pfp = crate::pfp::poko(crate::pfp::Face::Happy, (40.0 * ui.s) as usize, pose.wear, pose.pack);
        ui.image(&pfp.px, pfp.size, 14.0, top + 14.0);
        let lv = self.level();
        ui.text("Poko", 62.0, top + 16.0, 14.0, Weight::Semibold, TEXT);
        let kind = if self.is_dog() { "Corgi" } else { "Ginger cat" };
        ui.text(&format!("{kind} · Level {lv}"), 62.0, top + 34.0, 11.0, Weight::Regular, SEC);
        ui.text(&titlecase(TITLES[(lv - 1) as usize]), 62.0, top + 48.0, 11.0, Weight::Medium, ACCENT);
        let mut y = top + 74.0;
        for (i, (name, ic, col)) in TABS.iter().enumerate() {
            // a little gap between groups, like macOS
            if matches!(i, 3 | 6 | 7) {
                y += 10.0;
            }
            let hov = st.hit((10.0, y, 180.0, 28.0), Hit::Tab(i));
            let sel = st.tab == i;
            if sel {
                ui.rrect(10.0, y, 180.0, 28.0, 6.0, ACCENT);
            } else if hov {
                ui.rrect(10.0, y, 180.0, 28.0, 6.0, 0xdcdbe0);
            }
            ui.rrect(18.0, y + 4.0, 20.0, 20.0, 5.0, *col);
            icon(ui, ic, 28.0, y + 14.0, 6.5, 0xffffff);
            ui.text_mid(name, 47.0, y, 28.0, 13.0, Weight::Regular, if sel { 0xffffff } else { TEXT });
            y += 30.0;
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
        let (title, sub) = match st.tab {
            0 => ("Home", "Poko lives on her own. Hover over her to play."),
            1 => ("Clipboard", "What you copied lately. Kept in memory only, never saved."),
            2 => ("Memory", "Things you asked her to remember, and reminders."),
            3 => ("Wellness", "Little rituals so you don't burn out."),
            4 => ("Quick tools", "Small desk helpers. Her real powers: press your chat shortcut."),
            5 => ("Appearance", "Make Poko yours."),
            6 => ("AI", "The brain behind her powers."),
            7 => ("Settings", "Breaks, reminders and behaviour."),
            _ => ("Shortcuts", "Talk to her and play, without any menus."),
        };
        // toolbar: back/forward chevrons and the pane title, then what it's for
        for (k, cx) in [(0, CX + 6.0), (1, CX + 26.0)] {
            let d = if k == 0 { 1.0 } else { -1.0 };
            ui.seg((cx + 2.5 * d, 18.0), (cx - 2.5 * d, 24.0), 1.6, 0xb8b8bd);
            ui.seg((cx - 2.5 * d, 24.0), (cx + 2.5 * d, 30.0), 1.6, 0xb8b8bd);
        }
        ui.text(title, CX + 44.0, 15.0, 15.0, Weight::Semibold, TEXT);
        ui.text(sub, CX, 50.0, 12.0, Weight::Regular, SEC);
        match st.tab {
            0 => self.page_home(ui, st, now),
            1 => self.page_clip(ui, st),
            2 => self.page_memory(ui, st, now),
            3 => self.page_well(ui, st),
            4 => self.page_tools(ui, st),
            5 => self.page_look(ui, st, now),
            6 => self.page_ai(ui, st, now),
            7 => self.page_settings(ui, st),
            _ => self.page_keys(ui),
        }
    }

    // ---------------------------------------------------------------- AI settings

    fn page_ai(&self, ui: &mut Ui, st: &mut PanelState, now: f64) {
        use crate::agent::config::Style;
        use crate::agent::llm::Effort;
        use crate::agent::usage;
        let ai = &self.powers.ai;
        // ---- brain picker
        card(ui, CX, 70.0, CW, 104.0);
        ui.text("Brain", CX + 16.0, 80.0, 13.0, Weight::Semibold, TEXT);
        let provs = crate::brain::powers::PROVIDERS;
        for (i, (label, v)) in provs.iter().enumerate() {
            let (col, row) = (i % 5, i / 5);
            let (x, y) = (CX + 16.0 + col as f32 * 95.0, 102.0 + row as f32 * 34.0);
            let sel = ai.provider == *v;
            let hov = st.hit((x, y, 89.0, 28.0), Hit::Do(Act::AiProvider(i as u8)));
            if sel {
                ui.rrect(x, y, 89.0, 28.0, 7.0, ACCENT);
            } else {
                ui.rrect(x, y, 89.0, 28.0, 7.0, if hov { 0xf0f0f3 } else { 0xffffff });
                ui.rstroke(x, y, 89.0, 28.0, 7.0, 0xdcdce1, 1.0);
            }
            let ready = self.provider_ready(v);
            ui.circle(x + 11.0, y + 14.0, 3.0, if sel { 0xffffff } else if ready { GREEN } else { 0xc7c7cc });
            ui.text_mid(label, x + 19.0, y, 28.0, 11.5, Weight::Medium, if sel { 0xffffff } else { TEXT });
        }

        // ---- connection: what she uses, the key, and a real test
        let y0 = 184.0;
        card(ui, CX, y0, CW, 120.0);
        ui.text_mid("Using", CX + 16.0, y0, 40.0, 13.0, Weight::Regular, TEXT);
        let model = if ai.model.is_empty() { "default model".to_string() } else { ai.model.clone() };
        let using = format!("{} · {model}", self.brain_label());
        let uw = ui.text_w(&using, 12.0, Weight::Regular);
        ui.text_mid(&using, CX + CW - 110.0 - uw, y0, 40.0, 12.0, Weight::Regular, SEC);
        button(ui, st, "ai.txt…", CX + CW - 96.0, y0 + 6.0, 80.0, false, Act::AiOpenFile);
        ui.hline(CX + 16.0, y0 + 40.0, CW - 32.0, BORDER);
        match self.key_slot() {
            Some(slot) => {
                let k = crate::agent::config::key(slot);
                let shown = k.as_deref().map(crate::agent::config::masked).unwrap_or_else(|| "not set: copy your key, then Paste".into());
                ui.text_mid(&format!("API key ({slot})"), CX + 16.0, y0 + 40.0, 40.0, 13.0, Weight::Regular, TEXT);
                ui.text_mid(&shown, CX + 150.0, y0 + 40.0, 40.0, 12.0, Weight::Regular, SEC);
                button(ui, st, "Paste key", CX + CW - 186.0, y0 + 46.0, 90.0, true, Act::AiPasteKey);
                button(ui, st, "Remove", CX + CW - 90.0, y0 + 46.0, 74.0, false, Act::AiClearKey);
            }
            None => {
                let msg = match self.resolved_brain().as_deref() {
                    Some(p) if p.ends_with("-cli") => "Uses your own login for that tool. Nothing to paste.",
                    Some("bedrock") => "Uses your AWS login (aws login / SSO / profile). Nothing to paste.",
                    _ if ai.provider == "off" => "Her agent brain is off. Pet things still work.",
                    _ => "Pick Claude, GPT, Gemini or Bedrock and paste a key, or install the claude CLI.",
                };
                ui.text_mid(msg, CX + 16.0, y0 + 40.0, 40.0, 12.0, Weight::Regular, SEC);
            }
        }
        ui.hline(CX + 16.0, y0 + 80.0, CW - 32.0, BORDER);
        let (dot, line) = match &self.powers.test {
            None => (0xc7c7cc, "Check she can think: one tiny request".to_string()),
            Some((t0, None, _, _)) => (0xff9f0a, format!("Testing… {:.0}s", (now - t0).max(0.0))),
            Some((_, Some(Ok(r)), took, m)) => {
                let r: String = r.replace('\n', " ").chars().take(60).collect();
                (GREEN, format!("Works · {took:.1}s · {} · “{r}”", if m.is_empty() { "ok" } else { m.as_str() }))
            }
            Some((_, Some(Err(e)), _, _)) => (RED, format!("Failed: {}", e.chars().take(70).collect::<String>())),
        };
        ui.circle(CX + 22.0, y0 + 100.0, 4.0, dot);
        let mut l = line;
        while ui.text_w(&l, 12.0, Weight::Regular) > CW - 150.0 && l.chars().count() > 4 {
            l.pop();
        }
        ui.text_mid(&l, CX + 34.0, y0 + 80.0, 40.0, 12.0, Weight::Regular, if dot == RED { RED } else { TEXT });
        button(ui, st, "Test", CX + CW - 90.0, y0 + 86.0, 74.0, false, Act::AiTest);

        // ---- usage
        let y1 = 314.0;
        card(ui, CX, y1, CW, 74.0);
        let u = &self.powers.usage;
        let (day, month) = self.usage_keys(now);
        let today = if u.day == day { u.today } else { usage::Tally::default() };
        let this_month = if u.month == month { u.this_month } else { usage::Tally::default() };
        let cols = [("Today", today), ("This month", this_month), ("All time", u.all_time)];
        for (i, (label, t)) in cols.iter().enumerate() {
            let x = CX + 16.0 + i as f32 * 118.0;
            ui.text(label, x, y1 + 10.0, 11.0, Weight::Medium, SEC);
            ui.text(&format!("{} tokens", usage::short(t.tokens())), x, y1 + 26.0, 15.0, Weight::Semibold, TEXT);
            ui.text(&format!("{} reqs · {}", t.reqs, usage::dollars(t.cost)), x, y1 + 48.0, 11.0, Weight::Regular, SEC);
        }
        let cap = ai.monthly_cap;
        let cx = CX + 16.0 + 3.0 * 118.0;
        ui.text("Monthly cap", cx, y1 + 10.0, 11.0, Weight::Medium, SEC);
        if cap == 0 {
            ui.text("None", cx, y1 + 26.0, 15.0, Weight::Semibold, TEXT);
            ui.text("set in ai.txt", cx, y1 + 48.0, 11.0, Weight::Regular, SEC);
        } else {
            let used = this_month.tokens() as f32 / cap as f32;
            ui.text(&usage::short(cap), cx, y1 + 26.0, 15.0, Weight::Semibold, if used >= 1.0 { RED } else { TEXT });
            bar(ui, cx, y1 + 52.0, CW - (cx - CX) - 16.0, used * 100.0, if used >= 0.9 { RED } else { ACCENT });
        }

        // ---- how she talks and thinks
        let y2 = 398.0;
        card(ui, CX, y2, CW, 110.0);
        ui.text_mid("Voice", CX + 16.0, y2, 36.0, 13.0, Weight::Regular, TEXT);
        let style = match ai.style {
            Style::CaveCat => 0,
            Style::Chatty => 1,
            Style::Plain => 2,
        };
        segmented(ui, st, CX + 200.0, y2 + 4.0, 288.0, &[("Cave-cat", Act::AiStyle(0)), ("Chatty", Act::AiStyle(1)), ("Plain", Act::AiStyle(2))], style);
        ui.hline(CX + 16.0, y2 + 36.0, CW - 32.0, BORDER);
        ui.text_mid("Thinking", CX + 16.0, y2 + 36.0, 36.0, 13.0, Weight::Regular, TEXT);
        let eff = match ai.effort {
            Effort::Low => 0,
            Effort::Medium => 1,
            Effort::High => 2,
        };
        segmented(ui, st, CX + 200.0, y2 + 40.0, 288.0, &[("Quick", Act::AiEffort(0)), ("Balanced", Act::AiEffort(1)), ("Deep", Act::AiEffort(2))], eff);
        ui.hline(CX + 16.0, y2 + 72.0, CW - 32.0, BORDER);
        ui.text_mid("See my screen & clipboard without asking", CX + 16.0, y2 + 72.0, 38.0, 13.0, Weight::Regular, TEXT);
        switch(ui, st, CX + CW - 62.0, y2 + 79.0, ai.screen_ok, Act::AiScreenOk);
    }

    pub(super) fn status_short(&self, now: f64) -> String {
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

    /// A System Settings group of clickable rows: icon tile, title, subtitle, chevron.
    fn rows(ui: &mut Ui, st: &mut PanelState, y0: f32, header: &str, items: &[(&str, String, &str, u32, Act)]) -> f32 {
        let mut y = y0;
        if !header.is_empty() {
            ui.text(header, CX + 6.0, y, 11.5, Weight::Semibold, SEC);
            y += 20.0;
        }
        let rh = 46.0;
        card(ui, CX, y, CW, items.len() as f32 * rh);
        for (i, (t, d, ic, c, a)) in items.iter().enumerate() {
            let ry = y + i as f32 * rh;
            let hov = st.hit((CX, ry, CW, rh), Hit::Do(*a));
            if hov {
                let (top, bot) = (if i == 0 { 1.0 } else { 0.0 }, if i + 1 == items.len() { 1.0 } else { 0.0 });
                ui.rrect(CX + 1.0, ry + top, CW - 2.0, rh - top - bot, if top + bot > 0.0 { 9.0 } else { 0.0 }, HOVER);
            }
            ui.rrect(CX + 14.0, ry + 10.0, 26.0, 26.0, 6.0, *c);
            icon(ui, ic, CX + 27.0, ry + 23.0, 8.5, 0xffffff);
            let maxw = CW - 52.0 - 40.0;
            ui.text(&ui.fit(t, 13.0, Weight::Regular, maxw), CX + 52.0, ry + 7.0, 13.0, Weight::Regular, TEXT);
            ui.text(&ui.fit(d, 11.0, Weight::Regular, maxw), CX + 52.0, ry + 25.0, 11.0, Weight::Regular, SEC);
            // the chevron of a row that opens or does something
            let (cx, cy) = (CX + CW - 22.0, ry + rh / 2.0);
            ui.seg((cx - 2.0, cy - 4.5), (cx + 2.5, cy), 1.5, 0xb8b8bd);
            ui.seg((cx + 2.5, cy), (cx - 2.0, cy + 4.5), 1.5, 0xb8b8bd);
            if i + 1 < items.len() {
                ui.hline(CX + 52.0, ry + rh, CW - 52.0, BORDER);
            }
        }
        y + items.len() as f32 * rh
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
            items.insert(4, noise);
        }
        let split = items.len() - 4;
        let y = Self::rows(ui, st, 76.0, "Rituals", &items[..split]);
        Self::rows(ui, st, y + 14.0, "Today", &items[split..]);
    }

    fn page_tools(&self, ui: &mut Ui, st: &mut PanelState) {
        let rows: Vec<(&str, String, &str, u32, Act)> = vec![
            ("Clipboard magic", "Clean URLs, decode time, cron, JWT, Base64, JSON, colours".into(), "spark", 0xaf52de, Act::Alchemy),
            ("Copy text from screen", "Drag a box around any text (OCR)".into(), "text", 0x007aff, Act::Ocr),
            ("Save a thought", "A one-line 'where was I?' note in her orb".into(), "moon", 0xff9500, Act::Soul),
            ("Notes", "Your markdown scratchpad".into(), "doc", 0x34c759, Act::Scroll),
            ("Stash copied file", "Move it to ~/PokoVault, neatly named".into(), "box", 0xa2845e, Act::StashFile),
            ("Tidy screenshots", "Sweep stray screenshots into the vault".into(), "brush", 0x30b0c7, Act::StashShots),
            ("Tidy windows", "Tile your windows side by side".into(), "window", 0x5856d6, Act::Tile),
        ];
        Self::rows(ui, st, 76.0, "", &rows);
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
        let g2 = 84.0 + rows.len() as f32 * 44.0 + 18.0;
        card(ui, CX, g2, CW, 96.0);
        ui.text_mid("Remind me every", CX + 20.0, g2, 48.0, 13.0, Weight::Medium, TEXT);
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
            g2 + 10.0,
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
        ui.hline(CX + 20.0, g2 + 48.0, CW - 40.0, BORDER);
        ui.text_mid("Break length", CX + 20.0, g2 + 48.0, 48.0, 13.0, Weight::Medium, TEXT);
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
            g2 + 58.0,
            320.0,
            &[("3 min", Act::SetLen(0)), ("5 min", Act::SetLen(1)), ("10 min", Act::SetLen(2)), ("15 min", Act::SetLen(3))],
            len,
        );
        let by = g2 + 96.0 + 16.0;
        button(ui, st, "Call her home", CX, by, 130.0, false, Act::Home);
        button(ui, st, "Hide 30 min", CX + 140.0, by, 120.0, false, Act::Hide30);
        // destructive: a push button with red text
        let hov = st.hit((CX + CW - 110.0, by, 110.0, 28.0), Hit::Do(Act::Quit));
        ui.shadow(CX + CW - 110.0, by + 2.0, 110.0, 24.0, 6.0, 1.5, 0.08);
        ui.rrect(CX + CW - 110.0, by + 2.0, 110.0, 24.0, 6.0, if hov { 0xfff0ef } else { 0xffffff });
        ui.rstroke(CX + CW - 110.0, by + 2.0, 110.0, 24.0, 6.0, 0xd2d2d7, 1.0);
        let tw = ui.text_w("Quit Poko", 13.0, Weight::Regular);
        ui.text_mid("Quit Poko", CX + CW - 110.0 + (110.0 - tw) / 2.0, by + 2.0, 24.0, 13.0, Weight::Regular, RED);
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
            Some(Hit::Chrome(k)) => {
                st.chrome_req = Some(k);
                false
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
pub(super) fn wrap_px(ui: &Ui, text: &str, size: f32, maxw: f32) -> Vec<String> {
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

#[cfg(test)]
mod partial {
    use super::*;
    /// Redrawing only the hovered controls gives exactly the full redraw.
    #[test]
    fn hover_redraw_matches_full_redraw() {
        let b = Brain::for_preview();
        let now = b.now + 5.0;
        for tab in [0usize, 5, 6, 7] {
            for s in [1.0f32, 2.0] {
                let mut st = PanelState { tab, ..Default::default() };
                let mut ui = Ui::new(PW, PH, s);
                b.panel_render(&mut ui, &mut st, now);
                // hover the first and then the fourth hit target
                let pick = |st: &PanelState, i: usize| st.target_rect(i).map(|r| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0)).unwrap();
                st.hover = pick(&st, 1);
                b.panel_render(&mut ui, &mut st, now);
                let (old, new) = (st.target_at(st.hover), st.target_at(pick(&st, 4)));
                st.hover = pick(&st, 4);
                let mut clip: Option<(f32, f32, f32, f32)> = None;
                for r in [old, new].into_iter().flatten().filter_map(|i| st.target_rect(i)) {
                    let r = (r.0 - 6.0, r.1 - 6.0, r.2 + 12.0, r.3 + 12.0);
                    clip = Some(match clip {
                        None => r,
                        Some(p) => {
                            let (x0, y0) = (p.0.min(r.0), p.1.min(r.1));
                            (x0, y0, (p.0 + p.2).max(r.0 + r.2) - x0, (p.1 + p.3).max(r.1 + r.3) - y0)
                        }
                    });
                }
                ui.set_clip(clip);
                b.panel_render(&mut ui, &mut st, now);
                ui.set_clip(None);
                let mut full = Ui::new(PW, PH, s);
                let mut st2 = PanelState { tab, hover: st.hover, ..Default::default() };
                b.panel_render(&mut full, &mut st2, now);
                let diff = ui.px.iter().zip(&full.px).filter(|(a, b)| a != b).count();
                assert_eq!(diff, 0, "tab {tab} scale {s}: {diff} px differ");
            }
        }
    }
}

#[cfg(test)]
mod preview {
    use super::*;
    /// `POKO_PANEL_PNG=/tmp/panel cargo test --release panel_preview` writes
    /// /tmp/panel-<tab>.png for every tab.
    #[test]
    fn panel_preview() {
        let Some(base) = std::env::var_os("POKO_PANEL_PNG") else { return };
        let base = base.to_string_lossy().to_string();
        let b = Brain::for_preview();
        let now = b.now + 5.0;
        for tab in 0..TABS.len() {
            let mut st = PanelState { tab, chrome: true, ..Default::default() };
            let mut ui = Ui::new(PW, PH, 1.5);
            b.panel_render(&mut ui, &mut st, now);
            let mut rgba = Vec::with_capacity(ui.px.len() * 4);
            for &v in &ui.px {
                rgba.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
            }
            std::fs::write(format!("{base}-{tab}.png"), crate::art::png(ui.w, ui.h, &rgba)).unwrap();
        }
    }
}
