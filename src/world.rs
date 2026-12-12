//! The screen is Poko's world: the bottom of the screen and the top edges of
//! your windows are platforms she walks on, jumps between, naps on and falls
//! off. Also: the laser dot, the ball and the toy belt that pops up when you
//! hover over her. Child module of `brain`.

use super::*;

/// A walkable surface in screen pixels. `id` 0 is the floor, otherwise the
/// X11 window whose top edge this is (one window can give several segments).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plat {
    pub x0: i32,
    pub x1: i32,
    pub y: i32,
    pub id: u32,
}

/// Ballistic flight (jumps, falls, being thrown).
#[derive(Clone, Copy, Debug)]
pub(super) struct Air {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub peak: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Why {
    Explore,
    Chase,
    Come,
    Command,
    Follow,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Nav {
    pub x: i32,
    pub plat: Plat,
    pub speed: i32,
    pub why: Why,
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub held: bool,
    pub spin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Toy {
    Laser,
    Ball,
    Treat,
    Food,
    Outfit,
    Talk,
    Settings,
    Close,
}

pub(super) const BELT: [(Toy, &str); 8] = [
    (Toy::Laser, "Laser"),
    (Toy::Ball, "Ball"),
    (Toy::Treat, "Treat"),
    (Toy::Food, "Food"),
    (Toy::Outfit, "Outfit"),
    (Toy::Talk, "Talk"),
    (Toy::Settings, "Settings"),
    (Toy::Close, "Close"),
];

pub(super) struct Belt {
    /// when it popped open (seconds), for the grow animation
    pub opened: f64,
    pub hover: Option<usize>,
    pub last_inside: f64,
}

const BELT_R: f32 = 6.2;
const BELT_GAP: f32 = 14.5;
/// hover this long before the belt pops up
const BELT_DELAY: f64 = 0.2;
/// the pop-up grow animation
const BELT_GROW: f64 = 0.14;

impl Brain {
    // ------------------------------------------------------------ geometry

    fn g(&self) -> f32 {
        // gravity in screen px/s², relative to her size
        620.0 * self.scale as f32
    }

    /// Her feet (bottom centre) in screen pixels.
    pub(super) fn feet(&self) -> (i32, i32) {
        (self.win.0 + CAT_CX * self.scale, self.win.1 + (GROUND + 1) * self.scale)
    }

    pub(super) fn set_feet(&mut self, x: i32, y: i32) {
        let s = self.scale;
        let (lo, hi) = self.x_range();
        let x = x.clamp(lo, hi.max(lo));
        self.win = (x - CAT_CX * s, y - (GROUND + 1) * s);
        self.fx.push(Fx::Move(self.win.0, self.win.1));
    }

    /// Where her feet may go horizontally without leaving the screen.
    pub(super) fn x_range(&self) -> (i32, i32) {
        let s = self.scale;
        (self.wa.0 + 30 * s, self.wa.0 + self.wa.2 - self.cfg.margin_right - 27 * s)
    }

    pub(super) fn floor(&self) -> Plat {
        Plat { x0: self.wa.0, x1: self.wa.0 + self.wa.2, y: self.corner.1 + (GROUND + 1) * self.scale, id: 0 }
    }

    /// The platform under her feet right now.
    pub(super) fn cur_plat(&self) -> Plat {
        let (fx, _) = self.feet();
        if self.plat != 0 {
            if let Some(p) = self.plats.iter().find(|p| p.id == self.plat && fx >= p.x0 - 4 && fx <= p.x1 + 4) {
                return *p;
            }
        }
        self.floor()
    }

    /// Up on a window (platforms are refreshed more often then).
    pub fn on_window(&self) -> bool {
        self.plat != 0 || self.nav.map(|n| n.plat.id != 0).unwrap_or(false)
    }

    pub fn airborne(&self) -> bool {
        self.air.is_some()
    }

    /// Animations that want 60 fps (flight, ball, laser).
    pub fn lively(&self) -> bool {
        self.air.is_some()
            || self.ball.map(|b| b.held || b.vx.abs() + b.vy.abs() > 1.0).unwrap_or(false)
            || matches!(self.fun, Fun::Laser { .. })
    }

    /// The first surface at or below a screen point.
    pub(super) fn plat_below(&self, x: i32, y: i32) -> Plat {
        let s = self.scale;
        let mut best = self.floor();
        for p in &self.plats {
            if x >= p.x0 + 8 * s && x <= p.x1 - 8 * s && p.y >= y - 6 * s && p.y < best.y {
                best = *p;
            }
        }
        best
    }

    /// Fresh platforms from the window manager (top edges of visible windows).
    pub fn set_platforms(&mut self, list: Vec<Plat>) {
        let s = self.scale;
        let old = self.cur_plat();
        let (fx, fy) = self.feet();
        let min_w = 56 * s;
        // a platform needs room above it for her head and must be on screen
        let top = self.wa.1 + 50 * s;
        let floor_y = self.floor().y;
        self.plats = list.into_iter().filter(|p| p.x1 - p.x0 >= min_w && p.y > top && p.y < floor_y - 30 * s).collect();
        if self.plat == 0 || self.air.is_some() || self.drag.is_some() || self.fixed_place() {
            return;
        }
        // ride along with the window she sits on, or fall when it goes away
        let same_w = |p: &Plat| p.x1 - p.x0 == old.x1 - old.x0;
        let cand = self
            .plats
            .iter()
            .filter(|p| p.id == old.id)
            .min_by_key(|p| ((p.x0 - old.x0).abs() + (p.y - old.y).abs()) as i64)
            .copied();
        match cand {
            Some(np) => {
                let dx = if same_w(&np) { np.x0 - old.x0 } else { 0 };
                let (nx, ny) = (fx + dx, np.y);
                if nx < np.x0 || nx > np.x1 {
                    self.fall(0.0);
                } else if (nx, ny) != (fx, fy) {
                    self.set_feet(nx, ny);
                }
            }
            None => self.fall(0.0),
        }
    }

    /// Teleports and sabotage put her in fixed spots: physics leave her alone there.
    pub(super) fn fixed_place(&self) -> bool {
        matches!(self.fun, Fun::Rift { .. } | Fun::Slash { .. } | Fun::Kidnap { .. } | Fun::Hide { .. }) || self.hidden_until > 0.0
    }

    pub(super) fn fall(&mut self, vx: f32) {
        let (fx, fy) = self.feet();
        self.air = Some(Air { x: fx as f32, y: fy as f32, vx, vy: 0.0, peak: fy as f32 });
        self.pending_jump = None;
        self.plat = 0;
        if self.mode == Mode::Sleep || self.mode == Mode::Doze {
            self.say_one(&["WAH!!", "MROW?!"], 1.5);
        }
        self.set_mode(Mode::Idle, 0.0);
    }

    /// Hop with a crouch first: lands on whatever surface she meets.
    pub(super) fn jump_to(&mut self, tx: i32, ty: i32) {
        let (fx, fy) = self.feet();
        let s = self.scale as f32;
        let g = self.g();
        let dist = (tx - fx).abs() as f32;
        let apex = fy.min(ty) as f32 - (12.0 * s + dist * 0.18).min(70.0 * s);
        let up = (fy as f32 - apex).max(1.0);
        let down = (ty as f32 - apex).max(1.0);
        let t = (2.0 * up / g).sqrt() + (2.0 * down / g).sqrt();
        let vx = (tx - fx) as f32 / t.max(0.05);
        let vy = -(2.0 * g * up).sqrt();
        self.air = Some(Air { x: fx as f32, y: fy as f32, vx, vy, peak: apex });
        self.plat = 0;
        self.sound(if up > 60.0 * s { Snd::Boing } else { Snd::Whoosh });
        if self.mode != Mode::Idle {
            self.set_mode(Mode::Idle, 0.0);
        }
    }

    /// Crouch for a moment, then jump (cartoon anticipation).
    pub(super) fn leap(&mut self, tx: i32, ty: i32) {
        if self.pending_jump.is_none() && self.air.is_none() {
            self.pending_jump = Some((self.t + 2, tx, ty));
        }
    }

    fn land(&mut self, p: Plat, x: f32, vy: f32, drop: f32) {
        let s = self.scale as f32;
        self.air = None;
        self.plat = p.id;
        self.set_feet(x.round() as i32, p.y);
        let hard = drop > 120.0 * s || vy > 220.0 * s;
        let cx = CAT_CX as f32;
        for i in 0..(if hard { 6 } else { 3 }) {
            let d = if i % 2 == 0 { -1.0 } else { 1.0 };
            let v = d * self.rng.range(0.4, 1.2);
            self.emit_v(PK::Dust, cx + d * 8.0, GROUND as f32 - 1.0, v, -0.2, 6);
        }
        if hard {
            self.sound(Snd::Thump);
        }
        if !matches!(self.fun, Fun::Laser { .. } | Fun::Ball { .. } | Fun::Zoomies { .. }) && self.nav.is_none() {
            self.set_mode(Mode::Land, if hard { 0.8 } else { 0.4 });
            if hard && drop > 300.0 * s && self.rng.chance(0.4) {
                self.say_one(&["NAILED IT ★", "10/10 LANDING", "*CATLIKE\nREFLEXES*", "I MEANT\nTO DO THAT"], 2.5);
            }
        }
        if p.id != 0 && self.nav.is_none() && matches!(self.fun, Fun::None) && self.rng.chance(0.3) {
            self.say_one(&["NICE VIEW\nFROM UP HERE", "MY WINDOW\nNOW ★", "*CLAIMS THIS\nWINDOW*"], 3.0);
        }
    }

    // ------------------------------------------------------------ per-frame physics

    /// Called every frame (up to 60 fps) with real time: flight, ball and laser.
    pub fn physics(&mut self, now: f64) {
        let dt = (now - self.phys_t).clamp(0.0, 0.05) as f32;
        self.phys_t = now;
        if dt <= 0.0 {
            return;
        }
        self.step_air(dt);
        self.step_ball(dt);
        if matches!(self.fun, Fun::Laser { .. }) {
            self.laser = self.pointer.map(|(x, y)| (x as f32, y as f32));
        } else {
            self.laser = None;
        }
    }

    fn step_air(&mut self, dt: f32) {
        let Some(mut a) = self.air else { return };
        let s = self.scale as f32;
        let g = self.g();
        let (lo, hi) = self.x_range();
        a.vy += g * dt;
        let (nx, ny) = (a.x + a.vx * dt, a.y + a.vy * dt);
        let mut nx = nx;
        if nx < lo as f32 || nx > hi as f32 {
            nx = nx.clamp(lo as f32, hi.max(lo) as f32);
            a.vx = -a.vx * 0.35;
        }
        let ny = ny.max(self.wa.1 as f32 + 52.0 * s);
        if a.vy > 0.0 {
            // the highest surface crossed this frame catches her
            let mut hit: Option<Plat> = None;
            let margin = 6.0 * s;
            for p in self.plats.iter().chain(std::iter::once(&self.floor())) {
                let py = p.y as f32;
                if a.y <= py + 0.5 && ny >= py && nx >= p.x0 as f32 + margin && nx <= p.x1 as f32 - margin && hit.map(|h| p.y < h.y).unwrap_or(true) {
                    hit = Some(*p);
                }
            }
            let floor = self.floor();
            if ny >= floor.y as f32 && hit.is_none() {
                hit = Some(floor);
            }
            if let Some(p) = hit {
                let drop = p.y as f32 - a.peak;
                self.land(p, nx, a.vy, drop);
                self.after_land();
                return;
            }
        }
        a.peak = a.peak.min(ny);
        a.x = nx;
        a.y = ny;
        self.air = Some(a);
        let s = self.scale;
        self.win = ((nx.round() as i32) - CAT_CX * s, (ny.round() as i32) - (GROUND + 1) * s);
        self.fx.push(Fx::Move(self.win.0, self.win.1));
        // pounce catches: the laser dot or the ball near her front paws
        let (hx, hy) = (nx, ny - 18.0 * self.scale as f32);
        if let (Fun::Laser { caught, .. }, Some((lx, ly))) = (&mut self.fun, self.laser) {
            let near = ((lx - hx).powi(2) + (ly - hy).powi(2)).sqrt() < 20.0 * self.scale as f32;
            if near && self.t > self.last_catch + 6 {
                *caught += 1;
                self.last_catch = self.t;
                let n = *caught;
                self.emit(PK::Star, CAT_CX as f32, (GROUND - 30) as f32);
                if n % 3 == 1 {
                    self.say_one(&["GOT IT!!", "GOTCHA! ★", "MINE!!"], 1.2);
                }
            }
        }
    }

    fn after_land(&mut self) {
        if let Fun::Ball { .. } = self.fun {
            self.try_bat();
        }
    }

    fn ball_r(&self) -> f32 {
        // matches the sprite (drawn at least 3x so it's easy to grab)
        4.4 * self.scale.max(3) as f32
    }

    fn step_ball(&mut self, dt: f32) {
        let Some(mut b) = self.ball else { return };
        if b.held {
            return;
        }
        let s = self.scale as f32;
        let r = self.ball_r();
        let g = self.g() * 0.9;
        b.vy += g * dt;
        let (nx, ny) = (b.x + b.vx * dt, b.y + b.vy * dt);
        let (lo, hi) = (self.wa.0 as f32 + r, (self.wa.0 + self.wa.2) as f32 - r);
        let mut nx = nx;
        if nx < lo || nx > hi {
            nx = nx.clamp(lo, hi);
            b.vx = -b.vx * 0.7;
            if b.vx.abs() > 80.0 * s {
                self.sound(Snd::Pop);
            }
        }
        let mut ny = ny.max(self.wa.1 as f32 + r);
        if b.vy > 0.0 {
            let foot = b.y + r;
            let nfoot = ny + r;
            let mut hit: Option<i32> = None;
            for p in self.plats.iter().chain(std::iter::once(&self.floor())) {
                if foot <= p.y as f32 + 0.5 && nfoot >= p.y as f32 && nx >= p.x0 as f32 && nx <= p.x1 as f32 && hit.map(|h| p.y < h).unwrap_or(true) {
                    hit = Some(p.y);
                }
            }
            let fl = self.floor().y;
            if nfoot >= fl as f32 && hit.is_none() {
                hit = Some(fl);
            }
            if let Some(py) = hit {
                ny = py as f32 - r;
                if b.vy > 90.0 * s {
                    self.sound(Snd::Bell);
                }
                b.vy = -b.vy * 0.55;
                if b.vy.abs() < 40.0 * s {
                    b.vy = 0.0;
                }
                b.vx *= 0.9;
            }
        }
        // rolling friction when resting on something
        if b.vy == 0.0 {
            b.vx *= (1.0 - 1.8 * dt).max(0.0);
            if b.vx.abs() < 4.0 * s {
                b.vx = 0.0;
            }
        }
        b.spin += b.vx * dt / r;
        b.x = nx;
        b.y = ny;
        self.ball = Some(b);
    }

    // ------------------------------------------------------------ per-tick movement

    /// Called from `tick`: settle onto surfaces, jumps, navigation, following.
    pub(super) fn step_world(&mut self, now: f64) {
        if self.drag.is_some() || self.fixed_place() {
            return;
        }
        if let Some((at, tx, ty)) = self.pending_jump {
            if self.t >= at {
                self.pending_jump = None;
                self.jump_to(tx, ty);
            }
            return;
        }
        if self.air.is_some() {
            return;
        }
        // standing on nothing? (window closed / moved away, or teleported)
        let (fx, fy) = self.feet();
        let cur = self.cur_plat();
        if (fy - cur.y).abs() > 2 {
            let here = self.plats.iter().chain(std::iter::once(&self.floor())).find(|p| (fy - p.y).abs() <= 2 && fx >= p.x0 && fx <= p.x1).copied();
            match here {
                Some(p) => self.plat = p.id,
                None => {
                    self.fall(0.0);
                    return;
                }
            }
        }
        if self.follow && self.nav.is_none() && !self.busy() && !self.menu_shown {
            if let Some((px, py)) = self.pointer {
                let p = self.plat_below(px, py);
                let far = (px - fx).abs() > 70 * self.scale || p.y != cur.y;
                if far && self.mt > 3 {
                    self.nav = Some(Nav { x: px, plat: p, speed: 4, why: Why::Follow });
                }
            }
        }
        self.step_nav(now);
    }

    fn step_nav(&mut self, _now: f64) {
        let Some(nav) = self.nav else { return };
        if !matches!(self.mode, Mode::Idle | Mode::Walk | Mode::Look | Mode::Land) && !self.busy() {
            // she's in the middle of something (eating, a reaction...)
            return;
        }
        let s = self.scale;
        let cur = self.cur_plat();
        let (fx, fy) = self.feet();
        let tgt = if nav.plat.id == 0 { self.floor() } else { self.plats.iter().filter(|p| p.id == nav.plat.id).min_by_key(|p| (p.y - nav.plat.y).abs() + (p.x0 - nav.plat.x0).abs()).copied().unwrap_or(nav.plat) };
        if !self.plats.contains(&tgt) && tgt.id != 0 {
            self.nav = None;
            self.stop_walk();
            return;
        }
        let same = tgt.id == cur.id && tgt.y == cur.y && fx >= tgt.x0 && fx <= tgt.x1;
        let (lo, hi) = self.x_range();
        if same {
            let tx = nav.x.clamp(tgt.x0 + 14 * s, tgt.x1 - 14 * s).clamp(lo, hi);
            if self.walk_feet(tx, nav.speed) {
                self.nav = None;
                self.stop_walk();
                self.arrived(nav.why);
            }
            return;
        }
        let tx = nav.x.clamp(tgt.x0 + 18 * s, tgt.x1 - 18 * s).clamp(lo, hi);
        let take = tx.clamp(cur.x0 + 12 * s, cur.x1 - 12 * s).clamp(lo, hi);
        let reach = (self.wa.2 as f32 * 0.38) as i32;
        let limit = (self.wa.3 as f32 * 0.72) as i32;
        if fy - tgt.y > limit {
            // too high for one jump: climb via a stepping-stone window in between
            let step = self
                .plats
                .iter()
                .filter(|p| p.y < fy - 20 * s && fy - p.y <= limit && p.y > tgt.y && p.y - tgt.y <= limit * 2)
                .min_by_key(|p| {
                    let px = nav.x.clamp(p.x0, p.x1);
                    (p.y - tgt.y) + (px - fx).abs() / 3
                })
                .copied();
            match step {
                Some(p) => {
                    let sx = nav.x.clamp(p.x0 + 18 * s, p.x1 - 18 * s).clamp(lo, hi);
                    let take = sx.clamp(cur.x0 + 12 * s, cur.x1 - 12 * s).clamp(lo, hi);
                    if (fx - take).abs() > 3 * s {
                        self.walk_feet(take, nav.speed);
                    } else {
                        self.stop_walk();
                        let land_x = (take + (sx - take).clamp(-reach, reach)).clamp(p.x0 + 10 * s, p.x1 - 10 * s);
                        self.leap(land_x, p.y);
                    }
                }
                None => {
                    self.nav = None;
                    self.stop_walk();
                    self.say_one(&["TOO HIGH!\nEVEN FOR ME", "HMM... NOPE."], 2.5);
                }
            }
            return;
        }
        if (fx - take).abs() > 3 * s {
            self.walk_feet(take, nav.speed);
            return;
        }
        let land_x = (take + (tx - take).clamp(-reach, reach)).clamp(tgt.x0 + 10 * s, tgt.x1 - 10 * s);
        self.stop_walk();
        self.leap(land_x, tgt.y);
    }

    fn stop_walk(&mut self) {
        self.walk_to = None;
        if self.mode == Mode::Walk {
            self.set_mode(Mode::Idle, 0.0);
        }
    }

    /// Walk her feet toward a screen x; true when there.
    fn walk_feet(&mut self, tx: i32, speed: i32) -> bool {
        let target = tx - CAT_CX * self.scale;
        self.walk_to = Some(target);
        self.walk_speed = speed;
        if self.mode != Mode::Walk && (matches!(self.mode, Mode::Idle | Mode::Look | Mode::Land) || self.busy()) {
            self.mode = Mode::Walk;
            self.mt = 0;
            self.mlen = 0;
        }
        self.step_toward(target, speed)
    }

    fn arrived(&mut self, why: Why) {
        match why {
            Why::Explore => {
                // something to do at the destination
                let on_window = self.plat != 0;
                let r = self.rng.f();
                if on_window && r < 0.25 {
                    let d = self.rng.range(25.0, 70.0);
                    self.stance = Body::Loaf;
                    self.set_mode(Mode::Sleep, d);
                } else if r < 0.45 {
                    self.set_mode(Mode::Look, 3.0);
                } else if r < 0.6 {
                    self.set_mode(Mode::Sniff, 3.0);
                } else if r < 0.75 {
                    self.set_mode(Mode::Groom, 3.5);
                } else {
                    let opts = [Body::Sit, Body::Loaf, Body::SideSit];
                    self.stance = opts[(self.rng.next() % 3) as usize];
                    self.set_mode(Mode::Idle, 0.0);
                }
            }
            Why::Come => {
                self.say_one(&["HERE I AM ♥", "YOU CALLED? ♥", "MRRP?"], 2.5);
                self.set_mode(Mode::Happy, 1.5);
                self.sound(Snd::Chirp);
            }
            Why::Command => {
                self.set_mode(Mode::Idle, 0.0);
                self.stance = Body::Sit;
            }
            Why::Chase | Why::Follow => {}
        }
    }

    /// Wander somewhere: a window top (the higher and wider the better), or along the floor.
    pub(super) fn explore(&mut self) {
        let s = self.scale;
        let (lo, hi) = self.x_range();
        let tops: Vec<Plat> = self.plats.clone();
        let (fx, _) = self.feet();
        let up = !tops.is_empty() && self.rng.chance(0.55);
        let (x, p) = if up {
            let p = tops[(self.rng.next() % tops.len() as u64) as usize];
            let x = self.rng.range((p.x0 + 20 * s) as f32, (p.x1 - 20 * s).max(p.x0 + 21 * s) as f32) as i32;
            (x, p)
        } else {
            let span = (hi - lo).max(1) as f32;
            let mut x = self.rng.range(lo as f32, hi as f32) as i32;
            if (x - fx).abs() < (span * 0.12) as i32 {
                x = if fx > (lo + hi) / 2 { fx - (span * 0.3) as i32 } else { fx + (span * 0.3) as i32 };
            }
            (x.clamp(lo, hi), self.floor())
        };
        let speed = match self.st.activity {
            0 => 1,
            1 => 2,
            2 => 3,
            _ => 5,
        };
        self.nav = Some(Nav { x, plat: p, speed, why: Why::Explore });
        if self.rng.chance(0.15) {
            self.say_one(&["ADVENTURE\nTIME ★", "LET'S SEE\nWHAT'S THERE", "*TROTS OFF*", "PATROL TIME"], 2.5);
        }
    }

    /// "come here" / follow: walk or jump to the surface under the cursor.
    pub(super) fn come_to_pointer(&mut self) {
        if let Some((px, py)) = self.pointer {
            let p = self.plat_below(px, py);
            self.nav = Some(Nav { x: px, plat: p, speed: 4, why: Why::Come });
            self.say_one(&["COMING! ♥", "ON MY WAY!", "MRRP!"], 1.5);
        }
    }

    pub(super) fn go_to(&mut self, x: i32, p: Plat, speed: i32) {
        self.nav = Some(Nav { x, plat: p, speed, why: Why::Command });
    }

    // ------------------------------------------------------------ chase games

    /// Laser and ball: run to the target's surface and pounce when close.
    pub(super) fn chase(&mut self, tx: f32, ty: f32, pounce_cd: u64) {
        if self.air.is_some() || self.pending_jump.is_some() {
            return;
        }
        let s = self.scale;
        let (fx, fy) = self.feet();
        let (tx, ty) = (tx as i32, ty as i32);
        let p = self.plat_below(tx, ty);
        let cur = self.cur_plat();
        let close = (tx - fx).abs() < 26 * s;
        let same = p.id == cur.id && p.y == cur.y;
        if same && close {
            self.nav = None;
            let above = fy - ty;
            if above < 110 * s && self.t >= self.next_pounce {
                self.next_pounce = self.t + pounce_cd;
                self.walk_to = None;
                let lx = tx + (tx - fx).signum() * 6 * s;
                if above > 30 * s {
                    // straight up at it
                    self.leap(lx, cur.y);
                } else {
                    self.leap(lx, cur.y);
                }
            } else if self.mode == Mode::Walk {
                self.mode = Mode::Idle;
            }
            return;
        }
        if !same && fy - ty < 140 * s && ty < fy && (tx - fx).abs() < 26 * s && p.y > fy {
            // the target is above her in mid-air: jump at it
            if self.t >= self.next_pounce {
                self.next_pounce = self.t + pounce_cd;
                self.leap(tx, cur.y);
            }
            return;
        }
        let speed = if (tx - fx).abs() > 90 * s { 11 } else { 7 };
        let renav = match self.nav {
            Some(n) => n.plat.id != p.id || n.plat.y != p.y || (n.x - tx).abs() > 8 * s,
            None => true,
        };
        if renav {
            self.nav = Some(Nav { x: tx, plat: p, speed, why: Why::Chase });
        }
    }

    pub(super) fn ball_spawn(&mut self, alone: bool) {
        let (fx, fy) = self.feet();
        let s = self.scale as f32;
        let dir = if fx > (self.wa.0 + self.wa.2 / 2) { -1.0 } else { 1.0 };
        self.ball = Some(Ball {
            x: fx as f32 + dir * 18.0 * s,
            y: fy as f32 - 30.0 * s,
            vx: dir * 120.0 * s,
            vy: -60.0 * s,
            held: false,
            spin: 0.0,
        });
        self.fun = Fun::Ball { until: self.now + if alone { self.rng.range(20.0, 40.0) as f64 } else { 90.0 }, hits: 0, alone };
        self.sound(Snd::Bell);
        if !alone {
            self.say("BALL!! ♥\n(THROW IT!)", 3.0);
        } else {
            self.say_one(&["*FINDS HER\nBALL*", "BALL TIME!"], 2.0);
        }
    }

    /// Bat the ball if it's right at her paws.
    pub(super) fn try_bat(&mut self) -> bool {
        let Some(mut b) = self.ball else { return false };
        if b.held {
            return false;
        }
        let s = self.scale as f32;
        let (fx, fy) = self.feet();
        let near = (b.x - fx as f32).abs() < 22.0 * s && (b.y - (fy as f32 - 8.0 * s)).abs() < 26.0 * s;
        if !near {
            return false;
        }
        // mostly away from the nearest screen edge, sometimes a big lob
        let mid = (self.wa.0 + self.wa.2 / 2) as f32;
        let dir = if self.rng.chance(0.75) { if b.x < mid { 1.0 } else { -1.0 } } else if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        let lob = self.rng.chance(0.3);
        b.vx = dir * self.rng.range(140.0, if lob { 260.0 } else { 420.0 }) * s;
        b.vy = -self.rng.range(if lob { 260.0 } else { 90.0 }, if lob { 420.0 } else { 220.0 }) * s;
        self.ball = Some(b);
        let snd = if self.rng.chance(0.5) { Snd::Squeak } else { Snd::Bell };
        self.sound(snd);
        if let Fun::Ball { hits, .. } = &mut self.fun {
            *hits += 1;
        }
        self.emit(PK::Sparkle, CAT_CX as f32 + dir * 10.0, (GROUND - 8) as f32);
        true
    }

    pub fn toy_down(&mut self, rx: i32, ry: i32, now: f64) {
        if let Some(b) = &mut self.ball {
            b.held = true;
            b.vx = 0.0;
            b.vy = 0.0;
            self.toy_trail.clear();
            self.toy_trail.push_back((now, rx, ry));
            if !matches!(self.fun, Fun::Ball { .. }) {
                self.fun = Fun::Ball { until: now + 90.0, hits: 0, alone: false };
            }
            if let Fun::Ball { until, alone, .. } = &mut self.fun {
                *until = now + 90.0;
                *alone = false;
            }
        }
    }

    pub fn toy_motion(&mut self, rx: i32, ry: i32, now: f64) {
        if let Some(b) = &mut self.ball {
            if b.held {
                b.x = rx as f32;
                b.y = ry as f32;
                self.toy_trail.push_back((now, rx, ry));
                while self.toy_trail.len() > 6 {
                    self.toy_trail.pop_front();
                }
            }
        }
    }

    pub fn toy_up(&mut self, now: f64) {
        let v = throw_velocity(&self.toy_trail, now);
        let s = self.scale as f32;
        if let Some(b) = &mut self.ball {
            if b.held {
                b.held = false;
                let max = 1400.0 * s / 4.0;
                b.vx = v.0.clamp(-max, max);
                b.vy = v.1.clamp(-max, max);
                if v.0.abs() + v.1.abs() > 200.0 {
                    self.say_one(&["!!!", "I'LL GET IT!", "MINE!!"], 1.2);
                    self.sound(Snd::Excited);
                }
            }
        }
        self.toy_trail.clear();
    }

    // ------------------------------------------------------------ toy belt

    /// The part of her window that is on screen (window-logical x range).
    pub(super) fn visible_x(&self) -> (f32, f32) {
        let s = self.scale.max(1);
        let lo = ((self.wa.0 - self.win.0) as f32 / s as f32).max(0.0);
        let hi = ((self.wa.0 + self.wa.2 - self.win.0) as f32 / s as f32).min(W as f32);
        (lo, hi.max(lo))
    }

    /// Belt button centres in window-logical coordinates. They stay on the
    /// visible part of the screen: near an edge the belt wraps into rows.
    pub(super) fn belt_slots(&self) -> Vec<(f32, f32)> {
        let n = BELT.len();
        let (vlo, vhi) = self.visible_x();
        let (lo, hi) = (vlo + BELT_R + 3.0, (vhi - BELT_R - 3.0).max(vlo + BELT_R + 3.0));
        let cols = (((hi - lo) / BELT_GAP).floor() as usize + 1).clamp(1, n);
        let rows = n.div_ceil(cols);
        // just above her head as it was last drawn (lower when she's curled up)
        // (min can pass max when a narrow visible strip wraps the belt into many rows)
        let top = BELT_R + 10.0 + (rows - 1) as f32 * (BELT_R * 2.0 + 3.0);
        let base = (self.head_y.get() as f32 - 10.0).clamp(top, (self.head_top() + 6.0).max(top));
        let mut v = Vec::with_capacity(n);
        for r in 0..rows {
            let in_row = (n - r * cols).min(cols);
            let span = (in_row - 1) as f32 * BELT_GAP;
            // centred over her head, pushed inwards to stay on screen
            let x0 = (CAT_CX as f32 - span / 2.0).min(hi - span).max(lo);
            let y = base - r as f32 * (BELT_R * 2.0 + 3.0);
            for i in 0..in_row {
                let k = r * cols + i;
                v.push((x0 + i as f32 * BELT_GAP, y + if rows == 1 && k % 2 == 1 { -3.0 } else { 0.0 }));
            }
        }
        v
    }

    pub(super) fn belt_hit(&self, lx: f32, ly: f32) -> Option<usize> {
        self.belt.as_ref()?;
        self.belt_slots().iter().position(|&(x, y)| (lx - x).powi(2) + (ly - y).powi(2) <= (BELT_R + 1.5).powi(2))
    }

    /// Hover over Poko for a moment and her toys pop up around her head.
    pub(super) fn step_belt(&mut self, now: f64) {
        let s = self.scale;
        let inside = |b: &Brain, lx: f32, ly: f32| -> bool {
            let cat = (lx - CAT_CX as f32).abs() <= 26.0 && ly >= b.head_y.get() as f32 - 2.0 && ly <= GROUND as f32 + 2.0;
            let slots = b.belt_slots();
            let (x0, x1) = slots.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.0), a.1.max(s.0)));
            let (y0, y1) = slots.iter().fold((f32::MAX, f32::MIN), |a, s| (a.0.min(s.1), a.1.max(s.1)));
            let belt = b.belt.is_some() && ly >= y0 - 16.0 && ly <= y1 + 12.0 && lx >= x0 - 8.0 && lx <= x1 + 8.0;
            cat || belt
        };
        // (on Wayland the polled pointer freezes once it's over a native window:
        // trust the leave event over it)
        let p = self.pointer.filter(|_| !self.pointer_left).map(|(px, py)| ((px - self.win.0) as f32 / s as f32, (py - self.win.1) as f32 / s as f32));
        let blocked = self.drag.is_some() || self.menu_shown || self.air.is_some() || self.bar.is_some() || self.hidden_until > 0.0;
        let over = !blocked && p.map(|(x, y)| inside(self, x, y)).unwrap_or(false);
        if over {
            if self.belt.is_none() {
                let since = *self.hover_since.get_or_insert(now);
                if now - since >= BELT_DELAY {
                    self.belt = Some(Belt { opened: now, hover: None, last_inside: now });
                    self.sound(Snd::Pop);
                }
            }
            if let Some(b) = &mut self.belt {
                b.last_inside = now;
            }
        } else {
            self.hover_since = None;
        }
        let hover = p.and_then(|(x, y)| self.belt_hit(x, y));
        if let Some(b) = &mut self.belt {
            b.hover = hover;
            if blocked || now - b.last_inside > 1.1 {
                self.belt = None;
            }
        }
    }

    pub(super) fn belt_click(&mut self, i: usize, now: f64) {
        self.belt = None;
        self.hover_since = Some(now + 2.0);
        let toy = BELT[i].0;
        match toy {
            Toy::Laser => self.act(Act::Laser, now),
            Toy::Ball => self.act(Act::Ball, now),
            Toy::Treat => self.act(Act::Treat, now),
            Toy::Food => self.act(Act::Feed, now),
            Toy::Outfit => self.act(Act::NextOutfit, now),
            Toy::Talk => self.act(Act::TalkBar, now),
            Toy::Settings => self.act(Act::Panel, now),
            // stays shut until the pointer leaves her
            Toy::Close => self.hover_since = Some(f64::INFINITY),
        }
    }

    /// The pointer is over one of her toy buttons.
    pub fn hand_cursor(&self) -> bool {
        self.belt.as_ref().map(|b| b.hover.is_some()).unwrap_or(false)
    }

    /// True while the belt is mid-animation (render at full frame rate then).
    pub fn belt_animating(&self, now: f64) -> bool {
        self.belt.as_ref().map(|b| now - b.opened < BELT_GROW + 0.02).unwrap_or(false)
    }

    pub(super) fn draw_belt(&self, cv: &mut Canvas, now: f64) {
        let Some(b) = &self.belt else { return };
        // ease-out-back: pops slightly past full size, then settles
        let k = ((now - b.opened) / BELT_GROW).clamp(0.0, 1.0) as f32;
        let grow = 1.0 + 2.2 * (k - 1.0).powi(3) + 1.2 * (k - 1.0).powi(2);
        for (i, &(x, y)) in self.belt_slots().iter().enumerate() {
            let r = BELT_R * (0.4 + 0.6 * grow);
            let hov = b.hover == Some(i);
            let yy = y - if hov { 1.0 } else { 0.0 };
            art::vcircle(cv, x, yy, r + if hov { 0.6 } else { 0.0 }, if hov { b'm' } else { b'b' }, b'o');
            if grow < 1.0 {
                continue;
            }
            draw_toy_icon(cv, BELT[i].0, x, yy, self.is_dog(), self.t);
        }
        if let Some(i) = b.hover {
            let (x, y) = self.belt_slots()[i];
            let label = BELT[i].1;
            let w = art::text_width(label, cv.d);
            let (vlo, vhi) = self.visible_x();
            let lx = (x as i32 - w / 2).clamp(vlo as i32 + 1, (vhi as i32 - w - 1).max(vlo as i32 + 1));
            art::draw_text(cv, label, lx, (y - BELT_R - 8.5) as i32, b'o');
        }
    }
}

/// Little vector icons for the belt, drawn in logical units around (x, y).
fn draw_toy_icon(cv: &mut Canvas, toy: Toy, x: f32, y: f32, dog: bool, t: u64) {
    match toy {
        Toy::Laser => {
            art::vline(cv, (x - 3.0, y + 3.0), (x + 1.2, y - 1.2), 0.9, b'S');
            art::vcircle(cv, x + 1.6, y - 1.6, 1.5, b'a', b'S');
            if t % 6 < 3 {
                art::vcircle(cv, x + 1.6, y - 1.6, 0.6, b'w', b'w');
            }
        }
        Toy::Ball => {
            art::vcircle(cv, x, y, 3.0, if dog { b'R' } else { b'v' }, b'O');
            art::vline(cv, (x - 2.0, y - 1.0), (x + 2.0, y + 1.2), 0.5, if dog { b'w' } else { b'V' });
        }
        Toy::Treat => {
            art::vpoly(cv, &[(x - 3.2, y), (x - 0.5, y - 1.8), (x + 1.6, y), (x - 0.5, y + 1.8)], b'k', b'O');
            art::vpoly(cv, &[(x + 1.4, y), (x + 3.4, y - 1.6), (x + 3.4, y + 1.6)], b'k', b'O');
        }
        Toy::Food => {
            art::vpoly(cv, &[(x - 3.6, y - 0.4), (x + 3.6, y - 0.4), (x + 2.4, y + 2.6), (x - 2.4, y + 2.6)], b'B', b'O');
            art::vcircle(cv, x - 1.2, y - 1.0, 1.0, b'n', b'n');
            art::vcircle(cv, x + 1.0, y - 1.2, 1.0, b'n', b'n');
        }
        Toy::Outfit => {
            // a bow
            art::vpoly(cv, &[(x, y), (x - 3.4, y - 2.2), (x - 3.4, y + 2.2)], b'M', b'O');
            art::vpoly(cv, &[(x, y), (x + 3.4, y - 2.2), (x + 3.4, y + 2.2)], b'M', b'O');
            art::vcircle(cv, x, y, 1.0, b'N', b'O');
        }
        Toy::Talk => {
            art::vcircle(cv, x, y - 0.4, 3.0, b'w', b'O');
            art::vpoly(cv, &[(x - 1.6, y + 1.8), (x - 2.8, y + 3.4), (x - 0.2, y + 2.4)], b'w', b'O');
            for k in -1..=1 {
                art::vcircle(cv, x + k as f32 * 1.2, y - 0.4, 0.35, b'O', b'O');
            }
        }
        Toy::Settings => {
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::PI / 3.0;
                art::vline(cv, (x, y), (x + a.cos() * 3.0, y + a.sin() * 3.0), 1.1, b'q');
            }
            art::vcircle(cv, x, y, 2.0, b'q', b'O');
            art::vcircle(cv, x, y, 0.8, b'b', b'O');
        }
        Toy::Close => {
            art::vline(cv, (x - 2.2, y - 2.2), (x + 2.2, y + 2.2), 1.0, b'O');
            art::vline(cv, (x - 2.2, y + 2.2), (x + 2.2, y - 2.2), 1.0, b'O');
        }
    }
}

/// Fling speed (px/s) from the last few pointer samples.
pub(super) fn throw_velocity(trail: &VecDeque<(f64, i32, i32)>, now: f64) -> (f32, f32) {
    let recent: Vec<&(f64, i32, i32)> = trail.iter().filter(|p| now - p.0 < 0.12).collect();
    if recent.len() < 2 {
        return (0.0, 0.0);
    }
    let (a, b) = (recent[0], recent[recent.len() - 1]);
    let dt = (b.0 - a.0).max(0.016) as f32;
    ((b.1 - a.1) as f32 / dt, (b.2 - a.2) as f32 / dt)
}

/// Draw the laser dot sprite (palette canvas, transparent background).
pub fn draw_laser(cv: &mut Canvas, t: u64) {
    cv.clear();
    let c = cv.lw as f32 / 2.0;
    let pulse = if t % 4 < 2 { 0.3 } else { 0.0 };
    art::vcircle(cv, c, c, 2.6 + pulse, b'a', b'S');
    art::vcircle(cv, c, c, 1.2, b'M', b'M');
    art::vcircle(cv, c - 0.4, c - 0.4, 0.55, b'w', b'w');
}

/// Draw the ball sprite.
pub fn draw_ball(cv: &mut Canvas, spin: f32, dog: bool) {
    cv.clear();
    let c = cv.lw as f32 / 2.0;
    let r = 4.4;
    art::vcircle(cv, c, c, r, if dog { b'R' } else { b'v' }, b'O');
    // stripes that rotate with the roll
    for k in 0..2 {
        let a = spin + k as f32 * std::f32::consts::PI;
        let (dx, dy) = (a.cos() * r * 0.75, a.sin() * r * 0.75);
        art::vline(cv, (c - dy * 0.3, c + dx * 0.3), (c + dx, c + dy), 0.7, if dog { b'w' } else { b'V' });
    }
    art::vcircle(cv, c - 1.5, c - 1.6, 0.8, b'w', b'w');
}

/// Visible top edges of windows, given bottom-to-top (x, y, w, h, id, walkable):
/// the parts of each top edge that no window above covers.
pub fn top_edges(rects: &[(i32, i32, i32, i32, u32, bool)]) -> Vec<Plat> {
    let mut out = Vec::new();
    for (i, &(x, y, w, _, id, walk)) in rects.iter().enumerate() {
        if !walk {
            continue;
        }
        let mut segs = vec![(x, x + w)];
        for &(ox, oy, ow, oh, _, _) in &rects[i + 1..] {
            if oy <= y && oy + oh > y {
                let (a, b) = (ox, ox + ow);
                segs = segs
                    .into_iter()
                    .flat_map(|(s0, s1)| {
                        let mut v = Vec::new();
                        if a > s0 {
                            v.push((s0, a.min(s1)));
                        }
                        if b < s1 {
                            v.push((b.max(s0), s1));
                        }
                        v.into_iter().filter(|(p, q)| q > p)
                    })
                    .collect();
            }
        }
        for (x0, x1) in segs {
            if x1 - x0 >= 60 {
                out.push(Plat { x0, x1, y, id });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_clipped_by_windows_above() {
        // a wide window, with a smaller one on top covering the middle of its top edge
        let r = [(0, 100, 1000, 500, 1, true), (300, 50, 200, 300, 2, true)];
        let e = top_edges(&r);
        assert_eq!(e, vec![Plat { x0: 0, x1: 300, y: 100, id: 1 }, Plat { x0: 500, x1: 1000, y: 100, id: 1 }, Plat { x0: 300, x1: 500, y: 50, id: 2 }]);
    }
}

#[cfg(test)]
mod belt_tests {
    use super::*;
    /// Near a screen edge the toy belt wraps and stays fully on screen.
    #[test]
    fn belt_can_always_be_closed() {
        let mut b = Brain::for_preview();
        let s = b.scale;
        let mut now = b.now + 10.0;
        b.tick(now);
        // hover over her head: the belt pops open
        let over = (b.win.0 + CAT_CX * s, b.win.1 + (GROUND - 20) * s);
        b.pointer = Some(over);
        for _ in 0..4 {
            now += 0.1;
            b.step_belt(now);
        }
        assert!(b.belt.is_some(), "opens on hover");
        // the pointer goes over a native Wayland window: the polled position
        // freezes on her, but the leave event closes the belt after the grace
        b.on_pointer_left(true);
        now += 1.3;
        b.step_belt(now);
        assert!(b.belt.is_none(), "closes after the pointer left, even with a stale position");
        // the × button closes it and it stays shut while you're still on her
        b.on_pointer_left(false);
        for _ in 0..4 {
            now += 0.1;
            b.step_belt(now);
        }
        assert!(b.belt.is_some());
        let close = BELT.iter().position(|t| matches!(t.0, Toy::Close)).unwrap();
        b.belt_click(close, now);
        for _ in 0..30 {
            now += 0.1;
            b.step_belt(now);
        }
        assert!(b.belt.is_none(), "× keeps it closed while hovering");
        b.pointer = Some((over.0 + 2000, over.1));
        now += 0.1;
        b.step_belt(now);
        b.pointer = Some(over);
        for _ in 0..4 {
            now += 0.1;
            b.step_belt(now);
        }
        assert!(b.belt.is_some(), "after leaving and coming back it opens again");
    }

    #[test]
    fn belt_stays_on_screen() {
        let mut b = Brain::for_preview();
        let s = b.scale;
        for wx in [b.min_x(), b.min_x() + 20 * s, b.wa.0 + b.wa.2 / 2, b.wa.0 + b.wa.2 - (CAT_CX + 20) * s] {
            b.win.0 = wx;
            let (lo, hi) = b.visible_x();
            let slots = b.belt_slots();
            assert_eq!(slots.len(), BELT.len());
            for (x, y) in &slots {
                assert!(*x - BELT_R >= lo - 0.5 && *x + BELT_R <= hi + 0.5, "slot x {x} outside visible {lo}..{hi} at win {wx}");
                assert!(*y - BELT_R >= 0.0, "slot above the window");
            }
            // buttons never overlap
            for i in 0..slots.len() {
                for j in i + 1..slots.len() {
                    let d = ((slots[i].0 - slots[j].0).powi(2) + (slots[i].1 - slots[j].1).powi(2)).sqrt();
                    assert!(d >= BELT_R * 2.0 - 0.5, "slots {i} and {j} overlap");
                }
            }
        }
    }
}
