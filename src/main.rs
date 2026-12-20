use eframe::egui;
use noten::app::NotenApp;
use noten::config::Config;
use noten::midi_in::MidiInput;
use noten::synth::Synth;
use std::path::PathBuf;
use std::sync::Arc;

const USAGE: &str = "\
noten: play your MIDI keyboard and see the notes

usage: noten [options]
  --headless         no window; play and print the notes (Ctrl-C stops)
  --no-audio         don't open the audio output (tests)
  --port NAME        listen to this MIDI client instead of every hardware keyboard
  --soundfont PATH   use this .sf2 instead of the one in the settings
  --config PATH      settings file (default ~/.config/noten/noten.conf)
  --help";

struct Args {
    headless: bool,
    no_audio: bool,
    port: Option<String>,
    soundfont: Option<PathBuf>,
    config: PathBuf,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        headless: false,
        no_audio: false,
        port: None,
        soundfont: None,
        config: Config::default_path(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--headless" => a.headless = true,
            "--no-audio" => a.no_audio = true,
            "--port" => a.port = Some(value("--port")?),
            "--soundfont" => a.soundfont = Some(value("--soundfont")?.into()),
            "--config" => a.config = value("--config")?.into(),
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown option {other}\n\n{USAGE}")),
        }
    }
    Ok(a)
}

fn main() {
    // SAFETY: no other thread runs yet.
    unsafe { noten::synth::name_audio_stream() };
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    // --port and --soundfont apply to this run only; they never end up in the settings file.
    let config = Config::load(&args.config);
    let port = args.port.clone().or(config.midi_port.clone());
    let font = args.soundfont.clone().unwrap_or(config.soundfont.clone());

    let default_font = noten::synth::default_soundfont();
    let fail = |e: String| -> ! {
        eprintln!("noten: {e}");
        if !default_font.is_file() {
            eprintln!(
                "noten: no General MIDI soundfont found; install one (Debian/Ubuntu: fluid-soundfont-gm, \
                 Arch: soundfont-fluid, Fedora: fluid-soundfont-gm) or pass --soundfont PATH"
            );
        }
        std::process::exit(1);
    };
    let synth = match Synth::new(&font, !args.no_audio) {
        Ok(s) => s,
        // A soundfont that was moved or deleted: start with the default one.
        Err(e) if font != default_font && !font.is_file() => {
            eprintln!("noten: {e}; using {}", default_font.display());
            Synth::new(&default_font, !args.no_audio).unwrap_or_else(|e| fail(e))
        }
        Err(e) => fail(e),
    };
    let synth = Arc::new(synth);
    if let Some((bank, program)) = config.instrument {
        synth.select(0, bank, program);
    }

    if args.headless {
        run_headless(synth, port);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Noten")
            .with_app_id("noten")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([480.0, 300.0]),
        ..Default::default()
    };
    let config_path = args.config.clone();
    let result = eframe::run_native(
        "Noten",
        options,
        Box::new(move |cc| {
            Ok(Box::new(NotenApp::new(
                cc,
                synth,
                config,
                config_path,
                port,
            )))
        }),
    );
    if let Err(e) = result {
        eprintln!("noten: could not open the window: {e}");
        std::process::exit(1);
    }
}

fn run_headless(synth: Arc<Synth>, port: Option<String>) -> ! {
    let s = synth.clone();
    let midi = MidiInput::start(port, move |msg, _at| {
        s.play(msg);
        println!("{msg:?}");
    });
    let midi = match midi {
        Ok(m) => m,
        Err(e) => {
            eprintln!("noten: {e}");
            std::process::exit(1);
        }
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    let st = midi.status();
    if let Some(other) = &st.other_synth {
        eprintln!("noten: \"{other}\" (qsynth?) is running too, so notes may sound twice");
    }
    if st.connected().next().is_none() {
        eprintln!("noten: no keyboard found yet; plug one in and it connects by itself");
    }
    if let Some((bank, program)) = synth.program(0) {
        let name = synth
            .preset_name(bank, program)
            .unwrap_or_else(|| "?".into());
        eprintln!("noten: instrument {bank}:{program} {name}");
    }
    loop {
        std::thread::park();
    }
}
