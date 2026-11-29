#!/bin/bash
# Unpacks Xvfb, xwd and xdotool into .tools/xroot for the screenshot tests (Debian/Ubuntu: apt-get).
# Nothing is installed system-wide and no sudo is needed.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD/.tools/xroot
DEBS=$PWD/.tools/debs
mkdir -p "$ROOT" "$DEBS"
cd "$DEBS"
apt-get download xvfb x11-apps libxfont2 xserver-common libfontenc1 libxkbfile1 \
  x11-xkb-utils xkb-data xdotool libxdo3
for d in *.deb; do dpkg-deb -x "$d" "$ROOT"; done
echo "unpacked into $ROOT"
