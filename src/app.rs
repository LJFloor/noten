//! The window: a status bar on top, an optional side panel (instruments or settings),
//! and the piano roll.

use crate::config::Config;
use crate::layout::Keyboard;
use crate::midi_in::{MidiInput, MidiMsg, MidiStatus};
use crate::picker::Picker;
use crate::roll::Roll;
use crate::synth::{Synth, find_soundfonts, same_file};
use crate::view::{BACKGROUND, View};
use eframe::egui::{self, Color32, Key, RichText};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Queue = Arc<Mutex<Vec<(MidiMsg, Instant)>>>;

const AMBER: Color32 = Color32::from_rgb(240, 176, 64);
const ERROR: Color32 = Color32::from_rgb(255, 110, 100);

/// Key ranges offered in the settings (MIDI note numbers).
pub const RANGES: [(&str, u8, u8); 4] = [
    ("88 keys (A0 to C8)", 21, 108),
    ("76 keys (E1 to G7)", 28, 103),
    ("61 keys (C2 to C7)", 36, 96),
    ("49 keys (C2 to C6)", 36, 84),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    None,
    Instruments,
    Settings,
}

struct FontLoad {
    path: PathBuf,
    done: Receiver<Result<(), String>>,
}

pub struct NotenApp {
    synth: Arc<Synth>,
    midi: Result<MidiInput, String>,
    queue: Queue,
    roll: Roll,
    view: View,
    config: Config,
    config_path: PathBuf,
    side: Side,
    picker: Picker,
    /// Settings panel state.
    found_fonts: Vec<PathBuf>,
    font_path_edit: String,
    font_load: Option<FontLoad>,
    /// The last thing that went wrong (saving, loading a soundfont), shown in the settings.
    problem: Option<String>,
    /// Save once the mouse is up, so dragging a slider doesn't write the file every frame.
    dirty: bool,
    warned_other_synth: bool,
}

impl NotenApp {
    /// `port` is the MIDI client to listen to now: the saved one, or `--port` for this run.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        synth: Arc<Synth>,
        config: Config,
        config_path: PathBuf,
        port: Option<String>,
    ) -> NotenApp {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let queue: Queue = Arc::default();
        let midi = {
            let (synth, queue, ctx) = (synth.clone(), queue.clone(), cc.egui_ctx.clone());
            MidiInput::start(port, move |msg, at| {
                // Sound first, then tell the window.
                synth.play(msg);
                queue.lock().unwrap().push((msg, at));
                ctx.request_repaint();
            })
        };
        if let Err(e) = &midi {
            eprintln!("noten: {e}");
        }
        NotenApp {
            font_path_edit: synth.font().path.display().to_string(),
            view: View {
                speed: config.speed,
            },
            synth,
            midi,
            queue,
            roll: Roll::new(),
            config,
            config_path,
            side: Side::None,
            picker: Picker::default(),
            found_fonts: Vec::new(),
            font_load: None,
            problem: None,
            dirty: false,
            warned_other_synth: false,
        }
    }

    fn open(&mut self, side: Side) {
        self.side = if self.side == side { Side::None } else { side };
        match self.side {
            Side::Instruments => self.picker.scroll_to_current = true,
            Side::Settings => self.found_fonts = find_soundfonts(),
            Side::None => {}
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        if let Err(e) = self.config.save(&self.config_path) {
            self.problem = Some(format!(
                "Could not save {}: {e}",
                self.config_path.display()
            ));
        }
    }

    fn panic(&mut self) {
        self.synth.all_notes_off();
        self.roll.clear(Instant::now());
    }

    fn current_instrument(&self) -> Option<(i32, i32)> {
        self.synth.program(self.roll.last_chan)
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, status: Option<&MidiStatus>) {
        ui.horizontal(|ui| {
            let instrument = match self.current_instrument() {
                Some((bank, prog)) => {
                    let name = self
                        .synth
                        .preset_name(bank, prog)
                        .unwrap_or_else(|| "(no instrument)".into());
                    format!("{name}   {bank}:{prog}")
                }
                None => "(no instrument)".into(),
            };
            let r = ui
                .add(egui::Button::selectable(
                    self.side == Side::Instruments,
                    RichText::new(instrument).strong(),
                ))
                .on_hover_text("Pick an instrument (I)");
            if r.clicked() {
                self.open(Side::Instruments);
            }

            ui.separator();
            match (&self.midi, status) {
                (Err(e), _) => {
                    ui.colored_label(ERROR, e);
                }
                (Ok(_), Some(st)) => {
                    let names: Vec<_> = st.connected().map(|s| s.client_name.as_str()).collect();
                    if names.is_empty() {
                        ui.weak("No keyboard: plug one in and it connects by itself");
                    } else {
                        ui.label(names.join(", "));
                    }
                }
                _ => {}
            }
            if !self.synth.has_audio() {
                ui.separator();
                ui.weak("no audio (--no-audio)");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::selectable(
                        self.side == Side::Settings,
                        "Settings",
                    ))
                    .on_hover_text("S")
                    .clicked()
                {
                    self.open(Side::Settings);
                }
                if ui
                    .button("All notes off")
                    .on_hover_text("Stops every sound (Esc)")
                    .clicked()
                {
                    self.panic();
                }
                let (fill, text) = if self.roll.any_pedal_down() {
                    (AMBER, Color32::BLACK)
                } else {
                    (Color32::from_gray(40), Color32::from_gray(140))
                };
                egui::Frame::new()
                    .fill(fill)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Pedal").color(text));
                    });
            });
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, status: Option<&MidiStatus>) {
        ui.heading("Settings");
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.strong("Keyboard");
                let current = RANGES
                    .iter()
                    .find(|r| (r.1, r.2) == (self.config.key_low, self.config.key_high));
                let shown = current.map_or_else(
                    || {
                        format!(
                            "Custom ({} to {})",
                            crate::layout::note_name(self.config.key_low),
                            crate::layout::note_name(self.config.key_high)
                        )
                    },
                    |r| r.0.to_string(),
                );
                egui::ComboBox::from_id_salt("range")
                    .selected_text(shown)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (label, low, high) in RANGES {
                            let on = (self.config.key_low, self.config.key_high) == (low, high);
                            if ui.selectable_label(on, label).clicked() && !on {
                                (self.config.key_low, self.config.key_high) = (low, high);
                                self.dirty = true;
                            }
                        }
                    });

                ui.add_space(8.0);
                ui.strong("Scroll speed");
                if ui
                    .add(egui::Slider::new(&mut self.config.speed, 60.0..=800.0).suffix(" px/s"))
                    .changed()
                {
                    self.view.speed = self.config.speed;
                    self.dirty = true;
                }

                ui.add_space(8.0);
                ui.strong("MIDI input");
                if let (Ok(midi), Some(st)) = (&self.midi, status) {
                    let mut names: Vec<String> = Vec::new();
                    for s in &st.sources {
                        if !names.contains(&s.client_name) {
                            names.push(s.client_name.clone());
                        }
                    }
                    if let Some(w) = &st.wanted
                        && !names.contains(w)
                    {
                        names.push(w.clone());
                    }
                    let shown = st
                        .wanted
                        .clone()
                        .unwrap_or_else(|| "Every keyboard (automatic)".into());
                    let mut choice = None;
                    egui::ComboBox::from_id_salt("midi")
                        .selected_text(shown)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(st.wanted.is_none(), "Every keyboard (automatic)")
                                .clicked()
                            {
                                choice = Some(None);
                            }
                            for n in names {
                                let here = st.sources.iter().any(|s| s.client_name == n);
                                let label = if here {
                                    n.clone()
                                } else {
                                    format!("{n} (not plugged in)")
                                };
                                if ui
                                    .selectable_label(st.wanted.as_deref() == Some(&n), label)
                                    .clicked()
                                {
                                    choice = Some(Some(n));
                                }
                            }
                        });
                    if let Some(c) = choice
                        && c != st.wanted
                    {
                        midi.want(c.clone());
                        self.config.midi_port = c;
                        self.dirty = true;
                    }
                } else {
                    ui.weak("The MIDI sequencer isn't available.");
                }

                ui.add_space(8.0);
                ui.strong("Soundfont");
                let loading = self.font_load.is_some();
                ui.add_enabled_ui(!loading, |ui| {
                    let font = self.synth.font();
                    let mut load = None;
                    for path in &self.found_fonts {
                        let on = same_file(path, &font.path);
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui
                            .selectable_label(on, name)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                            && !on
                        {
                            load = Some(path.clone());
                        }
                    }
                    ui.horizontal(|ui| {
                        let edit = egui::TextEdit::singleline(&mut self.font_path_edit)
                            .hint_text("/path/to/font.sf2");
                        ui.add_sized([ui.available_width() - 52.0, 20.0], edit);
                        if ui.button("Load").clicked() {
                            load = Some(PathBuf::from(self.font_path_edit.trim()));
                        }
                    });
                    if let Some(path) = load {
                        self.start_font_load(path);
                    }
                });
                if let Some(l) = &self.font_load {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Loading {}…", l.path.display()));
                    });
                }

                if let Some(p) = &self.problem {
                    ui.add_space(8.0);
                    ui.colored_label(ERROR, p);
                }

                ui.add_space(16.0);
                ui.strong("Keys");
                egui::Grid::new("keys")
                    .num_columns(2)
                    .spacing([12.0, 2.0])
                    .show(ui, |ui| {
                        for (k, what) in [
                            ("I", "instrument list"),
                            ("S", "settings"),
                            ("F11", "fullscreen"),
                            ("Esc", "all notes off"),
                        ] {
                            ui.monospace(k);
                            ui.label(what);
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                ui.weak(format!("Saved in {}", self.config_path.display()));
            });
    }

    fn start_font_load(&mut self, path: PathBuf) {
        self.problem = None;
        let (tx, rx) = channel();
        let synth = self.synth.clone();
        let p = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(synth.load_soundfont(&p));
        });
        self.font_load = Some(FontLoad { path, done: rx });
    }

    fn finish_font_load(&mut self) {
        let Some(l) = &self.font_load else { return };
        let Ok(result) = l.done.try_recv() else {
            return;
        };
        let path = l.path.clone();
        self.font_load = None;
        match result {
            Ok(()) => {
                self.config.soundfont = path.clone();
                self.font_path_edit = path.display().to_string();
                self.roll.clear(Instant::now());
                // Keep the instrument if the new font has it.
                if let Some((bank, prog)) = self.config.instrument {
                    if self.synth.font().preset(bank, prog).is_some() {
                        self.synth.select(0, bank, prog);
                    } else {
                        self.config.instrument = None;
                    }
                }
                self.save();
            }
            Err(e) => self.problem = Some(e),
        }
    }

    fn other_synth_warning(&mut self, ui: &mut egui::Ui, other: &str) {
        if !self.warned_other_synth {
            self.warned_other_synth = true;
            eprintln!("noten: \"{other}\" (qsynth?) is running too, so every note sounds twice");
        }
        egui::Panel::top("other-synth").frame(egui::Frame::new().fill(AMBER).inner_margin(egui::Margin::symmetric(10, 6))).show(
            ui,
            |ui| {
                ui.label(
                    RichText::new(format!(
                        "qsynth is running too (\"{other}\"): every note sounds twice and the tone sounds off. Close qsynth to hear only Noten."
                    ))
                    .color(Color32::BLACK)
                    .strong()
                    .size(15.0),
                );
            },
        );
    }
}

impl eframe::App for NotenApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for (msg, at) in std::mem::take(&mut *self.queue.lock().unwrap()) {
            self.roll.apply(msg, at);
        }
        self.finish_font_load();

        // Shortcuts, unless a text box has the keyboard.
        if !ctx.egui_wants_keyboard_input() {
            let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
            if pressed(Key::F11) {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            if pressed(Key::Escape) {
                self.panic();
            }
            if pressed(Key::I) {
                self.open(Side::Instruments);
            }
            if pressed(Key::S) {
                self.open(Side::Settings);
            }
        }

        let status = self.midi.as_ref().ok().map(|m| m.status());
        egui::Panel::top("status").show(ui, |ui| self.status_bar(ui, status.as_ref()));
        if let Some(other) = status.as_ref().and_then(|s| s.other_synth.clone()) {
            self.other_synth_warning(ui, &other);
        } else {
            self.warned_other_synth = false;
        }

        match self.side {
            Side::None => {}
            Side::Instruments => {
                let font = self.synth.font();
                let current = self.current_instrument();
                let chan = self.roll.last_chan;
                let picked = egui::Panel::right("side")
                    .resizable(true)
                    .default_size(300.0)
                    .min_size(220.0)
                    .show(ui, |ui| self.picker.ui(ui, &font, current))
                    .inner;
                if let Some((bank, prog)) = picked
                    && self.synth.select(chan, bank, prog)
                {
                    self.config.instrument = Some((bank, prog));
                    self.save();
                }
            }
            Side::Settings => {
                egui::Panel::right("side")
                    .resizable(true)
                    .default_size(300.0)
                    .min_size(220.0)
                    .show(ui, |ui| self.settings(ui, status.as_ref()));
            }
        }

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.max_rect();
            let now = Instant::now();
            let kb = Keyboard::new(self.config.key_low, self.config.key_high, rect.width());
            ui.painter().rect_filled(rect, 0.0, BACKGROUND);
            self.view.draw(ui.painter(), rect, &kb, &self.roll, now);
            let roll_height = rect.height() - View::keyboard_height(&kb, rect);
            self.roll.prune(now, self.view.keep_for(roll_height));
        });

        if self.dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.save();
        }
        if self.roll.is_active() {
            ctx.request_repaint();
        } else if self.font_load.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            // Keyboards and qsynth come and go without MIDI; look again now and then.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}
