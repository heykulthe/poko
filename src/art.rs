//! Pixel art, palette, pixel font and the software renderer.
//! Everything is drawn into a tiny logical canvas of palette characters,
//! which the platform layer scales up (nearest neighbour) and shows.

use std::sync::OnceLock;

/// Logical canvas size (in "cat pixels"). The window is W*scale x H*scale.
pub const W: usize = 176;
pub const H: usize = 104;
/// Where the cat stands inside the canvas.
pub const CAT_CX: i32 = 142;
pub const GROUND: i32 = H as i32 - 2;
/// Right-most logical column the cat (incl. tail) can occupy. Used to hug the screen edge.
pub const CAT_RIGHT: i32 = 168;

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// Coat: 0 = grey tabby, 1 = ginger tabby (default), 2 = black, 3 = arcane (neon runes).
static COAT: AtomicU8 = AtomicU8::new(1);
/// Live colour swatch override (0 = off, else 0x01RRGGBB).
static CUSTOM: AtomicU32 = AtomicU32::new(0);
pub fn set_coat(name: &str) {
    let v = match name.trim().to_ascii_lowercase().as_str() {
        "grey" | "gray" | "silver" => 0,
        "black" => 2,
        "arcane" | "cyber" => 3,
        _ => 1, // ginger
    };
    COAT.store(v, Ordering::Relaxed);
}
static DOG: AtomicU8 = AtomicU8::new(0);
/// 1 = classic comic-strip style (flat fills, ink lines), 0 = soft shaded style.
static COMIC: AtomicU8 = AtomicU8::new(1);
pub fn set_style(name: &str) {
    COMIC.store((name.trim().to_ascii_lowercase() != "soft") as u8, Ordering::Relaxed);
}
pub fn is_comic() -> bool {
    COMIC.load(Ordering::Relaxed) == 1
}
pub fn set_dog(on: bool) {
    DOG.store(on as u8, Ordering::Relaxed);
}
pub fn is_dog() -> bool {
    DOG.load(Ordering::Relaxed) == 1
}
pub fn custom_key() -> u32 {
    CUSTOM.load(Ordering::Relaxed)
}
pub fn coat() -> u8 {
    COAT.load(Ordering::Relaxed)
}
/// Temporarily recolour Poko's fur (clipboard colour preview).
pub fn set_custom(c: Option<(u8, u8, u8)>) {
    let v = c.map(|(r, g, b)| 0x0100_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32).unwrap_or(0);
    CUSTOM.store(v, Ordering::Relaxed);
}
fn shade(v: u32, f: f32) -> u32 {
    let ch = |s: u32| -> u32 {
        let c = ((v >> s) & 0xff) as f32;
        let o = if f >= 1.0 { c + (255.0 - c) * (f - 1.0) } else { c * f };
        (o.clamp(0.0, 255.0) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Palette. '.' is transparent. Cat fur tones depend on the coat.
pub fn rgba(c: u8) -> [u8; 4] {
    if let Some(v) = ramp(c) {
        return v;
    }
    let coat = COAT.load(Ordering::Relaxed);
    let hex = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255];
    match c {
        // --- cat (coat dependent): light, base, shadow, deep, stripe, stripe-shadow, inner line
        b'1' | b'2' | b'3' | b'4' | b'5' | b'6' | b'L' => {
            let custom = CUSTOM.load(Ordering::Relaxed);
            let t: [u32; 7] = if custom != 0 {
                let v = custom & 0xff_ffff;
                [shade(v, 1.25), v, shade(v, 0.84), shade(v, 0.7), shade(v, 0.58), shade(v, 0.48), shade(v, 0.3)]
            } else if is_dog() {
                match coat {
                    // corgi tan, husky grey, black lab, arcane
                    0 => [0xd4d7df, 0xb1b6c2, 0x959ba8, 0x7c8290, 0x7f8593, 0x6a707c, 0x30333b],
                    2 => [0x4c4851, 0x37343c, 0x2b2930, 0x211f25, 0x2b2930, 0x1d1c21, 0x0e0d10],
                    3 => [0x3f4670, 0x2f3456, 0x252946, 0x1c1f37, 0x34f0e0, 0xa978ff, 0x151729],
                    _ => [0xf2b77a, 0xe2985a, 0xcb7e44, 0xae6834, 0xb96f37, 0x9c5a2b, 0x6b3518],
                }
            } else {
                match coat {
                    1 => [0xffc98c, 0xf7a55e, 0xe48a45, 0xc97133, 0xd6702f, 0xb85a24, 0x7a3518],
                    2 => [0x55515c, 0x403d46, 0x312f36, 0x26242a, 0x232127, 0x1b1a1e, 0x0e0d10],
                    3 => [0x3f4670, 0x2f3456, 0x252946, 0x1c1f37, 0x34f0e0, 0xa978ff, 0x151729],
                    _ => [0xb9b5ba, 0x9e9aa1, 0x86818b, 0x716c77, 0x5b5660, 0x4b4650, 0x2a272d],
                }
            };
            if is_comic() {
                // flat newspaper fills; ink for inner lines
                return match c {
                    b'1' | b'2' => hex(t[1]),
                    b'3' => hex(shade(t[1], 0.94)),
                    b'4' => hex(t[2]),
                    b'5' | b'6' => hex(t[5]),
                    _ => hex(INK),
                };
            }
            let i = match c { b'1' => 0, b'2' => 1, b'3' => 2, b'4' => 3, b'5' => 4, b'6' => 5, _ => 6 };
            hex(t[i])
        }
        b'O' => hex(if is_comic() { INK } else { 0x17151a }), // bold outline
        b'c' => hex(if coat == 3 { 0xd9fbff } else if is_comic() { 0xfffef8 } else { 0xfffdfa }), // white fur
        b'C' => hex(if coat == 3 { 0x8fd3e6 } else if is_comic() { 0xf0ece2 } else { 0xdddbe3 }), // white fur shadow
        b'P' => hex(0xf5aaa9), // inner ear
        b'p' => hex(0xf08c98), // nose, tongue, toe beans
        b'r' => hex(0xff9fb0), // blush
        b'e' => hex(0x1c1820), // eyes / ink
        b'w' => hex(0xffffff), // glint
        // --- ui & props
        b'o' => hex(0x2e2733), // ui outline
        b'q' => hex(0xa8a2b0), // soft shadow
        b'h' => hex(0xff5d84), // hearts
        b'b' => hex(PAPER), // bubble paper
        b'k' => hex(0x86c0e0), // bowl / fish
        b'K' => hex(0x5d96bd),
        b'n' => hex(0xc48652), // kibble
        b'v' => hex(0xb98ef0), // yarn
        b'V' => hex(0x855ac8),
        b'z' => hex(0x7f95f5), // zzz / notes
        b'a' => hex(0xff4d5e), // anger / alarm
        b'y' => hex(0xffd25e), // sparkle
        b'm' => hex(0xf1e4ff), // menu highlight
        b'A' => hex(ACCENT),
        // --- accessories & toys
        b'R' => hex(0xe0434f), // red
        b'S' => hex(0xb3303c), // red shade
        b'Y' => hex(0xffcf4a), // gold
        b'G' => hex(0xd99a26), // gold shade
        b'B' => hex(0x5aa4e6), // blue
        b'D' => hex(0x3a78bd), // blue shade
        b'M' => hex(0xff7eb6), // pink
        b'N' => hex(0xd9558f), // pink shade
        b'F' => hex(0x63bf62), // leaf green
        b'X' => hex(0x2b2730), // dark (glasses, witch)
        b'U' => hex(0x8a62d8), // purple
        b'T' => hex(0xd4a46a), // cardboard
        b't' => hex(0xaf8049), // cardboard shade
        b'g' => hex(0x9b96a3), // toy mouse grey
        b'J' => hex(0xc98745), // bread crust
        b'I' => hex(0xa86a32), // bread crust shade
        b'j' => hex(0xf8dfae), // soft bread
        _ => [0, 0, 0, 0],
    }
}

// ---------------------------------------------------------------- canvas

/// A palette canvas at full screen resolution. UI, props and text are drawn on a
/// coarse logical grid (`set`/`get`, each logical pixel = `d`x`d` real pixels);
/// Poko herself is rasterised at real resolution (`set_hi`) so she stays smooth.
pub struct Canvas {
    /// real-pixel size
    pub w: usize,
    pub h: usize,
    /// logical size
    pub lw: usize,
    pub lh: usize,
    /// real pixels per logical pixel
    pub d: usize,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(lw: usize, lh: usize, d: usize) -> Self {
        let d = d.max(1);
        Canvas { w: lw * d, h: lh * d, lw, lh, d, px: vec![b'.'; lw * d * lh * d] }
    }
    pub fn clear(&mut self) {
        self.px.fill(b'.');
    }
    /// Logical (blocky) pixel.
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, c: u8) {
        if c != b'.' && x >= 0 && y >= 0 && (x as usize) < self.lw && (y as usize) < self.lh {
            let d = self.d;
            for j in 0..d {
                let row = (y as usize * d + j) * self.w + x as usize * d;
                self.px[row..row + d].fill(c);
            }
        }
    }
    #[inline]
    #[allow(dead_code)]
    pub fn get(&self, x: i32, y: i32) -> u8 {
        self.get_hi(x * self.d as i32 + self.d as i32 / 2, y * self.d as i32 + self.d as i32 / 2)
    }
    /// Real pixel.
    #[inline]
    pub fn set_hi(&mut self, x: i32, y: i32, c: u8) {
        if c != b'.' && x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }
    #[inline]
    pub fn get_hi(&self, x: i32, y: i32) -> u8 {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize]
        } else {
            b'.'
        }
    }
    pub fn blit(&mut self, spr: &[Vec<u8>], x: i32, y: i32) {
        for (j, row) in spr.iter().enumerate() {
            for (i, &c) in row.iter().enumerate() {
                self.set(x + i as i32, y + j as i32, c);
            }
        }
    }
    /// Blit a sprite of rle rows, optionally replacing every colour by one.
    #[allow(dead_code)]
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, c);
            }
        }
    }
}

/// Run-length sprite rows: "o1 f5 .2" -> "offfff..".
pub fn rle(s: &str) -> Vec<u8> {
    let mut v = Vec::new();
    for tok in s.split_whitespace() {
        let b = tok.as_bytes();
        let n: usize = if b.len() > 1 { tok[1..].parse().unwrap_or(1) } else { 1 };
        for _ in 0..n {
            v.push(b[0]);
        }
    }
    v
}
fn rows(spec: &[&str]) -> Vec<Vec<u8>> {
    spec.iter().map(|s| rle(s)).collect()
}

pub struct Sprites {
    pub bowl: Vec<Vec<u8>>,
    pub kibble: Vec<Vec<u8>>,
    pub yarn: [Vec<Vec<u8>>; 2],
    pub fish: Vec<Vec<u8>>,
    pub heart: Vec<Vec<u8>>,
    pub small_heart: Vec<Vec<u8>>,
    pub anger: Vec<Vec<u8>>,
    pub sparkle: Vec<Vec<u8>>,
    pub note: Vec<Vec<u8>>,
}

pub fn sprites() -> &'static Sprites {
    static S: OnceLock<Sprites> = OnceLock::new();
    S.get_or_init(|| Sprites {
        bowl: rows(&["o13", "o1 k10 K1 o1", ".1 o1 k8 K1 o1 .1", ".2 o9 .2"]),
        kibble: rows(&[".3 n2 .1 n3 .4", ".1 n11 .1"]),
        yarn: [
            rows(&[
                ".2 o3 .2",
                ".1 o1 v1 V1 v1 o1 .1",
                "o1 v1 V1 v1 V1 v1 o1",
                "o1 V1 v3 V1 o1",
                "o1 v1 V1 v1 V1 v1 o1",
                ".1 o1 v1 V1 v1 o1 .1",
                ".2 o3 .2",
            ]),
            rows(&[
                ".2 o3 .2",
                ".1 o1 V1 v1 V1 o1 .1",
                "o1 v2 V1 v2 o1",
                "o1 V1 v1 V1 v1 V1 o1",
                "o1 v2 V1 v2 o1",
                ".1 o1 V1 v1 V1 o1 .1",
                ".2 o3 .2",
            ]),
        ],
        fish: rows(&[".1 o4 .1 o1 .1", "o1 k1 e1 k2 K1 o1 K1", ".1 o4 .1 o1 .1"]),
        heart: rows(&[".1 h1 .1 h1 .1", "h5", ".1 h3 .1", ".2 h1 .2"]),
        small_heart: rows(&["h1 .1 h1", "h3", ".1 h1 .1"]),
        anger: rows(&["a2 .1 a2", "a1 .3 a1", ".5", "a1 .3 a1", "a2 .1 a2"]),
        sparkle: rows(&[".1 y1 .1", "y3", ".1 y1 .1"]),
        note: rows(&[".1 z3", ".1 z1 .1 z1", "z2 .1 z1", "z2 z2"]),
    })
}

pub fn draw_water_bowl(cv: &mut Canvas, x: i32, ground: i32, level: i32) {
    let sp = sprites();
    let top = ground - 3;
    if level > 0 {
        cv.blit(&[rle(".1 B11 .1")], x, top - 1);
        if level > 3 {
            cv.set(x + 4, top - 1, b'w');
        }
    }
    cv.blit(&sp.bowl, x, top);
}

pub fn draw_milk_bowl(cv: &mut Canvas, x: i32, ground: i32, level: i32) {
    let sp = sprites();
    let top = ground - 3;
    if level > 0 {
        cv.blit(&[rle(".1 c11 .1")], x, top - 1);
    }
    cv.blit(&sp.bowl, x, top);
}

pub fn draw_bowl(cv: &mut Canvas, x: i32, ground: i32, food: i32) {
    let sp = sprites();
    let top = ground - 3;
    if food > 0 {
        let k = &sp.kibble;
        if food > 3 {
            cv.blit(&k[0..1], x, top - 2);
        }
        cv.blit(&k[1..2], x, top - 1);
    }
    cv.blit(&sp.bowl, x, top);
}

// ---------------------------------------------------------------- font

// ---------------------------------------------------------------- real text on the overlay

use crate::text::{self, Weight};

/// How anti-aliased text blends: the overlay is a palette canvas, so the
/// edge pixels use pre-blended palette ramps (0x80..) over known backgrounds.
#[derive(Clone, Copy)]
pub enum Ink {
    /// dark text on bubble/menu paper
    OnPaper,
    /// white text on the accent-blue highlight
    OnAccent,
    /// grey secondary text on paper
    #[allow(dead_code)]
    Secondary,
    /// a solid palette colour (no background known)
    Solid(u8),
}

/// Palette ramps for anti-aliased text (index 0x80 + group*16 + level).
pub fn ramp(c: u8) -> Option<[u8; 4]> {
    if c < 0x80 || c >= 0xB0 {
        return None;
    }
    let g = (c - 0x80) / 16;
    let l = ((c - 0x80) % 16) as f32 / 15.0;
    let (fg, bg) = match g {
        0 => (0x1d1d1f, PAPER),
        1 => (0xffffff, ACCENT),
        _ => (0x6e6e73, PAPER),
    };
    let mix = |sh: u32| -> u8 {
        let a = ((fg >> sh) & 0xff) as f32;
        let b = ((bg >> sh) & 0xff) as f32;
        (b + (a - b) * l).round() as u8
    };
    Some([mix(16), mix(8), mix(0), 255])
}

pub const PAPER: u32 = 0xfdfdfd;
pub const INK: u32 = 0x1c1b1d;
pub const ACCENT: u32 = 0x0a84ff;

/// Draw text in real pixels with its top-left at (x, y).
pub fn text_px(cv: &mut Canvas, s: &str, x: f32, y: f32, size: f32, w: Weight, ink: Ink) {
    text::draw(s, x, y, size, w, |px, py, cov| {
        let c = match ink {
            Ink::Solid(c) => {
                if cov < 110 {
                    return;
                }
                c
            }
            Ink::OnPaper | Ink::OnAccent | Ink::Secondary => {
                let lvl = ((cov as u32 * 15 + 127) / 255) as u8;
                if lvl == 0 {
                    return;
                }
                let g = match ink {
                    Ink::OnPaper => 0,
                    Ink::OnAccent => 1,
                    _ => 2,
                };
                0x80 + g * 16 + lvl
            }
        };
        cv.set_hi(px, py, c);
    });
}

/// Width of `s` in logical pixels at the standard label size.
pub fn text_width(s: &str, d: usize) -> i32 {
    (text::width(s, label_size(d), Weight::Semibold) / d as f32).ceil() as i32
}

fn label_size(d: usize) -> f32 {
    (5.0 * d as f32).max(10.0)
}

/// Solid label at logical (x, y), e.g. "FISH 3", "Z", "!".
pub fn draw_text(cv: &mut Canvas, s: &str, x: i32, y: i32, col: u8) {
    let d = cv.d as f32;
    text_px(cv, s, x as f32 * d, y as f32 * d, label_size(cv.d), Weight::Semibold, Ink::Solid(col));
}

/// Poko speaks in shouty caps internally; show it in friendly sentence case.
pub fn sentence_case(s: &str) -> String {
    const KEEP: &[&str] = &["OCR", "XP", "CPU", "PID", "URL", "JWT", "JSON", "ISO", "OK", "LV", "20FT", "20-20-20", "TV", "UI"];
    let mut out = String::with_capacity(s.len());
    let mut cap = true;
    for (li, line) in s.lines().enumerate() {
        if li > 0 {
            out.push('\n');
        }
        let words: Vec<&str> = line.split(' ').collect();
        for (wi, w) in words.iter().enumerate() {
            if wi > 0 {
                out.push(' ');
            }
            let core: String = w.chars().filter(|c| c.is_alphanumeric() || *c == '-').collect();
            if KEEP.contains(&core.as_str()) || (core.len() > 1 && core.starts_with("LV")) {
                out.push_str(w);
                cap = false;
                continue;
            }
            let lower = w.to_lowercase();
            let fixed = match lower.as_str() {
                "i" => "I".to_string(),
                x if x.starts_with("i'") => format!("I{}", &w[1..].to_lowercase()),
                "poko" | "poko!" | "poko," => {
                    let mut c = lower.clone();
                    c.replace_range(0..1, "P");
                    c
                }
                _ => lower.clone(),
            };
            if cap {
                let mut chars = fixed.chars();
                let mut done = String::new();
                let mut capped = false;
                for ch in chars.by_ref() {
                    if !capped && ch.is_alphabetic() {
                        done.extend(ch.to_uppercase());
                        capped = true;
                    } else {
                        done.push(ch);
                    }
                }
                out.push_str(&done);
                if capped {
                    cap = false;
                }
            } else {
                out.push_str(&fixed);
            }
            if w.ends_with('.') || w.ends_with('!') || w.ends_with('?') {
                cap = true;
            }
        }
        // a line ending in a heart/star/emoticon also finishes a thought
        let end = line.trim_end();
        if end.ends_with('♥') || end.ends_with('★') || end.ends_with(":3") || end.ends_with(')') || end.ends_with(':') {
            cap = true;
        }
    }
    out
}

/// Rounded rectangle in real pixels: fill, with an outline of thickness `t`.
fn rounded(cv: &mut Canvas, x0: i32, y0: i32, w: i32, h: i32, r: i32, fill: u8, line: u8, t: i32) {
    let inside = |x: i32, y: i32, inset: i32| -> bool {
        let (ax, ay, bx, by) = (x0 + inset, y0 + inset, x0 + w - 1 - inset, y0 + h - 1 - inset);
        if x < ax || y < ay || x > bx || y > by {
            return false;
        }
        let rr = (r - inset).max(0);
        let cx = if x < ax + rr { ax + rr } else if x > bx - rr { bx - rr } else { x };
        let cy = if y < ay + rr { ay + rr } else if y > by - rr { by - rr } else { y };
        let (dx, dy) = ((x - cx) as f32, (y - cy) as f32);
        dx * dx + dy * dy <= (rr as f32 + 0.3).powi(2)
    };
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            if inside(x, y, 0) {
                cv.set_hi(x, y, if inside(x, y, t) { fill } else { line });
            }
        }
    }
}

/// Speech bubble whose tail points at logical (cx, bottom).
#[allow(dead_code)]
pub fn draw_bubble(cv: &mut Canvas, text: &str, cx: i32, bottom: i32) -> (i32, i32, i32, i32) {
    let w = cv.w as i32;
    draw_bubble_ex(cv, text, cx, bottom, None, (1, w - 1))
}

/// Speech bubble, optionally with an accent button row; kept inside the
/// visible span `xr` (real pixels). Returns the bubble rect in real pixels.
pub fn draw_bubble_ex(cv: &mut Canvas, text: &str, cx: i32, bottom: i32, button: Option<&str>, xr: (i32, i32)) -> (i32, i32, i32, i32) {
    let d = cv.d as f32;
    let size = (4.6 * d).max(11.0);
    let lines: Vec<String> = sentence_case(text).lines().map(|l| l.to_string()).collect();
    let (_, lh) = text::metrics(size, Weight::Semibold);
    let lh = lh * 0.98;
    let mut tw = lines.iter().map(|l| text::width(l, size, Weight::Semibold)).fold(0.0, f32::max);
    let bsize = size * 0.92;
    let (btw, bh_row) = match button {
        Some(b) => (text::width(b, bsize, Weight::Semibold), lh * 1.45),
        None => (0.0, 0.0),
    };
    tw = tw.max(btw + 4.0 * d);
    let (padx, pady) = (3.6 * d, 2.2 * d);
    let bw = (tw + padx * 2.0).ceil() as i32;
    let bh = (lh * lines.len() as f32 + pady * 2.0 + bh_row).ceil() as i32;
    let tail = (2.4 * d) as i32;
    let cxp = (cx as f32 * d) as i32;
    let lo = xr.0.max(1);
    let hi = (xr.1.min(cv.w as i32 - 1) - bw).max(lo);
    let x0 = (cxp - bw / 2 - (4.0 * d) as i32).clamp(lo, hi);
    let y0 = (bottom as f32 * d) as i32 - tail - bh;
    let t = (d * 0.6).round().max(1.0) as i32;
    rounded(cv, x0, y0, bw, bh, (3.2 * d) as i32, b'b', b'o', t);
    // tail
    let tx = cxp.clamp(x0 + bw / 5, x0 + bw - bw / 5);
    for j in 0..tail + t {
        let half = ((tail - j) as f32 * 0.7) as i32;
        for i in -half - t..=half + t {
            let inner = i.abs() <= half && j < tail;
            cv.set_hi(tx + i, y0 + bh - t + j, if inner { b'b' } else { b'o' });
        }
    }
    for (i, l) in lines.iter().enumerate() {
        let lw = text::width(l, size, Weight::Semibold);
        let x = x0 as f32 + (bw as f32 - lw) / 2.0;
        let y = y0 as f32 + pady + i as f32 * lh;
        text_px(cv, l, x, y, size, Weight::Semibold, Ink::OnPaper);
    }
    if let Some(b) = button {
        let by = (y0 as f32 + pady + lines.len() as f32 * lh + lh * 0.2) as i32;
        let pw = (btw + 5.0 * d) as i32;
        let px = x0 + (bw - pw) / 2;
        let ph = (lh * 1.1) as i32;
        rounded(cv, px, by, pw, ph, ph / 2, b'A', b'A', 1);
        let (_, blh) = text::metrics(bsize, Weight::Semibold);
        text_px(cv, b, px as f32 + (pw as f32 - btw) / 2.0, by as f32 + (ph as f32 - blh) / 2.0, bsize, Weight::Semibold, Ink::OnAccent);
    }
    (x0, y0, bw, bh)
}

// ---------------------------------------------------------------- vector ink helpers (real pixels)

/// Filled circle with an ink outline; logical coordinates.
pub fn vcircle(cv: &mut Canvas, cx: f32, cy: f32, r: f32, fill: u8, ink: u8) {
    let d = cv.d as f32;
    let (pcx, pcy, pr) = (cx * d, cy * d, r * d);
    let lw = (d * 0.55).max(1.5);
    for y in (pcy - pr - lw - 1.0) as i32..=(pcy + pr + lw + 1.0) as i32 {
        for x in (pcx - pr - lw - 1.0) as i32..=(pcx + pr + lw + 1.0) as i32 {
            let dd = ((x as f32 + 0.5 - pcx).powi(2) + (y as f32 + 0.5 - pcy).powi(2)).sqrt();
            if dd <= pr && fill != b'.' {
                cv.set_hi(x, y, fill);
            }
            if dd > pr - lw * 0.5 && dd <= pr + lw * 0.5 && ink != b'.' {
                cv.set_hi(x, y, ink);
            }
        }
    }
}

fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0);
    ((a.0 + dx * t - p.0).powi(2) + (a.1 + dy * t - p.1).powi(2)).sqrt()
}

/// Filled polygon with an ink outline; logical coordinates.
pub fn vpoly(cv: &mut Canvas, pts: &[(f32, f32)], fill: u8, ink: u8) {
    let d = cv.d as f32;
    let pp: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * d, y * d)).collect();
    let lw = (d * 0.55).max(1.5);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in &pp {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    for y in (y0 - lw - 1.0) as i32..=(y1 + lw + 1.0) as i32 {
        for x in (x0 - lw - 1.0) as i32..=(x1 + lw + 1.0) as i32 {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let mut inside = false;
            let n = pp.len();
            let mut j = n - 1;
            let mut md = f32::MAX;
            for i in 0..n {
                let (xi, yi) = pp[i];
                let (xj, yj) = pp[j];
                if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                md = md.min(seg_dist(p, pp[i], pp[j]));
                j = i;
            }
            if inside && fill != b'.' {
                cv.set_hi(x, y, fill);
            }
            if md <= lw * 0.5 && ink != b'.' {
                cv.set_hi(x, y, ink);
            }
        }
    }
}

/// An ink stroke; logical coordinates, width in logical pixels.
pub fn vline(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), w: f32, col: u8) {
    let d = cv.d as f32;
    let (a, b) = ((a.0 * d, a.1 * d), (b.0 * d, b.1 * d));
    let r = (w * d / 2.0).max(0.75);
    for y in (a.1.min(b.1) - r - 1.0) as i32..=(a.1.max(b.1) + r + 1.0) as i32 {
        for x in (a.0.min(b.0) - r - 1.0) as i32..=(a.0.max(b.0) + r + 1.0) as i32 {
            if seg_dist((x as f32 + 0.5, y as f32 + 0.5), a, b) <= r {
                cv.set_hi(x, y, col);
            }
        }
    }
}

pub fn vheart(cv: &mut Canvas, cx: f32, cy: f32, s: f32, col: u8) {
    vcircle(cv, cx - s * 0.5, cy, s * 0.55, col, INK_CH);
    vcircle(cv, cx + s * 0.5, cy, s * 0.55, col, INK_CH);
    vpoly(cv, &[(cx - s * 1.02, cy + s * 0.15), (cx + s * 1.02, cy + s * 0.15), (cx, cy + s * 1.25)], col, INK_CH);
    vcircle(cv, cx - s * 0.5, cy, s * 0.42, col, b'.');
    vcircle(cv, cx + s * 0.5, cy, s * 0.42, col, b'.');
}

pub fn vstar(cv: &mut Canvas, cx: f32, cy: f32, s: f32, col: u8) {
    vpoly(
        cv,
        &[(cx, cy - s), (cx + s * 0.25, cy - s * 0.25), (cx + s, cy), (cx + s * 0.25, cy + s * 0.25), (cx, cy + s), (cx - s * 0.25, cy + s * 0.25), (cx - s, cy), (cx - s * 0.25, cy - s * 0.25)],
        col,
        INK_CH,
    );
}

pub const INK_CH: u8 = b'O';

pub const MENU_ROW: i32 = 7;

fn menu_label(s: &str) -> String {
    let t = s.trim_end_matches(" >").trim_end_matches('>');
    let mut out = sentence_case(t.trim());
    if s.ends_with('>') {
        out.push_str("  ›");
    }
    out
}

/// Returns (x0, y0, w) of the menu box, in logical pixels.
pub fn menu_box(items: &[String], right: i32, bottom: i32, d: usize) -> (i32, i32, i32) {
    let size = (4.4 * d as f32).max(11.0);
    let tw = items.iter().map(|s| text::width(&menu_label(s), size, Weight::Medium)).fold(0.0, f32::max);
    let w = ((tw + 10.0 * d as f32) / d as f32).ceil() as i32;
    let h = items.len() as i32 * MENU_ROW + 3;
    ((right - w).max(0), (bottom - h).max(0), w)
}

/// A macOS-style context menu.
pub fn draw_menu(cv: &mut Canvas, items: &[String], right: i32, bottom: i32, hover: Option<usize>) {
    let d = cv.d as i32;
    let (x0, y0, w) = menu_box(items, right, bottom, cv.d);
    let h = items.len() as i32 * MENU_ROW + 3;
    let t = ((d as f32) * 0.4).round().max(1.0) as i32;
    rounded(cv, x0 * d, y0 * d, w * d, h * d, (2.6 * d as f32) as i32, b'b', b'o', t);
    let size = (4.4 * d as f32).max(11.0);
    let (_, lh) = text::metrics(size, Weight::Medium);
    for (i, it) in items.iter().enumerate() {
        let ry = (y0 + 1) * d + i as i32 * MENU_ROW * d + d / 2;
        let on = hover == Some(i);
        if on {
            rounded(cv, x0 * d + d, ry, w * d - 2 * d, MENU_ROW * d, (1.6 * d as f32) as i32, b'A', b'A', 0);
        }
        let label = menu_label(it);
        let ty = ry as f32 + (MENU_ROW * d) as f32 / 2.0 - lh / 2.0;
        text_px(cv, &label, (x0 * d) as f32 + 4.0 * d as f32, ty, size, Weight::Medium, if on { Ink::OnAccent } else { Ink::OnPaper });
    }
}

/// Returns the menu item under logical point (x, y).
pub fn menu_hit(items: &[String], right: i32, bottom: i32, x: i32, y: i32, d: usize) -> Option<usize> {
    let (x0, y0, w) = menu_box(items, right, bottom, d);
    if x < x0 || x >= x0 + w || y < y0 + 1 {
        return None;
    }
    let i = (y - y0 - 1) / MENU_ROW;
    if i >= 0 && (i as usize) < items.len() {
        Some(i as usize)
    } else {
        None
    }
}

// ---------------------------------------------------------------- png (preview only)

pub fn png(w: usize, h: usize, rgba_px: &[u8]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, ty: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut td = ty.to_vec();
        td.extend_from_slice(data);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc32(&td).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba_px[y * w * 4..(y + 1) * w * 4]);
    }
    // zlib with stored (uncompressed) deflate blocks
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn canvas_rgba(cv: &Canvas, scale: usize, bg: Option<[u8; 4]>) -> Vec<u8> {
    let (w, h) = (cv.w * scale, cv.h * scale);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut c = rgba(cv.px[(y / scale) * cv.w + x / scale]);
            if c[3] == 0 {
                if let Some(b) = bg {
                    c = b;
                }
            }
            out[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sprite_widths() {
        assert_eq!(sentence_case("HI! I'M POKO ♥\nRIGHT-CLICK ME"), "Hi! I'm Poko ♥\nRight-click me");
        assert_eq!(sentence_case("BOND LV3 OCR"), "Bond LV3 OCR");
        assert_eq!(sentence_case("HELLO FROM YOUR\nTERMINAL! I'M POKO"), "Hello from your\nterminal! I'm Poko");
    }
}
