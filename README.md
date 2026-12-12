<div align="center">

<img src="docs/readme/icon.png" width="112" alt="Poko">

# Poko

**A tiny desktop cat who makes you take breaks.**

She lives on your whole screen, naps on your windows, cleans your links, remembers things for you,
and every 30–45 minutes she gets you out of your chair. One 5 MB Rust binary. No account, no telemetry.

[![License: MIT](https://img.shields.io/badge/license-MIT-0a6cff)](LICENSE)
![Linux · macOS](https://img.shields.io/badge/Linux%20%C2%B7%20macOS-1d1d1f)
![Rust](https://img.shields.io/badge/Rust-f7a55e)
[![poko.cat](https://img.shields.io/badge/site-poko.cat-4aa8ff)](https://poko.cat)

[Website](https://poko.cat) · [Install](#install) · [What she does](#what-she-does) · [Optional AI brain](#an-optional-brain) · [Support her](#support-poko)

<img src="docs/readme/banner.jpg" alt="Poko the ginger cartoon cat on a blue sky over green hills" width="900">

</div>

## Install

```sh
curl -fsSL https://poko.cat/install.sh | sh
```

It works out your computer, checks what it downloads, puts Poko in `~/.local/bin`, starts her on
login (and brings her back if she ever crashes, via systemd / launchd) and adds her to your app
launcher. No root.

- **Linux (x86_64, ARM64):** a ready-made binary, SHA-256 checked. Fedora, Ubuntu, Arch, Debian…
  on Xorg, or Wayland through XWayland.
- **macOS (Apple silicon or Intel):** builds from source in a couple of minutes, and asks before
  installing Rust.

**From source:**

```sh
git clone https://github.com/heykulthe/poko && cd poko && ./install.sh
```

You need Rust (`rustup`, `sudo dnf install cargo` or `sudo pacman -S rust`).

**Uninstall:** `curl -fsSL https://poko.cat/install.sh | sh -s -- --uninstall` (or `./install.sh --uninstall`).
Your settings stay in `~/.config/poko` until you delete them.

<details>
<summary>Optional helpers (used only if they're installed)</summary>

- `notify-send`: break notifications.
- `pw-play` / `paplay` / `aplay`: sounds.
- `wl-clipboard` / `xclip`: a few tools (on X11/XWayland she reads and writes the clipboard herself).
- `tesseract` + `grim`/`slurp`, `maim` or `gnome-screenshot`: copy text from the screen (OCR).
- `zenity` / `kdialog`: thought capture.
- `playerctl`: music detection.

macOS uses its built-in tools.
</details>

## What she does

### Your whole screen is her playground

<img src="docs/readme/roam.gif" alt="Poko roaming the desktop, climbing onto windows" width="720">

The bottom of the screen and the tops of your windows are her floor. She walks, climbs from window
to window, naps on title bars, rides along when you drag a window, and lands on her feet when you
close it. On X11/XWayland every X11 window counts; on GNOME Wayland, apps running through XWayland.
macOS uses every app's windows.

She has a whole life of her own: grooms, loafs, kneads biscuits, stretches, rolls onto her back,
gets hiccups, chases her tail and butterflies, knocks a mug off the edge, brings you gifts, dances
when your music plays, gets the zoomies, and sometimes simply becomes bread. A small planner keeps
it coherent: after a game she rests, a nap is yawn → settle → sleep, waking is stretch → groom.

<table>
<tr>
<td width="50%"><img src="docs/readme/fling.gif" alt="Picking Poko up and flinging her across the screen"><br><b>Pick her up, fling her.</b> She always lands on her feet.</td>
<td width="50%"><img src="docs/readme/laser.gif" alt="Poko chasing a laser dot"><br><b>Laser pointer</b> (Ctrl+Alt+L). She sprints, climbs windows and pounces.</td>
</tr>
</table>

| You | Poko |
|---|---|
| hover over her | her toys pop up: **laser, ball, treat, food, outfit, talk, settings** |
| click · double-click · scroll on her | purrs · boop · chin scratches (pet too much and she hisses) |
| rub the cursor over her head | head scratches |
| hold her belly | it's a trap (the dog loves it though) |
| drag | carry her anywhere, drop her on a window, or fling her |
| tug her tail down | opens your notes |
| right-click | the menu: Play, Care, Wear, Wellness, Quick tools, Activity… |

**Games:** laser, ball (throw it and watch it bounce off windows), feather wand, catch the fish,
hide & seek, yarn, cardboard box, catnip, "chase my cursor". Stop any game from the menu, by saying
"stop", or with `poko do stop`.

### She makes you take breaks

<img src="docs/readme/breaks.jpg" alt="She asks nicely, she peeks at you, the break hex, break time" width="900">

1. **Last 10 minutes:** small hints ("stretch check.", "water now.").
2. **Break due:** pleading eyes, a meow, a notification, and a peek over the bottom of your screen.
3. **+3 minutes:** she paws at your window's title bar and wanders across the screen.
4. **+8 minutes:** the **break hex**. The screen dims and she teleports through rifts in each corner;
   click her to lift it. Ignore that and she opens a cosy rainy portal, then snatches your cursor and
   runs off with it in her mouth until you catch her.
5. **Pet, feed or play with her** to start a 5-minute break. Being away from the keyboard counts too.

Plus Pomodoro focus, box breathing, an 8-move stretch routine she leads, a 20-20-20 eye gym, water
tracking and rain & brown focus noise. The break hex can be turned off in Settings.

### She's useful on the inside

<img src="docs/readme/talk.gif" alt="Telling Poko to remind you to stretch in 20 minutes" width="720">

Press **Ctrl+Alt+Space** (Ctrl+Option+Space on macOS) and type in plain English, or run `poko tell …`:

| Say | She |
|---|---|
| `go to the left` · `go up` · `come down` · `go home` | walks, climbs onto a window, jumps down |
| `come here` (Ctrl+Alt+H) · `follow me` · `stay` | comes to your cursor, follows it, stays put |
| `remind me to stretch in 20 min` · `call mom at 15:30` | reminds you with a chime and a notification |
| `remember the wifi password is on the fridge` · `where is the wifi password?` | remembers it, finds it |
| `laser` · `play ball` · `zoomies` · `nap` · `dance` · `be a dog` | does it |
| `be chill` · `be hyper` · `focus` · `break` · `quiet` · `timer 10 min` | changes how she behaves |

**Clipboard helper.** Copy something she can help with and a bubble pops up: a link full of
trackers → **Clean it**; messy JSON → **Prettify**; a JWT or Base64 → **Decode**; timestamps and cron
lines explained; colours tint her fur for a moment. History (Ctrl+Alt+V) lives in RAM only and is
never written to disk; copies your password manager marks as secret are ignored.

**Memory.** Notes and reminders live in a plain text file, `~/.config/poko/memory.txt`, one per line.

**For developers:**

```sh
poko watch -- cargo build --release   # she naps, then celebrates (or hisses) when it's done
poko watch --port 3000                # tells you when localhost:3000 is up
poko say "deploy finished"
poko tell remind me to push the branch in 30 min
poko do laser                         # trigger anything; bind these to keyboard shortcuts
```

**Hardware empathy:** she sweats when the CPU is hot, turns into a ghost on low battery, flags a
runaway process and offers to pounce on it, and frantic Backspace-mashing gets a calming rain cloud
(only key *timing* is read, never which keys).

<img src="docs/readme/helper.jpg" alt="Tell her things, she fixes what you copy, remembers stuff, watches your builds" width="900">

### Cat or corgi, dressed for the occasion

![poses](assets/poses.png)

![dog](assets/poses-dog.png)

42 poses drawn live from a vector rig, in a comic or soft style, with grey, orange, black or arcane
fur. Hats, headphones, crowns and 16 full outfit packs (Cyber Runner, Oni Samurai, Cosmic Wizard,
Astronaut, Pirate Captain, Plague Doctor…) unlock as your bond grows, through breaks, games, or in
October.

## An optional brain

Poko is fully offline by default. Give her a brain and she can look things up, find your files,
check your system, look at your screen when you allow it, and do chores: media and volume, wifi and
bluetooth, dark mode and do-not-disturb, windows, downloads, bulk renames. She texts like a small pet,
**asks before anything risky**, and every change she makes is logged and undoable.

- **Brains:** Claude (Anthropic API), Claude on Amazon Bedrock, OpenAI, Gemini, or the CLI you're
  already logged into: Claude Code, Codex or Gemini CLI. Or off.
- **Keys:** from the usual environment variables (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
  `GEMINI_API_KEY`), or `keys.txt` (owner-only). For Bedrock, `aws login`, SSO and role profiles
  just work. Keys are never logged or shown in full.
- **Watches and schedules:** "tell me when the build goes green", "every weekday at 9, check if my
  disk is filling up". They keep running after the chat ends.
- **Chat:** `poko chat` (bind it to a key on Wayland) or `poko ask why is my laptop hot`. Slash
  commands with a live list: `/new /stop /retry /undo /screen /tokens /model /remember /remind
  /watches /settings…`
- **Token tracking:** today, this month and all time, with an estimated cost and an optional
  monthly cap.

### Poko as an MCP server

Give Claude Code (or Claude Desktop, Cursor…) her powers: seeing the screen, files, commands, notes,
reminders, notifications, pet actions.

```sh
claude mcp add poko -- ~/.local/bin/poko mcp
poko mcp install    # prints the exact line for Claude Code and the JSON for Claude Desktop / Cursor
```

Anything risky still needs your OK: the server asks the running Poko, who shows her Allow / Deny
card and waits for you.

## Light on purpose

| | |
|---|---|
| **5 MB** | one binary |
| **< 1%** | of one CPU core while she roams (about 3% mid laser chase) |
| **~50 MB** | of memory |
| **0** | accounts, telemetry or ads |

No Electron, no browser engine, no GUI toolkit, no GPU context. She draws every frame herself and
caches it, so looping animations cost almost nothing to redraw.

## Privacy

- No telemetry, no account, nothing phones home.
- Clipboard history stays in RAM. Password-manager copies are ignored.
- Keystroke *timing* only (for the Backspace rain cloud), never which keys.
- Your chat with her is kept on your computer only (`chat.json` in her config folder, owner-only),
  so it survives restarts. `/new` in the chat clears it.
- With a brain on, she talks only to the provider you chose, only when you ask. Screenshots and
  clipboard are sent only with your consent.

## Settings

Open them from her toy belt, from **Poko** in your app launcher, or with `poko panel`: a macOS-style
window with Home, Clipboard, Memory, Wellness, Tools, Appearance, AI, Settings and Shortcuts.
Everything is also in `~/.config/poko/config.txt` (macOS: `~/Library/Application Support/Poko/`),
which documents every option; AI settings live next to it in `ai.txt`.

**Activity level:** *Chill* (mostly lounging), *Normal*, *Playful* (default) or *Hyper*.

**Hotkeys:** Ctrl+Alt (Ctrl+Option on macOS) plus **Space** (talk), **H** (come here), **L** (laser),
**V** (clipboard history), **R** (remember the clipboard), **P** (clipboard magic), **S** (OCR),
**B** (thought), **N** (notes), **F** (focus), **M** (noise), **T** (tile windows). On Wayland they
work while an XWayland window has focus; otherwise bind `poko tell …` / `poko do <action>` /
`poko chat` in your desktop's keyboard settings.

## How it works

| File | What's in it |
|---|---|
| `cat.rs` | the rig: ellipses, capsules, polygons and bezier tubes rasterised at real screen resolution with ink outlines, flat fills, tabby stripes and hand-made faces. Every distinct frame is cached. |
| `brain.rs`, `plan.rs` | moods, needs, behaviours, the break cycle, games, and the planner that keeps them coherent |
| `world.rs` | the screen as a world: platforms from window tops, gravity, jumps, climbing, riding windows, toys |
| `talk.rs` | the talk bar and what she understands, the clipboard helper, notes and reminders |
| `agent/` | the optional brain: providers, tools ("hands"), confirmations, undo, token usage |
| `mcp.rs`, `watch.rs`, `slash.rs` | the MCP server, watches & schedules, chat slash commands |
| `panel.rs`, `ui.rs`, `menu.rs` | settings, the right-click menu and a small anti-aliased UI kit |
| `linux.rs`, `mac.rs` | raw X11 with an X SHAPE mask for click-through (only changed pixels uploaded); Cocoa windows on macOS |
| `text.rs`, `sound.rs` | Inter Display via `fontdue` (bundled, OFL); real recorded meows, purrs and barks (~0.5 MB, µ-law) |

## Contributing

Issues and pull requests are welcome, from bug reports to new poses, games and outfits.

```sh
cargo run --release -- --test   # breaks every ~minute, to try things out
cargo test                      # includes simulated multi-hour sessions that click every button, for both pets
cargo clippy
```

`poko --sheet poses.png` renders every pose to a sprite sheet, handy when you change the rig.

## Support Poko

Poko is free and always will be. If she got you out of your chair today, you can
[buy her a treat on PayPal](https://paypal.me/povsiddhesh/2.99USD) and tell us the trick she should
learn next, or just ⭐ the repo.

## License

[MIT](LICENSE). Fonts are under the SIL Open Font License.
