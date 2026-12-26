//! Application shortcuts. They are checked before keys go to the program, so a shortcut never
//! reaches the shell. Bindings follow platform habits: Cmd on macOS, Ctrl+Shift elsewhere.

use std::collections::{BTreeMap, HashSet};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

use crate::workspace::Direction;

/// Something the user can ask the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    /// The list of agents and what each is doing.
    Agents,
    /// Compare the servers of the tab in front.
    CompareServers,
    /// Run one command on every server of the tab in front.
    RunOnServers,
    /// Write the commands of this terminal that worked into a new runbook.
    MakeRunbook,
    /// Find a command that was run before and put it on the line.
    History,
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
    /// Move the divider of the focused pane that way.
    ResizePane(Direction),
    /// Open the server list and walk it with the keyboard.
    Servers,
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
    /// Bigger text.
    ZoomIn,
    /// Smaller text.
    ZoomOut,
    /// Back to the configured text size.
    ZoomReset,
    /// Rename the current tab.
    RenameTab,
    /// Open the tab that was closed last.
    ReopenTab,
    NewWindow,
    /// Open the command palette.
    Palette,
    /// Open the settings page.
    Settings,
    /// The AI chat on the right.
    Chat,
    /// Runbooks on the right.
    Runbooks,
    /// The recordings of sessions.
    Recordings,
    /// What changed in the folder, on the right.
    Changes,
    /// Clear the screen (the shell redraws its prompt).
    Clear,
    /// Full screen on or off.
    Fullscreen,
    /// Show only the focused pane of the tab, or bring the others back.
    MaximizePane,
    /// Type into every pane of the tab at once, or stop doing so.
    Broadcast,
    /// Write the whole scrollback and screen to a text file.
    ExportOutput,
    /// Jump to the previous command prompt (needs shell integration).
    PrevPrompt,
    /// Jump to the next command prompt (needs shell integration).
    NextPrompt,
    /// Copy the output of the last command (needs shell integration).
    CopyOutput,
    /// Show how to switch shell integration on.
    ShellSetup,
    /// Start or stop recording the session to a file.
    Record,
    /// Copy the settings to the sync folder.
    SyncSend,
    /// Bring the settings from the sync folder.
    SyncGet,
    /// The window of containers and pods.
    Browse,
    /// Say what the last error on the screen means.
    Explain,
    /// The report about this copy, with nothing private in it.
    Report,
    /// Look again for running containers and pods.
    Containers,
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
    if !m.logo() {
        return None;
    }
    if m.control() {
        return (!m.alt() && !m.shift())
            .then(|| arrow(key).map(Command::ResizePane))
            .flatten();
    }
    if m.alt() {
        return (!m.shift())
            .then(|| arrow(key).map(Command::FocusPane))
            .flatten();
    }
    if !m.shift() {
        match arrow(key) {
            Some(Direction::Up) => return Some(Command::PrevPrompt),
            Some(Direction::Down) => return Some(Command::NextPrompt),
            _ => {}
        }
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
        ("n", false) => Some(Command::NewWindow),
        ("w", false) => Some(Command::ClosePane),
        ("d", false) => Some(Command::SplitColumns),
        ("d", true) => Some(Command::SplitRows),
        ("c", false) => Some(Command::Copy),
        ("v", false) => Some(Command::Paste),
        ("f", false) => Some(Command::Find),
        ("=" | "+", _) => Some(Command::ZoomIn),
        ("-", false) => Some(Command::ZoomOut),
        ("0", false) => Some(Command::ZoomReset),
        ("k", false) => Some(Command::Clear),
        ("r", false) => Some(Command::RenameTab),
        ("r", true) => Some(Command::History),
        ("t", true) => Some(Command::ReopenTab),
        ("p", true) => Some(Command::Palette),
        ("e", true) => Some(Command::Servers),
        ("m", true) => Some(Command::MaximizePane),
        ("i", true) => Some(Command::Broadcast),
        (",", false) => Some(Command::Settings),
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
    if m == Modifiers::ALT | Modifiers::SHIFT {
        return arrow(key).map(Command::ResizePane);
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
        Key::Named(Named::ArrowUp) => return Some(Command::PrevPrompt),
        Key::Named(Named::ArrowDown) => return Some(Command::NextPrompt),
        _ => {}
    }
    match letter(key)?.as_str() {
        "t" => Some(Command::NewTab),
        "o" => Some(Command::NewWindow),
        "w" => Some(Command::ClosePane),
        "d" => Some(Command::SplitColumns),
        "e" => Some(Command::SplitRows),
        "c" => Some(Command::Copy),
        "v" => Some(Command::Paste),
        "f" => Some(Command::Find),
        "n" => Some(Command::NextPane),
        "=" | "+" => Some(Command::ZoomIn),
        "-" | "_" => Some(Command::ZoomOut),
        "0" | ")" => Some(Command::ZoomReset),
        "k" => Some(Command::Clear),
        "r" => Some(Command::RenameTab),
        "h" => Some(Command::History),
        "z" => Some(Command::ReopenTab),
        "p" => Some(Command::Palette),
        "s" => Some(Command::Servers),
        "m" => Some(Command::MaximizePane),
        "i" => Some(Command::Broadcast),
        "," | "<" => Some(Command::Settings),
        _ => None,
    }
}

impl Command {
    /// What the command palette shows.
    pub fn title(self) -> &'static str {
        match self {
            Command::NewTab => "New tab",
            Command::ClosePane => "Close pane",
            Command::SplitColumns => "Split pane side by side",
            Command::SplitRows => "Split pane top and bottom",
            Command::NextTab => "Next tab",
            Command::PrevTab => "Previous tab",
            Command::SelectTab(_) => "Go to tab",
            Command::MoveTabLeft => "Move tab left",
            Command::MoveTabRight => "Move tab right",
            Command::FocusPane(Direction::Up) => "Focus pane above",
            Command::FocusPane(Direction::Down) => "Focus pane below",
            Command::FocusPane(Direction::Left) => "Focus pane to the left",
            Command::FocusPane(Direction::Right) => "Focus pane to the right",
            Command::NextPane => "Next pane",
            Command::ResizePane(Direction::Up) => "Move the pane divider up",
            Command::ResizePane(Direction::Down) => "Move the pane divider down",
            Command::ResizePane(Direction::Left) => "Move the pane divider left",
            Command::ResizePane(Direction::Right) => "Move the pane divider right",
            Command::Servers => "Server list",
            Command::Find => "Find in scrollback",
            Command::Copy => "Copy",
            Command::Paste => "Paste",
            Command::ScrollPage(n) if n > 0 => "Scroll page up",
            Command::ScrollPage(_) => "Scroll page down",
            Command::ScrollTop => "Scroll to top",
            Command::ScrollBottom => "Scroll to bottom",
            Command::ZoomIn => "Zoom in",
            Command::ZoomOut => "Zoom out",
            Command::ZoomReset => "Reset zoom",
            Command::Clear => "Clear screen",
            Command::RenameTab => "Rename tab",
            Command::ReopenTab => "Reopen closed tab",
            Command::Palette => "Command palette",
            Command::History => "Search command history",
            Command::Agents => "Agents: what each is doing",
            Command::CompareServers => "Compare the servers of this tab",
            Command::RunOnServers => "Run a command on the servers of this tab",
            Command::MakeRunbook => "Make a runbook from this session",
            Command::Settings => "Open settings",
            Command::Chat => "AI chat",
            Command::Runbooks => "Runbooks",
            Command::Recordings => "Recordings",
            Command::Changes => "Changes",
            Command::Fullscreen => "Toggle full screen",
            Command::MaximizePane => "Maximize pane",
            Command::Broadcast => "Type into all panes",
            Command::ExportOutput => "Save output to a file",
            Command::PrevPrompt => "Previous command",
            Command::NextPrompt => "Next command",
            Command::CopyOutput => "Copy output of the last command",
            Command::ShellSetup => "Set up command blocks",
            Command::Record => "Start or stop recording",
            Command::SyncSend => "Sync: send settings to the folder",
            Command::SyncGet => "Sync: get settings from the folder",
            Command::Containers => "Find containers and pods",
            Command::Browse => "Containers and pods: Docker, Kubernetes",
            Command::Explain => "Explain the last error",
            Command::Report => "Diagnostics report",
            Command::NewWindow => "New window",
        }
    }

    /// Every command with its stable id, as used in the `[keys]` table of the config.
    pub fn all() -> Vec<(&'static str, Command)> {
        let mut v = vec![
            ("tab.new", Command::NewTab),
            ("pane.close", Command::ClosePane),
            ("split.columns", Command::SplitColumns),
            ("split.rows", Command::SplitRows),
            ("tab.next", Command::NextTab),
            ("tab.prev", Command::PrevTab),
            ("tab.move_left", Command::MoveTabLeft),
            ("tab.move_right", Command::MoveTabRight),
            ("pane.focus_up", Command::FocusPane(Direction::Up)),
            ("pane.focus_down", Command::FocusPane(Direction::Down)),
            ("pane.focus_left", Command::FocusPane(Direction::Left)),
            ("pane.focus_right", Command::FocusPane(Direction::Right)),
            ("pane.next", Command::NextPane),
            ("pane.resize_up", Command::ResizePane(Direction::Up)),
            ("pane.resize_down", Command::ResizePane(Direction::Down)),
            ("pane.resize_left", Command::ResizePane(Direction::Left)),
            ("pane.resize_right", Command::ResizePane(Direction::Right)),
            ("servers", Command::Servers),
            ("find", Command::Find),
            ("copy", Command::Copy),
            ("paste", Command::Paste),
            ("scroll.page_up", Command::ScrollPage(1)),
            ("scroll.page_down", Command::ScrollPage(-1)),
            ("scroll.top", Command::ScrollTop),
            ("scroll.bottom", Command::ScrollBottom),
            ("zoom.in", Command::ZoomIn),
            ("zoom.out", Command::ZoomOut),
            ("zoom.reset", Command::ZoomReset),
            ("clear", Command::Clear),
            ("settings", Command::Settings),
            ("chat", Command::Chat),
            ("runbooks", Command::Runbooks),
            ("recordings", Command::Recordings),
            ("changes", Command::Changes),
            ("palette", Command::Palette),
            ("history", Command::History),
            ("agents", Command::Agents),
            ("servers.compare", Command::CompareServers),
            ("servers.run", Command::RunOnServers),
            ("runbook.make", Command::MakeRunbook),
            ("tab.rename", Command::RenameTab),
            ("tab.reopen", Command::ReopenTab),
            ("fullscreen", Command::Fullscreen),
            ("pane.maximize", Command::MaximizePane),
            ("broadcast", Command::Broadcast),
            ("export", Command::ExportOutput),
            ("prompt.prev", Command::PrevPrompt),
            ("prompt.next", Command::NextPrompt),
            ("output.copy", Command::CopyOutput),
            ("shell.setup", Command::ShellSetup),
            ("record", Command::Record),
            ("sync.send", Command::SyncSend),
            ("sync.get", Command::SyncGet),
            ("containers.browse", Command::Browse),
            ("diagnose", Command::Explain),
            ("report", Command::Report),
            ("containers", Command::Containers),
            ("window.new", Command::NewWindow),
        ];
        const SELECT: [&str; 9] = [
            "tab.select_1",
            "tab.select_2",
            "tab.select_3",
            "tab.select_4",
            "tab.select_5",
            "tab.select_6",
            "tab.select_7",
            "tab.select_8",
            "tab.select_9",
        ];
        v.extend(
            SELECT
                .iter()
                .enumerate()
                .map(|(i, id)| (*id, Command::SelectTab(i))),
        );
        v
    }

    /// The command with this id.
    pub fn from_id(id: &str) -> Option<Command> {
        Self::all()
            .into_iter()
            .find(|(i, _)| *i == id)
            .map(|(_, c)| c)
    }

    /// This command's id.
    pub fn id(self) -> &'static str {
        Self::all()
            .into_iter()
            .find(|(_, c)| *c == self)
            .map_or("", |(i, _)| i)
    }
}

/// A key and the modifiers held with it, parsed from text such as `ctrl+shift+d`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    key: ChordKey,
    mods: Modifiers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ChordKey {
    Char(String),
    Named(Named),
}

impl Chord {
    /// Parses `ctrl+shift+d`, `cmd+t`, `alt+1`, `ctrl+tab`, `shift+pageup`, `f5`. Case does not
    /// matter. Modifier names: ctrl, shift, alt (option), cmd (command, super, meta, win).
    pub fn parse(text: &str) -> Result<Chord, String> {
        let mut mods = Modifiers::empty();
        let mut key = None;
        for part in text.split('+').map(|p| p.trim().to_lowercase()) {
            match part.as_str() {
                "" => return Err(format!("`{text}` has an empty part")),
                "ctrl" | "control" => mods |= Modifiers::CTRL,
                "shift" => mods |= Modifiers::SHIFT,
                "alt" | "option" | "opt" => mods |= Modifiers::ALT,
                "cmd" | "command" | "super" | "meta" | "win" => mods |= Modifiers::LOGO,
                other => {
                    if key.replace(parse_key(other)?).is_some() {
                        return Err(format!("`{text}` names more than one key"));
                    }
                }
            }
        }
        let key = key.ok_or_else(|| format!("`{text}` has no key, only modifiers"))?;
        Ok(Chord { key, mods })
    }

    fn matches(&self, key: &Key, m: Modifiers) -> bool {
        if self.mods != m {
            return false;
        }
        match (&self.key, key) {
            (ChordKey::Char(c), Key::Character(k)) => k.to_lowercase() == *c,
            (ChordKey::Named(n), Key::Named(k)) => n == k,
            _ => false,
        }
    }
}

fn parse_key(name: &str) -> Result<ChordKey, String> {
    let named = match name {
        "enter" | "return" => Named::Enter,
        "tab" => Named::Tab,
        "escape" | "esc" => Named::Escape,
        "space" => Named::Space,
        // `+` cannot stand for itself in `ctrl+shift++`, so the key is written out.
        "plus" => return Ok(ChordKey::Char("+".to_string())),
        "backspace" => Named::Backspace,
        "delete" | "del" => Named::Delete,
        "insert" => Named::Insert,
        "home" => Named::Home,
        "end" => Named::End,
        "pageup" => Named::PageUp,
        "pagedown" => Named::PageDown,
        "up" => Named::ArrowUp,
        "down" => Named::ArrowDown,
        "left" => Named::ArrowLeft,
        "right" => Named::ArrowRight,
        "f1" => Named::F1,
        "f2" => Named::F2,
        "f3" => Named::F3,
        "f4" => Named::F4,
        "f5" => Named::F5,
        "f6" => Named::F6,
        "f7" => Named::F7,
        "f8" => Named::F8,
        "f9" => Named::F9,
        "f10" => Named::F10,
        "f11" => Named::F11,
        "f12" => Named::F12,
        _ => {
            return if name.chars().count() == 1 {
                Ok(ChordKey::Char(name.to_string()))
            } else {
                Err(format!("unknown key `{name}`"))
            };
        }
    };
    Ok(ChordKey::Named(named))
}

/// The text form (`ctrl+shift+d`) of a key press, as the `[keys]` table of the config spells it.
/// `None` for a press of modifiers alone.
pub fn chord_spec(key: &Key, m: Modifiers) -> Option<String> {
    let name = match key {
        Key::Character(c) => c.to_lowercase(),
        Key::Named(n) => match n {
            Named::Enter => "enter",
            Named::Tab => "tab",
            Named::Escape => "escape",
            Named::Space => "space",
            Named::Backspace => "backspace",
            Named::Delete => "delete",
            Named::Insert => "insert",
            Named::Home => "home",
            Named::End => "end",
            Named::PageUp => "pageup",
            Named::PageDown => "pagedown",
            Named::ArrowUp => "up",
            Named::ArrowDown => "down",
            Named::ArrowLeft => "left",
            Named::ArrowRight => "right",
            Named::F1 => "f1",
            Named::F2 => "f2",
            Named::F3 => "f3",
            Named::F4 => "f4",
            Named::F5 => "f5",
            Named::F6 => "f6",
            Named::F7 => "f7",
            Named::F8 => "f8",
            Named::F9 => "f9",
            Named::F10 => "f10",
            Named::F11 => "f11",
            Named::F12 => "f12",
            _ => return None,
        }
        .to_string(),
        _ => return None,
    };
    if name.is_empty() || name.trim().is_empty() && name != " " {
        return None;
    }
    let name = match name.as_str() {
        " " => "space".to_string(),
        "+" => "plus".to_string(),
        _ => name,
    };
    let mut parts = Vec::new();
    if m.control() {
        parts.push("ctrl");
    }
    if m.shift() {
        parts.push("shift");
    }
    if m.alt() {
        parts.push("alt");
    }
    if m.logo() {
        parts.push("cmd");
    }
    parts.push(&name);
    Some(parts.join("+"))
}

/// A shortcut as people read it: `Ctrl+Shift+D`, or `⌘⇧D` on a Mac.
pub fn pretty_spec(spec: &str, mac: bool) -> String {
    let mut out = Vec::new();
    for part in spec.split('+') {
        let p = part.trim().to_lowercase();
        let shown = match (p.as_str(), mac) {
            ("ctrl" | "control", true) => "⌃".to_string(),
            ("shift", true) => "⇧".to_string(),
            ("alt" | "option" | "opt", true) => "⌥".to_string(),
            ("cmd" | "command" | "super" | "meta" | "win", true) => "⌘".to_string(),
            ("ctrl" | "control", false) => "Ctrl".to_string(),
            ("alt" | "option" | "opt", false) => "Alt".to_string(),
            ("cmd" | "command" | "super" | "meta" | "win", false) => "Win".to_string(),
            ("shift", false) => "Shift".to_string(),
            ("pageup", _) => "PageUp".to_string(),
            ("pagedown", _) => "PageDown".to_string(),
            ("up", _) => "↑".to_string(),
            ("down", _) => "↓".to_string(),
            ("left", _) => "←".to_string(),
            ("right", _) => "→".to_string(),
            (other, _) => {
                let mut c = other.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().chain(c).collect(),
                    None => String::new(),
                }
            }
        };
        out.push(shown);
    }
    if mac { out.concat() } else { out.join("+") }
}

/// The built-in shortcut of every command, found by asking [`lookup`] about the usual keys.
pub fn default_specs(mac: bool) -> std::collections::HashMap<Command, String> {
    let mut found: std::collections::HashMap<Command, String> = std::collections::HashMap::new();
    let mut keys: Vec<Key> = ('a'..='z')
        .chain('0'..='9')
        .chain("[]{}-=+,./;'`\\<>".chars())
        .flat_map(|c| {
            let s = c.to_string();
            [
                Key::Character(s.clone().into()),
                Key::Character(s.to_uppercase().into()),
            ]
        })
        .collect();
    keys.extend(
        [
            Named::Enter,
            Named::Tab,
            Named::Escape,
            Named::Space,
            Named::Backspace,
            Named::Delete,
            Named::Insert,
            Named::Home,
            Named::End,
            Named::PageUp,
            Named::PageDown,
            Named::ArrowUp,
            Named::ArrowDown,
            Named::ArrowLeft,
            Named::ArrowRight,
            Named::F1,
            Named::F2,
            Named::F3,
            Named::F4,
            Named::F5,
            Named::F6,
            Named::F7,
            Named::F8,
            Named::F9,
            Named::F10,
            Named::F11,
            Named::F12,
        ]
        .map(Key::Named),
    );
    for key in &keys {
        for bits in 0..16u8 {
            let mut m = Modifiers::empty();
            if bits & 1 != 0 {
                m |= Modifiers::CTRL;
            }
            if bits & 2 != 0 {
                m |= Modifiers::SHIFT;
            }
            if bits & 4 != 0 {
                m |= Modifiers::ALT;
            }
            if bits & 8 != 0 {
                m |= Modifiers::LOGO;
            }
            if let Some(cmd) = lookup(key, m, mac)
                && let Some(spec) = chord_spec(key, m)
            {
                found.entry(cmd).or_insert(spec);
            }
        }
    }
    found
}

/// The default shortcuts plus the user's changes.
#[derive(Debug, Clone, Default)]
pub struct Bindings {
    custom: Vec<(Chord, Command)>,
    rebound: HashSet<Command>,
}

impl Bindings {
    /// Builds bindings from the config's `[keys]` table (command id to chord; an empty string or
    /// `none` removes the default shortcut). Bad entries are skipped and described in the list.
    pub fn from_config(keys: &BTreeMap<String, String>) -> (Bindings, Vec<String>) {
        let mut b = Bindings::default();
        let mut problems = Vec::new();
        for (id, text) in keys {
            let Some(cmd) = Command::from_id(id) else {
                problems.push(format!("keys.{id}: no such command"));
                continue;
            };
            let spec = text.trim();
            if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
                b.rebound.insert(cmd);
                continue;
            }
            match Chord::parse(spec) {
                Ok(chord) => {
                    b.rebound.insert(cmd);
                    b.custom.push((chord, cmd));
                }
                Err(e) => problems.push(format!("keys.{id}: {e}")),
            }
        }
        (b, problems)
    }

    /// The command for a key press: the user's chords first, then the defaults for commands the
    /// user has not rebound.
    pub fn lookup(&self, key: &Key, m: Modifiers, mac: bool) -> Option<Command> {
        if let Some((_, cmd)) = self.custom.iter().find(|(c, _)| c.matches(key, m)) {
            return Some(*cmd);
        }
        lookup(key, m, mac).filter(|cmd| !self.rebound.contains(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn defaults_are_found_and_specs_round_trip() {
        let d = default_specs(true);
        assert_eq!(d.get(&Command::NewTab).map(String::as_str), Some("cmd+t"));
        assert_eq!(pretty_spec("cmd+shift+d", true), "⌘⇧D");
        assert_eq!(pretty_spec("ctrl+shift+d", false), "Ctrl+Shift+D");
        let spec = chord_spec(&ch("D"), Modifiers::CTRL | Modifiers::SHIFT).unwrap_or_default();
        assert_eq!(spec, "ctrl+shift+d");
        assert!(Chord::parse(&spec).is_ok());
        // The plus key is spelled out so the text still splits on `+`.
        let plus = chord_spec(&ch("+"), Modifiers::CTRL).unwrap_or_default();
        assert_eq!(plus, "ctrl+plus");
        assert!(Chord::parse(&plus).is_ok());
        assert_eq!(
            chord_spec(&Key::Named(Named::Shift), Modifiers::SHIFT),
            None
        );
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

    #[test]
    fn command_ids_are_unique_and_round_trip() {
        let all = Command::all();
        let mut ids: Vec<_> = all.iter().map(|(i, _)| *i).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        for (id, cmd) in all {
            assert_eq!(Command::from_id(id), Some(cmd));
            assert_eq!(cmd.id(), id);
        }
        assert_eq!(Command::from_id("nope"), None);
    }

    #[test]
    fn chords_parse_in_any_case_and_reject_nonsense() {
        let c = Chord::parse("Ctrl+Shift+D").expect("chord");
        assert!(c.matches(&ch("D"), Modifiers::CTRL | Modifiers::SHIFT));
        assert!(!c.matches(&ch("d"), Modifiers::CTRL));
        let t = Chord::parse("alt+tab").expect("chord");
        assert!(t.matches(&Key::Named(Named::Tab), Modifiers::ALT));
        assert!(Chord::parse("cmd+option+left").is_ok());
        assert!(Chord::parse("f5").is_ok());
        for bad in ["", "ctrl+", "ctrl+shift", "a+b", "ctrl+nope", "++"] {
            assert!(Chord::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn user_bindings_replace_defaults_and_can_disable_them() {
        let keys: BTreeMap<String, String> = [
            ("split.columns", "ctrl+alt+v"),
            ("tab.new", "none"),
            ("bogus", "ctrl+x"),
            ("find", "ctrl+oops"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let (b, problems) = Bindings::from_config(&keys);
        assert_eq!(problems.len(), 2, "{problems:?}");
        let cs = Modifiers::CTRL | Modifiers::SHIFT;
        // New chord works, the old default for that command does not.
        assert_eq!(
            b.lookup(&ch("v"), Modifiers::CTRL | Modifiers::ALT, false),
            Some(Command::SplitColumns)
        );
        assert_eq!(b.lookup(&ch("D"), cs, false), None);
        // Disabled and untouched commands.
        assert_eq!(b.lookup(&ch("T"), cs, false), None);
        assert_eq!(b.lookup(&ch("W"), cs, false), Some(Command::ClosePane));
        // A bad entry leaves the default in place.
        assert_eq!(b.lookup(&ch("F"), cs, false), Some(Command::Find));
    }

    #[test]
    fn zoom_and_clear_have_default_shortcuts() {
        assert_eq!(
            lookup(&ch("="), Modifiers::LOGO, true),
            Some(Command::ZoomIn)
        );
        assert_eq!(
            lookup(&ch("-"), Modifiers::LOGO, true),
            Some(Command::ZoomOut)
        );
        assert_eq!(
            lookup(&ch("0"), Modifiers::LOGO, true),
            Some(Command::ZoomReset)
        );
        assert_eq!(
            lookup(&ch("k"), Modifiers::LOGO, true),
            Some(Command::Clear)
        );
        let cs = Modifiers::CTRL | Modifiers::SHIFT;
        assert_eq!(lookup(&ch("K"), cs, false), Some(Command::Clear));
        assert_eq!(lookup(&ch("+"), cs, false), Some(Command::ZoomIn));
    }
}
