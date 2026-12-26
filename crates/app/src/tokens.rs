//! Design tokens: every colour, size and radius the interface uses, in one place.
//!
//! Values come from the design specification; where the specification's own numbers failed the
//! contrast rule (light-mode muted text and accent), the nearest passing value is used.

use iced::Color;

/// A colour from `0xRRGGBB`.
const fn hex(v: u32) -> Color {
    Color::from_rgb(
        ((v >> 16) & 0xff) as f32 / 255.0,
        ((v >> 8) & 0xff) as f32 / 255.0,
        (v & 0xff) as f32 / 255.0,
    )
}

/// A colour with transparency.
const fn hexa(v: u32, a: f32) -> Color {
    let c = hex(v);
    Color { a, ..c }
}

/// The colours of one theme.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)] // The full set is defined now; screens adopt it one by one.
pub struct Tokens {
    pub surface_0: Color,
    pub surface_1: Color,
    pub surface_2: Color,
    pub surface_3: Color,
    pub surface_4: Color,
    pub border_subtle: Color,
    pub border_default: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_disabled: Color,
    pub text_on_accent: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_subtle: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub info: Color,
    pub selection: Color,
    pub focus_ring: Color,
}

/// The dark theme.
pub const MIDNIGHT: Tokens = Tokens {
    surface_0: hex(0x0c131b),
    surface_1: hex(0x111a24),
    surface_2: hex(0x172230),
    surface_3: hex(0x1e2b3b),
    surface_4: hex(0x263649),
    border_subtle: hexa(0xffffff, 0.06),
    border_default: hex(0x263447),
    border_strong: hex(0x3a4d66),
    text_primary: hex(0xe6edf5),
    text_secondary: hex(0x9fb0c3),
    text_muted: hex(0x7a8ca1),
    text_disabled: hex(0x52627a),
    text_on_accent: hex(0x07101a),
    accent: hex(0x5b9dff),
    accent_hover: hex(0x7bb0ff),
    accent_pressed: hex(0x437fe0),
    accent_subtle: hexa(0x5b9dff, 0.16),
    success: hex(0x3fb97f),
    warning: hex(0xe0a93b),
    danger: hex(0xf0616d),
    info: hex(0x4fb3d9),
    selection: hexa(0x5b9dff, 0.30),
    focus_ring: hex(0x7bb0ff),
};

/// The light theme.
pub const DAYLIGHT: Tokens = Tokens {
    surface_0: hex(0xf6f8fb),
    surface_1: hex(0xeef2f7),
    surface_2: hex(0xffffff),
    surface_3: hex(0xe6ecf3),
    surface_4: hex(0xd9e2ed),
    border_subtle: hexa(0x000000, 0.06),
    border_default: hex(0xd5dde8),
    border_strong: hex(0xb4c1d1),
    text_primary: hex(0x1b2430),
    text_secondary: hex(0x4a5a6e),
    text_muted: hex(0x586a7e),
    text_disabled: hex(0x93a1b3),
    text_on_accent: hex(0xffffff),
    accent: hex(0x2a64d0),
    accent_hover: hex(0x3a76e6),
    accent_pressed: hex(0x1f50b0),
    accent_subtle: hexa(0x2a64d0, 0.12),
    success: hex(0x17754b),
    warning: hex(0x8a5f00),
    danger: hex(0xc7394a),
    info: hex(0x176b8c),
    selection: hexa(0x2a64d0, 0.22),
    focus_ring: hex(0x2a64d0),
};

/// Deep graphite with a restrained cool accent.
pub const GRAPHITE: Tokens = Tokens {
    surface_0: hex(0x17181b),
    surface_1: hex(0x1d1f23),
    surface_2: hex(0x24262b),
    surface_3: hex(0x2c2f35),
    surface_4: hex(0x363a41),
    border_subtle: hexa(0xffffff, 0.06),
    border_default: hex(0x33363d),
    border_strong: hex(0x494e57),
    text_primary: hex(0xe4e6ea),
    text_secondary: hex(0xabb0ba),
    text_muted: hex(0x8b919c),
    text_disabled: hex(0x5c616b),
    text_on_accent: hex(0x10141a),
    accent: hex(0x7aa7d9),
    accent_hover: hex(0x93bae5),
    accent_pressed: hex(0x5e8cbf),
    accent_subtle: hexa(0x7aa7d9, 0.16),
    success: hex(0x4cbb86),
    warning: hex(0xdfab48),
    danger: hex(0xee6a74),
    info: hex(0x5ab2d4),
    selection: hexa(0x7aa7d9, 0.3),
    focus_ring: hex(0x93bae5),
};

/// Warm off-white with a muted olive accent.
pub const CLOUD: Tokens = Tokens {
    surface_0: hex(0xfaf8f4),
    surface_1: hex(0xf2efe8),
    surface_2: hex(0xffffff),
    surface_3: hex(0xebe7de),
    surface_4: hex(0xdfdacf),
    border_subtle: hexa(0x000000, 0.06),
    border_default: hex(0xded9cd),
    border_strong: hex(0xbcb5a5),
    text_primary: hex(0x26241f),
    text_secondary: hex(0x524e45),
    text_muted: hex(0x666157),
    text_disabled: hex(0x9e988b),
    text_on_accent: hex(0xffffff),
    accent: hex(0x52682a),
    accent_hover: hex(0x627b33),
    accent_pressed: hex(0x40521f),
    accent_subtle: hexa(0x52682a, 0.12),
    success: hex(0x17754b),
    warning: hex(0x835a00),
    danger: hex(0xbb2f40),
    info: hex(0x176b8c),
    selection: hexa(0x52682a, 0.22),
    focus_ring: hex(0x52682a),
};

/// Slate with a muted teal accent, for operations work.
pub const SLATE: Tokens = Tokens {
    surface_0: hex(0x1b2228),
    surface_1: hex(0x212a31),
    surface_2: hex(0x28333b),
    surface_3: hex(0x313d47),
    surface_4: hex(0x3c4a55),
    border_subtle: hexa(0xffffff, 0.06),
    border_default: hex(0x36444f),
    border_strong: hex(0x4d5e6b),
    text_primary: hex(0xdfe6ea),
    text_secondary: hex(0xa9b8c1),
    text_muted: hex(0x8fa1ac),
    text_disabled: hex(0x5d6d77),
    text_on_accent: hex(0x0c1a18),
    accent: hex(0x5fbfae),
    accent_hover: hex(0x7bd0c1),
    accent_pressed: hex(0x479c8d),
    accent_subtle: hexa(0x5fbfae, 0.16),
    success: hex(0x74c281),
    warning: hex(0xe0b04a),
    danger: hex(0xf2747d),
    info: hex(0x6cb6d9),
    selection: hexa(0x5fbfae, 0.3),
    focus_ring: hex(0x7bd0c1),
};

/// Every look that ships with the app, by the name of its colour scheme.
pub const BUILTIN: [(&str, Tokens); 5] = [
    ("dark", MIDNIGHT),
    ("light", DAYLIGHT),
    ("graphite", GRAPHITE),
    ("cloud", CLOUD),
    ("slate", SLATE),
];

/// The surface and the line of everything that floats over the window, the same as the server
/// list: darker than the terminal, inside a thin edge.
pub fn floating(theme: &iced::Theme) -> (Color, Color) {
    let bg = theme.palette().background;
    let t = Tokens::for_background(bg);
    if t.matches(bg) {
        (t.surface_1, t.border_default)
    } else {
        // A scheme of the person's own: the same mixing as the strip of tabs.
        let dark = |c: f32| c * 0.7;
        let toward = if bg.r + bg.g + bg.b > 1.5 { 0.0 } else { 1.0 };
        let edge = |c: f32| c + (toward - c) * 0.12;
        (
            Color::from_rgb(dark(bg.r), dark(bg.g), dark(bg.b)),
            Color::from_rgb(edge(bg.r), edge(bg.g), edge(bg.b)),
        )
    }
}

/// How strong a black over the window is: `dark` over a dark one, `light` over a light one.
pub fn shade(theme: &iced::Theme, dark: f32, light: f32) -> f32 {
    if luminance(theme.palette().background) > 0.5 {
        light
    } else {
        dark
    }
}

/// The style of a raised layer (menu, dialog, floating bar, card): large corners, the floating
/// surface and line, and a shadow under it.
pub fn raised(theme: &iced::Theme) -> iced::widget::container::Style {
    let (surface, edge) = floating(theme);
    iced::widget::container::Style {
        background: Some(iced::Background::Color(surface)),
        text_color: Some(theme.palette().text),
        border: iced::Border {
            color: edge,
            width: 1.0,
            radius: radius::LG.into(),
        },
        shadow: iced::Shadow {
            // On a light window the same black reads as a dirty halo.
            color: Color::from_rgba(0.0, 0.0, 0.0, shade(theme, 0.45, 0.16)),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..iced::widget::container::Style::default()
    }
}

/// The dimming behind a modal dialog.
pub fn backdrop(theme: &iced::Theme) -> Color {
    Color::from_rgba(0.0, 0.0, 0.0, shade(theme, 0.5, 0.25))
}

/// Spacing, on a 4 px base.
#[allow(dead_code)]
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    pub const HUGE: f32 = 48.0;
}

/// Corner radii.
#[allow(dead_code)]
pub mod radius {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 12.0;
    pub const XL: f32 = 16.0;
}

/// The colours of the colour scheme in use: background, text and an accent. The window's own
/// surfaces (settings, menus, drop-down lists, dialogs) are drawn from them, so they follow the
/// scheme the person chose.
static SCHEME: std::sync::Mutex<Option<(Color, Color, Color)>> = std::sync::Mutex::new(None);

/// Tells the tokens which scheme is in use.
pub fn use_scheme(bg: Color, fg: Color, accent: Color) {
    if let Ok(mut s) = SCHEME.lock() {
        *s = Some((bg, fg, accent));
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.0,
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

impl Tokens {
    /// Surfaces, lines and text made from a scheme's own colours.
    pub fn derive(bg: Color, fg: Color, accent: Color) -> Tokens {
        let dark = luminance(bg) <= 0.5;
        let base = if dark { MIDNIGHT } else { DAYLIGHT };
        // Text that stays readable on the background whatever the scheme.
        let fg = if ratio(bg, fg) < 4.5 {
            base.text_primary
        } else {
            fg
        };
        let on_accent = if luminance(accent) > 0.4 {
            DAYLIGHT.text_primary
        } else {
            MIDNIGHT.text_primary
        };
        Tokens {
            surface_0: bg,
            surface_1: mix(bg, fg, 0.04),
            surface_2: mix(bg, fg, 0.08),
            surface_3: mix(bg, fg, 0.12),
            surface_4: mix(bg, fg, 0.17),
            border_subtle: with_alpha(fg, 0.06),
            border_default: mix(bg, fg, 0.16),
            border_strong: mix(bg, fg, 0.28),
            text_primary: fg,
            text_secondary: mix(bg, fg, 0.72),
            text_muted: mix(bg, fg, 0.58),
            text_disabled: mix(bg, fg, 0.38),
            text_on_accent: on_accent,
            accent,
            accent_hover: mix(accent, fg, 0.2),
            accent_pressed: mix(accent, bg, 0.2),
            accent_subtle: with_alpha(accent, 0.18),
            success: base.success,
            warning: base.warning,
            danger: base.danger,
            info: base.info,
            selection: with_alpha(accent, 0.30),
            focus_ring: mix(accent, fg, 0.2),
        }
    }

    /// The theme that goes with a terminal background: the built-in light or dark one when the
    /// background is theirs, otherwise one made from the scheme in use.
    pub fn for_background(bg: Color) -> Tokens {
        if let Some((_, own)) = BUILTIN.iter().find(|(_, t)| t.matches(bg)) {
            return *own;
        }
        let builtin = if luminance(bg) > 0.5 {
            DAYLIGHT
        } else {
            MIDNIGHT
        };
        let known = SCHEME.lock().ok().and_then(|s| *s);
        match known {
            Some((b, fg, accent)) if close(b, bg) => Tokens::derive(bg, fg, accent),
            _ => Tokens::derive(bg, builtin.text_primary, builtin.accent),
        }
    }

    /// Whether `bg` is this look's own surface, so the chrome may use the tokens.
    pub fn matches(&self, bg: Color) -> bool {
        close(self.surface_0, bg)
    }
}

fn close(a: Color, b: Color) -> bool {
    (a.r - b.r).abs() < 0.004 && (a.g - b.g).abs() < 0.004 && (a.b - b.b).abs() < 0.004
}

fn channel(c: f32) -> f32 {
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance, 0 (black) to 1 (white).
pub fn luminance(c: Color) -> f32 {
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// WCAG contrast ratio of two opaque colours, 1 to 21.
pub fn ratio(a: Color, b: Color) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The same, for the tests.
#[cfg(test)]
pub fn contrast(a: Color, b: Color) -> f32 {
    ratio(a, b)
}

pub use crate::fade_scroll::vscroll;

#[cfg(test)]
mod tests {
    use super::*;

    fn over(top: Color, base: Color) -> Color {
        Color::from_rgb(
            top.r * top.a + base.r * (1.0 - top.a),
            top.g * top.a + base.g * (1.0 - top.a),
            top.b * top.a + base.b * (1.0 - top.a),
        )
    }

    #[test]
    fn text_and_accent_pass_wcag_aa_on_every_surface_in_both_themes() {
        for (name, t) in BUILTIN {
            for (sname, s) in [
                ("surface_0", t.surface_0),
                ("surface_1", t.surface_1),
                ("surface_2", t.surface_2),
            ] {
                for (tname, c) in [
                    ("primary", t.text_primary),
                    ("secondary", t.text_secondary),
                    ("muted", t.text_muted),
                    ("accent", t.accent),
                ] {
                    let r = contrast(c, s);
                    assert!(r >= 4.5, "{name}: {tname} on {sname} is {r:.2}:1");
                }
            }
            let r = contrast(t.text_on_accent, t.accent);
            assert!(r >= 4.5, "{name}: text on accent is {r:.2}:1");
            for (n, c) in [
                ("success", t.success),
                ("warning", t.warning),
                ("danger", t.danger),
                ("info", t.info),
            ] {
                // Small text in the light look; marks and large text in the dark one.
                let least = if luminance(t.surface_0) > 0.5 {
                    4.5
                } else {
                    3.0
                };
                for s in [t.surface_0, t.surface_1, t.surface_2] {
                    let r = contrast(c, s);
                    assert!(r >= least, "{name}: {n} is {r:.2}:1");
                }
            }
        }
    }

    #[test]
    fn surfaces_get_lighter_step_by_step_in_the_dark_theme_and_borders_show() {
        let t = MIDNIGHT;
        let l = [
            t.surface_0,
            t.surface_1,
            t.surface_2,
            t.surface_3,
            t.surface_4,
        ]
        .map(luminance);
        assert!(l.windows(2).all(|w| w[0] < w[1]));
        for (_, t) in BUILTIN {
            assert!(contrast(t.border_default, t.surface_0) > 1.2);
            assert!(contrast(over(t.selection, t.surface_0), t.text_primary) >= 4.5);
        }
    }

    #[test]
    fn every_built_in_look_has_the_colour_scheme_it_is_named_after() {
        let schemes = term_config::builtin_schemes();
        for (name, t) in BUILTIN {
            let s = schemes.iter().find(|s| s.name == name).expect(name);
            let bg = Color::from_rgb8(s.background.r, s.background.g, s.background.b);
            assert!(t.matches(bg), "{name}");
            assert!(Tokens::for_background(bg).accent == t.accent, "{name}");
        }
    }

    #[test]
    fn the_theme_follows_the_background() {
        assert!(MIDNIGHT.matches(MIDNIGHT.surface_0));
        assert!(!MIDNIGHT.matches(DAYLIGHT.surface_0));
        assert!(Tokens::for_background(DAYLIGHT.surface_0).matches(DAYLIGHT.surface_0));
        // A background of no built-in look gets surfaces made from it, on the right side.
        let odd = Tokens::for_background(Color::BLACK);
        assert!(odd.matches(Color::BLACK));
        assert!(luminance(odd.text_primary) > 0.5);
    }

    #[test]
    fn the_scale_is_on_the_four_pixel_grid() {
        for v in [
            space::XS,
            space::SM,
            space::MD,
            space::LG,
            space::XL,
            space::XXL,
            space::HUGE,
        ] {
            assert_eq!(v % 4.0, 0.0);
        }
    }

    /// Gaps between things come from one scale: 0, 1, 2 (hairlines), 4, 6, 8, 12, 16, 24.
    #[test]
    fn gaps_stay_on_the_scale() {
        for (file, src) in [
            ("settings_ui.rs", include_str!("settings_ui.rs")),
            ("app/dialogs.rs", include_str!("app/dialogs.rs")),
            ("app/chrome.rs", include_str!("app/chrome.rs")),
            ("app/panes.rs", include_str!("app/panes.rs")),
        ] {
            for after in src.split(".spacing(").skip(1) {
                let value = after.split(')').next().unwrap_or_default();
                if let Ok(v) = value.parse::<f32>() {
                    let scale = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0];
                    assert!(scale.contains(&v), "{file}: spacing {v}");
                }
            }
        }
    }

    /// A ratchet toward "no colours outside this module": the number of literal colours in the
    /// screens may only go down. Lower the numbers when colours move into tokens.
    #[test]
    fn literal_colours_outside_tokens_do_not_grow() {
        let count = |src: &str| {
            ["Color::from_rgb(", "Color::from_rgba(", "Color::from_rgb8("]
                .iter()
                .map(|p| src.matches(p).count())
                .sum::<usize>()
        };
        let limits = [
            ("app.rs", count(include_str!("app.rs")), 7),
            ("settings_ui.rs", count(include_str!("settings_ui.rs")), 2), // the second is a colour the user typed (highlight rules)
            ("sftp_panel.rs", count(include_str!("sftp_panel.rs")), 0),
            ("ports_panel.rs", count(include_str!("ports_panel.rs")), 0),
            ("palette.rs", count(include_str!("palette.rs")), 0),
        ];
        for (file, found, max) in limits {
            assert!(
                found <= max,
                "{file} has {found} literal colours, limit {max}"
            );
        }
    }
}
