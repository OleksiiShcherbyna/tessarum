//! Keeps the scrollback when a program asks to erase it.
//!
//! `clear` and `reset` end with the sequence `ESC [ 3 J`, which wipes the history. With this
//! filter on, that one sequence is dropped from the output before the screen sees it; the rest
//! of the stream is untouched. The sequence may arrive split between two reads, so the filter
//! holds back a partial match until the next chunk shows what it was.

const ERASE_SAVED: &[u8] = b"\x1b[3J";

/// Removes `ESC [ 3 J` from a stream of chunks.
#[derive(Debug, Default)]
pub struct KeepScrollback {
    held: Vec<u8>,
}

impl KeepScrollback {
    /// A filter with nothing held back.
    pub fn new() -> Self {
        Self::default()
    }

    /// The chunk without the erase-history sequence. Bytes that might start the sequence at the
    /// very end are kept for the next call, so output can lag by at most three bytes.
    pub fn filter(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut input = std::mem::take(&mut self.held);
        input.extend_from_slice(chunk);
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            let rest = &input[i..];
            if rest.starts_with(ERASE_SAVED) {
                i += ERASE_SAVED.len();
            } else if ERASE_SAVED.starts_with(rest) {
                // A start of the sequence with the rest still to come.
                self.held = rest.to_vec();
                break;
            } else {
                out.push(input[i]);
                i += 1;
            }
        }
        out
    }

    /// What is held back, to hand over when the stream ends.
    pub fn flush(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sequence_is_dropped_and_the_rest_stays() {
        let mut f = KeepScrollback::new();
        assert_eq!(f.filter(b"a\x1b[3Jb\x1b[2Jc"), b"ab\x1b[2Jc");
    }

    #[test]
    fn a_split_sequence_is_still_found() {
        let mut f = KeepScrollback::new();
        let mut out = f.filter(b"x\x1b[");
        out.extend(f.filter(b"3Jy"));
        assert_eq!(out, b"xy");
    }

    #[test]
    fn a_false_start_is_given_back() {
        let mut f = KeepScrollback::new();
        let mut out = f.filter(b"\x1b[");
        out.extend(f.filter(b"31mred"));
        assert_eq!(out, b"\x1b[31mred");
    }

    #[test]
    fn an_end_that_might_start_it_is_flushed() {
        let mut f = KeepScrollback::new();
        assert_eq!(f.filter(b"ok\x1b"), b"ok");
        assert_eq!(f.flush(), b"\x1b");
    }
}
