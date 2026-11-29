//! Raw bindings to the ALSA sequencer API in libasound.so.2.
//! Only what Noten needs; linked by soname, so libasound2-dev isn't needed.

use std::ffi::{c_char, c_int, c_short, c_uint};

#[repr(C)]
pub struct SndSeq {
    _private: [u8; 0],
}
#[repr(C)]
pub struct SndSeqClientInfo {
    _private: [u8; 0],
}
#[repr(C)]
pub struct SndSeqPortInfo {
    _private: [u8; 0],
}

/// `snd_seq_event_t` from <alsa/seq_event.h>: 28 bytes.
/// The 12-byte `data` union is kept as raw bytes and decoded in `midi_in`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SndSeqEvent {
    pub kind: u8,
    pub flags: u8,
    pub tag: u8,
    pub queue: u8,
    /// `snd_seq_timestamp_t` (tick or {sec, nsec}).
    pub time: [u32; 2],
    pub source_client: u8,
    pub source_port: u8,
    pub dest_client: u8,
    pub dest_port: u8,
    /// The data union, aligned like the C one (it holds 32-bit fields).
    pub data: [u32; 3],
}

impl SndSeqEvent {
    pub fn data_bytes(&self) -> [u8; 12] {
        let mut b = [0u8; 12];
        for (i, w) in self.data.iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&w.to_ne_bytes());
        }
        b
    }

    pub fn set_data_bytes(&mut self, b: [u8; 12]) {
        for i in 0..3 {
            self.data[i] = u32::from_ne_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        }
    }
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

pub const POLLIN: c_short = 0x001;

pub const SND_SEQ_OPEN_OUTPUT: c_int = 1;
pub const SND_SEQ_OPEN_INPUT: c_int = 2;
pub const SND_SEQ_NONBLOCK: c_int = 1;

pub const SND_SEQ_PORT_CAP_READ: c_uint = 1 << 0;
pub const SND_SEQ_PORT_CAP_WRITE: c_uint = 1 << 1;
pub const SND_SEQ_PORT_CAP_SUBS_READ: c_uint = 1 << 5;
pub const SND_SEQ_PORT_CAP_SUBS_WRITE: c_uint = 1 << 6;
pub const SND_SEQ_PORT_CAP_NO_EXPORT: c_uint = 1 << 7;

pub const SND_SEQ_PORT_TYPE_MIDI_GENERIC: c_uint = 1 << 1;
pub const SND_SEQ_PORT_TYPE_SYNTHESIZER: c_uint = 1 << 18;
pub const SND_SEQ_PORT_TYPE_APPLICATION: c_uint = 1 << 20;

pub const SND_SEQ_USER_CLIENT: c_int = 1;
pub const SND_SEQ_KERNEL_CLIENT: c_int = 2;

pub const SND_SEQ_CLIENT_SYSTEM: u8 = 0;
pub const SND_SEQ_PORT_SYSTEM_ANNOUNCE: u8 = 1;
pub const SND_SEQ_ADDRESS_SUBSCRIBERS: u8 = 254;
pub const SND_SEQ_ADDRESS_UNKNOWN: u8 = 253;
pub const SND_SEQ_QUEUE_DIRECT: u8 = 253;

// Event types (snd_seq_event_type).
pub const EV_NOTEON: u8 = 6;
pub const EV_NOTEOFF: u8 = 7;
pub const EV_KEYPRESS: u8 = 8;
pub const EV_CONTROLLER: u8 = 10;
pub const EV_PGMCHANGE: u8 = 11;
pub const EV_CHANPRESS: u8 = 12;
pub const EV_PITCHBEND: u8 = 13;
pub const EV_CLIENT_START: u8 = 60;
pub const EV_CLIENT_EXIT: u8 = 61;
pub const EV_PORT_START: u8 = 63;
pub const EV_PORT_EXIT: u8 = 64;
pub const EV_PORT_CHANGE: u8 = 65;

pub const EAGAIN: c_int = 11;
pub const ENOSPC: c_int = 28;

#[link(name = "libasound.so.2", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn snd_seq_open(
        handle: *mut *mut SndSeq,
        name: *const c_char,
        streams: c_int,
        mode: c_int,
    ) -> c_int;
    pub fn snd_seq_close(handle: *mut SndSeq) -> c_int;
    pub fn snd_seq_set_client_name(handle: *mut SndSeq, name: *const c_char) -> c_int;
    pub fn snd_seq_client_id(handle: *mut SndSeq) -> c_int;
    pub fn snd_seq_create_simple_port(
        handle: *mut SndSeq,
        name: *const c_char,
        caps: c_uint,
        kind: c_uint,
    ) -> c_int;
    pub fn snd_seq_connect_from(
        handle: *mut SndSeq,
        my_port: c_int,
        src_client: c_int,
        src_port: c_int,
    ) -> c_int;
    pub fn snd_seq_disconnect_from(
        handle: *mut SndSeq,
        my_port: c_int,
        src_client: c_int,
        src_port: c_int,
    ) -> c_int;
    pub fn snd_seq_connect_to(
        handle: *mut SndSeq,
        my_port: c_int,
        dest_client: c_int,
        dest_port: c_int,
    ) -> c_int;
    pub fn snd_seq_event_input(handle: *mut SndSeq, ev: *mut *mut SndSeqEvent) -> c_int;
    pub fn snd_seq_event_output_direct(handle: *mut SndSeq, ev: *mut SndSeqEvent) -> c_int;
    pub fn snd_seq_poll_descriptors_count(handle: *mut SndSeq, events: c_short) -> c_int;
    pub fn snd_seq_poll_descriptors(
        handle: *mut SndSeq,
        pfds: *mut PollFd,
        space: c_uint,
        events: c_short,
    ) -> c_int;

    pub fn snd_seq_client_info_malloc(ptr: *mut *mut SndSeqClientInfo) -> c_int;
    pub fn snd_seq_client_info_free(ptr: *mut SndSeqClientInfo);
    pub fn snd_seq_client_info_set_client(info: *mut SndSeqClientInfo, client: c_int);
    pub fn snd_seq_client_info_get_client(info: *const SndSeqClientInfo) -> c_int;
    pub fn snd_seq_client_info_get_name(info: *mut SndSeqClientInfo) -> *const c_char;
    pub fn snd_seq_client_info_get_type(info: *const SndSeqClientInfo) -> c_int;
    pub fn snd_seq_client_info_get_card(info: *const SndSeqClientInfo) -> c_int;
    pub fn snd_seq_query_next_client(handle: *mut SndSeq, info: *mut SndSeqClientInfo) -> c_int;
    pub fn snd_seq_get_any_client_info(
        handle: *mut SndSeq,
        client: c_int,
        info: *mut SndSeqClientInfo,
    ) -> c_int;

    pub fn snd_seq_port_info_malloc(ptr: *mut *mut SndSeqPortInfo) -> c_int;
    pub fn snd_seq_port_info_free(ptr: *mut SndSeqPortInfo);
    pub fn snd_seq_port_info_set_client(info: *mut SndSeqPortInfo, client: c_int);
    pub fn snd_seq_port_info_set_port(info: *mut SndSeqPortInfo, port: c_int);
    pub fn snd_seq_port_info_get_client(info: *const SndSeqPortInfo) -> c_int;
    pub fn snd_seq_port_info_get_port(info: *const SndSeqPortInfo) -> c_int;
    pub fn snd_seq_port_info_get_name(info: *const SndSeqPortInfo) -> *const c_char;
    pub fn snd_seq_port_info_get_capability(info: *const SndSeqPortInfo) -> c_uint;
    pub fn snd_seq_port_info_get_type(info: *const SndSeqPortInfo) -> c_uint;
    pub fn snd_seq_query_next_port(handle: *mut SndSeq, info: *mut SndSeqPortInfo) -> c_int;
    pub fn snd_seq_get_any_port_info(
        handle: *mut SndSeq,
        client: c_int,
        port: c_int,
        info: *mut SndSeqPortInfo,
    ) -> c_int;
}

#[link(name = "c")]
unsafe extern "C" {
    pub fn poll(fds: *mut PollFd, nfds: u64, timeout: c_int) -> c_int;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn event_matches_c_layout() {
        assert_eq!(size_of::<SndSeqEvent>(), 28);
        assert_eq!(align_of::<SndSeqEvent>(), 4);
        assert_eq!(offset_of!(SndSeqEvent, time), 4);
        assert_eq!(offset_of!(SndSeqEvent, source_client), 12);
        assert_eq!(offset_of!(SndSeqEvent, dest_client), 14);
        assert_eq!(offset_of!(SndSeqEvent, data), 16);
    }
}
