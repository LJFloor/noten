//! Draws the piano roll: bars rising from the keyboard, the keyboard, the pedal lane.

use crate::layout::{Keyboard, note_name};
use crate::roll::{KeyState, Roll};
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2,
};
use std::time::{Duration, Instant};

pub const BACKGROUND: Color32 = Color32::from_rgb(17, 18, 23);
const OCTAVE_LINE: Color32 = Color32::from_rgb(30, 32, 40);
const PEDAL: Color32 = Color32::from_rgb(240, 176, 64);
const WHITE_KEY: Color32 = Color32::from_gray(236);
const BLACK_KEY: Color32 = Color32::from_gray(28);

/// Channel 1 is blue; other channels (a split or layer on the keyboard) get their own colour.
pub fn channel_color(chan: u8) -> Color32 {
    const COLORS: [Color32; 8] = [
        Color32::from_rgb(70, 150, 255),  // blue
        Color32::from_rgb(255, 140, 60),  // orange
        Color32::from_rgb(90, 210, 120),  // green
        Color32::from_rgb(235, 90, 160),  // pink
        Color32::from_rgb(170, 120, 255), // purple
        Color32::from_rgb(60, 205, 210),  // cyan
        Color32::from_rgb(230, 210, 70),  // yellow
        Color32::from_rgb(240, 90, 80),   // red
    ];
    COLORS[chan as usize % COLORS.len()]
}

/// A soft key is darker, a hard one bright.
fn velocity_color(base: Color32, vel: u8, black_key: bool) -> Color32 {
    let v = 0.45 + 0.55 * (vel as f32 / 127.0);
    let c = base.gamma_multiply(v);
    let c = Color32::from_rgb(c.r(), c.g(), c.b()); // gamma_multiply also scales alpha
    if black_key {
        c.lerp_to_gamma(Color32::BLACK, 0.25)
    } else {
        c
    }
}

fn opaque(c: Color32, f: f32) -> Color32 {
    let c = c.gamma_multiply(f);
    Color32::from_rgb(c.r(), c.g(), c.b())
}

pub struct View {
    /// Pixels per second the bars rise.
    pub speed: f32,
}

impl View {
    /// How long something stays visible after it ended, for `Roll::prune`.
    pub fn keep_for(&self, roll_height: f32) -> Duration {
        Duration::from_secs_f32(roll_height.max(1.0) / self.speed + 0.5)
    }

    /// The keyboard's height for a window: about five white-key widths, within limits.
    pub fn keyboard_height(kb: &Keyboard, rect: Rect) -> f32 {
        (kb.white_w * 5.2).clamp(56.0, (rect.height() * 0.28).max(56.0))
    }

    pub fn draw(&self, painter: &Painter, rect: Rect, kb: &Keyboard, roll: &Roll, now: Instant) {
        painter.rect_filled(rect, 0.0, BACKGROUND);
        let kh = Self::keyboard_height(kb, rect);
        let roll_rect = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - kh));
        let key_rect = Rect::from_min_max(pos2(rect.min.x, roll_rect.max.y), rect.max);
        let x0 = rect.min.x;

        // Faint lines at every C, to find your way.
        for k in kb.whites().filter(|k| k.key % 12 == 0) {
            let x = x0 + k.x;
            painter.line_segment(
                [pos2(x, roll_rect.min.y), pos2(x, roll_rect.max.y)],
                Stroke::new(1.0, OCTAVE_LINE),
            );
        }

        let y_of = |t: Instant| {
            roll_rect.max.y - now.saturating_duration_since(t).as_secs_f32() * self.speed
        };
        let span = |top: Instant, bottom: Option<Instant>| -> Option<(f32, f32)> {
            let y_top = y_of(top).max(roll_rect.min.y);
            let y_bottom = bottom.map_or(roll_rect.max.y, y_of).min(roll_rect.max.y);
            (y_bottom > roll_rect.min.y && y_bottom - y_top >= 0.5)
                .then_some((y_top, y_bottom.max(y_top + 2.0)))
        };

        // Sustain pedal: a faint band across the roll and a solid lane on the left edge.
        for p in roll.pedal_spans() {
            if let Some((top, bottom)) = span(p.start, p.end) {
                let band =
                    Rect::from_min_max(pos2(roll_rect.min.x, top), pos2(roll_rect.max.x, bottom));
                painter.rect_filled(band, 0.0, PEDAL.gamma_multiply(0.05));
                let lane = Rect::from_min_max(
                    pos2(roll_rect.min.x, top),
                    pos2(roll_rect.min.x + 5.0, bottom),
                );
                painter.rect_filled(lane, 0.0, PEDAL.gamma_multiply(0.85));
            }
        }

        // Bars: white-key notes first, black-key notes on top (they are narrower).
        for black_pass in [false, true] {
            for bar in roll.bars() {
                let Some(k) = kb.key(bar.key) else { continue };
                if k.black != black_pass {
                    continue;
                }
                let inset = if k.black { 0.5 } else { 1.5 };
                let (left, right) = (x0 + k.x + inset, x0 + k.x + k.w - inset);
                let color = velocity_color(channel_color(bar.chan), bar.vel, k.black);
                // The part the key was held, then (dimmer) the part only the pedal held.
                if let Some((top, bottom)) = span(bar.start, bar.release.or(bar.end)) {
                    let r = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
                    painter.rect_filled(r, 3.0, color);
                }
                if let Some(release) = bar.release
                    && bar.end != Some(release)
                    && let Some((top, bottom)) = span(release, bar.end)
                {
                    let r = Rect::from_min_max(pos2(left + 1.0, top), pos2(right - 1.0, bottom));
                    painter.rect_filled(r, 2.0, opaque(color, 0.4));
                }
            }
        }

        self.draw_keyboard(painter, key_rect, kb, roll);
    }

    fn draw_keyboard(&self, painter: &Painter, rect: Rect, kb: &Keyboard, roll: &Roll) {
        let x0 = rect.min.x;
        let lit = |key: u8, base: Color32| -> Color32 {
            match roll.key_state(key) {
                Some(KeyState::Held { vel, chan }) => {
                    velocity_color(channel_color(chan), vel.max(80), false)
                }
                Some(KeyState::Sustained { chan, .. }) => {
                    base.lerp_to_gamma(channel_color(chan), 0.45)
                }
                None => base,
            }
        };

        painter.rect_filled(rect, 0.0, Color32::from_gray(10));
        let label_font = FontId::proportional((kb.white_w * 0.42).clamp(8.0, 13.0));
        for k in kb.whites() {
            let r = Rect::from_min_max(
                pos2(x0 + k.x + 0.5, rect.min.y + 2.0),
                pos2(x0 + k.x + k.w - 0.5, rect.max.y),
            );
            painter.rect_filled(
                r,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 3,
                    se: 3,
                },
                lit(k.key, WHITE_KEY),
            );
            if k.key % 12 == 0 && kb.white_w >= 14.0 {
                painter.text(
                    pos2(r.center().x, r.max.y - 4.0),
                    Align2::CENTER_BOTTOM,
                    note_name(k.key),
                    label_font.clone(),
                    Color32::from_gray(120),
                );
            }
        }
        let black_h = (rect.height() - 2.0) * 0.62;
        for k in kb.blacks() {
            let r = Rect::from_min_size(pos2(x0 + k.x, rect.min.y + 2.0), vec2(k.w, black_h));
            painter.rect_filled(
                r,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 2,
                    se: 2,
                },
                lit(k.key, BLACK_KEY),
            );
        }
        // A thin line where the roll meets the keys.
        painter.line_segment(
            [
                Pos2::new(rect.min.x, rect.min.y + 1.0),
                pos2(rect.max.x, rect.min.y + 1.0),
            ],
            Stroke::new(2.0, Color32::from_gray(45)),
        );
    }
}
