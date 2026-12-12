//! More of Poko's hands: things that reach into your desktop and keep going
//! after the chat ends. Watchers ("tell me when…"), schedules ("every
//! weekday at 9…"), media and volume, system settings, windows, downloads
//! and bulk renames (undoable).

use super::llm::ToolSpec;
use super::tools::{expand, push_undo, sh, short_path, text, which, Ctx};
use super::{AgentEv, PetAct};
use serde_json::{json, Value};
use std::time::Duration;

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

pub fn specs() -> Vec<ToolSpec> {
    let t = |name, description, schema, tier| ToolSpec { name, description, schema, tier };
    vec![
        t(
            "watch",
            "Keep an eye on something and tell the user when it happens, even after this chat ends: runs a shell check command every few minutes (e.g. `curl -s -o /dev/null -w '%{http_code}' https://site/health`, `test -f ~/Downloads/report.pdf`, `gh run list -L1 --json status -q '.[0].status'`, a price scrape) and fires when its output changes / it succeeds / it fails / the output contains or lacks a text. She notifies, says it, and animates.",
            obj(
                json!({
                    "label": {"type": "string", "description": "short name, e.g. 'prod health'"},
                    "command": {"type": "string"},
                    "every_minutes": {"type": "number", "description": "1 to 1440, default 5"},
                    "until": {"type": "string", "enum": ["changes", "succeeds", "fails", "contains", "lacks"]},
                    "match": {"type": "string", "description": "text for contains/lacks"},
                    "message": {"type": "string", "description": "what to tell the user when it fires"},
                    "repeat": {"type": "boolean", "description": "keep watching after it fires (default false)"}
                }),
                &["label", "command", "until"],
            ),
            1,
        ),
        t(
            "schedule",
            "Make Poko do something on a schedule, even after this chat ends: at a local time on chosen days she runs the prompt as if the user asked it (e.g. a morning brief, 'check my disk', 'remind me to stand up and stretch').",
            obj(
                json!({
                    "label": {"type": "string"},
                    "at": {"type": "string", "description": "24h local time HH:MM"},
                    "days": {"type": "string", "description": "daily | weekdays | weekends | comma list like mon,wed,fri"},
                    "prompt": {"type": "string", "description": "what she should do then, as an instruction to herself"}
                }),
                &["label", "at", "prompt"],
            ),
            0,
        ),
        t("list_watches", "List the watchers and schedules Poko is running.", obj(json!({}), &[]), 0),
        t("stop_watch", "Stop watchers/schedules whose label contains this text ('all' stops every one).", obj(json!({ "label": {"type": "string"} }), &["label"]), 0),
        t(
            "media",
            "Control music/video players and the volume: play, pause, toggle, next, previous, status (what's playing), set_volume (level 0-100), volume_up, volume_down, mute.",
            obj(json!({ "action": {"type": "string", "enum": ["play", "pause", "toggle", "next", "previous", "status", "set_volume", "volume_up", "volume_down", "mute"]}, "level": {"type": "integer"} }), &["action"]),
            0,
        ),
        t(
            "system_setting",
            "Change a system setting: wifi, bluetooth, dark_mode, do_not_disturb (value on/off/toggle), or brightness (value 0-100).",
            obj(json!({ "setting": {"type": "string", "enum": ["wifi", "bluetooth", "dark_mode", "do_not_disturb", "brightness"]}, "value": {"type": "string"} }), &["setting", "value"]),
            1,
        ),
        t(
            "windows",
            "The user's open windows: list them, or focus / minimize the one whose title contains `name`.",
            obj(json!({ "action": {"type": "string", "enum": ["list", "focus", "minimize"]}, "name": {"type": "string"} }), &["action"]),
            0,
        ),
        t(
            "download",
            "Download a file from a URL into a folder (default ~/Downloads). Returns the saved path and size.",
            obj(json!({ "url": {"type": "string"}, "folder": {"type": "string"}, "name": {"type": "string", "description": "file name (default: from the URL)"} }), &["url"]),
            1,
        ),
        t(
            "rename_many",
            "Rename many files in one folder at once: replace `find` with `replace` in every file name that contains it (case-sensitive; empty `find` + `prefix` adds a prefix). Set dry_run to preview. One `undo` puts them all back.",
            obj(
                json!({
                    "folder": {"type": "string"},
                    "find": {"type": "string"},
                    "replace": {"type": "string"},
                    "prefix": {"type": "string"},
                    "dry_run": {"type": "boolean"}
                }),
                &["folder"],
            ),
            1,
        ),
    ]
}

pub fn describe(name: &str, i: &Value) -> Option<String> {
    Some(match name {
        "watch" => format!(
            "watch “{}”: run `{}` every {} min until it {}",
            s(i, "label"),
            clip(s(i, "command"), 60),
            i["every_minutes"].as_f64().unwrap_or(5.0),
            match s(i, "until") {
                "contains" => format!("shows “{}”", s(i, "match")),
                "lacks" => format!("stops showing “{}”", s(i, "match")),
                u => u.to_string(),
            }
        ),
        "system_setting" => format!("set {} → {}", s(i, "setting").replace('_', " "), s(i, "value")),
        "download" => format!("download {} into {}", clip(s(i, "url"), 60), short_path(&expand(if s(i, "folder").is_empty() { "~/Downloads" } else { s(i, "folder") }))),
        "rename_many" => format!(
            "rename files in {}{}",
            short_path(&expand(s(i, "folder"))),
            if s(i, "find").is_empty() { format!(" (add “{}”)", s(i, "prefix")) } else { format!(" (“{}” → “{}”)", s(i, "find"), s(i, "replace")) }
        ),
        _ => return None,
    })
}

pub fn status(name: &str) -> Option<(String, &'static str)> {
    Some(match name {
        "watch" | "schedule" => ("👀 setting up a watch…".into(), "think"),
        "media" => ("🎵 fiddling with the music…".into(), "type"),
        "system_setting" => ("🔧 flipping a switch…".into(), "type"),
        "windows" => ("🪟 looking at ur windows…".into(), "search"),
        "download" => ("📥 fetching it…".into(), "type"),
        "rename_many" => ("🏷 renaming…".into(), "type"),
        _ => return None,
    })
}

fn clip(t: &str, n: usize) -> String {
    if t.chars().count() <= n {
        t.into()
    } else {
        format!("{}…", t.chars().take(n).collect::<String>())
    }
}

fn run_sh(cmd: &str, ctx: &Ctx) -> Result<(i32, String), String> {
    sh(cmd, None, Duration::from_secs(30), ctx.cancel)
}

/// `days` → weekday mask (bit 0 = Monday).
pub fn day_mask(days: &str) -> Option<u8> {
    let d = days.trim().to_lowercase();
    Some(match d.as_str() {
        "" | "daily" | "every day" | "everyday" | "all" => 0x7f,
        "weekdays" | "workdays" => 0x1f,
        "weekends" | "weekend" => 0x60,
        _ => {
            let mut m = 0u8;
            for part in d.split([',', ' ']).filter(|p| !p.is_empty()) {
                let i = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().position(|w| part.starts_with(w))?;
                m |= 1 << i;
            }
            if m == 0 {
                return None;
            }
            m
        }
    })
}

/// "07:30" → minutes after midnight.
pub fn hhmm(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Where the watchers live (the pet writes it; tools read it).
pub fn watches_file() -> std::path::PathBuf {
    if cfg!(test) {
        std::env::temp_dir().join(format!("poko-test-watches-{}.jsonl", std::process::id()))
    } else {
        crate::store::config_dir().join("watches.jsonl")
    }
}

pub fn run(name: &str, i: &Value, ctx: &Ctx) -> Option<Result<Vec<Value>, String>> {
    Some(match name {
        "watch" => (|| {
            let until = s(i, "until");
            if matches!(until, "contains" | "lacks") && s(i, "match").is_empty() {
                return Err("contains/lacks need `match`".into());
            }
            if s(i, "command").trim().is_empty() {
                return Err("command is empty".into());
            }
            let every = i["every_minutes"].as_f64().unwrap_or(5.0).clamp(1.0, 1440.0);
            let w = json!({
                "kind": "check", "label": s(i, "label"), "command": s(i, "command"), "every_min": every,
                "until": until, "match": s(i, "match"), "message": s(i, "message"), "repeat": i["repeat"] == true,
            });
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Watch(w)));
            Ok(text(format!("watching “{}” every {every} min", s(i, "label"))))
        })(),
        "schedule" => (|| {
            let at = hhmm(s(i, "at")).ok_or("`at` must be HH:MM (24h)")?;
            let days = day_mask(s(i, "days")).ok_or("`days`: daily, weekdays, weekends or e.g. mon,wed")?;
            let w = json!({ "kind": "daily", "label": s(i, "label"), "at_min": at, "days": days, "prompt": s(i, "prompt") });
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Watch(w)));
            Ok(text(format!("scheduled “{}” at {}", s(i, "label"), s(i, "at"))))
        })(),
        "list_watches" => {
            let t = std::fs::read_to_string(watches_file()).unwrap_or_default();
            let lines: Vec<String> = t
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .map(|w| {
                    if w["kind"] == "daily" {
                        let m = w["at_min"].as_u64().unwrap_or(0);
                        format!("⏰ {} at {:02}:{:02}: {}", s(&w, "label"), m / 60, m % 60, clip(s(&w, "prompt"), 80))
                    } else {
                        format!("👀 {} every {} min until it {}: `{}`", s(&w, "label"), w["every_min"], s(&w, "until"), clip(s(&w, "command"), 80))
                    }
                })
                .collect();
            Ok(text(if lines.is_empty() { "no watchers or schedules".to_string() } else { lines.join("\n") }))
        }
        "stop_watch" => {
            let _ = ctx.ev.send(AgentEv::Pet(PetAct::Unwatch(s(i, "label").to_string())));
            Ok(text(format!("stopped watches matching “{}”", s(i, "label"))))
        }
        "media" => media(s(i, "action"), i["level"].as_i64(), ctx),
        "system_setting" => setting(s(i, "setting"), s(i, "value"), ctx),
        "windows" => windows(s(i, "action"), s(i, "name"), ctx),
        "download" => (|| {
            let url = s(i, "url");
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err("only http(s) URLs".into());
            }
            let dir = expand(if s(i, "folder").is_empty() { "~/Downloads" } else { s(i, "folder") });
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let from_url = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            let mut name = if !s(i, "name").is_empty() { s(i, "name").to_string() } else if from_url.is_empty() { "download".into() } else { from_url };
            name = name.replace(['/', '\\'], "_");
            let mut p = dir.join(&name);
            let mut n = 2;
            while p.exists() {
                p = dir.join(format!("{n}-{name}"));
                n += 1;
            }
            let cmd = format!("curl -fsSL --max-time 900 -o {} {}", super::tools::shell_quote(&p.to_string_lossy()), super::tools::shell_quote(url));
            let (code, out) = sh(&cmd, None, Duration::from_secs(910), ctx.cancel)?;
            if code != 0 {
                let _ = std::fs::remove_file(&p);
                return Err(format!("download failed ({code}): {}", out.trim()));
            }
            push_undo(&format!("write\t{}\t", p.display()));
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Ok(text(format!("saved {} ({} KB)", short_path(&p), size / 1024)))
        })(),
        "rename_many" => rename_many(i),
        _ => return None,
    })
}

fn rename_many(i: &Value) -> Result<Vec<Value>, String> {
    let dir = expand(s(i, "folder"));
    let (find, rep, prefix) = (s(i, "find"), s(i, "replace"), s(i, "prefix"));
    if find.is_empty() && prefix.is_empty() {
        return Err("give `find` (and `replace`) or a `prefix`".into());
    }
    let mut plan = Vec::new();
    let mut names: Vec<String> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with('.')).collect();
    names.sort();
    for n in names {
        let new = if find.is_empty() {
            format!("{prefix}{n}")
        } else if n.contains(find) {
            format!("{prefix}{}", n.replace(find, rep))
        } else {
            continue;
        };
        if new != n && !new.is_empty() && !new.contains('/') {
            plan.push((n, new));
        }
    }
    if plan.is_empty() {
        return Ok(text("no file names match"));
    }
    let preview: Vec<String> = plan.iter().take(30).map(|(a, b)| format!("{a} → {b}")).collect();
    if i["dry_run"] == true {
        return Ok(text(format!("{} files would be renamed:\n{}", plan.len(), preview.join("\n"))));
    }
    let mut done = 0;
    for (a, b) in &plan {
        let (from, to) = (dir.join(a), dir.join(b));
        if to.exists() {
            continue;
        }
        if std::fs::rename(&from, &to).is_ok() {
            push_undo(&format!("move\t{}\t{}", from.display(), to.display()));
            done += 1;
        }
    }
    // one undo puts the whole batch back
    push_undo(&format!("group\t{done}"));
    Ok(text(format!("renamed {done} files:\n{}", preview.join("\n"))))
}

fn media(action: &str, level: Option<i64>, ctx: &Ctx) -> Result<Vec<Value>, String> {
    let mac = cfg!(target_os = "macos");
    let cmd = match action {
        "set_volume" | "volume_up" | "volume_down" | "mute" => {
            let lv = level.unwrap_or(50).clamp(0, 100);
            if mac {
                match action {
                    "set_volume" => format!("osascript -e 'set volume output volume {lv}'"),
                    "volume_up" => "osascript -e 'set volume output volume ((output volume of (get volume settings)) + 10)'".into(),
                    "volume_down" => "osascript -e 'set volume output volume ((output volume of (get volume settings)) - 10)'".into(),
                    _ => "osascript -e 'set volume output muted (not (output muted of (get volume settings)))'".into(),
                }
            } else if which("wpctl") {
                match action {
                    "set_volume" => format!("wpctl set-volume @DEFAULT_AUDIO_SINK@ {lv}%"),
                    "volume_up" => "wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 10%+".into(),
                    "volume_down" => "wpctl set-volume @DEFAULT_AUDIO_SINK@ 10%-".into(),
                    _ => "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle".into(),
                }
            } else {
                match action {
                    "set_volume" => format!("pactl set-sink-volume @DEFAULT_SINK@ {lv}%"),
                    "volume_up" => "pactl set-sink-volume @DEFAULT_SINK@ +10%".into(),
                    "volume_down" => "pactl set-sink-volume @DEFAULT_SINK@ -10%".into(),
                    _ => "pactl set-sink-mute @DEFAULT_SINK@ toggle".into(),
                }
            }
        }
        _ if mac => {
            let verb = match action {
                "play" => "play",
                "pause" => "pause",
                "next" => "next track",
                "previous" => "previous track",
                "status" => "return (name of current track) & \" — \" & (artist of current track) & \" (\" & (player state as text) & \")\"",
                _ => "playpause",
            };
            format!("for a in Spotify Music; do if pgrep -xq \"$a\"; then osascript -e \"tell application \\\"$a\\\" to {}\"; exit; fi; done; echo 'no player running'", verb.replace('"', "\\\""))
        }
        _ if which("playerctl") => match action {
            "status" => "playerctl metadata --format '{{artist}} — {{title}} ({{status}})'".into(),
            "toggle" => "playerctl play-pause".into(),
            a => format!("playerctl {a}"),
        },
        _ => {
            // MPRIS over D-Bus, no playerctl needed
            let method = match action {
                "play" => "Play",
                "pause" => "Pause",
                "next" => "Next",
                "previous" => "Previous",
                "status" => "",
                _ => "PlayPause",
            };
            let pick = "p=$(busctl --user list --no-legend 2>/dev/null | awk '{print $1}' | grep '^org.mpris.MediaPlayer2\\.' | head -n1); [ -z \"$p\" ] && { echo 'no player running'; exit 0; }";
            if method.is_empty() {
                format!("{pick}; echo \"$p\" | sed 's/org.mpris.MediaPlayer2.//'; busctl --user get-property \"$p\" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player PlaybackStatus; busctl --user get-property \"$p\" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player Metadata | tr ' ' '\\n' | grep -A1 -E 'xesam:(title|artist)' | head -n 8")
            } else {
                format!("{pick}; busctl --user call \"$p\" /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player {method} && echo ok")
            }
        }
    };
    let (code, out) = run_sh(&cmd, ctx)?;
    if code != 0 {
        return Err(format!("{action} failed: {}", out.trim()));
    }
    Ok(text(if out.trim().is_empty() { format!("{action}: done") } else { out.trim().to_string() }))
}

fn on_off(v: &str) -> Option<Option<bool>> {
    match v.trim().to_lowercase().as_str() {
        "on" | "true" | "enable" | "yes" | "1" | "dark" => Some(Some(true)),
        "off" | "false" | "disable" | "no" | "0" | "light" => Some(Some(false)),
        "toggle" => Some(None),
        _ => None,
    }
}

fn setting(what: &str, value: &str, ctx: &Ctx) -> Result<Vec<Value>, String> {
    let mac = cfg!(target_os = "macos");
    if what == "brightness" {
        let lv: i64 = value.trim().trim_end_matches('%').parse().map_err(|_| "brightness value: 0-100")?;
        let lv = lv.clamp(1, 100);
        let cmd = if mac {
            return Err("macOS doesn't let apps set brightness without extra tools (try `brew install brightness`)".into());
        } else if which("brightnessctl") {
            format!("brightnessctl set {lv}%")
        } else {
            // KDE Plasma's power management over D-Bus
            format!(
                "max=$(busctl --user call org.kde.Solid.PowerManagement /org/kde/Solid/PowerManagement/Actions/BrightnessControl org.kde.Solid.PowerManagement.Actions.BrightnessControl brightnessMax | awk '{{print $2}}') && [ -n \"$max\" ] && busctl --user call org.kde.Solid.PowerManagement /org/kde/Solid/PowerManagement/Actions/BrightnessControl org.kde.Solid.PowerManagement.Actions.BrightnessControl setBrightness i $(( max * {lv} / 100 )) && echo ok"
            )
        };
        let (code, out) = run_sh(&cmd, ctx)?;
        return if code == 0 { Ok(text(format!("brightness {lv}%"))) } else { Err(format!("couldn't set brightness: {}", out.trim())) };
    }
    let want = on_off(value).ok_or("value: on, off or toggle")?;
    let cmd = match (what, mac) {
        ("wifi", false) => match want {
            Some(on) => format!("nmcli radio wifi {}", if on { "on" } else { "off" }),
            None => "[ \"$(nmcli radio wifi)\" = enabled ] && nmcli radio wifi off || nmcli radio wifi on".into(),
        },
        ("wifi", true) => {
            let dev = "$(networksetup -listallhardwareports | awk '/Wi-Fi/{getline; print $2}')";
            match want {
                Some(on) => format!("networksetup -setairportpower {dev} {}", if on { "on" } else { "off" }),
                None => format!("d={dev}; networksetup -getairportpower $d | grep -q On && networksetup -setairportpower $d off || networksetup -setairportpower $d on"),
            }
        }
        ("bluetooth", false) => match want {
            Some(on) => format!("bluetoothctl power {}", if on { "on" } else { "off" }),
            None => "bluetoothctl show | grep -q 'Powered: yes' && bluetoothctl power off || bluetoothctl power on".into(),
        },
        ("bluetooth", true) => return Err("on macOS, bluetooth needs `brew install blueutil`; then: blueutil -p 1/0".into()),
        ("dark_mode", true) => match want {
            Some(on) => format!("osascript -e 'tell application \"System Events\" to tell appearance preferences to set dark mode to {on}'"),
            None => "osascript -e 'tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode'".into(),
        },
        ("dark_mode", false) => {
            let dark = match want {
                Some(d) => d,
                None => !crate::utils::dark_mode_on(),
            };
            if which("plasma-apply-colorscheme") {
                format!("plasma-apply-colorscheme {}", if dark { "BreezeDark" } else { "BreezeLight" })
            } else {
                format!("gsettings set org.gnome.desktop.interface color-scheme {}", if dark { "prefer-dark" } else { "default" })
            }
        }
        ("do_not_disturb", _) => {
            let on = want.unwrap_or(true);
            return if crate::utils::set_dnd(on) { Ok(text(format!("do not disturb {}", if on { "on" } else { "off" }))) } else { Err("couldn't change do not disturb here".into()) };
        }
        _ => return Err(format!("unknown setting {what}")),
    };
    let (code, out) = run_sh(&cmd, ctx)?;
    if code != 0 {
        return Err(format!("couldn't change {what}: {}", out.trim()));
    }
    Ok(text(format!("{} → {}", what.replace('_', " "), value)))
}

fn windows(action: &str, name: &str, ctx: &Ctx) -> Result<Vec<Value>, String> {
    let q = super::tools::shell_quote(name);
    let cmd = if cfg!(target_os = "macos") {
        match action {
            "list" => "osascript -e 'tell application \"System Events\" to get name of every process whose background only is false'".into(),
            "focus" => format!("osascript -e 'tell application \"{}\" to activate'", name.replace(['"', '\''], "")),
            _ => format!("osascript -e 'tell application \"System Events\" to set visible of process \"{}\" to false'", name.replace(['"', '\''], "")),
        }
    } else if which("kdotool") {
        match action {
            "list" => "for w in $(kdotool search --name . 2>/dev/null | head -n 60); do kdotool getwindowname $w; done".into(),
            "focus" => format!("kdotool search --name {q} windowactivate"),
            _ => format!("kdotool search --name {q} windowminimize"),
        }
    } else if which("wmctrl") {
        match action {
            "list" => "wmctrl -l | cut -d' ' -f5-".into(),
            "focus" => format!("wmctrl -a {q}"),
            _ => format!("xdotool search --name {q} windowminimize 2>/dev/null || wmctrl -r {q} -b add,hidden"),
        }
    } else {
        return Err("no window tool here: install kdotool (KDE Wayland) or wmctrl (X11)".into());
    };
    if action != "list" && name.trim().is_empty() {
        return Err("which window? give `name`".into());
    }
    let (code, out) = run_sh(&cmd, ctx)?;
    if code != 0 {
        return Err(format!("{action} failed: {}", out.trim()));
    }
    let wayland_note = if !cfg!(target_os = "macos") && !which("kdotool") && std::env::var_os("WAYLAND_DISPLAY").is_some() { "\n(on Wayland only X11 apps show up here; install kdotool to see all)" } else { "" };
    Ok(text(format!("{}{wayland_note}", if out.trim().is_empty() { format!("{action}: done") } else { out.trim().to_string() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_parsing() {
        assert_eq!(hhmm("07:30"), Some(450));
        assert_eq!(hhmm("24:00"), None);
        assert_eq!(day_mask("weekdays"), Some(0x1f));
        assert_eq!(day_mask("mon,wed, fri"), Some(0b10101));
        assert_eq!(day_mask("someday"), None);
    }

    #[test]
    fn bulk_rename_and_undo_as_one() {
        let _g = super::super::tools::UNDO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("poko-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["IMG_1.jpg", "IMG_2.jpg", "notes.txt"] {
            std::fs::write(dir.join(n), "x").unwrap();
        }
        let i = json!({ "folder": dir.to_string_lossy(), "find": "IMG_", "replace": "trip-", "dry_run": true });
        let r = rename_many(&i).unwrap();
        assert!(r[0]["text"].as_str().unwrap().contains("2 files would"));
        assert!(dir.join("IMG_1.jpg").exists(), "dry run changes nothing");
        let i = json!({ "folder": dir.to_string_lossy(), "find": "IMG_", "replace": "trip-" });
        rename_many(&i).unwrap();
        assert!(dir.join("trip-1.jpg").exists() && dir.join("trip-2.jpg").exists() && dir.join("notes.txt").exists());
        super::super::tools::undo_last().unwrap();
        assert!(dir.join("IMG_1.jpg").exists() && dir.join("IMG_2.jpg").exists(), "one undo restores the batch");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
