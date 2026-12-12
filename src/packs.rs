//! Outfit packs: full looks (clothing + accessories), from the user's concept
//! sheet. Clothing is a material override per body region (torso, sleeves,
//! trousers/robe, gloves, boots) with per-pixel patterns; accessories are rig
//! shapes (outlined and shaded like fur). Each pack owns 7 palette bytes in
//! the free byte ranges 0xB0-0xFF and 0x01-0x20 (0x80-0xAF are text ramps),
//! so nothing global changes.

use super::{cap, ell, poly, tube, Mat, Part, Rig, Shape, View, P};
use crate::art::Canvas;

/// (key, name)
pub const PACKS: [(&str, &str); 16] = [
    ("cyber", "Cyber Runner"),
    ("hacker", "Hacker Hoodie"),
    ("samurai", "Oni Samurai"),
    ("street", "Streetwear"),
    ("cosmic", "Cosmic Wizard"),
    ("plague", "Plague Doctor"),
    ("priest", "Sun Priest"),
    ("sorcerer", "Shadow Sorcerer"),
    ("astronaut", "Astronaut"),
    ("mechanic", "Mechanic"),
    ("diver", "Deep-Sea Diver"),
    ("pirate", "Pirate Captain"),
    ("ronin", "Ronin"),
    ("vampire", "Vampire"),
    ("punk", "Punk King"),
    ("hazmat", "Hazmat"),
];

/// 0 base, 1 shade, 2 trim, 3 accent, 4 dark, 5 extra, 6 extra2.
const PAL: [[u32; 7]; 16] = [
    [0x1f2430, 0x151821, 0x35f0e6, 0x7af5ff, 0x0d0f14, 0x5cf2c8, 0x2b3a44],
    [0x1f3a2a, 0x152a1e, 0x39ff7a, 0x2b4a36, 0x1a1d1a, 0xd9b26b, 0x24402f],
    [0x2a2433, 0x1c1823, 0xff3d9a, 0x5a2a55, 0x141018, 0xd9342b, 0xf5f0e8],
    [0x67b8ff, 0x3f8fe0, 0xbfe3ff, 0xffffff, 0x2f4a7a, 0xffb21a, 0x8a94a6],
    [0x2b2a6e, 0x1f1d52, 0xe8c15a, 0xfff3b0, 0x15143a, 0x9b7bff, 0xff9f6b],
    [0x4a3a2c, 0x35291f, 0x7a6450, 0x8fd36b, 0x231a13, 0xe8dfcc, 0xb36bd9],
    [0xf7efd9, 0xe2d6b4, 0xe8b43a, 0xfff7c2, 0xcfa64a, 0xffd65a, 0xffffff],
    [0x3b2752, 0x281a3a, 0x6b4a8f, 0xc06bff, 0x1a1124, 0x2a1f33, 0x8a5ad6],
    [0xf4f6f8, 0xd2d8de, 0xd8343a, 0x3a6ad8, 0x9aa4ad, 0xff8a1f, 0x2c2f35],
    [0x6b7a4a, 0x55623a, 0x8a6a3a, 0xc9c9c9, 0x4a3b2a, 0xb07a3a, 0x5a3b22],
    [0xb38a5a, 0x93704a, 0x7a4f25, 0x3fe0d0, 0x5a3f22, 0xc8783a, 0xe9b066],
    [0x7a2230, 0x5c1923, 0xe0b44a, 0xf3ead9, 0x3a2218, 0x3b2a20, 0xc8902e],
    [0x2d3c6e, 0x223058, 0xb8402e, 0xe8e0c8, 0x3a2a20, 0xd7b97a, 0xb89a5a],
    [0x1e1a22, 0x141116, 0x9a1c2c, 0xf2ede4, 0x0e0c10, 0x3a2a44, 0x6b1a24],
    [0x222024, 0x161518, 0xc8ccd2, 0xff5a1f, 0x0f0e10, 0xffcf4a, 0xd94a2a],
    [0xffd21f, 0xe0b20e, 0x2a2a2a, 0x7fe05a, 0x3a3a3a, 0xffd21f, 0x9ad7ff],
];

pub fn color(c: u8) -> Option<u32> {
    let i = match c {
        0xB0..=0xFF => (c - 0xB0) as usize,
        0x01..=0x20 => 80 + (c - 0x01) as usize,
        _ => return None,
    };
    PAL.get(i / 7).map(|p| p[i % 7])
}

/// The palette byte for slot `i` of pack `pack` (1-based).
fn pb(pack: u8, i: u8) -> u8 {
    let idx = (pack - 1) as usize * 7 + i as usize;
    if idx < 80 {
        0xB0 + idx as u8
    } else {
        0x01 + (idx - 80) as u8
    }
}

pub fn key_of(pack: u8) -> &'static str {
    PACKS.get((pack as usize).wrapping_sub(1)).map(|p| p.0).unwrap_or("none")
}

pub fn from_key(k: &str) -> u8 {
    PACKS.iter().position(|p| p.0 == k).map(|i| i as u8 + 1).unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq)]
enum Low {
    /// trousers in the dark colour
    Pants,
    /// a long robe / coat / suit in the base colour, all the way down
    Robe,
}

struct Look {
    low: Low,
    /// paws: gloves (palette slot) or bare fur
    gloves: Option<u8>,
    boots: Option<u8>,
    /// white chest shows as a shirt (slot), or the top is closed
    shirt: Option<u8>,
}

fn look(pack: u8) -> Look {
    let l = |low, gloves, boots, shirt| Look { low, gloves, boots, shirt };
    match pack {
        1 => l(Low::Pants, None, Some(4), None),           // cyber
        2 => l(Low::Pants, None, Some(4), None),           // hacker hoodie
        3 => l(Low::Pants, None, Some(4), None),           // oni samurai
        4 => l(Low::Pants, None, Some(6), Some(3)),        // streetwear
        5 => l(Low::Robe, None, None, None),               // cosmic wizard
        6 => l(Low::Robe, Some(4), Some(4), None),         // plague doctor
        7 => l(Low::Robe, None, None, None),               // sun priest
        8 => l(Low::Robe, None, None, None),               // shadow sorcerer
        9 => l(Low::Robe, Some(4), Some(4), None),         // astronaut
        10 => l(Low::Robe, Some(4), Some(4), None),        // mechanic
        11 => l(Low::Robe, Some(4), Some(4), None),        // diver
        12 => l(Low::Pants, None, Some(4), Some(3)),       // pirate
        13 => l(Low::Robe, None, None, Some(3)),           // ronin
        14 => l(Low::Pants, Some(3), Some(4), Some(3)),    // vampire
        15 => l(Low::Pants, None, Some(4), None),          // punk king
        _ => l(Low::Robe, Some(4), Some(4), None),         // hazmat
    }
}

fn hash(x: f32, y: f32) -> u32 {
    let (a, b) = ((x.floor() as i32) as u32, (y.floor() as i32) as u32);
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h.wrapping_mul(0xc2b2_ae35)
}

/// Clothing colour for one fur pixel, or None (fur shows).
/// `g` = body group, `paw` = the part is a paw/foot ellipse.
pub fn cloth(pack: u8, g: u8, paw: bool, white: bool, x: f32, y: f32, tone: u8) -> Option<u8> {
    if pack == 0 || pack > 16 {
        return None;
    }
    let lk = look(pack);
    let base = if tone >= 2 { pb(pack, 1) } else { pb(pack, 0) };
    let p = |i| Some(pb(pack, i));
    match g {
        // torso
        2 => {
            if paw || (white && y > -3.0) {
                // sitting hind toes peeking out
                return lk.boots.and_then(p).or(if lk.low == Low::Robe { Some(base) } else { None });
            }
            if white {
                if let Some(s) = lk.shirt {
                    return p(s);
                }
            }
            top_pattern(pack, x, y, tone).or(Some(base))
        }
        // front legs: sleeves, gloves
        3 | 4 => {
            if paw {
                lk.gloves.and_then(p)
            } else {
                Some(base)
            }
        }
        // hind legs: trousers or robe, boots
        6..=8 => {
            if paw {
                lk.boots.and_then(p)
            } else if lk.low == Low::Robe {
                hem(pack, y).or(Some(base))
            } else {
                Some(if tone >= 2 { pb(pack, 4) } else { pb(pack, 4) })
            }
        }
        _ => None,
    }
}

fn hem(pack: u8, y: f32) -> Option<u8> {
    match pack {
        5 | 7 if y > -2.2 => Some(pb(pack, 2)),
        _ => None,
    }
}

fn top_pattern(pack: u8, x: f32, y: f32, tone: u8) -> Option<u8> {
    let p = |i| Some(pb(pack, i));
    let band = |a: f32, b: f32| y > a && y < b;
    match pack {
        // neon seams on a black jacket
        1 => {
            if (x.abs() - 2.0).abs() < 0.35 || ((x * 0.6 + y * 0.4).rem_euclid(7.0) < 0.35 && y < -6.0) {
                p(2)
            } else if band(-8.0, -6.8) {
                p(4)
            } else {
                None
            }
        }
        // hoodie: front pocket, neon drawstrings
        2 => {
            if band(-9.0, -4.5) && x.abs() < 5.0 {
                if band(-9.0, -8.4) || (x.abs() - 5.0).abs() < 0.4 { p(2) } else { p(3) }
            } else if (x.abs() - 1.6).abs() < 0.28 && band(-19.0, -12.0) {
                p(2)
            } else {
                None
            }
        }
        // armour plates with pink trim, purple obi
        3 => {
            if band(-8.5, -6.0) {
                p(3)
            } else if y.rem_euclid(3.2) < 0.55 {
                p(2)
            } else {
                None
            }
        }
        // puffer: quilt lines
        4 => (y.rem_euclid(2.6) < 0.5).then(|| if tone >= 2 { pb(pack, 1) } else { pb(pack, 2) }),
        // starry robe with a gold clasp
        5 => {
            if x.abs() < 1.2 && band(-19.0, -16.5) {
                p(2)
            } else if hash(x * 0.9, y * 0.9) % 23 == 0 {
                p(3)
            } else {
                None
            }
        }
        // leather coat with a bandolier of potions
        6 => {
            let d = (x + y * 0.55 + 4.0).abs();
            if d < 0.9 {
                if hash(x * 0.7, y * 0.7) % 3 == 0 { p(if x > 0.0 { 6 } else { 3 }) } else { p(2) }
            } else if band(-7.6, -6.4) {
                p(4)
            } else {
                None
            }
        }
        // priest robe: gold centre band and sash
        7 => {
            if x.abs() < 1.5 || band(-9.0, -7.4) {
                p(2)
            } else if (x * x + (y + 13.0) * (y + 13.0)) < 1.6 {
                p(4)
            } else {
                None
            }
        }
        // sorcerer: glowing eye gem, ragged dark folds
        8 => {
            if x * x + (y + 15.5) * (y + 15.5) < 1.4 {
                p(3)
            } else if ((x * 1.3).sin() * 1.5 + y).rem_euclid(5.0) < 0.5 {
                p(1)
            } else {
                None
            }
        }
        // astronaut: red stripes, blue patch, grey belt
        9 => {
            if band(-8.0, -6.6) {
                p(4)
            } else if (x - y * 0.3 + 30.0).rem_euclid(9.0) < 0.8 {
                p(2)
            } else if (x + 3.5).powi(2) + (y + 15.0).powi(2) < 1.6 {
                p(3)
            } else {
                None
            }
        }
        // overalls: bib straps, tool belt, pocket
        10 => {
            if (x.abs() - 3.2).abs() < 0.55 && y < -12.0 {
                p(1)
            } else if band(-7.8, -6.2) {
                p(2)
            } else if x.abs() < 2.5 && band(-12.0, -9.5) {
                p(1)
            } else {
                None
            }
        }
        // diver: brass belt, teal glow line
        11 => {
            if band(-8.0, -6.4) {
                p(2)
            } else if x.abs() < 0.35 {
                p(3)
            } else {
                None
            }
        }
        // pirate coat: gold buttons, dark belt
        12 => {
            if band(-7.8, -6.4) {
                p(4)
            } else if (x.abs() - 3.2).abs() < 0.45 && y.rem_euclid(2.6) < 0.7 {
                p(2)
            } else {
                None
            }
        }
        // kimono: white V collar, red obi
        13 => {
            if band(-9.0, -6.5) {
                p(2)
            } else if y < -9.0 && (x.abs() - (y + 21.0).max(0.0) * 0.35).abs() < 0.7 {
                p(3)
            } else {
                None
            }
        }
        // vampire: red waistcoat under the black coat
        14 => (x.abs() < 3.6 && y < -6.0).then(|| pb(pack, 2)),
        // punk: studs on the shoulders
        15 => (y < -13.5 && x.rem_euclid(2.2) < 0.7 && y.rem_euclid(2.2) < 0.7).then(|| pb(pack, 2)),
        // hazmat: black tape bands
        _ => (band(-8.2, -6.4) || band(-15.0, -14.0)).then(|| pb(pack, 2)),
    }
}

/// Accessories, as rig parts (they get outlines and shading like fur).
pub(super) fn add(r: &mut Rig, pack: u8) {
    if pack == 0 || pack > 16 {
        return;
    }
    let ((hx0, hy), front, k) = r.head;
    let hx = if front { hx0 } else { hx0 - 1.5 };
    let s = |dx: f32, dy: f32| (hx + dx * k, hy + dy * k);
    // hoods and helmets frame the face, which sits forward in the side view
    let rc = |dy: f32| if front { (hx0, hy + dy * k) } else { (hx0 + 2.6 * k, hy + dy * k) };
    let g = 9;
    let c = |i: u8| pb(pack, i);
    let sol = |i: u8, j: u8| Mat::Solid(pb(pack, i), pb(pack, j));
    // things that go behind her (wings, jetpack, a high collar)
    let mut behind: Vec<Part> = Vec::new();
    let mut push_behind = |sh: Shape, m: Mat| behind.push(Part { s: sh, g, m, far: false, sharp: false });
    match pack {
        1 => {
            // visor goggles pushed up on the forehead
            r.add(cap(s(-11.5, -8.0), s(11.5, -8.0), 1.0 * k, 1.0 * k), g, sol(4, 4));
            r.add(ell(s(0.0, -8.6), (8.6 * k, 2.9 * k)), g, sol(5, 6));
        }
        2 => {
            // hood up, with little cat ears
            r.add(Shape::Ring { c: rc(-1.0), ro: 15.8 * k, ri: 11.6 * k }, g, sol(0, 1));
            for sx in [-1.0f32, 1.0] {
                r.add(poly(&[s(sx * 5.0, -14.0), s(sx * 11.5, -12.0), s(sx * 10.0, -20.0)]), g, sol(0, 1));
            }
        }
        3 => {
            // headband, oni mask on the side, katana on the back
            push_behind(cap(s(-14.0, 25.0), s(17.0, -8.0), 0.8 * k, 0.8 * k), Mat::Solid(c(4), c(4)));
            push_behind(cap(s(13.5, -4.5), s(17.5, -8.5), 1.15 * k, 1.15 * k), Mat::Solid(c(2), c(3)));
            r.add(cap(s(-11.5, -6.5), s(11.5, -6.5), 1.1 * k, 1.1 * k), g, sol(4, 4));
            r.add(ell(s(10.0, -9.0), (4.3 * k, 5.0 * k)), g, sol(5, 5));
            r.add(poly(&[s(7.6, -12.5), s(8.6, -16.5), s(9.6, -13.0)]), g, sol(6, 6));
            r.add(poly(&[s(11.0, -13.0), s(12.6, -16.5), s(12.8, -12.0)]), g, sol(6, 6));
        }
        4 => {
            // headphones resting round the neck
            r.add(cap(s(-7.0, 11.0), s(7.0, 11.0), 0.8 * k, 0.8 * k), g, sol(6, 6));
            r.add(ell(s(-8.0, 10.5), (2.4 * k, 2.8 * k)), g, sol(6, 6));
            r.add(ell(s(8.0, 10.5), (2.4 * k, 2.8 * k)), g, sol(6, 6));
        }
        5 => {
            // orbit ring and two little planets
            r.add(tube([s(-17.0, 21.0), s(-8.0, 13.5), s(8.0, 13.5), s(17.0, 18.0)], 0.35 * k, 0.35 * k, 0.0), g, sol(2, 2));
            r.add(ell(s(-16.5, 20.0), (2.3 * k, 2.3 * k)), g, sol(5, 5));
            r.add(ell(s(16.5, 17.0), (1.7 * k, 1.7 * k)), g, sol(6, 6));
        }
        6 => {
            // bone beak mask pushed up on the forehead, strap
            r.add(cap(s(-11.0, -6.8), s(11.0, -6.8), 0.8 * k, 0.8 * k), g, sol(4, 4));
            r.add(ell(s(1.5, -9.0), (6.5 * k, 4.0 * k)), g, sol(5, 5));
            r.add(poly(&[s(5.5, -10.5), s(6.5, -6.6), s(17.5, -2.5)]), g, sol(5, 5));
            r.add(Shape::Ring { c: s(-1.5, -9.4), ro: 1.6 * k, ri: 0.9 * k }, g, Mat::Solid(c(4), c(4)));
            r.add(Shape::Ring { c: s(3.2, -9.4), ro: 1.6 * k, ri: 0.9 * k }, g, Mat::Solid(c(4), c(4)));
        }
        7 => {
            // halo with little sun rays
            r.add(Shape::Ring { c: s(0.0, -18.8), ro: 5.2 * k, ri: 4.0 * k }, g, sol(5, 5));
            for i in 0..5 {
                let a = std::f32::consts::PI * (0.15 + i as f32 * 0.175);
                let (cx, cy) = (-a.cos(), -a.sin());
                r.add(cap(s(cx * 6.2, -18.8 + cy * 6.2), s(cx * 8.2, -18.8 + cy * 8.2), 0.3 * k, 0.3 * k), g, sol(5, 5));
            }
        }
        8 => {
            // dark hood and curling horns
            r.add(Shape::Ring { c: rc(-1.0), ro: 15.8 * k, ri: 11.4 * k }, g, sol(0, 1));
            for sx in [-1.0f32, 1.0] {
                r.add(tube([s(sx * 6.0, -13.0), s(sx * 10.0, -17.0), s(sx * 13.0, -21.0), s(sx * 9.5, -25.0)], 1.7 * k, 0.4 * k, 0.0), g, sol(5, 5));
            }
        }
        9 => {
            // headset with a mic; jetpack on the back
            push_behind(cap(s(-9.0, 10.0), s(-9.0, 21.0), 2.6 * k, 2.6 * k), Mat::Solid(c(0), c(1)));
            push_behind(cap(s(9.0, 10.0), s(9.0, 21.0), 2.6 * k, 2.6 * k), Mat::Solid(c(0), c(1)));
            r.add(ell(s(11.5, -2.0), (2.0 * k, 2.7 * k)), g, sol(6, 6));
            r.add(cap(s(11.5, -1.0), s(6.0, 5.5), 0.45 * k, 0.45 * k), g, sol(6, 6));
            r.add(ell(s(5.5, 5.6), (0.9 * k, 0.9 * k)), g, sol(6, 6));
        }
        10 => {
            // brass goggles up top, a big wrench in paw
            r.add(cap(s(-11.0, -7.5), s(11.0, -7.5), 0.9 * k, 0.9 * k), g, sol(6, 6));
            r.add(ell(s(-4.5, -8.5), (3.1 * k, 2.8 * k)), g, sol(5, 5));
            r.add(ell(s(4.5, -8.5), (3.1 * k, 2.8 * k)), g, sol(5, 5));
            r.add(cap(s(12.0, 22.0), s(16.0, 10.0), 1.0 * k, 0.9 * k), g, Mat::Solid(c(3), c(3)));
            r.add(Shape::Ring { c: s(16.5, 8.5), ro: 2.4 * k, ri: 1.1 * k }, g, Mat::Solid(c(3), c(3)));
        }
        11 => {
            // copper diving helmet with brass bolts (face shows through the porthole)
            r.add(Shape::Ring { c: rc(0.5), ro: 16.6 * k, ri: 11.6 * k }, g, sol(5, 6));
            r.add(ell(s(0.0, -16.5), (5.5 * k, 2.6 * k)), g, sol(5, 6));
            for i in 0..6 {
                let a = i as f32 * 1.047 + 0.52;
                let c0 = rc(0.5);
                r.add(ell((c0.0 + a.cos() * 14.2 * k, c0.1 + a.sin() * 14.2 * k), (1.0 * k, 1.0 * k)), g, sol(6, 6));
            }
        }
        12 => {
            // tricorn with gold trim and a little gear
            r.add(poly(&[s(-15.0, -6.5), s(15.0, -6.5), s(10.0, -12.5), s(0.0, -19.0), s(-10.0, -12.5)]), g, sol(5, 5));
            r.add(cap(s(-14.5, -6.8), s(14.5, -6.8), 0.6 * k, 0.6 * k), g, sol(6, 6));
            r.add(Shape::Ring { c: s(8.0, -11.5), ro: 1.8 * k, ri: 0.8 * k }, g, sol(6, 6));
        }
        13 => {
            // wide straw hat
            r.add(poly(&[s(-19.0, -5.5), s(19.0, -5.5), s(0.0, -18.0)]), g, sol(5, 6));
            r.add(cap(s(-19.0, -5.5), s(19.0, -5.5), 0.7 * k, 0.7 * k), g, sol(6, 6));
        }
        14 => {
            // bat wings and a high red-lined collar
            for sx in [-1.0f32, 1.0] {
                push_behind(poly(&[s(sx * 5.0, 8.0), s(sx * 20.0, -4.0), s(sx * 18.0, 3.0), s(sx * 23.0, 6.0), s(sx * 16.0, 9.0), s(sx * 15.0, 15.0)]), Mat::Solid(c(5), c(5)));
            }
            push_behind(poly(&[s(-11.0, 12.0), s(-13.0, -2.0), s(-5.0, 6.0), s(5.0, 6.0), s(13.0, -2.0), s(11.0, 12.0)]), Mat::Solid(c(6), c(2)));
        }
        15 => {
            // the crown
            r.add(poly(&[s(-6.5, -9.0), s(6.5, -9.0), s(7.0, -15.5), s(3.6, -12.3), s(0.0, -17.0), s(-3.6, -12.3), s(-7.0, -15.5)]), g, sol(5, 5));
            r.add(ell(s(0.0, -11.2), (1.0 * k, 1.0 * k)), g, sol(6, 6));
        }
        _ => {
            // yellow hood with the face showing through
            r.add(Shape::Ring { c: rc(-0.5), ro: 16.0 * k, ri: 11.6 * k }, g, sol(5, 1));
            r.add(cap(s(10.0, 16.0), s(10.0, 22.0), 1.4 * k, 1.4 * k), g, sol(3, 3));
        }
    }
    if !behind.is_empty() {
        for (i, p) in behind.into_iter().enumerate() {
            r.parts.insert(i, p);
        }
    }
}

/// Eye-level things drawn after the face (glasses, shades, a monocle).
/// `s` maps head-relative offsets to rig coordinates (with head tilt).
pub(super) fn face_overlay(cv: &mut Canvas, v: &View, pack: u8, s: &dyn Fn(f32, f32) -> P, k: f32, dog: bool) {
    let ex = if dog { 5.6 } else { 6.0 };
    let ey = if dog { 0.2 } else { 0.8 };
    let ink = crate::art::INK_CH;
    match pack {
        2 => {
            // round gold glasses
            for sx in [-1.0f32, 1.0] {
                v.fill(cv, &Shape::Ring { c: s(sx * ex, ey), ro: 3.8 * k, ri: 2.9 * k }, pb(pack, 5));
            }
            v.line(cv, &[s(-2.6, ey - 0.4), s(2.6, ey - 0.4)], 0.35 * k, pb(pack, 5));
        }
        4 => {
            // wraparound yellow shades
            v.fill(cv, &ell(s(0.0, ey), (10.6 * k, 3.4 * k)), ink);
            v.fill(cv, &ell(s(0.0, ey), (9.9 * k, 2.8 * k)), pb(pack, 5));
            v.fill(cv, &ell(s(-4.0, ey - 0.9), (2.6 * k, 0.7 * k)), b'w');
        }
        9 => {
            // orange targeting monocle over the right eye
            v.fill(cv, &Shape::Ring { c: s(ex, ey), ro: 4.0 * k, ri: 3.0 * k }, pb(pack, 5));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_slots_are_unique() {
        for p in 1..=16u8 {
            for i in 0..7 {
                let c = pb(p, i);
                assert_eq!(color(c), Some(PAL[(p - 1) as usize][i as usize]));
            }
        }
        assert_eq!(color(0x7f), None);
        // never the transparent '.', text ramps (0x80-0xAF) or built-in letters
        for p in 1..=16u8 {
            for i in 0..7 {
                let c = pb(p, i);
                assert!(c != b'.' && !(0x80..0xB0).contains(&c) && !(c as char).is_ascii_alphanumeric(), "slot {c:#x}");
            }
        }
        assert_eq!(from_key("vampire"), 14);
        assert_eq!(key_of(14), "vampire");
    }
}

#[cfg(test)]
mod sheet {
    use super::*;
    use crate::cat::{draw, Body, Pose};
    /// `POKO_PACKS_PNG=/tmp/packs.png cargo test --release pack_sheet -- --ignored`
    #[test]
    #[ignore]
    fn pack_sheet() {
        let Some(path) = std::env::var_os("POKO_PACKS_PNG") else { return };
        let d = 4usize;
        let (cw, ch) = (70usize, 74usize);
        let cols = 8;
        let rows = 4; // two rows sitting, two rows standing
        let (w, h) = (cw * d * cols, ch * d * rows);
        let mut rgba = vec![0xf7u8; w * h * 4];
        for (pi, _) in PACKS.iter().enumerate() {
            for (ri, body) in [Body::Sit, Body::Stand].iter().enumerate() {
                let mut cv = Canvas::new(cw, ch, d);
                let p = Pose { body: *body, facing: 1, pack: pi as u8 + 1, walk: (*body == Body::Stand).then_some(0.6), ..Pose::default() };
                draw(&mut cv, &p, 35, 70);
                let (gx, gy) = (pi % cols, (pi / cols) + ri * 2);
                for y in 0..cv.h {
                    for x in 0..cv.w {
                        let c = crate::art::rgba(cv.px[y * cv.w + x]);
                        if c[3] == 0 {
                            continue;
                        }
                        let o = ((gy * ch * d + y) * w + gx * cw * d + x) * 4;
                        rgba[o..o + 4].copy_from_slice(&c);
                    }
                }
            }
        }
        std::fs::write(path, crate::art::png(w, h, &rgba)).unwrap();
    }
}
