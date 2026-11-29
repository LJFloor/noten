//! The piano roll's state: which notes sound, for how long, and what the pedal does.
//! Pure logic with explicit times, so it's tested without a window.

use crate::midi_in::MidiMsg;
use std::time::{Duration, Instant};

const SUSTAIN: u8 = 64;
const ALL_SOUND_OFF: u8 = 120;
const ALL_NOTES_OFF: u8 = 123;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub chan: u8,
    pub key: u8,
    pub vel: u8,
    pub start: Instant,
    /// When the key went up. `None` while it's held.
    pub release: Option<Instant>,
    /// When the note stopped sounding: the key release, or the pedal release if the pedal held it.
    pub end: Option<Instant>,
}

impl Bar {
    pub fn sounding(&self) -> bool {
        self.end.is_none()
    }
    pub fn held(&self) -> bool {
        self.release.is_none()
    }
}

/// A stretch of time with the sustain pedal down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PedalSpan {
    pub chan: u8,
    pub start: Instant,
    pub end: Option<Instant>,
}

#[derive(Default)]
pub struct Roll {
    bars: Vec<Bar>,
    pedal_spans: Vec<PedalSpan>,
    pedal: [bool; 16],
    /// The channel of the last note played: the instrument picker works on it.
    pub last_chan: u8,
}

impl Roll {
    pub fn new() -> Roll {
        Roll::default()
    }

    pub fn bars(&self) -> &[Bar] {
        &self.bars
    }

    pub fn pedal_spans(&self) -> &[PedalSpan] {
        &self.pedal_spans
    }

    pub fn pedal_down(&self, chan: u8) -> bool {
        self.pedal[chan as usize & 15]
    }

    pub fn any_pedal_down(&self) -> bool {
        self.pedal.iter().any(|p| *p)
    }

    /// Something is still sounding or moving: the view keeps repainting.
    pub fn is_active(&self) -> bool {
        !self.bars.is_empty() || !self.pedal_spans.is_empty()
    }

    pub fn apply(&mut self, msg: MidiMsg, at: Instant) {
        match msg {
            MidiMsg::NoteOn { chan, key, vel } => {
                // Striking a key that still sounds (held or by the pedal) ends the old note.
                self.end_note(chan, key, at);
                self.bars.push(Bar {
                    chan,
                    key,
                    vel,
                    start: at,
                    release: None,
                    end: None,
                });
                self.last_chan = chan;
            }
            MidiMsg::NoteOff { chan, key } => {
                let pedal = self.pedal_down(chan);
                if let Some(b) = self
                    .bars
                    .iter_mut()
                    .rev()
                    .find(|b| b.chan == chan && b.key == key && b.held())
                {
                    b.release = Some(at);
                    if !pedal {
                        b.end = Some(at);
                    }
                }
            }
            MidiMsg::Control {
                chan,
                num: SUSTAIN,
                val,
            } => self.set_pedal(chan, val >= 64, at),
            MidiMsg::Control {
                chan,
                num: ALL_SOUND_OFF | ALL_NOTES_OFF,
                ..
            } => {
                self.set_pedal(chan, false, at);
                for b in self
                    .bars
                    .iter_mut()
                    .filter(|b| b.chan == chan && b.sounding())
                {
                    b.release.get_or_insert(at);
                    b.end = Some(at);
                }
            }
            _ => {}
        }
    }

    fn end_note(&mut self, chan: u8, key: u8, at: Instant) {
        for b in self
            .bars
            .iter_mut()
            .filter(|b| b.chan == chan && b.key == key && b.sounding())
        {
            b.release.get_or_insert(at);
            b.end = Some(at);
        }
    }

    fn set_pedal(&mut self, chan: u8, down: bool, at: Instant) {
        let c = chan as usize & 15;
        if self.pedal[c] == down {
            return;
        }
        self.pedal[c] = down;
        if down {
            self.pedal_spans.push(PedalSpan {
                chan,
                start: at,
                end: None,
            });
        } else {
            if let Some(s) = self
                .pedal_spans
                .iter_mut()
                .rev()
                .find(|s| s.chan == chan && s.end.is_none())
            {
                s.end = Some(at);
            }
            // Released keys that the pedal was holding stop now.
            for b in self
                .bars
                .iter_mut()
                .filter(|b| b.chan == chan && !b.held() && b.sounding())
            {
                b.end = Some(at);
            }
        }
    }

    /// Ends everything at once (the panic button), e.g. after the synth was reset.
    pub fn clear(&mut self, at: Instant) {
        for c in 0..16 {
            self.set_pedal(c, false, at);
        }
        for b in self.bars.iter_mut().filter(|b| b.sounding()) {
            b.release.get_or_insert(at);
            b.end = Some(at);
        }
    }

    /// Forgets what ended longer ago than `keep`: it has scrolled off the top.
    pub fn prune(&mut self, now: Instant, keep: Duration) {
        let gone =
            |end: Option<Instant>| end.is_some_and(|e| now.saturating_duration_since(e) > keep);
        self.bars.retain(|b| !gone(b.end));
        self.pedal_spans.retain(|s| !gone(s.end));
    }

    /// Whether a key is down now, and whether it only sounds through the pedal.
    pub fn key_state(&self, key: u8) -> Option<KeyState> {
        let mut state = None;
        for b in self.bars.iter().filter(|b| b.key == key && b.sounding()) {
            if b.held() {
                return Some(KeyState::Held {
                    vel: b.vel,
                    chan: b.chan,
                });
            }
            state = Some(KeyState::Sustained {
                vel: b.vel,
                chan: b.chan,
            });
        }
        state
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyState {
    Held { vel: u8, chan: u8 },
    Sustained { vel: u8, chan: u8 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use MidiMsg::*;

    fn t(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn a_note_starts_and_ends() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 0),
        );
        assert_eq!(r.key_state(60), Some(KeyState::Held { vel: 90, chan: 0 }));
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 500));
        let b = r.bars()[0];
        assert_eq!((b.release, b.end), (Some(t(b0, 500)), Some(t(b0, 500))));
        assert_eq!(r.key_state(60), None);
    }

    #[test]
    fn the_pedal_holds_released_notes_until_it_goes_up() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            Control {
                chan: 0,
                num: 64,
                val: 127,
            },
            t(b0, 0),
        );
        assert!(r.pedal_down(0));
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 100),
        );
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 300));
        let b = r.bars()[0];
        assert_eq!(b.release, Some(t(b0, 300)));
        assert!(b.sounding(), "the pedal keeps it sounding");
        assert_eq!(
            r.key_state(60),
            Some(KeyState::Sustained { vel: 90, chan: 0 })
        );

        // A note still held when the pedal goes up keeps sounding.
        r.apply(
            NoteOn {
                chan: 0,
                key: 64,
                vel: 80,
            },
            t(b0, 400),
        );
        r.apply(
            Control {
                chan: 0,
                num: 64,
                val: 0,
            },
            t(b0, 900),
        );
        assert_eq!(r.bars()[0].end, Some(t(b0, 900)));
        assert!(r.bars()[1].sounding());
        assert_eq!(r.pedal_spans()[0].end, Some(t(b0, 900)));
        assert!(!r.any_pedal_down());
    }

    #[test]
    fn the_pedal_is_per_channel() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            Control {
                chan: 1,
                num: 64,
                val: 127,
            },
            t(b0, 0),
        );
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 0),
        );
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 10));
        assert!(!r.bars()[0].sounding());
    }

    #[test]
    fn striking_a_sustained_key_again_ends_the_old_note() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            Control {
                chan: 0,
                num: 64,
                val: 127,
            },
            t(b0, 0),
        );
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 0),
        );
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 100));
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 50,
            },
            t(b0, 200),
        );
        assert_eq!(r.bars()[0].end, Some(t(b0, 200)));
        assert_eq!(r.key_state(60), Some(KeyState::Held { vel: 50, chan: 0 }));
        // Its note off releases the new bar, not the old one.
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 300));
        assert_eq!(r.bars()[0].release, Some(t(b0, 100)));
        assert_eq!(r.bars()[1].release, Some(t(b0, 300)));
    }

    #[test]
    fn all_notes_off_ends_everything_on_the_channel() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            Control {
                chan: 0,
                num: 64,
                val: 127,
            },
            t(b0, 0),
        );
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 0),
        );
        r.apply(
            NoteOn {
                chan: 2,
                key: 62,
                vel: 90,
            },
            t(b0, 0),
        );
        r.apply(
            Control {
                chan: 0,
                num: 123,
                val: 0,
            },
            t(b0, 50),
        );
        assert!(!r.bars()[0].sounding() && r.bars()[1].sounding());
        assert!(!r.pedal_down(0));
        r.clear(t(b0, 60));
        assert!(r.bars().iter().all(|b| !b.sounding()));
    }

    #[test]
    fn prune_drops_only_what_scrolled_away() {
        let b0 = Instant::now();
        let mut r = Roll::new();
        r.apply(
            NoteOn {
                chan: 0,
                key: 60,
                vel: 90,
            },
            t(b0, 0),
        );
        r.apply(NoteOff { chan: 0, key: 60 }, t(b0, 100));
        r.apply(
            NoteOn {
                chan: 0,
                key: 62,
                vel: 90,
            },
            t(b0, 0),
        ); // still held
        r.prune(t(b0, 2000), Duration::from_secs(5));
        assert_eq!(r.bars().len(), 2);
        r.prune(t(b0, 6000), Duration::from_secs(5));
        assert_eq!(r.bars().len(), 1);
        assert_eq!(r.bars()[0].key, 62);
        assert!(r.is_active());
    }
}
