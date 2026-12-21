//! Window pieces: the terminal widget, keyboard/mouse encoding, selection and paste protection.

#![cfg_attr(test, allow(clippy::expect_used))]

mod boxdraw;
pub mod input;
pub mod keymap;
mod metrics;
pub mod paste_guard;
pub mod selection;
mod view;
pub mod workspace;

pub use keymap::{Bindings, Chord, Command};
pub use metrics::CellMetrics;
pub use selection::Selection;
pub use view::{Message, TerminalView};
