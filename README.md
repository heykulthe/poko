# Poko

A little desktop pet that lives in the corner of your screen and makes sure you take breaks.
Poko is a ginger cat (or a corgi, if you're a dog person) drawn in a classic comic-strip
cartoon style. She lives her own life: she naps, grooms, plays with her yarn, chases
butterflies, knocks things off the edge and gets the zoomies. Every 30–45 minutes she
starts nudging you to step away from the screen.

![poses](assets/poses.png)

![dog](assets/poses-dog.png)

- **Light:** ~1.5% of one CPU core, ~35 MB RAM, a single ~2.5 MB binary. Written in Rust.
  No GUI toolkit, browser engine or GPU context.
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
- `wl-clipboard` / `xclip`: clipboard tools.
- `tesseract` + `grim`/`slurp`, `maim` or `gnome-screenshot`: OCR.
- `zenity` / `kdialog`: thought capture.
- `playerctl`: music detection.

macOS uses its built-in tools.

## Living with Poko

She runs herself. You only step in for the things an owner would do:

| You | Poko |
|---|---|
| click her | purrs (pet too much and she hisses) |
| double-click | boop |
| scroll on her | chin scratches |
| rub the cursor over her head | head scratches |
| hold her belly | it's a trap (the dog loves it though) |
| drag | carry her; she dangles and complains |
| tug her tail down | opens your notes |
| right-click | a small menu: break, treat, play together, wellness, tools, transform, control panel |

**On her own:**
- **Everyday life:** grooms, yawns, naps curled up, loafs, kneads biscuits, stretches, rolls onto her back.
- **Mischief:** sneezes, gets hiccups, chases her tail, watches butterflies, knocks a mug or succulent off the edge, brings you gifts.
- **Moods and moves:** tilts her head when curious, hops, dances when your music plays, dozes off, sniffs around, plays peek-a-boo, acts shy, gets sad when ignored, startles, waves hello.
- **Bread loaf:** sometimes she simply becomes bread.
- **Food and drink:** she eats from her bowl when she's hungry and drinks water.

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

## Control panel

Open it from the right-click menu, from **Poko** in your app launcher, or with `poko panel`.
It's a macOS-style settings window in Inter Display (San Francisco on macOS):
- **Home:** break countdown, how she feels, quick actions.
- **Play:** 16 games and treats.
- **Wellness:** Pomodoro focus, breathing, stretch routine, eye gym, water and focus noise.
- **Tools:** see below.
- **Appearance:** cat or dog, cartoon or soft style, coat, size and outfits (outfits unlock as your bond grows).
- **Settings:** sounds, notifications, reminders, the break hex, and break timing.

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
poko do laser                         # trigger anything; bind these to keyboard shortcuts
poko panel
```

On X11 the global hotkeys are Ctrl+Alt+L (laser), P (clipboard), S (OCR), B (thought),
N (notes), F (focus), M (noise) and T (tile windows). On Wayland or macOS, bind `poko do <action>`
in your desktop's keyboard settings instead.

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
- **`panel.rs` / `ui.rs`:** the control panel and a small anti-aliased UI kit.
- **`linux.rs` / `mac.rs`:**
  - Linux: raw X11 with an X SHAPE mask for click-through, and only changed pixels uploaded;
  - macOS: Cocoa windows.
- **`text.rs`:** Inter Display (bundled, OFL) via `fontdue`.
- **`utils.rs`, `telemetry.rs`, `sound.rs`:** tools, `/proc` readers, synthesised meows and barks.

`cargo test` runs simulated multi-hour sessions that click every button for both pets.
