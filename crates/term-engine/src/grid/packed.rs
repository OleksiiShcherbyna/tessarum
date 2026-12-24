//! A line of the history in little room: its characters in one or two bytes each, and the
//! places where the style changes. A cell of a full line takes 24 bytes.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// The characters of a line: bytes when all are below U+0100, which most lines are.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
enum Chars {
    Bytes(Vec<u8>),
    Wide(Vec<u16>),
}

/// The text of a line on its way into the history.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Text<'a> {
    Ascii(&'a [u8]),
    /// A code point of the basic plane for each cell.
    Codes(&'a [u16]),
}

/// The style in force up to (not including) the column `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
struct Run {
    end: u16,
    style: u16,
}

/// Reading a cell of it gives a shared one (see [`GridCell::packed_at`](super::GridCell)).
///
/// The buffers are kept when the line is filled again, so a full history takes new lines without
/// asking for memory.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Packed {
    chars: Chars,
    /// Empty: the whole line is of style 0, the default one.
    runs: Vec<Run>,
}

impl Default for Packed {
    fn default() -> Self {
        Packed {
            chars: Chars::Bytes(Vec::new()),
            runs: Vec::new(),
        }
    }
}

/// Empties `v` for `need` items. A buffer left by a much longer line is given back.
fn refit<T>(v: &mut Vec<T>, need: usize) {
    v.clear();
    if v.capacity() > need * 2 + 32 {
        v.shrink_to(need);
    }
    v.reserve_exact(need);
}

impl Packed {
    /// Replaces the line. `styles` gives the number of each style and the column where it ends.
    pub(crate) fn fill(&mut self, text: Text<'_>, styles: &[(u16, u16)]) {
        match text {
            Text::Ascii(text) => {
                let mut bytes = self.take_bytes(text.len());
                bytes.extend_from_slice(text);
                self.chars = Chars::Bytes(bytes);
            }
            Text::Codes(codes) if codes.iter().all(|c| *c < 0x100) => {
                let mut bytes = self.take_bytes(codes.len());
                bytes.extend(codes.iter().map(|c| *c as u8));
                self.chars = Chars::Bytes(bytes);
            }
            Text::Codes(codes) => {
                if !matches!(self.chars, Chars::Wide(_)) {
                    self.chars = Chars::Wide(Vec::new());
                }
                if let Chars::Wide(w) = &mut self.chars {
                    refit(w, codes.len());
                    w.extend_from_slice(codes);
                }
            }
        }
        let styles = match styles {
            [(0, _)] => &[],
            _ => styles,
        };
        refit(&mut self.runs, styles.len());
        self.runs
            .extend(styles.iter().map(|&(style, end)| Run { end, style }));
    }

    /// The byte buffer of the line, taken out, emptied and with room for `need`.
    fn take_bytes(&mut self, need: usize) -> Vec<u8> {
        let mut bytes = match &mut self.chars {
            Chars::Bytes(b) => std::mem::take(b),
            Chars::Wide(_) => Vec::new(),
        };
        refit(&mut bytes, need);
        bytes
    }

    pub fn len(&self) -> usize {
        match &self.chars {
            Chars::Bytes(b) => b.len(),
            Chars::Wide(w) => w.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The code point at `at`.
    #[inline]
    pub(crate) fn code(&self, at: usize) -> u16 {
        match &self.chars {
            Chars::Bytes(b) => u16::from(b[at]),
            Chars::Wide(w) => w[at],
        }
    }

    /// The number of the style at `at`.
    #[inline]
    pub(crate) fn style(&self, at: usize) -> u16 {
        let run = self.runs.partition_point(|r| usize::from(r.end) <= at);
        self.runs.get(run).map_or(0, |r| r.style)
    }

    /// For a line of the default style only: the length up to its last character that is not a
    /// space.
    pub(crate) fn plain_length(&self) -> Option<usize> {
        self.runs.is_empty().then(|| {
            (0..self.len())
                .rposition(|i| self.code(i) != 0x20)
                .map_or(0, |i| i + 1)
        })
    }
}
