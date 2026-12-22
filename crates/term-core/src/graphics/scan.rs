//! Takes picture sequences out of the byte stream. Everything else passes through untouched.

use std::ops::Range;

/// The most one picture sequence may hold; a longer one is thrown away.
const MAX_SEQUENCE: usize = 48 * 1024 * 1024;

/// Which kind of sequence it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GfxKind {
    /// `ESC _ G ... ST`: the Kitty graphics protocol.
    Apc,
    /// `ESC ] 1337 ; File=... ST`.
    Osc,
    /// `ESC P ... q ... ST`.
    Sixel,
}

/// A picture sequence, without its introducer and terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfx {
    /// The kind.
    pub kind: GfxKind,
    /// The content: for Kitty everything after the `ESC _`, for the inline image everything after
    /// the `ESC ]`, for Sixel the part after the final `q` of the introducer.
    pub body: Vec<u8>,
}

/// A piece of the stream.
#[derive(Debug, PartialEq, Eq)]
pub enum Seg {
    /// Bytes `range` of the chunk given, to pass on as they are.
    Plain(Range<usize>),
    /// Bytes held back from an earlier chunk, to pass on as they are.
    Held(Vec<u8>),
    /// A picture sequence.
    Gfx(Gfx),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    /// Reading the start of a sequence to see whether it is one of ours.
    Head,
    /// Inside a sequence of ours.
    Body(GfxKind),
    /// Inside one that is too long: skipped to its end.
    Skip(GfxKind),
}

/// Splits the stream into plain stretches and picture sequences, across reads.
pub struct Scanner {
    state: State,
    held: Vec<u8>,
    /// An `ESC` ended the last chunk inside a body: the next byte says whether it ended it.
    esc: bool,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

enum Verdict {
    More,
    No,
    Yes(GfxKind),
}

/// Is `head` (starting with `ESC`) the start of a sequence of ours?
fn judge(head: &[u8]) -> Verdict {
    let Some(&kind) = head.get(1) else {
        return Verdict::More;
    };
    let rest = &head[2..];
    match kind {
        // Only the Kitty protocol (`G`) is ours; any other string passes on as it was.
        b'_' => match rest.first() {
            None => Verdict::More,
            Some(b'G') => Verdict::Yes(GfxKind::Apc),
            Some(_) => Verdict::No,
        },
        b']' => {
            const WANT: &[u8] = b"1337;File=";
            if rest.len() < WANT.len() {
                if WANT.starts_with(rest) {
                    Verdict::More
                } else {
                    Verdict::No
                }
            } else if rest.starts_with(WANT) {
                Verdict::Yes(GfxKind::Osc)
            } else {
                Verdict::No
            }
        }
        b'P' => {
            // Parameters (digits and `;`) and then the final byte: `q` is Sixel.
            let mut i = 0;
            while i < rest.len() && (b'0'..=b';').contains(&rest[i]) {
                i += 1;
            }
            match rest.get(i) {
                None => Verdict::More,
                Some(b'q') => Verdict::Yes(GfxKind::Sixel),
                Some(_) => Verdict::No,
            }
        }
        _ => Verdict::No,
    }
}

/// The first `ESC` from `from` on that may start a picture: one followed by `_`, `P` or `]`, or
/// the last byte of the chunk. Coloured output is full of `ESC [`, so it is the byte after the
/// `ESC`, a much rarer one, that is looked for.
fn start_in(data: &[u8], from: usize) -> Option<usize> {
    memchr::memchr3_iter(b'_', b'P', b']', &data[from..])
        .map(|p| from + p)
        .find(|&next| next > from && data[next - 1] == 0x1b)
        .map(|next| next - 1)
        .or_else(|| (data.len() > from && data.ends_with(&[0x1b])).then(|| data.len() - 1))
}

impl Scanner {
    /// A scanner at the start of a stream.
    pub fn new() -> Self {
        Self {
            state: State::Normal,
            held: Vec::new(),
            esc: false,
        }
    }

    /// True when nothing is held back or half read.
    #[cfg(test)]
    pub fn idle(&self) -> bool {
        self.state == State::Normal && self.held.is_empty()
    }

    /// Splits one chunk. The pieces, in order, are the whole chunk minus the picture sequences.
    pub fn split(&mut self, data: &[u8]) -> Vec<Seg> {
        let mut out = Vec::new();
        let mut i = 0;
        let mut plain = 0;
        while i < data.len() {
            match self.state {
                State::Normal => {
                    let Some(at) = start_in(data, i) else {
                        break;
                    };
                    if at > plain {
                        out.push(Seg::Plain(plain..at));
                    }
                    self.held.clear();
                    self.held.push(0x1b);
                    self.state = State::Head;
                    i = at + 1;
                    plain = i;
                }
                State::Head => {
                    let b = data[i];
                    self.held.push(b);
                    match judge(&self.held) {
                        Verdict::More => i += 1,
                        Verdict::No => {
                            // Not ours: give back what was held, and read this byte again.
                            self.held.pop();
                            out.push(Seg::Held(std::mem::take(&mut self.held)));
                            self.state = State::Normal;
                            plain = i;
                        }
                        Verdict::Yes(kind) => {
                            i += 1;
                            // The introducer is not part of the body.
                            let skip = match kind {
                                GfxKind::Apc | GfxKind::Osc => 2,
                                GfxKind::Sixel => self.held.len(),
                            };
                            self.held.drain(..skip.min(self.held.len()));
                            self.state = State::Body(kind);
                            plain = i;
                        }
                    }
                }
                State::Body(kind) | State::Skip(kind) => {
                    let skipping = matches!(self.state, State::Skip(_));
                    if self.esc {
                        self.esc = false;
                        if data[i] == b'\\' {
                            i += 1;
                            plain = i;
                            self.finish(kind, skipping, &mut out);
                            continue;
                        }
                        // An `ESC` that does not end it ends the sequence all the same; the
                        // byte after it is read again as the start of something else.
                        self.finish(kind, skipping, &mut out);
                        plain = i;
                        continue;
                    }
                    let stop = data[i..]
                        .iter()
                        .position(|b| *b == 0x1b || (kind == GfxKind::Osc && *b == 0x07))
                        .map(|p| p + i);
                    let end = stop.unwrap_or(data.len());
                    if !skipping {
                        if self.held.len() + (end - i) > MAX_SEQUENCE {
                            self.held = Vec::new();
                            self.state = State::Skip(kind);
                        } else {
                            self.held.extend_from_slice(&data[i..end]);
                        }
                    }
                    i = end;
                    match stop {
                        None => {}
                        Some(p) if data[p] == 0x07 => {
                            i = p + 1;
                            plain = i;
                            self.finish(kind, matches!(self.state, State::Skip(_)), &mut out);
                        }
                        Some(p) => {
                            i = p + 1;
                            if i < data.len() {
                                if data[i] == b'\\' {
                                    i += 1;
                                    plain = i;
                                    self.finish(
                                        kind,
                                        matches!(self.state, State::Skip(_)),
                                        &mut out,
                                    );
                                } else {
                                    plain = i;
                                    self.finish(
                                        kind,
                                        matches!(self.state, State::Skip(_)),
                                        &mut out,
                                    );
                                }
                            } else {
                                self.esc = true;
                            }
                        }
                    }
                }
            }
        }
        if self.state == State::Normal && plain < data.len() {
            out.push(Seg::Plain(plain..data.len()));
        }
        out
    }

    fn finish(&mut self, kind: GfxKind, skipped: bool, out: &mut Vec<Seg>) {
        self.state = State::Normal;
        self.esc = false;
        let body = std::mem::take(&mut self.held);
        if !skipped {
            out.push(Seg::Gfx(Gfx { kind, body }));
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn run(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Gfx>) {
        let mut s = Scanner::new();
        let (mut plain, mut gfx) = (Vec::new(), Vec::new());
        for c in chunks {
            for seg in s.split(c) {
                match seg {
                    Seg::Plain(r) => plain.extend_from_slice(&c[r]),
                    Seg::Held(h) => plain.extend_from_slice(&h),
                    Seg::Gfx(g) => gfx.push(g),
                }
            }
        }
        assert!(s.idle());
        (plain, gfx)
    }

    #[test]
    fn ordinary_output_passes_through_untouched() {
        let text = b"hello \x1b[31mred\x1b[0m world\r\n\x1b]0;title\x07 ok";
        let (plain, gfx) = run(&[text]);
        assert_eq!(plain, text);
        assert!(gfx.is_empty());
    }

    #[test]
    fn a_kitty_sequence_is_cut_out() {
        let (plain, gfx) = run(&[b"a\x1b_Ga=T,f=100;QUJD\x1b\\b"]);
        assert_eq!(plain, b"ab");
        assert_eq!(gfx.len(), 1);
        assert_eq!(gfx[0].kind, GfxKind::Apc);
        assert_eq!(gfx[0].body, b"Ga=T,f=100;QUJD");
    }

    #[test]
    fn a_sequence_split_between_reads_is_whole() {
        let whole: &[u8] = b"x\x1b_Gi=1;AAAA\x1b\\y";
        for cut in 1..whole.len() {
            let (plain, gfx) = run(&[&whole[..cut], &whole[cut..]]);
            assert_eq!(plain, b"xy", "cut at {cut}");
            assert_eq!(gfx.len(), 1, "cut at {cut}");
            assert_eq!(gfx[0].body, b"Gi=1;AAAA", "cut at {cut}");
        }
    }

    #[test]
    fn other_osc_and_dcs_sequences_are_given_back() {
        for s in [
            &b"\x1b]8;;http://x\x1b\\link"[..],
            b"\x1b]1337;SetMark\x07",
            b"\x1bP1$rm\x1b\\",
            b"\x1b_Xnot kitty\x1b\\",
            b"\x1bPtmux;\x1b\x1b[0m\x1b\\",
        ] {
            for cut in 1..s.len() {
                let (plain, gfx) = run(&[&s[..cut], &s[cut..]]);
                assert_eq!(plain, s, "cut at {cut} of {s:?}");
                assert!(gfx.is_empty());
            }
        }
    }

    #[test]
    fn inline_images_and_sixel_are_found() {
        let (plain, gfx) = run(&[b"\x1b]1337;File=inline=1:QUJD\x07after"]);
        assert_eq!(plain, b"after");
        assert_eq!(gfx[0].kind, GfxKind::Osc);
        assert_eq!(gfx[0].body, b"1337;File=inline=1:QUJD");
        let (plain, gfx) = run(&[b"\x1bP0;1q#0;2;0;0;0~-\x1b\\z"]);
        assert_eq!(plain, b"z");
        assert_eq!(gfx[0].kind, GfxKind::Sixel);
        assert_eq!(gfx[0].body, b"#0;2;0;0;0~-");
    }

    #[test]
    fn a_huge_sequence_is_dropped_not_kept() {
        let mut s = Scanner::new();
        let mut segs = s.split(b"\x1b_Gm=1;");
        let block = vec![b'A'; 1 << 20];
        for _ in 0..50 {
            segs.extend(s.split(&block));
        }
        segs.extend(s.split(b"\x1b\\ok"));
        assert!(segs.iter().all(|g| !matches!(g, Seg::Gfx(_))));
        assert!(s.idle());
    }
}
