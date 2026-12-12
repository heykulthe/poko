//! Real, anti-aliased text. Linux uses the bundled Inter Display (OFL), macOS the
//! system San Francisco font. Glyphs are rasterised once and cached.

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
}

struct Fonts {
    regular: Font,
    medium: Font,
    semibold: Font,
    /// variable system font without weight instances: fake the heavier weights
    fake_bold: bool,
}

static REGULAR: &[u8] = include_bytes!("../assets/fonts/InterDisplay-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../assets/fonts/InterDisplay-Medium.ttf");
static SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf");

fn load(bytes: &[u8]) -> Option<Font> {
    Font::from_bytes(bytes.to_vec(), FontSettings { scale: 40.0, ..FontSettings::default() }).ok()
}

fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(|| {
        if cfg!(target_os = "macos") {
            for p in ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/SFNSText.ttf"] {
                if let Some(f) = std::fs::read(p).ok().and_then(|b| load(&b)) {
                    let f2 = std::fs::read(p).ok().and_then(|b| load(&b)).unwrap();
                    let f3 = std::fs::read(p).ok().and_then(|b| load(&b)).unwrap();
                    return Fonts { regular: f, medium: f2, semibold: f3, fake_bold: true };
                }
            }
        }
        Fonts {
            regular: load(REGULAR).expect("bundled font"),
            medium: load(MEDIUM).expect("bundled font"),
            semibold: load(SEMIBOLD).expect("bundled font"),
            fake_bold: false,
        }
    })
}

fn font(w: Weight) -> &'static Font {
    let f = fonts();
    match w {
        Weight::Regular => &f.regular,
        Weight::Medium => &f.medium,
        Weight::Semibold => &f.semibold,
    }
}

type Glyph = (fontdue::Metrics, Vec<u8>);

fn glyph(c: char, px: f32, w: Weight) -> std::sync::MutexGuard<'static, HashMap<(char, u32, Weight), Glyph>> {
    static CACHE: OnceLock<Mutex<HashMap<(char, u32, Weight), Glyph>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    let key = (c, (px * 4.0) as u32, w);
    if !cache.contains_key(&key) {
        if cache.len() > 1500 {
            cache.clear();
        }
        let (m, mut bmp) = font(w).rasterize(c, px);
        if fonts().fake_bold && w != Weight::Regular {
            // smear horizontally for a medium/semibold feel
            let k = if w == Weight::Semibold { 0.85 } else { 0.5 };
            for row in bmp.chunks_mut(m.width.max(1)) {
                for x in (1..row.len()).rev() {
                    row[x] = row[x].max((row[x - 1] as f32 * k) as u8);
                }
            }
        }
        cache.insert(key, (m, bmp));
    }
    cache
}

/// Ascent and line height in pixels.
pub fn metrics(px: f32, w: Weight) -> (f32, f32) {
    match font(w).horizontal_line_metrics(px) {
        Some(m) => (m.ascent, m.new_line_size),
        None => (px * 0.8, px * 1.2),
    }
}

pub fn width(s: &str, px: f32, w: Weight) -> f32 {
    let f = font(w);
    let mut x = 0.0;
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if let Some(p) = prev {
            x += f.horizontal_kern(p, c, px).unwrap_or(0.0);
        }
        x += f.metrics(c, px).advance_width;
        prev = Some(c);
    }
    x
}

/// Draw `s` with its top-left at (x, y); `put(px, py, coverage 0..=255)`.
pub fn draw(s: &str, x: f32, y: f32, px: f32, w: Weight, mut put: impl FnMut(i32, i32, u8)) {
    let f = font(w);
    let (ascent, _) = metrics(px, w);
    let base = y + ascent;
    let mut pen = x;
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if let Some(p) = prev {
            pen += f.horizontal_kern(p, c, px).unwrap_or(0.0);
        }
        let cache = glyph(c, px, w);
        let (m, bmp) = &cache[&(c, (px * 4.0) as u32, w)];
        let gx = (pen + m.xmin as f32).round() as i32;
        let gy = (base - m.height as f32 - m.ymin as f32).round() as i32;
        for j in 0..m.height {
            for i in 0..m.width {
                let cov = bmp[j * m.width + i];
                if cov > 0 {
                    put(gx + i as i32, gy + j as i32, cov);
                }
            }
        }
        pen += m.advance_width;
        drop(cache);
        prev = Some(c);
    }
}

/// Whether the UI font can draw this character (emoji usually can't).
pub fn has_glyph(c: char) -> bool {
    c.is_whitespace() || font(Weight::Medium).lookup_glyph_index(c) != 0
}

#[cfg(test)]
mod glyph_probe {
    #[test]
    #[ignore]
    fn probe() {
        let s = "✔✖›▸★♥✨🐾💭↩✓✗⌨👀🔍🌐🩺✍📦🛠😿🙅·…—→←↑↓●○◆♪";
        let ok: String = s.chars().filter(|&c| super::has_glyph(c)).collect();
        let no: String = s.chars().filter(|&c| !super::has_glyph(c)).collect();
        eprintln!("HAS: {ok}\nMISSING: {no}");
    }
}
