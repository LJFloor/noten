//! The instrument picker: the soundfont's presets by bank, with a search box.

use crate::synth::{Preset, SoundFont};
use eframe::egui::{self, Align, RichText};

#[derive(Default)]
pub struct Picker {
    pub search: String,
    /// Scroll the current instrument into view on the next frame (set when the picker opens).
    pub scroll_to_current: bool,
}

/// What the search box keeps: a name part ("organ") or a program number ("19").
pub fn matches(p: &Preset, search: &str) -> bool {
    let s = search.trim().to_lowercase();
    s.is_empty() || p.name.to_lowercase().contains(&s) || p.program.to_string() == s
}

pub fn bank_title(bank: i32) -> String {
    match bank {
        0 => "Bank 0: General MIDI".into(),
        128 => "Bank 128: drum kits".into(),
        b => format!("Bank {b}: variations"),
    }
}

impl Picker {
    /// Shows the list; returns the bank and program the user clicked.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        font: &SoundFont,
        current: Option<(i32, i32)>,
    ) -> Option<(i32, i32)> {
        let mut picked = None;
        ui.heading("Instrument");
        ui.weak(
            font.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search name or number")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);

        let scroll = std::mem::take(&mut self.scroll_to_current);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut bank = None;
                let mut shown = 0;
                for p in font.presets.iter().filter(|p| matches(p, &self.search)) {
                    if bank != Some(p.bank) {
                        bank = Some(p.bank);
                        ui.add_space(6.0);
                        ui.label(RichText::new(bank_title(p.bank)).small().weak());
                    }
                    let is_current = current == Some((p.bank, p.program));
                    let number = RichText::new(format!("{:>3}", p.program))
                        .monospace()
                        .weak();
                    let button =
                        egui::Button::selectable(is_current, (number, RichText::new(&p.name)));
                    let r = ui.add(button.min_size(egui::vec2(ui.available_width(), 0.0)));
                    if r.clicked() {
                        picked = Some((p.bank, p.program));
                    }
                    if is_current && scroll {
                        r.scroll_to_me(Some(Align::Center));
                    }
                    shown += 1;
                }
                if shown == 0 {
                    ui.weak("Nothing matches.");
                }
            });
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_by_name_or_number() {
        let p = Preset {
            bank: 0,
            program: 19,
            name: "Church Organ".into(),
        };
        assert!(matches(&p, ""));
        assert!(matches(&p, "organ"));
        assert!(matches(&p, " ORG "));
        assert!(matches(&p, "19"));
        assert!(!matches(&p, "1"));
        assert!(!matches(&p, "piano"));
    }
}
