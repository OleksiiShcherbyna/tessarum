//! Interface icons. One set (Font Awesome, from the bundled symbols font) so every icon has the
//! same style; no emoji anywhere in the interface.

use iced::Font;
use iced::widget::{Text, text};

const FONT: Font = Font::with_name("Symbols Nerd Font Mono");

/// The icons the interface uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Gear,
    Pin,
    Plus,
    Minus,
    Close,
    ChevronDown,
    ArrowUp,
    ArrowDown,
    Refresh,
    Folder,
    File,
    Link,
    Download,
    Trash,
    Plug,
    Window,
    Brush,
    Terminal,
    Keyboard,
    Profiles,
    Key,
    Code,
    Puzzle,
    Server,
    Palette,
    Check,
    Highlighter,
    Filter,
    Grip,
    Dots,
    Bulb,
    Layout,
    Sidebar,
    Agent,
}

impl Icon {
    /// The character in the symbols font.
    pub const fn glyph(self) -> char {
        match self {
            Icon::Agent => '\u{f0e7}',
            Icon::Gear => '\u{f013}',
            Icon::Pin => '\u{f08d}',
            Icon::Plus => '\u{f067}',
            Icon::Minus => '\u{f068}',
            Icon::Close => '\u{f00d}',
            Icon::ChevronDown => '\u{f078}',
            Icon::ArrowUp => '\u{f062}',
            Icon::ArrowDown => '\u{f063}',
            Icon::Refresh => '\u{f021}',
            Icon::Folder => '\u{f07b}',
            Icon::File => '\u{f016}',
            Icon::Link => '\u{f0c1}',
            Icon::Download => '\u{f019}',
            Icon::Trash => '\u{f1f8}',
            Icon::Plug => '\u{f1e6}',
            Icon::Window => '\u{f2d0}',
            Icon::Brush => '\u{f1fc}',
            Icon::Terminal => '\u{f120}',
            Icon::Keyboard => '\u{f11c}',
            Icon::Profiles => '\u{f0c5}',
            Icon::Key => '\u{f084}',
            Icon::Code => '\u{f121}',
            Icon::Puzzle => '\u{f12e}',
            Icon::Server => '\u{f233}',
            Icon::Palette => '\u{f043}',
            Icon::Check => '\u{f00c}',
            Icon::Highlighter => '\u{f040}',
            Icon::Filter => '\u{f0b0}',
            Icon::Grip => '\u{f142}',
            Icon::Dots => '\u{f141}',
            Icon::Bulb => '\u{f0eb}',
            Icon::Layout => '\u{f009}',
            Icon::Sidebar => '\u{f0c9}',
        }
    }
}

/// An icon as text of the given size.
pub fn icon<'a>(i: Icon, size: f32) -> Text<'a> {
    text(i.glyph().to_string()).font(FONT).size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_distinct_private_use_characters() {
        let all = [
            Icon::Gear,
            Icon::Pin,
            Icon::Plus,
            Icon::Minus,
            Icon::Close,
            Icon::ChevronDown,
            Icon::ArrowUp,
            Icon::ArrowDown,
            Icon::Refresh,
            Icon::Folder,
            Icon::File,
            Icon::Link,
            Icon::Download,
            Icon::Trash,
            Icon::Plug,
            Icon::Window,
            Icon::Brush,
            Icon::Terminal,
            Icon::Keyboard,
            Icon::Profiles,
            Icon::Key,
            Icon::Code,
            Icon::Puzzle,
            Icon::Server,
        ];
        let mut seen = std::collections::HashSet::new();
        for i in all {
            assert!(seen.insert(i.glyph()));
            // Font Awesome block; an emoji or ordinary symbol here would mean a wrong code.
            assert!(('\u{f000}'..='\u{f2ff}').contains(&i.glyph()));
        }
    }

    #[test]
    fn the_interface_source_has_no_emoji() {
        for file in [include_str!("app.rs"), include_str!("settings_ui.rs")] {
            let bad: Vec<char> = file
                .chars()
                .filter(
                    |c| matches!(*c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF),
                )
                .collect();
            assert!(bad.is_empty(), "emoji or symbol characters: {bad:?}");
        }
    }
}
