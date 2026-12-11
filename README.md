# Poko

A little desktop pet for whom your whole screen is home, and who makes sure you take breaks.
Poko is a ginger cat (or a corgi, if you're a dog person) drawn in a classic comic-strip
cartoon style. She lives her own life: she wanders along the bottom of the screen, jumps
up onto your windows and naps on their title bars, rides along when you drag a window,
falls off when you close it, plays ball by herself, chases butterflies and gets the
zoomies. She also helps out: she watches what you copy, cleans links and decodes things,
remembers stuff and reminds you. Every 30–45 minutes she starts nudging you to step away
from the screen.

![poses](assets/poses.png)

![dog](assets/poses-dog.png)

- **Light:** under 1% of one CPU core while she roams (about 3% in the middle of a laser
  chase), ~36 MB RAM, a single ~3 MB binary. Written in Rust. No GUI toolkit, browser
  engine, audio library or GPU context.
- **Platforms:** Linux (Fedora, Arch, Ubuntu…) on Xorg and Wayland (via XWayland), and macOS.

## Install

```sh
./install.sh            # builds, installs ~/.local/bin/poko, starts on login, launches
./install.sh --uninstall
```

You need Rust (`rustup`, `sudo dnf install cargo` or `sudo pacman -S rust`).

Optional helpers, each used only if it's installed:
- `notify-send`: break notifications.
- `pw-play` / `paplay` / `aplay`: sounds.
- `wl-clipboard` / `xclip`: only for a few tools (Poko reads and writes the clipboard herself on X11/XWayland).
- `tesseract` + `grim`/`slurp`, `maim` or `gnome-screenshot`: OCR.
- `zenity` / `kdialog`: thought capture.
- `playerctl`: music detection.

macOS uses its built-in tools.

## Living with Poko

She runs herself. You only step in for the things an owner would do, right where she is:

| You | Poko |
|---|---|
| hover over her | her toys pop up around her head: **laser, ball, treat, food, outfit, talk, settings** |
| click her | purrs (pet too much and she hisses) |
| double-click | boop |
| scroll on her | chin scratches |
| rub the cursor over her head | head scratches |
| hold her belly | it's a trap (the dog loves it though) |
| drag | carry her anywhere; drop her on a window, or **fling her** across the screen |
| tug her tail down | opens your notes |
| right-click | a small menu, if you prefer menus |

**Toys:**
- **Laser** (hover → laser, or Ctrl+Alt+L): a red dot follows your mouse anywhere on screen. She
  sprints after it, jumps onto windows to reach it and pounces on it. Press it again to put it away.
- **Ball** (hover → ball): grab it, throw it, watch it bounce off windows. She chases it and bats it back.
- **Outfit** cycles through the outfits you've unlocked; **treat** and **food** do what you'd think.

**The screen is her world:** the bottom of the screen and the top edges of your windows are
surfaces she walks on. She climbs from window to window, naps up there, rides along when
you move a window and falls (and lands on her feet) when you close it. On X11/XWayland all
X11 windows count. On GNOME Wayland that means apps running through XWayland. macOS uses
every app's windows.

**Activity level** (control panel → Home): *Chill* (mostly lounging), *Normal*, *Playful*
(default) or *Hyper*. It decides how often she gets up to something and how much she roams.

**On her own:**
- **Everyday life:** grooms, yawns, naps curled up, loafs, kneads biscuits, stretches, rolls onto her back.
- **Mischief:** sneezes, gets hiccups, chases her tail, watches butterflies, knocks a mug or succulent off the edge, brings you gifts.
- **Moods and moves:** tilts her head when curious, hops, dances when your music plays, dozes off, sniffs around, plays peek-a-boo, acts shy, gets sad when ignored, startles, waves hello.
- **Bread loaf:** sometimes she simply becomes bread.
- **Food and drink:** she eats from her bowl when she's hungry and drinks water.
- **Exploring:** trots along the floor, climbs up onto windows, takes her ball out and plays with it, pounces on specks.

**Cartoon style:**
- bold ink lines and flat colours;
- squash & stretch, anticipation and landing dust;
- speed lines when she runs;
- surprise marks, swish arcs and an anger vein.

**Faces:**
- happy ^^ with an open grin;
- unimpressed half-lids with a frown;
- worried eyebrows when pleading;
- raised brows when surprised;
- heart eyes;
- plus sleepy, angry and shy.

### The break cycle
1. **Last 10 minutes before a break:** small hints ("stretch check.", "water now.").
2. **Break due:** pleading eyes, meows, a notification, and peeking over the bottom edge of the screen.
3. **+3 minutes:** she paws at your window's title bar and wanders across the screen.
4. **+8 minutes:** the **break hex**. The screen dims and she teleports through rifts in each corner; click her to lift it. Ignore that and she tears a cosy rainy portal open, then briefly drags your cursor (move the mouse and she lets go).
5. **Pet, feed or play with her** to start a 5-minute break. Being away from the keyboard counts as a break too.

## Talking to Poko

Press **Ctrl+Alt+Space** (Ctrl+Option+Space on macOS), click *talk* on her toy belt, or run
`poko tell ...` in a terminal, then type in plain English:

| Say | She |
|---|---|
| `go to the left` · `go right` · `middle` · `go home` | walks over there |
| `go up` · `climb a window` · `come down` | climbs up onto a window / jumps down |
| `come here` (or Ctrl+Alt+H) · `follow me` · `stay` | comes to your cursor / follows it / stays put |
| `remind me to stretch in 20 min` · `call mom at 15:30` | reminds you with a chime and a notification |
| `remember the wifi password is on the fridge` | remembers it |
| `where is the wifi password?` · `what do you remember?` · `forget wifi` | looks it up / lists notes / forgets |
| `laser` · `play ball` · `zoomies` · `nap` · `dance` · `roll over` | does it |
| `feed` · `treat` · `water` · `wear the crown` · `take it off` · `be a dog` | does that too |
| `be chill` · `be hyper` · `focus` · `break` · `quiet` · `timer 10 min` | changes how she behaves |

## Clipboard helper and memory

When you copy something she can help with, she pops up a bubble with a button:
- a link full of trackers → **Clean it** (the clean link goes back on your clipboard);
- messy JSON → **Prettify**;
- a JWT or Base64 → **Decode**;
- timestamps and cron lines are explained right away;
- colours tint her fur for a moment.

Copy history lives in the panel (**Ctrl+Alt+V**) and in RAM only: it's never written to disk.
Copies marked as passwords by password managers are ignored. **Ctrl+Alt+R** remembers what
you just copied. Notes and reminders are kept in `~/.config/poko/memory.txt`, one per line.

She also notices what you're doing: she watches videos with you, cheers you on on Stack
Overflow, and after 25 minutes of doom-scrolling suggests a break.

## Sounds

Real recorded meows, purrs, barks and toy sounds (generated once with ElevenLabs and
bundled as 16 kHz µ-law clips, about 0.5 MB in total). Each event picks one of a few
variants, the dog has its own set, and they're played through the system's own player.

## Control panel

Open it from the toy belt, from **Poko** in your app launcher, or with `poko panel`. It's
for settings and real tools, not for playing. It's a macOS-style window in Inter Display
(San Francisco on macOS):
- **Home:** break countdown, how she feels, activity level, roaming and the clipboard helper.
- **Clipboard:** recent copies, one click to copy again.
- **Memory:** your notes and upcoming reminders.
- **Wellness:** Pomodoro focus, breathing, stretch routine, eye gym, water and focus noise.
- **Tools:** see below.
- **Appearance:** cat or dog, cartoon or soft style, coat, size and outfits (outfits unlock as your bond grows).
- **Settings:** sounds, notifications, reminders, the break hex, and break timing.
- **Shortcuts:** every gesture and hotkey.

## Tools

- **Clipboard magic:** cleans URLs; decodes epoch / ISO / cron / JWT / Base64; formats JSON; previews colours live on her fur.
- **Copy text from screen:** OCR.
- **Save a thought:** a "where was I?" orb.
- **Notes:** a markdown scratchpad in `~/PokoVault`.
- **Stash copied file:** moves it to `~/PokoVault/YYYY-MM/` with a clean name.
- **Tidy screenshots.**
- **Tidy windows:** X11.

```sh
poko watch -- cargo build --release   # she naps, then backflips (or hisses) when it's done
poko watch --port 3000                # tells you when a dev server is up
poko say "deploy finished"
poko tell remind me to push the branch in 30 min
poko do laser                         # trigger anything; bind these to keyboard shortcuts
poko panel
```

Global hotkeys are Ctrl+Alt (Ctrl+Option on macOS) plus: Space (tell Poko), H (come here),
L (laser), V (clipboard history), R (remember the clipboard), P (clipboard magic), S (OCR),
B (thought), N (notes), F (focus), M (noise) and T (tile windows). On Wayland they work while
an XWayland window has focus. Otherwise, bind `poko tell ...` / `poko do <action>` in your
desktop's keyboard settings.

**Hardware empathy:**
- she sweats when the CPU is hot;
- she turns into a ghost on low battery;
- she flags a runaway process and offers to pounce on it;
- frantic Backspace-mashing gets a calming rain cloud. Only key *timing* is read, never which keys you pressed.

## Config

`~/.config/poko/config.txt` (macOS: `~/Library/Application Support/Poko/`) documents
every setting. Most of them can also be changed in the control panel.

## How it works

- **`cat.rs`:** Poko is a 2D rig of ellipses, capsules, polygons and bezier tubes, rasterised at real screen resolution with ink outlines, flat fills, tabby stripes and hand-made faces. Every distinct frame is cached, so looping animations cost almost nothing to redraw.
- **`brain.rs`:** her moods, needs, behaviours, break cycle and games.
- **`world.rs`:** the screen as a world: platforms from window tops, gravity, jumps, climbing, riding windows, the laser, the ball and the toy belt.
- **`talk.rs`:** the "Tell Poko…" bar and what she understands, the clipboard helper, notes and reminders.
- **`panel.rs` / `ui.rs`:** the control panel and a small anti-aliased UI kit.
- **`linux.rs` / `mac.rs`:**
  - Linux: raw X11 with an X SHAPE mask for click-through, and only changed pixels uploaded;
  - macOS: Cocoa windows.
- **`text.rs`:** Inter Display (bundled, OFL) via `fontdue`.
- **`utils.rs`, `telemetry.rs`, `sound.rs`:** tools, `/proc` readers, bundled sound clips (with synthesised fallbacks).

`cargo test` runs simulated multi-hour sessions that click every button for both pets.
