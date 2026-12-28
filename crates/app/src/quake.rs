//! A shortcut that works from any program: it brings the window forward, or hides it again.

use std::str::FromStr;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

/// The registered shortcut, if any.
#[derive(Default)]
pub struct Quake {
    manager: Option<GlobalHotKeyManager>,
    /// The text of the shortcut that is registered, and its id.
    registered: Option<(String, u32)>,
    /// The window is shown (it is hidden after the shortcut was pressed while it was shown).
    pub shown: bool,
}

/// Reads a shortcut such as `ctrl+Backquote` or `cmd+shift+KeyT`.
pub fn parse(text: &str) -> Result<HotKey, String> {
    HotKey::from_str(text.trim()).map_err(|e| e.to_string())
}

impl Quake {
    /// A quake that has registered nothing yet.
    pub fn new() -> Self {
        Self {
            shown: true,
            ..Self::default()
        }
    }

    /// Makes the registered shortcut match `wanted` (nothing, or a shortcut). Needs to run on the
    /// thread of the window's event loop the first time.
    pub fn ensure(&mut self, wanted: Option<&str>) -> Result<(), String> {
        let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
        if self.registered.as_ref().map(|(t, _)| t.as_str()) == wanted {
            return Ok(());
        }
        if let (Some(m), Some((text, _))) = (&self.manager, &self.registered)
            && let Ok(old) = parse(text)
        {
            let _ = m.unregister(old);
        }
        self.registered = None;
        let Some(text) = wanted else {
            return Ok(());
        };
        let key = parse(text)?;
        if self.manager.is_none() {
            self.manager = Some(GlobalHotKeyManager::new().map_err(|e| e.to_string())?);
        }
        if let Some(m) = &self.manager {
            m.register(key).map_err(|e| e.to_string())?;
        }
        self.registered = Some((text.to_string(), key.id()));
        Ok(())
    }

    /// Whether `id` is the shortcut registered now.
    pub fn is(&self, id: u32) -> bool {
        self.registered.as_ref().is_some_and(|(_, r)| *r == id)
    }
}

/// Waits up to `most` for a press of a registered shortcut and gives its id.
pub fn wait(most: std::time::Duration) -> Option<u32> {
    GlobalHotKeyEvent::receiver()
        .recv_timeout(most)
        .ok()
        .filter(|e| e.state() == HotKeyState::Pressed)
        .map(|e| e.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_read_and_nonsense_is_refused() {
        assert!(parse("ctrl+Backquote").is_ok());
        assert!(parse("cmd+shift+KeyT").is_ok());
        assert!(parse("F12").is_ok());
        assert!(parse("").is_err());
        assert!(parse("ctrl+nonsense").is_err());
    }

    #[test]
    fn nothing_is_registered_without_a_shortcut() {
        let mut q = Quake::new();
        assert!(q.ensure(None).is_ok());
        assert!(q.ensure(Some("  ")).is_ok());
        assert!(!q.is(0));
        assert!(q.ensure(Some("ctrl+nonsense")).is_err());
    }
}
