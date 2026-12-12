//! Tiny `key = value` config / state files. No serde, no deps.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_dir() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Poko")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".config"))
            .join("poko")
    }
}

pub fn cache_dir() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Caches/Poko")
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".cache"))
            .join("poko")
    }
}

fn parse(text: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            m.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    m
}

fn get<T: std::str::FromStr>(m: &HashMap<String, String>, k: &str, d: T) -> T {
    m.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
}

#[derive(Clone, Debug)]
pub struct Config {
    pub scale: u32,
    pub break_every_min: f64,
    pub break_every_max: f64,
    pub break_length: f64,
    pub sound: bool,
    pub volume: u32,
    pub notifications: bool,
    pub margin_right: i32,
    pub margin_bottom: i32,
    pub idle_detection: bool,
    pub bedtime_hour: u32,
    pub coat: String,
    pub style: String,
    pub eye_breaks: bool,
    pub posture_nudges: bool,
    pub water_every: f64,
    pub birthday: Option<(u32, u32)>,
    pub sabotage: bool,
    pub hotkeys: bool,
    /// opens the chat with Poko from anywhere ("alt+space", "super+space", "f12"…)
    pub chat_key: String,
    /// "support Poko" link (Buy Me a Coffee / PayPal); empty hides the button
    pub support_url: String,
    pub telemetry: bool,
    pub thought_capture: bool,
}

/// Where "Unlock all: support Poko ♥" goes (the author's donation page).
/// A Buy Me a Coffee link can be added here later.
pub const SUPPORT_URL: &str = "https://paypal.me/povsiddhesh";

const DEFAULT_CONFIG: &str = "\
config_version = 2
# Poko config. Edit and restart Poko (or right-click > BYE, then start again).

# Poko's coat: ginger (orange tabby & white), grey, black or arcane.
coat = ginger

# Drawing style: comic (classic comic-strip ink & flat colour) or soft (shaded).
style = comic

# Size of the cat: 2 = small, 3 = medium, 4 = large, 5 = huge.
# 0 = auto (about a tenth of your screen height). SETTINGS > SIZE overrides this.
scale = 0

# Poko asks for a break at a random time between these (minutes of work).
break_every_min = 30
break_every_max = 45

# How long a break lasts (minutes).
break_length = 5

# Sounds (meow / purr / hiss) and their volume 0-100.
sound = true
volume = 45

# Desktop notifications when a break is due.
notifications = true

# Distance from the bottom-right corner of the usable screen area (pixels).
margin_right = 8
margin_bottom = 0

# Every 20 minutes: look at something 20 feet away for 20 seconds (20-20-20 rule).
eye_breaks = true

# Every ~hour: a gentle sit-up-straight nudge.
posture_nudges = true

# Poko drinks water and reminds you to hydrate every N minutes (0 = off).
water_every = 60

# Your birthday as MM-DD (Poko throws you a party). Empty = unset.
birthday =

# After 8 minutes of ignored break requests Poko casts the break hex:
# dims your screen, teleports between corners (click her at each rift),
# slashes a portal, and briefly kidnaps your cursor. false = she just hisses.
sabotage = true

# Global hotkeys (X11 / XWayland apps): Alt+L laser, Alt+P clipboard magic,
# Alt+S OCR, Alt+B save thought, Alt+N void scroll, Alt+F focus, Alt+M purr noise,
# Alt+T tidy windows.
hotkeys = true

# The shortcut that opens the chat with Poko (KRunner/Spotlight style). Examples:
# ctrl+alt+space, alt+space, super+space, ctrl+grave, f12. On Wayland desktops bind
# `poko chat` to a key in your system settings instead (Poko can't grab keys there).
chat_key = ctrl+alt+space

# CPU temperature, battery and rogue-process radar (reads /proc & /sys).
telemetry = true

# Ask for a 1-line where-was-I note when a break starts (stored in her orb).
thought_capture = false

# If you are away from the keyboard for a full break length, that counts as a break.
idle_detection = true

# Local hour (0-23) after which Poko nags you to go to sleep. 24 = never.
bedtime_hour = 23
";

impl Config {
    pub fn load() -> Config {
        let path = config_dir().join("config.txt");
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => {
                let _ = fs::create_dir_all(config_dir());
                let _ = fs::write(&path, DEFAULT_CONFIG);
                DEFAULT_CONFIG.to_string()
            }
        };
        // v1 configs defaulted to a grey coat: Poko is ginger now
        let text = if !text.contains("config_version") {
            let t = text.replace("coat = grey", "coat = ginger") + "\nconfig_version = 2\n";
            let _ = fs::write(&path, &t);
            t
        } else {
            text
        };
        let m = parse(&text);
        let mut c = Config {
            scale: get(&m, "scale", 0u32).min(16),
            break_every_min: get(&m, "break_every_min", 30.0f64).max(0.5),
            break_every_max: get(&m, "break_every_max", 45.0f64),
            break_length: get(&m, "break_length", 5.0f64).max(0.25),
            sound: get(&m, "sound", true),
            volume: get(&m, "volume", 45u32).min(100),
            notifications: get(&m, "notifications", true),
            margin_right: get(&m, "margin_right", 8),
            margin_bottom: get(&m, "margin_bottom", 0),
            idle_detection: get(&m, "idle_detection", true),
            bedtime_hour: get(&m, "bedtime_hour", 23u32),
            coat: m.get("coat").cloned().unwrap_or_else(|| "ginger".into()),
            style: m.get("style").cloned().unwrap_or_else(|| "comic".into()),
            eye_breaks: get(&m, "eye_breaks", true),
            posture_nudges: get(&m, "posture_nudges", true),
            water_every: get(&m, "water_every", 60.0f64).max(0.0),
            sabotage: get(&m, "sabotage", true),
            hotkeys: get(&m, "hotkeys", true),
            chat_key: m.get("chat_key").cloned().unwrap_or_else(|| "ctrl+alt+space".into()),
            support_url: m.get("support_url").cloned().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| SUPPORT_URL.into()),
            telemetry: get(&m, "telemetry", true),
            thought_capture: get(&m, "thought_capture", false),
            birthday: m.get("birthday").and_then(|b| {
                let (a, c) = b.split_once('-')?;
                Some((a.trim().parse().ok()?, c.trim().parse().ok()?))
            }),
        };
        if c.break_every_max < c.break_every_min {
            c.break_every_max = c.break_every_min;
        }
        c
    }
}

#[derive(Clone, Debug)]
pub struct State {
    pub hunger: f32,
    pub joy: f32,
    pub energy: f32,
    pub breaks_today: u32,
    pub total_breaks: u32,
    pub day: i64,
    pub home: Option<(i32, i32)>,
    pub last_seen: f64,
    pub first_run: bool,
    pub sound: bool,
    pub xp: f32,
    pub weight: f32,
    pub waters_today: u32,
    pub best_fish: u32,
    pub pets_total: u32,
    pub treats_total: u32,
    pub first_seen: f64,
    pub wear: String,
    /// outfit pack key ("" = none)
    pub pack: String,
    /// supporter code (unlocks every pack)
    pub supporter: String,
    /// things she did for you (agent tasks finished)
    pub tasks_done: u32,
    /// games she played
    pub games_played: u32,
    pub coat: String,
    pub snow: bool,
    pub eye_breaks: Option<bool>,
    pub posture: Option<bool>,
    pub flags_day: i64,
    pub flags: u32,
    pub soul: String,
    pub last_fed: f64,
    pub scale: u32,
    pub species: String,
    pub style: String,
    pub brk: Option<(f64, f64, f64)>,
    pub sabotage: Option<bool>,
    pub notify: Option<bool>,
    /// 0 chill, 1 normal, 2 playful, 3 hyper
    pub activity: u8,
    pub roam: bool,
    pub clip_helper: bool,
    /// things you asked her to remember: (when, text)
    pub notes: Vec<(f64, String)>,
    /// (due, text)
    pub reminders: Vec<(f64, String)>,
}

impl State {
    pub fn load() -> State {
        let path = config_dir().join("state.txt");
        let text = fs::read_to_string(path).ok();
        let first_run = text.is_none();
        let m = parse(text.as_deref().unwrap_or(""));
        let home = match (m.get("home_x"), m.get("home_y")) {
            (Some(x), Some(y)) => x.parse().ok().zip(y.parse().ok()),
            _ => None,
        };
        State {
            hunger: get(&m, "hunger", 80.0f32),
            joy: get(&m, "joy", 80.0f32),
            energy: get(&m, "energy", 80.0f32),
            breaks_today: get(&m, "breaks_today", 0),
            total_breaks: get(&m, "total_breaks", 0),
            day: get(&m, "day", 0),
            home,
            last_seen: get(&m, "last_seen", 0.0),
            first_run,
            sound: get(&m, "sound", true),
            xp: get(&m, "xp", 0.0f32),
            weight: get(&m, "weight", 0.0f32),
            waters_today: get(&m, "waters_today", 0),
            best_fish: get(&m, "best_fish", 0),
            pets_total: get(&m, "pets_total", 0),
            treats_total: get(&m, "treats_total", 0),
            first_seen: get(&m, "first_seen", 0.0),
            wear: m.get("wear").cloned().unwrap_or_else(|| "auto".into()),
            pack: m.get("pack").cloned().unwrap_or_default(),
            supporter: m.get("supporter").cloned().unwrap_or_default(),
            tasks_done: get(&m, "tasks_done", 0),
            games_played: get(&m, "games_played", 0),
            coat: m.get("coat").cloned().unwrap_or_default(),
            snow: get(&m, "snow2", false),
            eye_breaks: m.get("eye_breaks").and_then(|v| v.parse().ok()),
            posture: m.get("posture").and_then(|v| v.parse().ok()),
            flags_day: get(&m, "flags_day", 0),
            flags: get(&m, "flags", 0),
            soul: m.get("soul").cloned().unwrap_or_default(),
            last_fed: get(&m, "last_fed", 0.0),
            scale: get(&m, "scale", 0u32).min(8),
            species: m.get("species").cloned().unwrap_or_else(|| "cat".into()),
            style: m.get("style").cloned().unwrap_or_default(),
            brk: m.get("brk").and_then(|v| {
                let p: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (p.len() == 3).then(|| (p[0], p[1], p[2]))
            }),
            sabotage: m.get("sabotage").and_then(|v| v.parse().ok()),
            notify: m.get("notify").and_then(|v| v.parse().ok()),
            activity: get(&m, "activity", 2u8).min(3),
            roam: get(&m, "roam", true),
            clip_helper: get(&m, "clip_helper", true),
            notes: Vec::new(),
            reminders: Vec::new(),
        }
        .with_memory()
    }

    /// Notes and reminders live in their own file, one per line:
    /// `note <epoch> <text>` / `remind <epoch> <text>`.
    fn with_memory(mut self) -> State {
        let text = fs::read_to_string(config_dir().join("memory.txt")).unwrap_or_default();
        for line in text.lines() {
            let mut it = line.splitn(3, ' ');
            let (Some(kind), Some(t), Some(txt)) = (it.next(), it.next(), it.next()) else { continue };
            let Ok(t) = t.parse::<f64>() else { continue };
            match kind {
                "note" => self.notes.push((t, txt.to_string())),
                "remind" => self.reminders.push((t, txt.to_string())),
                _ => {}
            }
        }
        self
    }

    pub fn save_memory(&self) {
        if cfg!(test) {
            return;
        }
        let mut s = String::from("# Things Poko remembers for you. One per line; edit freely.\n");
        for (t, n) in &self.notes {
            s += &format!("note {t:.0} {}\n", n.replace('\n', " "));
        }
        for (t, n) in &self.reminders {
            s += &format!("remind {t:.0} {}\n", n.replace('\n', " "));
        }
        let _ = fs::create_dir_all(config_dir());
        let tmp = config_dir().join("memory.txt.tmp");
        if fs::write(&tmp, s).is_ok() {
            let _ = fs::rename(tmp, config_dir().join("memory.txt"));
        }
    }

    pub fn save(&self) {
        let mut s = format!(
            "# Poko's memories. Safe to delete (she will forget you though).\n\
             hunger = {:.1}\njoy = {:.1}\nenergy = {:.1}\nbreaks_today = {}\ntotal_breaks = {}\n\
             day = {}\nlast_seen = {:.0}\nsound = {}\n",
            self.hunger, self.joy, self.energy, self.breaks_today, self.total_breaks, self.day, self.last_seen, self.sound
        );
        s += &format!(
            "xp = {:.1}\nweight = {:.3}\nwaters_today = {}\nbest_fish = {}\npets_total = {}\ntreats_total = {}\n\
             first_seen = {:.0}\nwear = {}\ncoat = {}\nsnow2 = {}\nflags_day = {}\nflags = {}\n",
            self.xp, self.weight, self.waters_today, self.best_fish, self.pets_total, self.treats_total,
            self.first_seen, self.wear, self.coat, self.snow, self.flags_day, self.flags
        );
        s += &format!("soul = {}\nlast_fed = {:.0}\nscale = {}\n", self.soul.replace('\n', " "), self.last_fed, self.scale);
        s += &format!("species = {}\nstyle = {}\n", self.species, self.style);
        s += &format!("pack = {}\nsupporter = {}\ntasks_done = {}\ngames_played = {}\n", self.pack, self.supporter, self.tasks_done, self.games_played);
        s += &format!("activity = {}\nroam = {}\nclip_helper = {}\n", self.activity, self.roam, self.clip_helper);
        if let Some((a, b, c)) = self.brk {
            s += &format!("brk = {a},{b},{c}\n");
        }
        if let Some(v) = self.sabotage {
            s += &format!("sabotage = {v}\n");
        }
        if let Some(v) = self.notify {
            s += &format!("notify = {v}\n");
        }
        if let Some(v) = self.eye_breaks {
            s += &format!("eye_breaks = {v}\n");
        }
        if let Some(v) = self.posture {
            s += &format!("posture = {v}\n");
        }
        if let Some((x, y)) = self.home {
            s += &format!("home_x = {x}\nhome_y = {y}\n");
        }
        let _ = fs::create_dir_all(config_dir());
        let tmp = config_dir().join("state.txt.tmp");
        if fs::write(&tmp, s).is_ok() {
            let _ = fs::rename(tmp, config_dir().join("state.txt"));
        }
    }
}
