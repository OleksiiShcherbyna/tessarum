//! Sessions, PTY, terminal emulation, scrollback and search. Knows nothing about the UI.
//!
//! A [`Session`] starts a program on a pseudo-terminal, feeds its output to the
//! `alacritty_terminal` emulator and hands out [`Snapshot`]s of the screen to draw.

mod cast;
mod error;
mod graphics;
mod highlight;
mod integrate;
mod keep;
mod link;
mod listening;
mod local;
mod notify;
mod palette;
mod pipe;
mod progress;
mod record;
mod session;
mod shell;
mod snapshot;

pub use cast::{Cast, Replay};
pub use error::{Error, Result};
pub use graphics::{Image, ImageSpot, Placement};
pub use highlight::{Highlighter, MAX_PATTERN, MAX_RULES, RuleSpec, mark_messages};
pub use integrate::{Integration, remote_shell_command, shell_integration};
pub use link::is_safe as link_is_safe;
pub use listening::{any_children, listening_ports};
pub use local::{LocalConfig, LocalModule, LocalPty};
pub use notify::Note;
pub use palette::{Palette, Rgb};
pub use progress::Progress as ProgressReport;
pub use session::{
    CommandBlock, MAX_MATCHES, Match, SearchOptions, Session, SessionConfig, SessionEvent,
    ZmodemEvent,
};
pub use shell::{Block as MarkedBlock, Mark, Scanner as MarkScanner};
pub use snapshot::{Attrs, Cell, Cursor, CursorShape, Modes, Snapshot, Underline};
