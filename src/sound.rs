//! Procedurally synthesised cat noises, written once as tiny WAVs and played
//! through the OS's own player (afplay / pw-play / paplay / aplay), so Poko
//! never links an audio stack or keeps one in memory.

use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Snd {
    Meow,
    Mew,
    Chirp,
    Hiss,
    Purr,
    Chatter,
    Sneeze,
}

const SR: u32 = 22050;

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn env(t: f32, attack: f32, release: f32) -> f32 {
    (t / attack).min(1.0) * ((1.0 - t) / release).clamp(0.0, 1.0)
}

/// A "meow": pitch rises then falls, brightness (formant) opens then closes.
fn meow(dur: f32, f_lo: f32, f_hi: f32) -> Vec<f32> {
    let n = (SR as f32 * dur) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let contour = (PI * (t * 1.15).min(1.0)).sin().powf(0.8);
        let f0 = f_lo + (f_hi - f_lo) * contour - 60.0 * t + 8.0 * (t * 38.0).sin();
        ph += 2.0 * PI * f0 / SR as f32;
        let b = 0.25 + 0.75 * (PI * t).sin(); // "m-e-o-w" brightness
        let s = ph.sin()
            + 0.55 * b * (2.0 * ph).sin()
            + 0.42 * b * (3.0 * ph).sin()
            + 0.28 * b * b * (4.0 * ph).sin()
            + 0.16 * b * b * (5.0 * ph).sin();
        out.push(s * env(t, 0.08, 0.3));
    }
    out
}

fn chirp() -> Vec<f32> {
    let n = (SR as f32 * 0.24) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let f0 = 620.0 + 420.0 * t;
        ph += 2.0 * PI * f0 / SR as f32;
        let trill = 0.6 + 0.4 * (2.0 * PI * 28.0 * t * 0.24).sin();
        let s = ph.sin() + 0.4 * (2.0 * ph).sin() + 0.2 * (3.0 * ph).sin();
        out.push(s * trill * env(t, 0.1, 0.35));
    }
    out
}

fn hiss() -> Vec<f32> {
    let n = (SR as f32 * 0.75) as usize;
    let mut nz = Noise(0x1234_5678);
    let mut out = Vec::with_capacity(n);
    let (mut prev, mut lp) = (0.0f32, 0.0f32);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let x = nz.next();
        let hp = x - prev; // high-pass: airy
        prev = x;
        lp += (hp - lp) * 0.6; // tame the very top
        out.push(lp * env(t, 0.04, 0.45) * 0.9);
    }
    out
}

fn purr() -> Vec<f32> {
    let n = (SR as f32 * 1.3) as usize;
    let mut nz = Noise(0x9e37_79b9);
    let mut out = Vec::with_capacity(n);
    let mut lp = 0.0f32;
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        lp += (nz.next() - lp) * 0.08;
        ph += 2.0 * PI * 95.0 / SR as f32;
        let am = (0.5 + 0.5 * (2.0 * PI * 24.0 * i as f32 / SR as f32).sin()).powi(3);
        let s = (lp * 3.0 + 0.6 * ph.sin() + 0.3 * (2.0 * ph).sin()) * am;
        out.push(s * env(t, 0.15, 0.3));
    }
    out
}

fn chatter() -> Vec<f32> {
    // "ek-ek-ek-ek": the noise cats make watching birds
    let mut out = Vec::new();
    for k in 0..5 {
        let mut c = meow(0.07, 900.0 + k as f32 * 40.0, 1300.0);
        out.append(&mut c);
        out.extend(std::iter::repeat(0.0).take((SR as f32 * 0.05) as usize));
    }
    out
}

fn sneeze() -> Vec<f32> {
    let n = (SR as f32 * 0.35) as usize;
    let mut nz = Noise(0x2545_f491);
    let mut out = Vec::with_capacity(n);
    let mut lp = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let x = nz.next();
        lp += (x - lp) * (0.15 + 0.7 * t);
        let tone = (2.0 * PI * (700.0 - 300.0 * t) * i as f32 / SR as f32).sin() * 0.3 * (1.0 - t);
        out.push((lp + tone) * env(t, 0.02, 0.6));
    }
    out
}

fn bark(dur: f32, f_hi: f32, f_lo: f32) -> Vec<f32> {
    let n = (SR as f32 * dur) as usize;
    let mut nz = Noise(0x0bad_cafe);
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let f0 = f_lo + (f_hi - f_lo) * (1.0 - t).powi(2);
        ph += 2.0 * PI * f0 / SR as f32;
        let mut v = 0.0;
        for h in 1..8 {
            v += (h as f32 * ph).sin() / h as f32 * if h > 2 { 1.0 - t } else { 1.0 };
        }
        out.push((v + nz.next() * 0.35 * (1.0 - t)) * env(t, 0.03, 0.6));
    }
    out
}

fn growl() -> Vec<f32> {
    let n = (SR as f32 * 0.9) as usize;
    let mut nz = Noise(0x1ee7_c0de);
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let f0 = 95.0 + 12.0 * (t * 40.0).sin() + nz.next() * 6.0;
        ph += 2.0 * PI * f0 / SR as f32;
        let am = 0.6 + 0.4 * (2.0 * PI * 31.0 * i as f32 / SR as f32).sin();
        let mut v = 0.0;
        for h in 1..9 {
            v += (h as f32 * ph).sin() / h as f32;
        }
        out.push((v * am + nz.next() * 0.25) * env(t, 0.08, 0.25));
    }
    out
}

fn pant() -> Vec<f32> {
    let mut out = Vec::new();
    let mut nz = Noise(0x5eed_1234);
    for k in 0..4 {
        let n = (SR as f32 * 0.13) as usize;
        let mut lp = 0.0f32;
        for i in 0..n {
            let t = i as f32 / n as f32;
            lp += (nz.next() - lp) * if k % 2 == 0 { 0.35 } else { 0.2 };
            out.push(lp * 1.6 * env(t, 0.2, 0.5));
        }
        out.extend(std::iter::repeat(0.0).take((SR as f32 * 0.07) as usize));
    }
    out
}

fn synth_dog(s: Snd) -> Vec<f32> {
    let gap = |o: &mut Vec<f32>, secs: f32| o.extend(std::iter::repeat(0.0).take((SR as f32 * secs) as usize));
    match s {
        Snd::Meow => {
            let mut o = bark(0.17, 430.0, 220.0);
            gap(&mut o, 0.12);
            o.extend(bark(0.17, 460.0, 230.0));
            o
        }
        Snd::Mew => bark(0.11, 900.0, 600.0),
        Snd::Chirp => bark(0.14, 300.0, 180.0),
        Snd::Hiss => growl(),
        Snd::Purr => pant(),
        Snd::Chatter => {
            let mut o = Vec::new();
            for _ in 0..3 {
                o.extend(bark(0.08, 1000.0, 700.0));
                gap(&mut o, 0.06);
            }
            o
        }
        Snd::Sneeze => sneeze(),
    }
}

fn synth(s: Snd) -> Vec<f32> {
    match s {
        Snd::Meow => meow(0.55, 470.0, 860.0),
        Snd::Mew => meow(0.28, 700.0, 1150.0),
        Snd::Chirp => chirp(),
        Snd::Hiss => hiss(),
        Snd::Purr => purr(),
        Snd::Chatter => chatter(),
        Snd::Sneeze => sneeze(),
    }
}

fn write_wav(path: &Path, samples: &[f32], vol: f32) -> std::io::Result<()> {
    let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs())).max(1e-6);
    let g = 0.9 * vol / peak * 32767.0;
    let data_len = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&SR.to_le_bytes());
    b.extend_from_slice(&(SR * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for &x in samples {
        b.extend_from_slice(&((x * g).clamp(-32767.0, 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b)
}

pub fn which(cmd: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(cmd)).find(|p| p.is_file())
}

pub struct Sounds {
    dir: PathBuf,
    player: Option<(PathBuf, Vec<&'static str>)>,
    children: Vec<Child>,
    vol: u32,
    noise: Option<Child>,
    noise_on: bool,
}

/// 30 s of brown noise + soft rain, looped by re-spawning the player.
fn focus_noise() -> Vec<f32> {
    let n = (SR as f32 * 30.0) as usize;
    let mut nz = Noise(0x1357_9bdf);
    let mut out = Vec::with_capacity(n);
    let (mut brown, mut rain_lp) = (0.0f32, 0.0f32);
    for i in 0..n {
        let w = nz.next();
        brown = (brown + w * 0.02).clamp(-1.0, 1.0) * 0.998;
        let x = nz.next();
        rain_lp += (x - rain_lp) * 0.5;
        let drop = if nz.next() > 0.9993 { nz.next() * 0.8 } else { 0.0 };
        // fade the loop edges so the restart doesn't click
        let t = i as f32 / n as f32;
        let edge = (t / 0.01).min(1.0) * ((1.0 - t) / 0.01).min(1.0);
        out.push((brown * 2.2 + (x - rain_lp) * 0.12 + drop) * edge);
    }
    out
}

impl Sounds {
    pub fn new(dir: PathBuf, volume: u32) -> Sounds {
        let _ = std::fs::create_dir_all(&dir);
        let player = if cfg!(target_os = "macos") {
            which("afplay").map(|p| (p, vec![]))
        } else {
            which("pw-play")
                .map(|p| (p, vec![]))
                .or_else(|| which("paplay").map(|p| (p, vec![])))
                .or_else(|| which("aplay").map(|p| (p, vec!["-q"])))
        };
        Sounds { dir, player, children: Vec::new(), vol: volume, noise: None, noise_on: false }
    }

    fn file(&self, s: Snd, dog: bool) -> PathBuf {
        self.dir.join(format!("{}{:?}-v{}.wav", if dog { "dog-" } else { "" }, s, self.vol).to_lowercase())
    }

    pub fn play(&mut self, s: Snd, dog: bool) {
        self.reap();
        if self.children.len() > 2 || self.vol == 0 {
            return;
        }
        let Some((player, args)) = &self.player else { return };
        let f = self.file(s, dog);
        let samples = if dog { synth_dog(s) } else { synth(s) };
        if !f.exists() && write_wav(&f, &samples, self.vol as f32 / 100.0).is_err() {
            return;
        }
        if let Ok(c) = Command::new(player)
            .args(args)
            .arg(&f)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.children.push(c);
        }
    }

    pub fn reap(&mut self) {
        self.children.retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_)) | Err(_)));
        let finished = self.noise.as_mut().map(|c| matches!(c.try_wait(), Ok(Some(_)) | Err(_))).unwrap_or(true);
        if finished {
            self.noise = None;
            if self.noise_on {
                self.spawn_noise();
            }
        }
    }

    pub fn set_noise(&mut self, on: bool) -> bool {
        self.noise_on = on;
        if !on {
            if let Some(mut c) = self.noise.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            return true;
        }
        if self.noise.is_none() {
            self.spawn_noise();
        }
        self.noise.is_some()
    }

    fn spawn_noise(&mut self) {
        let Some((player, args)) = &self.player else { return };
        let f = self.dir.join(format!("focus-noise-v{}.wav", self.vol));
        if !f.exists() && write_wav(&f, &focus_noise(), (self.vol as f32 / 100.0) * 0.6).is_err() {
            return;
        }
        self.noise = Command::new(player)
            .args(args)
            .arg(&f)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
    }
}

pub fn notify(msg: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        let esc = msg.replace('\\', "").replace('"', "'");
        let mut c = Command::new("osascript");
        c.arg("-e").arg(format!("display notification \"{esc}\" with title \"Poko\" sound name \"Purr\""));
        c
    } else {
        if which("notify-send").is_none() {
            return;
        }
        let mut c = Command::new("notify-send");
        c.args(["-a", "Poko", "-u", "normal", "Poko =^.^="]).arg(msg);
        c
    };
    if let Ok(mut child) = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        // reap in the background so no zombie is left behind
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
