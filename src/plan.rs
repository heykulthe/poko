//! Coherent behaviour: what she does next depends on what she just did.
//!
//! The idle picker used to roll independently every time, so she could play
//! ball, nap for 15 seconds, wake, and nap again. The planner adds:
//! - follow-up sequences (play → rest → groom; yawn → settle → sleep;
//!   wake → stretch → groom), run before any new random pick;
//! - real naps (minutes, not seconds) only when she's tired or it's late,
//!   with tiredness that has hysteresis (tired below 25 % energy, rested
//!   again above 70 %), and no napping right after waking up;
//! - memory of the last few activities, so nothing repeats back-to-back and
//!   energetic games have a cooldown.

use std::collections::VecDeque;

/// Picks of `Brain::idle_action` (the numbers match its table).
pub(super) mod pick {
    pub const GROOM: u8 = 0;
    pub const YAWN: u8 = 1;
    pub const NAP: u8 = 5;
    pub const YARN: u8 = 6;
    pub const STRETCH: u8 = 7;
    pub const CHASE_TAIL: u8 = 13;
    pub const BUTTERFLY: u8 = 14;
    pub const ZOOMIES: u8 = 17;
    pub const TOY: u8 = 26;
    pub const DOZE: u8 = 31;
    pub const BALL: u8 = 39;
    pub const POUNCE: u8 = 41;
    /// (planner only) circle and curl up for a real nap
    pub const SETTLE_SLEEP: u8 = 42;
    /// (planner only) lie in a loaf and catch her breath
    pub const REST: u8 = 43;
    /// (planner only) look around, still a bit groggy
    pub const GROGGY: u8 = 44;
}

/// No nap for this long after waking (unless she's exhausted).
pub const AWAKE_MIN: f64 = 6.0 * 60.0;
/// Energetic games at least this far apart.
pub const PLAY_GAP: f64 = 4.0 * 60.0;

#[derive(Default)]
pub(super) struct Planner {
    pub queue: VecDeque<u8>,
    pub recent: VecDeque<(u8, f64)>,
    pub woke_at: f64,
    pub last_play: f64,
    pub tired: bool,
}

pub fn is_energetic(p: u8) -> bool {
    use pick::*;
    matches!(p, BALL | YARN | ZOOMIES | BUTTERFLY | TOY | POUNCE | CHASE_TAIL | 38)
}

impl Planner {
    pub fn update_tired(&mut self, energy: f32) {
        if energy < 25.0 {
            self.tired = true;
        } else if energy > 70.0 {
            self.tired = false;
        }
    }

    pub fn remember(&mut self, p: u8, now: f64) {
        self.recent.push_back((p, now));
        while self.recent.len() > 6 {
            self.recent.pop_front();
        }
        if is_energetic(p) {
            self.last_play = now;
        }
    }

    /// Weight multiplier for a random pick, given what came before.
    pub fn factor(&self, p: u8, now: f64, energy: f32, night: bool) -> f32 {
        use pick::*;
        let mut f = 1.0;
        let napping = p == NAP || p == DOZE;
        if napping {
            let exhausted = energy < 15.0;
            if !exhausted && now - self.woke_at < AWAKE_MIN {
                return 0.0;
            }
            if !self.tired && !night {
                f *= 0.08;
            }
        }
        if is_energetic(p) {
            if self.tired {
                f *= 0.15;
            }
            if now - self.last_play < PLAY_GAP {
                f *= 0.2;
            }
        }
        // nothing back-to-back; the last few are less likely
        for (i, (q, _)) in self.recent.iter().rev().take(4).enumerate() {
            if *q == p {
                f *= if i == 0 { 0.05 } else { 0.35 };
            }
        }
        f
    }

    /// What to do after a game ends.
    pub fn after_play(&mut self) {
        self.queue.clear();
        self.queue.extend([pick::REST, pick::GROOM]);
    }

    /// What to do after waking up.
    pub fn after_wake(&mut self, now: f64) {
        self.woke_at = now;
        self.queue.clear();
        self.queue.extend([pick::STRETCH, pick::GROOM, pick::GROGGY]);
    }

    /// A nap starts with a yawn and settling in.
    pub fn start_nap(&mut self) {
        self.queue.clear();
        self.queue.push_back(pick::SETTLE_SLEEP);
    }
}
