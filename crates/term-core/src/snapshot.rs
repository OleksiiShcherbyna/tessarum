//! A copy of what is on screen, with colors already resolved. The UI draws from this and never
//! touches the emulator.

use crate::palette::Rgb;

/// A style of underline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Underline {
    /// Not underlined.
    #[default]
    None,
    /// One line.
    Single,
    /// Two lines.
    Double,
    /// A wave, as editors mark errors.
    Curly,
    /// Dots.
    Dotted,
    /// Dashes.
    Dashed,
}

/// Text attributes of a cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attrs {
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// How it is underlined.
    pub underline: Underline,
    /// The underline's own colour; without one it takes the colour of the text.
    pub underline_color: Option<Rgb>,
    /// Struck through.
    pub strikeout: bool,
    /// First half of a double-width character.
    pub wide: bool,
    /// Second half of a double-width character: draw nothing.
    pub spacer: bool,
}

/// One character cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The character (a space when empty or hidden).
    pub ch: char,
    /// Foreground, after inverse/dim/bold-bright.
    pub fg: Rgb,
    /// Background, after inverse.
    pub bg: Rgb,
    /// Attributes.
    pub attrs: Attrs,
}

/// Cursor shape requested by the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    /// Filled cell.
    Block,
    /// Line under the cell.
    Underline,
    /// Line at the left edge of the cell.
    Beam,
    /// Outline only.
    HollowBlock,
}

/// A visible cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// Zero-based column.
    pub col: usize,
    /// Zero-based row in the visible screen.
    pub row: usize,
    /// Shape.
    pub shape: CursorShape,
}

/// Terminal modes the UI needs to know about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modes {
    /// Alternate screen is active (vim, htop, tmux).
    pub alt_screen: bool,
    /// The program asked to be told when it gains and loses focus (`ESC [I`, `ESC [O`).
    pub focus_events: bool,
    /// Pasted text must be wrapped in `ESC [200~` ... `ESC [201~`.
    pub bracketed_paste: bool,
    /// Arrow keys send `ESC O x` instead of `ESC [ x`.
    pub app_cursor: bool,
    /// The program wants mouse events.
    pub mouse_report: bool,
    /// Mouse events use the SGR encoding.
    pub sgr_mouse: bool,
    /// Wheel scrolls become arrow keys on the alternate screen.
    pub alternate_scroll: bool,
    /// Kitty keyboard protocol: Esc and combinations with Ctrl and Alt are told apart.
    pub kitty_disambiguate: bool,
    /// Kitty keyboard protocol: every key comes as an escape sequence.
    pub kitty_all_keys: bool,
}

/// The visible screen.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Columns.
    pub cols: usize,
    /// Rows.
    pub rows: usize,
    /// `rows * cols` cells, row by row.
    pub cells: Vec<Cell>,
    /// Marks that belong to a cell's character (accents, the breve of a decomposed `й`, emoji
    /// joiners), by the index of the cell, in order. Kept aside: hardly any cell has one.
    pub marks: Vec<(usize, Box<str>)>,
    /// The cursor, if it is visible.
    pub cursor: Option<Cursor>,
    /// Lines the view is scrolled back (0 = bottom).
    pub display_offset: usize,
    /// Lines of scrollback stored.
    pub history: usize,
    /// Default background, for the area around the grid.
    pub background: Rgb,
    /// Modes.
    pub modes: Modes,
    /// Pictures that are at least partly in view.
    pub images: Vec<crate::graphics::ImageSpot>,
}

impl Snapshot {
    /// The cell at `row`, `col`.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        (row < self.rows && col < self.cols).then(|| &self.cells[row * self.cols + col])
    }

    /// The marks on the cell at `index`; empty for nearly all.
    pub fn marks_at(&self, index: usize) -> &str {
        self.marks
            .binary_search_by_key(&index, |(i, _)| *i)
            .ok()
            .map_or("", |at| &self.marks[at].1)
    }

    /// The text of one row, without trailing spaces.
    pub fn row_text(&self, row: usize) -> String {
        let mut s = String::new();
        for col in 0..self.cols {
            if let Some(c) = self.cell(row, col).filter(|c| !c.attrs.spacer) {
                s.push(c.ch);
                s.push_str(self.marks_at(row * self.cols + col));
            }
        }
        s.truncate(s.trim_end().len());
        s
    }

    /// The whole screen as text, rows joined by newlines.
    pub fn text(&self) -> String {
        (0..self.rows)
            .map(|r| self.row_text(r))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
