//! A safe wrapper around one FluidSynth instance, set up like the user's qsynth.

use crate::ffi::fluid::*;
use crate::midi_in::MidiMsg;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

pub const DEFAULT_SOUNDFONT: &str = "/usr/share/sounds/sf2/default-GM.sf2";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub bank: i32,
    pub program: i32,
    pub name: String,
}

/// The loaded soundfont and its instruments.
#[derive(Debug)]
pub struct SoundFont {
    pub id: c_int,
    pub path: PathBuf,
    /// Sorted by bank and program.
    pub presets: Vec<Preset>,
}

impl SoundFont {
    pub fn preset(&self, bank: i32, program: i32) -> Option<&Preset> {
        self.presets
            .iter()
            .find(|p| p.bank == bank && p.program == program)
    }
}

pub struct Synth {
    settings: *mut FluidSettings,
    synth: *mut FluidSynth,
    driver: *mut FluidAudioDriver,
    /// Swapped by `load_soundfont` while the MIDI thread keeps playing.
    font: Mutex<Arc<SoundFont>>,
}

// FluidSynth's synth API is thread-safe ("synth.threadsafe-api" is on by default),
// so the MIDI thread and the UI thread may both call into it.
unsafe impl Send for Synth {}
unsafe impl Sync for Synth {}

fn cstr(s: &str) -> CString {
    CString::new(s).expect("no NUL in setting names")
}

/// FluidSynth's messages go to stderr as "fluidsynth: …", minus the SDL3 note:
/// FluidSynth was built with SDL3 support that Noten never uses.
unsafe extern "C" fn log_message(level: c_int, message: *const c_char, _data: *mut c_void) {
    if message.is_null() {
        return;
    }
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if text.contains("SDL3 not initialized") {
        return;
    }
    let kind = match level {
        FLUID_PANIC => "panic",
        FLUID_ERR => "error",
        FLUID_WARN => "warning",
        _ => return, // info and debug stay quiet
    };
    eprintln!("fluidsynth: {kind}: {text}");
}

unsafe extern "C" fn drop_glib_message(
    _d: *const c_char,
    _l: c_int,
    _m: *const c_char,
    _data: *mut c_void,
) {
}

/// Props for the audio stream: its own name and no `media.role`. WirePlumber saves a
/// stream's volume by role before name, so FluidSynth's role "Music" shares one volume
/// with every other music stream. FluidSynth has no setting for the name, but PipeWire
/// reads `PIPEWIRE_PROPS` when it makes the stream.
pub const STREAM_PROPS: &str = "{ node.name = Noten media.name = Noten application.name = Noten \
                                application.id = noten media.role = null }";

/// Sets `PIPEWIRE_PROPS` to [`STREAM_PROPS`], unless the user set it already.
///
/// # Safety
/// Call it before any other thread starts: changing the environment is not thread-safe.
pub unsafe fn name_audio_stream() {
    if std::env::var_os("PIPEWIRE_PROPS").is_none() {
        unsafe { std::env::set_var("PIPEWIRE_PROPS", STREAM_PROPS) };
    }
}

static INIT: Once = Once::new();

fn init_once() {
    INIT.call_once(|| unsafe {
        for level in [FLUID_PANIC, FLUID_ERR, FLUID_WARN, FLUID_INFO, FLUID_DBG] {
            fluid_set_log_function(level, Some(log_message), std::ptr::null_mut());
        }
        pw_init(std::ptr::null_mut(), std::ptr::null_mut());
    });
}

impl Synth {
    /// `audio: false` creates the synth without an audio driver (tests, `--no-audio`).
    pub fn new(soundfont: &Path, audio: bool) -> Result<Synth, String> {
        init_once();
        // libinstpatch (loaded by FluidSynth) trips four harmless GObject assertions on start.
        let domain = cstr("GLib-GObject");
        unsafe {
            let mute = g_log_set_handler(
                domain.as_ptr(),
                G_LOG_LEVEL_CRITICAL | G_LOG_LEVEL_WARNING,
                drop_glib_message,
                std::ptr::null_mut(),
            );
            let result = Synth::create(soundfont, audio);
            g_log_remove_handler(domain.as_ptr(), mute);
            result
        }
    }

    unsafe fn create(soundfont: &Path, audio: bool) -> Result<Synth, String> {
        unsafe {
            let settings = new_fluid_settings();
            if settings.is_null() {
                return Err("FluidSynth: could not create settings".into());
            }
            let set_str = |k: &str, v: &str| {
                fluid_settings_setstr(settings, cstr(k).as_ptr(), cstr(v).as_ptr())
            };
            let set_int = |k: &str, v: i32| fluid_settings_setint(settings, cstr(k).as_ptr(), v);
            let set_num = |k: &str, v: f64| fluid_settings_setnum(settings, cstr(k).as_ptr(), v);

            // qsynth's values: low-latency PipeWire output, reverb and chorus on, full gain.
            set_str("audio.driver", "pipewire");
            set_int("audio.period-size", 64);
            set_int("audio.periods", 2);
            set_str("audio.sample-format", "16bits");
            set_num("synth.sample-rate", 44100.0);
            set_int("synth.midi-channels", 16);
            set_str("synth.midi-bank-select", "gm");
            set_int("synth.polyphony", 256);
            set_num("synth.gain", 1.0);
            set_int("synth.reverb.active", 1);
            set_num("synth.reverb.room-size", 0.2);
            set_num("synth.reverb.damp", 0.0);
            set_num("synth.reverb.width", 0.5);
            set_num("synth.reverb.level", 0.9);
            set_int("synth.chorus.active", 1);
            set_int("synth.chorus.nr", 3);
            set_num("synth.chorus.level", 1.0);
            set_num("synth.chorus.speed", 0.3);
            set_num("synth.chorus.depth", 8.0);

            let synth = new_fluid_synth(settings);
            if synth.is_null() {
                delete_fluid_settings(settings);
                return Err("FluidSynth: could not create the synth".into());
            }

            let font = match load(synth, soundfont) {
                Ok(f) => f,
                Err(e) => {
                    delete_fluid_synth(synth);
                    delete_fluid_settings(settings);
                    return Err(e);
                }
            };
            let mut me = Synth {
                settings,
                synth,
                driver: std::ptr::null_mut(),
                font: Mutex::new(Arc::new(font)),
            };

            if audio {
                me.driver = new_fluid_audio_driver(settings, synth);
                if me.driver.is_null() {
                    return Err("FluidSynth: could not start the PipeWire audio driver".into());
                }
            }
            Ok(me)
        }
    }

    /// The soundfont in use.
    pub fn font(&self) -> Arc<SoundFont> {
        self.font.lock().unwrap().clone()
    }

    /// Replaces the soundfont. Takes a moment for a big one, so call it off the UI thread.
    /// Channels fall back to the new font's instruments; notes that sound are cut.
    pub fn load_soundfont(&self, path: &Path) -> Result<(), String> {
        let font = unsafe { load(self.synth, path)? };
        let old = std::mem::replace(&mut *self.font.lock().unwrap(), Arc::new(font));
        unsafe { fluid_synth_sfunload(self.synth, old.id, 1) };
        Ok(())
    }

    pub fn has_audio(&self) -> bool {
        !self.driver.is_null()
    }

    /// Plays one message from the keyboard. Called on the MIDI thread, before anything is drawn.
    pub fn play(&self, msg: MidiMsg) {
        match msg {
            MidiMsg::NoteOn { chan, key, vel } => self.note_on(chan, key, vel),
            MidiMsg::NoteOff { chan, key } => self.note_off(chan, key),
            MidiMsg::Control { chan, num, val } => self.cc(chan, num, val),
            MidiMsg::Program { chan, program } => self.program_change(chan, program),
            MidiMsg::PitchBend { chan, val } => self.pitch_bend(chan, val),
            MidiMsg::ChanPressure { chan, val } => self.channel_pressure(chan, val),
            MidiMsg::KeyPressure { chan, key, val } => self.key_pressure(chan, key, val),
        }
    }

    pub fn note_on(&self, chan: u8, key: u8, vel: u8) {
        unsafe { fluid_synth_noteon(self.synth, chan as c_int, key as c_int, vel as c_int) };
    }
    pub fn note_off(&self, chan: u8, key: u8) {
        unsafe { fluid_synth_noteoff(self.synth, chan as c_int, key as c_int) };
    }
    pub fn cc(&self, chan: u8, num: u8, val: u8) {
        unsafe { fluid_synth_cc(self.synth, chan as c_int, num as c_int, val as c_int) };
    }
    /// `val` is ALSA's signed bend, -8192..=8191.
    pub fn pitch_bend(&self, chan: u8, val: i32) {
        let v = (val + 8192).clamp(0, 16383);
        unsafe { fluid_synth_pitch_bend(self.synth, chan as c_int, v) };
    }
    pub fn channel_pressure(&self, chan: u8, val: u8) {
        unsafe { fluid_synth_channel_pressure(self.synth, chan as c_int, val as c_int) };
    }
    pub fn key_pressure(&self, chan: u8, key: u8, val: u8) {
        unsafe { fluid_synth_key_pressure(self.synth, chan as c_int, key as c_int, val as c_int) };
    }
    pub fn program_change(&self, chan: u8, program: u8) {
        unsafe { fluid_synth_program_change(self.synth, chan as c_int, program as c_int) };
    }
    pub fn all_notes_off(&self) {
        unsafe { fluid_synth_all_notes_off(self.synth, -1) };
    }

    /// Picks an instrument from the soundfont for one channel.
    pub fn select(&self, chan: u8, bank: i32, program: i32) -> bool {
        let id = self.font().id;
        unsafe {
            fluid_synth_program_select(self.synth, chan as c_int, id, bank, program) == FLUID_OK
        }
    }

    /// The bank and program a channel plays now (it follows the keyboard's own program changes too).
    pub fn program(&self, chan: u8) -> Option<(i32, i32)> {
        let (mut sf, mut bank, mut prog) = (0, 0, 0);
        let r = unsafe {
            fluid_synth_get_program(self.synth, chan as c_int, &mut sf, &mut bank, &mut prog)
        };
        (r == FLUID_OK).then_some((bank, prog))
    }

    pub fn preset_name(&self, bank: i32, program: i32) -> Option<String> {
        self.font().preset(bank, program).map(|p| p.name.clone())
    }

    /// Renders stereo samples by hand. Only for a synth without an audio driver (tests).
    pub fn render(&self, frames: usize) -> (Vec<f32>, Vec<f32>) {
        assert!(!self.has_audio(), "render() would race the audio driver");
        let mut l = vec![0f32; frames];
        let mut r = vec![0f32; frames];
        unsafe {
            fluid_synth_write_float(
                self.synth,
                frames as c_int,
                l.as_mut_ptr().cast(),
                0,
                1,
                r.as_mut_ptr().cast(),
                0,
                1,
            );
        }
        (l, r)
    }
}

/// Loads a soundfont into the synth and lists its instruments.
unsafe fn load(synth: *mut FluidSynth, path: &Path) -> Result<SoundFont, String> {
    if !path.is_file() {
        return Err(format!("no soundfont at {}", path.display()));
    }
    let shown = path.to_string_lossy();
    let id = unsafe { fluid_synth_sfload(synth, cstr(&shown).as_ptr(), 1) };
    if id == FLUID_FAILED {
        return Err(format!("FluidSynth could not load the soundfont {shown}"));
    }
    let mut presets = Vec::new();
    unsafe {
        let sfont = fluid_synth_get_sfont_by_id(synth, id);
        if !sfont.is_null() {
            fluid_sfont_iteration_start(sfont);
            loop {
                let p = fluid_sfont_iteration_next(sfont);
                if p.is_null() {
                    break;
                }
                let name_ptr = fluid_preset_get_name(p);
                let name = if name_ptr.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(name_ptr)
                        .to_string_lossy()
                        .trim()
                        .to_string()
                };
                presets.push(Preset {
                    bank: fluid_preset_get_banknum(p),
                    program: fluid_preset_get_num(p),
                    name,
                });
            }
        }
    }
    presets.sort_by_key(|p| (p.bank, p.program));
    Ok(SoundFont {
        id,
        path: path.to_path_buf(),
        presets,
    })
}

/// Where distributions put soundfonts (Debian/Ubuntu, Arch/Fedora), then the user's own.
fn soundfont_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    vec![
        PathBuf::from("/usr/share/sounds/sf2"),
        PathBuf::from("/usr/share/soundfonts"),
        PathBuf::from("/usr/local/share/soundfonts"),
        home.join(".local/share/soundfonts"),
        home.join(".soundfonts"),
        home.join("soundfonts"),
    ]
}

/// The soundfont used when none is set: the system's General MIDI default if there is one
/// (Debian/Ubuntu `default-GM.sf2`, Arch `default.sf2`), else FluidR3, else any found.
pub fn default_soundfont() -> PathBuf {
    let preferred = [
        DEFAULT_SOUNDFONT,
        "/usr/share/soundfonts/default.sf2",
        "/usr/share/sounds/sf2/FluidR3_GM.sf2",
        "/usr/share/soundfonts/FluidR3_GM.sf2",
        "/usr/share/soundfonts/FluidR3_GM.sf3",
    ];
    preferred
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .or_else(|| find_soundfonts().into_iter().next())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOUNDFONT))
}

/// .sf2/.sf3 files in the usual places, for the settings panel.
pub fn find_soundfonts() -> Vec<PathBuf> {
    find_soundfonts_in(&soundfont_dirs())
}

/// .sf2/.sf3 files in these folders, sorted, each real file once (a link to a listed file is left out).
pub fn find_soundfonts_in(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("sf2") || x.eq_ignore_ascii_case("sf3"))
        })
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.dedup();
    // default-GM.sf2 is a link to FluidR3_GM.sf2: list each real file once.
    let real: Vec<_> = found
        .iter()
        .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
        .collect();
    let mut keep = Vec::new();
    for (i, p) in found.iter().enumerate() {
        let is_link = p
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        let target_listed = real
            .iter()
            .enumerate()
            .any(|(j, r)| j != i && *r == real[i] && found[j] == *r);
        if !(is_link && target_listed) {
            keep.push(p.clone());
        }
    }
    keep
}

/// Whether two paths are the same file (through links).
pub fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

impl Drop for Synth {
    fn drop(&mut self) {
        unsafe {
            if !self.driver.is_null() {
                delete_fluid_audio_driver(self.driver);
            }
            delete_fluid_synth(self.synth);
            delete_fluid_settings(self.settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synth on the system's General MIDI soundfont, or `None` (the test is skipped)
    /// on a machine without one.
    fn synth() -> Option<Synth> {
        let font = default_soundfont();
        if !font.is_file() {
            eprintln!("skipped: no General MIDI soundfont installed (e.g. fluid-soundfont-gm)");
            return None;
        }
        Some(Synth::new(&font, false).expect("synth"))
    }

    #[test]
    fn lists_the_general_midi_presets() {
        let Some(s) = synth() else { return };
        let font = s.font();
        let bank0: Vec<_> = font.presets.iter().filter(|p| p.bank == 0).collect();
        assert_eq!(bank0.len(), 128, "a GM soundfont has 128 melodic programs");
        assert_eq!(bank0[0].program, 0);
        assert!(
            bank0[0].name.to_lowercase().contains("piano"),
            "got {:?}",
            bank0[0].name
        );
    }

    #[test]
    fn swaps_the_soundfont_and_keeps_playing() {
        let Some(s) = synth() else { return };
        // Loading the same file again still swaps it for a new copy with a new id.
        let before = s.font();
        s.load_soundfont(&before.path).unwrap();
        let after = s.font();
        assert_ne!(before.id, after.id);
        assert_eq!(after.path, before.path);
        assert!(after.presets.iter().filter(|p| p.bank == 0).count() >= 128);
        assert!(s.select(0, 0, 40));
        assert_eq!(s.program(0), Some((0, 40)));
        s.note_on(0, 60, 100);
        let (l, _) = s.render(4410);
        assert!(l.iter().any(|x| x.abs() > 0.01));

        assert!(s.load_soundfont(Path::new("/nope.sf2")).is_err());
        assert_eq!(s.font().id, after.id, "a failed load keeps the font");
    }

    #[test]
    fn finds_soundfonts_once_each() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test-fonts-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("FluidR3_GM.sf2"), b"x").unwrap();
        std::fs::write(a.join("notes.txt"), b"x").unwrap();
        std::fs::write(b.join("Small.SF3"), b"x").unwrap();
        // Like Debian's default-GM.sf2: a link to a font that's listed already.
        std::os::unix::fs::symlink(a.join("FluidR3_GM.sf2"), a.join("default-GM.sf2")).unwrap();
        // A link to a font outside the folders stays.
        std::fs::write(dir.join("Elsewhere.sf2"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("Elsewhere.sf2"), b.join("Linked.sf2")).unwrap();

        let found = find_soundfonts_in(&[a.clone(), b.clone(), dir.join("missing")]);
        assert_eq!(
            found,
            vec![
                a.join("FluidR3_GM.sf2"),
                b.join("Linked.sf2"),
                b.join("Small.SF3")
            ]
        );
        assert!(same_file(
            &a.join("default-GM.sf2"),
            &a.join("FluidR3_GM.sf2")
        ));
        assert!(!same_file(&a.join("FluidR3_GM.sf2"), &b.join("Small.SF3")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The period in samples, by autocorrelation, of a stretch of sound (searched in 60..=1000 Hz).
    fn period(x: &[f32]) -> usize {
        let n = 4096;
        let x = &x[..n + 800];
        (44..=735)
            .max_by(|&a, &b| {
                let c = |lag: usize| (0..n).map(|i| x[i] * x[i + lag]).sum::<f32>() / (n as f32);
                c(a).total_cmp(&c(b))
            })
            .unwrap()
    }

    #[test]
    fn hitting_harder_does_not_change_the_pitch() {
        let Some(s) = synth() else { return };
        let mut periods = Vec::new();
        for vel in [30u8, 70, 127] {
            s.note_on(0, 57, vel); // A3, 220 Hz
            s.render(44100 / 5); // skip the attack
            let (l, _) = s.render(8192);
            s.note_off(0, 57);
            s.all_notes_off();
            s.render(44100); // let it die away
            periods.push(period(&l));
        }
        let expected = 44100.0 / 220.0; // ~200 samples
        for p in &periods {
            assert!(
                (*p as f32 - expected).abs() < 6.0,
                "periods {periods:?}, expected ~{expected}"
            );
        }
    }

    #[test]
    fn a_note_makes_sound_and_select_changes_the_program() {
        let Some(s) = synth() else { return };
        let (l, _) = s.render(4410);
        assert!(l.iter().all(|x| x.abs() < 1e-6), "silent before any note");
        s.note_on(0, 60, 100);
        let (l, r) = s.render(4410);
        let peak = l.iter().chain(&r).fold(0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.01, "peak {peak}");
        s.note_off(0, 60);

        assert_eq!(s.program(0), Some((0, 0)));
        assert!(s.select(0, 0, 19));
        assert_eq!(s.program(0), Some((0, 19)));
        s.program_change(0, 40);
        assert_eq!(s.program(0), Some((0, 40)));
    }
}
