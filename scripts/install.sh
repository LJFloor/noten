#!/bin/bash
# Builds Noten and installs it for this user only: the binary in ~/.local/bin, a launcher in
# the app menu, and the icon. Run it again after changes to update the installed copy.
#   scripts/install.sh            install or update
#   scripts/install.sh --remove   take it out again (keeps ~/.config/noten)
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=$HOME/.local/bin/noten
APP=$HOME/.local/share/applications/noten.desktop
ICON=$HOME/.local/share/icons/hicolor/scalable/apps/noten.svg

refresh() {
  update-desktop-database -q "$HOME/.local/share/applications" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
}

if [ "${1:-}" = "--remove" ]; then
  rm -f "$BIN" "$APP" "$ICON"
  refresh
  echo "removed Noten (settings in ~/.config/noten are kept)"
  exit 0
fi

CARGO=$(command -v cargo || echo "$HOME/.cargo/bin/cargo")
"$CARGO" build --release
install -D -m 755 target/release/noten "$BIN"
install -D -m 644 assets/noten.svg "$ICON"
mkdir -p "$(dirname "$APP")"
# The file name matches the window's app id ("noten"), so the dock shows this icon.
cat > "$APP" <<EOF
[Desktop Entry]
Type=Application
Name=Noten
GenericName=Piano roll
Comment=Play your MIDI keyboard and see the notes
Exec=$BIN
Icon=noten
Terminal=false
Categories=AudioVideo;Audio;Music;
Keywords=midi;piano;keyboard;synth;fluidsynth;qsynth;
StartupWMClass=noten
EOF
refresh
echo "installed: $BIN, the Noten launcher and its icon"
