# Noten

[![CI](https://github.com/LJFloor/noten/actions/workflows/ci.yml/badge.svg)](https://github.com/LJFloor/noten/actions/workflows/ci.yml)

![Noten playing four bars: bars rise from the keys, pedal-held notes have dimmer tails](docs/screenshot.png)

Play your MIDI keyboard and see what you play as a piano roll. Noten (Dutch for "notes") is
a replacement for [qsynth](https://qsynth.sourceforge.io/) on Linux. The sound comes from
FluidSynth, the engine inside qsynth, with qsynth-like settings: low-latency PipeWire
output, reverb and chorus on.

- **Bars** rise from the keys as you play. Harder notes are brighter.
- **Sustain pedal:** the part of a note held only by the pedal is drawn dimmer. While the
  pedal is down there's an amber lane on the left, and the **Pedal** label lights up.
- **Instrument picker:** the soundfont's presets, by bank, with search.
- **Settings:** key range (88/76/61/49), scroll speed, MIDI input, soundfont (swapped while
  you play).
- **Hotplug:** a keyboard that's plugged in connects by itself, and reconnects after a
  replug.

Close qsynth (or any other FluidSynth) before you start Noten, or every note sounds twice.
Noten shows an amber warning while qsynth runs.

## Requirements

- Linux with ALSA and PipeWire
- FluidSynth 2.x (`libfluidsynth.so.3`)
- A General MIDI soundfont:
  - Debian/Ubuntu: `sudo apt install libfluidsynth3 fluid-soundfont-gm`
  - Fedora: `sudo dnf install fluidsynth-libs fluid-soundfont-gm`
  - Arch: `sudo pacman -S fluidsynth soundfont-fluid`
- To build: [Rust](https://rustup.rs) (stable). No `-dev` packages are needed.

The [release binary](https://github.com/LJFloor/noten/releases/latest) runs on Ubuntu 24.04,
Debian 13, Fedora 40, Arch, or newer: it needs FluidSynth 2.3 or later (its PipeWire output
first appeared in 2.3) and glibc 2.35 or later.

## Build and run

```
cargo build --release
target/release/noten
```

`scripts/install.sh` installs it for your user: the binary goes in `~/.local/bin`, plus a
launcher with an icon in the app menu. Run it again after changes to update the installed
copy; `scripts/install.sh --remove` takes it out again.

| Key | |
|---|---|
| I | instrument list |
| S | settings |
| F11 | fullscreen |
| Esc | all notes off |

Options:
- `--headless`: no window; play and print the notes.
- `--no-audio`: don't open the audio output.
- `--port NAME`: listen to one MIDI client instead of every hardware keyboard.
- `--soundfont PATH`: use this soundfont.
- `--config PATH`: use this settings file.

`--port` and `--soundfont` apply to that run only. Settings are saved in
`~/.config/noten/noten.conf`.

## How it works

- **MIDI thread** (`src/midi_in.rs`) reads the ALSA sequencer and hands each message
  straight to FluidSynth, then queues it for the window. Drawing never delays the sound.
- **Audio** is FluidSynth's own PipeWire driver: a period of 64 × 2 at 44.1 kHz, as in
  qsynth's defaults for low latency. The stream is called "Noten" and has no media role, so
  the volume you give it is kept for Noten only.
- **Window** (`src/app.rs`, `src/view.rs`) is eframe/egui. Each frame turns the queued
  messages into bars (`src/roll.rs`) and draws them over the keyboard (`src/layout.rs`).
- **Bindings:** FluidSynth, ALSA, PipeWire and GLib are called through a small hand-written
  FFI (`src/ffi/`), linked by soname. eframe is the only crate dependency.

## Tests

```
cargo test
```

The tests need no keyboard, screen or speakers. The synth tests render notes in memory, and
are skipped if no General MIDI soundfont is installed.

For a look at the window, there's a private Xvfb screen. It never opens on your display
and has no sound. The tools come from `apt-get download`, so this part is Debian/Ubuntu
only.

```
scripts/get-xvfb.sh                   # once: unpacks Xvfb, xwd, xdotool into .tools/
cargo build --all-targets
scripts/xs.sh start
scripts/xs.sh x key i                 # open the instrument list
scripts/xs.sh keys                    # the fake keyboard plays a phrase with the pedal
scripts/xs.sh shot roll               # target/shots/roll.png
scripts/xs.sh stop
```

`scripts/readme-shot.sh` makes the screenshot above.

The fake keyboard (`examples/fake_keys.rs`) sends only to Noten's own port. qsynth connects
itself to every new MIDI port it sees, so a normal test port would play out loud through
qsynth.

## Licence

MIT, see [LICENSE](LICENSE).
