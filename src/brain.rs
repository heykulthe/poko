//! Poko's brain: moods, needs, the break cycle, games, wellness routines and
//! reactions to you. Platform independent: it gets ticks + mouse events and
//! emits effects (sounds, notifications, window moves).

use crate::art::{self, Canvas, CAT_CX, GROUND, H, W};
use crate::cat::{self, Body, Ears, Eyes, Mouth, Paws, Pose, Wear};
use crate::menu::MenuItem;
use crate::sound::Snd;
use crate::store::{Config, State};
use crate::telemetry::Snapshot;
use crate::utils::{Job, JobResult};
use std::cell::Cell;
use std::collections::VecDeque;

pub const FPS: u32 = 8;

#[path = "panel.rs"]
mod panel;
pub use panel::{PanelState, PH, PW};
#[path = "world.rs"]
mod world;
pub use world::{draw_ball, draw_laser, top_edges, Plat};
use world::{Air, Belt, Nav, Why};
#[path = "talk.rs"]
mod talk;
#[path = "powers.rs"]
pub(crate) mod powers;
#[path = "plan.rs"]
mod plan;
#[path = "wardrobe.rs"]
mod wardrobe;
#[path = "slash.rs"]
mod slash;
#[path = "watch.rs"]
mod watch;
pub use talk::{Key, BAR_H, BAR_MAX};
use talk::{Bar, BubbleAct};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Idle,
    Sleep,
    Walk,
    Groom,
    Yawn,
    Meow,
    Eat,
    Drink,
    Play,
    Happy,
    Purr,
    Hiss,
    Grumpy,
    Attention,
    Scratch,
    Dangle,
    Land,
    Boop,
    Treat,
    Full,
    Look,
    Stretch,
    Knead,
    BellyUp,
    Spin,
    Sneeze,
    Hiccup,
    Shake,
    SlowBlink,
    Posture,
    Peek,
    Protest,
    Backflip,
    Chew,
    Curious,
    Hop,
    HeadShake,
    Doze,
    Dance,
    Sniff,
    Peekaboo,
    Shy,
    Sad,
    Startle,
    Wave,
}

pub enum Fx {
    Sound(Snd),
    Notify(String),
    Move(i32, i32),
    Show(bool),
    Quit,
    Job(Job),
    SoulPrompt,
    Warp(i32, i32),
    Dim(bool),
    Tile,
    Dnd(bool),
    Kill(u32, bool),
    Ignore(u32),
    Noise(bool),
    OpenScroll,
    Copy(String),
    Scale(i32),
    Panel,
    Volume(u32),
    /// show the right-click menu at a screen point
    Menu(Vec<MenuItem>, i32, i32),
    MenuClose,
    /// answer a `poko mcp` confirmation (its id, ✓?)
    ConfirmReply(u64, bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
enum Page {
    Main,
    Play,
    Care,
    Well,
    Wardrobe,
    Settings,
    Magic,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
enum Act {
    Open(Page),
    Break,
    EndBreak,
    Snooze,
    Feed,
    Treat,
    Water,
    Yarn,
    Laser,
    Feather,
    Fish,
    Hide,
    Box,
    Catnip,
    Belly,
    Brush,
    Bath,
    HighFive,
    SlowBlink,
    Focus,
    StopFocus,
    Breathe,
    Routine,
    EyeGym,
    Drank,
    Today,
    Stats,
    Talk,
    WearAuto,
    WearSet(Wear),
    Locked(u32),
    Sound,
    Coat,
    Snow,
    EyeBreaks,
    Posture,
    Quiet,
    Wake,
    Hide30,
    Home,
    Quit,
    Tuna,
    Milk,
    Alchemy,
    Ocr,
    StashFile,
    StashShots,
    Scroll,
    Tile,
    Soul,
    PurrNoise,
    KillPid(u32),
    ForceKill(u32),
    IgnorePid(u32),
    Sabotage,
    Gremlin,
    Size,
    Transform,
    Panel,
    BreakEvery,
    BreakLen,
    ToggleSabotage,
    ToggleNotify,
    Feed2,
    SetSpecies(bool),
    SetCoat(u8),
    SetSize(i32),
    SetEvery(u8),
    SetLen(u8),
    SetStyle(bool),
    Ball,
    NextOutfit,
    TalkBar,
    SetActivity(u8),
    ToggleRoam,
    ToggleHelper,
    ClipCopy(usize),
    ClearClips,
    NoteDel(usize),
    RemindDel(usize),
    ComeHere,
    Follow,
    Stay,
    Explore,
    RememberClip,
    Volume(u32),
    /// a ready-made request for her agent brain
    Ask(u8),
    AgentStop,
    AgentUndo,
    AgentReset,
    AgentYes,
    AgentNo,
    ChatSend,
    AiProvider(u8),
    AiPasteKey,
    AiClearKey,
    AiStyle(u8),
    AiEffort(u8),
    AiScreenOk,
    AiTest,
    AiOpenFile,
    StopGame,
    ChaseCursor,
    Snatch,
    /// wear an outfit pack (0 = none)
    WearPack(u8),
    SupporterPaste,
    Support,
}

/// Longer activities: games, routines and little adventures.
enum Fun {
    None,
    Laser { until: f64, caught: u32, last_move: f64 },
    Ball { until: f64, hits: u32, alone: bool },
    Feather { until: f64 },
    Fish { until: f64, fish: Vec<(f32, f32, f32)>, score: u32, next: u64 },
    Hide { until: f64, stage: u8 },
    Breathe { start: f64 },
    Routine { step: usize, until: f64 },
    EyeGym { until: f64, dir: i32 },
    EyeRule { until: f64 },
    Brush { until: f64, strokes: u32 },
    Box { until: f64 },
    Butterfly { x: f32, y: f32, vx: f32, vy: f32, until: f64, pounce: u32 },
    Cup { x: f32, t0: u64 },
    Gift { stage: u8 },
    Zoomies { until: f64, dir: i32 },
    Bath { start: f64 },
    HighFive { until: f64 },
    Rift { corner: usize, until: f64, hits: u32, cycles: u32 },
    Slash { start: f64, next_kidnap: f64 },
    Kidnap { until: f64, last: (i32, i32) },
    Gremlin { x: f32, hp: i32, until: f64 },
    Kick { x: f32 },
    /// she chases your cursor around the screen (a game)
    CursorChase { until: f64, caught: u32 },
    /// she snatches your cursor and runs off with it (breaks); stage 0 = hunting, 1 = carrying
    Snatch { stage: u8, t0: f64, until: f64, dir: i32 },
}

pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[(self.next() % v.len() as u64) as usize]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PK {
    Heart,
    SmallHeart,
    Z,
    Bang,
    Anger,
    Sparkle,
    Crumb,
    Note,
    Snow,
    Drop,
    Tuft,
    Confetti(u8),
    Star,
    Fire,
    Dust,
    Glyph(u8),
    Ring,
    Bolt,
    Sweat,
}

struct Particle {
    k: PK,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: i32,
}

struct Drag {
    srx: i32,
    sry: i32,
    wx: i32,
    wy: i32,
    moved: bool,
}


const MEOWS: &[&str] = &["MEOW!", "MRRP?", "MEW :3", "NYA~", "MEOW MEOW!", "MRRROW", "PRRR...", "MRRRP ♥"];
const TIPS: &[&str] = &[
    "STRETCH YOUR\nARMS UP HIGH!",
    "DRINK SOME\nWATER ♥",
    "LOOK AT SMTH\nFAR AWAY",
    "ROLL YOUR\nSHOULDERS",
    "STAND UP &\nWALK A BIT",
    "BLINK SLOWLY\n10 TIMES",
    "DEEP BREATHS\nIN... OUT...",
    "PET ME! ♥\nI'M SOFT",
    "UNCLENCH\nYOUR JAW :3",
    "OPEN A WINDOW\nFRESH AIR!",
    "WIGGLE YOUR\nTOES",
];
const THOUGHTS: &[&str] = &[
    "I WONDER WHAT\nBIRDS TASTE LIKE",
    "IS IT DINNER\nYET?",
    "THAT DOT ON THE\nWALL... SUS",
    "I COULD KNOCK\nSOMETHING OVER",
    "MY TAIL IS\nFOLLOWING ME",
    "HUMAN WORKS\nTOO MUCH",
    "NAP NUMBER 7\nSOON",
    "I AM VERY\nIMPORTANT",
    "WHAT IF I SAT\nON THE KEYBOARD",
    "THE RED DOT\nWILL BE MINE",
    "I HEARD A\nNOISE. SUS.",
    "LOAF MODE:\nACTIVATED",
    "I'M NOT FAT\nI'M FLUFFY",
    "*STARES AT\nNOTHING*",
    "THIS CORNER\nIS MINE NOW",
    "I SHOULD GET\nPAID FOR THIS",
    "WHO TOUCHED\nMY TAIL?!",
    "IF I FITS,\nI SITS",
    "3AM ZOOMIES\nLOADING...",
];
const FACTS: &[&str] = &[
    "CAT FACT: WE\nSLEEP 12-16H/DAY",
    "CAT FACT: A CAT\nGROUP = CLOWDER",
    "CAT FACT: I HAVE\n32 EAR MUSCLES",
    "CAT FACT: SLOW\nBLINK = I LOVE U",
    "CAT FACT: WE\nCAN'T TASTE SWEET",
    "CAT FACT: MY NOSE\nPRINT IS UNIQUE",
    "CAT FACT: WHISKERS\nARE MY RULER",
    "CAT FACT: WE\nGROOM 1/3 OF\nOUR LIFE",
    "CAT FACT: A PURR\nIS 25-150 HZ",
    "CAT FACT: I SEE\nIN THE DARK",
    "CAT FACT: WE ONLY\nMEOW AT HUMANS",
];
const JOKES: &[(&str, &str)] = &[
    ("WHAT DO CATS\nEAT 4 BREAKFAST?", "MICE KRISPIES!\nHEHE"),
    ("WHY DID THE CAT\nSIT ON THE PC?", "TO KEEP AN EYE\nON THE MOUSE!"),
    ("WHAT'S A CAT'S\nFAVE COLOR?", "PURR-PLE! ♥"),
    ("HOW DO CATS\nEND A FIGHT?", "THEY HISS AND\nMAKE UP"),
    ("WHAT'S A PILE\nOF KITTENS?", "A MEOWNTAIN!"),
    ("WHY DON'T CATS\nPLAY POKER?", "TOO MANY\nCHEETAHS"),
    ("WHAT'S A CAT'S\nFAVE BUTTON?", "PAWS! :3"),
    ("WHAT DO YOU CALL\nA CAT DOCTOR?", "A PURR-AMEDIC!"),
];
const KIND: &[&str] = &[
    "YOU'RE DOING\nGREAT ♥",
    "PROUD OF YOU\nHUMAN",
    "YOU DESERVE\nA SNACK",
    "YOU'RE MY\nFAVE HUMAN ♥",
    "ONE THING AT\nA TIME ♥",
    "REST IS ALSO\nPRODUCTIVE",
    "YOU'VE GOT\nTHIS! ★",
    "BE GENTLE WITH\nYOURSELF ♥",
];
const TITLES: &[&str] = &[
    "STRANGER", "NEW FRIEND", "BUDDY", "PAL", "FRIEND", "GOOD FRIEND", "BESTIE", "FAMILY", "SOULMATE", "LEGEND",
];
const LEVELS: [f32; 10] = [0.0, 40.0, 120.0, 250.0, 450.0, 700.0, 1000.0, 1400.0, 1900.0, 2500.0];
const ROUTINE: &[(&str, f64)] = &[
    ("STRETCH TIME!\nDO IT WITH ME", 5.0),
    ("ROLL YOUR NECK\nSLOWLY... ♥", 12.0),
    ("SHRUG YOUR\nSHOULDERS X5", 10.0),
    ("ARMS UP HIGH!\nREACH! ★", 10.0),
    ("TWIST LEFT...\nHOLD", 8.0),
    ("TWIST RIGHT...\nHOLD", 8.0),
    ("ROLL YOUR\nWRISTS", 10.0),
    ("BIG BACK\nSTRETCH!", 8.0),
    ("ALL DONE!\nGOOD HUMAN ♥", 4.0),
];

// daily one-off flags
const F_MORNING: u32 = 1;
const F_LUNCH: u32 = 2;
const F_EVENING: u32 = 4;
const F_SUMMARY: u32 = 8;
const F_BDAY: u32 = 16;

pub struct Brain {
    pub cfg: Config,
    pub st: State,
    rng: Rng,
    t: u64,
    now: f64,
    mode: Mode,
    mt: u32,
    mlen: u32,
    bubble: Option<(String, u64)>,
    queue: VecDeque<(String, f32)>,
    parts: Vec<Particle>,
    bowl: i32,
    water: i32,
    yarn: bool,
    treat: u32,
    toy_until: f64,
    fun: Fun,
    feather: (f32, f32),
    pub scale: i32,
    pub win: (i32, i32),
    pub corner: (i32, i32),
    wa: (i32, i32, i32, i32),
    walk_to: Option<i32>,
    walk_speed: i32,
    next_idle: u64,
    blink_at: u64,
    twitch_at: u64,
    pub pointer: Option<(i32, i32)>,
    // breaks & wellness
    next_break: f64,
    attn_since: Option<f64>,
    next_attn: f64,
    attn_stage: u8,
    break_until: Option<f64>,
    tip: usize,
    tip_at: f64,
    snoozes: u32,
    dnd_until: f64,
    hidden_until: f64,
    work_start: f64,
    away: bool,
    last_bedtime: f64,
    focus_until: Option<f64>,
    pomo: bool,
    pomos: u32,
    next_eye: f64,
    next_posture: f64,
    next_water: f64,
    pub tz_offset: i64,
    // input
    pets: Vec<f64>,
    last_click: f64,
    drag: Option<Drag>,
    brushing: bool,
    menu_shown: bool,
    menu_acts: Vec<Act>,
    stance: Body,
    last_purr: f64,
    last_minute: f64,
    quit_at: Option<u64>,
    pub fx: Vec<Fx>,
    // spec extras
    next_hint: f64,
    bowl_kind: u8,
    happy_loaf_used: bool,
    keys: VecDeque<(f64, bool)>,
    rage_until: f64,
    next_rage: f64,
    noise_on: bool,
    noise_auto_off: f64,
    pub music: bool,
    swatch_until: f64,
    next_zoomies: f64,
    last_night_yawn: f64,
    active_secs: f64,
    next_gremlin: f64,
    last_protest: f64,
    scrub: (i32, i32, u32, f64),
    belly_press: Option<f64>,
    tail_grab: Option<i32>,
    pub active_win: Option<(i32, i32, i32, i32)>,
    watching: Option<String>,
    ports: Vec<u16>,
    temp: Option<f32>,
    battery: Option<(u32, bool)>,
    rogue: Option<(u32, String, f32)>,
    last_hot_say: f64,
    ghost_said: bool,
    soul_pop: u32,
    sabotage_started: bool,
    /// fraction of a tick elapsed (for smooth in-between frames)
    pub frac: f32,
    bread_until: f64,
    last_ptr: (i32, i32, u64),
    // the world (platforms, flight, navigation)
    plats: Vec<Plat>,
    plat: u32,
    air: Option<Air>,
    pending_jump: Option<(u64, i32, i32)>,
    nav: Option<Nav>,
    follow: bool,
    stay_until: f64,
    phys_t: f64,
    pub laser: Option<(f32, f32)>,
    pub ball: Option<world::Ball>,
    belt: Option<Belt>,
    hover_since: Option<f64>,
    /// the pointer left her window (its polled position may be stale)
    pointer_left: bool,
    toy_trail: VecDeque<(f64, i32, i32)>,
    drag_trail: VecDeque<(f64, i32, i32)>,
    last_catch: u64,
    next_pounce: u64,
    // talking, clipboard, memory
    bar: Option<Bar>,
    /// her watchers and schedules
    watcher: watch::Watcher,
    cmd_hist: Vec<String>,
    bubble_act: Option<(BubbleAct, u64)>,
    bubble_rect: Cell<(i32, i32, i32, i32)>,
    pub clip_hist: VecDeque<String>,
    copies: u32,
    last_clip_react: f64,
    last_set_clip: String,
    title: String,
    feed_since: f64,
    last_title_react: f64,
    pub panel_tab: Option<usize>,
    last_mode_snd: f64,
    head_y: Cell<i32>,
    /// her agent brain (superpowers)
    powers: powers::Powers,
    /// what she does next follows from what she just did
    planner: plan::Planner,
}

impl Brain {
    pub fn new(cfg: Config, mut st: State, scale: i32, work_area: (i32, i32, i32, i32), now: f64) -> Brain {
        let seed = (now * 1000.0) as u64 ^ (std::process::id() as u64) << 32;
        // time away: Poko got a bit hungry / lonely, but slept a lot
        if st.last_seen > 0.0 && now > st.last_seen {
            let mins = ((now - st.last_seen) / 60.0).min(720.0) as f32;
            st.hunger = (st.hunger - mins * 0.1).max(10.0);
            st.joy = (st.joy - mins * 0.07).max(15.0);
            st.energy = (st.energy + mins * 0.5).min(100.0);
            st.weight = (st.weight - mins / 60.0 * 0.01).max(0.0);
        }
        if st.first_seen <= 0.0 {
            st.first_seen = now;
        }
        if !st.coat.is_empty() {
            art::set_coat(&st.coat);
        }
        let mut b = Brain {
            cfg,
            st,
            rng: Rng::new(seed),
            t: 0,
            now,
            mode: Mode::Idle,
            mt: 0,
            mlen: 0,
            bubble: None,
            queue: VecDeque::new(),
            parts: Vec::new(),
            bowl: 0,
            water: 0,
            yarn: false,
            treat: 0,
            toy_until: 0.0,
            fun: Fun::None,
            feather: (CAT_CX as f32 - 20.0, GROUND as f32 - 50.0),
            scale,
            win: (0, 0),
            corner: (0, 0),
            wa: work_area,
            walk_to: None,
            walk_speed: 1,
            next_idle: (FPS * 4) as u64,
            blink_at: (FPS * 3) as u64,
            twitch_at: 0,
            pointer: None,
            next_break: 0.0,
            attn_since: None,
            next_attn: 0.0,
            attn_stage: 0,
            break_until: None,
            tip: 0,
            tip_at: 0.0,
            snoozes: 0,
            dnd_until: 0.0,
            hidden_until: 0.0,
            work_start: now,
            away: false,
            last_bedtime: 0.0,
            focus_until: None,
            pomo: false,
            pomos: 0,
            next_eye: now + 20.0 * 60.0,
            next_posture: now + 50.0 * 60.0,
            next_water: now + 0.0,
            tz_offset: 0,
            pets: Vec::new(),
            last_click: 0.0,
            drag: None,
            brushing: false,
            menu_shown: false,
            menu_acts: Vec::new(),
            stance: Body::Sit,
            last_purr: 0.0,
            last_minute: now,
            quit_at: None,
            fx: Vec::new(),
            next_hint: 0.0,
            bowl_kind: 0,
            happy_loaf_used: false,
            keys: VecDeque::new(),
            rage_until: 0.0,
            next_rage: 0.0,
            noise_on: false,
            noise_auto_off: 0.0,
            music: false,
            swatch_until: 0.0,
            next_zoomies: now + 110.0 * 60.0,
            last_night_yawn: 0.0,
            active_secs: 0.0,
            next_gremlin: 200.0 * 60.0,
            last_protest: 0.0,
            scrub: (0, 0, 0, 0.0),
            belly_press: None,
            tail_grab: None,
            active_win: None,
            watching: None,
            ports: Vec::new(),
            temp: None,
            battery: None,
            rogue: None,
            last_hot_say: 0.0,
            ghost_said: false,
            soul_pop: 0,
            sabotage_started: false,
            frac: 0.0,
            bread_until: 0.0,
            last_ptr: (0, 0, 0),
            plats: Vec::new(),
            plat: 0,
            air: None,
            pending_jump: None,
            nav: None,
            follow: false,
            stay_until: 0.0,
            phys_t: now,
            laser: None,
            ball: None,
            belt: None,
            hover_since: None,
            pointer_left: false,
            toy_trail: VecDeque::new(),
            drag_trail: VecDeque::new(),
            last_catch: 0,
            next_pounce: 0,
            bar: None,
            watcher: Default::default(),
            cmd_hist: Vec::new(),
            bubble_act: None,
            bubble_rect: Cell::new((0, 0, 0, 0)),
            clip_hist: VecDeque::new(),
            copies: 0,
            last_clip_react: 0.0,
            last_set_clip: String::new(),
            title: String::new(),
            feed_since: 0.0,
            last_title_react: 0.0,
            panel_tab: None,
            last_mode_snd: 0.0,
            head_y: Cell::new(GROUND - 44),
            powers: powers::Powers::new(crate::agent::config::AiConfig::load()),
            planner: plan::Planner { woke_at: now, ..Default::default() },
        };
        art::set_dog(b.st.species == "dog");
        art::set_style(if b.st.style.is_empty() { &b.cfg.style } else { &b.st.style });
        if let Some((a, c, l)) = b.st.brk {
            b.cfg.break_every_min = a;
            b.cfg.break_every_max = c.max(a);
            b.cfg.break_length = l;
        }
        if let Some(v) = b.st.sabotage {
            b.cfg.sabotage = v;
        }
        if let Some(v) = b.st.notify {
            b.cfg.notifications = v;
        }
        if b.st.last_fed <= 0.0 {
            b.st.last_fed = now;
        }
        b.next_water = now + b.cfg.water_every.max(1.0) * 60.0 * 0.5;
        b.set_work_area(work_area);
        b.win = b.st.home.unwrap_or(b.corner);
        b.schedule_next(now);
        if b.st.first_run {
            b.say("HI! I'M POKO ♥\nHOVER OVER ME!", 6.0);
            b.queue.push_back(("CLICK = PET\nDRAG = CARRY\nTHROW ME! :3".into(), 4.5));
            b.queue.push_back(("CTRL+ALT+SPACE\n= TALK TO ME".into(), 4.5));
        } else {
            b.say_one(&["MEOW! HI\nAGAIN ♥", "MRRP! MISSED\nYOU HUMAN", "YOU'RE BACK! ♥"], 4.0);
        }
        b.set_mode(Mode::Happy, 2.5);
        b.sound(Snd::Chirp);
        b
    }

    pub fn set_work_area(&mut self, wa: (i32, i32, i32, i32)) {
        let (x, y, w, h) = wa;
        self.wa = wa;
        let s = self.scale;
        self.corner = (
            x + w - self.cfg.margin_right - (art::CAT_RIGHT + 1) * s,
            y + h - self.cfg.margin_bottom - H as i32 * s,
        );
        // forget a saved spot that is now off-screen (resolution / size changed)
        if let Some((hx, hy)) = self.st.home {
            let cat_x = hx + CAT_CX * s;
            let cat_y = hy + (GROUND - 20) * s;
            if cat_x < x || cat_x > x + w || cat_y < y || cat_y > y + h + 10 * s {
                self.st.home = None;
            }
        }
    }

    fn home(&self) -> (i32, i32) {
        self.st.home.unwrap_or(self.corner)
    }

    /// Left-most window x so Poko stays on screen.
    fn min_x(&self) -> i32 {
        self.wa.0 - (CAT_CX - 30) * self.scale
    }

    // ------------------------------------------------------------ helpers

    fn secs(&self, s: f32) -> u32 {
        (s * FPS as f32) as u32
    }

    fn set_mode(&mut self, m: Mode, secs: f32) {
        if m != self.mode {
            self.mode_sound(m);
        }
        if self.mode == Mode::Sleep && m != Mode::Sleep {
            // however she woke up, she won't nod off again right away
            self.planner.woke_at = self.now;
        }
        self.mode = m;
        self.mt = 0;
        self.mlen = if secs <= 0.0 { 0 } else { self.secs(secs).max(1) };
        if m != Mode::Play {
            self.yarn = false;
        }
    }

    /// Little noises that go with what she's doing (not too often).
    fn mode_sound(&mut self, m: Mode) {
        let snd = match m {
            Mode::Yawn => Snd::Yawn,
            Mode::Eat => Snd::Crunch,
            Mode::Drink => Snd::Lap,
            Mode::Sad => Snd::Sad,
            Mode::Grumpy | Mode::Protest => Snd::Grumble,
            Mode::Hop | Mode::Backflip => Snd::Boing,
            Mode::Spin => Snd::Whoosh,
            Mode::Startle => Snd::Mew,
            Mode::Wave | Mode::Peekaboo => Snd::Chirp,
            Mode::SlowBlink | Mode::Boop => Snd::Kiss,
            Mode::Stretch => Snd::Yawn,
            _ => return,
        };
        let always = matches!(m, Mode::Eat | Mode::Drink);
        if !always && (self.now - self.last_mode_snd < 4.0 || !self.rng.chance(0.6)) {
            return;
        }
        self.last_mode_snd = self.now;
        self.sound(snd);
    }

    fn say(&mut self, text: &str, secs: f32) {
        let t = if self.is_dog() { dogify(text) } else { text.to_string() };
        self.bubble = Some((t, self.t + self.secs(secs) as u64));
    }

    pub fn is_dog(&self) -> bool {
        self.st.species == "dog"
    }

    /// How often to draw in-between frames: busy = 16 fps, calm = 8 fps, asleep = 4 fps.
    pub fn render_rate(&self) -> u32 {
        if self.drag.is_some() || self.busy() || self.nav.is_some() || self.air.is_some() || self.pending_jump.is_some() || self.belt.is_some() || !matches!(self.mode, Mode::Idle | Mode::Sleep | Mode::Look | Mode::Purr) {
            16
        } else if self.mode == Mode::Sleep && self.parts.is_empty() {
            4
        } else {
            8
        }
    }

    fn say_one(&mut self, opts: &[&str], secs: f32) {
        let t = self.rng.pick(opts);
        self.say(t, secs);
    }

    fn sound(&mut self, s: Snd) {
        if !crate::sound::SOUND_ENABLED {
            return;
        }
        if self.st.sound && self.cfg.sound && !self.quiet() && self.focus_until.is_none() {
            self.fx.push(Fx::Sound(s));
        }
    }

    fn quiet(&self) -> bool {
        self.dnd_until > self.now
    }

    fn emit(&mut self, k: PK, x: f32, y: f32) {
        let vx = self.rng.range(-0.25, 0.25);
        let vy = self.rng.range(-0.9, -0.5);
        let life = (FPS as f32 * self.rng.range(1.2, 2.2)) as i32;
        self.parts.push(Particle { k, x, y, vx, vy, life });
    }

    fn emit_v(&mut self, k: PK, x: f32, y: f32, vx: f32, vy: f32, life: i32) {
        self.parts.push(Particle { k, x, y, vx, vy, life });
    }

    fn confetti(&mut self, n: usize) {
        for _ in 0..n {
            let c = b"MBYFUR"[(self.rng.next() % 6) as usize];
            let x = CAT_CX as f32 + self.rng.range(-30.0, 30.0);
            let vx = self.rng.range(-0.6, 0.6);
            let vy = self.rng.range(-2.0, -0.6);
            let life = self.rng.range(12.0, 24.0) as i32;
            self.emit_v(PK::Confetti(c), x, (GROUND - 50) as f32, vx, vy, life);
        }
    }

    fn head_top(&self) -> f32 {
        (GROUND - 44) as f32
    }

    fn schedule_next(&mut self, now: f64) {
        let m = self.rng.range(self.cfg.break_every_min as f32, self.cfg.break_every_max as f32) as f64;
        self.next_break = now + m * 60.0;
    }

    fn worked_min(&self, now: f64) -> i64 {
        ((now - self.work_start) / 60.0).round() as i64
    }

    fn busy(&self) -> bool {
        !matches!(self.fun, Fun::None)
    }

    /// A game or toy is going on (something "Stop playing" would end).
    pub(super) fn playing(&self) -> bool {
        (self.busy() && !matches!(self.fun, Fun::Breathe { .. } | Fun::Routine { .. } | Fun::EyeGym { .. } | Fun::EyeRule { .. } | Fun::Rift { .. } | Fun::Slash { .. } | Fun::Kidnap { .. }))
            || self.ball.is_some()
            || self.yarn
            || self.toy_until > self.now
    }

    /// Her face as a notification icon (written to the cache once per look).
    pub fn notify_icon(&self) -> Option<std::path::PathBuf> {
        let p = self.pose();
        crate::pfp::icon_file(crate::pfp::Face::Happy, 128, p.wear, p.pack)
    }

    /// She's carrying your cursor (the platform hides it and blocks clicks).
    pub fn cursor_stolen(&self) -> bool {
        matches!(self.fun, Fun::Snatch { stage: 1, .. })
    }

    /// Start the snatch (break escalation; also menu ▸ Play).
    pub(super) fn snatch_cursor(&mut self, now: f64) {
        if self.pointer.is_none() || self.drag.is_some() {
            return;
        }
        if self.busy() {
            self.end_fun();
        }
        self.fun = Fun::Snatch { stage: 0, t0: now, until: now + 30.0, dir: 1 };
        self.say_one(&["...*EYES YOUR\nCURSOR*", "*WIGGLES BUTT*", "I WANT THAT."], 2.5);
        self.set_mode(Mode::Play, 1.0);
    }

    /// End whatever game is on (menu ▸ Stop playing, "stop", a laser click).
    pub fn stop_games(&mut self, now: f64) {
        if !self.playing() {
            return;
        }
        self.end_fun();
        self.ball = None;
        self.laser = None;
        self.yarn = false;
        self.toy_until = 0.0;
        self.nav = None;
        self.walk_to = None;
        { self.planner.after_play(); self.st.games_played += 1; }
        self.set_mode(Mode::Idle, 0.0);
        self.say_one(&["OK OK…\nGAME OVER ♥", "*STOPS*\nFINE. ♥", "AWW. OKAY"], 2.5);
        self.next_idle = self.t + (FPS * 4) as u64;
        let _ = now;
    }

    fn interruptible(&self) -> bool {
        matches!(self.mode, Mode::Idle | Mode::Groom | Mode::Yawn | Mode::Look | Mode::Sleep | Mode::Grumpy | Mode::Walk | Mode::Knead)
            && self.drag.is_none()
            && !self.menu_shown
            && !self.busy()
    }

    fn local(&self, now: f64) -> (i64, u32, u32, u32) {
        // (day number, month, day of month, hour)
        let t = now as i64 + self.tz_offset;
        let days = t.div_euclid(86400);
        let (_, m, d) = civil(days);
        (days, m, d, (t.rem_euclid(86400) / 3600) as u32)
    }

    fn minute_of_day(&self, now: f64) -> u32 {
        (((now as i64 + self.tz_offset).rem_euclid(86400)) / 60) as u32
    }

    pub fn level(&self) -> u32 {
        LEVELS.iter().filter(|&&x| self.st.xp >= x).count() as u32
    }

    fn gain(&mut self, xp: f32) {
        let before = self.level();
        self.st.xp += xp;
        let after = self.level();
        if after > before {
            let title = TITLES[(after - 1) as usize];
            self.queue.push_front((format!("LEVEL UP! ★\nWE'RE {title}S"), 4.0));
            let dec = self.local(self.now).1 == 12;
            if Wear::ALL.iter().any(|w| w.level(dec) == after) {
                self.queue.push_back(("NEW OUTFIT\nUNLOCKED! ★".into(), 3.5));
            }
            self.bubble = None;
            self.confetti(18);
            self.sound(Snd::Tada);
        }
    }

    fn wear_now(&self) -> Wear {
        if self.bread_until > self.now {
            return Wear::Bread;
        }
        let hour = self.local(self.now).3;
        if (1..5).contains(&hour) {
            return Wear::Nightcap;
        }
        if self.music && self.st.wear == "auto" {
            return Wear::Headphones;
        }
        if self.st.wear != "auto" {
            return Wear::from_key(&self.st.wear).unwrap_or(Wear::None);
        }
        let (_, m, d, _) = self.local(self.now);
        if self.cfg.birthday == Some((m, d)) {
            Wear::Party
        } else if m == 12 {
            Wear::Santa
        } else if m == 10 && d >= 24 {
            Wear::Witch
        } else {
            Wear::None
        }
    }

    fn eye_breaks_on(&self) -> bool {
        self.st.eye_breaks.unwrap_or(self.cfg.eye_breaks)
    }

    fn posture_on(&self) -> bool {
        self.st.posture.unwrap_or(self.cfg.posture_nudges)
    }

    /// Move the window toward `target`; true when arrived.
    fn step_toward(&mut self, target: i32, speed: i32) -> bool {
        let target = target.clamp(self.min_x(), self.corner.0.max(self.home().0));
        let d = target - self.win.0;
        // pace scales with her size and with the screen (big screens = longer walks)
        let step = speed * self.scale.max(self.wa.2 / 640);
        if d.abs() <= step {
            self.win.0 = target;
            self.fx.push(Fx::Move(self.win.0, self.win.1));
            true
        } else {
            self.win.0 += d.signum() * step;
            self.fx.push(Fx::Move(self.win.0, self.win.1));
            false
        }
    }

    fn walk_home(&mut self) {
        let x = self.home().0 + CAT_CX * self.scale;
        let far = (self.home().0 - self.win.0).abs() > 100 * self.scale;
        let fl = self.floor();
        self.nav = Some(Nav { x, plat: fl, speed: if far { 4 } else { 2 }, why: Why::Command });
    }

    fn end_fun(&mut self) {
        if matches!(self.fun, Fun::Ball { .. }) {
            self.ball = None;
        }
        if matches!(self.fun, Fun::Laser { .. } | Fun::Ball { .. } | Fun::Zoomies { .. }) {
            self.nav = None;
            self.walk_to = None;
        }
        self.fun = Fun::None;
        self.brushing = false;
        self.next_idle = self.t + (FPS * 8) as u64;
    }

    // ------------------------------------------------------------ break cycle

    fn begin_attention(&mut self, now: f64) {
        self.attn_since = Some(now);
        self.next_attn = now;
        self.attn_stage = 0;
        if self.busy() {
            self.end_fun();
        }
        if self.cfg.notifications {
            let m = self.worked_min(now);
            self.fx.push(Fx::Notify(format!("Meow! You've been working for {m} minutes. Time for a little break with me?")));
        }
    }

    fn attention_step(&mut self, now: f64) {
        let Some(since) = self.attn_since else { return };
        let el = now - since;
        // stage 0: hints & peeking (0-3 min), 1: distraction (3-8), 2: arcane sabotage (8+)
        let stage = if el < 180.0 { 0 } else if el < 480.0 { 1 } else { 2 };
        if stage > self.attn_stage {
            self.attn_stage = stage;
            if stage == 2 && self.cfg.notifications {
                self.fx.push(Fx::Notify("Poko is casting a break hex. Please take a break!".into()));
            }
        }
        if stage == 2 && self.cfg.sabotage {
            if !self.sabotage_started && self.drag.is_none() && !self.menu_shown {
                self.sabotage_started = true;
                self.start_rift(now);
            }
            return;
        }
        if now < self.next_attn || !self.interruptible() {
            return;
        }
        let mins = self.worked_min(now);
        match stage {
            0 => {
                if self.rng.chance(0.35) && !self.on_window() {
                    // drop below the bezel: only ears & eyes peek over the edge
                    // (only at the screen bottom: on a window top it looked chopped off)
                    self.say("...", 2.0);
                    self.set_mode(Mode::Peek, 6.0);
                    self.next_attn = now + 18.0;
                    return;
                }
                let line = format!("{mins} MIN OF WORK!\nBREAK TIME?");
                let msg = match self.rng.next() % 4 {
                    0 => "BREAK TIME!\n♥ ♥ ♥".to_string(),
                    1 => "PSST... HUMAN\nPLAY WITH ME?".to_string(),
                    2 => "MEOW! EYES\nNEED REST!".to_string(),
                    _ => line,
                };
                self.say(&msg, 5.0);
                self.set_mode(Mode::Attention, 4.0);
                self.sound(Snd::Meow);
                self.emit(PK::Bang, CAT_CX as f32 + 8.0, self.head_top());
                self.next_attn = now + 20.0;
            }
            1 => {
                // snatch your cursor and run off with it (you get it back by catching her)
                if self.rng.chance(0.45) && !matches!(self.fun, Fun::Snatch { .. }) {
                    self.snatch_cursor(now);
                    self.next_attn = now + 40.0;
                    return;
                }
                // hop onto the focused window's title bar and paw at it (X11), else patrol
                if let Some((ax, ay, aw, _)) = self.active_win {
                    let p = self.plat_below(ax + aw / 2, ay);
                    if self.rng.chance(0.5) && p.id != 0 && (p.y - ay).abs() < 8 * self.scale {
                        self.nav = Some(Nav { x: ax + aw / 2, plat: p, speed: 5, why: Why::Command });
                        self.say_one(&["*BATS AT YOUR\nWINDOW*", "WHAT'S THIS?\n*PAW PAW*"], 4.0);
                        self.set_mode(Mode::Scratch, 5.0);
                        self.sound(Snd::Mew);
                        self.next_attn = now + 25.0;
                        return;
                    }
                }
                let (hx, _) = self.home();
                if self.win.0 > hx - 60 * self.scale && self.rng.chance(0.5) {
                    self.walk_to = Some(hx - self.rng.range(70.0, 130.0) as i32 * self.scale);
                    self.walk_speed = 2;
                    self.set_mode(Mode::Walk, 0.0);
                    self.next_attn = now + 4.0;
                    return;
                }
                self.say_one(&["HEY! HUMAN!\nLOOK AT ME!", "STAND UP &\nSTRETCH!", "YOUR SPINE\nSAYS HELP", "MEOW MEOW\nMEOW MEOW!"], 5.0);
                self.set_mode(Mode::Scratch, 4.0);
                self.sound(Snd::Meow);
                self.next_attn = now + 25.0;
            }
            _ => {
                self.say_one(&["HSSS! BREAK.\nNOW.", "I'M SERIOUS!\nTAKE A BREAK", "HMPH! >:(\nGO REST"], 5.0);
                self.set_mode(Mode::Hiss, 2.4);
                self.sound(Snd::Hiss);
                self.next_attn = now + 35.0;
            }
        }
    }

    fn start_rift(&mut self, now: f64) {
        self.fx.push(Fx::Dim(true));
        self.fx.push(Fx::Sound(Snd::Purr));
        self.say("CHRONO-TWILIGHT\nFIND MY RIFTS ★", 4.0);
        self.fun = Fun::Rift { corner: 0, until: now + 6.25, hits: 0, cycles: 0 };
        self.set_mode(Mode::Idle, 0.0);
        self.rift_move(0);
    }

    /// Teleport to one of the four screen corners (eye-muscle workout).
    fn rift_move(&mut self, corner: usize) {
        let s = self.scale;
        let (wx, wy, ww, _) = self.wa;
        let left = wx + 30 * s - CAT_CX * s;
        let right = self.corner.0;
        let top = wy - (GROUND - 56) * s;
        let bottom = self.corner.1;
        self.win = match corner % 4 {
            0 => (left, top),
            1 => (right.min(wx + ww - (art::CAT_RIGHT + 1) * s), top),
            2 => (right, bottom),
            _ => (left, bottom),
        };
        self.fx.push(Fx::Move(self.win.0, self.win.1));
        for _ in 0..8 {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            self.emit_v(PK::Glyph(b'B'), CAT_CX as f32 + a.cos() * 22.0, (GROUND - 22) as f32 + a.sin() * 18.0, 0.0, -0.3, 12);
        }
    }

    fn start_break(&mut self, now: f64) {
        self.attn_since = None;
        if self.sabotage_started || matches!(self.fun, Fun::Rift { .. } | Fun::Slash { .. } | Fun::Kidnap { .. }) {
            self.sabotage_started = false;
            self.fx.push(Fx::Dim(false));
            self.end_fun();
            self.queue.push_back(("HEX LIFTED ★
THANK YOU ♥".into(), 3.0));
        }
        if self.cfg.thought_capture && self.st.soul.is_empty() {
            self.fx.push(Fx::SoulPrompt);
        }
        self.happy_loaf_used = false;
        let len = if self.pomo && self.pomos > 0 && self.pomos % 4 == 0 { 15.0 } else { self.cfg.break_length };
        self.break_until = Some(now + len * 60.0);
        self.focus_until = None;
        self.tip = (self.rng.next() % TIPS.len() as u64) as usize;
        self.tip_at = now + 6.0;
        self.say("YAY! BREAK ♥\nLET'S CHILL", 4.0);
        self.set_mode(Mode::Happy, 2.5);
        self.sound(Snd::Chirp);
        self.gain(8.0);
    }

    fn end_break(&mut self, now: f64, early: bool) {
        self.break_until = None;
        self.st.breaks_today += 1;
        self.st.total_breaks += 1;
        self.snoozes = 0;
        self.work_start = now;
        self.schedule_next(now);
        if self.busy() {
            self.end_fun();
        }
        if early {
            self.say("ALREADY? OK..\nSEE YOU SOON", 4.0);
            self.set_mode(Mode::Grumpy, 2.5);
        } else {
            self.say("GOOD JOB! ♥\nBACK TO WORK", 5.0);
            self.set_mode(Mode::Happy, 3.0);
            self.sound(Snd::Chirp);
            self.gain(5.0);
            if self.cfg.notifications {
                self.fx.push(Fx::Notify("Break's over. Good job! Poko is proud of you.".into()));
            }
        }
        if self.pomo {
            self.start_focus(now, true);
        }
    }

    fn start_focus(&mut self, now: f64, auto: bool) {
        self.pomo = true;
        self.fx.push(Fx::Dnd(true));
        self.focus_until = Some(now + 25.0 * 60.0);
        self.attn_since = None;
        self.next_break = now + 25.0 * 60.0 + 60.0;
        if self.busy() {
            self.end_fun();
        }
        self.say(if auto { "BACK TO FOCUS\n25 MIN ★" } else { "FOCUS MODE ★\nI'LL BE QUIET" }, 3.5);
        self.stance = Body::Loaf;
        self.set_mode(Mode::Idle, 0.0);
    }

    fn snooze(&mut self, now: f64) {
        self.attn_since = None;
        self.next_break = now + 600.0;
        self.snoozes += 1;
        if self.snoozes >= 3 {
            self.say("AGAIN?! HSS!\nFINE. 10 MIN", 4.0);
            self.set_mode(Mode::Hiss, 2.2);
            self.sound(Snd::Hiss);
            self.st.joy = (self.st.joy - 8.0).max(0.0);
        } else {
            self.say("FINE...\n10 MORE MIN", 3.5);
            self.set_mode(Mode::Grumpy, 3.0);
        }
    }

    /// Called by main with the user's keyboard/mouse idle time.
    pub fn set_idle(&mut self, idle: f64, now: f64) {
        let need = self.cfg.break_length * 60.0;
        if !self.away && idle >= need {
            self.away = true;
            self.attn_since = None;
            self.break_until = None;
            if self.busy() {
                self.end_fun();
            }
            self.set_mode(Mode::Sleep, 0.0);
        } else if self.away && idle < 5.0 {
            self.away = false;
            self.st.breaks_today += 1;
            self.st.total_breaks += 1;
            self.snoozes = 0;
            self.work_start = now;
            self.schedule_next(now);
            self.say("WELCOME BACK!\nMISSED YOU ♥", 4.0);
            self.set_mode(Mode::Happy, 3.0);
            self.sound(Snd::Chirp);
        }
    }

    // ------------------------------------------------------------ tick

    pub fn tick(&mut self, now: f64) {
        self.now = now;
        self.t += 1;
        self.mt += 1;

        if let Some(q) = self.quit_at {
            if self.t >= q {
                self.fx.push(Fx::Quit);
            }
        }

        let (today, month, dom, hour) = self.local(now);
        if today != self.st.day {
            self.st.day = today;
            self.st.breaks_today = 0;
            self.st.waters_today = 0;
        }
        if self.st.flags_day != today {
            self.st.flags_day = today;
            self.st.flags = 0;
        }

        if now - self.last_minute >= 60.0 {
            self.last_minute = now;
            let sleeping = self.mode == Mode::Sleep;
            let on_break = self.break_until.is_some();
            let s = &mut self.st;
            s.hunger = (s.hunger - 0.35).max(0.0);
            if !on_break {
                s.joy = (s.joy - 0.3).max(0.0);
            }
            s.energy = if sleeping { (s.energy + 2.0).min(100.0) } else { (s.energy - 0.25).max(0.0) };
            s.weight = (s.weight - 0.0002).max(0.0);
        }

        self.step_watches(now);

        if self.hidden_until > 0.0 {
            if now >= self.hidden_until {
                self.hidden_until = 0.0;
                self.fx.push(Fx::Show(true));
                self.say("PEEKABOO! ♥", 3.0);
                self.set_mode(Mode::Happy, 2.0);
            }
            return;
        }

        // bubbles queue up
        let expired = self.bubble.as_ref().map(|b| self.t >= b.1).unwrap_or(true);
        if expired {
            if let Some((s, d)) = self.queue.pop_front() {
                self.say(&s, d);
            }
        }

        // focus (pomodoro)
        if let Some(f) = self.focus_until {
            if now >= f {
                self.pomos += 1;
                if self.cfg.notifications {
                    self.fx.push(Fx::Notify("Focus session done! Break time with Poko.".into()));
                }
                self.fx.push(Fx::Dnd(false));
                self.start_break(now);
                self.say("FOCUS DONE! ★\nBREAK TIME ♥", 4.0);
            }
        }

        // breaks
        if let Some(until) = self.break_until {
            if now >= until {
                self.end_break(now, false);
            } else if now >= self.tip_at {
                self.tip = (self.tip + 1) % TIPS.len();
                self.tip_at = now + 40.0;
            }
        } else if self.quiet() || self.away || self.focus_until.is_some() {
            self.attn_since = None;
            if !self.away && self.focus_until.is_none() && now >= self.next_break {
                self.schedule_next(now);
            }
        } else {
            if self.attn_since.is_none() && now >= self.next_break {
                self.begin_attention(now);
            }
            self.attention_step(now);
        }

        if !self.away {
            self.active_secs += 1.0 / FPS as f64;
        }
        if !self.away && !self.quiet() && self.break_until.is_none() && self.attn_since.is_none() {
            self.hint(now);
            self.wellness(now, month, dom, hour);
        }
        self.step_input(now);
        if self.swatch_until > 0.0 && now >= self.swatch_until {
            self.swatch_until = 0.0;
            art::set_custom(None);
        }
        if self.noise_auto_off > 0.0 && now >= self.noise_auto_off {
            self.noise_auto_off = 0.0;
            self.noise_on = false;
            self.fx.push(Fx::Noise(false));
        }
        if self.soul_pop > 0 {
            self.soul_pop -= 1;
        }
        self.hardware_fx(now);

        self.step_world(now);
        self.step_belt(now);
        if self.t % 8 == 0 {
            self.step_reminders(now);
            self.step_browsing(now);
            self.step_bar(now);
        }
        if let Some((_, until)) = &self.bubble_act {
            if self.t >= *until {
                self.bubble_act = None;
            }
        }
        self.step_mode(now);
        self.step_fun(now);
        self.step_particles();

        // seasonal snow
        if self.st.snow && matches!(month, 12 | 1 | 2) && self.t % 9 == 0 {
            let n = self.parts.iter().filter(|p| p.k == PK::Snow).count();
            if n < 7 {
                let x = self.rng.range(CAT_CX as f32 - 26.0, CAT_CX as f32 + 26.0);
                let vx = self.rng.range(-0.08, 0.08);
                self.emit_v(PK::Snow, x, (GROUND - 62) as f32, vx, 0.3, 200);
            }
        }
    }

    /// Stage "subtle hint": the last 10 minutes before a break is due.
    fn hint(&mut self, now: f64) {
        // subtle hints don't wake her (the real break nag does)
        if self.focus_until.is_some() || !self.interruptible() || now < self.next_hint || self.mode == Mode::Sleep {
            return;
        }
        if self.next_break - now < 600.0 && self.next_break > now {
            self.next_hint = now + 150.0;
            self.say_one(&["MRRP?", "STRETCH CHECK.", "EYES ARE\nDRYING OUT", "WATER NOW.", "BREAK SOON?"], 3.5);
            let m = if self.rng.chance(0.5) { Mode::Stretch } else { Mode::Yawn };
            self.set_mode(m, 3.0);
            self.stance = Body::Sit;
            self.sound(Snd::Chirp);
        }
    }

    fn wellness(&mut self, now: f64, month: u32, dom: u32, hour: u32) {
        // ambient events (greetings, night yawns, surprise zoomies…) never wake
        // her: they simply happen after she wakes up on her own
        if !self.interruptible() || self.mode == Mode::Sleep {
            return;
        }
        // late-night judgment 01:00-05:00: nightcap, blanket, yawns every 10 min
        if (1..5).contains(&hour) && now - self.last_night_yawn > 600.0 {
            self.last_night_yawn = now;
            self.say_one(&["GO TO SLEEP.", "IT'S 3AM.\nWHY.", "*AGGRESSIVE\nYAWN*"], 4.0);
            self.set_mode(Mode::Yawn, 3.0);
            return;
        }
        // un-fed for 4h of uptime: kick the empty bowl & sulk
        if now - self.st.last_fed > 4.0 * 3600.0 && self.st.hunger < 35.0 && now - self.last_protest > 3600.0 {
            self.last_protest = now;
            self.fun = Fun::Kick { x: (CAT_CX - 28) as f32 };
            self.say("*KICKS EMPTY\nBOWL* HMPH.", 4.0);
            self.set_mode(Mode::Protest, 20.0);
            self.sound(Snd::Hiss);
            return;
        }
        if now >= self.next_zoomies && now >= self.stay_until {
            self.next_zoomies = now + self.rng.range(100.0, 140.0) as f64 * 60.0;
            self.say("!!!", 1.0);
            self.fun = Fun::Zoomies { until: now + 5.0, dir: -1 };
            self.set_mode(Mode::Idle, 0.0);
            return;
        }
        if self.active_secs >= self.next_gremlin {
            self.next_gremlin = self.active_secs + self.rng.range(180.0, 240.0) as f64 * 60.0;
            self.start_gremlin(now);
            return;
        }
        let mod_ = self.minute_of_day(now);
        let flags = self.st.flags;
        if self.cfg.birthday == Some((month, dom)) && flags & F_BDAY == 0 {
            self.st.flags |= F_BDAY;
            self.say("HAPPY BIRTHDAY\nHUMAN!!! ♥ ★", 6.0);
            self.queue.push_back(("I GOT YOU A..\nNAP. ♥".into(), 4.0));
            self.confetti(30);
            self.set_mode(Mode::Happy, 4.0);
            self.sound(Snd::Meow);
            return;
        }
        if hour < 11 && flags & F_MORNING == 0 {
            self.st.flags |= F_MORNING;
            self.say_one(&["GOOD MORNING!\n♥ HAVE A NICE\nDAY", "MORNING HUMAN!\nBREAKFAST? :3"], 5.0);
            self.set_mode(Mode::Stretch, 3.0);
            return;
        }
        if (750..840).contains(&mod_) && flags & F_LUNCH == 0 {
            self.st.flags |= F_LUNCH;
            self.say("LUNCH TIME?\nEAT SOMETHING ♥", 5.0);
            self.set_mode(Mode::Meow, 2.0);
            self.sound(Snd::Mew);
            return;
        }
        if (1080..1140).contains(&mod_) && flags & F_EVENING == 0 {
            self.st.flags |= F_EVENING;
            self.say("WRAP UP SOON?\nYOU DID GREAT ★", 5.0);
            self.set_mode(Mode::Happy, 2.0);
            return;
        }
        let late = self.cfg.bedtime_hour < 24 && (hour >= self.cfg.bedtime_hour || hour < 4);
        if late && now - self.last_bedtime > 3600.0 {
            self.last_bedtime = now;
            if flags & F_SUMMARY == 0 {
                self.st.flags |= F_SUMMARY;
                let s = format!("TODAY: {} BREAKS\n{} WATERS ♥", self.st.breaks_today, self.st.waters_today);
                self.queue.push_back((s, 5.0));
            }
            self.say("IT'S LATE...\nGO SLEEP ♥", 6.0);
            self.set_mode(Mode::Yawn, 2.5);
            self.sound(Snd::Mew);
            return;
        }
        if self.eye_breaks_on() && now >= self.next_eye {
            self.next_eye = now + 20.0 * 60.0;
            self.fun = Fun::EyeRule { until: now + 20.0 };
            return;
        }
        if self.cfg.water_every > 0.0 && now >= self.next_water {
            self.next_water = now + self.cfg.water_every * 60.0;
            self.water = 6;
            self.say("SIP SOME WATER\nWITH ME! ♥", 5.0);
            self.queue.push_back(("(MENU: WELLNESS\n> I DRANK WATER)".into(), 3.5));
            self.set_mode(Mode::Drink, 4.5);
            return;
        }
        if self.posture_on() && now >= self.next_posture {
            self.next_posture = now + self.rng.range(45.0, 75.0) as f64 * 60.0;
            self.say_one(&["SIT UP STRAIGHT\nSHOULDERS DOWN", "POSTURE CHECK!\nBACK STRAIGHT ★", "FEET FLAT,\nCHIN UP ♥"], 5.0);
            self.set_mode(Mode::Posture, 4.0);
        }
    }

    fn step_mode(&mut self, now: f64) {
        let cx = CAT_CX as f32;
        let top = self.head_top();
        match self.mode {
            Mode::Walk if self.nav.is_some() || self.busy() => {}
            Mode::Walk => {
                let target = self.walk_to.unwrap_or(self.win.0);
                let sp = self.walk_speed;
                if self.step_toward(target, sp) {
                    self.walk_to = None;
                    self.walk_speed = 1;
                    if self.attn_since.is_some() {
                        self.set_mode(Mode::Scratch, 3.0);
                        self.say("HEY! LOOK!\nBREAK TIME!", 4.0);
                        self.sound(Snd::Mew);
                    } else {
                        self.set_mode(Mode::Idle, 0.0);
                    }
                }
            }
            Mode::Sleep => {
                if self.mt % (FPS + 4) == 0 {
                    self.emit(PK::Z, cx + 10.0, top + 18.0);
                }
                if self.mlen == 0 && !self.away && !self.quiet() && self.st.energy >= 95.0 {
                    self.set_mode(Mode::Yawn, 2.5);
                }
            }
            Mode::Happy | Mode::Purr | Mode::Treat | Mode::Knead | Mode::SlowBlink => {
                if self.mt % 5 == 1 && (self.mode != Mode::SlowBlink || self.mt + 6 > self.mlen) {
                    let k = if matches!(self.mode, Mode::Purr | Mode::Knead) { PK::SmallHeart } else { PK::Heart };
                    let x = cx + self.rng.range(-12.0, 12.0);
                    self.emit(k, x, top + 2.0);
                }
            }
            Mode::Eat => {
                if self.mt % 7 == 0 {
                    self.bowl = (self.bowl - 1).max(0);
                    self.emit(PK::Crumb, cx - 22.0, (GROUND - 6) as f32);
                }
            }
            Mode::Drink => {
                if self.mt % 8 == 0 {
                    self.water = (self.water - 1).max(1);
                }
            }
            Mode::Hiss => {
                if self.mt == 1 {
                    self.emit(PK::Anger, cx + 9.0, top);
                }
            }
            Mode::Scratch => {
                if self.mt % 4 == 0 {
                    let x = cx + self.rng.range(-12.0, 12.0);
                    self.emit(PK::Sparkle, x, top);
                }
            }
            Mode::Meow | Mode::Attention => {
                if self.mt % 8 == 2 {
                    self.emit(PK::Note, cx + 14.0, top + 4.0);
                }
            }
            Mode::Sneeze => {
                if self.mt == 5 {
                    self.say("ACHOO!", 1.5);
                    self.sound(Snd::Sneeze);
                    for _ in 0..5 {
                        let vx = self.rng.range(-1.2, -0.3);
                        let vy = self.rng.range(-0.6, 0.3);
                        self.emit_v(PK::Sparkle, cx - 4.0, top + 20.0, vx, vy, 10);
                    }
                }
            }
            Mode::Hiccup => {
                if self.mt % 8 == 1 {
                    self.say("HIC!", 0.6);
                }
            }
            Mode::Shake => {
                if self.mt % 2 == 0 {
                    for _ in 0..2 {
                        let vx = self.rng.range(-1.5, 1.5);
                        let vy = self.rng.range(-1.0, 0.0);
                        let y = top + self.rng.range(10.0, 35.0);
                        self.emit_v(PK::Drop, cx, y, vx, vy, 10);
                    }
                }
            }
            Mode::Curious => {
                if self.mt == 4 {
                    self.emit(PK::Note, cx + 14.0, top + 2.0);
                }
            }
            Mode::Sad => {
                if self.mt % 6 == 0 {
                    let x = cx + if self.rng.chance(0.5) { -6.0 } else { 6.0 };
                    self.emit_v(PK::Drop, x, top + 18.0, 0.0, 0.5, 10);
                }
            }
            Mode::Dance => {
                if self.mt % 6 == 0 {
                    let x = cx + self.rng.range(-16.0, 16.0);
                    self.emit(PK::Note, x, top + 4.0);
                }
            }
            Mode::Spin => {
                if self.mt % 6 == 0 {
                    let x = cx + self.rng.range(-15.0, 15.0);
                    self.emit(PK::Sparkle, x, (GROUND - 20) as f32);
                }
            }
            Mode::Idle => {
                if self.break_until.is_some() && self.mt % 20 == 0 {
                    let x = cx + self.rng.range(-14.0, 14.0);
                    self.emit(PK::Sparkle, x, top + 6.0);
                }
                // an errand you asked for (walk there, come here) isn't interrupted
                // by idle whims; neither is a task her agent brain is working on
                let errand = self.nav.map(|n| matches!(n.why, Why::Command | Why::Come)).unwrap_or(false);
                if self.t >= self.next_idle && self.drag.is_none() && !self.menu_shown && !self.busy() && !errand && !self.agent_busy() {
                    self.idle_action(now);
                }
            }
            _ => {}
        }
        if self.mlen > 0 && self.mt >= self.mlen {
            self.mode_done();
        }
    }

    fn mode_done(&mut self) {
        let prev = self.mode;
        match prev {
            Mode::Eat => {
                self.bowl = 0;
                self.st.last_fed = self.now;
                if !self.happy_loaf_used && self.attn_since.is_none() && self.break_until.is_none() {
                    self.happy_loaf_used = true;
                    self.next_break += 600.0;
                    self.say("HAPPY LOAF ★\n+10 MIN FOCUS", 3.5);
                } else {
                    self.say_one(&["NOM NOM ♥", "YUMMY! ♥", "TASTY! THX!"], 3.0);
                }
                self.stance = Body::Loaf;
                self.set_mode(Mode::Happy, 2.5);
            }
            Mode::Drink => {
                self.water = 0;
                self.set_mode(Mode::Idle, 0.0);
            }
            Mode::Hiss => self.set_mode(Mode::Grumpy, 6.0),
            Mode::Treat => self.set_mode(Mode::Happy, 2.0),
            Mode::Play => {
                self.st.joy = (self.st.joy + 20.0).min(100.0);
                self.st.energy = (self.st.energy - 8.0).max(0.0);
                self.st.weight = (self.st.weight - 0.03).max(0.0);
                self.gain(5.0);
                self.say("THAT WAS FUN!\n♥ ♥", 3.0);
                self.set_mode(Mode::Happy, 2.0);
                { self.planner.after_play(); self.st.games_played += 1; }
            }
            Mode::Sleep => {
                self.planner.after_wake(self.now);
                self.set_mode(Mode::Yawn, 2.5);
            }
            Mode::SlowBlink => {
                self.say("I LOVE YOU TOO\n♥ (IN CAT)", 4.0);
                self.gain(3.0);
                self.set_mode(Mode::Happy, 2.5);
            }
            Mode::BellyUp => {
                self.stance = Body::Loaf;
                self.set_mode(Mode::Idle, 0.0);
            }
            Mode::Doze => {
                self.say("!! I'M AWAKE", 1.5);
                self.set_mode(Mode::Startle, 1.0);
            }
            Mode::Sad => {
                self.say("...PET ME?", 3.0);
                self.set_mode(Mode::Idle, 0.0);
            }
            Mode::Protest => {
                self.say("...FINE. I\nFORGIVE YOU", 3.0);
                self.set_mode(Mode::Idle, 0.0);
            }
            _ => self.set_mode(Mode::Idle, 0.0),
        }
        if self.mode == Mode::Idle {
            self.next_idle = self.t + self.idle_gap();
        }
    }

    /// How long she idles between activities, by activity level.
    fn idle_gap(&mut self) -> u64 {
        let (a, b) = match self.st.activity {
            0 => (18.0, 40.0),
            1 => (8.0, 20.0),
            2 => (4.0, 11.0),
            _ => (1.5, 5.0),
        };
        (self.rng.range(a, b) * FPS as f32) as u64
    }

    fn idle_action(&mut self, now: f64) {
        self.next_idle = self.t + self.idle_gap();
        if self.quiet() || self.away {
            self.set_mode(Mode::Sleep, 0.0);
            return;
        }
        if self.focus_until.is_some() {
            // focus: stay quiet and cosy
            if self.rng.chance(0.5) {
                let d = self.rng.range(60.0, 180.0);
                self.set_mode(Mode::Sleep, d);
            } else {
                self.stance = Body::Loaf;
                self.set_mode(Mode::Idle, 0.0);
            }
            return;
        }
        let home = self.home();
        if self.st.hunger < 30.0 && self.rng.chance(0.5) {
            self.say_one(&["FEED ME\nPLS :3", "SO HUNGRY..\nFISH?", "MY BOWL IS\nEMPTY :("], 4.0);
            self.set_mode(Mode::Meow, 2.0);
            self.sound(Snd::Mew);
            return;
        }
        if self.st.joy < 25.0 && self.rng.chance(0.4) {
            self.say_one(&["PAY ATTENTION\nTO ME!", "HMPH. NOBODY\nPLAYS W/ ME"], 4.0);
            self.set_mode(Mode::Grumpy, 4.0);
            return;
        }
        self.planner.update_tired(self.st.energy);
        let sleepy = self.planner.tired;
        let night = self.local(now).3 < 5;
        // activity level: how much she roams and plays vs. lounges
        let act = [0.25f32, 1.0, 1.9, 3.2][self.st.activity.min(3) as usize];
        let lazy = [2.2f32, 1.0, 0.55, 0.25][self.st.activity.min(3) as usize];
        let free = self.st.roam && now >= self.stay_until && !self.follow;
        let energy_ok = if self.st.energy > 25.0 { 1.0 } else { 0.2 };
        let roam_w = if free { 4.5 * act * energy_ok } else { 0.0 };
        let choices: &[(f32, u8)] = &[
            (roam_w, 38),                               // explore the screen
            (if free { 1.5 * act } else { 0.0 }, 40),   // trot along this surface
            (if free { 1.2 * act * energy_ok } else { 0.0 }, 39), // plays ball by herself (runs off: not while told to stay)
            (0.6 * act * energy_ok, 41),                // pounces on a speck / bug
            (3.0, 0),                                  // groom
            (if sleepy { 3.0 } else { 1.2 }, 1),       // yawn
            (1.0, 2),                                  // meow
            (1.5, 3),                                  // wander
            (2.0, 4),                                  // look around
            (if sleepy { 5.0 } else { 0.7 * lazy }, 5), // nap
            (if self.st.energy > 40.0 { 0.6 } else { 0.0 }, 6), // yarn alone
            (1.3, 7),                                  // big stretch
            (2.5, 8),                                  // change pose
            (1.0, 9),                                  // knead
            (0.8, 10),                                 // belly up
            (0.4, 11),                                 // sneeze
            (0.3, 12),                                 // hiccups
            (0.4, 13),                                 // chase tail
            (0.5 * act, 14),                           // butterfly
            (0.4, 15),                                 // knock cup
            (0.25, 16),                                // gift
            (if !free { 0.0 } else if night { 1.0 } else { 0.2 * act * act * energy_ok }, 17), // zoomies
            (1.2, 18),                                 // thought
            (0.5, 19),                                 // fact
            (0.4, 20),                                 // joke
            (0.6, 21),                                 // kind words
            (if self.st.hunger < 45.0 { 4.0 } else { 0.0 }, 22), // helps herself to her bowl
            (0.7, 23),                                 // finds a box
            (0.8, 24),                                 // slow blinks at you
            (0.5, 25),                                 // drinks water
            (0.4, 26),                                 // brings a toy & plays
            (0.35, 27),                                // becomes bread
            (1.6, 28),                                 // curious head tilt
            (0.9, 29),                                 // happy hop
            (0.6, 30),                                 // head shake
            (if sleepy { 2.0 } else { 0.5 * lazy }, 31), // dozes off
            (if self.music { 3.0 } else { 0.25 }, 32), // dances
            (0.7, 33),                                 // sniffs around
            (0.5, 34),                                 // peek-a-boo
            (0.5, 35),                                 // shy
            (if self.st.joy < 40.0 { 1.5 } else { 0.1 }, 36), // sad
            (0.9, 37),                                 // waves hello
        ];
        let mut pick = match self.planner.queue.pop_front() {
            // a sequence in progress (rest after play, settle into a nap…)
            Some(next) => next,
            None => {
                let energy = self.st.energy;
                let weights: Vec<(f32, u8)> = choices.iter().map(|&(w, id)| (w * self.planner.factor(id, now, energy, night), id)).collect();
                let total: f32 = weights.iter().map(|c| c.0).sum();
                let mut r = self.rng.f() * total;
                let mut pick = 0;
                for &(w, id) in &weights {
                    if r < w {
                        pick = id;
                        break;
                    }
                    r -= w;
                }
                pick
            }
        };
        if pick == plan::pick::NAP {
            // a real nap: yawn (unless she just did), then settle in
            let just_yawned = self.planner.recent.back().map(|r| r.0 == plan::pick::YAWN).unwrap_or(false);
            if just_yawned {
                pick = plan::pick::SETTLE_SLEEP;
                self.planner.queue.clear();
            } else {
                pick = plan::pick::YAWN;
                self.planner.start_nap();
            }
        }
        self.planner.remember(pick, now);
        if !self.planner.queue.is_empty() {
            // keep a sequence flowing
            self.next_idle = self.t + (FPS as f32 * self.rng.range(2.0, 3.5)) as u64;
        }
        let cx = CAT_CX as f32;
        match pick {
            0 => self.set_mode(Mode::Groom, 4.0),
            1 => self.set_mode(Mode::Yawn, 2.5),
            42 => {
                // circle, curl up, and actually sleep for a while
                self.stance = Body::Sit;
                let mins = if self.planner.tired || night { self.rng.range(5.0, 10.0) } else { self.rng.range(3.0, 5.0) };
                self.set_mode(Mode::Sleep, mins * 60.0);
            }
            43 => {
                self.stance = Body::Loaf;
                self.say_one(&["*PANTS*", "*CATCHES\nHER BREATH*", "PHEW ♥"], 2.0);
                self.set_mode(Mode::Idle, 0.0);
                self.next_idle = self.t + (FPS as f32 * self.rng.range(6.0, 10.0)) as u64;
            }
            44 => self.set_mode(Mode::Look, 3.0),
            2 => {
                self.say_one(MEOWS, 2.5);
                self.set_mode(Mode::Meow, 2.0);
                if self.rng.chance(0.35) {
                    self.sound(Snd::Mew);
                }
            }
            3 | 40 => {
                let _ = home;
                let s = self.scale;
                let cur = self.cur_plat();
                let (lo, hi) = self.x_range();
                let (fx, _) = self.feet();
                let off = self.rng.range(25.0, 90.0) as i32 * s * if self.rng.chance(0.5) { -1 } else { 1 };
                let x = (fx + off).clamp((cur.x0 + 14 * s).max(lo), (cur.x1 - 14 * s).min(hi));
                if self.st.roam && now >= self.stay_until {
                    self.nav = Some(Nav { x, plat: cur, speed: 1 + self.st.activity.min(2) as i32, why: Why::Explore });
                } else {
                    self.set_mode(Mode::Look, 3.0);
                }
            }
            38 => self.explore(),
            39 => {
                if self.ball.is_none() {
                    self.ball_spawn(true);
                    self.set_mode(Mode::Idle, 0.0);
                }
            }
            41 => {
                self.say_one(&["!!", "A BUG?!", "*WIGGLES*"], 1.5);
                let (fx, _) = self.feet();
                let cur = self.cur_plat();
                let s = self.scale;
                let dx = self.rng.range(18.0, 40.0) as i32 * s * if self.rng.chance(0.5) { -1 } else { 1 };
                let (lo, hi) = self.x_range();
                let x = (fx + dx).clamp((cur.x0 + 12 * s).max(lo), (cur.x1 - 12 * s).min(hi));
                self.leap(x, cur.y);
            }
            4 => self.set_mode(Mode::Look, 3.0),
            5 => {
                let s = if sleepy { self.rng.range(40.0, 120.0) } else { self.rng.range(15.0, 40.0) };
                self.set_mode(Mode::Sleep, s);
            }
            6 => {
                self.set_mode(Mode::Play, 6.0);
                self.yarn = true;
            }
            7 => self.set_mode(Mode::Stretch, 3.0),
            8 => {
                let opts = [Body::Sit, Body::Loaf, Body::SideSit];
                let i = (self.rng.next() % 3) as usize;
                self.stance = if opts[i] == self.stance { opts[(i + 1) % 3] } else { opts[i] };
                self.set_mode(Mode::Idle, 0.0);
            }
            9 => {
                self.say_one(&["MAKING\nBISCUITS ♥", "KNEAD KNEAD\nKNEAD :3"], 3.0);
                self.set_mode(Mode::Knead, 6.0);
                self.sound(Snd::Purr);
            }
            10 => {
                self.say_one(&["BELLY RUB?\n(IT'S A TRAP)", "*ROLLS OVER*", "LOOK AT MY\nFLUFFY TUMMY"], 3.0);
                self.set_mode(Mode::BellyUp, 8.0);
            }
            11 => self.set_mode(Mode::Sneeze, 2.0),
            12 => self.set_mode(Mode::Hiccup, 3.5),
            13 => {
                self.say("MY TAIL!!\nI'LL GET IT!", 3.0);
                self.set_mode(Mode::Spin, 3.0);
            }
            14 => {
                self.fun = Fun::Butterfly {
                    x: cx - 70.0,
                    y: (GROUND - 60) as f32,
                    vx: 0.8,
                    vy: 0.0,
                    until: now + 7.0,
                    pounce: 0,
                };
                self.stance = Body::Sit;
                self.set_mode(Mode::Idle, 0.0);
                self.sound(Snd::Chatter);
            }
            15 => {
                self.fun = Fun::Cup { x: cx - 26.0, t0: self.t };
                self.stance = Body::Sit;
                self.set_mode(Mode::Idle, 0.0);
            }
            16 => {
                self.fun = Fun::Gift { stage: 0 };
                self.set_mode(Mode::Idle, 0.0);
            }
            17 => {
                self.say("ZOOMIES!!!", 2.0);
                self.sound(Snd::Zoom);
                self.fun = Fun::Zoomies { until: now + 6.0, dir: -1 };
                self.set_mode(Mode::Idle, 0.0);
            }
            18 => self.say_one(THOUGHTS, 4.5),
            19 => {
                if self.is_dog() {
                    self.say_one(DOG_FACTS, 5.0)
                } else {
                    self.say_one(FACTS, 5.0)
                }
            }
            20 => self.joke(),
            22 => {
                self.bowl_kind = 0;
                self.bowl = 6;
                self.st.hunger = (self.st.hunger + 30.0).min(100.0);
                self.say_one(&["SNACK TIME ♥", "*CRUNCH CRUNCH*", "MY BOWL! ♥"], 3.0);
                self.set_mode(Mode::Eat, 5.0);
            }
            23 => {
                self.say_one(&["A BOX!! ♥", "IF I FITS..."], 2.5);
                self.fun = Fun::Box { until: now + self.rng.range(25.0, 70.0) as f64 };
                self.set_mode(Mode::Idle, 0.0);
            }
            24 => self.set_mode(Mode::SlowBlink, 3.0),
            25 => {
                self.water = 6;
                self.set_mode(Mode::Drink, 4.0);
            }
            26 => {
                self.set_mode(Mode::Play, 7.0);
                self.yarn = true;
            }
            28 => {
                self.say_one(&["?", "HMM?", "WHAT'S THAT?"], 2.0);
                self.set_mode(Mode::Curious, 3.0);
            }
            29 => self.set_mode(Mode::Hop, 2.0),
            30 => self.set_mode(Mode::HeadShake, 1.5),
            31 => self.set_mode(Mode::Doze, 6.0),
            32 => {
                self.say_one(&["♪ ♪ ♪", "DANCE TIME!", "VIBING ♪"], 3.0);
                self.set_mode(Mode::Dance, 6.0);
            }
            33 => self.set_mode(Mode::Sniff, 4.0),
            34 => {
                self.say("PEEK-A-...", 1.5);
                self.queue.push_back(("BOO! ♥".into(), 1.8));
                self.set_mode(Mode::Peekaboo, 3.0);
            }
            35 => {
                self.say_one(&["*SHY*", "O-OH, HI ♥"], 2.5);
                self.set_mode(Mode::Shy, 3.0);
            }
            36 => {
                self.say_one(&["NOBODY PLAYS\nWITH ME..", "*SNIFF*"], 3.5);
                self.set_mode(Mode::Sad, 4.0);
            }
            37 => {
                self.say_one(&["HI HUMAN! ♥", "HELLO! ♥"], 2.5);
                self.set_mode(Mode::Wave, 2.5);
            }
            27 => {
                self.bread_until = now + self.rng.range(25.0, 45.0) as f64;
                self.stance = Body::Loaf;
                self.say_one(&["I AM BREAD.", "LOAF MODE:\nACTIVATED ★", "*IS BREAD*"], 4.0);
                self.set_mode(Mode::Idle, 0.0);
            }
            _ => self.say_one(KIND, 4.0),
        }
    }

    fn joke(&mut self) {
        let (a, b) = JOKES[(self.rng.next() % JOKES.len() as u64) as usize];
        self.say(a, 4.0);
        self.queue.push_back((b.to_string(), 4.0));
        self.set_mode(Mode::Meow, 1.5);
    }

    fn step_fun(&mut self, now: f64) {
        let mut fun = std::mem::replace(&mut self.fun, Fun::None);
        let cx = CAT_CX as f32;
        let s = self.scale;
        let mut keep = true;
        match &mut fun {
            Fun::None => keep = false,
            Fun::Laser { until, caught, last_move } => {
                let moved = self.pointer.map(|p| (p.0 - self.last_ptr.0).abs() + (p.1 - self.last_ptr.1).abs() > 3).unwrap_or(false);
                if let Some(p) = self.pointer {
                    if moved {
                        *last_move = now;
                        *until = until.max(now + 20.0);
                    }
                    self.last_ptr = (p.0, p.1, self.t);
                }
                if now >= *until || now - *last_move > 14.0 {
                    keep = false;
                    let n = *caught;
                    self.st.weight = (self.st.weight - 0.05).max(0.0);
                    self.st.joy = (self.st.joy + 15.0).min(100.0);
                    self.st.energy = (self.st.energy - 6.0).max(0.0);
                    self.gain(6.0 + n as f32 * 0.5);
                    let line = if n > 0 { format!("*PANTS* CAUGHT\nIT {n} TIMES! ★") } else { "*PANTS* THE DOT\nESCAPED AGAIN".to_string() };
                    self.say(&line, 4.0);
                    { self.planner.after_play(); self.st.games_played += 1; }
                    self.nav = None;
                    self.walk_to = None;
                    self.set_mode(Mode::Happy, 2.0);
                } else if let Some((lx, ly)) = self.pointer {
                    self.chase(lx as f32, ly as f32, 10);
                }
            }
            Fun::CursorChase { until, caught } => {
                if now >= *until {
                    keep = false;
                    let n = *caught;
                    self.say(&if n > 0 { format!("*PANTS* GOT YOUR\nCURSOR {n} TIMES ★") } else { "*PANTS* TOO FAST\nFOR ME".into() }, 3.5);
                    self.set_mode(Mode::Happy, 2.0);
                    { self.planner.after_play(); self.st.games_played += 1; }
                } else if let Some((px, py)) = self.pointer {
                    let (fx, fy) = self.feet();
                    if (px - fx).abs() < 24 * s && (py - (fy - 20 * s)).abs() < 60 * s && self.t >= self.next_pounce {
                        *caught += 1;
                        self.next_pounce = self.t + (FPS * 2) as u64;
                        self.say_one(&["GOT IT!", "*POUNCE*", "MINE!!"], 1.2);
                        self.emit(PK::Star, cx, (GROUND - 20) as f32);
                        self.sound(Snd::Squeak);
                    }
                    self.chase(px as f32, py as f32, 12);
                }
            }
            Fun::Snatch { stage, t0, until, dir } => {
                let (fx, fy) = self.feet();
                if *stage == 0 {
                    match self.pointer {
                        Some((px, py)) => {
                            let close = (px - fx).abs() < 30 * s && (py - (fy - 20 * s)).abs() < 110 * s;
                            if close || now - *t0 > 9.0 {
                                // got it: off she goes, the cursor in her mouth
                                *stage = 1;
                                *until = now + self.rng.range(15.0, 22.0) as f64;
                                *dir = if fx > self.wa.0 + self.wa.2 / 2 { -1 } else { 1 };
                                self.nav = None;
                                self.say_one(&["*SNATCH!*\nBREAK TIME ♥", "*YOINK*\nCATCH ME!", "MINE NOW.\nTAKE A BREAK"], 3.0);
                                self.emit(PK::Bang, cx + 8.0, self.head_top());
                                self.sound(Snd::Excited);
                            } else {
                                self.chase(px as f32, py as f32, 10);
                            }
                        }
                        None => keep = false,
                    }
                } else if now >= *until {
                    keep = false;
                    self.say_one(&["FINE. HERE.\n*DROPS IT*", "*SPITS IT OUT*\nBREAK THO?"], 3.0);
                    self.set_mode(Mode::Idle, 0.0);
                    self.nav = None;
                } else {
                    // zoom around with it, turning at the screen edges
                    let (lo, hi) = self.x_range();
                    let tx = if *dir > 0 { hi } else { lo };
                    if (fx - tx).abs() < 40 * s {
                        *dir = -*dir;
                        self.say_one(&["NYA NYA ♥", "CAN'T CATCH ME", "*TAIL SWISH*"], 1.5);
                    }
                    let fl = self.floor();
                    if self.nav.map(|n| (n.x - tx).abs() > 10).unwrap_or(true) {
                        self.nav = Some(Nav { x: tx, plat: fl, speed: 9, why: Why::Chase });
                    }
                }
            }
            Fun::Ball { until, alone, .. } => {
                let held = self.ball.map(|b| b.held).unwrap_or(false);
                if self.ball.is_none() || (now >= *until && !held) {
                    keep = false;
                    let alone = *alone;
                    self.ball = None;
                    self.nav = None;
                    self.walk_to = None;
                    self.st.joy = (self.st.joy + 10.0).min(100.0);
                    self.st.energy = (self.st.energy - 5.0).max(0.0);
                    self.gain(4.0);
                    self.say(if alone { "*PUTS BALL\nAWAY* ♥" } else { "BEST GAME\nEVER ♥ *PANTS*" }, 3.0);
                    { self.planner.after_play(); self.st.games_played += 1; }
                    self.set_mode(Mode::Happy, 2.0);
                } else if let Some(b) = self.ball {
                    if held {
                        // watch it, wiggle, wait for the throw
                        self.nav = None;
                        if self.mode == Mode::Walk {
                            self.mode = Mode::Idle;
                        }
                    } else if !self.try_bat() || self.air.is_some() {
                        let resting = b.vx.abs() + b.vy.abs() < 30.0;
                        let _ = resting;
                        self.chase(b.x, b.y, 6);
                    }
                }
            }
            Fun::Feather { until } => {
                if now >= *until {
                    keep = false;
                    self.gain(5.0);
                    self.st.joy = (self.st.joy + 15.0).min(100.0);
                    self.say("FEATHER =\nDEFEATED ★", 3.0);
                    self.set_mode(Mode::Happy, 2.0);
                } else if let Some((px, py)) = self.pointer {
                    let lx = ((px - self.win.0) as f32 / s as f32).clamp(10.0, W as f32 - 8.0);
                    let ly = ((py - self.win.1) as f32 / s as f32).clamp(12.0, GROUND as f32 - 10.0);
                    self.feather.0 += (lx - self.feather.0) * 0.5;
                    self.feather.1 += (ly - self.feather.1) * 0.5;
                }
            }
            Fun::Fish { until, fish, score, next } => {
                if now >= *until {
                    keep = false;
                    let sc = *score;
                    let best = sc > self.st.best_fish;
                    self.st.best_fish = self.st.best_fish.max(sc);
                    self.st.hunger = (self.st.hunger + sc as f32 * 2.0).min(100.0);
                    self.gain(4.0 + sc as f32 * 0.5);
                    let txt = if best {
                        format!("{sc} FISH! ★\nNEW RECORD!!")
                    } else {
                        format!("{sc} FISH! ♥\nBEST: {}", self.st.best_fish)
                    };
                    self.say(&txt, 5.0);
                    self.set_mode(Mode::Happy, 3.0);
                    if best {
                        self.confetti(20);
                    }
                } else {
                    if self.t >= *next {
                        let x = self.rng.range(cx - 95.0, cx + 15.0);
                        let vy = self.rng.range(0.7, 1.5);
                        fish.push((x, -4.0, vy));
                        *next = self.t + self.rng.range(4.0, 9.0) as u64;
                    }
                    for f in fish.iter_mut() {
                        f.1 += f.2;
                    }
                    let before = fish.len();
                    fish.retain(|f| f.1 < (GROUND - 3) as f32);
                    for _ in fish.len()..before {
                        let x = self.rng.range(cx - 95.0, cx + 15.0);
                        self.emit_v(PK::Drop, x, (GROUND - 3) as f32, 0.0, -0.5, 4);
                    }
                }
            }
            Fun::Hide { until, stage } => {
                if *stage == 0 && now >= *until - 87.0 {
                    // done counting: teleport somewhere along the bottom of the screen
                    *stage = 1;
                    let lo = self.min_x() + 40 * s;
                    let hi = self.corner.0 - 60 * s;
                    let x = if hi > lo { self.rng.range(lo as f32, hi as f32) as i32 } else { self.corner.0 };
                    self.win = (x, self.corner.1);
                    self.plat = 0;
                    self.nav = None;
                    self.fx.push(Fx::Move(self.win.0, self.win.1));
                    self.bubble = None;
                } else if now >= *until {
                    keep = false;
                    self.say("YOU GAVE UP?\nI WIN! HEHE", 4.0);
                    self.set_mode(Mode::Happy, 2.0);
                    self.walk_home();
                } else if *stage == 1 && self.t % 40 == 0 && self.rng.chance(0.4) {
                    self.say("HEHE", 1.0);
                }
            }
            Fun::Breathe { start } => {
                let el = now - *start;
                if el >= 64.0 {
                    keep = false;
                    self.gain(5.0);
                    self.say("FEEL BETTER? ♥\nI DO", 4.0);
                    self.set_mode(Mode::Happy, 2.0);
                } else {
                    let c = el % 16.0;
                    let n = 4 - (c % 4.0) as i32;
                    let txt = match (c / 4.0) as i32 {
                        0 => format!("BREATHE IN...\n{n}"),
                        1 => format!("HOLD...\n{n}"),
                        2 => format!("BREATHE OUT...\n{n}"),
                        _ => format!("HOLD...\n{n}"),
                    };
                    self.say(&txt, 0.3);
                }
            }
            Fun::Routine { step, until } => {
                if now >= *until {
                    *step += 1;
                    if *step >= ROUTINE.len() {
                        keep = false;
                        self.gain(8.0);
                        self.set_mode(Mode::Happy, 2.5);
                    } else {
                        *until = now + ROUTINE[*step].1;
                        self.say(ROUTINE[*step].0, ROUTINE[*step].1 as f32);
                        self.sound(Snd::Chirp);
                    }
                }
            }
            Fun::EyeGym { until, dir } => {
                if now >= *until {
                    keep = false;
                    self.gain(4.0);
                    self.say("EYES = RESTED\n★ GOOD JOB", 4.0);
                    self.walk_home();
                } else {
                    let home = self.home().0;
                    let target = if *dir < 0 { home - 110 * s } else { home };
                    if self.step_toward(target, 2) {
                        *dir = -*dir;
                    }
                    if self.t % 40 == 0 {
                        self.say("FOLLOW ME WITH\nYOUR EYES ONLY", 5.0);
                    }
                }
            }
            Fun::EyeRule { until } => {
                if now >= *until {
                    keep = false;
                    self.say("GOOD! YOUR EYES\nSAY THANKS ♥", 3.0);
                    self.gain(2.0);
                } else {
                    let n = (*until - now).ceil() as i32;
                    self.say(&format!("20-20-20! LOOK\n20FT AWAY: {n}"), 0.3);
                }
            }
            Fun::Brush { until, strokes } => {
                if now >= *until {
                    keep = false;
                    if *strokes > 10 {
                        self.say("SO FLUFFY ♥\nTHANK YOU", 3.0);
                        self.set_mode(Mode::Happy, 2.0);
                    }
                }
            }
            Fun::Box { until } => {
                if now >= *until {
                    keep = false;
                    self.say("THAT WAS A\nGOOD BOX ★", 3.0);
                    self.stance = Body::Sit;
                }
            }
            Fun::Butterfly { x, y, vx, vy, until, pounce } => {
                if *pounce == 0 {
                    *vx = (*vx + self.rng.range(-0.35, 0.35)).clamp(-1.0, 1.0);
                    *vy = (*vy + self.rng.range(-0.35, 0.35)).clamp(-0.8, 0.8);
                    *x += *vx;
                    *y += *vy;
                    if *x < cx - 80.0 || *x > cx + 25.0 {
                        *vx = -*vx;
                    }
                    *y = y.clamp((GROUND - 80) as f32, (GROUND - 30) as f32);
                    if self.t % 24 == 0 {
                        self.sound(Snd::Chatter);
                    }
                    if now >= *until {
                        *pounce = 1;
                        *vy = -1.6;
                        *vx = if *x < cx { -0.6 } else { 0.6 };
                    }
                } else {
                    *pounce += 1;
                    *x += *vx;
                    *y += *vy;
                    if *pounce == 12 {
                        self.say_one(&["SO CLOSE!!", "NEXT TIME,\nBUTTERFLY...", "I LET IT GO.\nON PURPOSE."], 3.0);
                    }
                    if *pounce > 20 {
                        keep = false;
                    }
                }
            }
            Fun::Cup { x, t0 } => {
                let e = self.t - *t0;
                if e == 1 {
                    self.say("...", 1.5);
                }
                if e > 28 {
                    *x -= 2.5;
                }
                if e == 30 {
                    self.say_one(&["OOPS :3", "IT WAS LIKE\nTHAT ALREADY", "GRAVITY CHECK:\nSTILL WORKS"], 3.0);
                }
                if *x < cx - 64.0 {
                    // tumbles off the edge and shatters into pixel dust
                    keep = false;
                    for _ in 0..14 {
                        let vx = self.rng.range(-1.2, 1.2);
                        let vy = self.rng.range(-1.6, -0.2);
                        let k = if self.rng.chance(0.5) { PK::Dust } else { PK::Confetti(b'c') };
                        self.emit_v(k, *x + 3.0, (GROUND - 3) as f32, vx, vy, 12);
                    }
                    self.say("*CRASH*\n...NOT SORRY", 2.5);
                    self.set_mode(Mode::Happy, 1.5);
                }
            }
            Fun::Gift { stage } => {
                let home = self.home().0;
                match *stage {
                    0 => {
                        if self.step_toward(home - 90 * s, 2) {
                            *stage = 1;
                        }
                    }
                    1 => {
                        if self.step_toward(home, 2) {
                            *stage = 2;
                            keep = false;
                            self.toy_until = now + 25.0;
                            self.say("A GIFT 4 YOU!\nI CAUGHT IT ♥", 4.0);
                            self.set_mode(Mode::Happy, 2.5);
                            self.gain(3.0);
                        }
                    }
                    _ => keep = false,
                }
            }
            Fun::Zoomies { until, dir } => {
                if now >= *until {
                    keep = false;
                    self.st.weight = (self.st.weight - 0.04).max(0.0);
                    self.st.energy = (self.st.energy - 10.0).max(0.0);
                    self.say("WHEEE! ♥\n*FLOP*", 3.0);
                    self.set_mode(Mode::BellyUp, 5.0);
                    { self.planner.after_play(); self.st.games_played += 1; }
                    self.walk_to = None;
                } else {
                    let cur = self.cur_plat();
                    let (lo, hi) = self.x_range();
                    let left = (cur.x0 + 16 * s).max(lo);
                    let right = (cur.x1 - 16 * s).min(hi);
                    let target = if *dir < 0 { left } else { right } - CAT_CX * s;
                    self.walk_to = Some(target);
                    if self.step_toward(target, 9) {
                        *dir = -*dir;
                        if self.rng.chance(0.4) {
                            self.sound(Snd::Zoom);
                        }
                    }
                    if self.t % 3 == 0 {
                        let x = cx + self.rng.range(-10.0, 10.0);
                        self.emit(PK::Sparkle, x, (GROUND - 8) as f32);
                    }
                }
            }
            Fun::Bath { start } => {
                let el = now - *start;
                if el < 5.0 {
                    for _ in 0..2 {
                        let x = cx + self.rng.range(-18.0, 18.0);
                        self.emit_v(PK::Drop, x, (GROUND - 70) as f32, 0.0, 2.2, 16);
                    }
                }
                if (el - 0.15).abs() < 0.07 {
                    self.say("NOOO! WATER!!", 2.0);
                    self.set_mode(Mode::Hiss, 2.0);
                    self.sound(Snd::Hiss);
                } else if (el - 2.6).abs() < 0.07 {
                    self.say("I HATE THIS\nSO MUCH", 2.5);
                    self.set_mode(Mode::Grumpy, 2.6);
                } else if (el - 5.2).abs() < 0.07 {
                    self.say("*SHAKE SHAKE*", 2.0);
                    self.set_mode(Mode::Shake, 2.0);
                }
                if el > 7.5 {
                    keep = false;
                    self.say("HMPH. CLEAN.\nNEVER AGAIN.", 3.5);
                    self.set_mode(Mode::Grumpy, 3.0);
                    self.st.joy = (self.st.joy - 5.0).max(0.0);
                    self.gain(2.0);
                }
            }
            Fun::HighFive { until } => {
                if now >= *until {
                    keep = false;
                    self.say("LEFT HANGING\n:(", 3.0);
                    self.set_mode(Mode::Grumpy, 2.0);
                }
            }
            Fun::Rift { corner, until, hits, cycles } => {
                if self.t % 3 == 0 {
                    let a = self.rng.range(0.0, std::f32::consts::TAU);
                    self.emit_v(PK::Glyph(b'U'), cx + a.cos() * 24.0, (GROUND - 22) as f32 + a.sin() * 20.0, 0.0, 0.0, 6);
                }
                if now >= *until {
                    *corner += 1;
                    if *corner >= 4 {
                        if *hits >= 3 {
                            keep = false;
                            self.fx.push(Fx::Dim(false));
                            self.sabotage_started = false;
                            self.say("HEX LIFTED ★\nEYES REFRESHED", 4.0);
                            self.start_break(now);
                        } else if *cycles >= 1 {
                            keep = false;
                            self.fun = Fun::Slash { start: now, next_kidnap: now + 30.0 };
                            self.say("*PLASMA CLAWS*\nDIMENSION SLASH!", 4.0);
                            self.sound(Snd::Hiss);
                            self.walk_home();
                            self.set_mode(Mode::Hiss, 1.5);
                        } else {
                            *cycles += 1;
                            *corner = 0;
                            *hits = 0;
                            *until = now + 6.25;
                            self.say("AGAIN! CLICK\nME AT EACH RIFT", 3.0);
                            self.rift_move(0);
                        }
                    } else {
                        *until = now + 6.25;
                        let c = *corner;
                        self.rift_move(c);
                    }
                }
            }
            Fun::Slash { start, next_kidnap } => {
                let el = now - *start;
                if el < 1.2 {
                    for _ in 0..3 {
                        let k = self.rng.range(0.0, 1.0);
                        self.emit_v(PK::Glyph(b'w'), 8.0 + k * 100.0, 10.0 + k * 80.0, 0.0, 0.0, 6);
                    }
                }
                if now >= *next_kidnap && self.cfg.sabotage && self.drag.is_none() {
                    *next_kidnap = now + 40.0;
                    if let Some(p) = self.pointer {
                        self.fun = Fun::Kidnap { until: now + 3.0, last: p };
                        self.say("*GRABS YOUR\nCURSOR* MINE!", 3.0);
                        keep = false;
                    }
                }
            }
            Fun::Kidnap { until, last } => {
                let target = (self.win.0 + (CAT_CX - 8) * s, self.win.1 + (GROUND - 24) * s);
                match self.pointer {
                    Some(p) if (p.0 - last.0).abs() + (p.1 - last.1).abs() > 60 => {
                        // the human fought back: let go
                        keep = false;
                        self.say("FINE. KEEP IT.\n>:(", 2.5);
                        self.fun = Fun::Slash { start: now - 10.0, next_kidnap: now + 40.0 };
                    }
                    Some(p) => {
                        let (dx, dy) = (target.0 - p.0, target.1 - p.1);
                        let d = ((dx * dx + dy * dy) as f32).sqrt().max(1.0);
                        let step = 14.0f32.min(d);
                        let np = (p.0 + (dx as f32 / d * step) as i32, p.1 + (dy as f32 / d * step) as i32);
                        self.fx.push(Fx::Warp(np.0, np.1));
                        *last = np;
                    }
                    None => keep = false,
                }
                if now >= *until && keep {
                    keep = false;
                    self.fun = Fun::Slash { start: now - 10.0, next_kidnap: now + 40.0 };
                }
            }
            Fun::Gremlin { x, hp, until } => {
                *x += 0.35;
                if *hp <= 0 {
                    keep = false;
                    self.say("BOSS DEFEATED!\n+15 XP ★", 4.0);
                    for _ in 0..16 {
                        let vx = self.rng.range(-1.0, 1.0);
                        let vy = self.rng.range(-1.6, -0.4);
                        self.emit_v(PK::Confetti(b'Y'), *x + 4.0, (GROUND - 8) as f32, vx, vy, 20);
                    }
                    self.set_mode(Mode::Backflip, 2.5);
                    self.gain(15.0);
                } else if now >= *until || *x > cx - 22.0 {
                    keep = false;
                    self.say("IT GOT AWAY..\nNEXT TIME!", 3.0);
                    self.set_mode(Mode::Grumpy, 2.0);
                }
            }
            Fun::Kick { x } => {
                *x -= 3.0;
                if *x < -16.0 {
                    keep = false;
                }
            }
        }
        let was_none = matches!(fun, Fun::None);
        if keep && matches!(self.fun, Fun::None) {
            self.fun = fun;
        } else if !keep && !matches!(self.fun, Fun::None) {
            // a fun replaced itself with a new one (rift -> slash -> kidnap)
        } else if !keep && matches!(self.fun, Fun::None) && !was_none {
            // a game just ended: rest a little before the next idea
            self.next_idle = self.t + self.idle_gap() / 2 + FPS as u64 * 2;
        }
    }

    fn step_particles(&mut self) {
        for p in &mut self.parts {
            p.x += p.vx;
            p.y += p.vy;
            p.life -= 1;
            if matches!(p.k, PK::Confetti(_)) {
                p.vy += 0.12;
            }
            if p.k == PK::Snow {
                p.vx = (p.vx + ((p.y * 0.3).sin() * 0.02)).clamp(-0.3, 0.3);
                if p.y >= (GROUND) as f32 {
                    p.vy = 0.0;
                    p.vx = 0.0;
                    p.life = p.life.min(30);
                }
            }
        }
        self.parts.retain(|p| p.life > 0 && p.y > -6.0 && p.y < H as f32 + 2.0);
        if self.parts.len() > 60 {
            let n = self.parts.len() - 60;
            self.parts.drain(0..n);
        }
    }

    fn start_gremlin(&mut self, now: f64) {
        self.fun = Fun::Gremlin { x: 4.0, hp: 6, until: now + 20.0 };
        self.say("A TRAY GREMLIN!\nCLICK IT! ★", 3.5);
        self.stance = Body::Sit;
        self.set_mode(Mode::Idle, 0.0);
        self.sound(Snd::Hiss);
    }

    /// Typing cadence: only timestamps and whether it was Backspace. Never the keys.
    pub fn on_key(&mut self, backspace: bool, now: f64) {
        self.keys.push_back((now, backspace));
        while self.keys.front().map(|k| now - k.0 > 10.0).unwrap_or(false) {
            self.keys.pop_front();
        }
        let n = self.keys.len();
        let bs = self.keys.iter().filter(|k| k.1).count();
        // typing burst: ears twitch along
        if n > 35 && self.t >= self.twitch_at + 2 && self.rng.chance(0.08) {
            self.twitch_at = self.t;
        }
        let hour = self.local(now).3;
        let stress = bs >= 12 || ((1..5).contains(&hour) && n > 70);
        if stress && now >= self.next_rage && self.interruptible() {
            self.next_rage = now + 15.0 * 60.0;
            self.rage_until = now + 60.0;
            self.say_one(&["DEEP BREATH...\nIT'S OK ♥", "HEY. BREATHE.\nYOU GOT THIS", "*CALMING PURR*\n♥"], 5.0);
            self.set_mode(Mode::Purr, 3.0);
            if !self.noise_on && crate::sound::SOUND_ENABLED {
                self.noise_on = true;
                self.noise_auto_off = now + 60.0;
                self.fx.push(Fx::Noise(true));
            }
        }
    }

    pub fn on_telemetry(&mut self, snap: Snapshot, now: f64) {
        let was_ghost = self.ghost();
        self.temp = snap.temp_c;
        self.battery = snap.battery;
        let new_rogue = match (&self.rogue, &snap.rogue) {
            (None, Some(_)) => true,
            (Some(a), Some(b)) => a.0 != b.0,
            _ => false,
        };
        self.rogue = snap.rogue;
        if new_rogue {
            if let Some((pid, name, pct)) = &self.rogue {
                let txt = format!("ROGUE PROCESS!\n{} {:.0}%\nPID {pid} (MENU)", short(name, 12), pct);
                self.say(&txt, 6.0);
                self.sound(Snd::Hiss);
            }
        }
        if self.ghost() && !was_ghost && !self.ghost_said {
            self.ghost_said = true;
            self.say("LOW BATTERY..\nPLUG ME IN ♥", 5.0);
        } else if was_ghost && !self.ghost() {
            self.ghost_said = false;
            self.say("AAAH. POWER ♥", 3.0);
        }
        if let Some(t) = self.temp {
            if t > 85.0 && now - self.last_hot_say > 600.0 {
                self.last_hot_say = now;
                self.say(&format!("SO HOT... {t:.0}C\n*FANS SELF*"), 5.0);
            }
        }
    }

    fn ghost(&self) -> bool {
        matches!(self.battery, Some((p, false)) if p < 15)
    }

    pub fn on_ipc(&mut self, line: &str, now: f64) {
        let mut it = line.splitn(3, ' ');
        let (a, b, rest) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
        match (a, b) {
            ("watch", "start") => {
                self.watching = Some(rest.to_string());
                self.say(&format!("WATCHING:\n{}", short(rest, 18)), 3.0);
                self.set_mode(Mode::Sleep, 0.0);
            }
            ("watch", code) => {
                self.watching = None;
                if code == "0" {
                    self.say("BUILD OK! ★\n*BACKFLIP*", 4.0);
                    self.set_mode(Mode::Backflip, 2.5);
                    self.confetti(24);
                    self.sound(Snd::Chirp);
                    self.gain(3.0);
                    if self.cfg.notifications {
                        self.fx.push(Fx::Notify(format!("✓ {} finished", short(rest, 40))));
                    }
                } else {
                    self.say(&format!("IT FAILED!\nEXIT {code} HSSS"), 5.0);
                    self.set_mode(Mode::Hiss, 3.0);
                    for _ in 0..14 {
                        let vx = self.rng.range(-0.8, 0.8);
                        self.emit_v(PK::Fire, CAT_CX as f32 - 12.0, (GROUND - 26) as f32, vx - 1.0, -0.6, 14);
                    }
                    self.sound(Snd::Hiss);
                    if self.cfg.notifications {
                        self.fx.push(Fx::Notify(format!("✗ {} failed (exit {code})", short(rest, 40))));
                    }
                }
            }
            ("port", "wait") => {
                if let Ok(p) = rest.trim().parse() {
                    self.ports.push(p);
                }
                self.say(&format!("WAITING FOR\nPORT {}", rest.trim()), 3.0);
            }
            ("port", "up") => {
                self.ports.retain(|p| p.to_string() != rest.trim());
                self.say(&format!("PORT {} IS UP!\n★ GO GO", rest.trim()), 4.0);
                self.set_mode(Mode::Happy, 2.0);
                self.sound(Snd::Chirp);
            }
            ("do", _) => {
                let a = match b {
                    "laser" => Act::Laser,
                    "chase" => Act::ChaseCursor,
                    "snatch" => Act::Snatch,
                    "stop" => Act::StopGame,
                    "feather" => Act::Feather,
                    "fish" => Act::Fish,
                    "hide" => Act::Hide,
                    "box" => Act::Box,
                    "catnip" | "zoomies" => Act::Catnip,
                    "yarn" => Act::Yarn,
                    "feed" => Act::Feed,
                    "tuna" => Act::Tuna,
                    "treat" => Act::Treat,
                    "water" => Act::Water,
                    "brush" => Act::Brush,
                    "bath" => Act::Bath,
                    "highfive" => Act::HighFive,
                    "blink" => Act::SlowBlink,
                    "break" => Act::Break,
                    "focus" => Act::Focus,
                    "unfocus" => Act::StopFocus,
                    "breathe" => Act::Breathe,
                    "stretch" => Act::Routine,
                    "eyegym" => Act::EyeGym,
                    "drank" => Act::Drank,
                    "magic" | "clipboard" => Act::Alchemy,
                    "ocr" => Act::Ocr,
                    "thought" | "soul" => Act::Soul,
                    "scroll" | "note" => Act::Scroll,
                    "stash" => Act::StashFile,
                    "screenshots" => Act::StashShots,
                    "tile" => Act::Tile,
                    "noise" => Act::PurrNoise,
                    "hex" => Act::Sabotage,
                    "gremlin" => Act::Gremlin,
                    "size" => Act::Size,
                    "panel" => Act::Panel,
                    "transform" | "dog" | "cat" => Act::Transform,
                    "stats" => Act::Stats,
                    "talk" => Act::Talk,
                    "quiet" => Act::Quiet,
                    "quit" => Act::Quit,
                    "ball" => Act::Ball,
                    "outfit" => Act::NextOutfit,
                    "come" | "here" => Act::ComeHere,
                    "follow" => Act::Follow,
                    "stay" => Act::Stay,
                    "explore" | "roam" => Act::Explore,
                    "remember" => Act::RememberClip,
                    "tell" | "bar" => Act::TalkBar,
                    "chill" => Act::SetActivity(0),
                    "normal" => Act::SetActivity(1),
                    "playful" => Act::SetActivity(2),
                    "hyper" => Act::SetActivity(3),
                    _ => return,
                };
                self.close_menu();
                self.act(a, now);
            }
            ("debug", _) => {
                eprintln!(
                    "poko: mode={:?} mt={} mlen={} next_idle_in={} busy={} nav={:?} plat={} plats={} air={} away={} quiet={} attn={} break={} focus={} activity={} roam={} stay={:.0}s energy={:.0}",
                    self.mode,
                    self.mt,
                    self.mlen,
                    self.next_idle as i64 - self.t as i64,
                    self.busy(),
                    self.nav.map(|n| (n.x, n.plat.id, n.why)),
                    self.plat,
                    self.plats.len(),
                    self.air.is_some(),
                    self.away,
                    self.quiet(),
                    self.attn_since.is_some(),
                    self.break_until.is_some(),
                    self.focus_until.is_some(),
                    self.st.activity,
                    self.st.roam,
                    (self.stay_until - now).max(0.0),
                    self.st.energy
                );
            }
            ("tell", _) => {
                let txt = format!("{b} {rest}");
                self.command(txt.trim(), now);
            }
            ("chat", _) => self.toggle_bar(now),
            ("petact", _) => {
                // a pet action from `poko mcp` (Claude Code using her tools)
                let rest = rest.trim();
                let act = match b {
                    "remind" => {
                        let (secs, what) = rest.split_once(' ').unwrap_or((rest, ""));
                        Some(crate::agent::PetAct::Remind { in_secs: secs.parse().unwrap_or(600.0), what: what.to_string() })
                    }
                    "remember" => Some(crate::agent::PetAct::Remember(rest.to_string())),
                    "forget" => Some(crate::agent::PetAct::Forget(rest.to_string())),
                    "notify" => Some(crate::agent::PetAct::Notify(rest.to_string())),
                    "animate" => Some(crate::agent::PetAct::Animate(rest.to_string())),
                    "watch" => serde_json::from_str(rest).ok().map(crate::agent::PetAct::Watch),
                    "unwatch" => Some(crate::agent::PetAct::Unwatch(rest.to_string())),
                    _ => None,
                };
                if let Some(a) = act {
                    self.on_agent(crate::agent::AgentEv::Pet(a), now);
                }
            }
            ("status", _) => {
                let txt = format!("{b} {rest}");
                self.on_agent(crate::agent::AgentEv::Status(txt.trim().to_string()), now);
            }
            ("ask", _) => {
                let txt = format!("{b} {rest}");
                self.ask(txt.trim(), now);
            }
            ("say", _) => {
                let txt = format!("{b} {rest}");
                self.say(&wrap(&txt, 18, 3), 5.0);
                self.set_mode(Mode::Meow, 2.0);
            }
            _ => {}
        }
        let _ = now;
    }

    pub fn on_job(&mut self, r: JobResult, now: f64) {
        match r {
            JobResult::Alchemy(Some(a)) => {
                let preview = wrap(&a.output, 22, 3);
                let head = if a.write_back { format!("{} ✓ COPIED", a.kind) } else { a.kind.to_string() };
                self.say(&format!("{head}\n{preview}"), 7.0);
                if let Some(c) = a.color {
                    art::set_custom(Some(c));
                    self.swatch_until = now + 20.0;
                }
                self.set_mode(Mode::Happy, 1.5);
                self.gain(1.0);
            }
            JobResult::Alchemy(None) => {
                self.say("I CAN'T TURN\nTHAT INTO GOLD", 3.0);
                self.set_mode(Mode::Full, 1.5);
            }
            JobResult::Prompt { text: Some(t), title } => {
                self.st.soul = if title.is_empty() { t } else { format!("{t}  [{}]", short(&title, 30)) };
                self.say("THOUGHT SAVED\nIN MY ORB ★", 3.0);
                self.emit(PK::Ring, CAT_CX as f32, (GROUND - 56) as f32);
            }
            JobResult::Prompt { text: None, .. } => {}
            JobResult::Tell(Some(t)) => self.command(&t, now),
            JobResult::Tell(None) => {}
            JobResult::Ocr(Ok(t)) => {
                self.say(&format!("COPIED {} CHARS\n{}", t.chars().count(), wrap(&t, 22, 2)), 6.0);
                self.set_mode(Mode::Chew, 2.0);
                self.gain(1.0);
            }
            JobResult::Ocr(Err(e)) | JobResult::Stash(Err(e)) => self.say(&e, 3.5),
            JobResult::Stash(Ok((n, _))) => {
                self.say(&format!("STASHED {n} FILE{}\nPATH COPIED ★", if n == 1 { "" } else { "S" }), 4.0);
                self.set_mode(Mode::Chew, 2.0);
                self.emit(PK::Ring, CAT_CX as f32 - 4.0, (GROUND - 24) as f32);
            }
        }
    }

    pub fn tile_done(&mut self, n: usize) {
        if n == 0 {
            self.say("NO WINDOWS I\nCAN MOVE (X11)", 3.0);
        } else {
            self.say(&format!("M R R P ~\nTILED {n} WINDOWS"), 3.0);
            for i in 0..3 {
                self.emit_v(PK::Ring, CAT_CX as f32, (GROUND - 20) as f32, 0.0, 0.0, 10 + i * 4);
            }
        }
    }

    pub fn noise_state(&mut self, on: bool) {
        self.noise_on = on;
    }

    /// Long-press on the belly = trap. Runs every tick.
    fn step_input(&mut self, now: f64) {
        if let (Some(t0), Some(d)) = (self.belly_press, &self.drag) {
            if !d.moved && now - t0 > 1.5 {
                self.belly_press = None;
                self.drag = None;
                self.say("HSSS!! NOT THE\nBELLY! *SWIPE*", 3.0);
                self.set_mode(Mode::Hiss, 2.0);
                self.sound(Snd::Hiss);
                for _ in 0..6 {
                    let vx = self.rng.range(-1.5, 1.5);
                    self.emit_v(PK::Glyph(b'a'), CAT_CX as f32, (GROUND - 18) as f32, vx, -0.8, 12);
                }
                if let Some((px, py)) = self.pointer {
                    self.fx.push(Fx::Warp(px - 150, py));
                }
            }
        }
    }

    fn hardware_fx(&mut self, _now: f64) {
        let cx = CAT_CX as f32;
        if matches!(self.temp, Some(t) if t > 85.0) && self.t % 6 == 0 {
            let x = cx + self.rng.range(-10.0, 10.0);
            self.emit_v(PK::Sweat, x, (GROUND - 40) as f32, 0.0, 0.6, 12);
        }
        if self.rogue.is_some() && self.t % 3 == 0 {
            let x = cx + self.rng.range(-14.0, 14.0);
            let y = (GROUND - 30) as f32 + self.rng.range(-12.0, 12.0);
            self.emit_v(PK::Glyph(b'B'), x, y, 0.0, 0.0, 2);
        }
        if self.rage_until > self.now && self.t % 2 == 0 {
            let x = cx + self.rng.range(-8.0, 8.0);
            self.emit_v(PK::Drop, x, (GROUND - 58) as f32, 0.0, 1.2, 10);
        }
        if art::coat() == 3 && (matches!(self.mode, Mode::Walk) || matches!(self.fun, Fun::Zoomies { .. } | Fun::Laser { .. })) && self.t % 2 == 0 {
            let g = if self.rng.chance(0.5) { b'0' } else { b'1' };
            let x = cx + self.rng.range(-14.0, 14.0);
            self.emit_v(PK::Glyph(g), x, (GROUND - 10) as f32, 0.0, -0.4, 10);
        }
    }

    // ------------------------------------------------------------ input

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn on_down(&mut self, btn: u8, lx: i32, ly: i32, rx: i32, ry: i32, on_cat: bool, now: f64) {
        if self.menu_shown {
            return;
        }
        // her toy belt and bubble buttons come first
        if btn == 1 {
            if let Some(i) = self.belt_hit(lx as f32, ly as f32) {
                self.belt_click(i, now);
                return;
            }
            let (bx, by, bw, bh) = self.bubble_rect.get();
            let d = self.scale.max(1);
            if bw > 0 && self.bubble_button().is_some() && lx * d >= bx && lx * d <= bx + bw && ly * d >= by && ly * d <= by + bh {
                self.bubble_click(now);
                return;
            }
        }
        // catching her gets your cursor back (and the break starts)
        if btn == 1 && on_cat && self.cursor_stolen() {
            self.end_fun();
            self.nav = None;
            self.say("OK OK! HERE ♥\nNOW STRETCH.", 3.5);
            self.set_mode(Mode::Happy, 2.0);
            if self.attn_since.is_some() {
                self.start_break(now);
            }
            return;
        }
        // clicking her while she waits for a ✔ means ✖
        if btn == 1 && on_cat && self.powers.confirm.is_some() {
            self.agent_confirm(false);
            return;
        }
        // mini-game clicks next
        if btn == 1 {
            if let Fun::Gremlin { x, hp, .. } = &mut self.fun {
                if (lx as f32 - (*x + 4.0)).abs() <= 7.0 && ly > GROUND - 14 {
                    *hp -= 1;
                    let gx = *x;
                    for i in 0..6 {
                        let k = i as f32 / 6.0;
                        let px = CAT_CX as f32 - 10.0 + (gx + 4.0 - CAT_CX as f32 + 10.0) * k;
                        self.emit_v(PK::Bolt, px, (GROUND - 18) as f32 + (i % 2) as f32 * 3.0, 0.0, 0.0, 4);
                    }
                    self.set_mode(Mode::Hiss, 0.6);
                    self.sound(Snd::Chirp);
                    return;
                }
            }
            if let Fun::Rift { corner, until, hits, .. } = &mut self.fun {
                if on_cat {
                    *hits += 1;
                    *until = self.now;
                    let _ = corner;
                    self.emit(PK::Star, CAT_CX as f32, (GROUND - 40) as f32);
                    self.sound(Snd::Mew);
                    return;
                }
            }
            if !self.st.soul.is_empty() {
                let (ox, oy) = soul_pos(self.t);
                if (lx - ox).abs() <= 5 && (ly - oy).abs() <= 5 {
                    let note = std::mem::take(&mut self.st.soul);
                    self.fx.push(Fx::Copy(note.clone()));
                    self.say(&wrap(&note, 22, 4), 9.0);
                    self.soul_pop = 10;
                    for _ in 0..10 {
                        let vx = self.rng.range(-1.0, 1.0);
                        let vy = self.rng.range(-1.0, 0.6);
                        self.emit_v(PK::Glyph(b'B'), ox as f32, oy as f32, vx, vy, 10);
                    }
                    self.sound(Snd::Chirp);
                    return;
                }
            }
            if let Fun::Fish { fish, score, .. } = &mut self.fun {
                if let Some(i) = fish.iter().position(|f| (lx as f32 - (f.0 + 3.0)).abs() <= 6.0 && (ly as f32 - (f.1 + 1.0)).abs() <= 5.0) {
                    let f = fish.remove(i);
                    *score += 1;
                    self.emit(PK::Star, f.0, f.1);
                    self.emit(PK::Sparkle, f.0 + 3.0, f.1);
                    self.sound(Snd::Mew);
                    return;
                }
            }
            if let Fun::Hide { stage: 1, .. } = self.fun {
                if on_cat {
                    self.end_fun();
                    self.say("YOU FOUND ME!\n★ ★ ★", 4.0);
                    self.confetti(16);
                    self.set_mode(Mode::Happy, 2.5);
                    self.sound(Snd::Chirp);
                    self.gain(6.0);
                    self.queue.push_back(("RACE YOU HOME!".into(), 2.0));
                    self.walk_home();
                    return;
                }
            }
            if let Fun::HighFive { .. } = self.fun {
                if on_cat {
                    self.end_fun();
                    self.say("YEAAAH!! ★\nHIGH FIVE!", 3.0);
                    for _ in 0..4 {
                        self.emit(PK::Star, CAT_CX as f32 + 6.0, self.head_top() + 14.0);
                    }
                    self.set_mode(Mode::Happy, 2.0);
                    self.sound(Snd::Chirp);
                    self.gain(3.0);
                    return;
                }
            }
            if let Fun::Brush { .. } = self.fun {
                self.brushing = true;
                return;
            }
        }
        match btn {
            3 => self.open_menu(now),
            2 => {
                if on_cat {
                    self.act(Act::HighFive, now)
                }
            }
            1 => {
                self.drag = Some(Drag { srx: rx, sry: ry, wx: self.win.0, wy: self.win.1, moved: false });
                self.drag_trail.clear();
                self.drag_trail.push_back((now, rx, ry));
                let sitting = matches!(self.mode, Mode::Idle | Mode::Purr | Mode::Meow) && self.stance == Body::Sit && !self.busy();
                // belly (lower chest) vs tail hitboxes for the front sit
                self.belly_press = if sitting && (lx - CAT_CX).abs() <= 6 && (GROUND - 20..=GROUND - 6).contains(&ly) { Some(now) } else { None };
                self.tail_grab = if sitting && lx > CAT_CX + 8 && ly > GROUND - 22 { Some(ry) } else { None };
            }
            _ => {}
        }
    }

    pub fn on_hotkey(&mut self, k: char, now: f64) {
        if k == ' ' {
            // the chat shortcut opens / closes the chat window
            self.close_menu();
            self.toggle_bar(now);
            return;
        }
        let a = match k {
            'l' => Act::Laser,
            'p' => Act::Alchemy,
            's' => Act::Ocr,
            'b' => Act::Soul,
            'n' => Act::Scroll,
            'f' => {
                if self.focus_until.is_some() {
                    Act::StopFocus
                } else {
                    Act::Focus
                }
            }
            'm' => Act::PurrNoise,
            't' => Act::Tile,
            ' ' => Act::TalkBar,
            'h' => Act::ComeHere,
            'r' => Act::RememberClip,
            'v' => {
                self.panel_tab = Some(panel::TAB_CLIP);
                Act::Panel
            }
            _ => return,
        };
        self.close_menu();
        self.act(a, now);
    }

    pub fn on_scroll(&mut self, on_cat: bool, now: f64) {
        if !on_cat || self.menu_shown {
            return;
        }
        if !matches!(self.mode, Mode::Purr) {
            self.say_one(&["CHIN SCRATCHES\n♥ ♥ ♥", "RIGHT THERE!\nPRRRR", "MMMM ♥"], 2.5);
            if now - self.last_purr > 4.0 {
                self.last_purr = now;
                self.sound(Snd::Purr);
            }
            self.st.pets_total += 1;
            self.gain(1.0);
        }
        self.st.joy = (self.st.joy + 0.5).min(100.0);
        self.set_mode(Mode::Purr, 2.0);
    }

    /// The pointer went out of (or came back into) her window.
    pub fn on_pointer_left(&mut self, left: bool) {
        self.pointer_left = left;
        let now = self.now;
        self.step_belt(now);
    }

    pub fn on_motion(&mut self, lx: i32, ly: i32, rx: i32, ry: i32, on_cat: bool) {
        self.pointer = Some((rx, ry));
        self.pointer_left = false;
        self.motion(lx, ly, rx, ry, on_cat);
        // hover feedback straight from the event, not on the next tick
        let now = self.now;
        self.step_belt(now);
    }

    /// The input clock: events between ticks see the real time.
    pub fn touch(&mut self, now: f64) {
        if now > self.now {
            self.now = now;
        }
    }

    /// A cheap fingerprint of what hover/click feedback looks like right now.
    /// When it changes after input, the frame is drawn immediately.
    pub fn ui_sig(&self) -> u64 {
        let opt = |o: Option<usize>| o.map(|h| h as u64 + 1).unwrap_or(0);
        let belt = self.belt.as_ref().map(|b| 1 + opt(b.hover)).unwrap_or(0);
        let menu = self.menu_shown as u64;
        belt | menu << 8 | (self.drag.is_some() as u64) << 16 | (self.mode as u64) << 20 | (self.bubble.is_some() as u64) << 28
    }

    fn motion(&mut self, lx: i32, ly: i32, rx: i32, ry: i32, on_cat: bool) {
        // a cursor whooshing past makes her jump
        let (px, py, pt) = self.last_ptr;
        let dist = ((rx - px).pow(2) + (ry - py).pow(2)) as f32;
        let dt = (self.t as f64 - pt as f64).max(1.0);
        self.last_ptr = (rx, ry, self.t);
        if dist.sqrt() / dt as f32 > 260.0 && on_cat && self.mode == Mode::Idle && !self.busy() && self.rng.chance(0.5) {
            self.say("!!", 1.0);
            self.set_mode(Mode::Startle, 1.2);
        }
        if self.brushing {
            if let Fun::Brush { until, strokes } = &mut self.fun {
                if on_cat {
                    *strokes += 1;
                    *until = self.now + 6.0;
                    let n = *strokes;
                    if n % 3 == 0 {
                        let x = lx as f32;
                        let vx = self.rng.range(-0.5, 0.5);
                        self.emit_v(PK::Tuft, x, ly as f32, vx, -0.3, 14);
                    }
                    if n % 25 == 0 {
                        self.st.joy = (self.st.joy + 5.0).min(100.0);
                        self.gain(2.0);
                        if self.rng.chance(0.5) {
                            self.say_one(&["PRRRR ♥", "SO FLUFFY!", "MORE! MORE!"], 2.0);
                        }
                        let now = self.now;
                        if now - self.last_purr > 4.0 {
                            self.last_purr = now;
                            self.sound(Snd::Purr);
                        }
                    }
                    if n == 140 {
                        self.say("OK ENOUGH!\nHSS! >:(", 2.5);
                        self.set_mode(Mode::Hiss, 2.0);
                        self.sound(Snd::Hiss);
                        self.brushing = false;
                        self.end_fun();
                    }
                }
            }
            return;
        }
        // head scratches: scrub the cursor back and forth over her head
        if self.drag.is_none() && on_cat && ly < GROUND - 26 && !self.busy() {
            let (lastx, dir, rev, t0) = self.scrub;
            // use screen coordinates: a moving window under a still cursor isn't a scrub
            let d = if (rx - lastx).abs() >= 2 { (rx - lastx).signum() } else { 0 };
            let now = self.now;
            let (rev, t0) = if now - t0 > 1.5 { (0, now) } else if d != 0 && d != dir && dir != 0 { (rev + 1, t0) } else { (rev, t0) };
            self.scrub = (rx, if d != 0 { d } else { dir }, rev, t0);
            if rev >= 5 {
                self.scrub = (rx, 0, 0, now);
                if self.mode != Mode::Purr {
                    self.say_one(&["HEAD SCRATCHES\n♥ ♥ ♥", "YESSS RIGHT\nTHERE", "PRRRRRR"], 2.5);
                }
                self.set_mode(Mode::Purr, 2.5);
                self.emit(PK::Heart, CAT_CX as f32, (GROUND - 46) as f32);
                self.st.joy = (self.st.joy + 2.0).min(100.0);
                self.gain(1.0);
                if now - self.last_purr > 4.0 {
                    self.last_purr = now;
                    self.sound(Snd::Purr);
                }
            }
        }
        if let (Some(sy), Some(d)) = (self.tail_grab, &self.drag) {
            if !d.moved && ry - sy > 24 {
                // tail tug: pull out the void scroll
                self.tail_grab = None;
                self.drag = None;
                self.belly_press = None;
                self.say("MROW! THE\nVOID SCROLL ★", 2.5);
                self.fx.push(Fx::OpenScroll);
                return;
            }
        }
        let mut start_dangle = false;
        if let Some(d) = &mut self.drag {
            let (dx, dy) = (rx - d.srx, ry - d.sry);
            if !d.moved && dx * dx + dy * dy > 25 && self.tail_grab.is_none() {
                d.moved = true;
                start_dangle = true;
                self.belly_press = None;
            }
            if d.moved {
                self.win = (d.wx + dx, d.wy + dy);
                self.fx.push(Fx::Move(self.win.0, self.win.1));
                self.drag_trail.push_back((self.now, rx, ry));
                while self.drag_trail.len() > 6 {
                    self.drag_trail.pop_front();
                }
            }
        }
        if start_dangle {
            self.walk_to = None;
            self.nav = None;
            self.air = None;
            self.pending_jump = None;
            self.belt = None;
            if self.busy() {
                self.end_fun();
            }
            self.set_mode(Mode::Dangle, 0.0);
            if self.rng.chance(0.6) {
                self.say_one(&["WHEEE!", "HEY! PUT ME\nDOWN!", "MROW?!", "I CAN FLY!"], 2.0);
            }
        }
    }

    pub fn on_up(&mut self, btn: u8, now: f64) {
        if btn != 1 {
            return;
        }
        self.brushing = false;
        self.belly_press = None;
        self.tail_grab = None;
        let Some(d) = self.drag.take() else { return };
        if d.moved {
            // let go: she lands on whatever is under her, or falls (and can be thrown!)
            let (vx, vy) = world::throw_velocity(&self.drag_trail, now);
            self.drag_trail.clear();
            self.stay_until = now + 120.0;
            let (fx, fy) = self.feet();
            let s = self.scale;
            let under = self.plats.iter().chain(std::iter::once(&self.floor())).find(|p| (fy - p.y).abs() <= 6 * s && fx >= p.x0 && fx <= p.x1).copied();
            let fast = vx.abs() + vy.abs() > 500.0;
            match under {
                Some(p) if !fast => {
                    self.plat = p.id;
                    self.set_feet(fx, p.y);
                    self.set_mode(Mode::Land, 0.8);
                    if p.id == 0 {
                        self.st.home = Some(self.win);
                    }
                }
                _ => {
                    self.fall(0.0);
                    if let Some(a) = &mut self.air {
                        let max = 1500.0 * s as f32 / 4.0;
                        a.vx = vx.clamp(-max, max) * 0.8;
                        a.vy = vy.clamp(-max, max) * 0.8;
                    }
                    if fast {
                        self.say_one(&["WHEEEEE!!", "AAAAA ♥", "I CAN FLY!!"], 1.5);
                        self.sound(Snd::Excited);
                    }
                }
            }
            return;
        }
        if now - self.last_click < 0.35 {
            self.last_click = 0.0;
            self.boop();
        } else {
            self.last_click = now;
            self.pet(now);
        }
    }

    fn boop(&mut self) {
        self.say_one(&["BOOP!", "BOOP! :3", "HEHE BOOP", "*SNEEZES*\nTHANKS"], 1.8);
        self.set_mode(Mode::Boop, 1.5);
        self.emit(PK::Sparkle, CAT_CX as f32, self.head_top() + 20.0);
        self.sound(Snd::Chirp);
    }

    fn pet(&mut self, now: f64) {
        if self.attn_since.is_some() {
            self.start_break(now);
            return;
        }
        self.pets.retain(|&t| now - t < 12.0);
        self.pets.push(now);
        self.st.pets_total += 1;
        match self.mode {
            Mode::Sleep => {
                self.say("MRRP?.. ZZ", 2.0);
                self.set_mode(Mode::Yawn, 2.5);
                return;
            }
            Mode::Hiss | Mode::Grumpy => {
                if self.rng.chance(0.5) {
                    self.say("HSS! NOT NOW", 2.0);
                    self.set_mode(Mode::Hiss, 2.0);
                    self.sound(Snd::Hiss);
                } else {
                    self.say("HMPH.", 1.5);
                    self.set_mode(Mode::Grumpy, 3.0);
                }
                return;
            }
            Mode::BellyUp => {
                if !self.is_dog() && self.rng.chance(0.55) {
                    self.say_one(&["GOTCHA! >:3\n*BITE BITE*", "IT WAS A TRAP!\nKICK KICK"], 2.5);
                    self.set_mode(Mode::Hiss, 1.6);
                    self.sound(Snd::Hiss);
                } else {
                    self.say("BELLY RUBS ♥\nRARE ACHIEVEMENT", 3.0);
                    self.set_mode(Mode::BellyUp, 4.0);
                    self.st.joy = (self.st.joy + 8.0).min(100.0);
                    self.gain(4.0);
                    self.emit(PK::Heart, CAT_CX as f32, (GROUND - 25) as f32);
                }
                return;
            }
            _ => {}
        }
        if self.pets.len() >= 8 || (self.st.joy < 20.0 && self.rng.chance(0.3)) {
            self.pets.clear();
            self.say("HSSS! TOO\nMUCH PETTING", 3.0);
            self.set_mode(Mode::Hiss, 2.4);
            self.sound(Snd::Hiss);
            self.st.joy = (self.st.joy - 4.0).max(0.0);
            return;
        }
        self.st.joy = (self.st.joy + 3.0).min(100.0);
        self.gain(1.0);
        if self.rng.chance(0.12) {
            self.say("*KNEADS YOU*\n♥", 2.0);
            self.set_mode(Mode::Knead, 3.0);
        } else {
            self.set_mode(Mode::Purr, 2.5);
            if self.rng.chance(0.4) {
                self.say_one(&["PURRR ♥", "PRRRR...", "MORE PLS ♥", "HEHE :3", "BEHIND THE\nEARS PLS"], 2.0);
            }
        }
        if now - self.last_purr > 4.0 {
            self.last_purr = now;
            self.sound(Snd::Purr);
        }
    }

    /// Right-click: build the menu tree and ask the platform to show it at the cursor.
    fn open_menu(&mut self, now: f64) {
        let items = self.menu_tree(now);
        let at = self.pointer.unwrap_or(self.feet());
        self.bubble = None;
        self.belt = None;
        self.fx.push(Fx::Menu(items, at.0, at.1));
    }

    /// The whole right-click menu. Leaf ids index into `menu_acts`.
    pub(crate) fn menu_tree(&mut self, now: f64) -> Vec<MenuItem> {
        let mut acts: Vec<Act> = Vec::new();
        let mut it = |label: &str, a: Act| -> MenuItem {
            acts.push(a);
            MenuItem::item(label, acts.len() - 1)
        };
        let key = |k: &str| if cfg!(target_os = "macos") { format!("⌃⌥{k}") } else { format!("Ctrl+Alt+{k}") };
        let mmss = |secs: f64| {
            let s = secs.max(0.0) as i64;
            format!("{}:{:02}", s / 60, s % 60)
        };
        let mut v: Vec<MenuItem> = Vec::new();
        if self.playing() {
            v.push(it("Stop playing", Act::StopGame));
            v.push(MenuItem::sep());
        }
        if let Some((pid, name, _)) = self.rogue.clone() {
            v.push(it(&format!("Pounce on {}", short(&name, 16)), Act::KillPid(pid)).hint(format!("pid {pid}")));
            v.push(it("Let it live", Act::IgnorePid(pid)));
            v.push(MenuItem::sep());
        }
        if self.attn_since.is_some() {
            v.push(it("Start my break", Act::Break));
            v.push(it("Snooze 10 min", Act::Snooze));
        } else if let Some(u) = self.break_until {
            v.push(it("End break", Act::EndBreak).hint(mmss(u - now)));
        } else if let Some(f) = self.focus_until {
            v.push(it("Stop focus", Act::StopFocus).hint(mmss(f - now)));
        } else {
            let m = ((self.next_break - now) / 60.0).ceil().max(0.0) as i64;
            v.push(it("Take a break now", Act::Break).hint(format!("in {m} min")));
        }
        v.push(MenuItem::sep());
        let chat_key = crate::keys::Shortcut::parse(&self.cfg.chat_key).map(|k| k.label()).unwrap_or_else(|| key("Space"));
        v.push(it("Ask Poko…", Act::TalkBar).hint(chat_key));
        let mut powers: Vec<MenuItem> = Vec::new();
        if self.agent_busy() {
            powers.push(it("Stop what you're doing", Act::AgentStop));
            powers.push(MenuItem::sep());
        }
        for (i, (label, _)) in powers::PRESETS.iter().enumerate() {
            powers.push(it(label, Act::Ask(i as u8)));
        }
        powers.push(MenuItem::sep());
        powers.push(it("Undo last file change", Act::AgentUndo));
        powers.push(it("New chat", Act::AgentReset));
        powers.push(MenuItem::sep());
        powers.push(MenuItem::disabled(format!("Brain: {}", self.brain_label())));
        powers.push(it("AI settings…", Act::Panel));
        v.push(MenuItem::sub("Powers", powers));
        v.push(it("Come here", Act::ComeHere).hint(key("H")));
        v.push(if self.follow { it("Stay here", Act::Stay) } else { it("Follow me", Act::Follow) });
        v.push(MenuItem::sep());
        let laser_on = matches!(self.fun, Fun::Laser { .. });
        v.push(MenuItem::sub(
            "Play",
            vec![
                it(if laser_on { "Put the laser away" } else { "Laser pointer" }, Act::Laser).hint(key("L")),
                it(if self.ball.is_some() { "Put the ball away" } else { "Ball" }, Act::Ball),
                it("Feather wand", Act::Feather),
                it("Catch the fish", Act::Fish),
                it("Hide & seek", Act::Hide),
                it("Yarn", Act::Yarn),
                it("Cardboard box", Act::Box),
                it("Catnip", Act::Catnip),
                it("Go explore", Act::Explore),
                it("Chase my cursor", Act::ChaseCursor),
                it("Steal my cursor", Act::Snatch),
            ],
        ));
        v.push(MenuItem::sub(
            "Care",
            vec![
                it("Feed kibble", Act::Feed),
                it("Tuna can", Act::Tuna),
                it(if self.is_dog() { "Dog milk" } else { "Cat milk" }, Act::Milk),
                it("Treat", Act::Treat),
                it("Fresh water", Act::Water),
                MenuItem::sep(),
                it("Brush fur", Act::Brush),
                it("Bath (eek)", Act::Bath),
                it("Belly rub", Act::Belly),
                it("High five", Act::HighFive),
                it("Slow blink ♥", Act::SlowBlink),
            ],
        ));
        let lv = self.level();
        let dec = self.local(now).1 == 12;
        let mut wear = vec![
            it("Auto (seasonal)", Act::WearAuto).checked(self.st.wear == "auto"),
            it("Nothing", Act::WearSet(Wear::None)).checked(self.st.wear == "none"),
            MenuItem::sep(),
        ];
        for w in Wear::ALL {
            let need = w.level(dec);
            if lv >= need {
                wear.push(it(&panel::titlecase(w.name()), Act::WearSet(w)).checked(self.st.wear == w.key()));
            } else {
                wear.push(MenuItem::disabled("???").hint(format!("level {need}")));
            }
        }
        let packs = self.pack_menu(&mut it);
        wear.insert(0, MenuItem::sub("Outfit packs", packs));
        wear.insert(1, MenuItem::sep());
        v.push(MenuItem::sub("Wear", wear));
        let focus = self.focus_until.is_some() || self.pomo;
        v.push(MenuItem::sub(
            "Wellness",
            vec![
                it(if focus { "Stop focus" } else { "Focus 25 min" }, if focus { Act::StopFocus } else { Act::Focus }).hint(key("F")),
                it("Breathe with me", Act::Breathe),
                it("Stretch with me", Act::Routine),
                it("Eye gym", Act::EyeGym),
                it("I drank water", Act::Drank).hint(format!("{} / 8", self.st.waters_today)),
                MenuItem::sep(),
                it("Today", Act::Today),
            ],
        ));
        v.push(MenuItem::sub(
            "Quick tools",
            vec![
                it("Clipboard magic", Act::Alchemy).hint(key("P")),
                it("Copy text from screen", Act::Ocr).hint(key("S")),
                it(if self.st.soul.is_empty() { "Save my train of thought" } else { "New thought orb" }, Act::Soul).hint(key("B")),
                it("Notes", Act::Scroll).hint(key("N")),
                MenuItem::sep(),
                it("Stash copied file", Act::StashFile),
                it("Tidy screenshots", Act::StashShots),
                it("Tidy windows", Act::Tile).hint(key("T")),
            ],
        ));
        v.push(MenuItem::sep());
        let lvl = self.st.activity;
        v.push(MenuItem::sub(
            "Activity",
            vec![
                it("Chill", Act::SetActivity(0)).checked(lvl == 0),
                it("Normal", Act::SetActivity(1)).checked(lvl == 1),
                it("Playful", Act::SetActivity(2)).checked(lvl == 2),
                it("Hyper", Act::SetActivity(3)).checked(lvl == 3),
                MenuItem::sep(),
                it("Roam the screen", Act::ToggleRoam).checked(self.st.roam),
            ],
        ));
        v.push(it(if self.is_dog() { "Turn into a cat" } else { "Turn into a dog" }, Act::Transform));
        v.push(if self.quiet() { it("Wake up", Act::Wake) } else { it("Quiet for an hour", Act::Quiet) });
        v.push(it("Hide for 30 min", Act::Hide30));
        if self.st.home.is_some() {
            v.push(it("Go back to the corner", Act::Home));
        }
        v.push(MenuItem::sep());
        v.push(it("Settings…", Act::Panel));
        v.push(it("Quit Poko", Act::Quit));
        self.menu_acts = acts;
        v
    }

    /// The right-click menu's header: her face, name and mood.
    pub fn menu_header(&self, s: f32) -> crate::menu::Header {
        use crate::pfp::Face;
        let face = match self.mode {
            Mode::Sleep | Mode::Doze => Face::Sleepy,
            Mode::Purr | Mode::SlowBlink | Mode::Knead => Face::Love,
            Mode::Sad | Mode::Grumpy => Face::Sad,
            _ if self.st.joy > 70.0 => Face::Happy,
            _ => Face::Neutral,
        };
        let pose = self.pose();
        let pfp = crate::pfp::poko(face, (36.0 * s) as usize, pose.wear, pose.pack);
        let feel = if matches!(self.mode, Mode::Sleep | Mode::Doze) {
            "napping"
        } else if self.st.hunger < 30.0 {
            "a bit hungry"
        } else if self.st.energy < 30.0 {
            "sleepy"
        } else if self.st.joy > 70.0 {
            "happy"
        } else {
            "okay"
        };
        let sub = format!("{feel} · {}", self.status_short(self.now).to_lowercase());
        crate::menu::Header { face: pfp.px, size: pfp.size, title: "Poko".into(), sub }
    }

    /// The platform menu reports which leaf was picked.
    pub fn menu_pick(&mut self, id: usize, now: f64) {
        self.menu_shown = false;
        if let Some(&a) = self.menu_acts.get(id) {
            self.act(a, now);
        }
    }

    /// Kept in sync by the platform menu (blocks the belt, bubbles, idle moves).
    pub fn set_menu_shown(&mut self, on: bool) {
        self.menu_shown = on;
    }

    /// Close an open menu (a hotkey or command arrived meanwhile).
    fn close_menu(&mut self) {
        if self.menu_shown {
            self.menu_shown = false;
            self.fx.push(Fx::MenuClose);
        }
    }

    fn act(&mut self, a: Act, now: f64) {
        // you asked for something: drop any planned sequence
        self.planner.queue.clear();
        // the laser / ball buttons toggle their game
        if a == Act::Laser {
            if let Fun::Laser { until, .. } = &mut self.fun {
                *until = now;
                return;
            }
        }
        if a == Act::Ball && self.ball.is_some() {
            if let Fun::Ball { until, .. } = &mut self.fun {
                *until = now;
            } else {
                self.ball = None;
            }
            return;
        }
        let leave_fun = !matches!(
            a,
            Act::Open(_) | Act::Stats | Act::Today | Act::Talk | Act::Locked(_) | Act::Sound | Act::Coat | Act::Snow
                | Act::AgentYes | Act::AgentNo | Act::ChatSend | Act::AiProvider(_) | Act::AiPasteKey | Act::AiClearKey
                | Act::AiStyle(_) | Act::AiEffort(_) | Act::AiScreenOk | Act::AiOpenFile
                | Act::EyeBreaks | Act::Posture | Act::WearAuto | Act::WearSet(_) | Act::Drank | Act::Alchemy | Act::Ocr
                | Act::StashFile | Act::StashShots | Act::Scroll | Act::Tile | Act::Soul | Act::PurrNoise | Act::IgnorePid(_)
                | Act::KillPid(_) | Act::ForceKill(_) | Act::Size | Act::Panel | Act::BreakEvery | Act::BreakLen
                | Act::ToggleSabotage | Act::ToggleNotify | Act::SetCoat(_) | Act::SetSize(_) | Act::SetEvery(_)
                | Act::SetLen(_) | Act::SetStyle(_) | Act::NextOutfit | Act::TalkBar | Act::SetActivity(_) | Act::ToggleRoam
                | Act::ToggleHelper | Act::ClipCopy(_) | Act::ClearClips | Act::NoteDel(_) | Act::RemindDel(_)
                | Act::RememberClip | Act::Volume(_) | Act::Treat | Act::Feed
        );
        if leave_fun && self.busy() {
            self.end_fun();
            if matches!(self.mode, Mode::Walk) {
                self.set_mode(Mode::Idle, 0.0);
            }
        }
        // anything fun during a break-nag starts the break
        if self.attn_since.is_some()
            && matches!(a, Act::Feed | Act::Treat | Act::Yarn | Act::Laser | Act::Feather | Act::Fish | Act::Hide | Act::Box
                | Act::Catnip | Act::Brush | Act::Breathe | Act::Routine | Act::EyeGym | Act::Water)
        {
            self.start_break(now);
        }
        let cx = CAT_CX as f32;
        match a {
            Act::Open(_) => self.open_menu(now),
            Act::Ask(i) => self.ask_preset(i as usize, now),
            Act::AgentStop => self.agent_stop(),
            Act::AgentUndo => self.agent_undo(),
            Act::AgentReset => self.agent_reset(),
            Act::AgentYes => self.agent_confirm(true),
            Act::AgentNo => self.agent_confirm(false),
            Act::ChatSend => {} // handled by the panel (it owns the draft)
            Act::AiProvider(i) => self.ai_set_provider(i as usize),
            Act::AiPasteKey => self.ai_paste_key(),
            Act::AiClearKey => self.ai_clear_key(),
            Act::AiStyle(i) => self.ai_style(i),
            Act::AiEffort(i) => self.ai_effort(i),
            Act::AiScreenOk => self.ai_screen_ok(),
            Act::AiTest => self.ai_test(now),
            Act::AiOpenFile => self.ai_open_file(),
            Act::StopGame => self.stop_games(now),
            Act::ChaseCursor => {
                if self.busy() {
                    self.end_fun();
                }
                self.fun = Fun::CursorChase { until: now + 40.0, caught: 0 };
                self.follow = false;
                self.say("YOUR CURSOR IS\nMY PREY. RUN.", 3.0);
                self.set_mode(Mode::Play, 1.5);
                self.sound(Snd::Excited);
            }
            Act::Snatch => self.snatch_cursor(now),
            Act::WearPack(i) => self.wear_pack(i),
            Act::SupporterPaste => self.supporter_paste(),
            Act::Support => {
                if !self.cfg.support_url.is_empty() {
                    crate::utils::open_path(std::path::Path::new(&self.cfg.support_url));
                }
            }
            Act::Break => self.start_break(now),
            Act::EndBreak => self.end_break(now, true),
            Act::Snooze => self.snooze(now),
            Act::Feed => {
                self.bowl_kind = 0;
                if self.st.hunger > 88.0 {
                    self.say("I'M FULL!\nMAYBE LATER", 3.0);
                    self.set_mode(Mode::Full, 2.0);
                    self.st.weight = (self.st.weight + 0.02).min(1.0);
                } else {
                    if self.st.hunger > 70.0 {
                        self.st.weight = (self.st.weight + 0.04).min(1.0);
                    }
                    self.st.hunger = (self.st.hunger + 35.0).min(100.0);
                    self.st.joy = (self.st.joy + 4.0).min(100.0);
                    self.bowl = 6;
                    self.walk_to = None;
                    self.set_mode(Mode::Eat, 5.0);
                    self.sound(Snd::Chirp);
                    self.gain(3.0);
                }
            }
            Act::Treat => {
                self.st.joy = (self.st.joy + 12.0).min(100.0);
                self.st.hunger = (self.st.hunger + 5.0).min(100.0);
                self.st.weight = (self.st.weight + 0.03).min(1.0);
                self.st.treats_total += 1;
                self.treat = self.secs(1.5);
                if self.st.weight > 0.7 && self.rng.chance(0.5) {
                    self.say("...AM I GETTING\nCHONKY? ♥", 3.0);
                } else {
                    self.say_one(&["FISHY! ♥", "A TREAT?! ♥", "I LOVE YOU ♥"], 3.0);
                }
                self.set_mode(Mode::Treat, 3.0);
                self.sound(Snd::Mew);
                self.gain(2.0);
            }
            Act::Water => {
                self.water = 6;
                self.say("FRESH WATER!\nSIP SIP ♥", 3.0);
                self.set_mode(Mode::Drink, 4.0);
                self.gain(1.0);
            }
            Act::Yarn => {
                if self.st.energy < 15.0 {
                    self.say("TOO SLEEPY..\nLATER?", 3.0);
                    self.set_mode(Mode::Yawn, 2.5);
                } else {
                    self.set_mode(Mode::Play, 9.0);
                    self.yarn = true;
                    self.sound(Snd::Chirp);
                }
            }
            Act::Laser => {
                self.say("RED DOT!!\n(MOVE YOUR MOUSE)", 3.0);
                self.fun = Fun::Laser { until: now + 30.0, caught: 0, last_move: now };
                self.nav = None;
                self.follow = false;
                self.sound(Snd::Excited);
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Ball => {
                self.follow = false;
                self.ball_spawn(false);
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::NextOutfit => {
                let lvl = self.level();
                let dec = self.local(now).1 == 12;
                let unlocked: Vec<Wear> = std::iter::once(Wear::None).chain(Wear::ALL.iter().copied().filter(|w| w.level(dec) <= lvl)).collect();
                let cur = Wear::from_key(&self.st.wear).unwrap_or(Wear::None);
                let i = unlocked.iter().position(|w| *w == cur).map(|i| (i + 1) % unlocked.len()).unwrap_or(1 % unlocked.len());
                let w = unlocked[i];
                self.st.wear = w.key().into();
                for _ in 0..6 {
                    let x = CAT_CX as f32 + self.rng.range(-10.0, 10.0);
                    self.emit(PK::Sparkle, x, self.head_top() + 4.0);
                }
                let left = Wear::ALL.len() + 1 - unlocked.len();
                let line = if w == Wear::None {
                    "AU NATUREL ★".to_string()
                } else if left > 0 && i + 1 == unlocked.len() {
                    format!("{}! ★\n({left} MORE TO UNLOCK)", w.name().to_uppercase())
                } else {
                    format!("{}! ★", w.name().to_uppercase())
                };
                self.say(&line, 2.5);
                self.set_mode(Mode::Hop, 1.5);
                self.sound(Snd::Pop);
            }
            Act::TalkBar => self.open_bar(now),
            Act::SetActivity(l) => {
                self.st.activity = l.min(3);
                self.next_idle = self.t + self.idle_gap();
                let line = ["CHILL MODE...\n*LOAFS*", "NORMAL POKO ★", "PLAYFUL! ★\nLET'S GO!", "HYPER MODE!!!\nZOOOOM"][l.min(3) as usize];
                self.say(line, 2.5);
                self.set_mode(if l >= 2 { Mode::Hop } else { Mode::SlowBlink }, 2.0);
            }
            Act::ToggleRoam => {
                self.st.roam = !self.st.roam;
                self.nav = None;
                self.say(if self.st.roam { "THE SCREEN IS\nMY WORLD ★" } else { "I'LL STAY PUT ♥" }, 2.5);
            }
            Act::ToggleHelper => {
                self.st.clip_helper = !self.st.clip_helper;
                self.say(if self.st.clip_helper { "I'LL WATCH WHAT\nYOU COPY ★" } else { "NO MORE\nCLIPBOARD TIPS" }, 2.5);
            }
            Act::ClipCopy(i) => self.clip_restore(i),
            Act::ClearClips => {
                self.clip_hist.clear();
                self.say("CLIPBOARD\nHISTORY CLEARED", 2.0);
            }
            Act::NoteDel(i) => {
                if i < self.st.notes.len() {
                    self.st.notes.remove(i);
                    self.st.save_memory();
                }
            }
            Act::RemindDel(i) => {
                if i < self.st.reminders.len() {
                    self.st.reminders.remove(i);
                    self.st.save_memory();
                }
            }
            Act::ComeHere => {
                self.follow = false;
                self.stay_until = 0.0;
                self.come_to_pointer();
            }
            Act::Follow => self.command("follow me", now),
            Act::Stay => self.command("stay", now),
            Act::Explore => {
                self.stay_until = 0.0;
                self.explore();
            }
            Act::RememberClip => self.remember_clip(now),
            Act::Volume(v) => {
                self.cfg.volume = v.min(100);
                self.fx.push(Fx::Volume(v));
                self.sound(Snd::Mew);
            }
            Act::Feather => {
                self.say("FEATHER!!\n(WAVE YOUR MOUSE\nOVER ME)", 4.0);
                self.fun = Fun::Feather { until: now + 25.0 };
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Fish => {
                self.say("CATCH THE FISH!\nCLICK THEM ★", 3.0);
                self.fun = Fun::Fish { until: now + 25.0, fish: Vec::new(), score: 0, next: self.t + 16 };
                self.stance = Body::Sit;
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Hide => {
                self.say("CLOSE YOUR EYES\n1.. 2.. 3..!", 3.0);
                self.fun = Fun::Hide { until: now + 90.0, stage: 0 };
                self.stance = Body::Sit;
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Box => {
                self.say("A BOX!!! ♥\nIF I FITS I SITS", 3.5);
                self.fun = Fun::Box { until: now + 120.0 };
                self.set_mode(Mode::Idle, 0.0);
                self.sound(Snd::Rustle);
                self.gain(3.0);
            }
            Act::Catnip => {
                self.say("CATNIP?!?!\n★ ★ ★", 2.0);
                self.fun = Fun::Zoomies { until: now + 7.0, dir: -1 };
                self.set_mode(Mode::Idle, 0.0);
                self.st.joy = (self.st.joy + 15.0).min(100.0);
                self.sound(Snd::Meow);
                self.gain(4.0);
            }
            Act::Belly => {
                self.say("*ROLLS OVER*\nRUB? ♥", 3.0);
                self.set_mode(Mode::BellyUp, 8.0);
            }
            Act::Brush => {
                self.say("BRUSH ME!\n(HOLD CLICK &\nRUB OVER ME)", 4.0);
                self.fun = Fun::Brush { until: now + 15.0, strokes: 0 };
                self.stance = Body::Loaf;
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Bath => {
                self.fun = Fun::Bath { start: now };
                self.set_mode(Mode::Idle, 0.0);
                self.sound(Snd::Splash);
            }
            Act::HighFive => {
                self.say("HIGH FIVE!\n(CLICK MY PAW)", 4.0);
                self.fun = Fun::HighFive { until: now + 4.5 };
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::SlowBlink => {
                self.set_mode(Mode::SlowBlink, 3.0);
            }
            Act::Focus => {
                self.pomos = 0;
                self.start_focus(now, false);
                self.gain(2.0);
            }
            Act::StopFocus => {
                self.fx.push(Fx::Dnd(false));
                self.pomo = false;
                self.focus_until = None;
                self.schedule_next(now);
                self.say("FOCUS OFF.\nI CAN MEOW\nAGAIN! ♥", 3.0);
                self.set_mode(Mode::Happy, 2.0);
            }
            Act::Breathe => {
                self.fun = Fun::Breathe { start: now };
                self.stance = Body::Loaf;
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Routine => {
                self.fun = Fun::Routine { step: 0, until: now + ROUTINE[0].1 };
                self.say(ROUTINE[0].0, ROUTINE[0].1 as f32);
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::EyeGym => {
                self.fun = Fun::EyeGym { until: now + 30.0, dir: -1 };
                self.say("FOLLOW ME WITH\nYOUR EYES ONLY", 5.0);
                self.set_mode(Mode::Idle, 0.0);
            }
            Act::Drank => {
                self.st.waters_today += 1;
                let n = self.st.waters_today;
                self.gain(3.0);
                if n == 8 {
                    self.say("8 GLASSES!! ★\nHYDRATION HERO", 4.0);
                    self.confetti(20);
                } else {
                    self.say(&format!("GOOD HUMAN! ♥\nWATER: {n}/8"), 3.0);
                }
                self.set_mode(Mode::Happy, 2.0);
            }
            Act::Today => {
                let focus = self.pomos;
                self.say(
                    &format!("TODAY: ★\n{} BREAKS, {} WATER\n{} FOCUS ROUNDS", self.st.breaks_today, self.st.waters_today, focus),
                    6.0,
                );
            }
            Act::Stats => {
                let s = &self.st;
                let mood = if s.joy > 70.0 && s.hunger > 50.0 {
                    "HAPPY ♥"
                } else if s.hunger < 30.0 {
                    "HUNGRY"
                } else if s.energy < 30.0 {
                    "SLEEPY"
                } else if s.joy < 30.0 {
                    "LONELY"
                } else {
                    "OKAY"
                };
                let lv = self.level();
                let days = ((now - s.first_seen) / 86400.0).floor() as i64 + 1;
                let chonk = match (s.weight * 4.0) as i32 {
                    0 => "FIT",
                    1 => "SOFT",
                    2 => "CHUBBY",
                    _ => "MEGA CHONK",
                };
                let txt = format!("MOOD: {mood}\nFOOD {:.0} JOY {:.0} NRG {:.0}", s.hunger, s.joy, s.energy);
                let p2 = format!("BOND LV{lv}: {}\nDAY {days} TOGETHER ♥", TITLES[(lv - 1) as usize]);
                let p3 = format!("{} PETS, {} BREAKS\nBODY: {chonk}", s.pets_total, s.total_breaks);
                self.say(&txt, 4.0);
                self.queue.clear();
                self.queue.push_back((p2, 4.0));
                self.queue.push_back((p3, 4.0));
                self.set_mode(Mode::Meow, 1.5);
            }
            Act::Talk => match self.rng.next() % 4 {
                0 => self.say_one(THOUGHTS, 4.5),
                1 => self.say_one(FACTS, 5.0),
                2 => self.joke(),
                _ => self.say_one(KIND, 4.0),
            },
            Act::WearAuto => {
                self.st.wear = "auto".into();
                self.say("DRESSING FOR\nTHE SEASON ★", 2.5);
            }
            Act::WearSet(w) => {
                self.st.wear = w.key().into();
                if w == Wear::None {
                    self.say("AU NATUREL", 2.0);
                } else {
                    self.say_one(&["HOW DO I LOOK?\n★", "FABULOUS! ♥", "SO STYLISH :3"], 2.5);
                    self.set_mode(Mode::Happy, 1.5);
                    self.emit(PK::Sparkle, cx, self.head_top() + 4.0);
                }
            }
            Act::Locked(n) => {
                self.say(&format!("BOND LV{n} NEEDED\nPLAY WITH ME! ♥"), 3.0);
            }
            Act::Sound => {
                self.st.sound = !self.st.sound;
                self.say(if self.st.sound { "MEOW! ♪" } else { "(SILENT MEOW)" }, 2.0);
                self.sound(Snd::Mew);
            }
            Act::Coat => {
                let cur = if self.st.coat.is_empty() { self.cfg.coat.to_lowercase() } else { self.st.coat.clone() };
                let next = match cur.as_str() {
                    "orange" | "ginger" => "black",
                    "black" => "arcane",
                    "arcane" => "grey",
                    _ => "orange",
                };
                self.st.coat = next.into();
                art::set_coat(next);
                self.say("NEW LOOK! ★", 2.0);
                self.set_mode(Mode::Happy, 1.5);
            }
            Act::Snow => {
                self.st.snow = !self.st.snow;
                self.say(if self.st.snow { "LET IT SNOW ★" } else { "NO MORE SNOW" }, 2.0);
            }
            Act::EyeBreaks => {
                let v = !self.eye_breaks_on();
                self.st.eye_breaks = Some(v);
                self.next_eye = now + 20.0 * 60.0;
                self.say(if v { "20-20-20 EYE\nBREAKS: ON" } else { "EYE BREAKS:\nOFF" }, 2.5);
            }
            Act::Posture => {
                let v = !self.posture_on();
                self.st.posture = Some(v);
                self.say(if v { "POSTURE NUDGES\nON ★" } else { "POSTURE NUDGES\nOFF" }, 2.5);
            }
            Act::Quiet => {
                self.dnd_until = now + 3600.0;
                self.attn_since = None;
                self.say("OK, SHHH...\nNAP TIME ZZ", 3.0);
                self.set_mode(Mode::Sleep, 0.0);
            }
            Act::Wake => {
                self.dnd_until = 0.0;
                self.schedule_next(now);
                self.say("I'M AWAKE!", 2.5);
                self.set_mode(Mode::Yawn, 2.5);
            }
            Act::Hide30 => {
                self.hidden_until = now + 1800.0;
                self.attn_since = None;
                self.fx.push(Fx::Show(false));
            }
            Act::Home => {
                self.st.home = None;
                self.walk_home();
            }
            Act::Tuna | Act::Milk => {
                self.bowl_kind = if a == Act::Tuna { 1 } else { 2 };
                self.st.hunger = (self.st.hunger + 30.0).min(100.0);
                self.st.joy = (self.st.joy + 8.0).min(100.0);
                if self.st.hunger > 80.0 {
                    self.st.weight = (self.st.weight + 0.03).min(1.0);
                }
                self.bowl = 6;
                self.say(if a == Act::Tuna { "TUNA!!!! ♥♥♥" } else { "MILK! *LAP LAP*" }, 3.0);
                self.set_mode(Mode::Eat, 5.0);
                self.sound(Snd::Meow);
                self.gain(3.0);
            }
            Act::Alchemy => {
                self.say("*CHEWS YOUR\nCLIPBOARD*", 1.5);
                self.set_mode(Mode::Chew, 1.0);
                // she already knows what you copied (no clipboard tool needed)
                match self.clip_hist.front().cloned() {
                    Some(c) => {
                        let r = crate::utils::transmute(&c, self.tz_offset).inspect(|a| {
                            if a.write_back {
                                self.last_set_clip = a.output.clone();
                                self.fx.push(Fx::Copy(a.output.clone()));
                            }
                        });
                        self.on_job(JobResult::Alchemy(r), now);
                    }
                    None => self.fx.push(Fx::Job(Job::Alchemy)),
                }
            }
            Act::Ocr => {
                self.say("DRAG A BOX\nAROUND TEXT ★", 3.0);
                self.fx.push(Fx::Job(Job::Ocr));
            }
            Act::StashFile => self.fx.push(Fx::Job(Job::StashCopied)),
            Act::StashShots => self.fx.push(Fx::Job(Job::StashScreens)),
            Act::Scroll => {
                self.say("THE VOID\nSCROLL OPENS", 2.0);
                self.fx.push(Fx::OpenScroll);
            }
            Act::Tile => {
                self.set_mode(Mode::Meow, 1.5);
                self.fx.push(Fx::Tile);
            }
            Act::Soul => self.fx.push(Fx::SoulPrompt),
            Act::PurrNoise if !crate::sound::SOUND_ENABLED => {
                self.say("SOUNDS ARE\nCOMING SOON ♥", 2.5);
            }
            Act::PurrNoise => {
                self.noise_on = !self.noise_on;
                self.noise_auto_off = 0.0;
                self.fx.push(Fx::Noise(self.noise_on));
                self.say(if self.noise_on { "PURR MODE ON\nRAIN + BROWN\nNOISE ♥" } else { "PURR MODE OFF" }, 3.0);
            }
            Act::KillPid(pid) | Act::ForceKill(pid) => {
                self.fx.push(Fx::Kill(pid, matches!(a, Act::ForceKill(_))));
                self.rogue = None;
                self.say("*POUNCE!*\nGOT IT ★", 3.0);
                self.set_mode(Mode::Play, 1.5);
            }
            Act::IgnorePid(pid) => {
                self.fx.push(Fx::Ignore(pid));
                self.rogue = None;
                self.say("OK, I'LL LET\nIT LIVE", 2.5);
            }
            Act::Sabotage => {
                self.attn_since = Some(now - 500.0);
                self.attn_stage = 2;
                self.sabotage_started = true;
                self.start_rift(now);
            }
            Act::Gremlin => self.start_gremlin(now),
            Act::Transform => {
                let dog = !self.is_dog();
                self.st.species = if dog { "dog".into() } else { "cat".into() };
                art::set_dog(dog);
                for i in 0..14 {
                    let a = i as f32 * 0.45;
                    self.emit_v(PK::Sparkle, CAT_CX as f32 + a.cos() * 4.0, (GROUND - 24) as f32 + a.sin() * 4.0, a.cos() * 1.4, a.sin() * 1.4, 10);
                }
                self.emit(PK::Ring, CAT_CX as f32, (GROUND - 24) as f32);
                self.say(if dog { "*POOF* ★\nWOOF WOOF!" } else { "*POOF* ★\nMEOW AGAIN!" }, 3.0);
                self.set_mode(Mode::Happy, 2.5);
                self.sound(Snd::Chirp);
            }
            Act::Panel => self.fx.push(Fx::Panel),
            Act::BreakEvery => {
                let (a, b) = match self.cfg.break_every_min as i32 {
                    0..=24 => (25.0, 35.0),
                    25..=29 => (30.0, 45.0),
                    30..=44 => (45.0, 60.0),
                    45..=59 => (60.0, 90.0),
                    _ => (20.0, 25.0),
                };
                self.cfg.break_every_min = a;
                self.cfg.break_every_max = b;
                self.st.brk = Some((a, b, self.cfg.break_length));
                self.schedule_next(now);
            }
            Act::BreakLen => {
                self.cfg.break_length = match self.cfg.break_length as i32 {
                    0..=2 => 5.0,
                    3..=5 => 10.0,
                    6..=10 => 15.0,
                    _ => 3.0,
                };
                self.st.brk = Some((self.cfg.break_every_min, self.cfg.break_every_max, self.cfg.break_length));
            }
            Act::ToggleSabotage => {
                self.cfg.sabotage = !self.cfg.sabotage;
                self.st.sabotage = Some(self.cfg.sabotage);
            }
            Act::ToggleNotify => {
                self.cfg.notifications = !self.cfg.notifications;
                self.st.notify = Some(self.cfg.notifications);
            }
            Act::Feed2 => self.act(Act::Feed, now),
            Act::SetSpecies(dog) => {
                if dog != self.is_dog() {
                    self.act(Act::Transform, now);
                }
            }
            Act::SetCoat(id) => {
                let name = match id {
                    0 => "grey",
                    2 => "black",
                    3 => "arcane",
                    _ => "ginger",
                };
                self.st.coat = name.into();
                art::set_coat(name);
                self.say("NEW LOOK! ★", 2.0);
                self.set_mode(Mode::Happy, 1.5);
            }
            Act::SetSize(n) => {
                if n != self.scale {
                    self.st.scale = n as u32;
                    self.scale = n;
                    self.st.home = None;
                    self.fx.push(Fx::Scale(n));
                    self.set_mode(Mode::Hop, 2.0);
                }
            }
            Act::SetEvery(i) => {
                let (a, b) = [(20.0, 25.0), (25.0, 35.0), (30.0, 45.0), (45.0, 60.0), (60.0, 90.0)][i.min(4) as usize];
                self.cfg.break_every_min = a;
                self.cfg.break_every_max = b;
                self.st.brk = Some((a, b, self.cfg.break_length));
                self.schedule_next(now);
            }
            Act::SetStyle(comic) => {
                self.st.style = if comic { "comic".into() } else { "soft".into() };
                art::set_style(&self.st.style);
                self.say("NEW LOOK! ★", 2.0);
                self.set_mode(Mode::Hop, 2.0);
            }
            Act::SetLen(i) => {
                self.cfg.break_length = [3.0, 5.0, 10.0, 15.0][i.min(3) as usize];
                self.st.brk = Some((self.cfg.break_every_min, self.cfg.break_every_max, self.cfg.break_length));
            }
            Act::Size => {
                let next = match self.scale {
                    0..=2 => 3,
                    3 => 4,
                    4 => 5,
                    _ => 2,
                };
                self.st.scale = next as u32;
                self.scale = next;
                self.st.home = None;
                self.fx.push(Fx::Scale(next));
                self.say(if next == 2 { "TINY POKO! :3" } else { "HOW'S THIS? ★" }, 2.0);
                self.set_mode(Mode::Happy, 1.5);
            }
            Act::Quit => {
                self.say("BYE BYE ♥\nTAKE CARE!", 2.0);
                self.set_mode(Mode::Happy, 2.0);
                self.sound(Snd::Mew);
                self.quit_at = Some(self.t + self.secs(1.2) as u64);
            }
        }
    }

    // ------------------------------------------------------------ rendering

    /// Where to look: follow the mouse pointer around the screen.
    fn tracking_eyes(&self) -> Option<Eyes> {
        let (px, py) = self.pointer?;
        let cx = self.win.0 + CAT_CX * self.scale;
        let cy = self.win.1 + (GROUND - 30) * self.scale;
        let (dx, dy) = (px - cx, py - cy);
        if dy < -140 && dx.abs() < 260 {
            Some(Eyes::Up)
        } else if dx < -140 {
            Some(Eyes::LookL)
        } else if dx > 140 {
            Some(Eyes::LookR)
        } else {
            None
        }
    }

    fn pose(&self) -> Pose {
        let t = self.t;
        let mt = self.mt;
        let tf = t as f32 + self.frac;
        let mut p = Pose {
            tail_phase: tf * 0.16,
            facing: 1,
            breathe: if (t / 10) % 2 == 0 { 0.0 } else { 0.5 },
            ..Pose::default()
        };
        let blink = t >= self.blink_at && t < self.blink_at + 2;
        let twitch = t >= self.twitch_at && t < self.twitch_at + 2;
        let mid = mt > 3 && mt + 4 < self.mlen;
        let reaction = !matches!(self.mode, Mode::Idle | Mode::Walk);

        if !reaction && self.busy() {
            self.fun_pose(&mut p, blink);
        } else {
            match self.mode {
                Mode::Idle | Mode::Look => {
                    p.body = self.stance;
                    if self.attn_since.is_some() {
                        p.body = Body::Sit;
                        p.eyes = Eyes::Plead;
                        p.tail_phase = tf * 0.45;
                    } else if self.st.joy < 25.0 {
                        p.ears = Ears::Flat;
                        p.eyes = Eyes::Half;
                        p.mouth = Mouth::Flat;
                    } else if p.body == Body::Loaf && (t / 40) % 3 != 0 {
                        p.eyes = Eyes::Sleep;
                    } else if let Some(e) = self.tracking_eyes() {
                        p.eyes = e;
                    }
                    if self.break_until.is_some() {
                        p.eyes = Eyes::Happy;
                        p.blush = true;
                        p.mouth = Mouth::Smile;
                    }
                    if self.mode == Mode::Look {
                        p.eyes = if mt < self.mlen / 2 { Eyes::LookL } else { Eyes::LookR };
                    }
                    if blink && matches!(p.eyes, Eyes::Open | Eyes::Plead | Eyes::LookL | Eyes::LookR | Eyes::Up) {
                        p.eyes = Eyes::Blink;
                    }
                    if twitch && p.ears == Ears::Up {
                        p.ears = Ears::Twitch;
                    }
                    if p.body == Body::SideSit {
                        p.facing = -1;
                    }
                }
                Mode::Sleep => {
                    p.body = Body::Curl;
                    p.eyes = Eyes::Sleep;
                    p.tail_phase = tf * 0.04;
                    p.tail_amp = 0.6;
                    p.breathe = ((t / 12) % 2) as f32 * 0.7;
                }
                Mode::Walk => {
                    p.body = Body::Stand;
                    let fast = self.walk_speed > 1;
                    let ph = tf * if fast { 1.8 } else { 0.9 };
                    p.walk = Some(ph);
                    p.facing = if self.walk_to.map(|x| x < self.win.0).unwrap_or(true) { -1 } else { 1 };
                    // tail sway and body bob ride the stride, so one walk cycle is a
                    // small, repeating set of frames (cheap: they stay cached)
                    p.tail_phase = ph;
                    p.dy = if ph.rem_euclid(std::f32::consts::PI) < std::f32::consts::FRAC_PI_2 { 0 } else { -1 };
                    if fast {
                        p.eyes = Eyes::Wide;
                    }
                }
                Mode::Stretch => {
                    p.body = Body::Stretch;
                    p.facing = -1;
                    p.eyes = Eyes::Blink;
                    p.mouth = if mid { Mouth::Yawn } else { Mouth::Small };
                    p.ears = if mid { Ears::Flat } else { Ears::Up };
                    p.tail_phase = tf * 0.3;
                }
                Mode::Groom => {
                    p.paws = Paws::Lick;
                    p.eyes = Eyes::Blink;
                    p.mouth = if (mt / 3) % 2 == 0 { Mouth::Lick } else { Mouth::Small };
                    p.head_dy = 1.0;
                }
                Mode::Yawn => {
                    p.body = if self.stance == Body::Loaf { Body::Loaf } else { Body::Sit };
                    p.eyes = Eyes::Blink;
                    p.mouth = if mid { Mouth::Yawn } else { Mouth::Small };
                    p.ears = if mid { Ears::Flat } else { Ears::Up };
                }
                Mode::Meow => {
                    p.mouth = if (mt / 3) % 2 == 0 { Mouth::Open } else { Mouth::Small };
                    p.paws = match (mt / 3) % 4 {
                        1 => Paws::RightUp,
                        3 => Paws::LeftUp,
                        _ => Paws::Down,
                    };
                    if self.st.hunger < 30.0 {
                        p.eyes = Eyes::Plead;
                    }
                }
                Mode::Eat | Mode::Drink => {
                    p.body = Body::Stand;
                    p.facing = -1;
                    p.head_dx = 5.0;
                    p.head_dy = 12.0;
                    p.eyes = Eyes::Blink;
                    p.mouth = if (mt / 2) % 2 == 0 { Mouth::Chomp } else { Mouth::Open };
                    if self.mode == Mode::Drink {
                        p.mouth = if (mt / 2) % 2 == 0 { Mouth::Lick } else { Mouth::Small };
                    }
                    p.tail_phase = tf * 0.3;
                }
                Mode::Play => {
                    let cyc = mt % 24;
                    p.facing = -1;
                    p.eyes = Eyes::Wide;
                    p.tail_phase = tf * 0.9;
                    p.tail_amp = 2.0;
                    if (16..21).contains(&cyc) {
                        p.body = Body::Pounce;
                        p.dy = if cyc < 19 { -4 } else { -1 };
                        p.mouth = Mouth::Open;
                    } else {
                        p.body = Body::Crouch;
                        p.wiggle = if cyc > 8 && mt % 2 == 0 { 1.0 } else { 0.0 };
                    }
                }
                Mode::Happy => {
                    p.body = if self.stance == Body::Loaf { Body::Loaf } else { Body::Sit };
                    p.eyes = Eyes::Happy;
                    p.blush = true;
                    p.mouth = Mouth::Smile;
                    p.dy = if mt < 8 && (mt / 2) % 2 == 0 { -2 } else { 0 };
                    p.tail_phase = tf * 0.6;
                }
                Mode::Purr => {
                    p.body = if self.stance == Body::Sit { Body::Sit } else { Body::Loaf };
                    p.eyes = Eyes::Sleep;
                    p.blush = true;
                    p.head_dx = if (mt / 4) % 2 == 0 { 0.0 } else { 1.0 };
                    p.head_dy = ((mt / 4) % 2) as f32;
                }
                Mode::Knead => {
                    p.body = Body::Knead;
                    p.bob = ((mt / 3) % 2) as f32;
                    p.eyes = Eyes::Sleep;
                    p.blush = true;
                }
                Mode::BellyUp => {
                    p.body = Body::BellyUp;
                    p.facing = -1;
                    p.bob = ((mt / 4) % 2) as f32;
                    p.eyes = if blink { Eyes::Blink } else { Eyes::Happy };
                    p.mouth = Mouth::Smile;
                    p.blush = true;
                    p.tail_phase = tf * 0.4;
                }
                Mode::Hiss => {
                    p.body = Body::Arch;
                    p.facing = -1;
                    p.ears = Ears::Flat;
                    p.eyes = Eyes::Angry;
                    p.mouth = Mouth::Hiss;
                    p.blush = true;
                    p.tail_phase = tf * 0.9;
                    p.tail_amp = 0.8;
                    p.head_dx = if mt % 2 == 0 { 0.5 } else { -0.5 };
                }
                Mode::Grumpy => {
                    p.ears = Ears::Flat;
                    p.eyes = if blink { Eyes::Blink } else { Eyes::Half };
                    p.mouth = Mouth::Flat;
                    p.tail_phase = tf * 0.8;
                    p.tail_amp = 3.0;
                }
                Mode::Attention => {
                    let up = (mt / 2) % 2 == 0;
                    p.dy = if up { -3 } else { 0 };
                    p.paws = if up { Paws::BothUp } else { Paws::Down };
                    p.eyes = Eyes::Plead;
                    p.mouth = if up { Mouth::Open } else { Mouth::Small };
                    p.tail_phase = tf * 0.7;
                }
                Mode::Scratch => {
                    p.body = Body::StandUp;
                    p.bob = (mt % 2) as f32;
                    p.eyes = Eyes::Plead;
                    p.mouth = if (mt / 3) % 2 == 0 { Mouth::Open } else { Mouth::Small };
                    p.tail_phase = tf * 0.7;
                }
                Mode::Posture => {
                    p.body = Body::StandUp;
                    p.eyes = Eyes::Open;
                    p.mouth = Mouth::Smile;
                }
                Mode::Dangle => {
                    p.body = Body::Dangle;
                    p.dy = -8;
                    p.eyes = Eyes::Wide;
                    p.mouth = Mouth::O;
                    p.tail_phase = tf * 0.4;
                    p.tail_amp = 2.0;
                }
                Mode::Land => {
                    p.eyes = Eyes::Blink;
                    p.ears = Ears::Flat;
                    p.dy = if mt < 2 { 1 } else { 0 };
                }
                Mode::Boop => {
                    p.eyes = Eyes::Squeeze;
                    p.blush = true;
                    p.head_dy = 1.0;
                }
                Mode::Treat => {
                    p.eyes = Eyes::Heart;
                    p.blush = true;
                    p.mouth = if (mt / 2) % 2 == 0 { Mouth::Chomp } else { Mouth::Open };
                }
                Mode::Full => {
                    p.eyes = Eyes::Half;
                    p.mouth = Mouth::Small;
                }
                Mode::Spin => {
                    p.body = Body::Stand;
                    p.walk = Some(tf * 2.0);
                    p.facing = if (mt / 3) % 2 == 0 { 1 } else { -1 };
                    p.eyes = Eyes::Wide;
                    p.tail_phase = tf * 1.2;
                }
                Mode::Sneeze => {
                    if mt < 5 {
                        p.eyes = Eyes::Squeeze;
                        p.mouth = Mouth::O;
                        p.head_dy = -1.0;
                    } else {
                        p.eyes = Eyes::Blink;
                        p.mouth = Mouth::Open;
                        p.head_dy = 2.0;
                        p.dy = if mt < 8 { -1 } else { 0 };
                    }
                }
                Mode::Hiccup => {
                    let hic = mt % 8 < 2;
                    p.dy = if hic { -3 } else { 0 };
                    p.eyes = if hic { Eyes::Wide } else { Eyes::Open };
                    p.mouth = if hic { Mouth::O } else { Mouth::Small };
                }
                Mode::Shake => {
                    p.head_dx = if mt % 2 == 0 { 2.0 } else { -2.0 };
                    p.eyes = Eyes::Squeeze;
                    p.ears = Ears::Flat;
                    p.tail_phase = tf * 2.0;
                    p.tail_amp = 3.0;
                }
                Mode::Peek => {
                    p.dy = 24;
                    p.eyes = if blink { Eyes::Blink } else { Eyes::Plead };
                }
                Mode::Protest => {
                    p.body = Body::SideSit;
                    p.facing = 1;
                    p.ears = Ears::Flat;
                    p.eyes = Eyes::Half;
                    p.mouth = Mouth::Flat;
                    p.tail_phase = tf * 0.9;
                    p.tail_amp = 3.0;
                }
                Mode::Backflip => {
                    // crouch, leap, tuck into a ball mid-air, land
                    let f = mt % 20;
                    match f {
                        0..=2 => p.body = Body::Crouch,
                        3..=5 => {
                            p.body = Body::Pounce;
                            p.dy = -8;
                        }
                        6..=11 => {
                            p.body = Body::Curl;
                            p.dy = -16 + ((f as i32 - 8).abs() * 2);
                            p.eyes = Eyes::Squeeze;
                            p.facing = if f % 2 == 0 { 1 } else { -1 };
                        }
                        _ => {
                            p.eyes = Eyes::Happy;
                            p.mouth = Mouth::Smile;
                            p.blush = true;
                        }
                    }
                }
                Mode::Chew => {
                    p.eyes = Eyes::Happy;
                    p.mouth = if mt % 2 == 0 { Mouth::Chomp } else { Mouth::Open };
                    p.head_dy = (mt % 2) as f32;
                }
                Mode::Curious => {
                    p.tilt = 0.32 * ((mt as f32 * 0.15).min(1.0));
                    p.eyes = if mt > 10 { Eyes::Wide } else { Eyes::Open };
                    p.ears = if mt % 10 < 3 { Ears::Twitch } else { Ears::Up };
                    p.mouth = Mouth::O;
                    if mt == 4 {
                        // a little question mark pops up
                    }
                }
                Mode::Hop => {
                    // anticipation squash, leap, stretch, land squash
                    let f = mt % 8;
                    let (dy, sq) = match f {
                        0 => (0, 0.86),
                        1 => (-4, 1.12),
                        2 => (-7, 1.08),
                        3 => (-8, 1.02),
                        4 => (-6, 1.04),
                        5 => (-2, 1.1),
                        6 => (0, 0.84),
                        _ => (0, 0.95),
                    };
                    p.dy = dy;
                    p.squash = sq;
                    p.eyes = Eyes::Happy;
                    p.mouth = Mouth::Smile;
                    p.paws = if (1..6).contains(&f) { Paws::BothUp } else { Paws::Down };
                    p.tail_phase = tf * 0.9;
                }
                Mode::HeadShake => {
                    p.tilt = (tf * 2.2).sin() * 0.28;
                    p.eyes = Eyes::Squeeze;
                    p.ears = if mt % 2 == 0 { Ears::Flat } else { Ears::Up };
                }
                Mode::Doze => {
                    // nods off... then snaps awake
                    let late = mt + 6 >= self.mlen;
                    p.eyes = if late { Eyes::Wide } else if mt > 12 { Eyes::Sleep } else { Eyes::Half };
                    p.head_dy = if late { -1.0 } else { (mt as f32 / 10.0).min(3.0) };
                    p.tilt = if late { 0.0 } else { (mt as f32 * 0.01).min(0.18) };
                    if late && mt + 6 == self.mlen {
                        // startled awake
                    }
                }
                Mode::Dance => {
                    p.tilt = (tf * 0.9).sin() * 0.22;
                    p.dy = if (t / 2) % 2 == 0 { -2 } else { 0 };
                    p.squash = if (t / 2) % 2 == 0 { 1.06 } else { 0.95 };
                    p.paws = if (t / 4) % 2 == 0 { Paws::LeftUp } else { Paws::RightUp };
                    p.eyes = Eyes::Happy;
                    p.mouth = Mouth::Smile;
                    p.blush = true;
                    p.tail_phase = tf * 1.2;
                    p.tail_amp = 3.0;
                }
                Mode::Sniff => {
                    p.body = Body::Stand;
                    p.facing = -1;
                    p.head_dx = 3.0;
                    p.head_dy = 7.0 + ((t / 2) % 2) as f32;
                    p.eyes = Eyes::Half;
                    p.mouth = Mouth::Small;
                    p.walk = if mt % 16 < 8 { Some(tf * 0.6) } else { None };
                    p.tail_phase = tf * 0.5;
                }
                Mode::Peekaboo => {
                    let hide = mt < 12;
                    p.paws = if hide { Paws::Face } else { Paws::Down };
                    p.eyes = if hide { Eyes::Blink } else { Eyes::Happy };
                    p.mouth = if hide { Mouth::Small } else { Mouth::Smile };
                    p.head_dy = if hide { 1.0 } else { 0.0 };
                    p.squash = if mt == 12 || mt == 13 { 1.08 } else { 1.0 };
                    p.blush = !hide;
                }
                Mode::Shy => {
                    p.tilt = -0.25;
                    p.eyes = Eyes::LookL;
                    p.blush = true;
                    p.head_dy = 1.0;
                    p.ears = Ears::Flat;
                    p.paws = if (t / 6) % 2 == 0 { Paws::RightUp } else { Paws::Down };
                }
                Mode::Sad => {
                    p.eyes = Eyes::Plead;
                    p.mouth = Mouth::Flat;
                    p.ears = Ears::Flat;
                    p.head_dy = 1.5;
                    p.tilt = 0.08;
                    p.tail_amp = 0.4;
                }
                Mode::Startle => {
                    p.dy = if mt < 3 { -6 } else { 0 };
                    p.squash = if mt < 3 { 1.15 } else if mt < 5 { 0.88 } else { 1.0 };
                    p.eyes = Eyes::Wide;
                    p.mouth = Mouth::O;
                    p.ears = Ears::Flat;
                    p.tail_amp = 3.0;
                }
                Mode::Wave => {
                    p.paws = Paws::RightUp;
                    p.bob = ((t / 2) % 2) as f32;
                    p.tilt = 0.12;
                    p.eyes = Eyes::Happy;
                    p.mouth = Mouth::Smile;
                }
                Mode::SlowBlink => {
                    p.eyes = if mt > 3 && mt + 5 < self.mlen { Eyes::Sleep } else { Eyes::Open };
                    p.blush = mt > 6;
                }
            }
        }
        if self.rogue.is_some() && p.ears == Ears::Up {
            p.ears = Ears::Twitch; // radar ears
        }
        if self.ghost() {
            p.dy -= 4 + ((t / 6) % 2) as i32;
        }
        // flying through the air / winding up for a jump
        if let Some(a) = &self.air {
            p.body = Body::Pounce;
            p.walk = None;
            p.paws = Paws::Down;
            p.dy = 0;
            p.facing = if a.vx < -1.0 { -1 } else if a.vx > 1.0 { 1 } else { p.facing };
            let falling = a.vy > 0.0;
            p.eyes = if falling && a.vy > 900.0 { Eyes::Wide } else { Eyes::Open };
            p.mouth = if falling { Mouth::Open } else { Mouth::Smile };
            p.ears = if falling { Ears::Flat } else { Ears::Up };
            p.tail_phase = tf * 0.9;
            p.squash = if falling { 1.12 } else { 1.18 };
        } else if let Some((_, tx, _)) = self.pending_jump {
            p.body = Body::Crouch;
            p.walk = None;
            p.facing = if tx < self.feet().0 { -1 } else { 1 };
            p.wiggle = if t % 2 == 0 { 1.0 } else { 0.0 };
            p.eyes = Eyes::Wide;
            p.squash = 0.88;
        } else if self.mode == Mode::Walk && (self.nav.is_some() || self.busy()) {
            // driven by navigation or a chase: always walking/running
            p.body = Body::Stand;
            p.paws = Paws::Down;
            let fast = self.walk_speed > 3;
            let ph = tf * if fast { 2.2 } else if self.walk_speed > 1 { 1.3 } else { 0.9 };
            p.walk = Some(ph);
            p.facing = if self.walk_to.map(|x| x < self.win.0).unwrap_or(p.facing < 0) { -1 } else { 1 };
            p.tail_phase = ph;
            p.dy = if ph.rem_euclid(std::f32::consts::PI) < std::f32::consts::FRAC_PI_2 { 0 } else { -1 };
            if fast {
                p.eyes = Eyes::Wide;
                p.ears = Ears::Flat;
            }
        }
        if matches!(self.temp, Some(t) if t > 85.0) && p.body == Body::Sit && p.paws == Paws::Down {
            p.paws = if (t / 3) % 2 == 0 { Paws::RightUp } else { Paws::Down }; // fanning
            p.mouth = Mouth::Open;
        }
        // always alive: gentle breathing, bigger bounces when happy/attention
        if (p.squash - 1.0).abs() < 0.001 && p.body != Body::Dangle {
            p.squash = 1.0 + (tf * 0.35).sin() * 0.012;
            if matches!(self.mode, Mode::Happy | Mode::Attention) && p.dy < 0 {
                p.squash = 1.08;
            } else if matches!(self.mode, Mode::Land) && self.mt < 3 {
                p.squash = 0.85;
            }
        }
        p.chonk = self.st.weight;
        p.wear = self.wear_now();
        p.pack = self.pack_now();
        p.dog = self.is_dog();
        if p.dog {
            if p.body == Body::Arch {
                // dogs don't arch: a low play-bow growl instead
                p.body = Body::Crouch;
                p.wiggle = 0.0;
            }
            if matches!(self.mode, Mode::Idle | Mode::Happy | Mode::Purr) {
                p.tail_phase = tf * 1.1; // wag wag
                p.tail_amp = 2.5;
            }
        }
        p
    }

    fn fun_pose(&self, p: &mut Pose, blink: bool) {
        let t = self.t;
        let tf = t as f32 + self.frac;
        let cx = CAT_CX as f32;
        match &self.fun {
            Fun::None => {}
            Fun::Laser { .. } | Fun::Zoomies { .. } | Fun::Ball { .. } | Fun::CursorChase { .. } | Fun::Snatch { .. } => {
                let running = matches!(self.fun, Fun::Zoomies { .. } | Fun::Snatch { stage: 1, .. });
                if running {
                    p.body = Body::Stand;
                    p.walk = Some(tf * 2.2);
                    p.eyes = Eyes::Wide;
                    p.tail_phase = tf * 0.9;
                    p.facing = match self.fun {
                        Fun::Zoomies { dir, .. } => dir,
                        Fun::Snatch { dir, .. } => dir,
                        _ => 1,
                    };
                    p.dy = if (t / 2) % 2 == 0 { 0 } else { -2 };
                } else {
                    let cyc = t % 16;
                    // face the dot / ball
                    let target = match self.fun {
                        Fun::Ball { .. } => self.ball.map(|b| b.x as i32),
                        _ => self.laser.map(|l| l.0 as i32).or(self.pointer.map(|p| p.0)),
                    };
                    p.facing = match target {
                        Some(x) if x > self.feet().0 => 1,
                        _ => -1,
                    };
                    p.eyes = Eyes::Wide;
                    if (10..14).contains(&cyc) {
                        p.body = Body::Pounce;
                        p.dy = -4;
                        p.mouth = Mouth::Open;
                    } else {
                        p.body = Body::Crouch;
                        p.wiggle = if t % 2 == 0 { 1.0 } else { 0.0 };
                    }
                }
            }
            Fun::Feather { .. } => {
                let (fx, fy) = self.feather;
                let d = fx - cx;
                p.tail_phase = tf * 0.8;
                p.mouth = Mouth::Open;
                if d.abs() < 14.0 && fy < (GROUND - 40) as f32 {
                    p.body = Body::StandUp;
                    p.bob = ((t / 2) % 2) as f32;
                    p.eyes = Eyes::Up;
                } else {
                    p.body = Body::Sit;
                    p.eyes = if fy < (GROUND - 45) as f32 { Eyes::Up } else if d < 0.0 { Eyes::LookL } else { Eyes::LookR };
                    if d.abs() < 32.0 && (t / 2) % 2 == 0 {
                        p.paws = if d < 0.0 { Paws::LeftUp } else { Paws::RightUp };
                    }
                    p.mouth = if (t / 3) % 2 == 0 { Mouth::Open } else { Mouth::Small };
                }
            }
            Fun::Fish { fish, .. } => {
                p.body = Body::Sit;
                let near = fish.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                p.eyes = match near {
                    Some(f) if f.0 + 3.0 < cx - 12.0 => Eyes::LookL,
                    Some(f) if f.0 + 3.0 > cx + 12.0 => Eyes::LookR,
                    Some(_) => Eyes::Up,
                    None => Eyes::Wide,
                };
                p.mouth = Mouth::Open;
                p.tail_phase = tf * 0.7;
            }
            Fun::Hide { stage, .. } => {
                p.body = Body::Sit;
                if *stage == 0 {
                    p.eyes = Eyes::Happy;
                    p.paws = Paws::BothUp;
                    p.mouth = Mouth::Smile;
                } else {
                    p.dy = 24;
                    p.eyes = self.tracking_eyes().unwrap_or(Eyes::Open);
                    if blink {
                        p.eyes = Eyes::Blink;
                    }
                }
            }
            Fun::Breathe { start } => {
                let c = (self.now - start) % 16.0;
                let v = match (c / 4.0) as i32 {
                    0 => c / 4.0,
                    1 => 1.0,
                    2 => 1.0 - (c - 8.0) / 4.0,
                    _ => 0.0,
                } as f32;
                p.body = Body::Loaf;
                p.breathe = v * 2.2;
                p.eyes = Eyes::Sleep;
                p.blush = true;
            }
            Fun::Routine { step, .. } => {
                p.eyes = Eyes::Happy;
                p.mouth = Mouth::Smile;
                match step {
                    1 => {
                        p.head_dx = ((tf * 0.25).sin() * 2.0).round();
                        p.head_dy = ((tf * 0.25).cos() * 1.5).round();
                        p.eyes = Eyes::Sleep;
                    }
                    2 => {
                        p.dy = if (t / 4) % 2 == 0 { -2 } else { 0 };
                        p.paws = Paws::BothUp;
                    }
                    3 => {
                        p.body = Body::StandUp;
                        p.bob = 0.0;
                    }
                    4 => {
                        p.body = Body::SideSit;
                        p.facing = -1;
                    }
                    5 => {
                        p.body = Body::SideSit;
                        p.facing = 1;
                    }
                    6 => {
                        p.paws = if (t / 3) % 2 == 0 { Paws::LeftUp } else { Paws::RightUp };
                    }
                    7 => {
                        p.body = Body::Stretch;
                        p.facing = -1;
                        p.eyes = Eyes::Blink;
                    }
                    _ => {
                        p.blush = true;
                    }
                }
            }
            Fun::EyeGym { dir, .. } => {
                p.body = Body::Stand;
                p.walk = Some(tf * 1.2);
                p.facing = *dir;
                p.tail_phase = tf * 0.5;
            }
            Fun::EyeRule { .. } => {
                p.body = Body::SideSit;
                p.facing = -1;
                p.eyes = Eyes::Open;
            }
            Fun::Brush { .. } => {
                p.body = Body::Loaf;
                p.eyes = if self.brushing { Eyes::Sleep } else { Eyes::Open };
                p.blush = self.brushing;
                p.head_dx = if self.brushing && (t / 4) % 2 == 0 { 1.0 } else { 0.0 };
            }
            Fun::Box { .. } => {
                p.body = Body::Loaf;
                p.eyes = if (t / 30) % 3 == 0 { Eyes::Open } else { Eyes::Sleep };
                if blink && p.eyes == Eyes::Open {
                    p.eyes = Eyes::Blink;
                }
                p.dy = 2;
            }
            Fun::Butterfly { x, y, pounce, .. } => {
                if *pounce > 0 && *pounce < 10 {
                    p.body = Body::Pounce;
                    p.facing = if *x < cx { -1 } else { 1 };
                    p.dy = -6;
                    p.mouth = Mouth::Open;
                    p.eyes = Eyes::Wide;
                } else {
                    p.body = Body::Sit;
                    p.eyes = if *y < (GROUND - 50) as f32 && (x - cx).abs() < 25.0 {
                        Eyes::Up
                    } else if *x < cx {
                        Eyes::LookL
                    } else {
                        Eyes::LookR
                    };
                    p.mouth = if t % 2 == 0 { Mouth::Open } else { Mouth::Small };
                    p.tail_phase = tf * 0.9;
                    p.tail_amp = 2.5;
                }
            }
            Fun::Cup { t0, .. } => {
                let e = t - t0;
                p.body = Body::Sit;
                p.eyes = Eyes::LookL;
                if (12..30).contains(&e) {
                    p.paws = if (e / 3) % 2 == 0 { Paws::LeftUp } else { Paws::Down };
                } else if e >= 30 {
                    p.eyes = Eyes::Happy;
                    p.mouth = Mouth::Smile;
                }
            }
            Fun::Gift { stage } => {
                p.body = Body::Stand;
                p.walk = Some(tf * 1.2);
                p.facing = if *stage == 0 { -1 } else { 1 };
                p.tail_phase = tf * 0.5;
                if *stage == 1 {
                    p.eyes = Eyes::Happy;
                }
            }
            Fun::Bath { .. } => {
                p.ears = Ears::Flat;
                p.eyes = Eyes::Half;
                p.mouth = Mouth::Flat;
            }
            Fun::HighFive { .. } => {
                p.paws = Paws::RightUp;
                p.eyes = Eyes::Happy;
                p.mouth = Mouth::Open;
            }
            Fun::Rift { .. } => {
                p.body = Body::Sit;
                p.eyes = if blink { Eyes::Blink } else { Eyes::Wide };
                p.mouth = Mouth::Smile;
                p.tail_phase = tf * 0.8;
            }
            Fun::Slash { start, .. } => {
                if self.now - start < 1.5 {
                    p.body = Body::StandUp;
                    p.bob = (t % 2) as f32;
                    p.eyes = Eyes::Angry;
                    p.mouth = Mouth::Hiss;
                } else {
                    p.body = Body::Sit;
                    p.eyes = Eyes::Plead;
                }
            }
            Fun::Kidnap { .. } => {
                p.body = Body::Sit;
                p.eyes = Eyes::Squeeze;
                p.mouth = Mouth::Chomp;
                p.paws = Paws::BothUp;
            }
            Fun::Gremlin { .. } => {
                p.body = Body::Crouch;
                p.facing = -1;
                p.eyes = Eyes::Angry;
                p.ears = Ears::Flat;
                p.wiggle = (t % 2) as f32;
            }
            Fun::Kick { .. } => {
                p.body = Body::SideSit;
                p.facing = 1;
                p.ears = Ears::Flat;
                p.eyes = Eyes::Blink;
            }
        }
    }

    /// Advance cosmetic timers (blink, ear twitch); called once per tick before render.
    pub fn cosmetics(&mut self) {
        if self.t >= self.blink_at + 2 {
            self.blink_at = self.t + self.rng.range(2.5, 6.0) as u64 * FPS as u64;
        }
        if self.t >= self.twitch_at + 2 {
            self.twitch_at = self.t + self.rng.range(5.0, 15.0) as u64 * FPS as u64;
        }
        if self.treat > 0 {
            self.treat -= 1;
        }
    }

    fn bubble_text(&self, now: f64) -> Option<String> {
        if self.menu_shown || self.belt.is_some() {
            return None;
        }
        if let Some((s, until)) = &self.bubble {
            if self.t < *until {
                return Some(s.clone());
            }
        }
        if let Some(u) = self.break_until {
            if self.busy() {
                return None;
            }
            let left = (u - now).max(0.0) as i64;
            return Some(format!("{}\nBREAK {}:{:02}", TIPS[self.tip], left / 60, left % 60));
        }
        None
    }

    fn pointer_over_window(&self) -> bool {
        match self.pointer {
            Some((px, py)) => {
                let (x, y) = self.win;
                px >= x && py >= y && px < x + W as i32 * self.scale && py < y + H as i32 * self.scale
            }
            None => false,
        }
    }

    pub fn render(&self, cv: &mut Canvas, now: f64) {
        cv.clear();
        let sp = art::sprites();
        let g = GROUND;
        if let Fun::Slash { start, .. } = &self.fun {
            draw_portal(cv, self.t, now - start);
        }
        if let Fun::Kick { x } = &self.fun {
            art::draw_bowl(cv, x.round() as i32, g + 1, 0);
        }
        if self.mode == Mode::Eat || self.bowl > 0 {
            match self.bowl_kind {
                1 => cat::stamp(cv, TUNA, CAT_CX - 26, g - 4, false),
                2 if art::is_comic() => comic_bowl(cv, CAT_CX - 22, g, self.bowl > 0, b'c'),
                2 => art::draw_milk_bowl(cv, CAT_CX - 28, g + 1, self.bowl),
                _ if art::is_comic() => comic_bowl(cv, CAT_CX - 22, g, self.bowl > 0, b'n'),
                _ => art::draw_bowl(cv, CAT_CX - 28, g + 1, self.bowl),
            }
        }
        if let Fun::Rift { .. } = &self.fun {
            draw_rift(cv, self.t);
        }
        let night = (1..5).contains(&self.local(now).3);
        if self.mode == Mode::Drink || self.water > 0 {
            if art::is_comic() {
                comic_bowl(cv, CAT_CX - 22, g, self.water > 0, b'B');
            } else {
                art::draw_water_bowl(cv, CAT_CX - 28, g + 1, self.water);
            }
        }
        if self.yarn {
            let cyc = (self.mt % 24) as i32;
            let push = if cyc >= 19 { (cyc - 18) * 3 } else if cyc < 6 { (6 - cyc) * 3 } else { 0 };
            let x = CAT_CX - 31 - push;
            let fr = ((self.mt / 2) % 2) as usize;
            if art::is_comic() {
                comic_ball(cv, x as f32 + 3.5, g as f32 - 2.4, self.mt, self.is_dog());
            } else {
                cv.blit(&sp.yarn[fr], x, g - 5);
            }
            for i in 1..5 {
                cv.set(x - i, g - (i % 2), b'V');
            }
        }
        if self.toy_until > now {
            cat::stamp(cv, TOY, CAT_CX - 24, g - 3, false);
        }
        if let Fun::Cup { x, t0 } = &self.fun {
            let e = self.t - t0;
            let xi = x.round() as i32;
            let plant = t0 % 2 == 1;
            if e < 28 {
                let wob = if (12..28).contains(&e) && (e / 3) % 2 == 0 { -1 } else { 0 };
                cat::stamp(cv, if plant { PLANT_UP } else { CUP_UP }, xi + wob, g - if plant { 8 } else { 6 }, false);
            } else {
                cat::stamp(cv, if plant { PLANT_DOWN } else { CUP_DOWN }, xi, g - 4, false);
            }
        }

        let p = self.pose();
        let head = cat::draw(cv, &p, CAT_CX, g);
        self.head_y.set(head.top);
        if self.cursor_stolen() {
            // your cursor, in her mouth
            const ARROW: &[&str] = &[
                "w.......", "ww......", "www.....", "wwww....", "wwwww...", "wwwwww..", "wwwwwww.", "wwwwwwww", "wwwww...", "ww.www..", "w...www.", ".....ww.",
            ];
            // held just in front of her mouth, tip first
            let x = head.x + if head.mirror { -20 } else { 12 };
            cat::stamp(cv, ARROW, x, head.y + 1, head.mirror);
        }
        if art::is_comic() {
            self.cartoon_fx(cv, &p, &head);
        }
        if night && matches!(p.body, cat::Body::Curl | cat::Body::Loaf) {
            draw_blanket(cv, CAT_CX, g, p.body == cat::Body::Curl);
        }
        if self.ghost() {
            ghostify(cv, self.t);
        }
        if let Fun::Gremlin { x, hp, .. } = &self.fun {
            let gx = x.round() as i32;
            let fr = if (self.t / 2) % 2 == 0 { GREMLIN_A } else { GREMLIN_B };
            cat::stamp(cv, fr, gx, g - 8, false);
            if *hp > 0 && self.t % 4 < 3 {
                for a in 0..16 {
                    let ang = a as f32 / 16.0 * std::f32::consts::TAU;
                    cv.set(gx + 4 + (ang.cos() * 7.0) as i32, g - 5 + (ang.sin() * 6.0) as i32, b'B');
                }
            }
            art::draw_text(cv, &format!("HP {hp}"), gx, g - 18, b'a');
        }
        if self.watching.is_some() || !self.ports.is_empty() {
            // energy tether from her collar toward your terminal (left)
            for x in (2..head.x - 8).step_by(2) {
                let y = head.y + 9 + (((x as u64 + self.t) % 6) as i32 / 3);
                cv.set(x, y, if (x as u64 + self.t) % 4 == 0 { b'w' } else { b'B' });
            }
        }
        if self.focus_until.is_some() {
            // sanctum ward: rune barrier along the bottom edge + orbiting rune orbs
            for x in 0..(CAT_CX - 24) {
                if (x as u64 + self.t / 2) % 7 < 4 {
                    cv.set(x, g, if x % 7 == 0 { b'U' } else { b'B' });
                }
            }
            for i in 0..3 {
                let a = self.t as f32 * 0.18 + i as f32 * 2.09;
                cv.set(CAT_CX + (a.cos() * 20.0) as i32, g - 24 + (a.sin() * 8.0) as i32, b'U');
                cv.set(CAT_CX + (a.cos() * 20.0) as i32 + 1, g - 24 + (a.sin() * 8.0) as i32, b'B');
            }
        }
        if !self.st.soul.is_empty() {
            let (ox, oy) = soul_pos(self.t);
            cat::stamp(cv, ORB, ox - 2, oy - 2, false);
        }
        if self.rage_until > now {
            cat::stamp(cv, CLOUD, CAT_CX - 6, g - 64, false);
        }
        if let Some((_, name, _)) = &self.rogue {
            // target reticle
            let (rx, ry) = (CAT_CX - 40, g - 40);
            for i in -4..=4 {
                cv.set(rx + i, ry, b'a');
                cv.set(rx, ry + i, b'a');
            }
            for (dx, dy) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                cv.set(rx + dx, ry + dy, b'a');
            }
            art::draw_text(cv, &short(name, 10), rx - 20, ry + 7, b'a');
        }

        if self.treat > 0 {
            if art::is_comic() {
                comic_fish(cv, head.x as f32, head.y as f32 + 5.0, self.is_dog());
            } else {
                cv.blit(&sp.fish, head.x - 4, head.y + 4);
            }
        }
        if let Fun::Gift { stage: 1 } = self.fun {
            cat::stamp(cv, TOY, head.x + if head.mirror { -12 } else { 6 }, head.y + 4, head.mirror);
        }
        if let Fun::Box { .. } = self.fun {
            draw_box(cv, CAT_CX, g);
        }
        if let Fun::Feather { .. } = self.fun {
            let (fx, fy) = (self.feather.0.round() as i32, self.feather.1.round() as i32);
            for y in 0..fy - 3 {
                cv.set(fx, y, b'q');
            }
            cat::stamp(cv, FEATHER, fx - 2, fy - 3, false);
        }
        if let Fun::Butterfly { x, y, .. } = &self.fun {
            let fr = if (self.t / 2) % 2 == 0 { BFLY_A } else { BFLY_B };
            cat::stamp(cv, fr, x.round() as i32 - 2, y.round() as i32, false);
        }
        if let Fun::Fish { fish, score, until, .. } = &self.fun {
            for f in fish {
                if art::is_comic() {
                    comic_fish(cv, f.0 + 3.5, f.1 + 1.5, self.is_dog());
                } else {
                    cv.blit(&sp.fish, f.0.round() as i32, f.1.round() as i32);
                }
            }
            let left = (until - now).max(0.0).ceil() as i32;
            art::draw_text(cv, &format!("FISH {score}  0:{left:02}"), CAT_CX - 100, 2, b'e');
        }

        for pt in &self.parts {
            let (x, y) = ((pt.x + pt.vx * self.frac).round() as i32, (pt.y + pt.vy * self.frac).round() as i32);
            match pt.k {
                PK::Heart if art::is_comic() => art::vheart(cv, pt.x, pt.y + 1.0, 2.0, b'h'),
                PK::SmallHeart if art::is_comic() => art::vheart(cv, pt.x, pt.y + 1.0, 1.4, b'h'),
                PK::Sparkle if art::is_comic() => art::vstar(cv, pt.x, pt.y + 1.0, 2.0, b'y'),
                PK::Note if art::is_comic() => {
                    art::vcircle(cv, pt.x, pt.y + 3.0, 1.1, b'O', b'O');
                    art::vline(cv, (pt.x + 1.0, pt.y + 3.0), (pt.x + 1.0, pt.y - 1.0), 0.5, b'O');
                    art::vline(cv, (pt.x + 1.0, pt.y - 1.0), (pt.x + 2.8, pt.y), 0.5, b'O');
                }
                PK::Anger if art::is_comic() => {
                    // the classic comic anger vein
                    for (dx, dy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let (cx, cy) = (pt.x + 2.0 + dx * 1.3, pt.y + 2.0 + dy * 1.3);
                        art::vline(cv, (cx, cy), (cx + dx * 1.4, cy), 0.6, b'a');
                        art::vline(cv, (cx, cy), (cx, cy + dy * 1.4), 0.6, b'a');
                    }
                }
                PK::Drop | PK::Sweat if art::is_comic() => {
                    art::vpoly(cv, &[(pt.x, pt.y - 1.2), (pt.x + 0.8, pt.y + 0.4), (pt.x - 0.8, pt.y + 0.4)], b'B', b'O');
                    art::vcircle(cv, pt.x, pt.y + 0.5, 0.8, b'B', b'O');
                }
                PK::Heart => cv.blit(&sp.heart, x - 2, y),
                PK::SmallHeart => cv.blit(&sp.small_heart, x - 1, y),
                PK::Z => art::draw_text(cv, "Z", x, y, b'z'),
                PK::Bang => art::draw_text(cv, "!", x, y, b'a'),
                PK::Anger => cv.blit(&sp.anger, x, y),
                PK::Sparkle => cv.blit(&sp.sparkle, x - 1, y),
                PK::Crumb => cv.set(x, y, b'n'),
                PK::Note => cv.blit(&sp.note, x, y),
                PK::Snow => {
                    cv.set(x, y, b'w');
                    if (x + y) % 3 == 0 {
                        cv.set(x + 1, y, b'C');
                    }
                }
                PK::Drop => {
                    cv.set(x, y, b'B');
                    cv.set(x, y + 1, b'D');
                }
                PK::Tuft => {
                    cv.set(x, y, b'2');
                    cv.set(x + 1, y, b'1');
                }
                PK::Confetti(c) => {
                    cv.set(x, y, c);
                    cv.set(x + 1, y, c);
                }
                PK::Star => art::draw_text(cv, "*", x, y, b'Y'),
                PK::Fire => {
                    let c = if pt.life > 9 { b'Y' } else if pt.life > 4 { b'R' } else { b'S' };
                    cv.set(x, y, c);
                    cv.set(x, y - 1, c);
                }
                PK::Dust => cv.set(x, y, b'q'),
                PK::Glyph(c) => {
                    if c == b'0' || c == b'1' {
                        art::draw_text(cv, if c == b'0' { "0" } else { "1" }, x, y, b'B');
                    } else {
                        cv.set(x, y, c);
                    }
                }
                PK::Ring => {
                    let r = (24 - pt.life).max(1) as f32 * 1.5;
                    for a in 0..24 {
                        let ang = a as f32 / 24.0 * std::f32::consts::TAU;
                        cv.set(x + (ang.cos() * r) as i32, y + (ang.sin() * r * 0.6) as i32, b'B');
                    }
                }
                PK::Bolt => {
                    cv.set(x, y, b'Y');
                    cv.set(x + 1, y - 1, b'w');
                }
                PK::Sweat => {
                    cv.set(x, y, b'B');
                    cv.set(x, y - 1, b'w');
                }
            }
        }

        if let Some(f) = self.focus_until {
            if self.pointer_over_window() {
                let left = (f - now).max(0.0) as i64;
                let txt = format!("FOCUS {}:{:02}", left / 60, left % 60);
                let w = art::text_width(&txt, cv.d);
                art::draw_text(cv, &txt, CAT_CX - w / 2, head.top - 8, b'z');
            }
        }
        self.draw_belt(cv, now);
        if let Some(txt) = self.bubble_text(now) {
            let anchor = if matches!(self.fun, Fun::Hide { stage: 1, .. }) { g - 22 } else { head.top - 1 };
            // keep the bubble on screen when she's near a screen edge
            let s = self.scale.max(1);
            let d = cv.d as i32;
            let vis0 = ((self.wa.0 - self.win.0) / s * d).max(0);
            let vis1 = ((self.wa.0 + self.wa.2 - self.win.0) / s * d).min(cv.w as i32);
            let r = art::draw_bubble_ex(cv, &txt, CAT_CX, anchor, self.bubble_button(), (vis0 + d, vis1 - d));
            self.bubble_rect.set(r);
        } else {
            self.bubble_rect.set((0, 0, 0, 0));
        }
    }

    pub fn save(&mut self, now: f64) {
        self.st.last_seen = now;
        self.st.save();
        self.st.save_memory();
        self.powers.save_chat();
    }

    /// For the --sheet preview.
    pub fn demo_pose(name: &str, frame: u32) -> Pose {
        let dog = art::is_dog();
        let comic = art::is_comic();
        let mut b = Brain::bare();
        art::set_dog(dog);
        art::set_style(if comic { "comic" } else { "soft" });
        let (mode, stance) = match name {
            "loaf" => (Mode::Idle, Body::Loaf),
            "side sit" => (Mode::Idle, Body::SideSit),
            "sleep" => (Mode::Sleep, Body::Sit),
            "walk" => (Mode::Walk, Body::Sit),
            "stretch" => (Mode::Stretch, Body::Sit),
            "groom" => (Mode::Groom, Body::Sit),
            "yawn" => (Mode::Yawn, Body::Sit),
            "meow" => (Mode::Meow, Body::Sit),
            "eat" => (Mode::Eat, Body::Sit),
            "crouch" | "pounce" => (Mode::Play, Body::Sit),
            "happy" => (Mode::Happy, Body::Sit),
            "purr" => (Mode::Purr, Body::Loaf),
            "knead" => (Mode::Knead, Body::Loaf),
            "belly up" => (Mode::BellyUp, Body::Sit),
            "hiss" => (Mode::Hiss, Body::Sit),
            "grumpy" => (Mode::Grumpy, Body::Sit),
            "attention" => (Mode::Attention, Body::Sit),
            "scratch" => (Mode::Scratch, Body::Sit),
            "dangle" => (Mode::Dangle, Body::Sit),
            "boop" => (Mode::Boop, Body::Sit),
            "treat" => (Mode::Treat, Body::Sit),
            "sneeze" => (Mode::Sneeze, Body::Sit),
            "bread loaf" => (Mode::Idle, Body::Loaf),
            "curious" => (Mode::Curious, Body::Sit),
            "hop" => (Mode::Hop, Body::Sit),
            "dance" => (Mode::Dance, Body::Sit),
            "doze" => (Mode::Doze, Body::Sit),
            "sniff" => (Mode::Sniff, Body::Sit),
            "peekaboo" => (Mode::Peekaboo, Body::Sit),
            "shy" => (Mode::Shy, Body::Sit),
            "sad" => (Mode::Sad, Body::Sit),
            "startle" => (Mode::Startle, Body::Sit),
            "wave" => (Mode::Wave, Body::Sit),
            "look up" | "plead" | "love" | "angry" | "unimpressed" | "surprised" => (Mode::Idle, Body::Sit),
            "chew" => (Mode::Chew, Body::Sit),
            _ => (Mode::Idle, Body::Sit),
        };
        b.mode = mode;
        b.stance = stance;
        b.mt = match name {
            "pounce" => 17,
            "crouch" => 4,
            "hop" => 2,
            "doze" => 20,
            "peekaboo" => 4,
            "startle" => 1,
            _ => frame + 6,
        };
        b.mlen = 40;
        b.t = frame as u64 + 6;
        b.blink_at = 100_000;
        b.twitch_at = 100_000;
        b.walk_to = Some(-100);
        let mut p = b.pose();
        if name == "sleep" || name == "loaf" {
            p.breathe = 0.0;
        }
        p.dy = match name {
            "pounce" => -4,
            "hop" | "startle" => p.dy,
            _ => 0,
        };
        p.wear = Wear::None;
        match name {
            "bread loaf" => {
                p.wear = Wear::Bread;
                p.eyes = Eyes::Open;
            }
            "look up" => p.eyes = Eyes::Up,

            "love" => {
                p.eyes = Eyes::Heart;
                p.blush = true;
            }
            "angry" => {
                p.eyes = Eyes::Angry;
                p.ears = Ears::Flat;
                p.mouth = Mouth::Flat;
            }
            "unimpressed" => {
                p.eyes = Eyes::Half;
                p.mouth = Mouth::Flat;
            }
            "surprised" => {
                p.eyes = Eyes::Wide;
                p.mouth = Mouth::O;
            }
            "plead" => {
                p.eyes = Eyes::Plead;
                p.mouth = Mouth::Small;
            }
            _ => {}
        }
        p
    }

    /// A fresh brain for previews and tests (no files touched).
    #[cfg(test)]
    pub(crate) fn for_preview() -> Brain {
        Brain::bare()
    }

    fn bare() -> Brain {
        let cfg = Config::load_default();
        let st = State {
            hunger: 80.0,
            joy: 80.0,
            energy: 80.0,
            breaks_today: 0,
            total_breaks: 0,
            day: 0,
            home: None,
            last_seen: 0.0,
            first_run: false,
            sound: false,
            xp: 0.0,
            weight: 0.0,
            waters_today: 0,
            best_fish: 0,
            pets_total: 0,
            treats_total: 0,
            first_seen: 1.0,
            wear: "none".into(),
            pack: String::new(),
            supporter: String::new(),
            tasks_done: 0,
            games_played: 0,
            coat: String::new(),
            snow: false,
            eye_breaks: None,
            posture: None,
            flags_day: 0,
            flags: 0,
            soul: String::new(),
            last_fed: 0.0,
            scale: 0,
            species: "cat".into(),
            style: String::new(),
            brk: None,
            sabotage: None,
            notify: None,
            activity: 2,
            roam: true,
            clip_helper: true,
            notes: Vec::new(),
            reminders: Vec::new(),
        };
        let mut b = Brain::new(cfg, st, 1, (0, 0, 1000, 1000), 0.0);
        b.fx.clear();
        b
    }
}

const TUNA: &[&str] = &[".BBBBBBB.", "BwwwwwwwB", "BnnnnnnnB", "BDDDDDDDB"];
const ORB: &[&str] = &[".BB.", "BwBD", "BBDD", ".DD."];
const CLOUD: &[&str] = &["..ccc.....", ".cccccc.cc", "cccccccccc", ".CCCCCCCC."];
const GREMLIN_A: &[&str] = &[".F...F...", ".FFFFFF..", "FaFFaFF..", "FFFFFFFF.", ".FwFwF.F.", ".FF.FF..."];
const GREMLIN_B: &[&str] = &["F.....F..", ".FFFFFF..", "FaFFaFF..", "FFFFFFF.F", ".FwFwF...", "FF...FF.."];

fn soul_pos(t: u64) -> (i32, i32) {
    (CAT_CX + 14, GROUND - 58 + ((t / 6) % 2) as i32)
}

fn short(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(2)).collect::<String>() + ".."
    }
}

/// Word-wrap for pixel bubbles.
fn wrap(s: &str, width: usize, max_lines: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for para in s.lines() {
        let mut cur = String::new();
        for w in para.split_whitespace() {
            let w: String = w.chars().take(width).collect();
            if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur += &w;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(l) = lines.last_mut() {
            *l = short(l, width.saturating_sub(1)) + "..";
        }
    }
    if lines.is_empty() {
        "...".into()
    } else {
        lines.join("\n")
    }
}

/// A tranquil pixel campfire-in-the-rain scene behind a dimension slash.
fn draw_portal(cv: &mut Canvas, t: u64, el: f64) {
    let open = ((el / 1.5).min(1.0) * 50.0) as i32;
    let (cx, cy) = (58, 54);
    let (rx, ry) = (open, (open as f32 * 0.8) as i32);
    if rx < 3 {
        return;
    }
    for y in cy - ry..=cy + ry {
        for x in cx - rx..=cx + rx {
            let (dx, dy) = ((x - cx) as f32 / rx as f32, (y - cy) as f32 / ry as f32);
            let d = dx * dx + dy * dy;
            if d > 1.0 {
                continue;
            }
            let c = if d > 0.86 {
                if (x + y + t as i32) % 3 == 0 { b'B' } else { b'U' }
            } else if y > cy + ry / 2 {
                if y == cy + ry / 2 + 1 { b'F' } else { b'X' }
            } else if (x * 7 + y * 13 + (t as i32) * 3) % 41 == 0 {
                b'B' // rain
            } else if (x * 31 + y * 17) % 97 == 0 {
                b'w' // stars
            } else {
                b'X'
            };
            cv.set(x, y, c);
        }
    }
    if open >= 45 {
        let fx = cx;
        let fy = cy + ry / 2;
        cat::stamp(cv, &["t.....t", ".ttttt."], fx - 3, fy, false);
        let f = (t % 3) as usize;
        let flames: [&[&str]; 3] = [
            &["...R...", "..RYR..", ".RYYYR.", "..RYR.."],
            &["..R....", "..RYR..", ".RYwYR.", "..RYR.."],
            &["....R..", "..RYR..", ".RYYYR.", "..RYR.."],
        ];
        for (j, row) in flames[f].iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                cv.set(fx - 3 + i as i32, fy - 4 + j as i32, ch);
            }
        }
        for k in 0..6 {
            let rx2 = cx - 36 + ((k * 13 + t as i32 * 2) % 72);
            let ry2 = cy - 30 + ((k * 7 + t as i32 * 3) % 40);
            cv.set(rx2, ry2, b'B');
            cv.set(rx2, ry2 + 1, b'D');
        }
    }
}

fn draw_rift(cv: &mut Canvas, t: u64) {
    let (cx, cy) = (CAT_CX, GROUND - 22);
    for a in 0..48 {
        let ang = a as f32 / 48.0 * std::f32::consts::TAU + t as f32 * 0.08;
        let (x, y) = (cx + (ang.cos() * 24.0) as i32, cy + (ang.sin() * 24.0) as i32);
        cv.set(x, y, if a % 3 == 0 { b'B' } else { b'U' });
        if a % 6 == 0 {
            cv.set(x + 1, y, b'w');
        }
    }
}

fn draw_blanket(cv: &mut Canvas, cx: i32, g: i32, curl: bool) {
    let w = if curl { 20 } else { 16 };
    let top = g - if curl { 7 } else { 9 };
    let mut rows = Vec::new();
    for j in 0..(g - top) {
        let mut r = String::new();
        for i in -w..=w {
            r.push(if (i / 3 + j) % 2 == 0 { 'M' } else { 'N' });
        }
        rows.push(r);
    }
    let refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    cat::stamp(cv, &refs, cx - w, top, false);
}

/// Low battery: Poko fades into a flickering wireframe ghost.
fn ghostify(cv: &mut Canvas, t: u64) {
    for y in 0..cv.h {
        for x in 0..cv.w {
            let i = y * cv.w + x;
            let c = cv.px[i];
            if matches!(c, b'1' | b'2' | b'3' | b'4' | b'5' | b'6' | b'L' | b'c' | b'C' | b'P') {
                cv.px[i] = if (x + y + (t as usize / 3)) % 3 == 0 { b'D' } else { b'.' };
            } else if c == b'O' {
                cv.px[i] = b'B';
            }
        }
    }
}

/// Poko as a dog says dog things.
fn dogify(s: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("MEOW MEOW", "WOOF WOOF"),
        ("MEOW", "WOOF"),
        ("MRRROW", "AROOO"),
        ("MRROW", "AROO"),
        ("MRRRP", "ARF"),
        ("MRRP", "ARF"),
        ("MEW", "YIP"),
        ("NYA~", "BORK!"),
        ("PURRR", "*WAGS*"),
        ("PRRRRR", "*WAG WAG*"),
        ("PRRRR", "*WAG WAG*"),
        ("PRRR", "*WAG*"),
        ("PURR", "WAG"),
        ("HSSSS", "GRRRR"),
        ("HSSS", "GRRR"),
        ("HSS", "GRR"),
        ("HISS", "GROWL"),
        ("CATNIP", "BACON"),
        ("CAT FACT", "DOG FACT"),
        ("IN CAT", "IN DOG"),
        ("KNEAD KNEAD\nKNEAD", "DIG DIG\nDIG"),
        ("MAKING\nBISCUITS", "DIGGING MY\nBED"),
        ("FISHY", "BONE"),
        ("FISH", "BONES"),
        ("YARN", "BALL"),
        ("*KNEADS YOU*", "*LICKS YOU*"),
        ("TAIL", "TAIL"),
    ];
    let mut out = s.to_string();
    for (a, b) in MAP {
        out = out.replace(a, b);
    }
    out
}

const DOG_FACTS: &[&str] = &[
    "DOG FACT: MY NOSE\nPRINT IS UNIQUE",
    "DOG FACT: I SMELL\n10,000X BETTER",
    "DOG FACT: I DREAM\nLIKE YOU DO",
    "DOG FACT: TAIL WAG\nRIGHT = HAPPY",
    "DOG FACT: CORGI\n= DWARF DOG",
    "DOG FACT: I SWEAT\nTHROUGH MY PAWS",
];

/// Comic-style bowl: a rounded dish with an ink rim, filled with kibble/water/milk.
fn comic_bowl(cv: &mut Canvas, cx: i32, g: i32, full: bool, fill: u8) {
    let (x, y) = (cx as f32, g as f32);
    art::vpoly(cv, &[(x - 6.5, y - 3.2), (x + 6.5, y - 3.2), (x + 4.8, y + 0.4), (x - 4.8, y + 0.4)], b'k', b'O');
    art::vline(cv, (x - 6.8, y - 3.2), (x + 6.8, y - 3.2), 0.9, b'O');
    if full {
        if fill == b'n' {
            for (dx, dy) in [(-3.6f32, -4.0f32), (-1.2, -4.4), (1.2, -4.1), (3.6, -3.9), (0.0, -5.2), (-2.4, -5.0), (2.4, -5.1)] {
                art::vcircle(cv, x + dx, y + dy, 1.0, b'n', b'O');
            }
        } else {
            art::vpoly(cv, &[(x - 5.8, y - 3.6), (x + 5.8, y - 3.6), (x + 5.4, y - 2.8), (x - 5.4, y - 2.8)], fill, b'.');
        }
    }
}

/// Comic yarn ball (cat) or red rubber ball (dog), rolling.
fn comic_ball(cv: &mut Canvas, cx: f32, cy: f32, t: u32, dog: bool) {
    if dog {
        art::vcircle(cv, cx, cy, 2.6, b'R', b'O');
        let a = t as f32 * 0.5;
        art::vline(cv, (cx + a.cos() * 1.2, cy + a.sin() * 1.2), (cx - a.cos() * 1.2, cy - a.sin() * 1.2), 0.5, b'w');
        return;
    }
    art::vcircle(cv, cx, cy, 2.8, b'v', b'O');
    let a = t as f32 * 0.45;
    for k in 0..3 {
        let b = a + k as f32 * 1.05;
        art::vline(cv, (cx + b.cos() * 2.4, cy + b.sin() * 2.4), (cx - b.sin() * 1.6, cy + b.cos() * 1.6), 0.35, b'V');
    }
    art::vline(cv, (cx - 2.6, cy + 1.6), (cx - 6.0, cy + 2.2), 0.35, b'V');
}

/// Comic fish (cat) or bone (dog).
fn comic_fish(cv: &mut Canvas, cx: f32, cy: f32, dog: bool) {
    if dog {
        art::vline(cv, (cx - 2.6, cy), (cx + 2.6, cy), 1.4, b'O');
        for sx in [-1.0f32, 1.0] {
            art::vcircle(cv, cx + sx * 3.1, cy - 0.9, 1.05, b'c', b'O');
            art::vcircle(cv, cx + sx * 3.1, cy + 0.9, 1.05, b'c', b'O');
        }
        art::vline(cv, (cx - 2.6, cy), (cx + 2.6, cy), 1.0, b'c');
        return;
    }
    art::vpoly(cv, &[(cx - 3.4, cy), (cx - 1.4, cy - 1.7), (cx + 1.6, cy - 1.5), (cx + 2.6, cy), (cx + 1.6, cy + 1.5), (cx - 1.4, cy + 1.7)], b'k', b'O');
    art::vpoly(cv, &[(cx + 2.2, cy), (cx + 4.4, cy - 1.8), (cx + 4.4, cy + 1.8)], b'K', b'O');
    art::vcircle(cv, cx - 2.0, cy - 0.3, 0.35, b'O', b'.');
}

impl Brain {
    /// Classic cartoon flourishes: speed lines, surprise marks, landing dust, swish arcs.
    fn cartoon_fx(&self, cv: &mut Canvas, p: &Pose, head: &cat::HeadInfo) {
        let g = GROUND as f32;
        let cx = CAT_CX as f32;
        let running = (self.mode == Mode::Walk && self.walk_speed > 1)
            || matches!(self.fun, Fun::Zoomies { .. })
            || self.mode == Mode::Spin
            || (matches!(self.fun, Fun::Laser { .. } | Fun::Ball { .. }) && p.body == Body::Stand && self.mode == Mode::Walk);
        if running {
            let back = -(p.facing as f32);
            for (i, y) in [6.0f32, 12.0, 18.0].iter().enumerate() {
                let off = ((self.t + i as u64 * 3) % 4) as f32;
                let x0 = cx + back * (17.0 + off);
                art::vline(cv, (x0, g - y), (x0 + back * (9.0 - i as f32 * 2.0), g - y), 0.55, b'O');
            }
        }
        let surprised = self.mode == Mode::Startle
            || (self.mode == Mode::Attention && p.dy < 0)
            || (self.mode == Mode::Dangle && self.mt < 10)
            || (p.eyes == Eyes::Wide && matches!(self.mode, Mode::Scratch | Mode::Curious));
        if surprised {
            let (hx, hy) = (head.x as f32, head.y as f32 - 1.0);
            for k in 0..5 {
                let a = -2.6 + k as f32 * 0.32;
                let (c, s) = (a.cos(), a.sin());
                art::vline(cv, (hx + c * 15.5, hy + s * 14.0), (hx + c * 19.0, hy + s * 17.0), 0.55, b'O');
            }
        }
        let landing = (self.mode == Mode::Land && self.mt < 4)
            || (self.mode == Mode::Hop && matches!(self.mt % 8, 6 | 7))
            || (self.mode == Mode::Backflip && (12..15).contains(&(self.mt % 20)))
            || (self.mode == Mode::Startle && (3..6).contains(&self.mt));
        if landing {
            for (dx, r) in [(-13.0f32, 1.6f32), (-10.5, 1.1), (13.0, 1.6), (10.5, 1.1)] {
                art::vcircle(cv, cx + dx, g - 1.2, r, b'c', b'O');
            }
        }
        if self.mode == Mode::Grumpy || (self.mode == Mode::Idle && p.tail_amp >= 2.5 && !self.is_dog()) {
            // little swish arcs by the tail tip
            let tx = cx + if p.facing < 0 { -13.0 } else { 13.0 };
            let ph = (self.t % 6) as f32;
            art::vline(cv, (tx, g - 6.0 - ph * 0.3), (tx + 2.0, g - 8.0 - ph * 0.3), 0.45, b'O');
            art::vline(cv, (tx + 1.5, g - 3.5), (tx + 3.5, g - 4.5), 0.45, b'O');
        }
    }
}

const TOY: &[&str] = &["..M...", ".gggg.", "ggggge", "..g..M"];
const CUP_UP: &[&str] = &["ccccc..", "cRRRccc", "ccccc.c", "cRRRccc", "ccccc.."];
const PLANT_UP: &[&str] = &["F.F.F", ".FFF.", "FFFFF", "TTTTT", ".TtT.", ".TTT."];
const PLANT_DOWN: &[&str] = &["..TT.F", "TTtFFF", "TTTFF.", "..TT.F"];
const CUP_DOWN: &[&str] = &["cccccc", "cRcRcc", "cRcRcc", "cccccc"];
const FEATHER: &[&str] = &["..M..", ".MNM.", ".MNM.", "MUNUM", ".MNM.", "..N..", "..N.."];
const BFLY_A: &[&str] = &["MM.MM", "MYeYM", ".M.M."];
const BFLY_B: &[&str] = &["..e..", ".MeM.", ".M.M."];

fn draw_box(cv: &mut Canvas, cx: i32, g: i32) {
    let (x0, x1, top) = (cx - 17, cx + 17, g - 7);
    let mut rows: Vec<String> = Vec::new();
    for j in 0..=(g - top) {
        let mut r = String::new();
        for i in x0..=x1 {
            let c = if j == 0 {
                'Y'
            } else if j >= g - top - 1 || i > x1 - 4 {
                't'
            } else if i == cx || i == cx + 1 {
                'G'
            } else {
                'T'
            };
            r.push(c);
        }
        rows.push(r);
    }
    let refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    cat::stamp(cv, &refs, x0, top, false);
    // flaps
    cat::stamp(cv, &["TT....", "TTTT..", ".TTTTT"], x0 - 5, top - 3, false);
    cat::stamp(cv, &["....tt", "..tttt", "ttttt."], x1, top - 3, false);
}

/// Days since 1970-01-01 -> (year, month, day). (Howard Hinnant's algorithm.)
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn now_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

impl Config {
    pub fn load_default() -> Config {
        Config {
            scale: 0,
            break_every_min: 30.0,
            break_every_max: 45.0,
            break_length: 5.0,
            sound: false,
            volume: 0,
            notifications: false,
            margin_right: 0,
            margin_bottom: 0,
            idle_detection: false,
            bedtime_hour: 24,
            coat: "ginger".into(),
            style: "comic".into(),
            eye_breaks: false,
            posture_nudges: false,
            water_every: 0.0,
            birthday: None,
            sabotage: true,
            hotkeys: false,
            chat_key: "ctrl+alt+space".into(),
            support_url: crate::store::SUPPORT_URL.into(),
            telemetry: false,
            thought_capture: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_798), (2026, 12, 11));
    }

    #[test]
    fn everything_renders_and_runs() {
        // simulate a long session with every menu action, to catch panics
        let mut b = Brain::bare();
        let mut cv = Canvas::new(W, H, 3);
        let acts = [
            Act::Yarn, Act::Laser, Act::Feather, Act::Fish, Act::Hide, Act::Box, Act::Catnip, Act::Belly, Act::Feed,
            Act::Treat, Act::Water, Act::Brush, Act::Bath, Act::HighFive, Act::SlowBlink, Act::Focus, Act::StopFocus,
            Act::Breathe, Act::Routine, Act::EyeGym, Act::Drank, Act::Today, Act::Stats, Act::Talk, Act::Coat,
            Act::WearSet(Wear::Crown), Act::Snow, Act::Break, Act::EndBreak,
        ];
        let mut now = 1_000_000.0;
        b.pointer = Some((500, 500));
        for (i, a) in acts.iter().enumerate() {
            b.act(*a, now);
            for _ in 0..(FPS * 40) {
                now += 1.0 / FPS as f64;
                b.tick(now);
                b.cosmetics();
                b.render(&mut cv, now);
                b.fx.clear();
                if i % 3 == 0 {
                    b.on_down(1, 60, 60, 0, 0, true, now);
                    b.on_motion(100, 70, 5, 5, true);
                    b.on_up(1, now);
                }
            }
        }
        for _ in 0..(FPS * 600) {
            now += 1.0 / FPS as f64;
            b.tick(now);
            b.cosmetics();
            b.render(&mut cv, now);
            b.fx.clear();
        }
    }

    #[test]
    fn panel_every_button_cat_and_dog() {
        let mut b = Brain::bare();
        let mut ui = crate::ui::Ui::new(PW, PH, 1.0);
        let mut cv = Canvas::new(W, H, 3);
        let mut st = PanelState::default();
        let mut now = 3_000_000.0;
        b.pointer = Some((100, 100));
        for species in 0..2 {
            if species == 1 {
                b.act(Act::SetSpecies(true), now);
                assert!(b.is_dog());
            }
            for tab in 0..6 {
                st.tab = tab;
                b.panel_render(&mut ui, &mut st, now);
                let spots: Vec<(f32, f32)> = st.hits.iter().map(|(r, _)| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0)).collect();
                for (x, y) in spots {
                    st.tab = tab;
                    b.panel_render(&mut ui, &mut st, now);
                    let hit = st.hits.iter().rev().find(|(r, _)| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3).map(|h| h.1);
                    if matches!(hit, Some(panel::Hit::Do(Act::Quit)) | Some(panel::Hit::Do(Act::Hide30))) {
                        continue;
                    }
                    b.panel_click(&mut st, x, y, now);
                    for _ in 0..(FPS * 6) {
                        now += 1.0 / FPS as f64;
                        b.tick(now);
                        b.cosmetics();
                        b.frac = 0.5;
                        b.render(&mut cv, now);
                        b.fx.clear();
                    }
                }
            }
        }
        assert!(dogify("MEOW! HSSS").contains("WOOF"));
    }

    #[test]
    fn world_physics_and_games() {
        let mut b = Brain::bare();
        let mut cv = Canvas::new(W, H, 3);
        let mut now = 3_000_000.0;
        // physics and errands only: no break nag rerouting her mid-test
        b.next_break = now + 1e9;
        b.st.roam = true;
        let s = b.scale;
        let fl = b.floor();
        let run = |b: &mut Brain, secs: f32, now: &mut f64, cv: &mut Canvas| {
            for _ in 0..(secs * 60.0) as u32 {
                *now += 1.0 / 60.0;
                b.physics(*now);
                if (*now * 8.0) as u64 != ((*now - 1.0 / 60.0) * 8.0) as u64 {
                    b.tick(*now);
                    b.cosmetics();
                    b.render(cv, *now);
                }
                b.fx.clear();
            }
        };
        // a window to climb on
        let w = Plat { x0: 300, x1: 1100, y: fl.y - 260, id: 77 };
        b.set_platforms(vec![w]);
        run(&mut b, 1.0, &mut now, &mut cv);
        assert_eq!(b.feet().1, fl.y, "starts on the floor");
        b.go_to(700, w, 4);
        run(&mut b, 25.0, &mut now, &mut cv);
        assert_eq!(b.plat, 77, "jumped up onto the window");
        assert_eq!(b.feet().1, w.y);
        // the window moves: she rides along
        let w2 = Plat { x0: 340, x1: 1140, y: w.y - 40, id: 77 };
        let fx = b.feet().0;
        b.set_platforms(vec![w2]);
        assert_eq!(b.feet(), (fx + 40, w2.y), "rides the window");
        // the window closes: she falls to the floor
        b.set_platforms(vec![]);
        run(&mut b, 3.0, &mut now, &mut cv);
        assert_eq!(b.feet().1, fl.y, "fell down");
        assert!(b.air.is_none());
        // thrown into the air: lands again
        b.on_down(1, CAT_CX, GROUND - 20, 500, 500, true, now);
        b.on_motion(CAT_CX, GROUND - 20, 520, 300, true);
        now += 0.05;
        b.on_motion(CAT_CX, GROUND - 20, 560, 200, true);
        b.on_up(1, now);
        assert!(b.air.is_some(), "flies when let go mid-air");
        run(&mut b, 4.0, &mut now, &mut cv);
        assert!(b.air.is_none() && b.feet().1 == fl.y);
        // laser: she runs toward the dot
        b.set_platforms(vec![w]);
        b.pointer = Some((fl.x0 + 200, fl.y - 10));
        let start = b.feet().0;
        b.act(Act::Laser, now);
        run(&mut b, 6.0, &mut now, &mut cv);
        assert!(b.laser.is_some());
        assert!((b.feet().0 - (fl.x0 + 200)).abs() < (start - (fl.x0 + 200)).abs(), "chases the laser");
        b.pointer = Some((700, w.y - 30));
        let mut up = false;
        for _ in 0..12 * 60 {
            run(&mut b, 1.0 / 60.0, &mut now, &mut cv);
            up |= b.plat == 77;
        }
        assert!(up && b.feet().1 <= w.y, "follows the laser up onto a window");
        b.act(Act::Laser, now);
        run(&mut b, 1.0, &mut now, &mut cv);
        assert!(b.laser.is_none(), "laser toggles off");
        // ball: spawn, throw, she plays
        b.act(Act::Ball, now);
        assert!(b.ball.is_some());
        let bb = b.ball.unwrap();
        b.toy_down(bb.x as i32, bb.y as i32, now);
        b.toy_motion(bb.x as i32 + 40, bb.y as i32 - 40, now + 0.02);
        b.toy_motion(bb.x as i32 + 120, bb.y as i32 - 80, now + 0.05);
        b.toy_up(now + 0.06);
        assert!(b.ball.unwrap().vx > 0.0, "ball thrown");
        run(&mut b, 20.0, &mut now, &mut cv);
        // commands
        b.command("go to the left", now);
        let nav0 = b.nav.map(|n| (n.x, n.why));
        run(&mut b, 30.0, &mut now, &mut cv);
        let (lo, hi) = b.x_range();
        assert!(
            b.feet().0 < lo + (hi - lo) / 4,
            "went left: feet {} range {lo}..{hi}, nav after command {nav0:?}, now nav {:?} mode {:?} fun {} air {}",
            b.feet().0,
            b.nav.map(|n| (n.x, n.why)),
            b.mode,
            b.busy(),
            b.air.is_some()
        );
        b.command("remind me to stretch in 1 min", now);
        assert_eq!(b.st.reminders.len(), 1);
        b.command("remember the wifi password is on the fridge", now);
        assert_eq!(b.st.notes.len(), 1);
        b.command("where is the wifi password?", now);
        assert!(b.bubble.as_ref().map(|x| x.0.to_lowercase().contains("fridge")).unwrap_or(false));
        run(&mut b, 65.0, &mut now, &mut cv);
        assert!(b.st.reminders.is_empty(), "reminder fired");
        b.command("follow me", now);
        assert!(b.follow);
        b.command("stay", now);
        assert!(!b.follow);
        b.command("be hyper", now);
        assert_eq!(b.st.activity, 3);
        // clipboard helper offers to clean a tracking link; clicking the bubble copies it
        b.st.clip_helper = true;
        b.set_mode(Mode::Idle, 0.0);
        b.on_clip("https://example.com/item?id=4&utm_source=news&fbclid=abc".into(), now);
        assert!(b.bubble_button().is_some());
        b.bubble_click(now);
        assert_eq!(b.last_set_clip, "https://example.com/item?id=4");
        assert_eq!(b.clip_hist.len(), 1);
        // belt: hovering opens it, clicking a toy works
        let (fx, fy) = b.feet();
        b.pointer = Some((fx, fy - 20 * s));
        b.command("stay", now);
        run(&mut b, 1.5, &mut now, &mut cv);
        assert!(b.belt.is_some(), "toy belt pops up on hover");
        let (x, y) = b.belt_slots()[4];
        let before = b.st.wear.clone();
        b.on_down(1, x as i32, y as i32, 0, 0, true, now);
        assert_ne!(b.st.wear, before, "outfit button changes outfit");
        // the bar
        b.act(Act::TalkBar, now);
        for c in "come here".chars() {
            b.bar_key(Key::Char(c), now);
        }
        let (_, h0) = b.bar_size();
        b.bar_key(Key::Enter, now);
        assert!(b.bar_open(), "the chat stays open like a messenger");
        assert!(b.nav.is_some(), "a pet command still runs locally");
        assert!(b.powers.chat.iter().any(|m| !m.poko && m.text == "come here"), "and shows up in the chat");
        assert!(b.bar_size().1 >= h0, "the window grows with the conversation");
        let mut ui = crate::ui::Ui::new(b.bar_size().0, b.bar_size().1, 1.0);
        b.bar_render(&mut ui, now);
        b.bar_key(Key::Esc, now);
        assert!(!b.bar_open(), "esc closes it");
        b.on_hotkey(' ', now);
        assert!(b.bar_open(), "the shortcut opens it");
        b.on_hotkey(' ', now);
        assert!(!b.bar_open(), "and closes it again");
        b.act(Act::TalkBar, now);
        b.bar_render(&mut ui, now);
        // every activity level runs for a while without trouble
        for lvl in 0..4 {
            b.st.activity = lvl;
            b.command("go", now);
            run(&mut b, 40.0, &mut now, &mut cv);
        }
    }

    #[test]
    fn spec_features_run() {
        let mut b = Brain::bare();
        b.cfg.sabotage = true;
        let mut cv = Canvas::new(W, H, 3);
        let mut now = 2_000_000.0;
        b.pointer = Some((300, 300));
        let step = |b: &mut Brain, secs: u32, now: &mut f64, cv: &mut Canvas| {
            for i in 0..(FPS * secs) {
                *now += 1.0 / FPS as f64;
                b.tick(*now);
                b.cosmetics();
                b.render(cv, *now);
                b.fx.clear();
                if i % 7 == 0 {
                    b.on_down(1, CAT_CX, GROUND - 20, 0, 0, true, *now);
                    b.on_up(1, *now);
                }
            }
        };
        for a in [Act::Tuna, Act::Milk, Act::Sabotage, Act::Gremlin, Act::PurrNoise, Act::Tile, Act::Alchemy, Act::Ocr] {
            b.act(a, now);
            step(&mut b, 45, &mut now, &mut cv);
        }
        // rift corners without clicking -> slash -> kidnap
        b.act(Act::Sabotage, now);
        for _ in 0..(FPS * 120) {
            now += 1.0 / FPS as f64;
            b.tick(now);
            b.render(&mut cv, now);
            b.fx.clear();
        }
        b.on_ipc("watch start cargo build", now);
        step(&mut b, 5, &mut now, &mut cv);
        b.on_ipc("watch 0 cargo build", now);
        step(&mut b, 5, &mut now, &mut cv);
        b.on_ipc("watch 101 cargo test", now);
        b.on_ipc("port wait 3000", now);
        b.on_ipc("port up 3000", now);
        b.on_ipc("say hello from the terminal!", now);
        b.on_telemetry(Snapshot { temp_c: Some(91.0), battery: Some((9, false)), rogue: Some((4242, "miner".into(), 99.0)) }, now);
        step(&mut b, 20, &mut now, &mut cv);
        b.open_menu(now);
        assert!(b.fx.iter().any(|f| matches!(f, Fx::Menu(..))));
        b.on_job(JobResult::Alchemy(crate::utils::transmute("#ff8800", 0)), now);
        b.on_job(JobResult::Prompt { text: Some("fixing auth race".into()), title: "editor".into() }, now);
        step(&mut b, 5, &mut now, &mut cv);
        let (ox, oy) = soul_pos(b.t);
        b.on_down(1, ox, oy, 0, 0, true, now);
        assert!(b.st.soul.is_empty(), "orb pops on click");
        for i in 0..40 {
            b.on_key(i % 2 == 0, now + i as f64 * 0.1);
        }
        step(&mut b, 70, &mut now, &mut cv);
        assert!(wrap("a very long thought that needs wrapping into lines", 10, 3).lines().count() <= 3);
    }
}

#[cfg(test)]
mod perf {
    use super::*;
    /// `cargo test --release perf_render -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn perf_render() {
        for s in [2usize, 4] {
            let mut b = Brain::bare();
            let mut cv = Canvas::new(W, H, s);
            let mut now = 1_000_000.0;
            // warm the frame cache
            for _ in 0..400 {
                now += 1.0 / FPS as f64;
                b.tick(now);
                b.render(&mut cv, now);
            }
            let n = 400;
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                now += 1.0 / FPS as f64;
                b.tick(now);
            }
            let tick = t0.elapsed() / n;
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                b.render(&mut cv, now);
            }
            let render = t0.elapsed() / n;
            b.say("HELLO THERE\nHUMAN ♥", 100.0);
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                b.render(&mut cv, now);
            }
            let bubble = t0.elapsed() / n;
            let p = b.pose();
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                cv.clear();
                cat::draw(&mut cv, &p, CAT_CX, GROUND);
            }
            let cat = t0.elapsed() / n;
            eprintln!("scale {s}: tick {tick:?} render {render:?} render+bubble {bubble:?} cached cat {cat:?}");
        }
        // a realistic idle stretch: time moves, pointer around, frames at 8 fps
        let mut b = Brain::bare();
        b.rng = Rng::new(42);
        let mut cv = Canvas::new(W, H, 2);
        let mut now = 2_000_000.0;
        b.pointer = Some((400, 300));
        let m0 = cat::MISSES.load(std::sync::atomic::Ordering::Relaxed);
        let t0 = std::time::Instant::now();
        let ticks = FPS * 300;
        let mut by_mode: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
        for i in 0..ticks {
            now += 1.0 / FPS as f64;
            b.tick(now);
            b.cosmetics();
            let before = cat::MISSES.load(std::sync::atomic::Ordering::Relaxed);
            b.render(&mut cv, now);
            let missed = cat::MISSES.load(std::sync::atomic::Ordering::Relaxed) - before;
            let key = if b.busy() { "fun".to_string() } else { format!("{:?}", b.mode) };
            let e = by_mode.entry(key).or_default();
            e.0 += 1;
            e.1 += missed as u32;
            b.fx.clear();
            if i % 40 == 0 {
                b.pointer = Some((300 + (i as i32 % 700), 300));
            }
        }
        let misses = cat::MISSES.load(std::sync::atomic::Ordering::Relaxed) - m0;
        {
            // which pose fields create the variety?
            let mut b = Brain::bare();
            b.rng = Rng::new(42);
            let mut now = 3_000_000.0;
            b.pointer = Some((400, 300));
            let mut sets: Vec<std::collections::HashSet<String>> = vec![Default::default(); 12];
            let mut all = std::collections::HashSet::new();
            let mut modes = std::collections::HashMap::new();
            for i in 0..ticks {
                now += 1.0 / FPS as f64;
                b.tick(now);
                b.cosmetics();
                b.fx.clear();
                if i % 40 == 0 {
                    b.pointer = Some((300 + (i as i32 % 700), 300));
                }
                let q = cat::quantize(&b.pose());
                *modes.entry(format!("{:?}", b.mode)).or_insert(0) += 1;
                all.insert(format!("{q:?}"));
                let f = [
                    format!("{:?}{:?}", q.body, q.facing), format!("{:?}", q.walk), format!("{:?}{:?}{:?}{:?}", q.eyes, q.mouth, q.ears, q.paws),
                    format!("{}", q.tail_phase), format!("{}", q.tail_amp), format!("{}", q.dy), format!("{}/{}", q.head_dx, q.head_dy),
                    format!("{}", q.breathe), format!("{}/{}", q.wiggle, q.bob), format!("{}", q.tilt), format!("{}", q.squash), format!("{}", q.chonk),
                ];
                for (k, v) in f.into_iter().enumerate() {
                    sets[k].insert(v);
                }
            }
            let names = ["body", "walk", "face", "tail_phase", "tail_amp", "dy", "head", "breathe", "wiggle/bob", "tilt", "squash", "chonk"];
            let counts: Vec<String> = names.iter().zip(&sets).map(|(n, s)| format!("{n}={}", s.len())).collect();
            eprintln!("unique poses {} | {} | modes {:?}", all.len(), counts.join(" "), modes);
        }
        eprintln!("5 min idle: {misses} misses / {ticks} frames, avg {:?} per tick+render", t0.elapsed() / ticks);
        eprintln!("  (frames, misses) by mode: {by_mode:?}");
        let p = b.pose();
        let t0 = std::time::Instant::now();
        let mut q = p;
        for i in 0..50 {
            q.tail_phase = i as f32 * 0.37;
            q.breathe = (i % 7) as f32 * 0.1;
            cv.clear();
            cat::draw(&mut cv, &q, CAT_CX, GROUND);
        }
        eprintln!("raster miss cost ≈ {:?}", t0.elapsed() / 50);
        // steady state: 30 simulated minutes, misses in the last 5
        let mut b = Brain::bare();
        b.rng = Rng::new(7);
        let mut cv = Canvas::new(W, H, 3);
        let mut now = 4_000_000.0;
        let total = FPS * 60 * 30;
        let mut last5 = 0;
        for i in 0..total {
            now += 1.0 / FPS as f64;
            b.tick(now);
            b.cosmetics();
            if i % 40 == 0 {
                b.pointer = Some((300 + (i as i32 % 900), 300 + (i as i32 % 200)));
            }
            let before = cat::MISSES.load(std::sync::atomic::Ordering::Relaxed);
            b.render(&mut cv, now);
            if i >= total - FPS * 300 {
                last5 += cat::MISSES.load(std::sync::atomic::Ordering::Relaxed) - before;
            }
            b.fx.clear();
        }
        // how much of the canvas changes per frame, and why?
        let mut prev = cv.px.clone();
        let (mut changed, mut frames, mut bboxes) = (0usize, 0usize, Vec::new());
        for _ in 0..200 {
            now += 1.0 / FPS as f64;
            b.tick(now);
            b.cosmetics();
            b.render(&mut cv, now);
            b.fx.clear();
            let (mut x0, mut y0, mut x1, mut y1, mut n) = (usize::MAX, usize::MAX, 0, 0, 0);
            for (i, (a, c)) in prev.iter().zip(&cv.px).enumerate() {
                if a != c {
                    n += 1;
                    let (x, y) = (i % cv.w, i / cv.w);
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
            if n > 0 {
                frames += 1;
                changed += n;
                if bboxes.len() < 12 {
                    bboxes.push(format!("{:?} n={n} box={}x{}@{},{}", b.mode, x1 - x0 + 1, y1 - y0 + 1, x0, y0));
                }
            }
            if frames == 5 {
                // diff mask: changed px red over the frame
                let mut rgba = crate::art::canvas_rgba(&cv, 1, Some([40, 40, 48, 255]));
                for (i, (a, c)) in prev.iter().zip(&cv.px).enumerate() {
                    if a != c {
                        rgba[i * 4..i * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
                    }
                }
                std::fs::write("/tmp/poko-diff.png", crate::art::png(cv.w, cv.h, &rgba)).unwrap();
            }
            prev.clone_from(&cv.px);
        }
        eprintln!("diff: {frames} changed frames, avg {} px changed of {}; {:#?}", changed / frames.max(1), cv.px.len(), bboxes);
        eprintln!("steady state (scale 3): {last5} misses in the last 5 of 30 minutes ({} frames)", FPS * 300);
    }
}

#[cfg(test)]
mod panel_perf {
    use super::*;
    /// `cargo test --release panel_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn panel_speed() {
        let b = Brain::bare();
        for s in [1.0f32, 2.0] {
            let mut ui = crate::ui::Ui::new(PW, PH, s);
            let mut st = PanelState::default();
            for tab in 0..8 {
                st.tab = tab;
                st.hits.clear();
                b.panel_render(&mut ui, &mut st, 1_000_000.0);
                let t0 = std::time::Instant::now();
                for _ in 0..5 {
                    st.hits.clear();
                    b.panel_render(&mut ui, &mut st, 1_000_000.0);
                }
                let real = t0.elapsed() / 5;
                let t0 = std::time::Instant::now();
                for _ in 0..5 {
                    ui.begin(true);
                    b.panel_render(&mut ui, &mut st, 1_000_000.0);
                    ui.begin(false);
                }
                eprintln!("scale {s} tab {tab}: render {real:?}, dry run {:?}", t0.elapsed() / 5);
            }
        }
    }
}

#[cfg(test)]
mod sequencing {
    use super::*;

    /// 8 simulated hours on her own: her days make sense.
    #[test]
    fn behaviour_is_coherent() {
        for seed in [1u64, 7, 42, 99, 1234] {
            let mut b = Brain::bare();
            b.rng = Rng::new(seed);
            b.st.roam = false;
            b.cfg.sabotage = false;
            let mut now = 5_000_000.0;
            let mut last_mode = b.mode;
            let mut sleep_start: Option<f64> = None;
            let mut sleep_info = String::new();
            let mut sleeps: Vec<(f64, f64)> = Vec::new();
            let mut plays_ended: Vec<f64> = Vec::new();
            let ticks = FPS as u64 * 3600 * 8;
            for _ in 0..ticks {
                now += 1.0 / FPS as f64;
                // a human who takes the breaks she asks for, so the nag doesn't run the day
                if b.attn_since.is_some() {
                    b.start_break(now);
                }
                let was_busy = b.busy();
                let had_break = b.break_until.is_some();
                b.tick(now);
                // the break cycle (her job) is allowed to wake her
                let break_event = b.attn_since.is_some() || (had_break && b.break_until.is_none());
                b.cosmetics();
                b.fx.clear();
                if was_busy && !b.busy() {
                    plays_ended.push(now);
                }
                if b.mode != last_mode {
                    if b.mode == Mode::Sleep {
                        sleep_start = Some(now);
                        sleep_info = format!("from {last_mode:?}, planned {:.0} s, energy {:.0}, break {}, focus {}", b.mlen as f32 / FPS as f32, b.st.energy, b.break_until.is_some(), b.focus_until.is_some());
                    } else if last_mode == Mode::Sleep {
                        if let Some(s0) = sleep_start.take() {
                            if break_event {
                                last_mode = b.mode;
                                continue;
                            }
                            if now - s0 < 150.0 {
                                eprintln!("seed {seed}: short sleep {:.0} s ({sleep_info}) -> {:?}, break {} attn {}", now - s0, b.mode, b.break_until.is_some(), b.attn_since.is_some());
                            }
                            sleeps.push((s0, now));
                        }
                    }
                    last_mode = b.mode;
                }
            }
            assert!(!sleeps.is_empty(), "seed {seed}: she naps at some point in 8 hours");
            for (s0, s1) in &sleeps {
                assert!(s1 - s0 >= 150.0, "seed {seed}: a {:.0} s nap is too short", s1 - s0);
            }
            for w in sleeps.windows(2) {
                let awake = w[1].0 - w[0].1;
                assert!(awake >= plan::AWAKE_MIN - 1.0 || b.st.energy < 15.0, "seed {seed}: fell asleep again {awake:.0} s after waking");
            }
            // after a game she rests or grooms before anything else energetic
            let recent: Vec<u8> = b.planner.recent.iter().map(|r| r.0).collect();
            for w in recent.windows(2) {
                assert_ne!(w[0], w[1], "seed {seed}: the same activity twice in a row");
            }
            eprintln!("seed {seed}: {} naps ({:.0}-{:.0} s), {} games", sleeps.len(), sleeps.iter().map(|s| s.1 - s.0).fold(f64::MAX, f64::min), sleeps.iter().map(|s| s.1 - s.0).fold(0.0, f64::max), plays_ended.len());
        }
    }
}

#[cfg(test)]
mod regressions {
    use super::*;

    fn labels(items: &[MenuItem]) -> Vec<String> {
        let mut v = Vec::new();
        for it in items {
            v.push(it.label.clone());
            v.extend(labels(&it.children));
        }
        v
    }

    fn step(b: &mut Brain, secs: f64, now: &mut f64) {
        for _ in 0..(secs * 60.0) as u32 {
            *now += 1.0 / 60.0;
            b.physics(*now);
            if ((*now * FPS as f64) as u64) != (((*now - 1.0 / 60.0) * FPS as f64) as u64) {
                b.tick(*now);
                b.cosmetics();
            }
            b.fx.clear();
        }
    }

    /// Every game can be stopped, from the menu, the chat, and `poko do stop`.
    #[test]
    fn every_game_can_be_stopped() {
        let mut now = 6_000_000.0;
        for a in [Act::Ball, Act::Yarn, Act::Laser, Act::Feather, Act::Fish, Act::ChaseCursor, Act::Box, Act::Catnip] {
            let mut b = Brain::bare();
            b.tick(now); // (a fresh brain's clock starts with its first tick)
            b.pointer = Some((500, 500));
            b.act(a, now);
            step(&mut b, 0.5, &mut now);
            assert!(b.playing(), "{a:?} starts a game");
            let menu = b.menu_tree(now);
            assert_eq!(menu[0].label, "Stop playing", "{a:?}: the menu offers to stop it");
            b.act(menu[0].id.map(|i| b.menu_acts[i]).unwrap(), now);
            assert!(!b.playing() && b.ball.is_none() && !b.yarn, "{a:?} stopped from the menu");
            // and by talking
            b.act(a, now);
            step(&mut b, 0.3, &mut now);
            b.command("stop", now);
            assert!(!b.playing(), "{a:?} stopped by saying stop");
            // and over IPC
            b.act(a, now);
            step(&mut b, 0.3, &mut now);
            b.on_ipc("do stop", now);
            assert!(!b.playing(), "{a:?} stopped by `poko do stop`");
            assert!(!labels(&b.menu_tree(now)).contains(&"Stop playing".to_string()), "no stop item when nothing plays");
        }
    }

    /// She snatches the cursor, carries it, gives it back when caught, and
    /// lets go on her own.
    #[test]
    fn cursor_snatch_lifecycle() {
        let mut b = Brain::bare();
        let mut now = 6_100_000.0;
        b.tick(now);
        let s = b.scale;
        let (fx, fy) = b.feet();
        b.pointer = Some((fx, fy - 20 * s));
        b.act(Act::Snatch, now);
        step(&mut b, 0.5, &mut now);
        assert!(b.cursor_stolen(), "a cursor right next to her gets snatched");
        // catching her gives it back (and a pending break starts)
        b.attn_since = Some(now);
        b.on_down(1, CAT_CX, GROUND - 20, 0, 0, true, now);
        assert!(!b.cursor_stolen(), "catching her returns the cursor");
        assert!(b.break_until.is_some(), "and the break starts");
        // if you don't catch her, she lets go by herself
        b.pointer = Some((fx, fy - 20 * s));
        b.act(Act::Snatch, now);
        step(&mut b, 0.5, &mut now);
        assert!(b.cursor_stolen());
        step(&mut b, 25.0, &mut now);
        assert!(!b.cursor_stolen(), "she never keeps it for long");
        // a cursor she can't reach is grabbed anyway after a while
        b.pointer = Some((fx + 3000, fy - 900));
        b.act(Act::Snatch, now);
        step(&mut b, 10.0, &mut now);
        assert!(b.cursor_stolen() || !b.busy(), "the hunt doesn't go on forever");
    }

    /// Packs: locked ones can't be worn; unlocks follow the rules; forged
    /// supporter codes are rejected.
    #[test]
    fn outfit_packs_and_unlocks() {
        let mut b = Brain::bare();
        b.st.xp = 0.0;
        b.st.total_breaks = 0;
        b.st.tasks_done = 0;
        b.st.games_played = 0;
        assert!(b.pack_unlocked(4), "streetwear is the starter pack");
        assert!(!b.pack_unlocked(16), "hazmat needs a high bond level");
        b.wear_pack(16);
        assert_eq!(b.pack_now(), 0, "a locked pack isn't worn");
        b.wear_pack(4);
        assert_eq!(b.pack_now(), 4);
        assert_eq!(b.pose().pack, 4, "her pose wears it");
        b.st.total_breaks = 20;
        assert!(b.pack_unlocked(5), "20 breaks unlock the cosmic wizard");
        b.st.tasks_done = 3;
        assert!(b.pack_unlocked(2), "3 tasks unlock the hacker hoodie");
        b.st.supporter = "POKO-cG9rby1zdXBwb3J0ZXI6MTpFdmU.AAAA".into();
        assert!(!b.is_supporter(), "a forged code unlocks nothing");
        assert!(!b.pack_unlocked(16));
        // the menu lists all 16, locked ones with their unlock hint
        let menu = b.menu_tree(b.now);
        let all = labels(&menu);
        assert!(all.iter().any(|l| l == "No pack"));
        assert_eq!(all.iter().filter(|l| crate::cat::packs::PACKS.iter().any(|(_, n)| l.ends_with(n))).count(), 16);
        assert!(all.iter().any(|l| l == "Unlock all: support Poko ♥"), "the support link is offered");
        b.wear_pack(0);
        assert_eq!(b.pack_now(), 0);
    }

    /// A stale ✓ (from an older question) can't approve the current step.
    #[test]
    fn stale_confirm_buttons_do_nothing() {
        let mut b = Brain::bare();
        let (tx, _rx) = std::sync::mpsc::channel();
        let (ctx, crx) = std::sync::mpsc::channel();
        b.powers.handle = Some(crate::agent::AgentHandle { rx: _rx, tx: ctx, cancel: Default::default() });
        let _ = tx;
        b.powers.confirm = Some((2, "write ~/x".into()));
        b.bubble_act = Some((talk::BubbleAct::AgentOk(1), b.t + 100));
        b.bubble_click(b.now);
        assert!(b.powers.confirm.is_some(), "the old bubble didn't approve the new question");
        assert!(crx.try_recv().is_err());
        b.bubble_act = Some((talk::BubbleAct::AgentOk(2), b.t + 100));
        b.bubble_click(b.now);
        assert!(b.powers.confirm.is_none());
        assert!(matches!(crx.try_recv(), Ok(crate::agent::AgentCmd::Confirm { id: 2, ok: true })));
    }

    /// "What's on my screen?" is the consent: the screen look isn't asked again,
    /// but other tier-1 steps (and unrelated chats) still are.
    #[test]
    fn asking_about_the_screen_is_consent() {
        let mut b = Brain::bare();
        let now = b.now;
        let screen = crate::agent::tools::describe("look_at_screen", &serde_json::json!({}));
        b.chat_push(false, "What's on my screen?", false);
        b.external_confirm((1 << 40) + 1, &screen, now);
        assert!(b.powers.confirm.is_none(), "auto-approved");
        assert!(b.fx.iter().any(|f| matches!(f, Fx::ConfirmReply(id, true) if *id == (1 << 40) + 1)));
        b.external_confirm((1 << 40) + 2, "run `rm -rf ~/x`", now);
        assert!(b.powers.confirm.is_some(), "a shell command still asks");
        b.powers.confirm = None;
        b.chat_push(false, "tell me a joke", false);
        b.external_confirm((1 << 40) + 3, &screen, now);
        assert!(b.powers.confirm.is_some(), "no screen talk, so she asks first");
    }

    /// Agent pet actions reach the pet (notify, remind, remember).
    #[test]
    fn agent_pet_actions() {
        let mut b = Brain::bare();
        let now = b.now;
        b.on_agent(crate::agent::AgentEv::Pet(crate::agent::PetAct::Notify("build done".into())), now);
        assert!(b.fx.iter().any(|f| matches!(f, Fx::Notify(m) if m == "build done")));
        b.on_agent(crate::agent::AgentEv::Pet(crate::agent::PetAct::Remind { in_secs: 60.0, what: "stretch".into() }), now);
        assert!(b.st.reminders.iter().any(|r| r.1 == "stretch"));
        b.on_agent(crate::agent::AgentEv::Pet(crate::agent::PetAct::Remember("likes tea".into())), now);
        assert!(b.st.notes.iter().any(|n| n.1 == "likes tea"));
        b.on_agent(crate::agent::AgentEv::Pet(crate::agent::PetAct::Forget("tea".into())), now);
        assert!(!b.st.notes.iter().any(|n| n.1 == "likes tea"));
    }

    /// The menu shows your actual chat shortcut.
    #[test]
    fn menu_shows_the_chat_shortcut() {
        let mut b = Brain::bare();
        b.cfg.chat_key = "alt+space".into();
        let menu = b.menu_tree(b.now);
        let ask = menu.iter().find(|m| m.label == "Ask Poko…").unwrap();
        assert!(ask.hint.contains("Space") && (ask.hint.contains("Alt") || ask.hint.contains('⌥')), "{}", ask.hint);
    }
}
