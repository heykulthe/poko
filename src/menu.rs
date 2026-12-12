//! Poko's right-click menu: a platform-independent tree of items, plus a
//! self-drawn popup (layout, hover, keyboard navigation, submenus, rendering)
//! used where there is no native menu (Linux/X11). macOS shows the same tree
//! as a native NSMenu.

use crate::brain::Key;
use crate::text::Weight;
use crate::ui::Ui;

#[derive(Clone, Debug, Default)]
pub struct MenuItem {
    pub label: String,
    /// right-aligned secondary text (a shortcut, a value, a countdown)
    pub hint: String,
    /// what to do when picked (leaf items); handed back to the brain
    pub id: Option<usize>,
    pub checked: bool,
    pub children: Vec<MenuItem>,
    pub separator: bool,
    pub enabled: bool,
}

impl MenuItem {
    pub fn item(label: impl Into<String>, id: usize) -> MenuItem {
        MenuItem { label: label.into(), id: Some(id), enabled: true, ..Default::default() }
    }
    pub fn sub(label: impl Into<String>, children: Vec<MenuItem>) -> MenuItem {
        MenuItem { label: label.into(), children, enabled: true, ..Default::default() }
    }
    pub fn sep() -> MenuItem {
        MenuItem { separator: true, ..Default::default() }
    }
    pub fn disabled(label: impl Into<String>) -> MenuItem {
        MenuItem { label: label.into(), ..Default::default() }
    }
    pub fn hint(mut self, h: impl Into<String>) -> MenuItem {
        self.hint = h.into();
        self
    }
    pub fn checked(mut self, on: bool) -> MenuItem {
        self.checked = on;
        self
    }
    fn selectable(&self) -> bool {
        !self.separator && self.enabled && (self.id.is_some() || !self.children.is_empty())
    }
}

/// What a popup interaction resulted in.
#[derive(Debug, PartialEq)]
pub enum MenuOut {
    None,
    /// redraw needed (hover moved, a submenu opened/closed)
    Changed,
    Pick(usize),
    Close,
}

// logical layout (points)
const PAD: f32 = 5.0;
const ROW: f32 = 24.0;
const SEP: f32 = 9.0;
const RADIUS: f32 = 8.0;
const FONT: f32 = 13.0;
const MIN_W: f32 = 200.0;
/// the root menu's face/name header
const HEADER: f32 = 50.0;
/// room for the icon column in front of labels
const ICON_COL: f32 = 20.0;

const BG: u32 = 0xf7f7f9;
const BORDER: u32 = 0xc9c9cf;
const TEXT: u32 = 0x1d1d1f;
const SEC: u32 = 0x86868b;
const DIM: u32 = 0xb0b0b5;
const ACCENT: u32 = 0x0a84ff;
const LINE: u32 = 0xe1e1e6;
const ICON: u32 = 0x6e6e73;

pub struct Level {
    pub items: Vec<MenuItem>,
    /// screen position and size in real pixels
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hover: Option<usize>,
    /// item in the parent level this submenu belongs to
    parent: Option<usize>,
    /// where the first row starts (below the header on the root level)
    top: f32,
    /// the root level shows icons in front of its items
    icons: bool,
    pub ui: Ui,
    pub dirty: bool,
}

/// The root menu's header: her face, name and how she is.
pub struct Header {
    pub face: Vec<u32>,
    pub size: usize,
    pub title: String,
    pub sub: String,
}

pub struct Popup {
    pub levels: Vec<Level>,
    header: Option<Header>,
    s: f32,
    screen: (i32, i32, i32, i32),
    /// when it opened (for press-drag-release selection)
    opened: f64,
    origin: (i32, i32),
    moved: bool,
}

fn item_h(it: &MenuItem) -> f32 {
    if it.separator {
        SEP
    } else {
        ROW
    }
}

impl Popup {
    /// Open at the cursor (screen px), kept inside `screen` (x, y, w, h).
    pub fn new(items: Vec<MenuItem>, at: (i32, i32), screen: (i32, i32, i32, i32), s: f32, now: f64) -> Popup {
        let mut p = Popup { levels: Vec::new(), header: None, s, screen, opened: now, origin: at, moved: false };
        let lv = p.layout(items, at, None, None);
        p.levels.push(lv);
        p
    }

    /// Put her face and mood on top of the menu.
    pub fn set_header(&mut self, h: Header) {
        self.header = Some(h);
        let items = std::mem::take(&mut self.levels[0].items);
        let lv = self.layout(items, self.origin, None, None);
        self.levels = vec![lv];
    }

    fn layout(&self, items: Vec<MenuItem>, at: (i32, i32), parent: Option<usize>, beside: Option<(i32, i32)>) -> Level {
        let s = self.s;
        let probe = Ui::new(1, 1, s);
        let root = parent.is_none();
        let icons = root && items.iter().filter(|i| glyph(&i.label).is_some()).count() * 2 >= items.iter().filter(|i| !i.separator).count();
        let top = PAD + if root && self.header.is_some() { HEADER } else { 0.0 };
        let lead = if icons { ICON_COL } else { 0.0 };
        let mut lw: f32 = MIN_W;
        if let (true, Some(h)) = (root, &self.header) {
            lw = lw.max(58.0 + probe.text_w(&h.title, 14.0, Weight::Semibold).max(probe.text_w(&h.sub, 11.5, Weight::Regular)) + 16.0);
        }
        for it in &items {
            if it.separator {
                continue;
            }
            let tw = probe.text_w(&it.label, FONT, Weight::Regular);
            let hw = if it.hint.is_empty() { 0.0 } else { probe.text_w(&it.hint, FONT - 1.0, Weight::Regular) + 18.0 };
            // check column + label + hint/chevron + padding
            lw = lw.max(22.0 + lead + tw + hw + if it.children.is_empty() { 14.0 } else { 26.0 });
        }
        let lh = top + PAD + items.iter().map(item_h).sum::<f32>();
        let (w, h) = ((lw * s).ceil() as i32, (lh * s).ceil() as i32);
        let (sx, sy, sw, sh) = self.screen;
        let (mut x, mut y) = at;
        if let Some((left, right)) = beside {
            // submenus go to the right of the parent, or flip to the left
            x = if right + w <= sx + sw { right - (2.0 * s) as i32 } else { left - w + (2.0 * s) as i32 };
            y -= (PAD * s) as i32;
        }
        x = x.clamp(sx, (sx + sw - w).max(sx));
        if y + h > sy + sh {
            // no room below the cursor: open upwards (root) or shift up (submenu)
            y = if beside.is_none() && at.1 - h >= sy { at.1 - h } else { sy + sh - h };
        }
        y = y.max(sy);
        Level { items, x, y, w, h, hover: None, parent, top, icons, ui: Ui::new(lw.ceil() as usize, lh.ceil() as usize, s), dirty: true }
    }

    /// Row index under a screen point, for one level.
    fn row_at(&self, li: usize, rx: i32, ry: i32) -> Option<usize> {
        let lv = &self.levels[li];
        if rx < lv.x || rx >= lv.x + lv.w || ry < lv.y || ry >= lv.y + lv.h {
            return None;
        }
        let ly = (ry - lv.y) as f32 / self.s;
        let mut y = lv.top;
        for (i, it) in lv.items.iter().enumerate() {
            let h = item_h(it);
            if ly >= y && ly < y + h {
                return if it.selectable() { Some(i) } else { None };
            }
            y += h;
        }
        None
    }

    fn row_top(&self, li: usize, i: usize) -> i32 {
        let lv = &self.levels[li];
        let y: f32 = lv.top + lv.items[..i].iter().map(item_h).sum::<f32>();
        lv.y + (y * self.s) as i32
    }

    /// Which level a point is in (topmost first).
    fn level_at(&self, rx: i32, ry: i32) -> Option<usize> {
        (0..self.levels.len()).rev().find(|&i| {
            let l = &self.levels[i];
            rx >= l.x && rx < l.x + l.w && ry >= l.y && ry < l.y + l.h
        })
    }

    fn set_hover(&mut self, li: usize, h: Option<usize>) -> bool {
        if self.levels[li].hover != h {
            self.levels[li].hover = h;
            self.levels[li].dirty = true;
            true
        } else {
            false
        }
    }

    /// Show the submenu of item `i` on level `li` (closing deeper ones).
    fn open_sub(&mut self, li: usize, i: usize) -> bool {
        if self.levels.len() > li + 1 && self.levels[li + 1].parent == Some(i) {
            return false;
        }
        self.levels.truncate(li + 1);
        let children = self.levels[li].items[i].children.clone();
        if children.is_empty() {
            return true;
        }
        let at = (self.levels[li].x, self.row_top(li, i));
        let beside = (self.levels[li].x, self.levels[li].x + self.levels[li].w);
        let sub = self.layout(children, at, Some(i), Some(beside));
        self.levels.push(sub);
        true
    }

    pub fn motion(&mut self, rx: i32, ry: i32) -> MenuOut {
        if (rx - self.origin.0).abs() + (ry - self.origin.1).abs() > 4 {
            self.moved = true;
        }
        let Some(li) = self.level_at(rx, ry) else {
            // outside: clear the deepest hover (an open submenu stays open)
            let last = self.levels.len() - 1;
            return if self.set_hover(last, None) { MenuOut::Changed } else { MenuOut::None };
        };
        let row = self.row_at(li, rx, ry);
        let mut changed = self.set_hover(li, row);
        if let Some(i) = row {
            if !self.levels[li].items[i].children.is_empty() {
                changed |= self.open_sub(li, i);
            } else if self.levels.len() > li + 1 {
                self.levels.truncate(li + 1);
                changed = true;
            }
        }
        if changed {
            MenuOut::Changed
        } else {
            MenuOut::None
        }
    }

    pub fn down(&mut self, rx: i32, ry: i32) -> MenuOut {
        match self.level_at(rx, ry) {
            None => MenuOut::Close,
            Some(li) => self.activate(li, self.row_at(li, rx, ry)),
        }
    }

    /// Button released: picks only after a press-drag-release gesture.
    pub fn up(&mut self, rx: i32, ry: i32, now: f64) -> MenuOut {
        if !self.moved || now - self.opened < 0.3 {
            return MenuOut::None;
        }
        match self.level_at(rx, ry) {
            Some(li) => match self.row_at(li, rx, ry) {
                Some(i) if self.levels[li].items[i].id.is_some() => self.activate(li, Some(i)),
                _ => MenuOut::None,
            },
            None => MenuOut::None,
        }
    }

    fn activate(&mut self, li: usize, row: Option<usize>) -> MenuOut {
        let Some(i) = row else { return MenuOut::None };
        let it = &self.levels[li].items[i];
        if let Some(id) = it.id {
            return MenuOut::Pick(id);
        }
        if self.open_sub(li, i) {
            MenuOut::Changed
        } else {
            MenuOut::None
        }
    }

    /// The level keyboard navigation acts on: the deepest one with a hover, else the root.
    fn focus(&self) -> usize {
        (0..self.levels.len()).rev().find(|&i| self.levels[i].hover.is_some()).unwrap_or(0)
    }

    fn step(&mut self, li: usize, dir: i32) {
        let n = self.levels[li].items.len() as i32;
        let mut i = self.levels[li].hover.map(|h| h as i32).unwrap_or(if dir > 0 { -1 } else { n });
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.levels[li].items[i as usize].selectable() {
                break;
            }
        }
        self.set_hover(li, Some(i as usize));
        self.levels.truncate(li + 1);
    }

    pub fn key(&mut self, k: &Key) -> MenuOut {
        let li = self.focus();
        match k {
            Key::Esc => {
                if self.levels.len() > 1 {
                    self.levels.pop();
                    MenuOut::Changed
                } else {
                    MenuOut::Close
                }
            }
            Key::Up => {
                self.step(li, -1);
                MenuOut::Changed
            }
            Key::Down => {
                self.step(li, 1);
                MenuOut::Changed
            }
            Key::Left => {
                if li > 0 {
                    self.levels.truncate(li);
                    MenuOut::Changed
                } else {
                    MenuOut::None
                }
            }
            Key::Right | Key::Enter => {
                let Some(i) = self.levels[li].hover else {
                    if matches!(k, Key::Enter) {
                        return MenuOut::None;
                    }
                    self.step(li, 1);
                    return MenuOut::Changed;
                };
                if let (Key::Right, None) = (k, self.levels[li].items[i].id) {
                    self.open_sub(li, i);
                    if self.levels.len() > li + 1 {
                        self.step(li + 1, 1);
                    }
                    return MenuOut::Changed;
                }
                if let Key::Right = k {
                    return MenuOut::None;
                }
                let out = self.activate(li, Some(i));
                if out == MenuOut::Changed && self.levels.len() > li + 1 {
                    self.step(li + 1, 1);
                }
                out
            }
            _ => MenuOut::None,
        }
    }

    /// Redraw dirty levels; returns true if anything was drawn.
    pub fn render(&mut self) -> bool {
        let mut any = false;
        let n = self.levels.len();
        for li in 0..n {
            // the item whose submenu is open stays softly highlighted
            let open_child = if li + 1 < n { self.levels[li + 1].parent } else { None };
            let lv = &mut self.levels[li];
            if !lv.dirty {
                continue;
            }
            lv.dirty = false;
            any = true;
            let header = if li == 0 { self.header.as_ref() } else { None };
            draw_level(&mut lv.ui, &lv.items, lv.hover, open_child, lv.top, lv.icons, header);
        }
        any
    }
}

/// An icon for a top-level menu item, by its label.
fn glyph(label: &str) -> Option<&'static str> {
    let l = label.to_lowercase();
    let pick = |k: &str| l.starts_with(k);
    Some(match () {
        _ if pick("ask poko") => "spark",
        _ if pick("powers") => "bolt",
        _ if pick("come here") || pick("follow") || pick("turn into") => "paw",
        _ if pick("play") || pick("stop playing") => "fish",
        _ if pick("care") => "heart",
        _ if pick("wear") => "shirt",
        _ if pick("wellness") || pick("take a break") || pick("back to work") || pick("end break") => "leaf",
        _ if pick("quick tools") => "wrench",
        _ if pick("activity") => "bolt",
        _ if pick("quiet") || pick("wake") => "moon",
        _ if pick("hide") => "eye",
        _ if pick("go back") => "home",
        _ if pick("settings") => "gear",
        _ if pick("quit") => "window",
        _ => return None,
    })
}

fn draw_level(ui: &mut Ui, items: &[MenuItem], hover: Option<usize>, open_child: Option<usize>, top: f32, icons: bool, header: Option<&Header>) {
    let (w, h) = (ui.w as f32 / ui.s, ui.h as f32 / ui.s);
    // the corners outside the rounded rect are cut away by the window shape
    ui.fill(BORDER);
    ui.rrect(0.0, 0.0, w, h, RADIUS, BORDER);
    ui.rrect(1.0, 1.0, w - 2.0, h - 2.0, RADIUS - 1.0, BG);
    if let Some(hd) = header {
        // her face, name and mood, like a contact card
        ui.image(&hd.face, hd.size, 12.0, PAD + 6.0);
        ui.text(&hd.title, 56.0, PAD + 9.0, 14.0, Weight::Semibold, TEXT);
        ui.text(&hd.sub, 56.0, PAD + 27.0, 11.5, Weight::Regular, SEC);
        ui.hline(12.0, top - 5.0, w - 24.0, LINE);
    }
    let lead = if icons { ICON_COL } else { 0.0 };
    let mut y = top;
    for (i, it) in items.iter().enumerate() {
        if it.separator {
            ui.hline(12.0, y + SEP / 2.0, w - 24.0, LINE);
            y += SEP;
            continue;
        }
        let hot = hover == Some(i) && it.selectable();
        let soft = !hot && open_child == Some(i);
        if hot {
            ui.rrect(PAD, y, w - PAD * 2.0, ROW, 5.0, ACCENT);
        } else if soft {
            ui.rrect(PAD, y, w - PAD * 2.0, ROW, 5.0, 0xdcdce2);
        }
        let fg = if hot { 0xffffff } else if it.enabled { TEXT } else { DIM };
        let sec = if hot { 0xe6f0ff } else { SEC };
        if it.checked {
            ui.seg((PAD + 6.0, y + 12.5), (PAD + 9.0, y + 15.5), 1.6, fg);
            ui.seg((PAD + 9.0, y + 15.5), (PAD + 14.5, y + 8.5), 1.6, fg);
        }
        if icons {
            if let Some(g) = glyph(&it.label) {
                crate::ui::icon(ui, g, PAD + 19.0 + 6.0, y + ROW / 2.0, 6.0, if hot { 0xffffff } else if it.enabled { ICON } else { DIM });
            }
        }
        ui.text_mid(&it.label, PAD + 19.0 + lead, y, ROW, FONT, Weight::Regular, fg);
        let mut right = w - PAD - 10.0;
        if !it.children.is_empty() {
            let (cx, cy) = (right - 2.0, y + ROW / 2.0);
            ui.seg((cx - 3.0, cy - 4.0), (cx + 1.0, cy), 1.5, fg);
            ui.seg((cx + 1.0, cy), (cx - 3.0, cy + 4.0), 1.5, fg);
            right -= 14.0;
        }
        if !it.hint.is_empty() {
            let tw = ui.text_w(&it.hint, FONT - 1.0, Weight::Regular);
            ui.text_mid(&it.hint, right - tw, y, ROW, FONT - 1.0, Weight::Regular, sec);
        }
        y += ROW;
    }
}

/// Pixels of the rounded-rectangle outline, as row spans (for an X SHAPE mask).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn corner_inset(w: i32, h: i32, r: i32, y: i32) -> (i32, i32) {
    let dy = if y < r { r - y } else if y >= h - r { y - (h - r - 1) } else { 0 };
    let inset = if dy > 0 { r - (((r * r - dy * dy) as f32).max(0.0).sqrt() as i32) } else { 0 };
    (inset, (w - 2 * inset).max(1))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn radius_px(s: f32) -> i32 {
    (RADIUS * s) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<MenuItem> {
        vec![
            MenuItem::item("Break now", 1).hint("12m"),
            MenuItem::sep(),
            MenuItem::sub("Play", vec![MenuItem::item("Laser", 10), MenuItem::item("Ball", 11)]),
            MenuItem::disabled("Locked"),
            MenuItem::item("Quit", 99),
        ]
    }

    #[test]
    fn clicks_hover_and_submenus() {
        let mut p = Popup::new(tree(), (100, 100), (0, 0, 1920, 1080), 1.0, 0.0);
        let l0 = (p.levels[0].x, p.levels[0].y);
        assert_eq!(l0, (100, 100));
        // first row picks
        assert_eq!(p.down(110, 100 + PAD as i32 + 5), MenuOut::Pick(1));
        // hovering "Play" opens its submenu to the right
        let play_y = p.row_top(0, 2) + 5;
        assert_eq!(p.motion(110, play_y), MenuOut::Changed);
        assert_eq!(p.levels.len(), 2);
        assert!(p.levels[1].x >= p.levels[0].x + p.levels[0].w - 4);
        let sub_y = p.row_top(1, 1) + 5;
        assert_eq!(p.down(p.levels[1].x + 10, sub_y), MenuOut::Pick(11));
        // disabled rows and separators can't be hovered; outside closes
        assert_eq!(p.down(5, 5), MenuOut::Close);
        assert!(p.render());
    }

    #[test]
    fn keyboard_navigation() {
        let mut p = Popup::new(tree(), (100, 100), (0, 0, 1920, 1080), 1.0, 0.0);
        p.key(&Key::Down); // Break now
        p.key(&Key::Down); // skips separator -> Play
        assert_eq!(p.levels[0].hover, Some(2));
        p.key(&Key::Right); // into the submenu
        assert_eq!(p.levels.len(), 2);
        assert_eq!(p.levels[1].hover, Some(0));
        p.key(&Key::Down);
        assert_eq!(p.key(&Key::Enter), MenuOut::Pick(11));
        p.key(&Key::Left);
        assert_eq!(p.levels.len(), 1);
        p.key(&Key::Down); // skips the disabled row -> Quit
        assert_eq!(p.levels[0].hover, Some(4));
        assert_eq!(p.key(&Key::Esc), MenuOut::Close);
    }

    #[test]
    fn stays_on_screen() {
        let p = Popup::new(tree(), (1910, 1075), (0, 0, 1920, 1080), 2.0, 0.0);
        let l = &p.levels[0];
        assert!(l.x + l.w <= 1920 && l.y + l.h <= 1080 && l.x >= 0 && l.y >= 0);
        // a submenu near the right edge flips to the left
        let mut p = Popup::new(tree(), (1800, 200), (0, 0, 1920, 1080), 1.0, 0.0);
        let y = p.row_top(0, 2) + 5;
        p.motion(p.levels[0].x + 10, y);
        assert!(p.levels[1].x + p.levels[1].w <= p.levels[0].x + 4);
    }

    #[test]
    fn drag_release_selects_only_after_moving() {
        let mut p = Popup::new(tree(), (100, 100), (0, 0, 1920, 1080), 1.0, 0.0);
        // the release of the click that opened it does nothing
        assert_eq!(p.up(100, 100, 0.1), MenuOut::None);
        let y = p.row_top(0, 4) + 5;
        p.motion(120, y);
        assert_eq!(p.up(120, y, 0.8), MenuOut::Pick(99));
    }
}

#[cfg(test)]
mod preview {
    use super::*;
    /// `POKO_MENU_PNG=/tmp/menu.png cargo test menu_preview` renders the menu for a visual check.
    #[test]
    fn menu_preview() {
        let Some(path) = std::env::var_os("POKO_MENU_PNG") else { return };
        let mut b = crate::brain::Brain::for_preview();
        let items = b.menu_tree(1_000_000.0);
        let mut p = Popup::new(items, (20, 20), (0, 0, 900, 900), 2.0, 0.0);
        p.set_header(b.menu_header(2.0));
        let play = p.levels[0].items.iter().position(|i| i.label == "Play").unwrap();
        let y = p.row_top(0, play) + 10;
        p.motion(p.levels[0].x + 30, y);
        p.motion(p.levels[1].x + 30, p.row_top(1, 1) + 10);
        p.render();
        let (w, h) = (900usize, 1100usize);
        let mut rgba = vec![0xe8u8; w * h * 4];
        for lv in &p.levels {
            for y in 0..lv.ui.h {
                for x in 0..lv.ui.w {
                    let (sx, sy) = (lv.x as usize + x, lv.y as usize + y);
                    if sx >= w || sy >= h || corner_inset(lv.w, lv.h, radius_px(2.0), y as i32).0 > x as i32 {
                        continue;
                    }
                    let v = lv.ui.px[y * lv.ui.w + x];
                    let i = (sy * w + sx) * 4;
                    rgba[i..i + 4].copy_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]);
                }
            }
        }
        std::fs::write(path, crate::art::png(w, h, &rgba)).unwrap();
    }
}
