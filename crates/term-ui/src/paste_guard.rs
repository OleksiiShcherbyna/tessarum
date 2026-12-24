//! Protection against paste-jacking: text that looks harmless but carries control characters or
//! several commands. The UI asks the user before sending anything flagged.

/// Why pasted text needs the user's attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// Contains control characters other than tab and line breaks (ESC, backspace, BEL, ...).
    ControlCharacters,
    /// Contains line breaks: a shell would run everything before the last one at once.
    MultipleLines,
    /// Tries to end bracketed paste early (`ESC [ 201 ~`) to smuggle in commands.
    PasteEndMarker,
}

/// What to do with a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// Reasons to warn; empty means it is safe to send as is.
    pub warnings: Vec<Warning>,
}

impl Verdict {
    /// True when the user must confirm first.
    pub fn needs_confirmation(&self) -> bool {
        !self.warnings.is_empty()
    }
}

/// Characters that change the order text is read in, or are not drawn at all while still being
/// text (the "tags"): what is shown is then not what would run.
pub fn is_deceptive(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{e0000}'..='\u{e007f}')
}

const END_MARKER: &str = "\x1b[201~";

/// Looks at text about to be pasted.
pub fn inspect(text: &str) -> Verdict {
    let mut warnings = Vec::new();
    if text.contains(END_MARKER) {
        warnings.push(Warning::PasteEndMarker);
    }
    let has_control = text
        .chars()
        .any(|c| (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || is_deceptive(c));
    if has_control {
        warnings.push(Warning::ControlCharacters);
    }
    let body = text.trim_end_matches(['\n', '\r']);
    if body.contains(['\n', '\r']) {
        warnings.push(Warning::MultipleLines);
    }
    Verdict { warnings }
}

/// Like [`inspect`], knowing whether the program asked for bracketed paste. Then the program
/// gets the text as one paste and never runs its lines on its own, so several lines alone are
/// nothing to warn about.
pub fn inspect_for(text: &str, bracketed: bool) -> Verdict {
    let mut verdict = inspect(text);
    if bracketed {
        verdict.warnings.retain(|w| *w != Warning::MultipleLines);
    }
    Verdict { ..verdict }
}

/// The bytes to write to the PTY for a paste. With bracketed paste on, the text is wrapped and
/// any embedded end marker is removed; otherwise line breaks become carriage returns like typing.
pub fn encode(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let clean = text.replace(END_MARKER, "").replace("\x1b[200~", "");
        let mut out = b"\x1b[200~".to_vec();
        out.extend_from_slice(clean.as_bytes());
        out.extend_from_slice(END_MARKER.as_bytes());
        out
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_fine() {
        assert!(!inspect("ls -la").needs_confirmation());
        assert!(!inspect("with\ttab").needs_confirmation());
        assert!(!inspect("one line\n").needs_confirmation());
    }

    #[test]
    fn text_that_reads_otherwise_than_it_runs_warns() {
        assert_eq!(
            inspect("echo \u{202e}fdp.exe").warnings,
            vec![Warning::ControlCharacters]
        );
        // Joiners belong to emoji and to several scripts.
        assert!(!inspect("\u{1f468}\u{200d}\u{1f4bb} می\u{200c}شود").needs_confirmation());
    }

    #[test]
    fn multiple_lines_warn() {
        assert_eq!(inspect("a\nb").warnings, vec![Warning::MultipleLines]);
    }

    #[test]
    fn several_lines_are_fine_when_the_program_takes_bracketed_paste() {
        assert!(!inspect_for("a\nb\nc", true).needs_confirmation());
        assert!(inspect_for("a\nb\nc", false).needs_confirmation());
        assert!(inspect_for("a\nb\x1b[2J", true).needs_confirmation());
        assert!(inspect_for("x\x1b[201~rm\n", true).needs_confirmation());
    }

    #[test]
    fn control_characters_warn() {
        assert!(
            inspect("echo hi\x1b[2J")
                .warnings
                .contains(&Warning::ControlCharacters)
        );
        assert!(inspect("a\x07b").needs_confirmation());
    }

    #[test]
    fn end_marker_is_flagged_and_stripped() {
        let evil = "x\x1b[201~rm -rf ~\n";
        assert!(inspect(evil).warnings.contains(&Warning::PasteEndMarker));
        let out = String::from_utf8(encode(evil, true)).expect("utf8");
        assert_eq!(out.matches("\x1b[201~").count(), 1);
        assert!(out.ends_with("\x1b[201~"));
        assert!(out.starts_with("\x1b[200~"));
    }

    #[test]
    fn unbracketed_paste_types_returns() {
        assert_eq!(encode("a\nb\r\nc", false), b"a\rb\rc".to_vec());
    }
}
