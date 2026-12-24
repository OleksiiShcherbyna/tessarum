//! Commands you ran, for grey suggestions while you type. Kept in one private file; commands that
//! look like they hold a secret are never stored.

/// Commands kept.
const MAX: usize = 3000;
/// Shortest typed text that gets a suggestion.
const MIN_TYPED: usize = 2;
/// Words that make a command look like it carries a secret.
const SECRET_WORDS: [&str; 7] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
];

/// The commands, oldest first.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
}

impl History {
    /// Reads the saved text (one command per line).
    pub fn from_text(text: &str) -> Self {
        let mut h = Self::default();
        for line in text.lines() {
            h.add(line);
        }
        h
    }

    /// The text to save.
    pub fn to_text(&self) -> String {
        self.entries.join("\n")
    }

    /// True when `command` may be remembered.
    fn storable(command: &str) -> bool {
        let lower = command.to_ascii_lowercase();
        !command.trim().is_empty()
            && !command.starts_with(' ')
            && command.len() <= 500
            && !command.contains(['\n', '\r', '\u{1b}'])
            // Whatever would be blanked out before it is sent to a model is not written to disk.
            && crate::redact::redact(command) == command
            && !SECRET_WORDS.iter().any(|w| lower.contains(w))
            // `KEY=value cmd` and `--password=...` style secrets.
            && !lower.split_whitespace().any(|w| {
                w.split_once('=')
                    .is_some_and(|(k, v)| !v.is_empty() && (k.ends_with("key") || k.ends_with("pass")))
            })
    }

    /// Remembers a command: the newest copy goes last. Returns false when it was not kept.
    pub fn add(&mut self, command: &str) -> bool {
        if !Self::storable(command) {
            return false;
        }
        let command = command.trim_end();
        if let Some(i) = self.entries.iter().position(|e| e == command) {
            self.entries.remove(i);
        }
        self.entries.push(command.to_string());
        if self.entries.len() > MAX {
            self.entries.remove(0);
        }
        true
    }

    /// The commands kept, the newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().rev().map(String::as_str)
    }

    /// What would complete `typed`: the rest of the newest command that starts with it.
    pub fn suggest(&self, typed: &str) -> Option<&str> {
        let typed = typed.trim_start();
        if typed.chars().count() < MIN_TYPED {
            return None;
        }
        self.entries
            .iter()
            .rev()
            .find(|e| e.len() > typed.len() && e.starts_with(typed))
            .map(|e| &e[typed.len()..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_matching_command_completes_what_is_typed() {
        let mut h = History::default();
        h.add("git status");
        h.add("git stash");
        h.add("ls -la");
        assert_eq!(h.suggest("git sta"), Some("sh"));
        h.add("git status");
        assert_eq!(h.suggest("git sta"), Some("tus"));
        assert_eq!(h.suggest("git status"), None, "nothing left to add");
        assert_eq!(h.suggest("g"), None, "too short");
        assert_eq!(h.suggest("docker"), None);
    }

    #[test]
    fn secrets_and_noise_are_not_kept() {
        let mut h = History::default();
        for c in [
            "mysql -u root --password=hunter2",
            "export API_KEY=abc",
            "curl -H 'Authorization: Bearer x'",
            "export TOKEN=1",
            "sshpass -p hunter2 ssh me@host",
            "mysql -phunter2 shop",
            " leading space is private",
            "",
            "line\nbreak",
        ] {
            assert!(!h.add(c), "{c:?}");
        }
        assert!(h.to_text().is_empty());
        assert!(h.add("ssh host"));
    }

    #[test]
    fn it_survives_a_round_trip_and_stays_bounded() {
        let mut h = History::default();
        for i in 0..MAX + 50 {
            h.add(&format!("cmd {i}"));
        }
        assert_eq!(h.entries.len(), MAX);
        let again = History::from_text(&h.to_text());
        assert_eq!(again.suggest("cmd 304"), Some("9"));
    }
}
