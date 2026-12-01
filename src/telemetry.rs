//! Hardware empathy: CPU temperature, battery, and a rogue-process radar.
//! Linux reads /proc and /sys directly (no subprocess); macOS asks pmset/ps.
//! Polled every few seconds, never in the render loop.

use std::collections::HashMap;
use std::process::{Command, Stdio};

#[derive(Default, Clone, Debug)]
pub struct Snapshot {
    pub temp_c: Option<f32>,
    pub battery: Option<(u32, bool)>, // (percent, charging/plugged)
    pub rogue: Option<(u32, String, f32)>, // pid, name, cpu%
}

pub struct Telemetry {
    prev_total: u64,
    prev_proc: HashMap<u32, u64>,
    hot_since: HashMap<u32, f64>,
    uid: Option<u32>,
    allow: Vec<&'static str>,
    pub ignored: Vec<u32>,
    last_batt: f64,
    batt: Option<(u32, bool)>,
}

const ALLOW: &[&str] = &[
    "cargo", "rustc", "cc1", "cc1plus", "clang", "gcc", "g++", "ld", "lld", "mold", "make", "ninja", "cmake", "go", "javac",
    "node", "tsc", "esbuild", "webpack", "firefox", "chrome", "chromium", "brave", "Web Content", "Isolated Web Co",
    "ffmpeg", "blender", "steam", "obs", "Xorg", "Xwayland", "gnome-shell", "kwin_wayland", "poko",
];

impl Telemetry {
    pub fn new() -> Telemetry {
        let uid = std::fs::read_to_string("/proc/self/status").ok().and_then(|s| {
            s.lines().find(|l| l.starts_with("Uid:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse().ok())
        });
        Telemetry {
            prev_total: 0,
            prev_proc: HashMap::new(),
            hot_since: HashMap::new(),
            uid,
            allow: ALLOW.to_vec(),
            ignored: Vec::new(),
            last_batt: -1e9,
            batt: None,
        }
    }

    pub fn poll(&mut self, now: f64) -> Snapshot {
        if cfg!(target_os = "macos") {
            return self.poll_mac(now);
        }
        Snapshot { temp_c: temp(), battery: battery(), rogue: self.rogue_linux(now) }
    }

    fn rogue_linux(&mut self, now: f64) -> Option<(u32, String, f32)> {
        let stat = std::fs::read_to_string("/proc/stat").ok()?;
        let total: u64 = stat.lines().next()?.split_whitespace().skip(1).filter_map(|v| v.parse::<u64>().ok()).sum();
        let ncpu = stat.lines().filter(|l| l.starts_with("cpu") && !l.starts_with("cpu ")).count().max(1) as f32;
        let dt = total.saturating_sub(self.prev_total);
        self.prev_total = total;
        let mut cur = HashMap::new();
        let mut worst: Option<(u32, String, f32)> = None;
        for e in std::fs::read_dir("/proc").ok()?.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
            if let Some(uid) = self.uid {
                // only the user's own processes
                let Ok(md) = std::fs::metadata(e.path()) else { continue };
                use std::os::unix::fs::MetadataExt;
                if md.uid() != uid {
                    continue;
                }
            }
            let Ok(s) = std::fs::read_to_string(e.path().join("stat")) else { continue };
            let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) else { continue };
            let name = s[a + 1..b].to_string();
            let f: Vec<&str> = s[b + 2..].split_whitespace().collect();
            if f.len() < 13 {
                continue;
            }
            let t = f[11].parse::<u64>().unwrap_or(0) + f[12].parse::<u64>().unwrap_or(0);
            cur.insert(pid, t);
            if dt == 0 {
                continue;
            }
            if let Some(&p) = self.prev_proc.get(&pid) {
                // % of one core
                let pct = (t.saturating_sub(p)) as f32 / dt as f32 * ncpu * 100.0;
                self.track(pid, name, pct, now, &mut worst);
            }
        }
        self.prev_proc = cur;
        self.hot_since.retain(|p, _| self.prev_proc.contains_key(p));
        worst
    }

    fn track(&mut self, pid: u32, name: String, pct: f32, now: f64, worst: &mut Option<(u32, String, f32)>) {
        if pct > 95.0 && !self.allow.iter().any(|a| name.starts_with(a)) && !self.ignored.contains(&pid) {
            let since = *self.hot_since.entry(pid).or_insert(now);
            if now - since > 120.0 && worst.as_ref().map(|w| pct > w.2).unwrap_or(true) {
                *worst = Some((pid, name, pct));
            }
        } else {
            self.hot_since.remove(&pid);
        }
    }

    fn poll_mac(&mut self, now: f64) -> Snapshot {
        if now - self.last_batt > 60.0 {
            self.last_batt = now;
            self.batt = Command::new("pmset").args(["-g", "batt"]).stderr(Stdio::null()).output().ok().and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout).to_string();
                let pct = s.split('%').next()?.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
                Some((pct, s.contains("AC Power") || s.contains("charging;") || s.contains("charged")))
            });
        }
        let mut worst = None;
        if let Ok(o) = Command::new("ps").args(["-Aceo", "pid=,pcpu=,uid=,comm="]).stderr(Stdio::null()).output() {
            let me = unsafe_uid();
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                if f.len() < 4 {
                    continue;
                }
                let (Ok(pid), Ok(pct), Ok(uid)) = (f[0].parse::<u32>(), f[1].parse::<f32>(), f[2].parse::<u32>()) else { continue };
                if Some(uid) != me {
                    continue;
                }
                self.track(pid, f[3..].join(" "), pct, now, &mut worst);
            }
        }
        Snapshot { temp_c: None, battery: self.batt, rogue: worst }
    }
}

fn unsafe_uid() -> Option<u32> {
    std::env::var("UID").ok().and_then(|u| u.parse().ok()).or_else(|| {
        Command::new("id").arg("-u").output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
    })
}

fn temp() -> Option<f32> {
    let mut best: Option<f32> = None;
    for e in std::fs::read_dir("/sys/class/thermal").ok()?.flatten() {
        let p = e.path();
        if !p.file_name()?.to_string_lossy().starts_with("thermal_zone") {
            continue;
        }
        let ty = std::fs::read_to_string(p.join("type")).unwrap_or_default().to_lowercase();
        if !(ty.contains("pkg") || ty.contains("cpu") || ty.contains("x86") || ty.contains("acpitz") || ty.contains("k10") || ty.contains("soc")) {
            continue;
        }
        if let Some(v) = std::fs::read_to_string(p.join("temp")).ok().and_then(|s| s.trim().parse::<f32>().ok()) {
            let c = v / 1000.0;
            if c > 0.0 && c < 130.0 {
                best = Some(best.map_or(c, |b: f32| b.max(c)));
            }
        }
    }
    best
}

fn battery() -> Option<(u32, bool)> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let p = e.path();
        let ty = std::fs::read_to_string(p.join("type")).unwrap_or_default();
        if ty.trim() != "Battery" {
            continue;
        }
        let cap: u32 = std::fs::read_to_string(p.join("capacity")).ok()?.trim().parse().ok()?;
        let status = std::fs::read_to_string(p.join("status")).unwrap_or_default();
        let plugged = !status.trim().eq_ignore_ascii_case("Discharging");
        return Some((cap, plugged));
    }
    None
}
