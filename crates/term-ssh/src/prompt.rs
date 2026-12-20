//! Reading one line the user types into the terminal: a password, a passphrase, "yes".
//!
//! SSH asks questions before there is a shell. They are asked inside the terminal itself, as
//! OpenSSH does, so no extra window is needed and nothing secret passes through the interface.

use zeroize::Zeroizing;

/// What typing did so far.
#[derive(Debug, PartialEq, Eq)]
pub enum Fed {
    /// More input is needed.
    Pending,
    /// The user pressed Enter.
    Line(String),
    /// The user gave up (Ctrl+C, or Ctrl+D on an empty line).
    Cancel,
}

#[derive(Clone, Copy)]
enum Esc {
    None,
    Seen,
    Csi,
    Skip,
}

/// Collects typed bytes into a line, with the editing keys people expect.
pub struct LineReader {
    buf: Zeroizing<Vec<u8>>,
    echo: bool,
    esc: Esc,
}

impl LineReader {
    /// `echo`: show what is typed. Off for passwords.
    pub fn new(echo: bool) -> Self {
        Self {
            buf: Zeroizing::new(Vec::new()),
            echo,
            esc: Esc::None,
        }
    }

    /// Feeds typed bytes. Returns what to show on the screen and the state. After a `Line` or
    /// `Cancel` the rest of `data` is dropped.
    pub fn feed(&mut self, data: &[u8]) -> (Vec<u8>, Fed) {
        let mut echo = Vec::new();
        for &b in data {
            match self.esc {
                Esc::Seen => {
                    self.esc = match b {
                        b'[' => Esc::Csi,
                        b'O' => Esc::Skip,
                        _ => Esc::None,
                    };
                    continue;
                }
                Esc::Csi => {
                    if (0x40..=0x7e).contains(&b) {
                        self.esc = Esc::None;
                    }
                    continue;
                }
                Esc::Skip => {
                    self.esc = Esc::None;
                    continue;
                }
                Esc::None => {}
            }
            match b {
                0x1b => self.esc = Esc::Seen,
                b'\r' | b'\n' => {
                    echo.extend_from_slice(b"\r\n");
                    let line = String::from_utf8_lossy(&self.buf).into_owned();
                    self.buf.clear();
                    return (echo, Fed::Line(line));
                }
                0x03 => {
                    echo.extend_from_slice(b"^C\r\n");
                    self.buf.clear();
                    return (echo, Fed::Cancel);
                }
                0x04 if self.buf.is_empty() => {
                    echo.extend_from_slice(b"\r\n");
                    return (echo, Fed::Cancel);
                }
                0x7f | 0x08 => {
                    // Remove one character, not one byte.
                    let mut removed = false;
                    while let Some(last) = self.buf.pop() {
                        removed = true;
                        if last & 0xC0 != 0x80 {
                            break;
                        }
                    }
                    if removed && self.echo {
                        echo.extend_from_slice(b"\x08 \x08");
                    }
                }
                0x15 => {
                    let chars = String::from_utf8_lossy(&self.buf).chars().count();
                    self.buf.clear();
                    if self.echo {
                        for _ in 0..chars {
                            echo.extend_from_slice(b"\x08 \x08");
                        }
                    }
                }
                b if b < 0x20 => {}
                b => {
                    self.buf.push(b);
                    if self.echo {
                        echo.push(b);
                    }
                }
            }
        }
        (echo, Fed::Pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_all(r: &mut LineReader, s: &[u8]) -> (Vec<u8>, Fed) {
        r.feed(s)
    }

    #[test]
    fn a_typed_line_comes_back_and_is_echoed_when_asked() {
        let mut r = LineReader::new(true);
        assert_eq!(type_all(&mut r, b"ye"), (b"ye".to_vec(), Fed::Pending));
        assert_eq!(
            type_all(&mut r, b"s\r"),
            (b"s\r\n".to_vec(), Fed::Line("yes".into()))
        );
    }

    #[test]
    fn secrets_are_never_echoed() {
        let mut r = LineReader::new(false);
        let (echo, fed) = type_all(&mut r, b"hunter2");
        assert!(echo.is_empty() && fed == Fed::Pending);
        let (echo, fed) = type_all(&mut r, b"\x7f\r");
        assert_eq!(echo, b"\r\n");
        assert_eq!(fed, Fed::Line("hunter".into()));
    }

    #[test]
    fn backspace_removes_a_whole_character_and_ctrl_u_the_line() {
        let mut r = LineReader::new(true);
        type_all(&mut r, "aй".as_bytes());
        let (echo, _) = type_all(&mut r, b"\x7f");
        assert_eq!(echo, b"\x08 \x08");
        assert_eq!(type_all(&mut r, b"\r").1, Fed::Line("a".into()));
        type_all(&mut r, b"abc");
        let (echo, _) = type_all(&mut r, b"\x15");
        assert_eq!(echo, b"\x08 \x08".repeat(3));
        assert_eq!(type_all(&mut r, b"\r").1, Fed::Line(String::new()));
    }

    #[test]
    fn arrow_keys_and_other_escape_sequences_are_ignored() {
        let mut r = LineReader::new(true);
        let (echo, fed) = type_all(&mut r, b"a\x1b[Ab\x1bOPc\x1b[3~d\r");
        assert_eq!(fed, Fed::Line("abcd".into()));
        assert_eq!(echo, b"abcd\r\n");
    }

    #[test]
    fn ctrl_c_cancels_and_ctrl_d_only_on_an_empty_line() {
        let mut r = LineReader::new(false);
        assert_eq!(type_all(&mut r, b"x\x03").1, Fed::Cancel);
        let mut r = LineReader::new(false);
        assert_eq!(type_all(&mut r, b"\x04").1, Fed::Cancel);
        let mut r = LineReader::new(false);
        assert_eq!(type_all(&mut r, b"x\x04").1, Fed::Pending);
    }
}
