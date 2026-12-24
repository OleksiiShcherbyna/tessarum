//! Window pieces: the terminal widget, keyboard/mouse encoding, selection and paste protection.

#![cfg_attr(test, allow(clippy::expect_used))]

mod boxdraw;
mod gutter;
mod ime;
pub mod input;
pub mod keymap;
mod metrics;
pub mod paste_guard;
pub mod selection;
mod view;
pub use gutter::{Gutter, Pressed};
pub use ime::ImeInput;
pub mod workspace;

pub use keymap::{Bindings, Chord, Command};
pub use metrics::CellMetrics;
pub use selection::Selection;
pub use view::{Message, TerminalView};
