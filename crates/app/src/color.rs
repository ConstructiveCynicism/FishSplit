//! Colours in the config file, written the way a stream overlay's are: `"#rrggbb"`.

use std::fmt;

use eframe::egui::Color32;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn color(self) -> Color32 {
        Color32::from_rgb(self.0[0], self.0[1], self.0[2])
    }

    /// Black or white, whichever reads on this colour.
    pub fn text(self) -> Color32 {
        let [r, g, b] = self.0.map(f32::from);
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        if luma > 140.0 { Color32::BLACK } else { Color32::WHITE }
    }

    fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self([byte(0)?, byte(2)?, byte(4)?]))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| D::Error::custom(format!("{s:?} is not a #rrggbb colour")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let c = Rgb::parse("#F5b82E").unwrap();
        assert_eq!(c, Rgb([0xf5, 0xb8, 0x2e]));
        assert_eq!(c.to_string(), "#f5b82e");
    }

    #[test]
    fn rejects_what_is_not_a_colour() {
        for bad in ["", "f5b82e", "#fff", "#gggggg", "#f5b82e00", "#é5b82"] {
            assert_eq!(Rgb::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn text_contrasts() {
        assert_eq!(Rgb([0, 0, 0]).text(), Color32::WHITE);
        assert_eq!(Rgb([0xf5, 0xb8, 0x2e]).text(), Color32::BLACK);
    }
}
