//! A two-way byte stream with a terminal size: what every kind of session boils down to.

use std::io;
use std::path::PathBuf;

/// A connection a terminal can sit on: a local PTY, an SSH channel, a serial port, a telnet
/// socket. The emulator and the window do not care which.
///
/// Methods take `&self` so the reader thread and the UI can use one transport at once.
pub trait Transport: Send + Sync {
    /// Blocks until bytes arrive. `Ok(0)` means the connection ended.
    fn read(&self, buf: &mut [u8]) -> io::Result<usize>;

    /// Sends bytes (keystrokes, pasted text) to the other side.
    fn write_all(&self, data: &[u8]) -> io::Result<()>;

    /// Tells the other side the terminal is now `cols` x `rows`.
    fn resize(&self, cols: u16, rows: u16) -> io::Result<()>;

    /// Ends the connection. Must be safe to call twice and from `Drop`.
    fn close(&self);

    /// Exit status once the connection has ended and one exists (a local process).
    fn exit_code(&self) -> Option<u32> {
        None
    }

    /// The process on this computer the terminal belongs to, when there is one.
    fn process_id(&self) -> Option<u32> {
        None
    }

    /// The working directory of the far side, when it is known (a local shell).
    fn cwd(&self) -> Option<PathBuf> {
        None
    }

    /// The concrete transport, for features only some kinds have (SFTP on SSH). Kinds that have
    /// such features return `Some(self)`.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
}
