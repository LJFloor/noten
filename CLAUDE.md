# Noten

A Rust piano-roll player for a MIDI keyboard; it replaces qsynth. See README.md for what it
does, how it's built and how to test it.

## Rules

- Cargo is `~/.cargo/bin/cargo` (not on PATH).
- **Own FFI, no wrapper crates** for FluidSynth, ALSA, PipeWire and GLib (`src/ffi/`), linked
  by soname with `+verbatim` (`libfluidsynth.so.3` etc.). The machine has no `-dev`
  packages. Do small things ourselves; eframe is the only dependency.
- The MIDI thread plays the synth **before** anything goes to the UI. Keep it that way:
  nothing on that path may wait for the window.
- FluidSynth's PipeWire driver needs `pw_init()` first (done once in `synth.rs`).
- Synth settings mirror the user's `~/.config/rncbc.org/Qsynth.conf`. Don't change them
  without asking.

## Testing

- `cargo test` needs no keyboard, screen or speakers.
- GUI checks only on the private Xvfb screen: `scripts/xs.sh` (`scripts/get-xvfb.sh` once).
  **Never open a window on the user's display, play sound on their speakers, or touch
  their Casio (client 28) without asking first and getting a yes.**
- qsynth auto-connects to every new readable MIDI port. Test senders must use a NO_EXPORT
  port and address Noten directly, like `examples/fake_keys.rs`. Never send to subscribers.
- If the user says it sounds odd, first check `pgrep -a qsynth`. Both playing at once
  sounds wrong.
