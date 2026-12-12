//! Outfit packs on the pet side: what's unlocked, wearing them, and the
//! supporter code that unlocks everything at once.

use super::*;
use crate::cat::packs::{self, PACKS};

/// How each pack unlocks (shown on locked items).
pub(super) enum Unlock {
    Level(u32),
    Breaks(u32),
    Tasks(u32),
    Games(u32),
    /// October, or this level
    Halloween(u32),
}

pub(super) fn unlock_of(pack: u8) -> Unlock {
    use Unlock::*;
    match pack {
        1 => Level(2),     // cyber runner
        2 => Tasks(3),     // hacker hoodie: let her do 3 things for you
        3 => Level(4),     // oni samurai
        4 => Level(1),     // streetwear (starter)
        5 => Breaks(20),   // cosmic wizard
        6 => Tasks(10),    // plague doctor
        7 => Breaks(50),   // sun priest
        8 => Level(6),     // shadow sorcerer
        9 => Games(25),    // astronaut
        10 => Tasks(25),   // mechanic
        11 => Level(5),    // deep-sea diver
        12 => Games(60),   // pirate captain
        13 => Breaks(100), // ronin
        14 => Halloween(8), // vampire
        15 => Level(7),    // punk king
        _ => Level(9),     // hazmat
    }
}

impl Brain {
    pub(super) fn is_supporter(&self) -> bool {
        !self.st.supporter.is_empty() && crate::supporter::verify(&self.st.supporter).is_some()
    }

    pub(super) fn pack_unlocked(&self, pack: u8) -> bool {
        if self.is_supporter() {
            return true;
        }
        match unlock_of(pack) {
            Unlock::Level(l) => self.level() >= l,
            Unlock::Breaks(n) => self.st.total_breaks >= n,
            Unlock::Tasks(n) => self.st.tasks_done >= n,
            Unlock::Games(n) => self.st.games_played >= n,
            Unlock::Halloween(l) => self.local(self.now).1 == 10 || self.level() >= l,
        }
    }

    /// "level 4", "20 breaks (12 so far)"
    pub(super) fn unlock_hint(&self, pack: u8) -> String {
        match unlock_of(pack) {
            Unlock::Level(l) => format!("bond level {l}"),
            Unlock::Breaks(n) => format!("{n} breaks ({} so far)", self.st.total_breaks),
            Unlock::Tasks(n) => format!("{n} tasks done for you ({})", self.st.tasks_done),
            Unlock::Games(n) => format!("{n} games ({})", self.st.games_played),
            Unlock::Halloween(l) => format!("October, or bond level {l}"),
        }
    }

    /// The pack she's wearing right now (0 = none).
    pub(super) fn pack_now(&self) -> u8 {
        let p = packs::from_key(&self.st.pack);
        if p != 0 && self.pack_unlocked(p) {
            p
        } else {
            0
        }
    }

    pub(super) fn wear_pack(&mut self, p: u8) {
        if p == 0 {
            self.st.pack.clear();
            self.say("BACK TO\nJUST FUR ♥", 2.0);
            return;
        }
        if !self.pack_unlocked(p) {
            let name = PACKS[(p - 1) as usize].1;
            self.say(&format!("{name}: unlocks at\n{}", self.unlock_hint(p)), 4.0);
            self.set_mode(Mode::Curious, 2.0);
            return;
        }
        self.st.pack = packs::key_of(p).to_string();
        self.say(&format!("{} ★", PACKS[(p - 1) as usize].1), 2.5);
        self.set_mode(Mode::Happy, 2.0);
        self.confetti(10);
        self.sound(Snd::Tada);
    }

    /// Settings ▸ Paste supporter code.
    pub(super) fn supporter_paste(&mut self) {
        let code = crate::utils::clipboard_get().unwrap_or_default().trim().to_string();
        match crate::supporter::verify(&code) {
            Some(name) => {
                self.st.supporter = code;
                self.st.save();
                let who = if name.is_empty() { String::new() } else { format!(", {name}") };
                self.say(&format!("THANK YOU{who}!\n♥ every outfit is yours"), 6.0);
                self.confetti(40);
                self.set_mode(Mode::Happy, 4.0);
            }
            None => self.say("that code doesn't\nlook right 😿", 3.0),
        }
    }

    /// Menu ▸ Wear ▸ Outfit packs.
    pub(super) fn pack_menu(&self, it: &mut dyn FnMut(&str, Act) -> MenuItem) -> Vec<MenuItem> {
        let cur = self.pack_now();
        let mut v = vec![it("No pack", Act::WearPack(0)).checked(cur == 0), MenuItem::sep()];
        for (i, (_, name)) in PACKS.iter().enumerate() {
            let p = i as u8 + 1;
            if self.pack_unlocked(p) {
                v.push(it(name, Act::WearPack(p)).checked(cur == p));
            } else {
                v.push(MenuItem::disabled(format!("🔒 {name}")).hint(self.unlock_hint(p)));
            }
        }
        if !self.is_supporter() {
            v.push(MenuItem::sep());
            if !self.cfg.support_url.is_empty() {
                v.push(it("Unlock all: support Poko ♥", Act::Support));
            }
            v.push(it("Paste supporter code", Act::SupporterPaste));
        }
        v
    }
}
