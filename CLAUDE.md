# Noten

A Rust piano-roll player for a MIDI keyboard; it replaces qsynth. See README.md for what it
does, how it's built and how to test it. The repo is public: keep personal or
machine-specific details (paths, device names, user names) out of it.

## Rules

- If `cargo` isn't on PATH, it's in `~/.cargo/bin`.
- **Own FFI, no wrapper crates** for FluidSynth, ALSA, PipeWire and GLib (`src/ffi/`),
  linked by soname with `+verbatim` (`libfluidsynth.so.3` etc.), so no `-dev` packages are
  needed. Do small things ourselves; eframe is the only dependency.
- The MIDI thread plays the synth **before** anything goes to the UI. Keep it that way:
  nothing on that path may wait for the window.
- FluidSynth's PipeWire driver needs `pw_init()` first (done once in `synth.rs`).
- The audio stream gets its name from `PIPEWIRE_PROPS` (`STREAM_PROPS` in `synth.rs`). Do not
  give it a `media.role`: WirePlumber saves volume by role first, so the stream would share
  its volume with other apps.
- The synth settings match qsynth's (see `Synth::create`). Don't change them without
  asking.
- CI (`.github/workflows/ci.yml`) runs fmt, clippy with `-D warnings`, the tests and a
  release build. Keep all of them green.

## Testing

- `cargo test` needs no keyboard, screen or speakers.
- GUI checks only on the private Xvfb screen: `scripts/xs.sh` (`scripts/get-xvfb.sh` once).
  **Never open a window on the developer's display, play sound on their speakers, or
  connect to their real MIDI keyboard without asking first and getting a yes.**
- qsynth auto-connects to every new readable MIDI port. Test senders must use a NO_EXPORT
  port and address Noten directly, like `examples/fake_keys.rs`. Never send to subscribers.
- If it sounds odd, first check whether qsynth runs too (`pgrep -a qsynth`). Both playing at
  once sounds wrong.
- `scripts/readme-shot.sh` remakes `docs/screenshot.png` after visual changes.
