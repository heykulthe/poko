//! Poko's profile pictures: her real face (rendered from the rig in her
//! current coat, species and outfit) in a soft round badge, with a handful of
//! expressions. Used by the chat, notifications and app icons. Cached.

use crate::art::{self, Canvas};
use crate::cat::{self, Body, Ears, Eyes, Mouth, Pose};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Neutral,
    Happy,
    Thinking,
    Talking,
    Sad,
    Sleepy,
    Surprised,
    Love,
}

/// A square ARGB image (0xAARRGGBB, straight alpha).
#[derive(Clone)]
pub struct Pfp {
    pub size: usize,
    pub px: Vec<u32>,
}

fn pose_for(face: Face, wear: cat::Wear, pack: u8, dog: bool) -> Pose {
    let mut p = Pose { body: Body::Sit, facing: 1, wear, pack, dog, ..Pose::default() };
    let (e, m, ears, tilt) = match face {
        Face::Neutral => (Eyes::Open, Mouth::Small, Ears::Up, 0.0),
        Face::Happy => (Eyes::Happy, Mouth::Smile, Ears::Up, 0.0),
        Face::Thinking => (Eyes::LookR, Mouth::Small, Ears::Twitch, 0.14),
        Face::Talking => (Eyes::Open, Mouth::Open, Ears::Up, 0.0),
        Face::Sad => (Eyes::Plead, Mouth::Flat, Ears::Flat, -0.08),
        Face::Sleepy => (Eyes::Sleep, Mouth::Small, Ears::Flat, 0.0),
        Face::Surprised => (Eyes::Wide, Mouth::O, Ears::Up, 0.0),
        Face::Love => (Eyes::Heart, Mouth::Smile, Ears::Up, 0.06),
    };
    p.eyes = e;
    p.mouth = m;
    p.ears = ears;
    p.tilt = tilt;
    p.blush = matches!(face, Face::Happy | Face::Love);
    p
}

type Key = (Face, usize, u8, u32, bool, bool, String, u8, bool);

fn cache() -> &'static Mutex<HashMap<Key, Pfp>> {
    static C: OnceLock<Mutex<HashMap<Key, Pfp>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Poko's face at `size` px, for her current look (`wear` = her outfit).
pub fn poko(face: Face, size: usize, wear: cat::Wear, pack: u8) -> Pfp {
    badge(face, size, wear, pack, false)
}

/// Her app icon: the face on a rounded-square tile (macOS-style squircle with margin).
pub fn app_icon(size: usize, wear: cat::Wear, pack: u8) -> Pfp {
    badge(Face::Happy, size, wear, pack, true)
}

fn badge(face: Face, size: usize, wear: cat::Wear, pack: u8, tile: bool) -> Pfp {
    let size = size.clamp(8, 1024);
    let key: Key = (face, size, art::coat(), art::custom_key(), art::is_dog(), art::is_comic(), wear.key().to_string(), pack, tile);
    if let Some(p) = cache().lock().unwrap().get(&key) {
        return p.clone();
    }
    let pfp = render(face, size, wear, pack, tile);
    let mut c = cache().lock().unwrap();
    if c.len() > 64 {
        c.clear();
    }
    c.insert(key, pfp.clone());
    pfp
}

fn render(face: Face, size: usize, wear: cat::Wear, pack: u8, tile: bool) -> Pfp {
    // render big enough to supersample 2x, then box-filter down
    let pose = pose_for(face, wear, pack, art::is_dog());
    let (lw, lh, cx, ground) = (80usize, 90usize, 40i32, 86i32);
    // first pass at d=1 just to find where the head lands
    let mut probe = Canvas::new(lw, lh, 1);
    let head = cat::draw(&mut probe, &pose, cx, ground);
    let half = ((head.y - head.top).max(12) as f32 * 1.12 + 3.0).ceil();
    let d = ((size as f32 * 2.0) / (half * 2.0)).ceil().max(1.0) as usize;
    let mut cv = Canvas::new(lw, lh, d);
    let head = cat::draw(&mut cv, &pose, cx, ground);
    // crop a square around the face (a little above centre: ears and hats)
    let cxp = (head.x as f32 + 0.5) * d as f32;
    let cyp = (head.y as f32 - half * 0.18) * d as f32;
    let side = half * 2.0 * d as f32 * if tile { 1.14 } else { 1.0 };
    let (x0, y0) = (cxp - side / 2.0, cyp - side / 2.0);
    let mut px = vec![0u32; size * size];
    let r = size as f32 / 2.0;
    // badge background: a warm vertical gradient
    let (top, bot) = if art::is_dog() { ([0xff, 0xf1, 0xd9], [0xff, 0xd8, 0xa8]) } else { ([0xff, 0xf0, 0xe0], [0xff, 0xcf, 0xa3]) };
    for y in 0..size {
        for x in 0..size {
            // coverage of the badge shape (anti-aliased edge)
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let cov = if tile {
                // superellipse |x|^5 + |y|^5 = 1 inside a ~9% margin
                let rr = r * 0.90;
                let f = ((dx.abs() / rr).powi(5) + (dy.abs() / rr).powi(5)).powf(0.2);
                ((1.0 - f) * rr + 0.5).clamp(0.0, 1.0)
            } else {
                (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
            };
            if cov <= 0.0 {
                continue;
            }
            let t = y as f32 / size as f32;
            let mut acc = [0f32; 3];
            for (i, c) in acc.iter_mut().enumerate() {
                *c = top[i] as f32 * (1.0 - t) + bot[i] as f32 * t;
            }
            // box-filter the face pixels covering this output pixel
            let (sx0, sy0) = (x0 + x as f32 * side / size as f32, y0 + y as f32 * side / size as f32);
            let step = side / size as f32;
            let n = step.ceil().max(1.0) as usize;
            let (mut sum, mut hit) = ([0f32; 3], 0f32);
            for j in 0..n {
                for i in 0..n {
                    let (sx, sy) = ((sx0 + (i as f32 + 0.5) * step / n as f32) as i32, (sy0 + (j as f32 + 0.5) * step / n as f32) as i32);
                    if sx < 0 || sy < 0 || sx as usize >= cv.w || sy as usize >= cv.h {
                        continue;
                    }
                    let c = art::rgba(cv.px[sy as usize * cv.w + sx as usize]);
                    if c[3] > 0 {
                        for k in 0..3 {
                            sum[k] += c[k] as f32;
                        }
                        hit += 1.0;
                    }
                }
            }
            let a = hit / (n * n) as f32;
            if hit > 0.0 {
                for k in 0..3 {
                    acc[k] = acc[k] * (1.0 - a) + sum[k] / hit * a;
                }
            }
            let alpha = (cov * 255.0) as u32;
            px[y * size + x] = alpha << 24 | (acc[0] as u32) << 16 | (acc[1] as u32) << 8 | acc[2] as u32;
        }
    }
    Pfp { size, px }
}

/// PNG bytes (for notification icons, app icons).
pub fn png(p: &Pfp) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(p.px.len() * 4);
    for &v in &p.px {
        rgba.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8]);
    }
    art::png(p.size, p.size, &rgba)
}

/// A PNG of her face in the cache folder (for notify-send -i); path if written.
pub fn icon_file(face: Face, size: usize, wear: cat::Wear, pack: u8) -> Option<std::path::PathBuf> {
    let dir = crate::store::cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join(format!("pfp-{face:?}-{size}-{}-{}-{pack}.png", art::coat(), if art::is_dog() { "dog" } else { "cat" }).to_lowercase());
    if !f.exists() {
        std::fs::write(&f, png(&poko(face, size, wear, pack))).ok()?;
    }
    Some(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn faces_render_round_and_differ() {
        let a = poko(Face::Happy, 64, cat::Wear::None, 0);
        let b = poko(Face::Sad, 64, cat::Wear::None, 0);
        assert_eq!(a.px.len(), 64 * 64);
        assert_eq!(a.px[0] >> 24, 0, "corners are transparent");
        assert_eq!(a.px[32 * 64 + 32] >> 24, 255, "centre is opaque");
        assert_ne!(a.px, b.px, "expressions look different");
        if let Some(path) = std::env::var_os("POKO_PFP_PNG") {
            // POKO_PFP_PNG=/tmp/pfp.png cargo test pfp -- writes a sheet of all faces
            let faces = [Face::Neutral, Face::Happy, Face::Thinking, Face::Talking, Face::Sad, Face::Sleepy, Face::Surprised, Face::Love];
            let s = 128;
            let mut rgba = vec![255u8; s * faces.len() * s * 4];
            for (i, f) in faces.iter().enumerate() {
                let p = poko(*f, s, cat::Wear::None, 0);
                for y in 0..s {
                    for x in 0..s {
                        let v = p.px[y * s + x];
                        let a = (v >> 24) as f32 / 255.0;
                        let o = (y * s * faces.len() + i * s + x) * 4;
                        for (k, sh) in [16, 8, 0].iter().enumerate() {
                            rgba[o + k] = (((v >> sh) & 0xff) as f32 * a + 255.0 * (1.0 - a)) as u8;
                        }
                    }
                }
            }
            std::fs::write(path, art::png(s * faces.len(), s, &rgba)).unwrap();
        }
    }
}
