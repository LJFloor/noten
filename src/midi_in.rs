//! MIDI input from the ALSA sequencer.
//!
//! One thread owns the sequencer handle. It hands every MIDI message to a callback
//! right away (the callback plays it on the synth), keeps the keyboard connected
//! through hotplug (System:Announce), and takes connection changes as commands.

use crate::ffi::alsa_seq::*;
use std::ffi::{CStr, CString, c_int};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

pub const CLIENT_NAME: &str = "Noten";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiMsg {
    NoteOn { chan: u8, key: u8, vel: u8 },
    NoteOff { chan: u8, key: u8 },
    Control { chan: u8, num: u8, val: u8 },
    Program { chan: u8, program: u8 },
    PitchBend { chan: u8, val: i32 },
    ChanPressure { chan: u8, val: u8 },
    KeyPressure { chan: u8, key: u8, val: u8 },
}

/// What one sequencer event means to us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    Midi(MidiMsg),
    /// A client or port came, went or changed: look at the sources again.
    Topology,
}

pub fn decode(ev: &SndSeqEvent) -> Option<Decoded> {
    let b = ev.data_bytes();
    let chan = b[0] & 0x0f;
    let value = i32::from_ne_bytes([b[8], b[9], b[10], b[11]]);
    let param = u32::from_ne_bytes([b[4], b[5], b[6], b[7]]);
    let seven = |v: i32| v.clamp(0, 127) as u8;
    let msg = match ev.kind {
        EV_NOTEON if b[2] == 0 => MidiMsg::NoteOff {
            chan,
            key: b[1] & 0x7f,
        },
        EV_NOTEON => MidiMsg::NoteOn {
            chan,
            key: b[1] & 0x7f,
            vel: b[2] & 0x7f,
        },
        EV_NOTEOFF => MidiMsg::NoteOff {
            chan,
            key: b[1] & 0x7f,
        },
        EV_KEYPRESS => MidiMsg::KeyPressure {
            chan,
            key: b[1] & 0x7f,
            val: b[2] & 0x7f,
        },
        EV_CONTROLLER => MidiMsg::Control {
            chan,
            num: (param & 0x7f) as u8,
            val: seven(value),
        },
        EV_PGMCHANGE => MidiMsg::Program {
            chan,
            program: seven(value),
        },
        EV_CHANPRESS => MidiMsg::ChanPressure {
            chan,
            val: seven(value),
        },
        EV_PITCHBEND => MidiMsg::PitchBend {
            chan,
            val: value.clamp(-8192, 8191),
        },
        EV_CLIENT_START | EV_CLIENT_EXIT | EV_PORT_START | EV_PORT_EXIT | EV_PORT_CHANGE => {
            return Some(Decoded::Topology);
        }
        _ => return None,
    };
    Some(Decoded::Midi(msg))
}

/// The opposite of `decode`, for sending (the fake keyboard used in tests).
pub fn encode(msg: MidiMsg) -> SndSeqEvent {
    let mut ev = SndSeqEvent::default();
    let mut b = [0u8; 12];
    let mut ctrl = |kind: u8, chan: u8, param: u32, value: i32| {
        ev.kind = kind;
        b[0] = chan;
        b[4..8].copy_from_slice(&param.to_ne_bytes());
        b[8..12].copy_from_slice(&value.to_ne_bytes());
    };
    match msg {
        MidiMsg::Control { chan, num, val } => ctrl(EV_CONTROLLER, chan, num as u32, val as i32),
        MidiMsg::Program { chan, program } => ctrl(EV_PGMCHANGE, chan, 0, program as i32),
        MidiMsg::ChanPressure { chan, val } => ctrl(EV_CHANPRESS, chan, 0, val as i32),
        MidiMsg::PitchBend { chan, val } => ctrl(EV_PITCHBEND, chan, 0, val),
        MidiMsg::NoteOn { chan, key, vel } => {
            ev.kind = EV_NOTEON;
            b[..3].copy_from_slice(&[chan, key, vel]);
        }
        MidiMsg::NoteOff { chan, key } => {
            ev.kind = EV_NOTEOFF;
            b[..3].copy_from_slice(&[chan, key, 0]);
        }
        MidiMsg::KeyPressure { chan, key, val } => {
            ev.kind = EV_KEYPRESS;
            b[..3].copy_from_slice(&[chan, key, val]);
        }
    }
    ev.set_data_bytes(b);
    ev.queue = SND_SEQ_QUEUE_DIRECT;
    ev.dest_client = SND_SEQ_ADDRESS_SUBSCRIBERS;
    ev.dest_port = SND_SEQ_ADDRESS_UNKNOWN;
    ev
}

/// A port that can send us MIDI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub client: i32,
    pub port: i32,
    pub client_name: String,
    pub port_name: String,
    /// A kernel client with a sound card: a real keyboard on USB or a MIDI interface.
    pub hardware: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MidiStatus {
    pub sources: Vec<Source>,
    /// The name of another FluidSynth (qsynth) client, if one is running: notes would sound twice.
    pub other_synth: Option<String>,
    /// The client name we connect to; `None` means every hardware source.
    pub wanted: Option<String>,
}

impl MidiStatus {
    pub fn connected(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(|s| s.connected)
    }
}

enum Command {
    /// Connect to this client name only, or (None) to every hardware source.
    Want(Option<String>),
}

pub struct MidiInput {
    status: Arc<Mutex<MidiStatus>>,
    commands: Sender<Command>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MidiInput {
    /// Opens the sequencer and starts the input thread. `on_msg` runs on that thread for every message.
    pub fn start<F>(wanted: Option<String>, on_msg: F) -> Result<MidiInput, String>
    where
        F: FnMut(MidiMsg, Instant) + Send + 'static,
    {
        let seq = Seq::open()?;
        let status = Arc::new(Mutex::new(MidiStatus {
            wanted,
            ..Default::default()
        }));
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let status = status.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("midi-in".into())
                .spawn(move || run(seq, status, rx, stop, on_msg))
                .map_err(|e| e.to_string())?
        };
        Ok(MidiInput {
            status,
            commands: tx,
            stop,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> MidiStatus {
        self.status.lock().unwrap().clone()
    }

    /// Connect to one client by name, or to every hardware source with `None`.
    pub fn want(&self, client_name: Option<String>) {
        let _ = self.commands.send(Command::Want(client_name));
    }
}

impl Drop for MidiInput {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The sequencer handle with our input port.
struct Seq {
    handle: *mut SndSeq,
    port: c_int,
    client: c_int,
}

// Only the input thread uses it after `open`.
unsafe impl Send for Seq {}

impl Seq {
    fn open() -> Result<Seq, String> {
        unsafe {
            let mut handle = std::ptr::null_mut();
            let name = CString::new("default").unwrap();
            let r = snd_seq_open(
                &mut handle,
                name.as_ptr(),
                SND_SEQ_OPEN_INPUT,
                SND_SEQ_NONBLOCK,
            );
            if r < 0 {
                return Err(format!("ALSA sequencer: could not open it ({r})"));
            }
            let cname = CString::new(CLIENT_NAME).unwrap();
            snd_seq_set_client_name(handle, cname.as_ptr());
            let pname = CString::new("Input").unwrap();
            let port = snd_seq_create_simple_port(
                handle,
                pname.as_ptr(),
                SND_SEQ_PORT_CAP_WRITE | SND_SEQ_PORT_CAP_SUBS_WRITE,
                SND_SEQ_PORT_TYPE_MIDI_GENERIC | SND_SEQ_PORT_TYPE_APPLICATION,
            );
            if port < 0 {
                snd_seq_close(handle);
                return Err(format!("ALSA sequencer: could not create a port ({port})"));
            }
            // Hotplug: the system announces clients and ports coming and going.
            snd_seq_connect_from(
                handle,
                port,
                SND_SEQ_CLIENT_SYSTEM as c_int,
                SND_SEQ_PORT_SYSTEM_ANNOUNCE as c_int,
            );
            let client = snd_seq_client_id(handle);
            Ok(Seq {
                handle,
                port,
                client,
            })
        }
    }

    /// Every port that could send us MIDI, plus the name of another FluidSynth if one runs.
    fn scan(&self) -> (Vec<Source>, Option<String>) {
        let mut sources = Vec::new();
        let mut other_synth = None;
        unsafe {
            let mut ci = std::ptr::null_mut();
            let mut pi = std::ptr::null_mut();
            snd_seq_client_info_malloc(&mut ci);
            snd_seq_port_info_malloc(&mut pi);
            snd_seq_client_info_set_client(ci, -1);
            while snd_seq_query_next_client(self.handle, ci) >= 0 {
                let client = snd_seq_client_info_get_client(ci);
                let client_name = text(snd_seq_client_info_get_name(ci));
                if client == SND_SEQ_CLIENT_SYSTEM as c_int || client == self.client {
                    continue;
                }
                if client_name.starts_with("FLUID Synth") || client_name.starts_with("Qsynth") {
                    other_synth = Some(client_name.clone());
                }
                let hardware = snd_seq_client_info_get_type(ci) == SND_SEQ_KERNEL_CLIENT
                    && snd_seq_client_info_get_card(ci) >= 0;
                snd_seq_port_info_set_client(pi, client);
                snd_seq_port_info_set_port(pi, -1);
                while snd_seq_query_next_port(self.handle, pi) >= 0 {
                    let caps = snd_seq_port_info_get_capability(pi);
                    let kind = snd_seq_port_info_get_type(pi);
                    let readable = SND_SEQ_PORT_CAP_READ | SND_SEQ_PORT_CAP_SUBS_READ;
                    if caps & readable != readable
                        || caps & SND_SEQ_PORT_CAP_NO_EXPORT != 0
                        || kind & SND_SEQ_PORT_TYPE_MIDI_GENERIC == 0
                    {
                        continue;
                    }
                    sources.push(Source {
                        client,
                        port: snd_seq_port_info_get_port(pi),
                        client_name: client_name.clone(),
                        port_name: text(snd_seq_port_info_get_name(pi)),
                        hardware,
                        connected: false,
                    });
                }
            }
            snd_seq_port_info_free(pi);
            snd_seq_client_info_free(ci);
        }
        (sources, other_synth)
    }

    fn connect(&self, s: &Source) -> bool {
        // -EBUSY means it's connected already.
        let r = unsafe { snd_seq_connect_from(self.handle, self.port, s.client, s.port) };
        r >= 0 || r == -16
    }

    fn disconnect(&self, s: &Source) {
        unsafe { snd_seq_disconnect_from(self.handle, self.port, s.client, s.port) };
    }
}

impl Drop for Seq {
    fn drop(&mut self) {
        unsafe { snd_seq_close(self.handle) };
    }
}

fn text(p: *const std::ffi::c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

/// Whether we should be connected to this source.
pub fn should_connect(s: &Source, wanted: Option<&str>) -> bool {
    match wanted {
        Some(name) => s.client_name == name,
        None => s.hardware && !s.client_name.starts_with("Midi Through"),
    }
}

/// Looks at the sources again and connects or disconnects to match `wanted`.
fn sync(seq: &Seq, status: &Mutex<MidiStatus>) {
    let (mut sources, other_synth) = seq.scan();
    let mut st = status.lock().unwrap();
    for s in &mut sources {
        let was = st
            .sources
            .iter()
            .any(|o| o.client == s.client && o.port == s.port && o.connected);
        let want = should_connect(s, st.wanted.as_deref());
        if want {
            s.connected = seq.connect(s);
            if s.connected && !was {
                eprintln!(
                    "noten: listening to {} ({}:{})",
                    s.client_name, s.client, s.port
                );
            }
        } else if was {
            seq.disconnect(s);
        }
    }
    st.sources = sources;
    st.other_synth = other_synth;
}

fn run<F>(
    seq: Seq,
    status: Arc<Mutex<MidiStatus>>,
    commands: Receiver<Command>,
    stop: Arc<AtomicBool>,
    mut on_msg: F,
) where
    F: FnMut(MidiMsg, Instant),
{
    sync(&seq, &status);
    let mut pfds: Vec<PollFd> = unsafe {
        let n = snd_seq_poll_descriptors_count(seq.handle, POLLIN).max(1) as usize;
        let mut v: Vec<PollFd> = (0..n)
            .map(|_| PollFd {
                fd: -1,
                events: 0,
                revents: 0,
            })
            .collect();
        let got = snd_seq_poll_descriptors(seq.handle, v.as_mut_ptr(), n as u32, POLLIN);
        v.truncate(got.max(0) as usize);
        v
    };

    while !stop.load(Ordering::Relaxed) {
        while let Ok(cmd) = commands.try_recv() {
            match cmd {
                Command::Want(w) => {
                    status.lock().unwrap().wanted = w;
                    sync(&seq, &status);
                }
            }
        }

        // Wakes at once on input; the timeout is only for commands and stopping.
        unsafe { poll(pfds.as_mut_ptr(), pfds.len() as u64, 100) };

        let mut topology = false;
        loop {
            let mut ev: *mut SndSeqEvent = std::ptr::null_mut();
            let r = unsafe { snd_seq_event_input(seq.handle, &mut ev) };
            if r == -ENOSPC {
                eprintln!("noten: MIDI input overran; some events were lost");
                continue;
            }
            if r < 0 || ev.is_null() {
                break; // -EAGAIN: nothing more to read
            }
            let ev = unsafe { *ev };
            match decode(&ev) {
                Some(Decoded::Midi(msg)) => on_msg(msg, Instant::now()),
                Some(Decoded::Topology) => topology = true,
                None => {}
            }
        }
        if topology {
            sync(&seq, &status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_what_encode_makes() {
        let msgs = [
            MidiMsg::NoteOn {
                chan: 3,
                key: 60,
                vel: 100,
            },
            MidiMsg::NoteOff { chan: 0, key: 21 },
            MidiMsg::Control {
                chan: 0,
                num: 64,
                val: 127,
            },
            MidiMsg::Program {
                chan: 1,
                program: 40,
            },
            MidiMsg::PitchBend {
                chan: 0,
                val: -8192,
            },
            MidiMsg::PitchBend { chan: 0, val: 8191 },
            MidiMsg::ChanPressure { chan: 9, val: 5 },
            MidiMsg::KeyPressure {
                chan: 2,
                key: 70,
                val: 33,
            },
        ];
        for m in msgs {
            assert_eq!(decode(&encode(m)), Some(Decoded::Midi(m)));
        }
    }

    #[test]
    fn decodes_known_bytes() {
        // Note on, channel 0, middle C, velocity 90, as the kernel would hand it over.
        let mut ev = SndSeqEvent {
            kind: EV_NOTEON,
            ..Default::default()
        };
        ev.set_data_bytes([0, 60, 90, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            decode(&ev),
            Some(Decoded::Midi(MidiMsg::NoteOn {
                chan: 0,
                key: 60,
                vel: 90
            }))
        );
        // Velocity 0 is a note off.
        ev.set_data_bytes([0, 60, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            decode(&ev),
            Some(Decoded::Midi(MidiMsg::NoteOff { chan: 0, key: 60 }))
        );
        // Sustain pedal down: controller 64, value 127.
        let mut ev = SndSeqEvent {
            kind: EV_CONTROLLER,
            ..Default::default()
        };
        let mut b = [0u8; 12];
        b[4..8].copy_from_slice(&64u32.to_ne_bytes());
        b[8..12].copy_from_slice(&127i32.to_ne_bytes());
        ev.set_data_bytes(b);
        assert_eq!(
            decode(&ev),
            Some(Decoded::Midi(MidiMsg::Control {
                chan: 0,
                num: 64,
                val: 127
            }))
        );
        // A port appearing (hotplug) and active sensing (ignored).
        assert_eq!(
            decode(&SndSeqEvent {
                kind: EV_PORT_START,
                ..Default::default()
            }),
            Some(Decoded::Topology)
        );
        assert_eq!(
            decode(&SndSeqEvent {
                kind: 42,
                ..Default::default()
            }),
            None
        );
    }

    #[test]
    fn connects_to_hardware_or_the_named_client() {
        let src = |name: &str, hw: bool| Source {
            client: 1,
            port: 0,
            client_name: name.into(),
            port_name: String::new(),
            hardware: hw,
            connected: false,
        };
        assert!(should_connect(&src("USB MIDI Keyboard", true), None));
        assert!(!should_connect(&src("Midi Through", true), None));
        assert!(!should_connect(&src("VMPK Output", false), None));
        assert!(should_connect(
            &src("VMPK Output", false),
            Some("VMPK Output")
        ));
        assert!(!should_connect(
            &src("USB MIDI Keyboard", true),
            Some("VMPK Output")
        ));
    }
}
