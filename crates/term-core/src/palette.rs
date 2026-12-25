//! Colors: the 16 ANSI colors, the 256-color cube and truecolor, resolved to plain RGB.

use alacritty_terminal::vte::ansi::{Color, NamedColor};

/// A 24-bit color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// Builds a color from a `0xRRGGBB` value.
    pub const fn hex(v: u32) -> Self {
        Self {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
        }
    }

    fn dimmed(self) -> Self {
        let f = |c: u8| (u16::from(c) * 2 / 3) as u8;
        Self {
            r: f(self.r),
            g: f(self.g),
            b: f(self.b),
        }
    }
}

/// What the grey of comments keeps against the background.
const GREY_CONTRAST: f64 = 3.5;

/// The colors a terminal draws with.
#[derive(Debug, Clone)]
pub struct Palette {
    /// The 16 ANSI colors: 0-7 normal, 8-15 bright.
    pub ansi: [Rgb; 16],
    /// Default foreground.
    pub foreground: Rgb,
    /// Default background.
    pub background: Rgb,
    /// Cursor color.
    pub cursor: Rgb,
    /// Minimum contrast between text and background (1 = off).
    pub min_contrast: f64,
}

impl Default for Palette {
    /// A dark scheme.
    fn default() -> Self {
        Self {
            ansi: [
                Rgb::hex(0x1d1f21),
                Rgb::hex(0xcc6666),
                Rgb::hex(0xb5bd68),
                Rgb::hex(0xf0c674),
                Rgb::hex(0x81a2be),
                Rgb::hex(0xb294bb),
                Rgb::hex(0x8abeb7),
                Rgb::hex(0xc5c8c6),
                Rgb::hex(0x666666),
                Rgb::hex(0xd54e53),
                Rgb::hex(0xb9ca4a),
                Rgb::hex(0xe7c547),
                Rgb::hex(0x7aa6da),
                Rgb::hex(0xc397d8),
                Rgb::hex(0x70c0b1),
                Rgb::hex(0xeaeaea),
            ],
            foreground: Rgb::hex(0xc5c8c6),
            background: Rgb::hex(0x1d1f21),
            cursor: Rgb::hex(0xc5c8c6),
            min_contrast: 1.0,
        }
    }
}

impl Palette {
    /// Color of a 256-color index: 0-15 from the palette, 16-231 the 6x6x6 cube, 232-255 grays.
    pub fn indexed(&self, i: u8) -> Rgb {
        match i {
            0..=15 => self.ansi[usize::from(i)],
            16..=231 => {
                let n = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
                Rgb {
                    r: level(n / 36),
                    g: level(n / 6 % 6),
                    b: level(n % 6),
                }
            }
            232..=255 => {
                let v = 8 + 10 * (i - 232);
                Rgb { r: v, g: v, b: v }
            }
        }
    }

    /// Resolves a terminal color. `overrides` holds colors a program changed at run time
    /// (OSC 4/10/11), indexed like alacritty's color table.
    pub fn resolve(&self, color: Color, overrides: &dyn Fn(usize) -> Option<Rgb>) -> Rgb {
        match color {
            Color::Spec(c) => Rgb {
                r: c.r,
                g: c.g,
                b: c.b,
            },
            Color::Indexed(i) => overrides(usize::from(i)).unwrap_or_else(|| self.indexed(i)),
            Color::Named(n) => {
                if let Some(c) = overrides(n as usize) {
                    return c;
                }
                let ansi = |i: usize| self.ansi[i];
                match n {
                    NamedColor::Foreground
                    | NamedColor::BrightForeground
                    | NamedColor::DimForeground => self.foreground,
                    NamedColor::Background => self.background,
                    NamedColor::Cursor => self.cursor,
                    NamedColor::DimBlack => ansi(0).dimmed(),
                    NamedColor::DimRed => ansi(1).dimmed(),
                    NamedColor::DimGreen => ansi(2).dimmed(),
                    NamedColor::DimYellow => ansi(3).dimmed(),
                    NamedColor::DimBlue => ansi(4).dimmed(),
                    NamedColor::DimMagenta => ansi(5).dimmed(),
                    NamedColor::DimCyan => ansi(6).dimmed(),
                    NamedColor::DimWhite => ansi(7).dimmed(),
                    other => ansi(other as usize & 15),
                }
            }
        }
    }

    /// The bright twin of a normal ANSI color (used for bold text), if `color` is one.
    pub fn brighten(color: Color) -> Color {
        match color {
            Color::Named(n) if (n as usize) < 8 => Color::Indexed(n as u8 + 8),
            Color::Indexed(i) if i < 8 => Color::Indexed(i + 8),
            other => other,
        }
    }

    /// Lifts the grey of comments and suggestions (colour 8) until it can be read on the
    /// terminal's own background, whatever the minimum contrast is set to: many schemes put it
    /// so close to the background that it is lost, the more so in a see-through window.
    /// Elsewhere it is left alone, so that what a program hid on purpose stays hidden.
    pub fn readable_grey(&self, color: Color, fg: Rgb, bg: Rgb) -> Rgb {
        let grey = matches!(
            color,
            Color::Named(NamedColor::BrightBlack) | Color::Indexed(8)
        );
        if grey && bg == self.background {
            self.lifted(fg, bg, GREY_CONTRAST)
        } else {
            fg
        }
    }

    /// Lifts `fg` until it reads on `bg` at the configured minimum contrast.
    pub fn readable(&self, fg: Rgb, bg: Rgb) -> Rgb {
        if self.min_contrast <= 1.0 {
            return fg;
        }
        self.lifted(fg, bg, self.min_contrast)
    }

    fn lifted(&self, fg: Rgb, bg: Rgb, min: f64) -> Rgb {
        let c = term_api::ensure_contrast(
            term_api::Color {
                r: fg.r,
                g: fg.g,
                b: fg.b,
            },
            term_api::Color {
                r: bg.r,
                g: bg.g,
                b: bg.b,
            },
            min,
        );
        Rgb {
            r: c.r,
            g: c.g,
            b: c.b,
        }
    }

    /// Dims a color (SGR 2).
    pub fn dim(c: Rgb) -> Rgb {
        c.dimmed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: usize) -> Option<Rgb> {
        None
    }

    #[test]
    fn cube_corners() {
        let p = Palette::default();
        assert_eq!(p.indexed(16), Rgb::hex(0x000000));
        assert_eq!(p.indexed(231), Rgb::hex(0xffffff));
        assert_eq!(p.indexed(196), Rgb::hex(0xff0000));
    }

    #[test]
    fn grays_ramp() {
        let p = Palette::default();
        assert_eq!(p.indexed(232), Rgb::hex(0x080808));
        assert_eq!(p.indexed(255), Rgb::hex(0xeeeeee));
    }

    #[test]
    fn named_and_truecolor() {
        let p = Palette::default();
        assert_eq!(p.resolve(Color::Named(NamedColor::Red), &none), p.ansi[1]);
        assert_eq!(
            p.resolve(Color::Named(NamedColor::BrightRed), &none),
            p.ansi[9]
        );
        assert_eq!(
            p.resolve(Color::Named(NamedColor::Background), &none),
            p.background
        );
        let spec = Color::Spec(alacritty_terminal::vte::ansi::Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(p.resolve(spec, &none), Rgb { r: 1, g: 2, b: 3 });
    }

    #[test]
    fn runtime_override_wins() {
        let p = Palette::default();
        let red = Rgb::hex(0x123456);
        let over = |i: usize| (i == 1).then_some(red);
        assert_eq!(p.resolve(Color::Indexed(1), &over), red);
        assert_eq!(p.resolve(Color::Named(NamedColor::Red), &over), red);
    }

    #[test]
    fn readable_lifts_dim_text_only_when_asked() {
        let mut p = Palette::default();
        let (dim, bg) = (Rgb::hex(0x2a2d31), Rgb::hex(0x1d1f21));
        assert_eq!(p.readable(dim, bg), dim, "off by default");
        p.min_contrast = 4.5;
        let lifted = p.readable(dim, bg);
        assert_ne!(lifted, dim);
        assert_eq!(p.readable(Rgb::hex(0xeeeeee), bg), Rgb::hex(0xeeeeee));
    }

    #[test]
    fn bold_brightens_only_normal_colors() {
        assert_eq!(
            Palette::brighten(Color::Named(NamedColor::Red)),
            Color::Indexed(9)
        );
        assert_eq!(Palette::brighten(Color::Indexed(200)), Color::Indexed(200));
    }
}
