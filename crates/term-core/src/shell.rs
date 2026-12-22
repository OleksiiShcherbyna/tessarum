//! Shell integration: the marks a shell writes around each command (`ESC ] 133 ; A|B|C|D BEL`,
//! the "semantic prompt" protocol) and a log of the command blocks they describe.
//!
//! The marks let the window know where a prompt starts, where the typed command is, where its
//! output begins and ends, and the exit code. That is enough to jump between prompts, copy the
//! output of one command, and offer Explain and Fix for a command that failed.

/// What a mark says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// `A`: a prompt starts here.
    PromptStart,
    /// `B`: the prompt ends; what follows is what the user types.
    CommandStart,
    /// `C`: the command was sent; its output starts here.
    OutputStart,
    /// `D`: the command ended, with its exit code when the shell said it.
    CommandEnd(Option<i32>),
}

/// A mark found in a chunk of output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// Where the mark ends in the chunk (the byte after its terminator).
    pub end: usize,
    /// The mark.
    pub mark: Mark,
}

/// A body is never longer than this; anything longer is not a mark.
const MAX_BODY: usize = 48;

#[derive(Debug, Default)]
enum State {
    #[default]
    Text,
    /// Saw ESC.
    Esc,
    /// Inside `ESC ]`, collecting the body.
    Body(Vec<u8>),
    /// Inside the body and saw ESC (the first half of ST).
    BodyEsc(Vec<u8>),
}

/// Finds the marks in the output of a shell, also when one is split between reads.
#[derive(Debug, Default)]
pub struct Scanner {
    state: State,
}

impl Scanner {
    /// A scanner that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds output; returns the marks found, in order, with where each ends.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Found> {
        let mut found = Vec::new();
        let mut i = 0;
        while i < data.len() {
            // In plain text only an ESC matters: jump to it.
            if matches!(self.state, State::Text) {
                // Of the sequences only `ESC ]` starts a mark, and `]` is much rarer than `ESC`.
                let rest = &data[i..];
                let found_at =
                    memchr::memchr_iter(b']', rest).find(|&at| at > 0 && rest[at - 1] == 0x1b);
                match found_at {
                    Some(at) => {
                        i += at;
                        self.state = State::Esc;
                    }
                    None => {
                        // The `]` may come with the next chunk.
                        if rest.last() == Some(&0x1b) {
                            self.state = State::Esc;
                        }
                        return found;
                    }
                }
                continue;
            }
            let b = data[i];
            i += 1;
            self.state = match std::mem::take(&mut self.state) {
                State::Text => State::Text,
                State::Esc => match b {
                    b']' => State::Body(Vec::new()),
                    0x1b => State::Esc,
                    _ => State::Text,
                },
                State::Body(mut body) => match b {
                    0x07 => {
                        push(&mut found, i, &body);
                        State::Text
                    }
                    0x1b => State::BodyEsc(body),
                    _ if body.len() >= MAX_BODY => State::Text,
                    _ => {
                        body.push(b);
                        State::Body(body)
                    }
                },
                State::BodyEsc(body) => {
                    if b == b'\\' {
                        push(&mut found, i, &body);
                        State::Text
                    } else if b == b']' {
                        // A new sequence began: the old one was cut short.
                        State::Body(Vec::new())
                    } else {
                        State::Text
                    }
                }
            };
        }
        found
    }
}

fn push(found: &mut Vec<Found>, end: usize, body: &[u8]) {
    if let Some(mark) = parse(body) {
        found.push(Found { end, mark });
    }
}

fn parse(body: &[u8]) -> Option<Mark> {
    let rest = body.strip_prefix(b"133;")?;
    let (kind, args) = match rest.iter().position(|b| *b == b';') {
        Some(at) => (&rest[..at], &rest[at + 1..]),
        None => (rest, &[][..]),
    };
    match kind {
        b"A" => Some(Mark::PromptStart),
        b"B" => Some(Mark::CommandStart),
        b"C" => Some(Mark::OutputStart),
        b"D" => {
            let code = std::str::from_utf8(args.split(|b| *b == b';').next()?)
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok());
            Some(Mark::CommandEnd(code))
        }
        _ => None,
    }
}

/// A spot in the scrollback that stays put while output scrolls: lines counted from the top of
/// the oldest history line, so a line keeps its number as the screen moves on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Line counted from the top of the history.
    pub abs: usize,
    /// Column.
    pub col: usize,
}

/// One command and what is known about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Where the prompt starts.
    pub prompt: Spot,
    /// Where the typed command starts (the prompt ends).
    pub command: Option<Spot>,
    /// Where the output starts.
    pub output: Option<Spot>,
    /// Where the command ended (the next prompt, usually).
    pub end: Option<Spot>,
    /// The exit code, when the shell reported one.
    pub exit: Option<i32>,
}

/// Blocks kept; older ones are forgotten.
const MAX_BLOCKS: usize = 2000;

/// The commands seen so far, oldest first.
#[derive(Debug, Default)]
pub struct Log {
    blocks: Vec<Block>,
    /// When the command that is running began to produce output.
    started: Option<std::time::Instant>,
}

impl Log {
    /// An empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Notes a mark seen with the cursor at `at`. Returns the exit code and run time of a command
    /// that just ended (the block is complete then).
    pub fn record(&mut self, mark: Mark, at: Spot) -> Option<(Option<i32>, std::time::Duration)> {
        match mark {
            Mark::PromptStart => {
                // A new prompt closes a block that never reported its end.
                if let Some(last) = self.blocks.last_mut()
                    && last.end.is_none()
                    && last.output.is_some()
                {
                    last.end = Some(at);
                }
                self.blocks.push(Block {
                    prompt: at,
                    command: None,
                    output: None,
                    end: None,
                    exit: None,
                });
                if self.blocks.len() > MAX_BLOCKS {
                    self.blocks.remove(0);
                }
                None
            }
            Mark::CommandStart => {
                if let Some(last) = self.blocks.last_mut() {
                    last.command = Some(at);
                }
                None
            }
            Mark::OutputStart => {
                if let Some(last) = self.blocks.last_mut() {
                    last.output = Some(at);
                    self.started = Some(std::time::Instant::now());
                }
                None
            }
            Mark::CommandEnd(code) => {
                let last = self.blocks.last_mut()?;
                // Only a command that ran has an end; an empty Enter at the prompt does not.
                last.output?;
                last.end = Some(at);
                last.exit = code;
                let took = self.started.take().map(|t| t.elapsed()).unwrap_or_default();
                Some((code, took))
            }
        }
    }

    /// All blocks, oldest first.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_marks_are_found_with_either_terminator() {
        let mut s = Scanner::new();
        let found =
            s.feed(b"\x1b]133;A\x07$ \x1b]133;B\x1b\\ls\n\x1b]133;C\x07out\x1b]133;D;2\x07");
        let marks: Vec<Mark> = found.iter().map(|f| f.mark).collect();
        assert_eq!(
            marks,
            vec![
                Mark::PromptStart,
                Mark::CommandStart,
                Mark::OutputStart,
                Mark::CommandEnd(Some(2))
            ]
        );
        assert_eq!(found[0].end, 8);
    }

    #[test]
    fn a_mark_split_between_reads_is_found_once() {
        let mut s = Scanner::new();
        assert!(s.feed(b"abc\x1b]13").is_empty());
        assert!(s.feed(b"3;D;").is_empty());
        let f = s.feed(b"130\x07rest");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].mark, Mark::CommandEnd(Some(130)));
        assert_eq!(f[0].end, 4);
        assert!(s.feed(b"\x1b").is_empty());
        let f = s.feed(b"]133;A\x1b");
        assert!(f.is_empty());
        assert_eq!(s.feed(b"\\")[0].mark, Mark::PromptStart);
    }

    #[test]
    fn other_sequences_and_junk_are_ignored() {
        let mut s = Scanner::new();
        assert!(s.feed(b"\x1b[31mred\x1b[0m").is_empty());
        assert!(s.feed(b"\x1b]0;title\x07").is_empty());
        assert!(s.feed(b"\x1b]133;Z\x07").is_empty());
        assert!(s.feed(b"\x1b]133;D;x\x07")[0].mark == Mark::CommandEnd(None));
        // An unfinished body does not swallow output for ever.
        let long = [b'x'; 200];
        let mut data = b"\x1b]133;".to_vec();
        data.extend_from_slice(&long);
        assert!(s.feed(&data).is_empty());
        assert_eq!(s.feed(b"\x1b]133;A\x07")[0].mark, Mark::PromptStart);
    }

    fn at(abs: usize) -> Spot {
        Spot { abs, col: 0 }
    }

    #[test]
    fn a_command_becomes_a_block_with_its_exit_code() {
        let mut log = Log::new();
        log.record(Mark::PromptStart, at(0));
        log.record(Mark::CommandStart, Spot { abs: 0, col: 2 });
        log.record(Mark::OutputStart, at(1));
        assert_eq!(
            log.record(Mark::CommandEnd(Some(1)), at(4)).map(|(c, _)| c),
            Some(Some(1))
        );
        log.record(Mark::PromptStart, at(4));
        let b = log.blocks();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].exit, Some(1));
        assert_eq!(b[0].output, Some(at(1)));
        assert_eq!(b[0].end, Some(at(4)));
        assert_eq!(b[1].exit, None);
    }

    #[test]
    fn an_empty_enter_is_not_a_command() {
        let mut log = Log::new();
        log.record(Mark::PromptStart, at(0));
        log.record(Mark::CommandStart, at(0));
        assert_eq!(log.record(Mark::CommandEnd(Some(0)), at(1)), None);
        assert_eq!(log.blocks()[0].exit, None);
    }
}
