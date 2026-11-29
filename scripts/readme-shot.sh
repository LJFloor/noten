#!/bin/bash
# Makes docs/screenshot.png for the README: the fake keyboard plays four bars into Noten on
# the private Xvfb screen (no sound), and the roll and keyboard are cropped out of the window.
# The top bar is left off: in this setup it says "no audio" and shows no keyboard.
# Needs scripts/get-xvfb.sh once and `cargo build --all-targets`.
set -euo pipefail
cd "$(dirname "$0")/.."
rm -f target/shots/test.conf
scripts/xs.sh start
scripts/xs.sh keys --demo
sleep 5.4
scripts/xs.sh shot readme
scripts/xs.sh stop > /dev/null
mkdir -p docs
python3 -I - target/shots/readme.png docs/screenshot.png <<'EOF'
import sys
from PIL import Image

im = Image.open(sys.argv[1]).convert("RGB")
window_bottom = 720  # the window is 1280x720 on a 1280x760 screen
# Below the top bar comes the roll, or first the amber qsynth warning if qsynth runs.
r, g, b = im.getpixel((640, 40))
top = 56 if (r > 200 and g > 140 and b < 120) else 26
im.crop((0, top, im.width, window_bottom)).save(sys.argv[2], optimize=True)
print(f"{sys.argv[2]}: {im.width}x{window_bottom - top}")
EOF
