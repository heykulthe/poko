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
    pub(super) hits: Vec<((f32, f32, f32, f32), Hit)>,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState { tab: 0, hover: (-1.0, -1.0), hits: Vec::new() }
    }
}

impl PanelState {
    fn hit(&mut self, r: (f32, f32, f32, f32), h: Hit) -> bool {
        self.hits.push((r, h));
        let (x, y) = self.hover;
        x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
    }
}

const TABS: [(&str, &str, u32); 6] = [
    ("Home", "home", 0x007aff),
    ("Play", "paw", 0xff9500),
    ("Wellness", "heart", 0xff2d55),
    ("Tools", "spark", 0xaf52de),
    ("Appearance", "brush", 0x30b0c7),
    ("Settings", "gear", 0x8e8e93),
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

fn titlecase(s: &str) -> String {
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
        let (title, sub) = match st.tab {
            0 => ("Home", "Poko lives on her own. Here's how she's doing."),
            1 => ("Play", "Play together. The rest of the time she entertains herself."),
            2 => ("Wellness", "Little rituals so you don't burn out."),
            3 => ("Tools", "Handy desk magic, one click away."),
            4 => ("Appearance", "Make Poko yours."),
            _ => ("Settings", "Breaks, reminders and behaviour."),
        };
        ui.text(title, CX, 22.0, 24.0, Weight::Semibold, TEXT);
        ui.text(sub, CX, 54.0, 13.0, Weight::Regular, SEC);
        match st.tab {
            0 => self.page_home(ui, st, now),
            1 => self.page_play(ui, st),
            2 => self.page_well(ui, st),
            3 => self.page_tools(ui, st),
            4 => self.page_look(ui, st, now),
            _ => self.page_settings(ui, st),
        }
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

        card(ui, CX, 408.0, CW, 96.0);
        ui.text("Quick actions", CX + 20.0, 422.0, 13.5, Weight::Semibold, TEXT);
        let dog = self.is_dog();
        let acts: [(&str, Act); 4] = [
            ("Give treat", Act::Treat),
            (if dog { "Turn into cat" } else { "Turn into dog" }, Act::Transform),
            (if self.quiet() { "Wake up" } else { "Quiet 1 hour" }, if self.quiet() { Act::Wake } else { Act::Quiet }),
            ("Talk to me", Act::Talk),
        ];
        for (i, (l, a)) in acts.iter().enumerate() {
            button(ui, st, l, CX + 20.0 + i as f32 * 118.0, 454.0, 110.0, false, *a);
        }
    }

    fn grid(ui: &mut Ui, st: &mut PanelState, y0: f32, items: &[(&str, String, &str, u32, Act)]) {
        let w = (CW - 16.0) / 3.0;
        for (i, t) in items.iter().enumerate() {
            let x = CX + (i % 3) as f32 * (w + 8.0);
            let y = y0 + (i / 3) as f32 * 64.0;
            tile(ui, st, x, y, w, t);
        }
    }

    fn page_play(&self, ui: &mut Ui, st: &mut PanelState) {
        let dog = self.is_dog();
        let items: Vec<(&str, String, &str, u32, Act)> = vec![
            ("Laser chase", "Chases your cursor".into(), "spark", 0xff3b30, Act::Laser),
            ("Feather wand", "Wave it over Poko".into(), "leaf", 0xff9500, Act::Feather),
            (if dog { "Catch bones" } else { "Catch the fish" }, "Click as they fall".into(), "fish", 0x007aff, Act::Fish),
            ("Hide & seek", "Find her on screen".into(), "eye", 0x5856d6, Act::Hide),
            (if dog { "Ball" } else { "Yarn ball" }, "Pounce practice".into(), "paw", 0xaf52de, Act::Yarn),
            ("Cardboard box", "If it fits, it sits".into(), "box", 0xa2845e, Act::Box),
            (if dog { "Bacon!" } else { "Catnip" }, "Instant zoomies".into(), "bolt", 0x34c759, Act::Catnip),
            ("Belly rub", if dog { "Always welcome" } else { "Maybe a trap" }.into(), "heart", 0xff2d55, Act::Belly),
            ("Brush fur", "Hold & rub over her".into(), "brush", 0x30b0c7, Act::Brush),
            ("Bath time", "She will hate it".into(), "drop", 0x32ade6, Act::Bath),
            ("High five", "Click her paw".into(), "paw", 0xff9f0a, Act::HighFive),
            ("Slow blink", if dog { "I love you, in dog" } else { "I love you, in cat" }.into(), "heart", 0xff375f, Act::SlowBlink),
            (if dog { "Steak" } else { "Tuna can" }, "Her favourite".into(), "fish", 0x64d2ff, Act::Tuna),
            ("Milk bowl", "Lap lap lap".into(), "drop", 0x8e8e93, Act::Milk),
            ("Treat", "Small, tasty, loved".into(), "heart", 0xff9f0a, Act::Treat),
            ("Gremlin fight", "Boss battle!".into(), "bolt", 0x5e5ce6, Act::Gremlin),
        ];
        Self::grid(ui, st, 84.0, &items);
    }

    fn page_well(&self, ui: &mut Ui, st: &mut PanelState) {
        let focus = self.focus_until.is_some() || self.pomo;
        let items: Vec<(&str, String, &str, u32, Act)> = vec![
            (if focus { "Stop focus" } else { "Focus 25 min" }, "Pomodoro with Poko".into(), "clock", 0xff3b30, if focus { Act::StopFocus } else { Act::Focus }),
            ("Breathe", "Box breathing, 1 min".into(), "leaf", 0x34c759, Act::Breathe),
            ("Stretch", "8 moves, she leads".into(), "spark", 0xff9500, Act::Routine),
            ("Eye gym", "Follow her with your eyes".into(), "eye", 0x5856d6, Act::EyeGym),
            ("I drank water", format!("{} / 8 today", self.st.waters_today), "drop", 0x32ade6, Act::Drank),
            (if self.noise_on { "Stop noise" } else { "Focus noise" }, if self.noise_on { "Playing" } else { "Rain & brown noise" }.into(), "music", 0xaf52de, Act::PurrNoise),
            ("Today", "Breaks, water, focus".into(), "home", 0x007aff, Act::Today),
            ("Take a break", "Right now".into(), "moon", 0x30b0c7, Act::Break),
            ("Try the break hex", "See the full nag".into(), "bolt", 0x8e8e93, Act::Sabotage),
        ];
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
        let rows: [(&str, &str, bool, Act); 6] = [
            ("Sounds", "Meows, purrs and barks", self.st.sound, Act::Sound),
            ("Notifications", "Desktop banners for breaks", self.cfg.notifications, Act::ToggleNotify),
            ("20-20-20 eye breaks", "Look far away every 20 minutes", self.eye_breaks_on(), Act::EyeBreaks),
            ("Posture nudges", "A gentle 'sit up straight' each hour", self.posture_on(), Act::Posture),
            ("Break hex", "Dim the screen if you ignore breaks", self.cfg.sabotage, Act::ToggleSabotage),
            ("Snow in winter", "A few flakes around Poko", self.st.snow, Act::Snow),
        ];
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
        button(ui, st, "Move to corner", CX, 472.0, 140.0, false, Act::Home);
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
                true
            }
            Some(Hit::Do(a)) => {
                self.menu = None;
                self.act(a, now);
                true
            }
            None => false,
        }
    }
}
