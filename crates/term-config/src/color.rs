//! Colors and WCAG contrast.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An sRGB color, written `#rrggbb` in config files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Color {
    /// Builds a color from `0xRRGGBB`.
    pub const fn hex(v: u32) -> Self {
        Self {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
        }
    }

    fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    fn mix(self, other: Color, t: f64) -> Color {
        let m = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
        Color {
            r: m(self.r, other.r),
            g: m(self.g, other.g),
            b: m(self.b, other.b),
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl FromStr for Color {
    type Err = String;

    /// Accepts `#rgb`, `#rrggbb` and the same without `#`.
    fn from_str(s: &str) -> Result<Self, String> {
        let h = s.trim().trim_start_matches('#');
        let bad = || format!("`{s}` is not a color; write it like #1d1f21");
        if !h.is_ascii() {
            return Err(bad());
        }
        let digit = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).map_err(|_| bad());
        match h.len() {
            3 => Ok(Color {
                r: digit(0, 1)? * 17,
                g: digit(1, 1)? * 17,
                b: digit(2, 1)? * 17,
            }),
            6 => Ok(Color {
                r: digit(0, 2)?,
                g: digit(2, 2)?,
                b: digit(4, 2)?,
            }),
            _ => Err(bad()),
        }
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// WCAG contrast ratio between two colors: 1 (same) to 21 (black on white).
pub fn contrast_ratio(a: Color, b: Color) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Moves `fg` towards black or white, whichever reads better on `bg`, until the contrast reaches
/// `min`. Returns `fg` unchanged when it is already readable. Used for the "minimum contrast
/// ratio" accessibility setting.
pub fn ensure_contrast(fg: Color, bg: Color, min: f64) -> Color {
    if contrast_ratio(fg, bg) >= min {
        return fg;
    }
    let target = if bg.luminance() > 0.179 {
        Color::hex(0)
    } else {
        Color::hex(0xffffff)
    };
    let mut best = target;
    for step in 1..=20 {
        let c = fg.mix(target, f64::from(step) / 20.0);
        if contrast_ratio(c, bg) >= min {
            best = c;
            break;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_print() {
        assert_eq!("#1d1f21".parse(), Ok(Color::hex(0x1d1f21)));
        assert_eq!("fff".parse(), Ok(Color::hex(0xffffff)));
        assert_eq!("#abc".parse(), Ok(Color::hex(0xaabbcc)));
        assert_eq!(Color::hex(0x0a0b0c).to_string(), "#0a0b0c");
        for bad in ["", "#12", "#12345", "red", "#gggggg", "#12345é"] {
            assert!(bad.parse::<Color>().is_err(), "{bad}");
        }
    }

    #[test]
    fn contrast_matches_wcag() {
        let w = Color::hex(0xffffff);
        let k = Color::hex(0);
        assert!((contrast_ratio(w, k) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(w, w) - 1.0).abs() < 1e-9);
        assert!((contrast_ratio(Color::hex(0x777777), w) - 4.48).abs() < 0.05);
    }

    #[test]
    fn low_contrast_text_is_lifted_to_the_minimum() {
        let bg = Color::hex(0x1d1f21);
        let dim = Color::hex(0x2a2d31);
        let fixed = ensure_contrast(dim, bg, 4.0);
        assert!(contrast_ratio(fixed, bg) >= 4.0, "{fixed}");
        let ok = Color::hex(0xc5c8c6);
        assert_eq!(ensure_contrast(ok, bg, 4.0), ok);
        let light_bg = Color::hex(0xfafafa);
        let pale = Color::hex(0xeeeeee);
        assert!(contrast_ratio(ensure_contrast(pale, light_bg, 4.5), light_bg) >= 4.5);
    }
}
