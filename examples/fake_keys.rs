//! A fake keyboard for tests: an ALSA sequencer client "Noten Fake Keys" that plays a
//! fixed phrase with the sustain pedal into a running Noten.
//!
//! Its port is NO_EXPORT, so no other client can connect to it, and every event is
//! addressed to Noten's port alone, never to subscribers. That keeps synths that
//! auto-connect to new ports (qsynth does) from playing the phrase out loud.
//!
//! usage: fake_keys [--demo] [--loop]
//!   --demo   four bars of music (C, Am, F, G) instead of the test phrase; used for the
//!            README screenshot
//!   --loop   play it again and again

use noten::ffi::alsa_seq::*;
use noten::midi_in::{CLIENT_NAME, MidiMsg, encode};
use std::ffi::CString;
use std::time::Duration;

const NAME: &str = "Noten Fake Keys";

fn phrase() -> Vec<(u64, MidiMsg)> {
    use MidiMsg::*;
    let mut p = Vec::new();
    // A C major scale up, getting louder.
    for (i, key) in [60u8, 62, 64, 65, 67, 69, 71, 72].into_iter().enumerate() {
        let vel = 40 + i as u8 * 12;
        p.push((0, NoteOn { chan: 0, key, vel }));
        p.push((180, NoteOff { chan: 0, key }));
        p.push((
            20,
            Control {
                chan: 0,
                num: 1,
                val: 0,
            },
        )); // a harmless CC as a spacer
    }
    // Pedal down, short chord that the pedal holds, a low note, pedal up.
    p.push((
        100,
        Control {
            chan: 0,
            num: 64,
            val: 127,
        },
    ));
    for key in [48u8, 52, 55] {
        p.push((
            0,
            NoteOn {
                chan: 0,
                key,
                vel: 100,
            },
        ));
    }
    p.push((300, NoteOff { chan: 0, key: 48 }));
    p.push((0, NoteOff { chan: 0, key: 52 }));
    p.push((0, NoteOff { chan: 0, key: 55 }));
    p.push((
        200,
        NoteOn {
            chan: 0,
            key: 21,
            vel: 127,
        },
    )); // lowest key of an 88
    p.push((
        100,
        NoteOn {
            chan: 0,
            key: 108,
            vel: 127,
        },
    )); // highest key
    p.push((400, NoteOff { chan: 0, key: 21 }));
    p.push((0, NoteOff { chan: 0, key: 108 }));
    p.push((
        500,
        Control {
            chan: 0,
            num: 64,
            val: 0,
        },
    ));
    p.push((
        600,
        Control {
            chan: 0,
            num: 1,
            val: 0,
        },
    ));
    p
}

/// Four bars: left-hand arpeggios held by the pedal (changed each bar), a melody on top.
fn demo() -> Vec<(u64, MidiMsg)> {
    use MidiMsg::*;
    const EIGHTH: u64 = 190;
    const BAR: u64 = 8 * EIGHTH;
    let arpeggios: [[u8; 8]; 4] = [
        [48, 55, 60, 64, 67, 64, 60, 55], // C
        [45, 52, 57, 60, 64, 60, 57, 52], // Am
        [41, 48, 53, 57, 60, 57, 53, 48], // F
        [43, 50, 55, 59, 62, 59, 55, 50], // G
    ];
    // (start, length) in eighths, key, velocity
    let melody: [&[(u64, u64, u8, u8)]; 4] = [
        &[(0, 4, 76, 96), (4, 2, 79, 88), (6, 2, 77, 80)],
        &[(0, 4, 76, 100), (4, 4, 72, 84)],
        &[(0, 3, 77, 98), (3, 1, 76, 70), (4, 4, 81, 110)],
        &[(0, 2, 79, 92), (2, 2, 83, 96), (4, 4, 86, 118)],
    ];

    // (time in ms, order at equal times, message): note offs, then the pedal, then note ons.
    let mut ev: Vec<(u64, u8, MidiMsg)> = Vec::new();
    let pedal = |val| Control {
        chan: 0,
        num: 64,
        val,
    };
    for bar in 0..4u64 {
        let t0 = bar * BAR;
        ev.push((t0, 1, pedal(0)));
        ev.push((t0 + 30, 1, pedal(127)));
        for (i, &key) in arpeggios[bar as usize].iter().enumerate() {
            let t = t0 + i as u64 * EIGHTH;
            let vel = 58 + (i as u8 % 4) * 8;
            ev.push((t, 2, NoteOn { chan: 0, key, vel }));
            ev.push((t + 150, 0, NoteOff { chan: 0, key }));
        }
        for &(start, len, key, vel) in melody[bar as usize] {
            let t = t0 + start * EIGHTH;
            ev.push((t, 2, NoteOn { chan: 0, key, vel }));
            ev.push((t + len * EIGHTH - 25, 0, NoteOff { chan: 0, key }));
        }
    }
    ev.push((4 * BAR, 1, pedal(0)));
    ev.sort_by_key(|(t, order, _)| (*t, *order));

    let mut last = 0;
    ev.into_iter()
        .map(|(t, _, msg)| {
            let delay = t - last;
            last = t;
            (delay, msg)
        })
        .collect()
}

fn main() {
    let mut repeat = false;
    let mut play_demo = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--loop" => repeat = true,
            "--demo" => play_demo = true,
            _ => panic!("usage: fake_keys [--demo] [--loop]"),
        }
    }
    let events = if play_demo { demo() } else { phrase() };

    unsafe {
        let mut seq = std::ptr::null_mut();
        let dev = CString::new("default").unwrap();
        assert!(
            snd_seq_open(&mut seq, dev.as_ptr(), SND_SEQ_OPEN_OUTPUT, 0) >= 0,
            "open sequencer"
        );
        let name = CString::new(NAME).unwrap();
        snd_seq_set_client_name(seq, name.as_ptr());
        let pname = CString::new("Out").unwrap();
        let port = snd_seq_create_simple_port(
            seq,
            pname.as_ptr(),
            SND_SEQ_PORT_CAP_READ | SND_SEQ_PORT_CAP_NO_EXPORT,
            SND_SEQ_PORT_TYPE_MIDI_GENERIC | SND_SEQ_PORT_TYPE_APPLICATION,
        );
        assert!(port >= 0, "create port");
        let Some(noten) = find_client(seq, CLIENT_NAME) else {
            eprintln!("fake_keys: no \"{CLIENT_NAME}\" client is running; start Noten first");
            std::process::exit(1);
        };
        eprintln!(
            "fake_keys: {NAME} is {}:{port}, playing to {CLIENT_NAME} ({noten}:0)",
            snd_seq_client_id(seq)
        );

        loop {
            for &(delay, msg) in &events {
                std::thread::sleep(Duration::from_millis(delay));
                // Addressed to Noten's port only, never to subscribers.
                let mut ev = encode(msg);
                ev.source_port = port as u8;
                ev.dest_client = noten as u8;
                ev.dest_port = 0;
                let r = snd_seq_event_output_direct(seq, &mut ev);
                assert!(r >= 0, "send failed: {r}");
            }
            if !repeat {
                break;
            }
        }
        snd_seq_close(seq);
    }
}

/// The id of the sequencer client with this exact name.
unsafe fn find_client(seq: *mut SndSeq, name: &str) -> Option<i32> {
    unsafe {
        let mut ci = std::ptr::null_mut();
        snd_seq_client_info_malloc(&mut ci);
        snd_seq_client_info_set_client(ci, -1);
        let mut found = None;
        while snd_seq_query_next_client(seq, ci) >= 0 {
            let n = std::ffi::CStr::from_ptr(snd_seq_client_info_get_name(ci));
            if n.to_bytes() == name.as_bytes() {
                found = Some(snd_seq_client_info_get_client(ci));
                break;
            }
        }
        snd_seq_client_info_free(ci);
        found
    }
}
