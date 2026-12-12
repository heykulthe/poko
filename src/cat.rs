//! Poko herself: a tiny 2D rig renderer.
//!
//! Every pose is a list of simple shapes (ellipses, capsules, polygons and
//! bezier tubes) grouped into body parts. They are rasterised into a small
//! buffer, then automatically shaded (top light / bottom shadow), patterned
//! (tabby stripes, white socks/muzzle/bib), outlined with a bold dark line,
//! and given inner lines where e.g. a near leg crosses the body. A
//! hand-pixelled face goes on top. Facing left is a mirror.

use crate::art::Canvas;
use std::f32::consts::PI;

#[path = "packs.rs"]
pub mod packs;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Eyes { Open, Blink, Happy, Sleep, Angry, Wide, Plead, Heart, LookL, LookR, Squeeze, Up, Half }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mouth { Small, Open, Hiss, Smile, Lick, Chomp, Yawn, Flat, O }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ears { Up, Flat, Twitch }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paws { Down, LeftUp, RightUp, BothUp, Lick, Face }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Body { Sit, Loaf, Curl, Stand, SideSit, Stretch, Crouch, Pounce, Arch, StandUp, Dangle, BellyUp, Knead }

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub body: Body,
    /// 1 = facing right, -1 = facing left (side views; front views flip the tail side)
    pub facing: i32,
    /// walk cycle phase in radians, if walking
    pub walk: Option<f32>,
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub ears: Ears,
    pub paws: Paws,
    pub tail_phase: f32,
    pub tail_amp: f32,
    /// whole-cat vertical offset (negative = up)
    pub dy: i32,
    pub head_dx: f32,
    pub head_dy: f32,
    pub blush: bool,
    pub breathe: f32,
    pub wiggle: f32,
    /// 0/1 alternating paw bob for scratching / kneading
    pub bob: f32,
    /// 0 = normal, 1 = maximum chonk
    pub chonk: f32,
    pub wear: Wear,
    /// Poko transformed into a corgi
    pub dog: bool,
    /// head tilt in radians (curious, shy, dancing)
    pub tilt: f32,
    /// squash & stretch of the body (1 = none, >1 taller)
    pub squash: f32,
    /// outfit pack (0 = none), see packs.rs
    pub pack: u8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wear { None, Bow, Bell, Flower, Beanie, Glasses, Party, Headphones, Witch, Crown, Santa, Nightcap, Bread }

impl Wear {
    pub const ALL: [Wear; 11] = [
        Wear::Bread, Wear::Bow, Wear::Bell, Wear::Flower, Wear::Beanie, Wear::Glasses, Wear::Party, Wear::Headphones,
        Wear::Witch, Wear::Crown, Wear::Santa,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Wear::None => "NOTHING",
            Wear::Bow => "PINK BOW",
            Wear::Bell => "BELL COLLAR",
            Wear::Flower => "FLOWER",
            Wear::Beanie => "COZY BEANIE",
            Wear::Glasses => "NERD GLASSES",
            Wear::Party => "PARTY HAT",
            Wear::Headphones => "HEADPHONES",
            Wear::Witch => "WITCH HAT",
            Wear::Crown => "ROYAL CROWN",
            Wear::Santa => "SANTA HAT",
            Wear::Nightcap => "NIGHTCAP",
            Wear::Bread => "BREAD LOAF",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Wear::None => "none",
            Wear::Bow => "bow",
            Wear::Bell => "bell",
            Wear::Flower => "flower",
            Wear::Beanie => "beanie",
            Wear::Glasses => "glasses",
            Wear::Party => "party",
            Wear::Headphones => "headphones",
            Wear::Witch => "witch",
            Wear::Crown => "crown",
            Wear::Santa => "santa",
            Wear::Nightcap => "nightcap",
            Wear::Bread => "bread",
        }
    }
    pub fn from_key(k: &str) -> Option<Wear> {
        std::iter::once(Wear::None).chain(Wear::ALL).find(|w| w.key() == k)
    }
    /// Friendship level needed to unlock.
    pub fn level(self, december: bool) -> u32 {
        match self {
            Wear::None | Wear::Bow | Wear::Bell => 1,
            Wear::Flower | Wear::Beanie => 2,
            Wear::Glasses | Wear::Party => 3,
            Wear::Headphones => 4,
            Wear::Witch => 5,
            Wear::Crown => 7,
            Wear::Santa => if december { 1 } else { 4 },
            Wear::Nightcap | Wear::Bread => 1,
        }
    }
}

/// Where the head ended up on the canvas (for hats, bubbles, props).
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct HeadInfo {
    pub x: i32,
    pub y: i32,
    pub front: bool,
    pub k: f32,
    pub mirror: bool,
    pub top: i32,
}

impl Default for Pose {
    fn default() -> Self {
        Pose {
            body: Body::Sit,
            facing: -1,
            walk: None,
            eyes: Eyes::Open,
            mouth: Mouth::Small,
            ears: Ears::Up,
            paws: Paws::Down,
            tail_phase: 0.0,
            tail_amp: 1.5,
            dy: 0,
            head_dx: 0.0,
            head_dy: 0.0,
            blush: false,
            breathe: 0.0,
            wiggle: 0.0,
            bob: 0.0,
            chonk: 0.0,
            wear: Wear::None,
            dog: false,
            tilt: 0.0,
            squash: 1.0,
            pack: 0,
        }
    }
}

// ------------------------------------------------------------------ shapes

type P = (f32, f32);

enum Shape {
    Ell { c: P, r: P, rot: f32 },
    Cap { a: P, b: P, ra: f32, rb: f32 },
    Poly(Vec<P>),
    Tube { s: Vec<P>, ra: f32, rb: f32, fuzz: f32 },
    Ring { c: P, ro: f32, ri: f32 },
}

fn seg(a: P, b: P, x: f32, y: f32) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (px, py) = (a.0 + dx * t, a.1 + dy * t);
    (t, (x - px) * (x - px) + (y - py) * (y - py))
}

impl Shape {
    /// Returns the shape parameter t (0..1 along limbs / tails) if (x, y) is inside.
    fn hit(&self, x: f32, y: f32) -> Option<f32> {
        match self {
            Shape::Ell { c, r, rot } => {
                let (dx, dy) = (x - c.0, y - c.1);
                let (cs, sn) = (rot.cos(), rot.sin());
                let u = dx * cs + dy * sn;
                let v = -dx * sn + dy * cs;
                ((u / r.0).powi(2) + (v / r.1).powi(2) <= 1.0).then_some(0.0)
            }
            Shape::Cap { a, b, ra, rb } => {
                let (t, d2) = seg(*a, *b, x, y);
                let r = ra + (rb - ra) * t;
                (d2 <= r * r).then_some(t)
            }
            Shape::Poly(p) => {
                let mut inside = false;
                let n = p.len();
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = p[i];
                    let (xj, yj) = p[j];
                    if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                inside.then_some(0.0)
            }
            Shape::Ring { c, ro, ri } => {
                let d2 = (x - c.0).powi(2) + (y - c.1).powi(2);
                (d2 <= ro * ro && d2 >= ri * ri).then_some(0.0)
            }
            Shape::Tube { s, ra, rb, fuzz } => {
                let n = s.len() - 1;
                for i in 0..n {
                    let (t, d2) = seg(s[i], s[i + 1], x, y);
                    let tt = (i as f32 + t) / n as f32;
                    let r = ra + (rb - ra) * tt + if i % 2 == 0 { *fuzz } else { 0.0 };
                    if d2 <= r * r {
                        return Some(tt);
                    }
                }
                None
            }
        }
    }

    /// Apply an affine-ish transform: point map, extra rotation, radius scale.
    fn map(&mut self, f: &dyn Fn(P) -> P, drot: f32, rs: f32, rsy: f32) {
        match self {
            Shape::Ell { c, r, rot } => {
                *c = f(*c);
                r.0 *= rs;
                r.1 *= rsy;
                *rot += drot;
            }
            Shape::Cap { a, b, ra, rb } => {
                *a = f(*a);
                *b = f(*b);
                *ra *= rs;
                *rb *= rs;
            }
            Shape::Poly(p) => {
                for q in p.iter_mut() {
                    *q = f(*q);
                }
            }
            Shape::Tube { s, ra, rb, .. } => {
                for q in s.iter_mut() {
                    *q = f(*q);
                }
                *ra *= rs;
                *rb *= rs;
            }
            Shape::Ring { c, .. } => *c = f(*c),
        }
    }

    fn bbox(&self) -> (f32, f32, f32, f32) {
        match self {
            Shape::Ell { c, r, .. } => {
                let m = r.0.max(r.1) + 1.0;
                (c.0 - m, c.1 - m, c.0 + m, c.1 + m)
            }
            Shape::Cap { a, b, ra, rb } => {
                let m = ra.max(*rb) + 1.0;
                (a.0.min(b.0) - m, a.1.min(b.1) - m, a.0.max(b.0) + m, a.1.max(b.1) + m)
            }
            Shape::Poly(p) => {
                let mut bb = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for &(x, y) in p {
                    bb = (bb.0.min(x), bb.1.min(y), bb.2.max(x), bb.3.max(y));
                }
                (bb.0 - 1.0, bb.1 - 1.0, bb.2 + 1.0, bb.3 + 1.0)
            }
            Shape::Ring { c, ro, .. } => (c.0 - ro - 1.0, c.1 - ro - 1.0, c.0 + ro + 1.0, c.1 + ro + 1.0),
            Shape::Tube { s, ra, rb, fuzz } => {
                let m = ra.max(*rb) + fuzz + 1.0;
                let mut bb = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for &(x, y) in s {
                    bb = (bb.0.min(x), bb.1.min(y), bb.2.max(x), bb.3.max(y));
                }
                (bb.0 - m, bb.1 - m, bb.2 + m, bb.3 + m)
            }
        }
    }
}

fn ell(c: P, r: P) -> Shape {
    Shape::Ell { c, r, rot: 0.0 }
}
fn ellr(c: P, r: P, rot: f32) -> Shape {
    Shape::Ell { c, r, rot }
}
fn cap(a: P, b: P, ra: f32, rb: f32) -> Shape {
    Shape::Cap { a, b, ra, rb }
}
fn poly(v: &[P]) -> Shape {
    Shape::Poly(v.to_vec())
}
fn tube(p: [P; 4], ra: f32, rb: f32, fuzz: f32) -> Shape {
    let n = 24;
    let s = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                a * p[0].0 + b * p[1].0 + c * p[2].0 + d * p[3].0,
                a * p[0].1 + b * p[1].1 + c * p[2].1 + d * p[3].1,
            )
        })
        .collect();
    Shape::Tube { s, ra, rb, fuzz }
}

// ------------------------------------------------------------------ materials

#[derive(Clone, Copy)]
enum Mat {
    /// head fur with radial forehead stripes; `side` = profile head
    Head { c: P, side: bool },
    /// body fur with tabby bands, white belly
    Body { c: P, r: P },
    /// side chest: white at the front
    Chest { c: P },
    White,
    Pink,
    /// limb: striped bars on top, white sock below
    Leg,
    Tail,
    /// corgi head: tan with a white blaze, no stripes
    DogHead { c: P, side: bool },
    /// flat colour with a shade (accessories)
    Solid(u8, u8),
    /// two-colour stripes (party hat, beanie)
    Striped(u8, u8),
}

struct Part {
    s: Shape,
    g: u8,
    m: Mat,
    far: bool,
    #[allow(dead_code)]
    sharp: bool,
}

struct Rig {
    parts: Vec<Part>,
    head: (P, bool, f32), // centre, front view?, scale
    details: Vec<(f32, f32, u8)>,
    clip: bool,
    white_legs: bool,
    dog: bool,
    /// soft inner contour lines (thighs) drawn over the fur
    strokes: Vec<(Vec<P>, f32)>,
    /// outfit pack being worn (clothing recolours the fur)
    pack: u8,
}

impl Rig {
    fn add(&mut self, s: Shape, g: u8, m: Mat) {
        self.parts.push(Part { s, g, m, far: false, sharp: false });
    }
    fn sharp(&mut self, s: Shape, g: u8, m: Mat, far: bool) {
        self.parts.push(Part { s, g, m, far, sharp: true });
    }

    /// A leg from `a` to the paw at `p` (optionally via knee `k`).
    fn leg(&mut self, a: P, k: Option<P>, p: P, r: f32, g: u8, far: bool) {
        let push = |rig: &mut Rig, s: Shape, m: Mat| {
            let m = if rig.white_legs { Mat::White } else { m };
            rig.parts.push(Part { s, g, m, far, sharp: false })
        };
        match k {
            Some(k) => {
                push(self, cap(a, k, r + 0.6, r), Mat::Leg);
                push(self, cap(k, p, r, r - 0.2), Mat::Leg);
            }
            None => push(self, cap(a, p, r + 0.2, r - 0.1), Mat::Leg),
        }
        push(self, ell((p.0 + 0.6, p.1 - 0.4), (r + 0.6, 1.8)), Mat::White);
    }

    fn head_front(&mut self, c: P, k: f32, ears: Ears) {
        if self.dog {
            return self.dog_head_front(c, k, ears);
        }
        let (x, y) = c;
        let s = |dx: f32, dy: f32| (x + dx * k, y + dy * k);
        let (l_ear, l_in): ([P; 3], [P; 3]) = match ears {
            Ears::Flat => (
                [s(-11.0, -3.0), s(-18.0, -8.0), s(-6.0, -9.5)],
                [s(-11.0, -5.0), s(-15.5, -7.5), s(-8.0, -8.5)],
            ),
            _ => (
                [s(-12.0, -4.0), s(-10.0, -15.5), s(-3.5, -9.5)],
                [s(-10.0, -7.0), s(-9.3, -12.5), s(-5.5, -9.0)],
            ),
        };
        let mirror = |p: [P; 3]| p.map(|(px, py)| (2.0 * x - px, py));
        let (mut r_ear, mut r_in) = (mirror(l_ear), mirror(l_in));
        if ears == Ears::Twitch {
            r_ear[1].0 += 2.0 * k;
            r_ear[1].1 += 1.5 * k;
            r_in[1].0 += 1.5 * k;
            r_in[1].1 += 1.0 * k;
        }
        for (e, i) in [(l_ear, l_in), (r_ear, r_in)] {
            self.sharp(poly(&e), 1, Mat::Head { c, side: false }, false);
            self.sharp(poly(&i), 1, Mat::Pink, false);
        }
        self.add(ell(c, (12.0 * k, 10.5 * k)), 1, Mat::Head { c, side: false });
        self.add(ell(s(0.0, 3.0), (13.0 * k, 7.5 * k)), 1, Mat::Head { c, side: false });
        self.add(ell(s(0.0, 5.0), (5.5 * k, 3.8 * k)), 1, Mat::White);
        self.head = (c, true, k);
    }

    /// Profile head facing right.
    fn head_side(&mut self, c: P, ears: Ears) {
        if self.dog {
            return self.dog_head_side(c, ears);
        }
        let (x, y) = c;
        let s = |dx: f32, dy: f32| (x + dx, y + dy);
        let flat = ears == Ears::Flat;
        let far_ear = if flat { [s(-5.0, -5.0), s(-12.0, -9.0), s(-1.0, -8.5)] } else { [s(-6.5, -4.5), s(-4.5, -14.0), s(-0.5, -8.0)] };
        self.sharp(poly(&far_ear), 1, Mat::Head { c, side: true }, true);
        self.add(ell(c, (10.0, 9.5)), 1, Mat::Head { c, side: true });
        self.add(ell(s(1.0, 3.0), (9.5, 6.5)), 1, Mat::Head { c, side: true });
        self.add(ell(s(6.0, 4.0), (4.6, 3.6)), 1, Mat::White);
        self.add(ell(s(3.0, 7.0), (5.0, 2.6)), 1, Mat::White);
        let (ear, inner) = if flat {
            ([s(-2.0, -6.0), s(-10.0, -10.5), s(3.0, -8.5)], [s(-2.0, -7.0), s(-7.5, -9.5), s(1.0, -8.3)])
        } else if ears == Ears::Twitch {
            ([s(-1.0, -7.0), s(5.5, -14.5), s(7.0, -5.5)], [s(1.0, -7.5), s(5.0, -12.0), s(5.5, -7.0)])
        } else {
            ([s(-1.0, -7.0), s(3.5, -15.5), s(7.0, -5.5)], [s(1.0, -7.5), s(3.6, -13.0), s(5.5, -7.0)])
        };
        let _ = &ear;
        self.sharp(poly(&ear), 1, Mat::Head { c, side: true }, false);
        self.sharp(poly(&inner), 1, Mat::Pink, false);
        self.head = (c, false, 1.0);
    }

    /// Corgi head, front view: huge upright ears, white blaze & muzzle.
    fn dog_head_front(&mut self, c: P, k: f32, ears: Ears) {
        let (x, y) = c;
        let s = |dx: f32, dy: f32| (x + dx * k, y + dy * k);
        let m = Mat::DogHead { c, side: false };
        let (l_ear, l_in): ([P; 4], [P; 3]) = match ears {
            // droopy "sorry" ears
            Ears::Flat => (
                [s(-8.0, -6.0), s(-16.5, -7.0), s(-15.0, -2.0), s(-9.0, -1.0)],
                [s(-9.5, -5.0), s(-14.5, -5.5), s(-10.5, -2.5)],
            ),
            _ => (
                [s(-11.5, -3.0), s(-12.5, -17.0), s(-10.5, -18.0), s(-2.5, -9.0)],
                [s(-9.8, -6.0), s(-10.8, -15.0), s(-5.0, -9.0)],
            ),
        };
        let mirror4 = |p: [P; 4]| p.map(|(px, py)| (2.0 * x - px, py));
        let mirror3 = |p: [P; 3]| p.map(|(px, py)| (2.0 * x - px, py));
        let (mut r_ear, r_in) = (mirror4(l_ear), mirror3(l_in));
        if ears == Ears::Twitch {
            r_ear[1].0 += 2.5 * k;
            r_ear[2].0 += 2.5 * k;
        }
        for (e, i) in [(l_ear, l_in), (r_ear, r_in)] {
            self.sharp(poly(&e), 1, m, false);
            self.sharp(poly(&i), 1, Mat::Solid(b'c', b'C'), false);
        }
        self.add(ell(c, (11.5 * k, 10.0 * k)), 1, m);
        self.add(ell(s(0.0, 3.0), (13.0 * k, 7.8 * k)), 1, m);
        // white muzzle & chin
        self.add(ell(s(0.0, 5.2), (6.5 * k, 4.6 * k)), 1, Mat::White);
        self.head = (c, true, k);
    }

    /// Corgi head in profile, facing right: long snout.
    fn dog_head_side(&mut self, c: P, ears: Ears) {
        let (x, y) = c;
        let s = |dx: f32, dy: f32| (x + dx, y + dy);
        let m = Mat::DogHead { c, side: true };
        let flat = ears == Ears::Flat;
        let far = if flat { [s(-6.0, -4.0), s(-14.0, -6.0), s(-2.0, -7.5)] } else { [s(-7.0, -4.0), s(-6.0, -17.0), s(-1.0, -7.5)] };
        self.sharp(poly(&far), 1, m, true);
        self.add(ell(c, (9.5, 9.0)), 1, m);
        self.add(ell(s(1.0, 3.0), (9.0, 6.0)), 1, m);
        // snout
        self.add(ell(s(8.0, 3.8), (6.0, 3.8)), 1, Mat::White);
        let (ear, inner) = if flat {
            ([s(-3.0, -5.5), s(-12.0, -8.5), s(2.0, -8.0)], [s(-3.0, -6.5), s(-9.0, -8.0), s(0.5, -7.8)])
        } else if ears == Ears::Twitch {
            ([s(-2.5, -6.5), s(3.0, -18.5), s(6.5, -5.0)], [s(-0.5, -7.5), s(2.8, -15.5), s(4.8, -6.5)])
        } else {
            ([s(-2.5, -6.5), s(0.5, -18.5), s(6.5, -5.0)], [s(-0.5, -7.5), s(0.8, -15.5), s(4.8, -6.5)])
        };
        self.sharp(poly(&ear), 1, m, false);
        self.sharp(poly(&inner), 1, Mat::Solid(b'c', b'C'), false);
        self.head = (c, false, 1.0);
    }

    fn toe_beans(&mut self, p: P) {
        self.details.push((p.0, p.1 + 0.5, b'p'));
        self.details.push((p.0 + 1.0, p.1 + 0.5, b'p'));
        self.details.push((p.0 - 1.5, p.1 - 1.0, b'p'));
        self.details.push((p.0 + 0.5, p.1 - 1.5, b'p'));
        self.details.push((p.0 + 2.5, p.1 - 1.0, b'p'));
    }
}

fn build(p: &Pose) -> Rig {
    let mut r = Rig { parts: Vec::new(), head: ((0.0, -29.0), true, 1.0), details: Vec::new(), clip: true, white_legs: false, dog: p.dog, strokes: Vec::new(), pack: p.pack };
    let s = p.tail_phase.sin() * p.tail_amp;
    let (hdx, hdy) = (p.head_dx, p.head_dy);
    match p.body {
        Body::Sit => {
            // one smooth bell-shaped body; thighs are just a soft curved line
            let bc = (0.0, -10.5);
            let br = (9.0, 10.5);
            r.add(ell((0.0, -10.8 - p.breathe), (8.6, 10.6)), 2, Mat::Body { c: bc, r: br });
            r.add(ell((0.0, -5.0), (10.0, 5.4)), 2, Mat::Body { c: bc, r: br });
            r.add(ell((0.0, -12.0), (4.4, 7.0)), 2, Mat::White);
            // hind toes peeking out
            r.add(ell((-7.2, -1.0), (2.7, 1.4)), 2, Mat::White);
            r.add(ell((7.2, -1.0), (2.7, 1.4)), 2, Mat::White);
            for sx in [-1.0f32, 1.0] {
                r.strokes.push((vec![(sx * 5.2, -1.6), (sx * 7.4, -4.6), (sx * 7.6, -7.6), (sx * 6.6, -9.8)], 0.32));
            }
            let up = |which: bool| match p.paws {
                Paws::BothUp => true,
                Paws::LeftUp => which,
                Paws::RightUp => !which,
                _ => false,
            };
            r.white_legs = true;
            for (side, g) in [(-1.0f32, 3u8), (1.0, 4)] {
                let left = side < 0.0;
                if (p.paws == Paws::Lick && left) || p.paws == Paws::Face {
                    continue;
                }
                if up(left) {
                    let paw = (side * 5.0, -15.5 - p.bob * 2.0);
                    r.leg((side * 2.6, -10.0), None, paw, 2.0, g, false);
                } else {
                    r.leg((side * 2.5, -9.5), None, (side * 2.6, -1.6), 2.0, g, false);
                }
            }
            r.white_legs = false;
            // tail curls round the front; tip flicks
            r.add(
                tube([(7.0, -2.6), (13.0, -0.4), (5.0, 1.3), (-2.5 + s * 0.8, -0.8 + s * 0.4)], 2.3, 1.7, 0.0),
                5,
                Mat::Tail,
            );
            r.head_front((hdx, -27.0 + hdy), 1.0, p.ears);
            if p.paws == Paws::Lick {
                r.white_legs = true;
                r.leg((-2.5, -9.5), None, (-2.0 + hdx + p.bob, -21.0 + hdy), 2.0, 3, false);
                r.white_legs = false;
            }
            if p.paws == Paws::Face {
                // both paws over the eyes
                r.white_legs = true;
                r.leg((-2.5, -9.5), None, (-5.6 + hdx, -26.0 + hdy), 2.2, 3, false);
                r.leg((2.5, -9.5), None, (5.6 + hdx, -26.0 + hdy), 2.2, 4, false);
                r.white_legs = false;
            }
        }
        Body::Loaf | Body::Knead => {
            let bc = (0.0, -8.0);
            r.add(ell((0.0, -8.0 - p.breathe), (14.0, 8.5 + p.breathe * 0.6)), 2, Mat::Body { c: bc, r: (14.0, 8.5) });
            r.add(tube([(12.0, -4.0), (16.5, 0.0), (11.0, 1.0), (7.0, 0.5)], 2.5, 2.0, 0.0), 5, Mat::Tail);
            let (a, b) = if p.body == Body::Knead { (p.bob * 2.0, (1.0 - p.bob) * 2.0) } else { (0.0, 0.0) };
            r.add(ell((-4.0, -0.8 - a), (2.6, 1.5)), 3, Mat::White);
            r.add(ell((4.0, -0.8 - b), (2.6, 1.5)), 4, Mat::White);
            r.head_front((hdx, -19.0 + hdy), 1.0, p.ears);
        }
        Body::BellyUp => {
            r.white_legs = true;
            r.add(tube([(-12.0, -3.0), (-18.0, -1.0), (-22.0 + s, -2.0), (-24.0 + s, -6.0)], 2.5, 2.0, 0.0), 5, Mat::Tail);
            r.leg((-7.0, -8.0), None, (-9.0 + p.bob, -15.0), 2.3, 7, true);
            r.leg((5.0, -8.0), None, (6.0 - p.bob, -15.5), 2.3, 8, true);
            let bc = (0.0, -6.0);
            r.add(ell((0.0, -6.0), (12.0, 5.5 + p.breathe * 0.5)), 2, Mat::Body { c: bc, r: (12.0, 5.5) });
            r.add(ell((0.0, -8.5), (8.0, 2.8)), 2, Mat::White);
            r.leg((-4.0, -8.0), None, (-3.0 - p.bob, -16.5), 2.4, 3, false);
            r.leg((8.0, -8.0), None, (10.0 + p.bob, -16.0), 2.4, 4, false);
            r.head_front((15.0 + hdx, -9.5 + hdy), 0.9, p.ears);
        }
        Body::Curl => {
            let bc = (0.0, -7.0);
            r.add(ell((0.0, -7.5), (16.0, 7.5 + p.breathe)), 2, Mat::Body { c: bc, r: (16.0, 7.5) });
            r.head_front((7.0, -10.0), 0.85, p.ears);
            r.add(tube([(-15.0, -5.0), (-13.0, 1.0), (3.0, 1.5), (14.0, -1.0)], 2.6, 2.1, 0.0), 5, Mat::Tail);
        }
        Body::Stand => {
            let (ph, moving) = (p.walk.unwrap_or(0.0), p.walk.is_some());
            let sw = |o: f32| if moving { 3.0 * (ph + o).sin() } else { 0.0 };
            let lift = |o: f32| if moving { -((ph + o).cos().max(0.0)) * 1.5 } else { 0.0 };
            r.leg((5.0, -9.0), None, (5.0 + sw(PI), lift(PI)), 2.3, 7, true);
            r.leg((-7.0, -9.0), None, (-7.0 + sw(0.0), lift(0.0)), 2.5, 8, true);
            r.add(tube([(-10.0, -13.0), (-18.0, -15.0), (-19.0 + s, -27.0), (-13.0 + s * 1.2, -30.0)], 2.6, 2.0, 0.0), 5, Mat::Tail);
            let bc = (-1.0, -12.0);
            r.add(ell((-6.5, -11.0), (6.0, 6.5)), 2, Mat::Body { c: bc, r: (10.0, 6.5) });
            r.add(ell((-1.0, -12.0), (10.0, 6.5)), 2, Mat::Body { c: bc, r: (10.0, 6.5) });
            r.add(ell((5.0, -12.0), (5.5, 6.5)), 2, Mat::Chest { c: (5.0, -12.0) });
            r.leg((6.0, -9.0), None, (6.0 + sw(0.0), lift(0.0)), 2.4, 3, false);
            r.leg((-6.5, -9.0), None, (-6.5 + sw(PI), lift(PI)), 2.6, 4, false);
            r.head_side((10.0 + hdx, -24.0 + hdy), p.ears);
        }
        Body::SideSit => {
            r.leg((3.0, -10.0), None, (4.0, -1.5), 2.3, 7, true);
            let bc = (-2.0, -10.0);
            r.add(ell((-3.0, -8.0), (8.0, 8.0)), 2, Mat::Body { c: bc, r: (8.0, 9.0) });
            r.add(ell((3.5, -12.0 - p.breathe), (6.5, 9.5)), 2, Mat::Chest { c: (3.5, -12.0) });
            r.add(ell((0.0, -1.3), (4.8, 1.9)), 2, Mat::White);
            r.leg((4.5, -10.0), None, (5.5, -1.5), 2.4, 3, false);
            r.add(tube([(-9.0, -2.0), (-13.0, 0.5), (-3.0, 1.0), (7.0 + s * 0.3, -0.5)], 2.5, 2.0, 0.0), 5, Mat::Tail);
            r.head_side((6.0 + hdx, -25.5 + hdy), p.ears);
        }
        Body::Stretch => {
            r.add(tube([(-10.0, -17.0), (-15.0, -22.0), (-16.0 + s, -30.0), (-12.0, -34.0)], 2.6, 2.0, 0.0), 5, Mat::Tail);
            r.leg((8.0, -5.0), None, (17.0, -1.5), 2.2, 7, true);
            r.leg((-8.0, -14.0), None, (-8.5, -1.5), 2.4, 8, true);
            let bc = (-1.0, -11.0);
            r.add(ellr((-1.0, -11.0), (11.0, 5.5), 0.4), 2, Mat::Body { c: bc, r: (11.0, 6.0) });
            r.add(ell((-7.0, -15.0), (6.0, 6.0)), 2, Mat::Body { c: bc, r: (11.0, 6.0) });
            r.add(ell((7.0, -7.0), (5.0, 4.5)), 2, Mat::Chest { c: (7.0, -7.0) });
            r.leg((8.0, -6.0), None, (18.5, -1.5), 2.3, 3, false);
            r.leg((-7.0, -13.0), None, (-7.5, -1.5), 2.5, 4, false);
            r.head_side((17.0 + hdx, -15.5 + hdy), p.ears);
        }
        Body::Crouch => {
            r.add(tube([(-11.0, -8.0), (-17.0, -6.0), (-21.0, -6.0 + s), (-23.0, -9.0 + s)], 2.4, 2.0, 0.0), 5, Mat::Tail);
            r.leg((7.0, -4.0), None, (11.0, -1.5), 2.2, 7, true);
            let bc = (-1.0, -8.0);
            r.add(ell((-1.0, -8.0), (10.5, 5.5)), 2, Mat::Body { c: bc, r: (10.5, 5.5) });
            r.add(ell((-7.0 + p.wiggle, -9.0), (6.0, 6.0)), 2, Mat::Body { c: bc, r: (10.5, 5.5) });
            r.add(ell((5.0, -7.0), (5.0, 5.0)), 2, Mat::Chest { c: (5.0, -7.0) });
            r.add(ell((-4.0 + p.wiggle, -1.2), (3.6, 1.6)), 4, Mat::White);
            r.leg((7.5, -4.0), None, (12.5, -1.5), 2.3, 3, false);
            r.head_side((13.0 + hdx, -16.0 + hdy), p.ears);
        }
        Body::Pounce => {
            r.add(tube([(-11.0, -14.0), (-18.0, -15.0), (-24.0, -17.0 + s), (-27.0, -20.0)], 2.5, 2.0, 0.0), 5, Mat::Tail);
            r.leg((7.0, -16.0), None, (15.0, -20.0), 2.2, 7, true);
            r.leg((-6.0, -10.0), None, (-11.0, -1.5), 2.4, 8, true);
            let bc = (1.0, -15.0);
            r.add(ellr((1.0, -15.0), (11.0, 5.5), -0.3), 2, Mat::Body { c: bc, r: (11.0, 5.5) });
            r.add(ell((-7.0, -12.0), (5.5, 5.5)), 2, Mat::Body { c: bc, r: (11.0, 5.5) });
            r.add(ell((7.0, -17.0), (5.0, 5.0)), 2, Mat::Chest { c: (7.0, -17.0) });
            r.leg((8.0, -17.0), None, (17.0, -22.0), 2.3, 3, false);
            r.leg((-7.0, -10.0), None, (-13.0, -2.0), 2.5, 4, false);
            r.head_side((15.0 + hdx, -27.0 + hdy), p.ears);
        }
        Body::Arch => {
            r.add(tube([(-11.0, -22.0), (-17.0, -28.0), (-18.0 + s * 0.3, -38.0), (-13.0 + s, -42.0)], 3.8, 3.0, 0.9), 5, Mat::Tail);
            r.leg((7.0, -14.0), None, (8.0, -1.5), 2.3, 7, true);
            r.leg((-7.0, -14.0), None, (-8.0, -1.5), 2.4, 8, true);
            let bc = (0.0, -20.0);
            r.add(tube([(-11.0, -15.0), (-7.0, -33.0), (5.0, -33.0), (9.0, -15.0)], 6.5, 6.5, 0.7), 2, Mat::Body { c: bc, r: (10.0, 8.0) });
            r.add(ell((8.0, -12.0), (4.5, 5.0)), 2, Mat::Chest { c: (8.0, -12.0) });
            r.leg((8.0, -13.0), None, (10.0, -1.5), 2.4, 3, false);
            r.leg((-8.0, -13.0), None, (-10.0, -1.5), 2.5, 4, false);
            r.head_front((15.0 + hdx, -17.0 + hdy), 0.9, p.ears);
        }
        Body::StandUp => {
            r.add(tube([(5.0, -5.0), (12.0, -5.0), (14.0 + s, -14.0), (10.0, -19.0)], 2.6, 2.1, 0.0), 5, Mat::Tail);
            r.white_legs = true;
            r.leg((-4.0, -9.0), None, (-4.5, -1.5), 2.7, 6, false);
            r.leg((4.0, -9.0), None, (4.5, -1.5), 2.7, 7, false);
            r.white_legs = false;
            let bc = (0.0, -15.0);
            r.add(ell((0.0, -15.0), (8.0, 11.0)), 2, Mat::Body { c: bc, r: (8.0, 11.0) });
            r.add(ell((0.0, -16.0), (4.0, 7.0)), 2, Mat::White);
            r.head_front((hdx, -33.0 + hdy), 1.0, p.ears);
            for (side, g, b) in [(-1.0f32, 3u8, p.bob), (1.0, 4, 1.0 - p.bob)] {
                let paw = (side * 12.0, -36.0 - b * 2.0);
                r.add(cap((side * 5.0, -20.0), paw, 2.6, 2.3), g, Mat::Leg);
                r.add(ell(paw, (3.1, 2.7)), g, Mat::White);
                r.toe_beans((paw.0 - 0.5, paw.1));
            }
        }
        Body::Dangle => {
            r.clip = false;
            r.white_legs = true;
            r.add(tube([(2.0, -5.0), (6.0, 0.0), (5.0 + s, 5.0), (8.0 + s, 8.0)], 2.4, 2.0, 0.0), 5, Mat::Tail);
            r.leg((-4.5, -6.0), None, (-5.0, 1.0), 2.6, 6, false);
            r.leg((4.5, -6.0), None, (5.0, 1.0), 2.6, 7, false);
            let bc = (0.0, -13.0);
            r.add(ell((0.0, -13.0), (7.5, 10.0)), 2, Mat::Body { c: bc, r: (7.5, 10.0) });
            r.add(ell((0.0, -14.0), (3.8, 6.5)), 2, Mat::White);
            r.leg((-3.5, -17.0), None, (-4.5, -8.0), 2.3, 3, false);
            r.leg((3.5, -17.0), None, (4.5, -8.0), 2.3, 4, false);
            r.head_front((hdx, -30.0 + hdy), 1.0, p.ears);
        }
    }
    if r.dog {
        // corgi: fluffy stub tail that wags, no tabby bands, white socks
        let wag = p.tail_phase.sin() * (1.0 + p.tail_amp * 0.6);
        for part in &mut r.parts {
            if let (Mat::Tail, Shape::Tube { s: pts, .. }) = (&part.m, &part.s) {
                let b = pts[0];
                let e = pts[pts.len() / 3];
                let (dx, dy) = if matches!(p.body, Body::Sit | Body::Loaf | Body::Knead) { (1.0, -0.35) } else { (e.0 - b.0, e.1 - b.1) };
                let l = (dx * dx + dy * dy).sqrt().max(0.01);
                let (ux, uy) = (dx / l, dy / l);
                part.s = tube(
                    [b, (b.0 + ux * 2.5, b.1 + uy * 2.5 - 1.0), (b.0 + ux * 4.5 + wag * 0.4, b.1 + uy * 4.5 - 3.0), (b.0 + ux * 5.5 + wag, b.1 + uy * 5.5 - 5.0)],
                    3.3,
                    2.7,
                    0.35,
                );
            }
        }
    }
    // squash & stretch the body around the feet; the head rides on top
    if (p.squash - 1.0).abs() > 0.002 {
        let sy = p.squash;
        let sx = 1.0 / sy.sqrt();
        let lift = r.head.0 .1 * (sy - 1.0) * 0.75;
        for part in &mut r.parts {
            if part.g == 1 {
                part.s.map(&|(x, y)| (x, y + lift), 0.0, 1.0, 1.0);
            } else {
                part.s.map(&|(x, y)| (x * sx, y * sy), 0.0, sx, sy);
            }
        }
        for st in &mut r.strokes {
            for q in st.0.iter_mut() {
                *q = (q.0 * sx, q.1 * sy);
            }
        }
        r.head.0 .1 += lift;
    }
    if p.pack == 0 {
        add_wear(&mut r, p.wear);
    } else {
        packs::add(&mut r, p.pack);
    }
    if p.tilt.abs() > 0.001 {
        let (hc, _, _) = r.head;
        let (cs, sn) = (p.tilt.cos(), p.tilt.sin());
        let rot = move |(x, y): P| {
            let (dx, dy) = (x - hc.0, y - hc.1 - 6.0);
            (hc.0 + dx * cs - dy * sn, hc.1 + 6.0 + dx * sn + dy * cs)
        };
        for part in &mut r.parts {
            if part.g == 1 || part.g == 9 {
                part.s.map(&rot, p.tilt, 1.0, 1.0);
            }
        }
    }
    if p.chonk > 0.0 {
        for part in &mut r.parts {
            if part.g == 2 {
                if let Shape::Ell { r: rr, .. } = &mut part.s {
                    rr.0 *= 1.0 + 0.28 * p.chonk;
                    rr.1 *= 1.0 + 0.10 * p.chonk;
                }
            }
        }
    }
    r
}

/// Hats & accessories become real rig parts: outlined and shaded like fur.
fn add_wear(r: &mut Rig, w: Wear) {
    if w == Wear::None {
        return;
    }
    let ((hx0, hy), front, k) = r.head;
    let hx = if front { hx0 } else { hx0 - 1.5 };
    let s = |dx: f32, dy: f32| (hx + dx * k, hy + dy * k);
    let g = 9;
    let solid = |a: u8, b: u8| Mat::Solid(a, b);
    match w {
        Wear::None => {}
        Wear::Bread => {
            // the classic cat-loaf: head pokes through a slice of toast, drawn *behind* the head
            let first_head = r.parts.iter().position(|p| p.g == 1).unwrap_or(r.parts.len());
            let mut bread: Vec<Part> = Vec::new();
            let crust = Mat::Solid(b'J', b'I');
            let soft = Mat::Solid(b'j', b'J');
            let (cx, cy) = (hx0, hy);
            let b = |dx: f32, dy: f32| (cx + dx * k, cy + dy * k);
            for (m, grow) in [(crust, 0.0f32), (soft, -1.8)] {
                bread.push(Part { s: ell(b(-7.5, -7.5), ((8.5 + grow) * k, (7.5 + grow) * k)), g, m, far: false, sharp: false });
                bread.push(Part { s: ell(b(7.5, -7.5), ((8.5 + grow) * k, (7.5 + grow) * k)), g, m, far: false, sharp: false });
                bread.push(Part { s: ell(b(0.0, 2.0), ((15.5 + grow) * k, (12.0 + grow) * k)), g, m, far: false, sharp: false });
            }
            for (i, p) in bread.into_iter().enumerate() {
                r.parts.insert(first_head + i, p);
            }
        }
        Wear::Santa | Wear::Nightcap => {
            let (a, b) = if w == Wear::Santa { (b'R', b'S') } else { (b'B', b'D') };
            r.add(poly(&[s(-7.5, -8.5), s(7.5, -9.0), s(5.5, -13.5), s(9.5, -17.0), s(7.0, -17.5), s(0.0, -15.5), s(-4.5, -12.5)]), g, solid(a, b));
            r.add(cap(s(-8.0, -8.3), s(8.0, -8.8), 1.8 * k, 1.8 * k), g, solid(b'c', b'C'));
            r.add(ell(s(9.6, -17.6), (2.0 * k, 2.0 * k)), g, solid(b'c', b'C'));
        }
        Wear::Party => {
            r.add(poly(&[s(-4.8, -9.0), s(4.8, -9.0), s(0.6, -20.5)]), g, Mat::Striped(b'M', b'B'));
            r.add(ell(s(0.6, -21.0), (1.8 * k, 1.8 * k)), g, solid(b'Y', b'G'));
        }
        Wear::Crown => {
            r.add(
                poly(&[s(-6.5, -8.5), s(6.5, -8.5), s(7.0, -15.0), s(3.6, -11.8), s(0.0, -16.5), s(-3.6, -11.8), s(-7.0, -15.0)]),
                g,
                solid(b'Y', b'G'),
            );
            r.add(ell(s(0.0, -10.8), (1.0 * k, 1.0 * k)), g, solid(b'M', b'N'));
            r.add(ell(s(-4.2, -10.3), (0.8 * k, 0.8 * k)), g, solid(b'B', b'D'));
            r.add(ell(s(4.2, -10.3), (0.8 * k, 0.8 * k)), g, solid(b'B', b'D'));
        }
        Wear::Beanie => {
            r.add(ell(s(0.0, -8.5), (9.8 * k, 6.8 * k)), g, Mat::Striped(b'B', b'D'));
            r.add(cap(s(-9.6, -6.8), s(9.6, -6.8), 1.7 * k, 1.7 * k), g, solid(b'D', b'X'));
            r.add(ell(s(0.0, -15.6), (2.2 * k, 2.2 * k)), g, solid(b'c', b'C'));
        }
        Wear::Witch => {
            r.add(ell(s(0.0, -8.8), (13.0 * k, 2.0 * k)), g, solid(b'X', b'X'));
            r.add(poly(&[s(-6.0, -9.5), s(6.0, -9.5), s(3.5, -17.0), s(8.0, -22.5), s(1.0, -18.0)]), g, solid(b'X', b'X'));
            r.add(cap(s(-5.6, -10.6), s(5.6, -10.6), 1.0 * k, 1.0 * k), g, solid(b'U', b'U'));
        }
        Wear::Bow => {
            r.add(ell(s(4.0, -10.6), (2.1 * k, 1.5 * k)), g, solid(b'M', b'N'));
            r.add(ell(s(8.0, -10.6), (2.1 * k, 1.5 * k)), g, solid(b'M', b'N'));
            r.add(ell(s(6.0, -10.6), (0.9 * k, 0.9 * k)), g, solid(b'N', b'N'));
        }
        Wear::Flower => {
            let c = s(-7.0, -10.5);
            for i in 0..5 {
                let a = i as f32 * 1.2566;
                r.add(ell((c.0 + a.cos() * 1.5 * k, c.1 + a.sin() * 1.5 * k), (1.2 * k, 1.2 * k)), g, solid(b'M', b'N'));
            }
            r.add(ell(c, (0.9 * k, 0.9 * k)), g, solid(b'Y', b'G'));
        }
        Wear::Bell => {
            let y = if front { 10.0 } else { 8.5 };
            let x0 = if front { 0.0 } else { 3.0 };
            r.add(cap(s(x0 - 6.5, y), s(x0 + 6.5, y), 1.0 * k, 1.0 * k), g, solid(b'R', b'S'));
            r.add(ell(s(x0, y + 1.9), (1.8 * k, 1.8 * k)), g, solid(b'Y', b'G'));
        }
        Wear::Headphones => {
            if front {
                r.add(tube([s(-12.0, 0.0), s(-12.5, -16.0), s(12.5, -16.0), s(12.0, 0.0)], 0.9 * k, 0.9 * k, 0.0), g, solid(b'X', b'X'));
                r.add(ell(s(-12.5, 0.5), (2.3 * k, 3.3 * k)), g, solid(b'B', b'D'));
                r.add(ell(s(12.5, 0.5), (2.3 * k, 3.3 * k)), g, solid(b'B', b'D'));
            } else {
                r.add(tube([s(-1.5, 1.0), s(-3.0, -14.0), s(4.0, -14.0), s(3.0, -10.0)], 0.9, 0.9, 0.0), g, solid(b'X', b'X'));
                r.add(ell(s(-1.5, 1.0), (2.6, 3.4)), g, solid(b'B', b'D'));
            }
        }
        Wear::Glasses => {} // drawn with the face (thin frames)
    }
}

// ------------------------------------------------------------------ shading

/// (white, pink, stripe) for a fur pixel. `stripes = false` skips the realistic
/// tabby maths (comic style draws its own); `sin_y` = sin(0.45 y), per row.
fn material(m: Mat, x: f32, y: f32, t: f32, dog: bool, stripes: bool, sin_y: f32) -> (bool, bool, bool) {
    if dog {
        return match m {
            Mat::White => (true, false, false),
            Mat::Pink => (false, true, false),
            Mat::DogHead { c, side } => {
                let (dx, dy) = (x - c.0, y - c.1);
                // white blaze down the forehead
                let blaze = if side { false } else { dx.abs() < 1.3 + (dy + 9.0).max(0.0) * 0.12 && dy > -9.5 };
                (blaze, false, false)
            }
            // tan saddle on the back, white belly & chest
            Mat::Body { c, r } => (y > c.1 + r.1 * 0.2, false, y < c.1 - r.1 * 0.55),
            Mat::Chest { c } => (x > c.0 - 2.5 || y > c.1, false, false),
            Mat::Leg => (t > 0.3, false, false),
            Mat::Tail => (t > 0.78, false, false),
            _ => (false, false, false),
        };
    }
    match m {
        Mat::DogHead { .. } => (false, false, false),
        Mat::White => (true, false, false),
        Mat::Pink => (false, true, false),
        Mat::Solid(..) | Mat::Striped(..) => (false, false, false),
        Mat::Head { .. } if !stripes => (false, false, false),
        Mat::Head { c, side } => {
            let (dx, dy) = (x - c.0, y - c.1);
            let o = if side { (c.0 + 4.0, c.1 + 3.0) } else { (c.0, c.1 + 3.0) };
            let ang = (y - o.1).atan2(x - o.0);
            let dist = ((x - o.0).powi(2) + (y - o.1).powi(2)).sqrt();
            let ray = dy < -2.5 && dist > 7.0 && (ang / PI * 9.0).rem_euclid(1.0) < 0.3;
            let cheek = if side { dx < -5.0 } else { dx.abs() > 8.5 } && (1.0..=5.0).contains(&dy) && (dy.round() as i32) % 2 == 1;
            (false, false, ray || cheek)
        }
        Mat::Body { c, r } => {
            let belly = y > c.1 + r.1 * 0.55;
            let u = x - c.0;
            let band = stripes && y < c.1 + r.1 * 0.4 && (u * 0.8 + 1.8 * sin_y).rem_euclid(5.0) < 1.9;
            (belly, false, band)
        }
        Mat::Chest { c } => {
            let white = x > c.0 - 1.5 || y > c.1 + 2.0;
            let band = stripes && (x * 0.8 + 1.8 * sin_y).rem_euclid(5.0) < 1.9;
            (white, false, band)
        }
        Mat::Leg => (t > 0.42, false, t < 0.4 && (t * 6.0).rem_euclid(1.0) < 0.3),
        Mat::Tail => (false, false, (t * 7.0).rem_euclid(1.0) < 0.45 || t > 0.9),
    }
}

/// In comic style the tabby pattern is just a few bold ink-like stripes.
/// `sin_y` = sin(0.4 y), per row.
fn comic_stripe(m: Mat, x: f32, y: f32, t: f32, sin_y: f32) -> bool {
    match m {
        Mat::Head { c, side } => {
            let (dx, dy) = (x - c.0, y - c.1);
            if side {
                dy < -4.0 && dy > -9.0 && ((dx + 1.0).rem_euclid(3.2) < 0.9) && dx < 2.0 && dx > -6.0
            } else {
                // three short forehead stripes
                dy < -5.0 && dy > -9.5 && [-2.6f32, 0.0, 2.6].iter().any(|&sx| (dx - sx - (dy + 7.0) * 0.12 * sx.signum()).abs() < 0.55)
            }
        }
        Mat::Body { c, r } => {
            let u = x - c.0;
            y < c.1 - r.1 * 0.15 && (u * 0.75 + 1.2 * sin_y).rem_euclid(6.5) < 1.1
        }
        Mat::Chest { .. } => false,
        Mat::Leg => t < 0.35 && (t * 4.0).rem_euclid(1.0) < 0.25,
        Mat::Tail => (t * 5.0).rem_euclid(1.0) < 0.28 || t > 0.92,
        _ => false,
    }
}

const BW: i32 = 100;
const BH: i32 = 92;
const OX: i32 = 50;
const OY: i32 = 80;
const NONE: u8 = 255;

/// Maps real canvas pixels <-> rig units for one cat on the canvas.
#[derive(Clone, Copy)]
struct View {
    cx: i32,
    oy: i32,
    d: i32,
    mirror: bool,
}

impl View {
    #[inline]
    fn rig(&self, x: i32, y: i32) -> (f32, f32) {
        let d = self.d as f32;
        let rx = (x as f32 + 0.5) / d - 0.5 - self.cx as f32;
        let ry = (y as f32 + 0.5) / d - 0.5 - self.oy as f32;
        (if self.mirror { -rx } else { rx }, ry)
    }
    /// Real-pixel bounding box of a rig-space box.
    fn px_box(&self, b: (f32, f32, f32, f32)) -> (i32, i32, i32, i32) {
        let d = self.d as f32;
        let (x0, x1) = if self.mirror { (-b.2, -b.0) } else { (b.0, b.2) };
        let fx = |v: f32| ((v + self.cx as f32 + 0.5) * d).floor() as i32;
        let fy = |v: f32| ((v + self.oy as f32 + 0.5) * d).floor() as i32;
        (fx(x0) - 1, fy(b.1) - 1, fx(x1) + 1, fy(b.3) + 1)
    }
    /// Fill a shape with one colour (faces, details).
    fn fill(&self, cv: &mut Canvas, sh: &Shape, c: u8) {
        let (x0, y0, x1, y1) = self.px_box(sh.bbox());
        for y in y0.max(0)..=y1.min(cv.h as i32 - 1) {
            for x in x0.max(0)..=x1.min(cv.w as i32 - 1) {
                let (rx, ry) = self.rig(x, y);
                if sh.hit(rx, ry).is_some() {
                    cv.set_hi(x, y, c);
                }
            }
        }
    }
    fn line(&self, cv: &mut Canvas, pts: &[P], r: f32, c: u8) {
        for w in pts.windows(2) {
            self.fill(cv, &cap(w[0], w[1], r, r), c);
        }
    }
}


/// The rig's pixel buffer on the canvas (all in real pixels).
struct Area {
    bx0: i32,
    by0: i32,
    bw: usize,
    bh: usize,
    /// rig-space y below which parts are cut off (curled up / loaf)
    clip: Option<f32>,
}

/// Rasterise one part into the ownership buffer: `own = k`, `tpar = t` for
/// every pixel centre inside the shape (later parts paint over earlier ones).
/// Fast paths: ellipses fill exact row spans (no per-pixel test); tubes stamp
/// each segment over its own small box, keeping the lowest segment's t.
fn fill_part(sh: &Shape, k: u8, view: &View, a: &Area, own: &mut [u8], tpar: &mut [f32]) {
    let (x0, y0, x1, y1) = view.px_box(sh.bbox());
    let (px0, px1) = (x0.max(a.bx0), x1.min(a.bx0 + a.bw as i32 - 1));
    let (py0, py1) = (y0.max(a.by0), y1.min(a.by0 + a.bh as i32 - 1));
    if px0 > px1 || py0 > py1 {
        return;
    }
    let d = view.d as f32;
    let ry_of = |y: i32| (y as f32 + 0.5) / d - 0.5 - view.oy as f32;
    let clipped = |ry: f32| a.clip.map(|c| ry > c).unwrap_or(false);
    let at = |x: i32, y: i32| (y - a.by0) as usize * a.bw + (x - a.bx0) as usize;
    match sh {
        Shape::Ell { c, r, rot } => {
            // (u/a)^2 + (v/b)^2 <= 1 with u, v rotated: per row a quadratic in dx
            let (cs, sn) = (rot.cos(), rot.sin());
            let (ia, ib) = (1.0 / (r.0 * r.0), 1.0 / (r.1 * r.1));
            let qa = cs * cs * ia + sn * sn * ib;
            for y in py0..=py1 {
                let ry = ry_of(y);
                if clipped(ry) {
                    continue;
                }
                let dy = ry - c.1;
                let qb = 2.0 * dy * cs * sn * (ia - ib);
                let qc = dy * dy * (sn * sn * ia + cs * cs * ib) - 1.0;
                let disc = qb * qb - 4.0 * qa * qc;
                if disc < 0.0 {
                    continue;
                }
                let sq = disc.sqrt();
                let (lo, hi) = (c.0 + (-qb - sq) / (2.0 * qa), c.0 + (-qb + sq) / (2.0 * qa));
                // rig x of pixel x: ±((x + 0.5)/d - 0.5 - cx)
                let (lo, hi) = if view.mirror { (-hi, -lo) } else { (lo, hi) };
                let xa = ((lo + 0.5 + view.cx as f32) * d - 0.5).ceil() as i32;
                let xb = ((hi + 0.5 + view.cx as f32) * d - 0.5).floor() as i32;
                let (xa, xb) = (xa.max(px0), xb.min(px1));
                if xa <= xb {
                    let (i0, i1) = (at(xa, y), at(xb, y) + 1);
                    own[i0..i1].fill(k);
                    tpar[i0..i1].fill(0.0);
                }
            }
        }
        Shape::Tube { s, ra, rb, fuzz } => {
            let n = s.len() - 1;
            for i in 0..n {
                let rmax = ra.max(*rb) + if i % 2 == 0 { *fuzz } else { 0.0 };
                let segbox = cap(s[i], s[i + 1], rmax, rmax).bbox();
                let (sx0, sy0, sx1, sy1) = view.px_box(segbox);
                for y in sy0.max(py0)..=sy1.min(py1) {
                    let ry = ry_of(y);
                    if clipped(ry) {
                        continue;
                    }
                    for x in sx0.max(px0)..=sx1.min(px1) {
                        let idx = at(x, y);
                        if own[idx] == k {
                            continue; // a lower segment already claimed it
                        }
                        let (rx, _) = view.rig(x, y);
                        let (t, d2) = seg(s[i], s[i + 1], rx, ry);
                        let tt = (i as f32 + t) / n as f32;
                        let rr = ra + (rb - ra) * tt + if i % 2 == 0 { *fuzz } else { 0.0 };
                        if d2 <= rr * rr {
                            own[idx] = k;
                            tpar[idx] = tt;
                        }
                    }
                }
            }
        }
        _ => {
            for y in py0..=py1 {
                if clipped(ry_of(y)) {
                    continue;
                }
                for x in px0..=px1 {
                    let (rx, ry) = view.rig(x, y);
                    if let Some(t) = sh.hit(rx, ry) {
                        let idx = at(x, y);
                        own[idx] = k;
                        tpar[idx] = t;
                    }
                }
            }
        }
    }
}

/// Reference rasteriser (every pixel through `Shape::hit`), for tests.
#[cfg(test)]
fn fill_part_ref(sh: &Shape, k: u8, view: &View, a: &Area, own: &mut [u8], tpar: &mut [f32]) {
    let (x0, y0, x1, y1) = view.px_box(sh.bbox());
    for y in y0.max(a.by0)..=y1.min(a.by0 + a.bh as i32 - 1) {
        for x in x0.max(a.bx0)..=x1.min(a.bx0 + a.bw as i32 - 1) {
            let (rx, ry) = view.rig(x, y);
            if a.clip.map(|c| ry > c).unwrap_or(false) {
                continue;
            }
            if let Some(t) = sh.hit(rx, ry) {
                let idx = (y - a.by0) as usize * a.bw + (x - a.bx0) as usize;
                own[idx] = k;
                tpar[idx] = t;
            }
        }
    }
}

/// Rasteriser stage timings in ns (build, fill, near-outline, colour, strokes+details, face).
pub static STAGES: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
#[inline]
fn stage(i: usize, t0: std::time::Instant) {
    STAGES[i].fetch_add(t0.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
}

/// Draws Poko with her feet centred at logical (cx, ground), at full resolution.
fn draw_raw(cv: &mut Canvas, p: &Pose, cx: i32, ground: i32) -> HeadInfo {
    let st0 = std::time::Instant::now();
    let rig = build(p);
    stage(0, st0);
    let mirror = p.facing < 0;
    let d = cv.d as i32;
    let oy = ground + p.dy;
    let view = View { cx, oy, d, mirror };
    // local buffer covering the rig area, in real pixels
    let (bx0, by0) = ((cx - OX) * d, (oy - OY) * d);
    let (bw, bh) = ((BW * d) as usize, (BH * d) as usize);
    let st0 = std::time::Instant::now();
    let mut own = vec![NONE; bw * bh];
    let mut tpar = vec![0.0f32; bw * bh];
    let clip_y = 0.34;

    // bounding box of everything drawn (post-processing only looks here)
    let (mut ux0, mut uy0, mut ux1, mut uy1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let area = Area { bx0, by0, bw, bh, clip: rig.clip.then_some(clip_y) };
    for (k, part) in rig.parts.iter().enumerate() {
        let (x0, y0, x1, y1) = view.px_box(part.s.bbox());
        ux0 = ux0.min(x0.max(bx0) - bx0);
        uy0 = uy0.min(y0.max(by0) - by0);
        ux1 = ux1.max(x1.min(bx0 + bw as i32 - 1) - bx0);
        uy1 = uy1.max(y1.min(by0 + bh as i32 - 1) - by0);
        fill_part(&part.s, k as u8, &view, &area, &mut own, &mut tpar);
    }
    stage(1, st0);
    let st0 = std::time::Instant::now();

    let g_at = |own: &Vec<u8>, i: i32, j: i32| -> u8 {
        if i < 0 || j < 0 || i >= bw as i32 || j >= bh as i32 {
            return 0;
        }
        let o = own[j as usize * bw + i as usize];
        if o == NONE { 0 } else { rig.parts[o as usize].g }
    };

    // line widths scale with resolution: bold sticker outline, finer inner lines
    let comic = crate::art::is_comic();
    // comic style: a bolder ink outline
    let ro = if comic { ((d * 4 + 2) / 5).max(2) } else { ((d + 1) / 2).max(1) };
    let li = if comic { ((d + 1) / 3).max(1) } else { (d / 3).max(1) };
    let hl = ((d * 2) / 3).max(1);
    let kernel: Vec<(i32, i32)> = {
        let mut v = Vec::new();
        for dy in -ro..=ro {
            for dx in -ro..=ro {
                if dx * dx + dy * dy <= ro * ro + ro / 2 {
                    v.push((dx, dy));
                }
            }
        }
        v
    };

    // cheap square dilation first; the exact round kernel only runs near edges
    let (rx0, ry0) = ((ux0 - ro - 1).max(0), (uy0 - ro - 1).max(0));
    let (rx1, ry1) = ((ux1 + ro + 1).min(bw as i32 - 1), (uy1 + ro + 1).min(bh as i32 - 1));
    let mut near = vec![false; bw * bh];
    {
        let mut hrow = vec![false; bw * bh];
        for j in ry0..=ry1 {
            let mut last: i32 = -1000;
            for i in rx0..=(rx1 + ro).min(bw as i32 - 1) {
                if own[j as usize * bw + i as usize] != NONE {
                    last = i;
                }
                let tgt = i - ro;
                if tgt >= rx0 && i - last <= 2 * ro {
                    hrow[j as usize * bw + tgt as usize] = true;
                }
            }
            for i in (rx1 - ro).max(rx0)..=rx1 {
                // tail of the row (right edge)
                let lo = (i - ro).max(0);
                if (lo..=i).any(|q| own[j as usize * bw + q as usize] != NONE) {
                    hrow[j as usize * bw + i as usize] = true;
                }
            }
        }
        for i in rx0..=rx1 {
            for j in ry0..=ry1 {
                let lo = (j - ro).max(0);
                let hi = (j + ro).min(bh as i32 - 1);
                if (lo..=hi).any(|q| hrow[q as usize * bw + i as usize]) {
                    near[j as usize * bw + i as usize] = true;
                }
            }
        }
    }
    stage(2, st0);
    let st0 = std::time::Instant::now();
    let mut col = vec![b'.'; bw * bh];
    let real_stripes = !comic || rig.dog;
    for j in ry0..=ry1 {
        // row-only terms of the fur patterns
        let ly_row = view.rig(bx0, by0 + j).1;
        let (sin45, sin40) = ((ly_row * 0.45).sin(), (ly_row * 0.4).sin());
        for i in rx0..=rx1 {
            let idx = j as usize * bw + i as usize;
            let o = own[idx];
            if o == NONE {
                if near[idx] && kernel.iter().any(|(dx, dy)| g_at(&own, i + dx, j + dy) != 0) {
                    col[idx] = b'O';
                }
                continue;
            }
            let part = &rig.parts[o as usize];
            let g = part.g;
            let mut line = false;
            'l: for step in 1..=li {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (ni, nj) = (i + dx * step, j + dy * step);
                    if ni < 0 || nj < 0 || ni >= bw as i32 || nj >= bh as i32 {
                        continue;
                    }
                    let q = own[nj as usize * bw + ni as usize];
                    if q != NONE && q > o && rig.parts[q as usize].g != g {
                        line = true;
                        break 'l;
                    }
                }
            }
            if line {
                col[idx] = b'L';
                continue;
            }
            let mut tone = if g_at(&own, i, j - hl) != g {
                0
            } else if g_at(&own, i, j + hl) != g || g_at(&own, i + hl, j) != g {
                2
            } else {
                1
            };
            if part.far {
                tone += 1;
            }
            let (lx, ly) = view.rig(bx0 + i, by0 + j);
            if rig.pack != 0 && !matches!(part.m, Mat::Solid(..) | Mat::Striped(..) | Mat::Pink) {
                let (lx, ly) = view.rig(bx0 + i, by0 + j);
                let paw = part.g != 2 && matches!(part.s, Shape::Ell { .. });
                if let Some(c) = packs::cloth(rig.pack, g, paw, matches!(part.m, Mat::White), lx, ly, tone as u8) {
                    col[idx] = c;
                    continue;
                }
            }
            col[idx] = match part.m {
                Mat::Solid(a, b) => {
                    if tone >= 2 { b } else { a }
                }
                Mat::Striped(a, b) => {
                    if (ly * 0.9).floor() as i32 % 2 == 0 { a } else { b }
                }
                m => {
                    let (white, pink, s0) = material(m, lx, ly, tpar[idx], rig.dog, real_stripes, sin45);
                    // comic stripes show where both patterns agree; the cheap comic
                    // test runs first, the tabby maths only where it passes
                    let stripe = if real_stripes {
                        s0
                    } else {
                        comic_stripe(m, lx, ly, tpar[idx], sin40) && material(m, lx, ly, tpar[idx], false, true, sin45).2
                    };
                    if pink {
                        b'P'
                    } else if white {
                        if tone >= 2 { b'C' } else { b'c' }
                    } else {
                        match (stripe, tone) {
                            (true, 0) | (true, 1) => b'5',
                            (true, _) => b'6',
                            (false, 0) => b'1',
                            (false, 1) => b'2',
                            (false, 2) => b'3',
                            _ => b'4',
                        }
                    }
                }
            };
        }
    }
    for j in ry0..=ry1 {
        for i in rx0..=rx1 {
            let c = col[j as usize * bw + i as usize];
            if c != b'.' {
                cv.set_hi(bx0 + i, by0 + j, c);
            }
        }
    }

    stage(3, st0);
    let st0 = std::time::Instant::now();
    for (pts, w) in &rig.strokes {
        // only where the body itself shows (never over legs or tail)
        for seg in pts.windows(2) {
            let sh = cap(seg[0], seg[1], *w, *w);
            let (x0, y0, x1, y1) = view.px_box(sh.bbox());
            for y in y0.max(by0)..=y1.min(by0 + bh as i32 - 1) {
                for x in x0.max(bx0)..=x1.min(bx0 + bw as i32 - 1) {
                    let (rx, ry) = view.rig(x, y);
                    let o = own[(y - by0) as usize * bw + (x - bx0) as usize];
                    if o != NONE && rig.parts[o as usize].g == 2 && sh.hit(rx, ry).is_some() {
                        cv.set_hi(x, y, b'L');
                    }
                }
            }
        }
    }
    for &(x, y, c) in &rig.details {
        view.fill(cv, &ell((x, y), (0.75, 0.65)), c);
    }
    stage(4, st0);
    let st0 = std::time::Instant::now();
    let ((hx, hy), front, k) = rig.head;
    if front {
        face_front(cv, &view, p, hx, hy, k);
    } else {
        face_side(cv, &view, p, hx, hy);
    }
    stage(5, st0);
    let top = if front { hy - 15.5 * k } else { hy - 15.0 };
    let hx_c = if mirror { -hx } else { hx };
    HeadInfo {
        x: cx + hx_c.round() as i32,
        y: oy + hy.round() as i32,
        front,
        k,
        mirror,
        top: oy + top.round() as i32,
    }
}

// ------------------------------------------------------------------ frame cache
//
// Poko's animations loop (breathing, tail swish, blinks), so most frames repeat.
// Poses are quantised, hashed, and each distinct frame is rasterised once and
// stored as compact colour runs; a cache hit is just a few thousand memsets.

struct Frame {
    key: u64,
    stamp: u64,
    runs: Vec<(u32, u16, u8)>, // (pixel index, length, colour)
    head: HeadInfo,
}

struct FrameCache {
    frames: Vec<Frame>,
    /// key -> index into `frames`
    index: std::collections::HashMap<u64, usize>,
    bytes: usize,
    clock: u64,
    scratch: Vec<u8>,
}

/// Rasterising a new pose costs ~0.3-1.5 ms; replaying a cached one ~5 µs. Keep
/// as many as fit in this budget (runs are 8 bytes each).
const CACHE_BYTES: usize = 12 << 20;
const CACHE_MAX_FRAMES: usize = 6000;

impl FrameCache {
    fn evict_one(&mut self) {
        let Some(j) = self.frames.iter().enumerate().min_by_key(|(_, f)| f.stamp).map(|(j, _)| j) else { return };
        let gone = self.frames.swap_remove(j);
        self.bytes -= gone.runs.len() * std::mem::size_of::<(u32, u16, u8)>();
        self.index.remove(&gone.key);
        if j < self.frames.len() {
            // the last frame moved into slot j
            let k = self.frames[j].key;
            self.index.insert(k, j);
        }
    }
}

fn qz(v: f32, step: f32) -> f32 {
    (v / step).round() * step
}

/// Snap the continuous parts of a pose to a small set of values.
pub(crate) fn quantize(p: &Pose) -> Pose {
    let mut q = *p;
    let tau = std::f32::consts::TAU;
    q.tail_phase = qz(p.tail_phase.rem_euclid(tau), tau / 24.0);
    q.tail_amp = qz(p.tail_amp, 0.25);
    q.walk = p.walk.map(|w| qz(w.rem_euclid(tau), tau / 16.0));
    if let Some(w) = q.walk {
        // while walking the tail sways with the stride: a walk cycle is then
        // 16 frames, not 16 x 24 tail phases (all of which would miss the cache)
        q.tail_phase = w;
    }
    q.head_dx = qz(p.head_dx, 0.25);
    q.head_dy = qz(p.head_dy, 0.25);
    q.breathe = qz(p.breathe, 0.1);
    q.wiggle = qz(p.wiggle, 0.5);
    q.bob = qz(p.bob, 0.5);
    q.chonk = qz(p.chonk, 0.05);
    q.tilt = qz(p.tilt, 0.02);
    q.squash = qz(p.squash, 0.006);
    q
}

fn key_of(p: &Pose, cx: i32, ground: i32, d: usize, w: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", p).hash(&mut h);
    (cx, ground, d, w, crate::art::coat(), crate::art::custom_key(), crate::art::is_comic()).hash(&mut h);
    h.finish()
}

/// Frame-cache misses so far (profiling).
pub static MISSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn cache() -> std::sync::MutexGuard<'static, FrameCache> {
    static C: std::sync::OnceLock<std::sync::Mutex<FrameCache>> = std::sync::OnceLock::new();
    C.get_or_init(|| std::sync::Mutex::new(FrameCache { frames: Vec::new(), index: Default::default(), bytes: 0, clock: 0, scratch: Vec::new() }))
        .lock()
        .unwrap()
}

/// Draws Poko with her feet centred at logical (cx, ground), at full resolution.
pub fn draw(cv: &mut Canvas, p: &Pose, cx: i32, ground: i32) -> HeadInfo {
    let q = quantize(p);
    let key = key_of(&q, cx, ground, cv.d, cv.w);
    let mut c = cache();
    c.clock += 1;
    let clock = c.clock;
    if let Some(&j) = c.index.get(&key) {
        let f = &mut c.frames[j];
        f.stamp = clock;
        for &(i, n, col) in &f.runs {
            let i = i as usize;
            if i + n as usize <= cv.px.len() {
                cv.px[i..i + n as usize].fill(col);
            }
        }
        return f.head;
    }
    // miss: rasterise onto a blank scratch canvas, then record the runs
    MISSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut scratch = Canvas { w: cv.w, h: cv.h, lw: cv.lw, lh: cv.lh, d: cv.d, px: std::mem::take(&mut c.scratch) };
    scratch.px.clear();
    scratch.px.resize(cv.w * cv.h, b'.');
    drop(c);
    let head = draw_raw(&mut scratch, &q, cx, ground);
    let mut runs = Vec::new();
    let px = &scratch.px;
    let mut i = 0;
    while i < px.len() {
        let col = px[i];
        if col == b'.' {
            i += 1;
            continue;
        }
        let start = i;
        while i < px.len() && px[i] == col && i - start < u16::MAX as usize {
            i += 1;
        }
        runs.push((start as u32, (i - start) as u16, col));
        cv.px[start..i].fill(col);
    }
    let mut c = cache();
    c.scratch = scratch.px;
    runs.shrink_to_fit();
    let size = runs.len() * std::mem::size_of::<(u32, u16, u8)>();
    while !c.frames.is_empty() && (c.bytes + size > CACHE_BYTES || c.frames.len() >= CACHE_MAX_FRAMES) {
        c.evict_one();
    }
    c.bytes += size;
    let j = c.frames.len();
    c.index.insert(key, j);
    c.frames.push(Frame { key, stamp: clock, runs, head });
    head
}

/// Paint logical-pixel rows (props, toys) with an automatic bold outline.
pub fn stamp(cv: &mut Canvas, rows: &[&str], x0: i32, y0: i32, mirror: bool) {
    let mut painted: Vec<(i32, i32)> = Vec::new();
    for (j, r) in rows.iter().enumerate() {
        let b = r.as_bytes();
        let w = b.len() as i32;
        for (i, &c) in b.iter().enumerate() {
            if c == b'.' {
                continue;
            }
            let x = if mirror { x0 + w - 1 - i as i32 } else { x0 + i as i32 };
            cv.set(x, y0 + j as i32, c);
            painted.push((x, y0 + j as i32));
        }
    }
    for &(x, y) in &painted {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = (x + dx, y + dy);
            if !painted.contains(&q) {
                cv.set(q.0, q.1, b'O');
            }
        }
    }
}

// ------------------------------------------------------------------ faces (smooth, shape-based)

fn eye_front(cv: &mut Canvas, v: &View, e: Eyes, ex: f32, ey: f32, k: f32, left: bool, tilt: f32) {
    let (cs, sn) = (tilt.cos(), tilt.sin());
    let s = |dx: f32, dy: f32| {
        let (x, y) = (dx * k, dy * k);
        (ex + x * cs - y * sn, ey + x * sn + y * cs)
    };
    let r = 0.42 * k;
    // inner side of this eye (towards the nose)
    let inward = if left { 1.0 } else { -1.0 };
    match e {
        Eyes::Open | Eyes::LookL | Eyes::LookR | Eyes::Up => {
            let (ox, oy) = match e {
                Eyes::LookL => (-0.7, 0.0),
                Eyes::LookR => (0.7, 0.0),
                Eyes::Up => (0.0, -0.7),
                _ => (0.0, 0.0),
            };
            if crate::art::is_comic() {
                // classic comic dot eyes
                v.fill(cv, &ell(s(ox, oy + 0.2), (1.25 * k, 1.85 * k)), b'e');
                v.fill(cv, &ell(s(ox - 0.35, oy - 0.6), (0.38 * k, 0.38 * k)), b'w');
            } else {
                v.fill(cv, &ell(s(ox, oy), (2.1 * k, 2.5 * k)), b'e');
                v.fill(cv, &ell(s(ox - 0.7, oy - 0.9), (0.85 * k, 0.85 * k)), b'w');
                v.fill(cv, &ell(s(ox + 0.8, oy + 1.0), (0.4 * k, 0.4 * k)), b'w');
            }
        }
        Eyes::Wide | Eyes::Plead => {
            let big = if e == Eyes::Plead { 1.15 } else { 1.0 };
            v.fill(cv, &ell(s(0.0, 0.0), (2.5 * k * big, 2.9 * k * big)), b'e');
            v.fill(cv, &ell(s(-0.8, -1.0), (1.05 * k, 1.05 * k)), b'w');
            v.fill(cv, &ell(s(0.9, 1.1), (0.55 * k, 0.55 * k)), b'w');
            if e == Eyes::Plead {
                v.fill(cv, &ell(s(1.0, -1.3), (0.35 * k, 0.35 * k)), b'w');
            }
        }
        Eyes::Blink => v.line(cv, &[s(-2.2, 0.7), s(2.2, 0.7)], r, b'e'),
        Eyes::Happy => v.line(cv, &[s(-2.1, 1.0), s(-1.0, -0.4), s(0.0, -0.9), s(1.0, -0.4), s(2.1, 1.0)], r, b'e'),
        Eyes::Sleep => v.line(cv, &[s(-2.1, -0.2), s(-1.0, 0.9), s(0.0, 1.3), s(1.0, 0.9), s(2.1, -0.2)], r, b'e'),
        Eyes::Angry => {
            v.fill(cv, &ell(s(0.0, 0.6), (2.0 * k, 2.0 * k)), b'e');
            v.fill(cv, &ell(s(-0.6, -0.1), (0.7 * k, 0.7 * k)), b'w');
            // brow slanting down towards the nose
            v.line(cv, &[s(-2.8 * inward, -2.6), s(1.8 * inward, -0.9)], 0.55 * k, b'e');
        }
        Eyes::Heart => {
            v.fill(cv, &ell(s(-1.0, -0.5), (1.2 * k, 1.2 * k)), b'h');
            v.fill(cv, &ell(s(1.0, -0.5), (1.2 * k, 1.2 * k)), b'h');
            v.fill(cv, &poly(&[s(-2.1, -0.2), s(2.1, -0.2), s(0.0, 2.3)]), b'h');
            v.fill(cv, &ell(s(-1.2, -0.9), (0.4 * k, 0.4 * k)), b'w');
        }
        Eyes::Squeeze => {
            let i = inward;
            v.line(cv, &[s(-1.8 * i, -1.6), s(1.4 * i, 0.3), s(-1.8 * i, 1.9)], r, b'e');
        }
        Eyes::Half => {
            // unimpressed: heavy upper lid over a half-hidden eye
            v.fill(cv, &ell(s(0.0, 0.9), (2.1 * k, 1.6 * k)), b'e');
            v.fill(cv, &poly(&[s(-2.6, -2.2), s(2.6, -2.2), s(2.6, 0.5), s(-2.6, 0.5)]), b'2');
            v.line(cv, &[s(-2.3, 0.5), s(2.3, 0.5)], r * 1.2, b'e');
            v.fill(cv, &ell(s(-0.7, 1.2), (0.45 * k, 0.45 * k)), b'w');
        }
    }
    // eyebrows carry the emotion
    let br = 0.38 * k;
    let i = inward;
    match e {
        Eyes::Plead => v.line(cv, &[s(-2.4 * i, -3.6), s(1.6 * i, -4.6)], br, b'L'), // worried: inner end up
        Eyes::Wide => v.line(cv, &[s(-2.0, -4.6), s(0.0, -5.3), s(2.0, -4.6)], br, b'L'), // surprised arch
        Eyes::Half => v.line(cv, &[s(-2.4, -2.9), s(2.4, -2.9)], br, b'L'),
        _ => {}
    }
}

fn dog_mouth_front(cv: &mut Canvas, v: &View, p: &Pose, hx: f32, hy: f32, k: f32) {
    let (cs, sn) = (p.tilt.cos(), p.tilt.sin());
    let s = |dx: f32, dy: f32| {
        let (x, y) = (dx * k, dy * k - 6.0);
        (hx + x * cs - y * sn, hy + 6.0 + x * sn + y * cs)
    };
    let r = 0.33 * k;
    // big black nose
    v.fill(cv, &ell(s(0.0, 3.4), (1.7 * k, 1.15 * k)), b'e');
    v.fill(cv, &ell(s(-0.6, 3.0), (0.5 * k, 0.35 * k)), b'w');
    let comic = crate::art::is_comic();
    match p.mouth {
        Mouth::Small | Mouth::Chomp if comic => {
            v.line(cv, &[s(0.0, 4.4), s(0.0, 5.0)], r, b'e');
            v.line(cv, &[s(-3.8, 4.2), s(-2.2, 5.8), s(0.0, 5.0), s(2.2, 5.8), s(3.8, 4.2)], r, b'e');
        }
        Mouth::Small | Mouth::Smile | Mouth::Lick | Mouth::Chomp => {
            // happy panting smile with a tongue
            v.line(cv, &[s(0.0, 4.4), s(0.0, 5.3)], r, b'e');
            v.line(cv, &[s(-3.4, 4.6), s(-1.8, 5.9), s(0.0, 5.3), s(1.8, 5.9), s(3.4, 4.6)], r, b'e');
            if p.mouth != Mouth::Chomp {
                v.fill(cv, &ell(s(0.0, 7.0), (1.4 * k, 1.6 * k)), b'p');
                v.line(cv, &[s(0.0, 6.2), s(0.0, 7.6)], 0.18 * k, b'h');
            }
        }
        Mouth::Open | Mouth::O | Mouth::Yawn => {
            // woof!
            v.fill(cv, &ell(s(0.0, 6.4), (2.4 * k, 2.2 * k)), b'e');
            v.fill(cv, &ell(s(0.0, 7.4), (1.5 * k, 1.0 * k)), b'p');
        }
        Mouth::Hiss => {
            // grrr: bared teeth
            v.fill(cv, &ell(s(0.0, 6.0), (3.4 * k, 1.8 * k)), b'e');
            for i in -2..=2 {
                let x = i as f32 * 1.2;
                v.fill(cv, &poly(&[s(x - 0.5, 4.5), s(x + 0.5, 4.5), s(x, 5.6)]), b'w');
            }
        }
        Mouth::Flat => v.line(cv, &[s(-2.6, 6.0), s(-1.2, 5.4), s(1.2, 5.4), s(2.6, 6.0)], r, b'e'),
    }
}

fn face_front(cv: &mut Canvas, v: &View, p: &Pose, hx: f32, hy: f32, k: f32) {
    let (cs, sn) = (p.tilt.cos(), p.tilt.sin());
    // rotate around the neck (a little below the head centre), like the head parts
    let s = |dx: f32, dy: f32| {
        let (x, y) = (dx * k, dy * k - 6.0);
        (hx + x * cs - y * sn, hy + 6.0 + x * sn + y * cs)
    };
    if p.dog {
        let edx = 5.6 * k;
        let ey = hy + 0.2 * k;
        // corgi eyebrow dots
        if !matches!(p.eyes, Eyes::Angry) {
            v.fill(cv, &ell(s(-5.4, -3.6), (0.9 * k, 0.7 * k)), b'6');
            v.fill(cv, &ell(s(5.4, -3.6), (0.9 * k, 0.7 * k)), b'6');
        }
        let (l, r2) = (s(-5.6, 0.2), s(5.6, 0.2));
        let _ = (edx, ey);
        eye_front(cv, v, p.eyes, l.0, l.1, k * 0.95, true, p.tilt);
        eye_front(cv, v, p.eyes, r2.0, r2.1, k * 0.95, false, p.tilt);
        if p.wear == Wear::Glasses {
            for c in [l, r2] {
                v.fill(cv, &Shape::Ring { c, ro: 3.5 * k, ri: 2.9 * k }, b'X');
            }
        }
        dog_mouth_front(cv, v, p, hx, hy, k);
        if p.blush || p.mouth == Mouth::Hiss {
            v.fill(cv, &ell(s(-8.0, 3.0), (1.7 * k, 0.9 * k)), b'r');
            v.fill(cv, &ell(s(8.0, 3.0), (1.7 * k, 0.9 * k)), b'r');
        }
        packs::face_overlay(cv, v, p.pack, &s, k, true);
        return;
    }
    let edx = 6.0 * k;
    let ey = hy + 0.8 * k;
    let (l, r2) = (s(-6.0, 0.8), s(6.0, 0.8));
    eye_front(cv, v, p.eyes, l.0, l.1, k, true, p.tilt);
    eye_front(cv, v, p.eyes, r2.0, r2.1, k, false, p.tilt);
    if p.wear == Wear::Glasses {
        for c in [l, r2] {
            v.fill(cv, &Shape::Ring { c, ro: 3.6 * k, ri: 3.0 * k }, b'X');
        }
        let _ = (edx, ey);
        v.line(cv, &[s(-2.6, 0.2), s(2.6, 0.2)], 0.3 * k, b'X');
    }
    packs::face_overlay(cv, v, p.pack, &s, k, false);
    let r = 0.33 * k;
    if !matches!(p.mouth, Mouth::Hiss | Mouth::Yawn) {
        v.fill(cv, &poly(&[s(-1.3, 3.2), s(1.3, 3.2), s(0.0, 4.6)]), b'p');
    }
    let comic = crate::art::is_comic();
    match p.mouth {
        Mouth::Small if comic => {
            // one confident cartoon stroke: a wide, easy smile
            v.line(cv, &[s(-3.0, 4.6), s(-1.6, 5.7), s(0.0, 6.0), s(1.6, 5.7), s(3.0, 4.6)], r, b'e');
            v.line(cv, &[s(-3.0, 4.6), s(-3.3, 4.2)], r, b'e');
            v.line(cv, &[s(3.0, 4.6), s(3.3, 4.2)], r, b'e');
        }
        Mouth::Smile if comic => {
            // big open grin with a strip of teeth
            v.fill(cv, &poly(&[s(-3.4, 4.4), s(3.4, 4.4), s(2.3, 6.6), s(0.0, 7.4), s(-2.3, 6.6)]), b'e');
            v.fill(cv, &poly(&[s(-3.0, 4.5), s(3.0, 4.5), s(2.6, 5.3), s(-2.6, 5.3)]), b'w');
            v.fill(cv, &ell(s(0.0, 6.6), (1.3 * k, 0.6 * k)), b'p');
        }
        Mouth::Small | Mouth::Lick => {
            v.line(cv, &[s(0.0, 4.4), s(0.0, 5.0)], r, b'e');
            v.line(cv, &[s(0.0, 5.0), s(-1.1, 5.9), s(-2.3, 5.2)], r, b'e');
            v.line(cv, &[s(0.0, 5.0), s(1.1, 5.9), s(2.3, 5.2)], r, b'e');
            if p.mouth == Mouth::Lick {
                v.fill(cv, &ell(s(0.0, 6.7), (0.9 * k, 1.2 * k)), b'p');
            }
        }
        Mouth::Open => {
            v.fill(cv, &ell(s(0.0, 6.2), (1.8 * k, 1.8 * k)), b'e');
            v.fill(cv, &ell(s(0.0, 7.0), (1.15 * k, 0.8 * k)), b'p');
        }
        Mouth::Hiss => {
            v.fill(cv, &ell(s(0.0, 5.6), (3.3 * k, 2.4 * k)), b'e');
            v.fill(cv, &ell(s(0.0, 6.8), (2.1 * k, 1.0 * k)), b'p');
            v.fill(cv, &poly(&[s(-2.4, 3.6), s(-1.2, 3.6), s(-1.8, 5.3)]), b'w');
            v.fill(cv, &poly(&[s(2.4, 3.6), s(1.2, 3.6), s(1.8, 5.3)]), b'w');
            v.fill(cv, &poly(&[s(-0.9, 2.6), s(0.9, 2.6), s(0.0, 3.4)]), b'p');
        }
        Mouth::Smile => {
            // open happy "D" smile with a little tongue
            v.fill(cv, &poly(&[s(-2.4, 4.8), s(2.4, 4.8), s(1.6, 6.4), s(0.0, 7.0), s(-1.6, 6.4)]), b'e');
            v.fill(cv, &ell(s(0.0, 6.3), (1.2 * k, 0.65 * k)), b'p');
        }
        Mouth::Chomp => v.line(cv, &[s(-1.7, 5.5), s(1.7, 5.5)], r, b'e'),
        Mouth::Yawn => {
            v.fill(cv, &ell(s(0.0, 5.8), (2.3 * k, 3.0 * k)), b'e');
            v.fill(cv, &ell(s(0.0, 7.5), (1.5 * k, 1.1 * k)), b'p');
            v.fill(cv, &poly(&[s(-0.9, 2.4), s(0.9, 2.4), s(0.0, 3.2)]), b'p');
        }
        Mouth::Flat => v.line(cv, &[s(-2.1, 6.3), s(-1.1, 5.5), s(1.1, 5.5), s(2.1, 6.3)], r, b'e'), // frown
        Mouth::O => {
            v.fill(cv, &ell(s(0.0, 6.0), (1.2 * k, 1.4 * k)), b'e');
            v.fill(cv, &ell(s(0.0, 6.4), (0.6 * k, 0.6 * k)), b'p');
        }
    }
    if p.blush || p.mouth == Mouth::Hiss {
        v.fill(cv, &ell(s(-8.4, 3.4), (1.7 * k, 0.9 * k)), b'r');
        v.fill(cv, &ell(s(8.4, 3.4), (1.7 * k, 0.9 * k)), b'r');
    }
    let wr = 0.24 * k;
    for sx in [-1.0f32, 1.0] {
        v.line(cv, &[s(11.8 * sx, 3.6), s(16.0 * sx, 2.7)], wr, b'O');
        v.line(cv, &[s(11.8 * sx, 5.0), s(16.0 * sx, 5.6)], wr, b'O');
    }
}

fn face_side(cv: &mut Canvas, v: &View, p: &Pose, hx: f32, hy: f32) {
    let s = |dx: f32, dy: f32| (hx + dx, hy + dy);
    if p.dog {
        let (ex, ey) = (3.6, 0.0);
        match p.eyes {
            Eyes::Blink | Eyes::Sleep | Eyes::Squeeze => v.line(cv, &[s(ex - 1.4, ey + 0.6), s(ex, ey + 1.2), s(ex + 1.4, ey + 0.6)], 0.4, b'e'),
            Eyes::Happy => v.line(cv, &[s(ex - 1.4, ey + 0.8), s(ex, ey - 0.6), s(ex + 1.4, ey + 0.8)], 0.4, b'e'),
            Eyes::Heart => {
                v.fill(cv, &ell(s(ex - 0.6, ey - 0.3), (0.8, 0.8)), b'h');
                v.fill(cv, &ell(s(ex + 0.6, ey - 0.3), (0.8, 0.8)), b'h');
                v.fill(cv, &poly(&[s(ex - 1.4, ey), s(ex + 1.4, ey), s(ex, ey + 1.6)]), b'h');
            }
            _ => {
                v.fill(cv, &ell(s(ex, ey), (1.3, 1.6)), b'e');
                v.fill(cv, &ell(s(ex + 0.3, ey - 0.6), (0.5, 0.5)), b'w');
                if p.eyes == Eyes::Angry {
                    v.line(cv, &[s(ex - 1.8, ey - 2.2), s(ex + 1.6, ey - 0.8)], 0.5, b'e');
                }
            }
        }
        v.fill(cv, &ell(s(4.0, -3.0), (0.8, 0.6)), b'6');
        v.fill(cv, &ell(s(13.6, 2.6), (1.3, 1.0)), b'e');
        match p.mouth {
            Mouth::Open | Mouth::O | Mouth::Yawn | Mouth::Hiss => {
                v.fill(cv, &ell(s(10.5, 5.6), (2.6, 1.4)), b'e');
                v.fill(cv, &ell(s(10.0, 6.2), (1.4, 0.7)), b'p');
            }
            _ => {
                v.line(cv, &[s(13.0, 3.8), s(11.5, 5.4), s(8.5, 5.2)], 0.3, b'e');
                if !matches!(p.mouth, Mouth::Flat | Mouth::Chomp) {
                    v.fill(cv, &ell(s(10.6, 6.3), (1.0, 1.4)), b'p');
                }
            }
        }
        return;
    }
    let (ex, ey) = (4.3, 0.6);
    let r = 0.4;
    match p.eyes {
        Eyes::Open | Eyes::LookL | Eyes::LookR | Eyes::Up => {
            v.fill(cv, &ell(s(ex, ey), (1.35, 1.85)), b'e');
            v.fill(cv, &ell(s(ex + 0.3, ey - 0.7), (0.55, 0.55)), b'w');
        }
        Eyes::Wide | Eyes::Plead => {
            v.fill(cv, &ell(s(ex, ey), (1.7, 2.2)), b'e');
            v.fill(cv, &ell(s(ex + 0.35, ey - 0.8), (0.7, 0.7)), b'w');
        }
        Eyes::Blink => v.line(cv, &[s(ex - 1.5, ey + 0.6), s(ex + 1.5, ey + 0.6)], r, b'e'),
        Eyes::Happy => v.line(cv, &[s(ex - 1.5, ey + 0.8), s(ex, ey - 0.6), s(ex + 1.5, ey + 0.8)], r, b'e'),
        Eyes::Sleep => v.line(cv, &[s(ex - 1.5, ey), s(ex, ey + 1.2), s(ex + 1.5, ey)], r, b'e'),
        Eyes::Angry => {
            v.fill(cv, &ell(s(ex, ey + 0.4), (1.3, 1.4)), b'e');
            v.line(cv, &[s(ex - 1.8, ey - 2.2), s(ex + 1.6, ey - 0.8)], 0.5, b'e');
        }
        Eyes::Heart => {
            v.fill(cv, &ell(s(ex - 0.6, ey - 0.3), (0.8, 0.8)), b'h');
            v.fill(cv, &ell(s(ex + 0.6, ey - 0.3), (0.8, 0.8)), b'h');
            v.fill(cv, &poly(&[s(ex - 1.4, ey), s(ex + 1.4, ey), s(ex, ey + 1.6)]), b'h');
        }
        Eyes::Squeeze => v.line(cv, &[s(ex - 1.2, ey - 1.2), s(ex + 1.0, ey), s(ex - 1.2, ey + 1.2)], r, b'e'),
        Eyes::Half => {
            v.fill(cv, &ell(s(ex, ey + 0.6), (1.3, 1.2)), b'e');
            v.line(cv, &[s(ex - 1.5, ey), s(ex + 1.5, ey)], 0.45, b'e');
        }
    }
    if p.wear == Wear::Glasses {
        v.fill(cv, &Shape::Ring { c: s(ex, ey), ro: 2.8, ri: 2.25 }, b'X');
    }
    v.fill(cv, &ell(s(10.2, 2.4), (0.95, 0.75)), b'p');
    match p.mouth {
        Mouth::Small | Mouth::Smile | Mouth::Chomp | Mouth::Flat | Mouth::Lick => {
            v.line(cv, &[s(9.9, 3.1), s(9.5, 4.4), s(8.3, 4.9)], 0.3, b'e');
            if p.mouth == Mouth::Lick {
                v.fill(cv, &ell(s(9.8, 5.3), (0.6, 0.8)), b'p');
            }
        }
        Mouth::Open | Mouth::O => {
            v.fill(cv, &ell(s(8.9, 4.8), (1.3, 1.2)), b'e');
            v.fill(cv, &ell(s(8.9, 5.3), (0.8, 0.5)), b'p');
        }
        Mouth::Hiss | Mouth::Yawn => {
            v.fill(cv, &ell(s(8.6, 4.9), (2.0, 1.7)), b'e');
            v.fill(cv, &ell(s(8.6, 5.7), (1.2, 0.7)), b'p');
            v.fill(cv, &poly(&[s(9.6, 3.4), s(10.4, 3.4), s(10.0, 4.8)]), b'w');
        }
    }
    if p.blush {
        v.fill(cv, &ell(s(4.8, 3.7), (1.4, 0.8)), b'r');
    }
    v.line(cv, &[s(10.4, 3.6), s(14.6, 3.0)], 0.24, b'O');
    v.line(cv, &[s(10.4, 4.7), s(14.6, 5.3)], 0.24, b'O');
}

#[cfg(test)]
mod raster_tests {
    use super::*;

    /// The fast rasteriser paths must match the per-pixel reference.
    #[test]
    fn fast_fill_matches_reference() {
        let bodies = [
            Body::Sit, Body::Loaf, Body::Curl, Body::Stand, Body::SideSit, Body::Stretch, Body::Crouch, Body::Pounce, Body::Arch,
            Body::StandUp, Body::Dangle, Body::BellyUp, Body::Knead,
        ];
        let (mut total, mut diff) = (0usize, 0usize);
        for dog in [false, true] {
            for &body in &bodies {
                for facing in [1, -1] {
                    for i in 0..6 {
                        let p = Pose {
                            body,
                            facing,
                            dog,
                            tail_phase: i as f32 * 1.1,
                            walk: if body == Body::Stand { Some(i as f32 * 0.9) } else { None },
                            tilt: if i % 2 == 0 { 0.12 } else { 0.0 },
                            ..Pose::default()
                        };
                        crate::art::set_dog(dog);
                        let rig = build(&p);
                        for d in [2, 3, 5] {
                            let view = View { cx: 142, oy: 102, d, mirror: facing < 0 };
                            let (bx0, by0) = ((142 - OX) * d, (102 - OY) * d);
                            let (bw, bh) = ((BW * d) as usize, (BH * d) as usize);
                            let area = Area { bx0, by0, bw, bh, clip: rig.clip.then_some(0.34) };
                            let (mut a, mut ta) = (vec![NONE; bw * bh], vec![0.0f32; bw * bh]);
                            let (mut b, mut tb) = (vec![NONE; bw * bh], vec![0.0f32; bw * bh]);
                            for (k, part) in rig.parts.iter().enumerate() {
                                fill_part(&part.s, k as u8, &view, &area, &mut a, &mut ta);
                                fill_part_ref(&part.s, k as u8, &view, &area, &mut b, &mut tb);
                            }
                            for j in 0..a.len() {
                                if b[j] != NONE {
                                    total += 1;
                                }
                                if a[j] != b[j] || (ta[j] - tb[j]).abs() > 1e-4 {
                                    diff += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        crate::art::set_dog(false);
        // float rounding on exact span edges may flip a rare boundary pixel
        assert!(diff * 2000 < total, "fast rasteriser differs: {diff} of {total} px");
        eprintln!("raster equivalence: {diff} differing px of {total}");
    }

    /// `cargo test --release raster_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn raster_speed() {
        let d = 3;
        let poses: Vec<Pose> = [Body::Sit, Body::Stand, Body::Loaf, Body::Curl, Body::Stretch]
            .iter()
            .flat_map(|&body| (0..8).map(move |i| Pose { body, tail_phase: i as f32 * 0.8, walk: (body == Body::Stand).then_some(i as f32), ..Pose::default() }))
            .collect();
        let view = View { cx: 142, oy: 102, d, mirror: false };
        let (bx0, by0) = ((142 - OX) * d, (102 - OY) * d);
        let (bw, bh) = ((BW * d) as usize, (BH * d) as usize);
        let rigs: Vec<Rig> = poses.iter().map(build).collect();
        for (name, fast) in [("reference", false), ("fast", true)] {
            let t0 = std::time::Instant::now();
            for rig in &rigs {
                let area = Area { bx0, by0, bw, bh, clip: rig.clip.then_some(0.34) };
                let (mut a, mut ta) = (vec![NONE; bw * bh], vec![0.0f32; bw * bh]);
                for (k, part) in rig.parts.iter().enumerate() {
                    if fast {
                        fill_part(&part.s, k as u8, &view, &area, &mut a, &mut ta);
                    } else {
                        fill_part_ref(&part.s, k as u8, &view, &area, &mut a, &mut ta);
                    }
                }
            }
            eprintln!("{name} fill: {:?} per pose", t0.elapsed() / rigs.len() as u32);
        }
        let mut cv = Canvas::new(176, 104, d as usize);
        let t0 = std::time::Instant::now();
        for p in &poses {
            cv.clear();
            draw_raw(&mut cv, p, 142, 102);
        }
        eprintln!("whole draw_raw: {:?} per pose", t0.elapsed() / poses.len() as u32);
        let names = ["build", "fill", "near", "colour", "strokes+details", "face"];
        for (i, n) in names.iter().enumerate() {
            eprintln!("  {n}: {} µs", STAGES[i].load(std::sync::atomic::Ordering::Relaxed) / 1000 / poses.len() as u64);
        }
    }
}
