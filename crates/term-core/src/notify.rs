//! Notifications a program asks for: `ESC ] 9 ; message BEL` (iTerm2 and others) and
//! `ESC ] 777 ; notify ; title ; body BEL` (rxvt), as sent by build scripts and assistants.

/// What a program wants said. The words come from the program and may come from anyone who can
/// write to the terminal: they are shown, never run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Empty when the program gave none.
    pub title: String,
    pub body: String,
}

const START: &[u8] = b"\x1b]";
/// Anything longer is not a notification.
const MAX_BODY: usize = 1024;

/// Finds notifications in the output of a program, also when one is split between reads.
#[derive(Debug, Default)]
pub struct Scanner {
    /// A sequence begun in an earlier chunk.
    tail: Vec<u8>,
}

impl Scanner {
    /// A scanner that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds output; returns the notifications found, oldest first.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Note> {
        // Most chunks hold no sequence at all: skip the copy.
        if self.tail.is_empty()
            && memchr::memmem::find(data, START).is_none()
            && data.last() != Some(&0x1b)
        {
            return Vec::new();
        }
        let mut buf = std::mem::take(&mut self.tail);
        buf.extend_from_slice(data);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(rel) = memchr::memmem::find(&buf[at..], START) {
            let start = at + rel;
            let rest = &buf[start + START.len()..];
            // Only 9 and 777 are looked at: any other sequence is left behind at once.
            if !(could_be(rest, b"9;") || could_be(rest, b"777;")) {
                at = start + START.len();
                continue;
            }
            match rest
                .iter()
                .take(MAX_BODY)
                .position(|b| *b == 0x07 || *b == 0x1b)
            {
                Some(end) => {
                    found.extend(parse(&rest[..end]));
                    at = start + START.len() + end;
                }
                None if rest.len() < MAX_BODY => {
                    self.tail = buf[start..].to_vec();
                    return found;
                }
                None => at = start + START.len(),
            }
        }
        if buf.last() == Some(&0x1b) {
            self.tail = vec![0x1b];
        }
        found
    }
}

/// Whether `rest` starts with `wanted`, or is the beginning of it.
fn could_be(rest: &[u8], wanted: &[u8]) -> bool {
    let n = rest.len().min(wanted.len());
    rest[..n] == wanted[..n]
}

fn parse(body: &[u8]) -> Option<Note> {
    let text = String::from_utf8_lossy(body);
    let (title, message) = if let Some(rest) = text.strip_prefix("777;notify;") {
        rest.split_once(';').unwrap_or(("", rest))
    } else {
        let rest = text.strip_prefix("9;")?;
        // `9;4;...` and the other numbers are orders of another family (progress, folder), not
        // words for a person.
        let first = rest.split(';').next().unwrap_or(rest);
        if !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        ("", rest)
    };
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let note = Note {
        title: clean(title),
        body: clean(message),
    };
    (!note.body.is_empty()).then_some(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, body: &str) -> Note {
        Note {
            title: title.into(),
            body: body.into(),
        }
    }

    #[test]
    fn both_forms_are_read_with_either_end() {
        let mut s = Scanner::new();
        assert_eq!(
            s.feed(b"a\x1b]9;Build done\x07b"),
            vec![note("", "Build done")]
        );
        assert_eq!(
            s.feed(b"\x1b]777;notify;Claude;needs; you\x1b\\"),
            vec![note("Claude", "needs; you")]
        );
    }

    #[test]
    fn progress_folders_titles_and_nonsense_are_not_notifications() {
        let mut s = Scanner::new();
        for quiet in [
            &b"\x1b]9;4;1;50\x07"[..],
            b"\x1b]9;9;/home\x07",
            b"\x1b]0;title\x07",
            b"\x1b]9;\x07",
            b"\x1b]777;other;x\x07",
            b"\x1b]8;;http://x\x07",
        ] {
            assert!(s.feed(quiet).is_empty(), "{quiet:?}");
        }
    }

    #[test]
    fn a_sequence_cut_between_reads_is_found_and_an_endless_one_is_dropped() {
        let mut s = Scanner::new();
        assert!(s.feed(b"x\x1b").is_empty());
        assert!(s.feed(b"]9;hel").is_empty());
        assert_eq!(s.feed(b"lo\x07"), vec![note("", "hello")]);
        let mut long = b"\x1b]9;".to_vec();
        long.extend(std::iter::repeat_n(b'a', 2000));
        assert!(s.feed(&long).is_empty());
        assert_eq!(s.feed(b"\x1b]9;next\x07"), vec![note("", "next")]);
    }
}
