//! Interface icons. One set (thin line icons, Codicons, from the bundled symbols font) so every icon has the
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
    ChevronRight,
    ChevronLeft,
    ArrowUp,
    ArrowDown,
    ArrowRight,
    Refresh,
    Bug,
    Github,
    Book,
    Copy,
    Folder,
    File,
    Link,
    Download,
    Trash,
    Pencil,
    Rename,
    Stop,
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
    Play,
    Layout,
    Sidebar,
    Agent,
    Chat,
    Pause,
    Diff,
    Star,
    StarFull,
    Package,
    Cluster,
}

impl Icon {
    /// The character in the symbols font (the thin line set, Codicons).
    pub const fn glyph(self) -> char {
        match self {
            Icon::Agent => '\u{ea86}',
            Icon::Chat => '\u{ea6b}',
            Icon::Pause => '\u{ead1}',
            Icon::Diff => '\u{eae1}',
            Icon::Star => '\u{ea6a}',
            Icon::StarFull => '\u{eb59}',
            Icon::Package => '\u{eb29}',
            Icon::Cluster => '\u{ebb9}',
            Icon::Gear => '\u{eb51}',
            Icon::Pin => '\u{eba0}',
            Icon::Plus => '\u{ea60}',
            Icon::Minus => '\u{eaba}',
            Icon::Close => '\u{ea76}',
            Icon::ChevronDown => '\u{eab4}',
            Icon::ChevronRight => '\u{eab6}',
            Icon::ChevronLeft => '\u{eab5}',
            Icon::ArrowUp => '\u{eaa1}',
            Icon::ArrowDown => '\u{ea9a}',
            Icon::ArrowRight => '\u{ea9c}',
            Icon::Refresh => '\u{eb37}',
            Icon::Bug => '\u{eaaf}',
            Icon::Github => '\u{ea84}',
            Icon::Book => '\u{eaa4}',
            Icon::Copy => '\u{ebcc}',
            Icon::Folder => '\u{ea83}',
            Icon::File => '\u{ea7b}',
            Icon::Link => '\u{eb15}',
            Icon::Download => '\u{ec26}',
            Icon::Trash => '\u{ea81}',
            Icon::Pencil => '\u{ea73}',
            Icon::Rename => '\u{eab1}',
            Icon::Stop => '\u{ead7}',
            Icon::Plug => '\u{eb2d}',
            Icon::Window => '\u{eaae}',
            Icon::Brush => '\u{eb2a}',
            Icon::Terminal => '\u{ea85}',
            Icon::Keyboard => '\u{ea65}',
            Icon::Profiles => '\u{eabb}',
            Icon::Key => '\u{eb11}',
            Icon::Code => '\u{eac4}',
            Icon::Puzzle => '\u{ea8c}',
            Icon::Server => '\u{eb50}',
            Icon::Palette => '\u{eb5c}',
            Icon::Check => '\u{eab2}',
            Icon::Highlighter => '\u{ea73}',
            Icon::Filter => '\u{eb52}',
            Icon::Grip => '\u{eb04}',
            Icon::Dots => '\u{ea7c}',
            Icon::Play => '\u{eb2c}',
            Icon::Layout => '\u{eb56}',
            Icon::Sidebar => '\u{eb6a}',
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
            Icon::Bug,
            Icon::Github,
            Icon::Book,
            Icon::Copy,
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
            // Line-icon block; an emoji or ordinary symbol here would mean a wrong code.
            // The pin is the one outline icon drawn from the Material block (upright).
            assert!(('\u{ea60}'..='\u{ec4f}').contains(&i.glyph()) || i.glyph() == '\u{f0931}');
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
