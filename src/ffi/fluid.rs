//! Raw bindings to the parts of libfluidsynth (2.x) that Noten uses.
//! Linked by soname, so the -dev package isn't needed.

use std::ffi::{c_char, c_double, c_int, c_uint, c_void};

#[repr(C)]
pub struct FluidSettings {
    _private: [u8; 0],
}
#[repr(C)]
pub struct FluidSynth {
    _private: [u8; 0],
}
#[repr(C)]
pub struct FluidAudioDriver {
    _private: [u8; 0],
}
#[repr(C)]
pub struct FluidSfont {
    _private: [u8; 0],
}
#[repr(C)]
pub struct FluidPreset {
    _private: [u8; 0],
}

pub const FLUID_OK: c_int = 0;
pub const FLUID_FAILED: c_int = -1;

pub const FLUID_PANIC: c_int = 0;
pub const FLUID_ERR: c_int = 1;
pub const FLUID_WARN: c_int = 2;
pub const FLUID_INFO: c_int = 3;
pub const FLUID_DBG: c_int = 4;

pub type FluidLogFn = unsafe extern "C" fn(level: c_int, message: *const c_char, data: *mut c_void);

// FluidSynth's PipeWire driver expects the application to have called pw_init() (qsynth does).
#[link(name = "libpipewire-0.3.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn pw_init(argc: *mut c_int, argv: *mut *mut *mut c_char);
}

pub type GLogFunc = unsafe extern "C" fn(
    domain: *const c_char,
    level: c_int,
    message: *const c_char,
    data: *mut c_void,
);
pub const G_LOG_LEVEL_CRITICAL: c_int = 1 << 3;
pub const G_LOG_LEVEL_WARNING: c_int = 1 << 4;

// Only to mute libinstpatch's harmless GObject warnings while the synth starts.
#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn g_log_set_handler(
        domain: *const c_char,
        levels: c_int,
        func: GLogFunc,
        data: *mut c_void,
    ) -> c_uint;
    pub fn g_log_remove_handler(domain: *const c_char, id: c_uint);
}

#[link(name = "libfluidsynth.so.3", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn new_fluid_settings() -> *mut FluidSettings;
    pub fn delete_fluid_settings(settings: *mut FluidSettings);
    pub fn fluid_settings_setstr(
        s: *mut FluidSettings,
        name: *const c_char,
        v: *const c_char,
    ) -> c_int;
    pub fn fluid_settings_setint(s: *mut FluidSettings, name: *const c_char, v: c_int) -> c_int;
    pub fn fluid_settings_setnum(s: *mut FluidSettings, name: *const c_char, v: c_double) -> c_int;

    pub fn new_fluid_synth(settings: *mut FluidSettings) -> *mut FluidSynth;
    pub fn delete_fluid_synth(synth: *mut FluidSynth);
    pub fn fluid_synth_sfload(
        synth: *mut FluidSynth,
        filename: *const c_char,
        reset_presets: c_int,
    ) -> c_int;
    pub fn fluid_synth_sfunload(synth: *mut FluidSynth, id: c_int, reset_presets: c_int) -> c_int;
    pub fn fluid_synth_get_sfont_by_id(synth: *mut FluidSynth, id: c_int) -> *mut FluidSfont;

    pub fn new_fluid_audio_driver(
        settings: *mut FluidSettings,
        synth: *mut FluidSynth,
    ) -> *mut FluidAudioDriver;
    pub fn delete_fluid_audio_driver(driver: *mut FluidAudioDriver);

    pub fn fluid_synth_noteon(synth: *mut FluidSynth, chan: c_int, key: c_int, vel: c_int)
    -> c_int;
    pub fn fluid_synth_noteoff(synth: *mut FluidSynth, chan: c_int, key: c_int) -> c_int;
    pub fn fluid_synth_cc(synth: *mut FluidSynth, chan: c_int, num: c_int, val: c_int) -> c_int;
    pub fn fluid_synth_pitch_bend(synth: *mut FluidSynth, chan: c_int, val: c_int) -> c_int;
    pub fn fluid_synth_channel_pressure(synth: *mut FluidSynth, chan: c_int, val: c_int) -> c_int;
    pub fn fluid_synth_key_pressure(
        synth: *mut FluidSynth,
        chan: c_int,
        key: c_int,
        val: c_int,
    ) -> c_int;
    pub fn fluid_synth_program_change(synth: *mut FluidSynth, chan: c_int, program: c_int)
    -> c_int;
    pub fn fluid_synth_program_select(
        synth: *mut FluidSynth,
        chan: c_int,
        sfont_id: c_int,
        bank_num: c_int,
        preset_num: c_int,
    ) -> c_int;
    pub fn fluid_synth_get_program(
        synth: *mut FluidSynth,
        chan: c_int,
        sfont_id: *mut c_int,
        bank_num: *mut c_int,
        preset_num: *mut c_int,
    ) -> c_int;
    pub fn fluid_synth_all_notes_off(synth: *mut FluidSynth, chan: c_int) -> c_int;
    pub fn fluid_synth_system_reset(synth: *mut FluidSynth) -> c_int;
    pub fn fluid_synth_write_float(
        synth: *mut FluidSynth,
        len: c_int,
        lout: *mut c_void,
        loff: c_int,
        lincr: c_int,
        rout: *mut c_void,
        roff: c_int,
        rincr: c_int,
    ) -> c_int;

    pub fn fluid_set_log_function(
        level: c_int,
        fun: Option<FluidLogFn>,
        data: *mut c_void,
    ) -> Option<FluidLogFn>;

    pub fn fluid_sfont_iteration_start(sfont: *mut FluidSfont);
    pub fn fluid_sfont_iteration_next(sfont: *mut FluidSfont) -> *mut FluidPreset;
    pub fn fluid_preset_get_name(preset: *mut FluidPreset) -> *const c_char;
    pub fn fluid_preset_get_banknum(preset: *mut FluidPreset) -> c_int;
    pub fn fluid_preset_get_num(preset: *mut FluidPreset) -> c_int;
}
