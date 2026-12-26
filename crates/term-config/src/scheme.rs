//! Color schemes: built-in ones and importers for the formats other terminals use.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use term_api::Color;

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
            0xe6edf5,
            0x0c131b,
            0x5b9dff,
            0x254a7a,
            [
                0x1d2733, 0xef6b73, 0x7fd18b, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc5d0dc,
                0x4b5a6c, 0xff8a92, 0x9be3a5, 0xf2d49a, 0x82c0ff, 0xd9a0ee, 0x7ad4e0, 0xf1f5f9,
            ],
        ),
        scheme(
            "light",
            0x1b2430,
            0xf6f8fb,
            0x2a64d0,
            0xcfe3f7,
            [
                0x2b2b2b, 0xc82829, 0x4d7a0b, 0x8a6d00, 0x3b6ea5, 0x8959a8, 0x2a7f7f, 0xdadada,
                0x6b6b6b, 0xe03c3c, 0x5f9511, 0xa17f00, 0x4a85c4, 0xa06fc0, 0x3a9a9a, 0xffffff,
            ],
        ),
        scheme(
            "graphite",
            0xe4e6ea,
            0x17181b,
            0x7aa7d9,
            0x2f4258,
            [
                0x2c2f35, 0xef6b73, 0x7fd18b, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc5d0dc,
                0x5c616b, 0xff8a92, 0x9be3a5, 0xf2d49a, 0x82c0ff, 0xd9a0ee, 0x7ad4e0, 0xf1f5f9,
            ],
        ),
        scheme(
            "cloud",
            0x26241f,
            0xfaf8f4,
            0x52682a,
            0xe0e6cd,
            [
                0x2b2b2b, 0xc82829, 0x4d7a0b, 0x8a6d00, 0x3b6ea5, 0x8959a8, 0x2a7f7f, 0xdadada,
                0x6b6b6b, 0xe03c3c, 0x5f9511, 0xa17f00, 0x4a85c4, 0xa06fc0, 0x3a9a9a, 0xffffff,
            ],
        ),
        scheme(
            "slate",
            0xdfe6ea,
            0x1b2228,
            0x5fbfae,
            0x2a4d4a,
            [
                0x313d47, 0xef6b73, 0x7fd18b, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc5d0dc,
                0x5d6d77, 0xff8a92, 0x9be3a5, 0xf2d49a, 0x82c0ff, 0xd9a0ee, 0x7ad4e0, 0xf1f5f9,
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
        scheme(
            "dracula",
            0xf8f8f2,
            0x282a36,
            0xf8f8f2,
            0x44475a,
            [
                0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
                0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
            ],
        ),
        scheme(
            "tokyo-night",
            0xc0caf5,
            0x1a1b26,
            0xc0caf5,
            0x33467c,
            [
                0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
                0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
            ],
        ),
        scheme(
            "one-dark",
            0xabb2bf,
            0x282c34,
            0x528bff,
            0x3e4451,
            [
                0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
                0x545862, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xc8ccd4,
            ],
        ),
        scheme(
            "solarized-light",
            0x586e75,
            0xfdf6e3,
            0x586e75,
            0xeee8d5,
            [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ],
        ),
        scheme(
            "gruvbox-light",
            0x3c3836,
            0xfbf1c7,
            0x3c3836,
            0xd5c4a1,
            [
                0xfbf1c7, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0x7c6f64,
                0x928374, 0x9d0006, 0x79740e, 0xb57614, 0x076678, 0x8f3f71, 0x427b58, 0x3c3836,
            ],
        ),
        scheme(
            "catppuccin-latte",
            0x4c4f69,
            0xeff1f5,
            0xdc8a78,
            0xacb0be,
            [
                0x5c5f77, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xacb0be,
                0x6c6f85, 0xd20f39, 0x40a02b, 0xdf8e1d, 0x1e66f5, 0xea76cb, 0x179299, 0xbcc0cc,
            ],
        ),
        scheme(
            "catppuccin-macchiato",
            0xcad3f5,
            0x24273a,
            0xf4dbd6,
            0x5b6078,
            [
                0x494d64, 0xed8796, 0xa6da95, 0xeed49f, 0x8aadf4, 0xf5bde6, 0x8bd5ca, 0xb8c0e0,
                0x5b6078, 0xed8796, 0xa6da95, 0xeed49f, 0x8aadf4, 0xf5bde6, 0x8bd5ca, 0xa5adcb,
            ],
        ),
        scheme(
            "catppuccin-frappe",
            0xc6d0f5,
            0x303446,
            0xf2d5cf,
            0x626880,
            [
                0x51576d, 0xe78284, 0xa6d189, 0xe5c890, 0x8caaee, 0xf4b8e4, 0x81c8be, 0xb5bfe2,
                0x626880, 0xe78284, 0xa6d189, 0xe5c890, 0x8caaee, 0xf4b8e4, 0x81c8be, 0xa5adce,
            ],
        ),
        scheme(
            "rose-pine",
            0xe0def4,
            0x191724,
            0x524f67,
            0x2a283e,
            [
                0x26233a, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
                0x6e6a86, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
            ],
        ),
        scheme(
            "github-dark",
            0xc9d1d9,
            0x0d1117,
            0x58a6ff,
            0x264f78,
            [
                0x484f58, 0xff7b72, 0x3fb950, 0xd29922, 0x58a6ff, 0xbc8cff, 0x39c5cf, 0xb1bac4,
                0x6e7681, 0xffa198, 0x56d364, 0xe3b341, 0x79c0ff, 0xd2a8ff, 0x56d4dd, 0xf0f6fc,
            ],
        ),
        scheme(
            "github-light",
            0x24292f,
            0xffffff,
            0x0969da,
            0xb6e3ff,
            [
                0x24292f, 0xcf222e, 0x116329, 0x4d2d00, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781,
                0x57606a, 0xa40e26, 0x1a7f37, 0x633c01, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
            ],
        ),
        scheme(
            "monokai",
            0xf8f8f2,
            0x272822,
            0xf8f8f0,
            0x49483e,
            [
                0x272822, 0xf92672, 0xa6e22e, 0xf4bf75, 0x66d9ef, 0xae81ff, 0xa1efe4, 0xf8f8f2,
                0x75715e, 0xf92672, 0xa6e22e, 0xf4bf75, 0x66d9ef, 0xae81ff, 0xa1efe4, 0xf9f8f5,
            ],
        ),
        scheme(
            "everforest-dark",
            0xd3c6aa,
            0x2d353b,
            0xd3c6aa,
            0x543a48,
            [
                0x475258, 0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa,
                0x475258, 0xe67e80, 0xa7c080, 0xdbbc7f, 0x7fbbb3, 0xd699b6, 0x83c092, 0xd3c6aa,
            ],
        ),
        scheme(
            "kanagawa",
            0xdcd7ba,
            0x1f1f28,
            0xc8c093,
            0x2d4f67,
            [
                0x090618, 0xc34043, 0x76946a, 0xc0a36e, 0x7e9cd8, 0x957fb8, 0x6a9589, 0xc8c093,
                0x727169, 0xe82424, 0x98bb6c, 0xe6c384, 0x7fb4ca, 0x938aa9, 0x7aa89f, 0xdcd7ba,
            ],
        ),
        scheme(
            "ayu-dark",
            0xb3b1ad,
            0x0a0e14,
            0xe6b450,
            0x253340,
            [
                0x01060e, 0xea6c73, 0x91b362, 0xf9af4f, 0x53bdfa, 0xfae994, 0x90e1c6, 0xc7c7c7,
                0x686868, 0xf07178, 0xc2d94c, 0xffb454, 0x59c2ff, 0xffee99, 0x95e6cb, 0xffffff,
            ],
        ),
        scheme(
            "material-ocean",
            0x8f93a2,
            0x0f111a,
            0xffcc00,
            0x1f2233,
            [
                0x000000, 0xff5370, 0xc3e88d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xffffff,
                0x546e7a, 0xff5370, 0xc3e88d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xffffff,
            ],
        ),
        scheme(
            "night-owl",
            0xd6deeb,
            0x011627,
            0x80a4c2,
            0x1d3b53,
            [
                0x011627, 0xef5350, 0x22da6e, 0xaddb67, 0x82aaff, 0xc792ea, 0x21c7a8, 0xffffff,
                0x575656, 0xef5350, 0x22da6e, 0xffeb95, 0x82aaff, 0xc792ea, 0x7fdbca, 0xffffff,
            ],
        ),
        scheme(
            "tokyo-night-storm",
            0xc0caf5,
            0x24283b,
            0xc0caf5,
            0x364a82,
            [
                0x1d202f, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
                0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
            ],
        ),
        scheme(
            "tokyo-night-day",
            0x3760bf,
            0xe1e2e7,
            0x3760bf,
            0xb7c1e3,
            [
                0xe9e9ed, 0xf52a65, 0x587539, 0x8c6c3e, 0x2e7de9, 0x9854f1, 0x007197, 0x6172b0,
                0xa1a6c5, 0xf52a65, 0x587539, 0x8c6c3e, 0x2e7de9, 0x9854f1, 0x007197, 0x3760bf,
            ],
        ),
        scheme(
            "rose-pine-moon",
            0xe0def4,
            0x232136,
            0x56526e,
            0x44415a,
            [
                0x393552, 0xeb6f92, 0x3e8fb0, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xea9a97, 0xe0def4,
                0x6e6a86, 0xeb6f92, 0x3e8fb0, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xea9a97, 0xe0def4,
            ],
        ),
        scheme(
            "rose-pine-dawn",
            0x575279,
            0xfaf4ed,
            0x9893a5,
            0xdfdad9,
            [
                0xf2e9e1, 0xb4637a, 0x286983, 0xea9d34, 0x56949f, 0x907aa9, 0xd7827e, 0x575279,
                0x9893a5, 0xb4637a, 0x286983, 0xea9d34, 0x56949f, 0x907aa9, 0xd7827e, 0x575279,
            ],
        ),
        scheme(
            "one-light",
            0x383a42,
            0xfafafa,
            0x526fff,
            0xe5e5e6,
            [
                0x383a42, 0xe45649, 0x50a14f, 0xc18401, 0x4078f2, 0xa626a4, 0x0184bc, 0xa0a1a7,
                0x4f525e, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
            ],
        ),
        scheme(
            "ayu-mirage",
            0xcccac2,
            0x1f2430,
            0xffcc66,
            0x34455a,
            [
                0x171b24, 0xed8274, 0x87d96c, 0xfacc6e, 0x6dcbfa, 0xdabafa, 0x90e1c6, 0xc7c7c7,
                0x686868, 0xf28779, 0xd5ff80, 0xffd173, 0x73d0ff, 0xdfbfff, 0x95e6cb, 0xffffff,
            ],
        ),
        scheme(
            "ayu-light",
            0x5c6166,
            0xfcfcfc,
            0xff9940,
            0xd1e4f4,
            [
                0x000000, 0xea6c6d, 0x6cbf43, 0xeca944, 0x3199e1, 0x9e75c7, 0x46ba94, 0xc7c7c7,
                0x686868, 0xf07171, 0x86b300, 0xf2ae49, 0x399ee6, 0xa37acc, 0x4cbf99, 0xd1d1d1,
            ],
        ),
        scheme(
            "palenight",
            0x959dcb,
            0x292d3e,
            0xffcc00,
            0x444267,
            [
                0x434759, 0xff5370, 0xc3e88d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xd0d0d0,
                0x676e95, 0xff5370, 0xc3e88d, 0xffcb6b, 0x82aaff, 0xc792ea, 0x89ddff, 0xffffff,
            ],
        ),
        scheme(
            "synthwave-84",
            0xffffff,
            0x262335,
            0x03edf9,
            0x463465,
            [
                0x495495, 0xfe4450, 0x72f1b8, 0xfede5d, 0x03edf9, 0xff7edb, 0x03edf9, 0xffffff,
                0x6d77b3, 0xfe4450, 0x72f1b8, 0xf97e72, 0x03edf9, 0xff7edb, 0x03edf9, 0xffffff,
            ],
        ),
        scheme(
            "cobalt2",
            0xffffff,
            0x193549,
            0xf0cc09,
            0x0d3a58,
            [
                0x000000, 0xff0000, 0x38de21, 0xffe50a, 0x1460d2, 0xff005d, 0x00bbbb, 0xbbbbbb,
                0x555555, 0xf40e17, 0x3bd01d, 0xedc809, 0x5555ff, 0xff55ff, 0x6ae3fa, 0xffffff,
            ],
        ),
        scheme(
            "zenburn",
            0xdcdccc,
            0x3f3f3f,
            0xaaaaaa,
            0x5f5f5f,
            [
                0x4d4d4d, 0x705050, 0x60b48a, 0xf0dfaf, 0x506070, 0xdc8cc3, 0x8cd0d3, 0xdcdccc,
                0x709080, 0xdca3a3, 0xc3bf9f, 0xe0cf9f, 0x94bff3, 0xec93d3, 0x93e0e3, 0xffffff,
            ],
        ),
        scheme(
            "oceanic-next",
            0xc0c5ce,
            0x1b2b34,
            0xc0c5ce,
            0x343d46,
            [
                0x1b2b34, 0xec5f67, 0x99c794, 0xfac863, 0x6699cc, 0xc594c5, 0x5fb3b3, 0xc0c5ce,
                0x65737e, 0xec5f67, 0x99c794, 0xfac863, 0x6699cc, 0xc594c5, 0x5fb3b3, 0xd8dee9,
            ],
        ),
        scheme(
            "horizon",
            0xd5d8da,
            0x1c1e26,
            0xe95678,
            0x2e303e,
            [
                0x16161c, 0xe95678, 0x29d398, 0xfab795, 0x26bbd9, 0xee64ac, 0x59e1e3, 0xd5d8da,
                0x5b5858, 0xec6a88, 0x3fdaa4, 0xfbc3a7, 0x3fc4de, 0xf075b5, 0x6be4e6, 0xd5d8da,
            ],
        ),
        scheme(
            "nightfox",
            0xcdcecf,
            0x192330,
            0xcdcecf,
            0x2b3b51,
            [
                0x393b44, 0xc94f6d, 0x81b29a, 0xdbc074, 0x719cd6, 0x9d79d6, 0x63cdcf, 0xdfdfe0,
                0x475072, 0xd16983, 0x8ebaa4, 0xe0c989, 0x86abdc, 0xbaa1e2, 0x7ad5d6, 0xe4e4e5,
            ],
        ),
        scheme(
            "everforest-light",
            0x5c6a72,
            0xfdf6e3,
            0x5c6a72,
            0xe6e2cc,
            [
                0x7a8478, 0xe67e80, 0x9ab373, 0xc1a266, 0x7fbbb3, 0xd699b6, 0x83c092, 0xa6b0a0,
                0x939f91, 0xf85552, 0x8da101, 0xdfa000, 0x3a94c5, 0xdf69ba, 0x35a77c, 0xdfddc8,
            ],
        ),
        scheme(
            "iceberg",
            0xc6c8d1,
            0x161821,
            0xc6c8d1,
            0x272c42,
            [
                0x1e2132, 0xe27878, 0xb4be82, 0xe2a478, 0x84a0c6, 0xa093c7, 0x89b8c2, 0xc6c8d1,
                0x6b7089, 0xe98989, 0xc0ca8e, 0xe9b189, 0x91acd1, 0xada0d3, 0x95c4ce, 0xd2d4de,
            ],
        ),
        scheme(
            "poimandres",
            0xa6accd,
            0x1b1e28,
            0xa6accd,
            0x303340,
            [
                0x1b1e28, 0xd0679d, 0x5de4c7, 0xfffac2, 0x89ddff, 0xfcc5e9, 0xadd7ff, 0xffffff,
                0x506477, 0xd0679d, 0x5de4c7, 0xfffac2, 0xadd7ff, 0xfae4fc, 0x89ddff, 0xffffff,
            ],
        ),
        scheme(
            "tomorrow-night",
            0xc5c8c6,
            0x1d1f21,
            0xaeafad,
            0x373b41,
            [
                0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6,
                0x969896, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xffffff,
            ],
        ),
        scheme(
            "snazzy",
            0xebece6,
            0x282a36,
            0x97979b,
            0x3a3d4d,
            [
                0x282a36, 0xff5c57, 0x5af78e, 0xf3f99d, 0x57c7ff, 0xff6ac1, 0x9aedfe, 0xf1f1f0,
                0x686868, 0xff5c57, 0x5af78e, 0xf3f99d, 0x57c7ff, 0xff6ac1, 0x9aedfe, 0xeff0eb,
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
            let ratio = term_api::contrast_ratio(s.foreground, s.background);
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
