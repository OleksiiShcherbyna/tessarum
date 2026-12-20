//! Application shortcuts. They are checked before keys go to the program, so a shortcut never
//! reaches the shell. Bindings follow platform habits: Cmd on macOS, Ctrl+Shift elsewhere.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use crate::workspace::Direction;

/// Something the user can ask the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Open a tab.
    NewTab,
    /// Close the focused pane (and its tab when it was the last one).
    ClosePane,
    /// Split the focused pane side by side.
    SplitColumns,
    /// Split the focused pane top and bottom.
    SplitRows,
    /// Next tab.
    NextTab,
    /// Previous tab.
    PrevTab,
    /// Go to tab number `n` (0-based); 8 means the last one.
    SelectTab(usize),
    /// Move the tab one place left.
    MoveTabLeft,
    /// Move the tab one place right.
    MoveTabRight,
    /// Focus the neighbouring pane.
    FocusPane(Direction),
    /// Cycle focus through panes.
    NextPane,
    /// Open search.
    Find,
    /// Copy the selection.
    Copy,
    /// Paste from the clipboard.
    Paste,
    /// Scroll history by a page: positive goes back.
    ScrollPage(i32),
    /// Jump to the oldest line.
    ScrollTop,
    /// Jump to the live screen.
    ScrollBottom,
}

fn letter(key: &Key) -> Option<String> {
    match key {
        Key::Character(c) => Some(c.to_lowercase()),
        _ => None,
    }
}

fn arrow(key: &Key) -> Option<Direction> {
    match key {
        Key::Named(Named::ArrowUp) => Some(Direction::Up),
        Key::Named(Named::ArrowDown) => Some(Direction::Down),
        Key::Named(Named::ArrowLeft) => Some(Direction::Left),
        Key::Named(Named::ArrowRight) => Some(Direction::Right),
        _ => None,
    }
}

fn digit_tab(c: &str) -> Option<Command> {
    let n: usize = c.parse().ok().filter(|n| (1..=9).contains(n))?;
    Some(Command::SelectTab(n - 1))
}

/// The command a key press is bound to, if any. `mac` selects the macOS bindings.
pub fn lookup(key: &Key, m: Modifiers, mac: bool) -> Option<Command> {
    // Scrolling and tab cycling are the same everywhere.
    if m == Modifiers::SHIFT {
        match key {
            Key::Named(Named::PageUp) => return Some(Command::ScrollPage(1)),
            Key::Named(Named::PageDown) => return Some(Command::ScrollPage(-1)),
            Key::Named(Named::Home) => return Some(Command::ScrollTop),
            Key::Named(Named::End) => return Some(Command::ScrollBottom),
            _ => {}
        }
    }
    if matches!(key, Key::Named(Named::Tab)) && m.control() && !m.alt() && !m.logo() {
        return Some(if m.shift() {
            Command::PrevTab
        } else {
            Command::NextTab
        });
    }
    if mac {
        mac_binding(key, m)
    } else {
        other_binding(key, m)
    }
}

fn mac_binding(key: &Key, m: Modifiers) -> Option<Command> {
    if !m.logo() || m.control() {
        return None;
    }
    if m.alt() {
        return (!m.shift())
            .then(|| arrow(key).map(Command::FocusPane))
            .flatten();
    }
    if let Some(d) = arrow(key)
        && m.shift()
    {
        return match d {
            Direction::Left => Some(Command::MoveTabLeft),
            Direction::Right => Some(Command::MoveTabRight),
            _ => None,
        };
    }
    let c = letter(key)?;
    match (c.as_str(), m.shift()) {
        ("t", false) => Some(Command::NewTab),
        ("w", false) => Some(Command::ClosePane),
        ("d", false) => Some(Command::SplitColumns),
        ("d", true) => Some(Command::SplitRows),
        ("c", false) => Some(Command::Copy),
        ("v", false) => Some(Command::Paste),
        ("f", false) => Some(Command::Find),
        ("]" | "}", true) => Some(Command::NextTab),
        ("[" | "{", true) => Some(Command::PrevTab),
        ("]", false) => Some(Command::NextPane),
        (d, false) => digit_tab(d),
        _ => None,
    }
}

fn other_binding(key: &Key, m: Modifiers) -> Option<Command> {
    if m.logo() {
        return None;
    }
    if m == Modifiers::ALT {
        return digit_tab(&letter(key)?);
    }
    if !(m.control() && m.shift()) {
        return None;
    }
    if m.alt() {
        return arrow(key).map(Command::FocusPane);
    }
    match key {
        Key::Named(Named::PageUp) => return Some(Command::MoveTabLeft),
        Key::Named(Named::PageDown) => return Some(Command::MoveTabRight),
        _ => {}
    }
    match letter(key)?.as_str() {
        "t" => Some(Command::NewTab),
        "w" => Some(Command::ClosePane),
        "d" => Some(Command::SplitColumns),
        "e" => Some(Command::SplitRows),
        "c" => Some(Command::Copy),
        "v" => Some(Command::Paste),
        "f" => Some(Command::Find),
        "n" => Some(Command::NextPane),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn mac_bindings() {
        let cmd = Modifiers::LOGO;
        assert_eq!(lookup(&ch("t"), cmd, true), Some(Command::NewTab));
        assert_eq!(lookup(&ch("w"), cmd, true), Some(Command::ClosePane));
        assert_eq!(lookup(&ch("d"), cmd, true), Some(Command::SplitColumns));
        assert_eq!(
            lookup(&ch("D"), cmd | Modifiers::SHIFT, true),
            Some(Command::SplitRows)
        );
        assert_eq!(lookup(&ch("c"), cmd, true), Some(Command::Copy));
        assert_eq!(lookup(&ch("v"), cmd, true), Some(Command::Paste));
        assert_eq!(lookup(&ch("f"), cmd, true), Some(Command::Find));
        assert_eq!(lookup(&ch("3"), cmd, true), Some(Command::SelectTab(2)));
        assert_eq!(
            lookup(&ch("}"), cmd | Modifiers::SHIFT, true),
            Some(Command::NextTab)
        );
        assert_eq!(
            lookup(&Key::Named(Named::ArrowLeft), cmd | Modifiers::ALT, true),
            Some(Command::FocusPane(Direction::Left))
        );
        assert_eq!(
            lookup(&Key::Named(Named::ArrowRight), cmd | Modifiers::SHIFT, true),
            Some(Command::MoveTabRight)
        );
    }

    #[test]
    fn other_platform_bindings() {
        let cs = Modifiers::CTRL | Modifiers::SHIFT;
        assert_eq!(lookup(&ch("T"), cs, false), Some(Command::NewTab));
        assert_eq!(lookup(&ch("W"), cs, false), Some(Command::ClosePane));
        assert_eq!(lookup(&ch("D"), cs, false), Some(Command::SplitColumns));
        assert_eq!(lookup(&ch("E"), cs, false), Some(Command::SplitRows));
        assert_eq!(lookup(&ch("C"), cs, false), Some(Command::Copy));
        assert_eq!(lookup(&ch("V"), cs, false), Some(Command::Paste));
        assert_eq!(
            lookup(&ch("2"), Modifiers::ALT, false),
            Some(Command::SelectTab(1))
        );
        assert_eq!(
            lookup(&Key::Named(Named::ArrowUp), cs | Modifiers::ALT, false),
            Some(Command::FocusPane(Direction::Up))
        );
        assert_eq!(
            lookup(&Key::Named(Named::PageUp), cs, false),
            Some(Command::MoveTabLeft)
        );
    }

    #[test]
    fn shared_bindings() {
        let tab = Key::Named(Named::Tab);
        assert_eq!(lookup(&tab, Modifiers::CTRL, true), Some(Command::NextTab));
        assert_eq!(
            lookup(&tab, Modifiers::CTRL | Modifiers::SHIFT, false),
            Some(Command::PrevTab)
        );
        assert_eq!(
            lookup(&Key::Named(Named::PageUp), Modifiers::SHIFT, false),
            Some(Command::ScrollPage(1))
        );
        assert_eq!(
            lookup(&Key::Named(Named::End), Modifiers::SHIFT, true),
            Some(Command::ScrollBottom)
        );
    }

    #[test]
    fn plain_keys_and_program_shortcuts_pass_through() {
        for mac in [true, false] {
            assert_eq!(lookup(&ch("t"), Modifiers::empty(), mac), None);
            assert_eq!(
                lookup(&ch("c"), Modifiers::CTRL, mac),
                None,
                "Ctrl+C is for the program"
            );
            assert_eq!(
                lookup(&ch("d"), Modifiers::CTRL, mac),
                None,
                "Ctrl+D is EOF"
            );
            assert_eq!(lookup(&ch("w"), Modifiers::ALT, mac), None);
            assert_eq!(
                lookup(&Key::Named(Named::PageUp), Modifiers::empty(), mac),
                None
            );
        }
        assert_eq!(
            lookup(&ch("t"), Modifiers::CTRL | Modifiers::SHIFT, true),
            None
        );
        assert_eq!(lookup(&ch("t"), Modifiers::LOGO, false), None);
    }
}
