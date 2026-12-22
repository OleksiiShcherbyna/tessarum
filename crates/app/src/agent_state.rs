//! What an AI assistant running in a tab is doing, read from what it shows: assistants such as
//! Claude Code and Codex turn a spinner in the window title while they work.

/// Where an assistant that stopped working is, while its tab was not looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// It asks something and waits for the answer.
    Waiting,
    /// It finished.
    Done,
}

/// Whether the title starts with a spinner: braille dots or a turning circle.
pub fn is_spinning(title: &str) -> bool {
    title
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '\u{2801}'..='\u{28ff}' | '◐' | '◓' | '◑' | '◒'))
}

/// Whether the last lines of the screen ask for an answer.
pub fn asks(screen: &str) -> bool {
    screen
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(15)
        .any(|l| {
            let l = l.to_lowercase();
            [
                "do you want",
                "would you like",
                "❯ 1.",
                "› 1.",
                "[y/n]",
                "(y/n)",
                "allow command",
                "esc to cancel",
            ]
            .iter()
            .any(|mark| l.contains(mark))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spinner_in_the_title_means_working() {
        assert!(is_spinning("◐ Claude Code"));
        assert!(is_spinning("⠋ codex"));
        assert!(!is_spinning("✳ Claude Code"));
        assert!(!is_spinning("vim"));
        assert!(!is_spinning(""));
    }

    #[test]
    fn a_question_on_the_screen_means_waiting() {
        assert!(asks(
            "Edit file\nDo you want to make this edit?\n❯ 1. Yes\n  2. No\n\n"
        ));
        assert!(asks("Overwrite? [y/N] "));
        assert!(!asks("⏺ Done. All tests pass.\n\n❯ \n"));
    }
}
