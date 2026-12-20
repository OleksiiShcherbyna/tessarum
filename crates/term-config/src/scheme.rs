//! Color schemes: built-in ones and importers for the formats other terminals use.

use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::error::{Error, Result};

/// A named set of colors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    /// Name shown in settings and used in `appearance.scheme`.
    pub name: String,
    /// Default text.
    pub foreground: Color,
    /// Default background.
    pub background: Color,
    /// Cursor.
    pub cursor: Color,
    /// Selection highlight.
    pub selection: Color,
    /// The 16 ANSI colors: black, red, green, yellow, blue, magenta, cyan, white, then bright.
    pub ansi: [Color; 16],
}

fn scheme(name: &str, fg: u32, bg: u32, cursor: u32, selection: u32, ansi: [u32; 16]) -> Scheme {
    Scheme {
        name: name.into(),
        foreground: Color::hex(fg),
        background: Color::hex(bg),
        cursor: Color::hex(cursor),
        selection: Color::hex(selection),
        ansi: ansi.map(Color::hex),
    }
}

/// The schemes that ship with the app.
pub fn builtin_schemes() -> Vec<Scheme> {
    vec![
        scheme(
            "dark",
            0xc5c8c6,
            0x1d1f21,
            0xc5c8c6,
            0x373b41,
            [
                0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6,
                0x666666, 0xd54e53, 0xb9ca4a, 0xe7c547, 0x7aa6da, 0xc397d8, 0x70c0b1, 0xeaeaea,
            ],
        ),
        scheme(
            "light",
            0x2b2b2b,
            0xfafafa,
            0x2b2b2b,
            0xcfe3f7,
            [
                0x2b2b2b, 0xc82829, 0x4d7a0b, 0x8a6d00, 0x3b6ea5, 0x8959a8, 0x2a7f7f, 0xdadada,
                0x6b6b6b, 0xe03c3c, 0x5f9511, 0xa17f00, 0x4a85c4, 0xa06fc0, 0x3a9a9a, 0xffffff,
            ],
        ),
        scheme(
            "gruvbox-dark",
            0xebdbb2,
            0x282828,
            0xebdbb2,
            0x504945,
            [
                0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
                0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
            ],
        ),
        scheme(
            "solarized-dark",
            0x839496,
            0x002b36,
            0x93a1a1,
            0x073642,
            [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ],
        ),
        scheme(
            "nord",
            0xd8dee9,
            0x2e3440,
            0xd8dee9,
            0x434c5e,
            [
                0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
                0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
            ],
        ),
        scheme(
            "catppuccin-mocha",
            0xcdd6f4,
            0x1e1e2e,
            0xf5e0dc,
            0x45475a,
            [
                0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
                0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
            ],
        ),
    ]
}

const ANSI_NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

fn color(s: &str) -> Result<Color> {
    // Alacritty writes 0xRRGGBB; everyone else #RRGGBB.
    s.trim()
        .trim_start_matches("0x")
        .parse::<Color>()
        .map_err(Error::Parse)
}

/// Imports an Alacritty color file (TOML: `[colors.primary]`, `[colors.normal]`, `[colors.bright]`).
pub fn import_alacritty(name: &str, text: &str) -> Result<Scheme> {
    let doc: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| Error::Parse(e.message().into()))?;
    let colors = doc
        .get("colors")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| {
            Error::Parse("no [colors] table: is this an Alacritty color file?".into())
        })?;
    let get = |table: &str, key: &str| -> Option<&str> {
        colors.get(table)?.as_table()?.get(key)?.as_str()
    };
    let need = |table: &str, key: &str| -> Result<Color> {
        color(get(table, key).ok_or_else(|| Error::Parse(format!("missing colors.{table}.{key}")))?)
    };
    let mut ansi = [Color::default(); 16];
    for (i, n) in ANSI_NAMES.iter().enumerate() {
        ansi[i] = need("normal", n)?;
        ansi[i + 8] = match get("bright", n) {
            Some(c) => color(c)?,
            None => ansi[i],
        };
    }
    let fg = need("primary", "foreground")?;
    Ok(Scheme {
        name: name.into(),
        foreground: fg,
        background: need("primary", "background")?,
        cursor: get("cursor", "cursor")
            .map(color)
            .transpose()?
            .unwrap_or(fg),
        selection: get("selection", "background")
            .map(color)
            .transpose()?
            .unwrap_or(ansi[8]),
        ansi,
    })
}

/// Imports a Windows Terminal scheme (JSON object with `foreground`, `black`, `brightWhite`, ...).
pub fn import_windows_terminal(text: &str) -> Result<Scheme> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| Error::Parse(e.to_string()))?;
    let get = |k: &str| v.get(k).and_then(serde_json::Value::as_str);
    let need = |k: &str| -> Result<Color> {
        color(get(k).ok_or_else(|| Error::Parse(format!("missing `{k}`")))?)
    };
    let mut ansi = [Color::default(); 16];
    for (i, n) in ANSI_NAMES.iter().enumerate() {
        // Windows Terminal calls magenta "purple".
        let key = if *n == "magenta" { "purple" } else { n };
        ansi[i] = need(key)?;
        let bright = format!("bright{}{}", key[..1].to_uppercase(), &key[1..]);
        ansi[i + 8] = need(&bright)?;
    }
    let fg = need("foreground")?;
    Ok(Scheme {
        name: get("name").unwrap_or("imported").into(),
        foreground: fg,
        background: need("background")?,
        cursor: get("cursorColor").map(color).transpose()?.unwrap_or(fg),
        selection: get("selectionBackground")
            .map(color)
            .transpose()?
            .unwrap_or(ansi[8]),
        ansi,
    })
}

/// Imports an iTerm2 `.itermcolors` file (an XML property list of component dictionaries).
pub fn import_iterm(name: &str, text: &str) -> Result<Scheme> {
    let find = |key: &str| -> Result<Color> {
        let marker = format!("<key>{key}</key>");
        let start = text
            .find(&marker)
            .ok_or_else(|| Error::Parse(format!("missing `{key}`")))?
            + marker.len();
        let end = text[start..]
            .find("</dict>")
            .map_or(text.len(), |e| start + e);
        let block = &text[start..end];
        let component = |c: &str| -> Result<u8> {
            let marker = format!("<key>{c} Component</key>");
            let at = block
                .find(&marker)
                .ok_or_else(|| Error::Parse(format!("`{key}` has no {c} component")))?
                + marker.len();
            let value = block[at..]
                .split("<real>")
                .nth(1)
                .and_then(|r| r.split("</real>").next())
                .and_then(|r| r.trim().parse::<f64>().ok())
                .ok_or_else(|| Error::Parse(format!("`{key}`: bad {c} component")))?;
            Ok((value.clamp(0.0, 1.0) * 255.0).round() as u8)
        };
        Ok(Color {
            r: component("Red")?,
            g: component("Green")?,
            b: component("Blue")?,
        })
    };
    let mut ansi = [Color::default(); 16];
    for (i, c) in ansi.iter_mut().enumerate() {
        *c = find(&format!("Ansi {i} Color"))?;
    }
    let fg = find("Foreground Color")?;
    Ok(Scheme {
        name: name.into(),
        foreground: fg,
        background: find("Background Color")?,
        cursor: find("Cursor Color").unwrap_or(fg),
        selection: find("Selection Color").unwrap_or(ansi[8]),
        ansi,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_ins_are_unique_and_readable() {
        let all = builtin_schemes();
        let mut names: Vec<_> = all.iter().map(|s| s.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert!(names.contains(&"dark") && names.contains(&"light"));
        for s in &all {
            let ratio = crate::contrast_ratio(s.foreground, s.background);
            assert!(ratio >= 4.5, "{} text contrast {ratio:.1}", s.name);
        }
    }

    #[test]
    fn schemes_round_trip_through_toml() {
        let s = builtin_schemes().remove(0);
        let text = toml::to_string(&s).expect("encode");
        assert_eq!(toml::from_str::<Scheme>(&text).expect("decode"), s);
    }

    fn alacritty() -> String {
        let mut t = String::from(
            "[colors.primary]\nforeground = \"0xd8dee9\"\nbackground = \"#2e3440\"\n[colors.cursor]\ncursor = \"0xffffff\"\n[colors.normal]\n",
        );
        for (i, n) in ANSI_NAMES.iter().enumerate() {
            t += &format!("{n} = \"0x{:02x}0000\"\n", i + 1);
        }
        t
    }

    #[test]
    fn alacritty_files_import_with_fallbacks() {
        let s = import_alacritty("nordish", &alacritty()).expect("import");
        assert_eq!(s.foreground, Color::hex(0xd8dee9));
        assert_eq!(s.background, Color::hex(0x2e3440));
        assert_eq!(s.cursor, Color::hex(0xffffff));
        assert_eq!(s.ansi[1], Color::hex(0x020000));
        assert_eq!(s.ansi[9], s.ansi[1], "missing bright falls back to normal");
        assert!(import_alacritty("x", "[colors.primary]\nforeground = \"#fff\"\n").is_err());
        assert!(import_alacritty("x", "nonsense = 1").is_err());
    }

    #[test]
    fn windows_terminal_json_imports() {
        let mut obj = serde_json::json!({"name":"Campbell","foreground":"#CCCCCC","background":"#0C0C0C","cursorColor":"#FFFFFF","selectionBackground":"#FFFFFF"});
        for (i, n) in ANSI_NAMES.iter().enumerate() {
            let key = if *n == "magenta" { "purple" } else { n };
            obj[key] = format!("#{:02X}0000", i + 1).into();
            obj[format!("bright{}{}", key[..1].to_uppercase(), &key[1..])] =
                format!("#{:02X}0000", i + 9).into();
        }
        let s = import_windows_terminal(&obj.to_string()).expect("import");
        assert_eq!(s.name, "Campbell");
        assert_eq!(s.ansi[5], Color::hex(0x060000));
        assert_eq!(s.ansi[13], Color::hex(0x0e0000));
        assert_eq!(s.selection, Color::hex(0xffffff));
        assert!(import_windows_terminal("{}").is_err());
        assert!(import_windows_terminal("not json").is_err());
    }

    #[test]
    fn iterm_plist_imports() {
        let dict = |r: f64, g: f64, b: f64| {
            format!(
                "<dict><key>Blue Component</key><real>{b}</real><key>Green Component</key><real>{g}</real><key>Red Component</key><real>{r}</real></dict>"
            )
        };
        let mut p = String::from("<plist><dict>");
        for i in 0..16 {
            p += &format!(
                "<key>Ansi {i} Color</key>{}",
                dict(f64::from(i) / 15.0, 0.0, 0.0)
            );
        }
        p += &format!("<key>Foreground Color</key>{}", dict(1.0, 1.0, 1.0));
        p += &format!("<key>Background Color</key>{}", dict(0.0, 0.0, 0.0));
        p += "</dict></plist>";
        let s = import_iterm("iterm", &p).expect("import");
        assert_eq!(s.foreground, Color::hex(0xffffff));
        assert_eq!(s.background, Color::hex(0));
        assert_eq!(s.ansi[15], Color::hex(0xff0000));
        assert_eq!(
            s.cursor, s.foreground,
            "missing cursor falls back to text color"
        );
        assert!(import_iterm("x", "<plist></plist>").is_err());
    }
}
