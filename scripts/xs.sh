#!/bin/bash
# Runs Noten on a private Xvfb screen (:77), never on the real display, with sound off
# and the fake keyboard as its only input. Needs scripts/get-xvfb.sh once.
#
#   scripts/xs.sh start       Xvfb + Noten (debug build; extra args in $NOTEN_ARGS)
#   scripts/xs.sh keys [--demo]  play the fake keyboard's phrase once (examples/fake_keys.rs)
#   scripts/xs.sh x ARGS...   xdotool on :77, e.g. `x mousemove 600 300 key i`
#   scripts/xs.sh shot NAME   screenshot to target/shots/NAME.png
#   scripts/xs.sh stop        stop both and print Noten's log
#
# Settings go to target/shots/test.conf, never to ~/.config/noten.
set -u
cd "$(dirname "$0")/.."
X=$PWD/.tools/xroot
OUT=$PWD/target/shots
BIN=$PWD/target/debug
mkdir -p "$OUT"
export LD_LIBRARY_PATH=$X/usr/lib/x86_64-linux-gnu
export DISPLAY=:77
# No Wayland and no session bus: nothing reaches the user's desktop.
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS

case ${1:-} in
  start)
    [ -x "$X/usr/bin/Xvfb" ] || { echo "run scripts/get-xvfb.sh first"; exit 1; }
    "$X/usr/bin/Xvfb" :77 -screen 0 1280x760x24 -nolisten tcp -xkbdir "$X/usr/share/X11/xkb" > "$OUT/xvfb.log" 2>&1 &
    echo $! > "$OUT/xvfb.pid"
    sleep 1
    # shellcheck disable=SC2086
    "$BIN/noten" --no-audio --port "Noten Fake Keys" --config "$OUT/test.conf" ${NOTEN_ARGS:-} > "$OUT/noten.log" 2>&1 &
    echo $! > "$OUT/noten.pid"
    sleep 2.5
    # There is no window manager to give the window the keyboard.
    "$X/usr/bin/xdotool" search --name '^Noten$' windowfocus 2>/dev/null
    ;;
  keys) shift; "$BIN/examples/fake_keys" "$@" > "$OUT/fake.log" 2>&1 & ;;
  x) shift; "$X/usr/bin/xdotool" "$@" ;;
  shot)
    "$X/usr/bin/xwd" -root -silent > "$OUT/$2.xwd"
    python3 -I scripts/xwd2png.py "$OUT/$2.xwd" "$OUT/$2.png"
    rm -f "$OUT/$2.xwd"
    ;;
  stop)
    kill "$(cat "$OUT/noten.pid")" 2>/dev/null
    sleep 0.3
    kill "$(cat "$OUT/xvfb.pid")" 2>/dev/null
    echo "--- noten log"
    cat "$OUT/noten.log"
    ;;
  *) sed -n '2,13p' "$0"; exit 1 ;;
esac
