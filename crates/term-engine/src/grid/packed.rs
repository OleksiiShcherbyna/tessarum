//! A line of the history in little room: its characters in one or two bytes each, and the
//! places where the style changes. A cell of a full line takes 24 bytes.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// The characters of a line: bytes when all are below U+0100, which most lines are.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
enum Chars {
    Bytes(Box<[u8]>),
    Wide(Box<[u16]>),
}

/// The style in force up to (not including) the column `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
struct Run {
    end: u16,
    style: u16,
}

/// Reading a cell of it gives a shared one (see [`GridCell::packed_at`](super::GridCell)).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Packed {
    chars: Chars,
    /// Empty: the whole line is of style 0, the default one.
    runs: Box<[Run]>,
}

impl Packed {
    /// Text of the default style: a code point of the basic plane for each cell.
    pub fn plain(codes: &[u16]) -> Self {
        Self::new(codes, Vec::new())
    }

    /// `styles` gives the number of each style and the column where it ends.
    pub(crate) fn new(codes: &[u16], styles: Vec<(u16, u16)>) -> Self {
        let chars = if codes.iter().all(|c| *c < 0x100) {
            Chars::Bytes(codes.iter().map(|c| *c as u8).collect())
        } else {
            Chars::Wide(codes.into())
        };
        let runs = match styles.as_slice() {
            [(0, _)] => Box::default(),
            _ => styles
                .into_iter()
                .map(|(style, end)| Run { end, style })
                .collect(),
        };
        Packed { chars, runs }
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
