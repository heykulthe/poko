#!/usr/bin/env bash
# Poko installer: builds, installs to ~/.local/bin, and starts Poko on login.
#   ./install.sh             install + autostart + launch
#   ./install.sh --uninstall remove everything (keeps your config/stats)
set -euo pipefail
cd "$(dirname "$0")"

BIN_DIR="$HOME/.local/bin"
BIN="$BIN_DIR/poko"
OS="$(uname -s)"
PLIST="$HOME/Library/LaunchAgents/com.poko.cat.plist"
DESKTOP="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/poko.desktop"

if [[ "${1:-}" == "--uninstall" ]]; then
  pkill -x poko 2>/dev/null || true
  if [[ "$OS" == "Darwin" ]]; then
    launchctl unload -w "$PLIST" 2>/dev/null || true
    rm -f "$PLIST"
  else
    rm -f "$DESKTOP" "$HOME/.local/share/applications/poko.desktop"
    rm -f "$HOME"/.local/share/icons/hicolor/*/apps/poko.png
  fi
  rm -f "$BIN"
  echo "Poko has gone to live on a farm upstate. (config kept; rm -rf it if you like)"
  exit 0
fi

if ! command -v cargo >/dev/null; then
  echo "Rust is needed to build Poko. Install it with:"
  echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  echo "(Fedora: sudo dnf install rust cargo · Arch: sudo pacman -S rust · Ubuntu: use rustup)"
  exit 1
fi

echo "==> building (release)"
cargo build --release
mkdir -p "$BIN_DIR"
pkill -x poko 2>/dev/null || true
install -m 755 target/release/poko "$BIN"
echo "==> installed $BIN ($(du -h "$BIN" | cut -f1))"

if [[ "$OS" == "Darwin" ]]; then
  mkdir -p "$(dirname "$PLIST")"
  cat > "$PLIST" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>com.poko.cat</string>
  <key>ProgramArguments</key><array><string>$BIN</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>ProcessType</key><string>Interactive</string>
</dict></plist>
PL
  launchctl unload "$PLIST" 2>/dev/null || true
  launchctl load -w "$PLIST"
  echo "==> Poko will start when you log in (LaunchAgent), and is starting now"
else
  mkdir -p "$(dirname "$DESKTOP")" "$HOME/.local/share/applications"
  # her face as the app icon (in her current coat)
  ICONS="$HOME/.local/share/icons/hicolor"
  for n in 32 48 64 128 256 512; do
    mkdir -p "$ICONS/${n}x${n}/apps"
    "$BIN" icon "$ICONS/${n}x${n}/apps/poko.png" "$n" || true
  done
  command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" 2>/dev/null || true
  cat > "$DESKTOP" <<DE
[Desktop Entry]
Type=Application
Name=Poko
Comment=A little desktop pet that makes you take breaks
Exec=$BIN
Icon=poko
StartupWMClass=Poko
Terminal=false
Categories=Utility;
X-GNOME-Autostart-enabled=true
X-GNOME-Autostart-Delay=5
DE
  # app launcher entry opens Poko's control panel (and starts her if needed)
  cat > "$HOME/.local/share/applications/poko.desktop" <<DE
[Desktop Entry]
Type=Application
Name=Poko
Comment=Your desktop pet's control panel
Exec=$BIN panel
Icon=poko
StartupWMClass=Poko
Terminal=false
Categories=Utility;
DE
  (nohup "$BIN" >/dev/null 2>&1 &)
  echo "==> Poko will start when you log in, and is starting now"
  command -v notify-send >/dev/null || echo "    tip: install libnotify (notify-send) for break notifications"
  command -v pw-play >/dev/null || command -v paplay >/dev/null || command -v aplay >/dev/null \
    || echo "    tip: no audio player found (pw-play/paplay/aplay), Poko will meow silently"
fi
echo "Meow! =^.^=  Right-click Poko for the menu, or open \"Poko\" from your app launcher."
