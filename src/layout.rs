//! Piano geometry: where each key sits for a key range and a width.

pub fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// "C4" for 60 (scientific pitch, middle C = C4).
pub fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[key as usize % 12], key as i32 / 12 - 1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyRect {
    pub key: u8,
    pub black: bool,
    /// Left edge and width, in the same units as the keyboard width.
    pub x: f32,
    pub w: f32,
}

impl KeyRect {
    pub fn center(&self) -> f32 {
        self.x + self.w / 2.0
    }
}

#[derive(Clone, Debug)]
pub struct Keyboard {
    pub low: u8,
    pub high: u8,
    pub width: f32,
    pub white_w: f32,
    keys: Vec<KeyRect>,
}

/// Black keys sit a bit off the middle of the gap between their white keys,
/// as on a real piano (in units of the black key's width).
fn black_shift(key: u8) -> f32 {
    match key % 12 {
        1 | 6 => -0.12, // C#, F#
        3 | 10 => 0.12, // D#, A#
        _ => 0.0,       // G#
    }
}

pub const BLACK_WIDTH: f32 = 0.6; // of a white key

impl Keyboard {
    /// A range that starts or ends on a black key is widened to the white key next to it.
    pub fn new(low: u8, high: u8, width: f32) -> Keyboard {
        let mut low = low.min(127);
        let mut high = high.clamp(low, 127);
        if is_black(low) {
            low -= 1;
        }
        if is_black(high) && high < 127 {
            high += 1;
        }
        let whites = (low..=high).filter(|k| !is_black(*k)).count().max(1);
        let white_w = width / whites as f32;
        let black_w = white_w * BLACK_WIDTH;

        let mut keys = Vec::with_capacity((high - low + 1) as usize);
        let mut white_index = 0usize;
        for key in low..=high {
            if is_black(key) {
                // Centred on the line between the previous white key and the next one.
                let line = white_index as f32 * white_w;
                let x = line - black_w / 2.0 + black_shift(key) * black_w;
                keys.push(KeyRect {
                    key,
                    black: true,
                    x,
                    w: black_w,
                });
            } else {
                keys.push(KeyRect {
                    key,
                    black: false,
                    x: white_index as f32 * white_w,
                    w: white_w,
                });
                white_index += 1;
            }
        }
        Keyboard {
            low,
            high,
            width,
            white_w,
            keys,
        }
    }

    pub fn key(&self, key: u8) -> Option<&KeyRect> {
        if key < self.low || key > self.high {
            return None;
        }
        self.keys.get((key - self.low) as usize)
    }

    pub fn whites(&self) -> impl Iterator<Item = &KeyRect> {
        self.keys.iter().filter(|k| !k.black)
    }

    pub fn blacks(&self) -> impl Iterator<Item = &KeyRect> {
        self.keys.iter().filter(|k| k.black)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_piano_has_52_white_keys_that_fill_the_width() {
        let kb = Keyboard::new(21, 108, 1040.0);
        assert_eq!(kb.whites().count(), 52);
        assert_eq!(kb.blacks().count(), 36);
        assert_eq!(kb.white_w, 20.0);
        let last = kb.whites().last().unwrap();
        assert_eq!(last.key, 108);
        assert!((last.x + last.w - 1040.0).abs() < 1e-3);
        assert_eq!(kb.key(21).unwrap().x, 0.0);
    }

    #[test]
    fn black_keys_sit_between_their_white_neighbours() {
        let kb = Keyboard::new(21, 108, 1040.0);
        for b in kb.blacks() {
            let left = kb.key(b.key - 1).unwrap();
            let right = kb.key(b.key + 1).unwrap();
            assert!(!left.black && !right.black);
            assert!(
                b.x > left.x && b.x + b.w < right.x + right.w,
                "{} out of place",
                note_name(b.key)
            );
            assert!(b.center() > left.center() && b.center() < right.center());
        }
        // C# leans left of its gap, D# right.
        let line = |k: u8| kb.key(k).unwrap().x;
        assert!(kb.key(61).unwrap().center() < line(62));
        assert!(kb.key(63).unwrap().center() > line(64));
    }

    #[test]
    fn ranges_on_black_keys_widen_to_white() {
        let kb = Keyboard::new(22, 106, 100.0); // A#0 .. A#7
        assert_eq!((kb.low, kb.high), (21, 107));
        assert!(kb.key(20).is_none() && kb.key(108).is_none());
    }

    #[test]
    fn names_notes() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(21), "A0");
        assert_eq!(note_name(108), "C8");
        assert_eq!(note_name(61), "C#4");
    }
}
