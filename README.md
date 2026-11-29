# Noten

Plays your MIDI keyboard and shows what you play as a piano roll. It replaces qsynth: the
sound comes from FluidSynth (the engine inside qsynth), set up with the same values as the
Qsynth.conf on this machine.

- Bars rise from the keys as you play. Harder notes are brighter.
- The sustain pedal: the part of a note held only by the pedal is drawn dimmer. While the
  pedal is down there's an amber lane on the left, and the **Pedal** label lights up.
- An instrument picker (the soundfont's presets, by bank, with search).
- Settings: key range (88/76/61/49), scroll speed, MIDI input, soundfont.
- A keyboard that's plugged in connects by itself, and reconnects after a replug.

**Close qsynth first.** If both run, every note sounds twice and the tone sounds off. Noten
shows an amber warning while qsynth runs.

## Run

```
~/.cargo/bin/cargo build --release
target/release/noten
```

To put Noten in the app menu (binary in `~/.local/bin`, launcher, icon), run
`scripts/install.sh`. Run it again after changes to update the installed copy;
`scripts/install.sh --remove` takes it out again.

| Key | |
|---|---|
| I | instrument list |
| S | settings |
| F11 | fullscreen |
| Esc | all notes off |

Options: `--headless` (no window: play and print the notes), `--no-audio`, `--port NAME`
(listen to one MIDI client), `--soundfont PATH`, `--config PATH`. `--port` and
`--soundfont` apply to that run only.

Settings are saved in `~/.config/noten/noten.conf`.

## How it works

- **MIDI thread** (`midi_in.rs`) reads the ALSA sequencer and hands each message straight to
  FluidSynth, then queues it for the window. Drawing can never delay the sound.
- **Audio**: FluidSynth's own PipeWire driver, period 64 × 2 at 44.1 kHz, like qsynth.
- **Window** (`app.rs`, `view.rs`): eframe/egui. Each frame turns the queued messages into
  bars (`roll.rs`) and draws them over the keyboard (`layout.rs`).
- FluidSynth, ALSA, PipeWire and GLib are called through our own small FFI (`src/ffi/`),
  linked by soname, so no `-dev` packages are needed. eframe is the only crate.

## Tests

```
~/.cargo/bin/cargo test
```

These need no keyboard, screen or speakers. The synth tests render notes in memory.

For a look at the window, use a private Xvfb screen. It never opens on your display and
has no sound:

```
scripts/get-xvfb.sh                   # once: unpacks Xvfb, xwd, xdotool into .tools/
~/.cargo/bin/cargo build --all-targets
scripts/xs.sh start
scripts/xs.sh x key i                 # open the instrument list
scripts/xs.sh keys                    # the fake keyboard plays a phrase with the pedal
scripts/xs.sh shot roll               # target/shots/roll.png
scripts/xs.sh stop
```

The fake keyboard (`examples/fake_keys.rs`) sends only to Noten's own port. qsynth
connects itself to every new MIDI port it sees, so a normal test port would play out loud
through qsynth.
