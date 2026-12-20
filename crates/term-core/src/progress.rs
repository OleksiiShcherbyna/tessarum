//! Progress reports from programs: `ESC ] 9 ; 4 ; state ; percent BEL` (OSC 9;4), as sent by
//! package managers, build tools and file copiers.

/// What a program says about its progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// No progress to show any more.
    Off,
    /// A known fraction, 0 to 100.
    Percent(u8),
    /// Busy, no fraction known.
    Busy,
    /// Failed at this fraction.
    Error(u8),
    /// Paused or needs attention at this fraction.
    Warning(u8),
}

const START: &[u8] = b"\x1b]9;4;";
/// A report is never longer than this; anything longer is not one.
const MAX_BODY: usize = 16;

/// Finds progress reports in the output of a program, also when one is split between reads.
#[derive(Debug, Default)]
pub struct Scanner {
    /// The end of the last chunk, when it may hold the start of a report.
    tail: Vec<u8>,
}

impl Scanner {
    /// A scanner that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds output; returns the reports found, oldest first.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Progress> {
        // Most chunks hold nothing: no report, and no start cut off at the end. Skip the copy.
        if self.tail.is_empty()
            && find(data, START).is_none()
            && !(1..START.len())
                .any(|n| data.len() >= n && START.starts_with(&data[data.len() - n..]))
        {
            return Vec::new();
        }
        let mut buf = std::mem::take(&mut self.tail);
        buf.extend_from_slice(data);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(rel) = find(&buf[at..], START) {
            let body_start = at + rel + START.len();
            let rest = &buf[body_start..];
            let end = rest
                .iter()
                .take(MAX_BODY)
                .position(|b| *b == 0x07 || *b == 0x1b);
            match end {
                Some(e) => {
                    if let Some(p) = parse(&rest[..e]) {
                        found.push(p);
                    }
                    // Skip the terminator too (ESC is followed by a backslash).
                    at = body_start + e + 1;
                }
                None if rest.len() < MAX_BODY => {
                    // Maybe complete in the next chunk.
                    self.tail = buf[at + rel..].to_vec();
                    return found;
                }
                None => at = body_start,
            }
        }
        // A start split in the middle: keep what could still become one.
        let keep = START.len() - 1;
        let from = buf.len().saturating_sub(keep).max(at);
        if START.starts_with(&buf[from..])
            || (from..buf.len()).any(|i| START.starts_with(&buf[i..]))
        {
            let i = (from..buf.len())
                .find(|i| START.starts_with(&buf[*i..]))
                .unwrap_or(buf.len());
            self.tail = buf[i..].to_vec();
        }
        found
    }
}

/// Where `needle` first appears. Jumps from one ESC to the next (a vectorised byte search)
/// instead of comparing at every offset: most output has few escapes, and this runs on all of it.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    let first = *needle.first()?;
    let mut at = 0;
    while let Some(rel) = hay[at..].iter().position(|b| *b == first) {
        let i = at + rel;
        if hay[i..].starts_with(needle) {
            return Some(i);
        }
        at = i + 1;
    }
    None
}

fn parse(body: &[u8]) -> Option<Progress> {
    let text = std::str::from_utf8(body).ok()?;
    let mut parts = text.split(';');
    let state: u8 = parts.next()?.parse().ok()?;
    let percent = parts
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .map_or(0, |p| p.min(100) as u8);
    match state {
        0 => Some(Progress::Off),
        1 => Some(Progress::Percent(percent)),
        2 => Some(Progress::Error(percent)),
        3 => Some(Progress::Busy),
        4 => Some(Progress::Warning(percent)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_found_with_either_terminator() {
        let mut s = Scanner::new();
        assert_eq!(
            s.feed(b"text\x1b]9;4;1;42\x07more"),
            vec![Progress::Percent(42)]
        );
        assert_eq!(s.feed(b"\x1b]9;4;3\x1b\\"), vec![Progress::Busy]);
        assert_eq!(s.feed(b"\x1b]9;4;0;0\x07"), vec![Progress::Off]);
        assert_eq!(s.feed(b"\x1b]9;4;2;80\x07"), vec![Progress::Error(80)]);
        assert_eq!(s.feed(b"\x1b]9;4;4;10\x07"), vec![Progress::Warning(10)]);
    }

    #[test]
    fn several_reports_in_one_read_come_in_order() {
        let mut s = Scanner::new();
        assert_eq!(
            s.feed(b"\x1b]9;4;1;10\x07..\x1b]9;4;1;20\x07"),
            vec![Progress::Percent(10), Progress::Percent(20)]
        );
    }

    #[test]
    fn a_report_split_between_reads_is_still_found() {
        let mut s = Scanner::new();
        assert!(s.feed(b"abc\x1b]9;4").is_empty());
        assert!(s.feed(b";1;").is_empty());
        assert_eq!(s.feed(b"77\x07"), vec![Progress::Percent(77)]);
        assert!(s.feed(b"\x1b").is_empty());
        assert!(s.feed(b"]9;4;1;5").is_empty());
        assert_eq!(s.feed(b"\x07"), vec![Progress::Percent(5)]);
    }

    #[test]
    fn nonsense_and_other_sequences_are_ignored() {
        let mut s = Scanner::new();
        assert!(s.feed(b"\x1b]9;4;9;1\x07").is_empty());
        assert!(s.feed(b"\x1b]0;title\x07").is_empty());
        assert!(s.feed(b"\x1b]9;4;x;y\x07").is_empty());
        assert_eq!(s.feed(b"\x1b]9;4;1;500\x07"), vec![Progress::Percent(100)]);
        // A start with no end does not swallow later output forever.
        assert!(
            s.feed(b"\x1b]9;4;1;aaaaaaaaaaaaaaaaaaaaaaaaaaaa")
                .is_empty()
        );
        assert_eq!(s.feed(b"\x1b]9;4;1;1\x07"), vec![Progress::Percent(1)]);
    }
}
