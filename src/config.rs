//! Settings in a small `key = value` file: `~/.config/noten/noten.conf`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub soundfont: PathBuf,
    /// The MIDI client to listen to; `None` means every hardware keyboard.
    pub midi_port: Option<String>,
    /// The lowest and highest key drawn (MIDI note numbers). 21..=108 is a full 88-key piano.
    pub key_low: u8,
    pub key_high: u8,
    /// How fast the bars rise, in pixels per second.
    pub speed: f32,
    /// The instrument picked in Noten, if any.
    pub instrument: Option<(i32, i32)>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            soundfont: PathBuf::from(crate::synth::DEFAULT_SOUNDFONT),
            midi_port: None,
            key_low: 21,
            key_high: 108,
            speed: 220.0,
            instrument: None,
        }
    }
}

impl Config {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            });
        base.join("noten").join("noten.conf")
    }

    /// Unknown keys and bad values are skipped, so an old or hand-edited file still loads.
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "soundfont" if !v.is_empty() => c.soundfont = PathBuf::from(v),
                "midi_port" => c.midi_port = (!v.is_empty()).then(|| v.to_string()),
                "key_low" => c.key_low = v.parse().unwrap_or(c.key_low),
                "key_high" => c.key_high = v.parse().unwrap_or(c.key_high),
                "speed" => c.speed = v.parse().unwrap_or(c.speed),
                "instrument" => {
                    c.instrument = v
                        .split_once(':')
                        .and_then(|(b, p)| Some((b.trim().parse().ok()?, p.trim().parse().ok()?)))
                }
                _ => {}
            }
        }
        if c.key_low > 127 || c.key_high > 127 || c.key_low + 11 > c.key_high {
            (c.key_low, c.key_high) = (21, 108);
        }
        if !(20.0..=2000.0).contains(&c.speed) {
            c.speed = Config::default().speed;
        }
        c
    }

    pub fn to_text(&self) -> String {
        let instrument = self
            .instrument
            .map(|(b, p)| format!("{b}:{p}"))
            .unwrap_or_default();
        format!(
            "# Noten settings. Empty midi_port = every hardware keyboard. instrument = bank:program.\n\
             soundfont = {}\n\
             midi_port = {}\n\
             key_low = {}\n\
             key_high = {}\n\
             speed = {}\n\
             instrument = {}\n",
            self.soundfont.display(),
            self.midi_port.as_deref().unwrap_or(""),
            self.key_low,
            self.key_high,
            self.speed,
            instrument,
        )
    }

    pub fn load(path: &Path) -> Config {
        std::fs::read_to_string(path)
            .map(|t| Config::parse(&t))
            .unwrap_or_default()
    }

    /// Writes to a temporary file first, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("conf.tmp");
        std::fs::write(&tmp, self.to_text())?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let c = Config {
            soundfont: "/x/y.sf2".into(),
            midi_port: Some("CASIO USB-MIDI".into()),
            key_low: 36,
            key_high: 96,
            speed: 300.0,
            instrument: Some((0, 19)),
        };
        assert_eq!(Config::parse(&c.to_text()), c);
        assert_eq!(
            Config::parse(&Config::default().to_text()),
            Config::default()
        );
    }

    #[test]
    fn skips_junk() {
        let c = Config::parse(
            "# hi\nnonsense\nkey_low = abc\nspeed=1e9\nfoo = bar\ninstrument = 1\nkey_high = 200\n",
        );
        assert_eq!(c, Config::default());
    }

    #[test]
    fn saves_and_loads() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test-tmp-{}", std::process::id()));
        let path = dir.join("noten.conf");
        let c = Config {
            speed: 123.0,
            ..Config::default()
        };
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path), c);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
