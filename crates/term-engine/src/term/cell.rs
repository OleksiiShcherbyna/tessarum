use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::grid::{self, GridCell, Packed, Text};
use crate::index::Column;
use crate::vte::ansi::{Color, Hyperlink as VteHyperlink, NamedColor};
use bitflags::bitflags;

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Flags: u16 {
        const INVERSE                   = 0b0000_0000_0000_0001;
        const BOLD                      = 0b0000_0000_0000_0010;
        const ITALIC                    = 0b0000_0000_0000_0100;
        const BOLD_ITALIC               = 0b0000_0000_0000_0110;
        const UNDERLINE                 = 0b0000_0000_0000_1000;
        const WRAPLINE                  = 0b0000_0000_0001_0000;
        const WIDE_CHAR                 = 0b0000_0000_0010_0000;
        const WIDE_CHAR_SPACER          = 0b0000_0000_0100_0000;
        const DIM                       = 0b0000_0000_1000_0000;
        const DIM_BOLD                  = 0b0000_0000_1000_0010;
        const HIDDEN                    = 0b0000_0001_0000_0000;
        const STRIKEOUT                 = 0b0000_0010_0000_0000;
        const LEADING_WIDE_CHAR_SPACER  = 0b0000_0100_0000_0000;
        const DOUBLE_UNDERLINE          = 0b0000_1000_0000_0000;
        const UNDERCURL                 = 0b0001_0000_0000_0000;
        const DOTTED_UNDERLINE          = 0b0010_0000_0000_0000;
        const DASHED_UNDERLINE          = 0b0100_0000_0000_0000;
        const ALL_UNDERLINES            = Self::UNDERLINE.bits() | Self::DOUBLE_UNDERLINE.bits()
                                        | Self::UNDERCURL.bits() | Self::DOTTED_UNDERLINE.bits()
                                        | Self::DASHED_UNDERLINE.bits();
    }
}

/// The most zero-width characters one cell holds.
pub const MAX_ZEROWIDTH: usize = 32;

/// Counter for hyperlinks without explicit ID.
static HYPERLINK_ID_SUFFIX: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hyperlink {
    inner: Arc<HyperlinkInner>,
}

impl Hyperlink {
    pub fn new<T: ToString>(id: Option<T>, uri: String) -> Self {
        let inner = Arc::new(HyperlinkInner::new(id, uri));
        Self { inner }
    }

    pub fn id(&self) -> &str {
        &self.inner.id
    }

    pub fn uri(&self) -> &str {
        &self.inner.uri
    }
}

impl From<VteHyperlink> for Hyperlink {
    fn from(value: VteHyperlink) -> Self {
        Self::new(value.id, value.uri)
    }
}

impl From<Hyperlink> for VteHyperlink {
    fn from(val: Hyperlink) -> Self {
        VteHyperlink {
            id: Some(val.id().to_owned()),
            uri: val.uri().to_owned(),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct HyperlinkInner {
    /// Identifier for the given hyperlink.
    id: String,

    /// Resource identifier of the hyperlink.
    uri: String,
}

impl HyperlinkInner {
    pub fn new<T: ToString>(id: Option<T>, uri: String) -> Self {
        let id = match id {
            Some(id) => id.to_string(),
            None => {
                let mut id = HYPERLINK_ID_SUFFIX
                    .fetch_add(1, Ordering::Relaxed)
                    .to_string();
                id.push_str("_alacritty");
                id
            }
        };

        Self { id, uri }
    }
}

/// Trait for determining if a reset should be performed.
pub trait ResetDiscriminant<T> {
    /// Value based on which equality for the reset will be determined.
    fn discriminant(&self) -> T;
}

impl<T: Copy> ResetDiscriminant<T> for T {
    fn discriminant(&self) -> T {
        *self
    }
}

impl ResetDiscriminant<Color> for Cell {
    fn discriminant(&self) -> Color {
        self.bg
    }
}

/// Dynamically allocated cell content.
///
/// This storage is reserved for cell attributes which are rarely set. This allows reducing the
/// allocation required ahead of time for every cell, with some additional overhead when the extra
/// storage is actually required.
#[derive(Default, Debug, Clone, Eq, PartialEq)]
pub struct CellExtra {
    zerowidth: Vec<char>,
    underline_color: Option<Color>,
    hyperlink: Option<Hyperlink>,
}

/// Content and attributes of a single cell in the terminal grid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
    pub extra: Option<Arc<CellExtra>>,
}

impl Default for Cell {
    #[inline]
    fn default() -> Cell {
        Cell {
            c: ' ',
            bg: Color::Named(NamedColor::Background),
            fg: Color::Named(NamedColor::Foreground),
            flags: Flags::empty(),
            extra: None,
        }
    }
}

impl Cell {
    /// Zerowidth characters stored in this cell.
    #[inline]
    pub fn zerowidth(&self) -> Option<&[char]> {
        self.extra.as_ref().map(|extra| extra.zerowidth.as_slice())
    }

    /// Write a new zerowidth character to this cell.
    #[inline]
    pub fn push_zerowidth(&mut self, character: char) {
        // No writing system stacks anywhere near this many marks; without a limit a stream of
        // them grows one cell until the memory is gone.
        if self.zerowidth().is_some_and(|z| z.len() >= MAX_ZEROWIDTH) {
            return;
        }
        let extra = self.extra.get_or_insert(Default::default());
        Arc::make_mut(extra).zerowidth.push(character);
    }

    /// Remove all wide char data from a cell.
    #[inline(never)]
    pub fn clear_wide(&mut self) {
        self.flags.remove(Flags::WIDE_CHAR);
        if let Some(extra) = self.extra.as_mut() {
            Arc::make_mut(extra).zerowidth = Vec::new();
        }
        self.c = ' ';
    }

    /// Set underline color on the cell.
    pub fn set_underline_color(&mut self, color: Option<Color>) {
        // If we reset color and we don't have zerowidth we should drop extra storage.
        if color.is_none()
            && self
                .extra
                .as_ref()
                .is_none_or(|extra| extra.zerowidth.is_empty() && extra.hyperlink.is_none())
        {
            self.extra = None;
        } else {
            let extra = self.extra.get_or_insert(Default::default());
            Arc::make_mut(extra).underline_color = color;
        }
    }

    /// Underline color stored in this cell.
    #[inline]
    pub fn underline_color(&self) -> Option<Color> {
        self.extra.as_ref()?.underline_color
    }

    /// Set hyperlink.
    pub fn set_hyperlink(&mut self, hyperlink: Option<Hyperlink>) {
        let should_drop = hyperlink.is_none()
            && self
                .extra
                .as_ref()
                .is_none_or(|extra| extra.zerowidth.is_empty() && extra.underline_color.is_none());

        if should_drop {
            self.extra = None;
        } else {
            let extra = self.extra.get_or_insert(Default::default());
            Arc::make_mut(extra).hyperlink = hyperlink;
        }
    }

    /// Hyperlink stored in this cell.
    #[inline]
    pub fn hyperlink(&self) -> Option<Hyperlink> {
        self.extra.as_ref()?.hyperlink.clone()
    }
}

static BLANK: Cell = Cell {
    c: ' ',
    fg: Color::Named(NamedColor::Foreground),
    bg: Color::Named(NamedColor::Background),
    flags: Flags::empty(),
    extra: None,
};

/// Code points below this are shared plain cells of text lines in the history.
const BLANK_CELL: Cell = Cell {
    c: ' ',
    fg: Color::Named(NamedColor::Foreground),
    bg: Color::Named(NamedColor::Background),
    flags: Flags::empty(),
    extra: None,
};

/// Styles of the packed lines. A line with one that does not fit is not packed.
const STYLES: usize = 1024;
/// Most tables of shared cells (6 KB each) made for styled text.
const PAGES: usize = 4096;

/// The shared cells of one style: tables of 256 code points, made when first needed.
struct StyleCells {
    fg: Color,
    bg: Color,
    flags: Flags,
    pages: [OnceLock<Box<[Cell]>>; 256],
}

impl StyleCells {
    fn new(fg: Color, bg: Color, flags: Flags) -> Box<Self> {
        Box::new(StyleCells {
            fg,
            bg,
            flags,
            pages: [const { OnceLock::new() }; 256],
        })
    }

    fn page(&self, high: u16) -> &[Cell] {
        self.pages[usize::from(high)].get_or_init(|| {
            (0..256u32)
                .map(|low| Cell {
                    c: char::from_u32(u32::from(high) << 8 | low).unwrap_or(' '),
                    fg: self.fg,
                    bg: self.bg,
                    flags: self.flags,
                    extra: None,
                })
                .collect()
        })
    }
}

static SHARED: [OnceLock<Box<StyleCells>>; STYLES] = [const { OnceLock::new() }; STYLES];

/// Style 0: the default one.
fn default_cells() -> &'static StyleCells {
    SHARED[0].get_or_init(|| {
        StyleCells::new(
            Color::Named(NamedColor::Foreground),
            Color::Named(NamedColor::Background),
            Flags::empty(),
        )
    })
}

fn shared_cell(style: u16, code: u16) -> &'static Cell {
    let cells = if style == 0 {
        Some(default_cells())
    } else {
        SHARED[usize::from(style)].get().map(|b| &**b)
    };
    // A number is only ever handed out after its cells are made.
    cells.map_or(&BLANK_CELL, |c| {
        &c.page(code >> 8)[usize::from(code & 0xFF)]
    })
}

fn color_key(color: Color) -> u32 {
    match color {
        Color::Named(n) => n as u32,
        Color::Spec(rgb) => {
            1 << 24 | u32::from(rgb.r) << 16 | u32::from(rgb.g) << 8 | u32::from(rgb.b)
        }
        Color::Indexed(i) => 2 << 24 | u32::from(i),
    }
}

/// The text and the styles of a line being packed.
type Scratch = (Vec<u16>, Vec<(u16, u16)>);

/// The number of a style; `None` when the table is full and it is not in it.
fn style_number(fg: Color, bg: Color, flags: Flags) -> Option<u16> {
    static KNOWN: Mutex<Option<HashMap<StyleKey, u16>>> = Mutex::new(None);
    let key = (color_key(fg), color_key(bg), flags.bits());
    let plain = default_cells();
    if key == (color_key(plain.fg), color_key(plain.bg), 0) {
        return Some(0);
    }
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_with(|| {
        // Numbers 1 and 2 are the two halves of a wide character in the default style.
        let (fg, bg) = (plain.fg, plain.bg);
        [(1, Flags::WIDE_CHAR), (2, Flags::WIDE_CHAR_SPACER)]
            .into_iter()
            .map(|(number, flags)| {
                SHARED[usize::from(number)].get_or_init(|| StyleCells::new(fg, bg, flags));
                ((color_key(fg), color_key(bg), flags.bits()), number)
            })
            .collect::<HashMap<_, _>>()
    });
    if let Some(number) = known.get(&key) {
        return Some(*number);
    }
    let number = known.len() + 1;
    if number >= STYLES {
        return None;
    }
    SHARED[number].get_or_init(|| StyleCells::new(fg, bg, flags));
    known.insert(key, number as u16);
    Some(number as u16)
}

/// Makes the table a code of a style is read from; `false` when there are too many already.
fn prepare(style: u16, high: u16) -> bool {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    // Plain text has 256 tables a style at most and needs no limit.
    if style <= 2 {
        return true;
    }
    let Some(cells) = SHARED[usize::from(style)].get() else {
        return false;
    };
    if cells.pages[usize::from(high)].get().is_some() {
        return true;
    }
    if MADE.fetch_add(1, Ordering::Relaxed) >= PAGES {
        return false;
    }
    cells.page(high);
    true
}

/// A line without emoji of the upper planes, links or combining marks, packed.
fn pack_cells(cells: &[Cell], line: &mut Packed) -> bool {
    thread_local! {
        static SCRATCH: RefCell<Scratch> = RefCell::default();
    }
    SCRATCH.with_borrow_mut(|(codes, runs)| {
        codes.clear();
        runs.clear();
        let filled = collect_cells(cells, codes, runs).is_some();
        if filled {
            line.fill(Text::Codes(codes), runs);
        }
        filled
    })
}

fn collect_cells(cells: &[Cell], codes: &mut Vec<u16>, runs: &mut Vec<(u16, u16)>) -> Option<()> {
    let mut last: Option<(&Cell, u16)> = None;
    for cell in cells {
        if cell.extra.is_some() {
            return None;
        }
        let code = u16::try_from(u32::from(cell.c)).ok()?;
        let style = match last {
            Some((same, style))
                if same.fg == cell.fg && same.bg == cell.bg && same.flags == cell.flags =>
            {
                // The same style and table as the cell before needs no looking up.
                if u32::from(same.c) >> 8 != u32::from(code >> 8) && !prepare(style, code >> 8) {
                    return None;
                }
                style
            }
            _ => {
                let style = style_number(cell.fg, cell.bg, cell.flags)?;
                if !prepare(style, code >> 8) {
                    return None;
                }
                style
            }
        };
        last = Some((cell, style));
        codes.push(code);
        end_run(runs, style, codes.len());
    }
    Some(())
}

/// Says that the cells up to `len` are of `style`.
#[inline]
fn end_run(runs: &mut Vec<(u16, u16)>, style: u16, len: usize) {
    let end = u16::try_from(len).unwrap_or(u16::MAX);
    match runs.last_mut() {
        Some(run) if run.0 == style => run.1 = end,
        _ => runs.push((style, end)),
    }
}

/// Styles a builder remembers, so that the shared table is not asked (and locked) each time.
const REMEMBERED: usize = 256;

type StyleKey = (u32, u32, u16);

/// Puts together a line for the history straight from text and its style, without making cells
/// first. One is used for line after line.
#[derive(Debug)]
pub struct LineBuilder {
    codes: Vec<u16>,
    runs: Vec<(u16, u16)>,
    known: Box<[Option<(StyleKey, u16)>; REMEMBERED]>,
}

impl Default for LineBuilder {
    fn default() -> Self {
        LineBuilder {
            codes: Vec::new(),
            runs: Vec::new(),
            known: Box::new([None; REMEMBERED]),
        }
    }
}

impl LineBuilder {
    /// Starts an empty line.
    pub fn clear(&mut self) {
        self.codes.clear();
        self.runs.clear();
    }

    fn style(&mut self, fg: Color, bg: Color, flags: Flags) -> Option<u16> {
        let key = (color_key(fg), color_key(bg), flags.bits());
        let mixed =
            (key.0 ^ key.1.rotate_left(13) ^ u32::from(key.2) << 7).wrapping_mul(0x9E37_79B1);
        let slot = &mut self.known[(mixed >> 24) as usize % REMEMBERED];
        match slot {
            Some((same, number)) if *same == key => Some(*number),
            _ => {
                let number = style_number(fg, bg, flags)?;
                *slot = Some((key, number));
                Some(number)
            }
        }
    }

    /// Adds printable ASCII text. `false` (and nothing added) when the style has no number.
    #[must_use]
    pub fn ascii(&mut self, fg: Color, bg: Color, flags: Flags, text: &[u8]) -> bool {
        let Some(style) = self.style(fg, bg, flags).filter(|s| prepare(*s, 0)) else {
            return false;
        };
        self.codes.extend(text.iter().map(|b| u16::from(*b)));
        if !text.is_empty() {
            end_run(&mut self.runs, style, self.codes.len());
        }
        true
    }

    /// Adds one character of the basic plane, `wide` when it takes two cells. `false` (and
    /// nothing added) when it cannot be packed.
    #[must_use]
    pub fn glyph(&mut self, fg: Color, bg: Color, flags: Flags, c: char, wide: bool) -> bool {
        let Ok(code) = u16::try_from(u32::from(c)) else {
            return false;
        };
        let first = if wide {
            flags | Flags::WIDE_CHAR
        } else {
            flags
        };
        let Some(style) = self.style(fg, bg, first).filter(|s| prepare(*s, code >> 8)) else {
            return false;
        };
        let spacer = if wide {
            let flags = flags | Flags::WIDE_CHAR_SPACER;
            match self.style(fg, bg, flags).filter(|s| prepare(*s, 0)) {
                Some(spacer) => Some(spacer),
                None => return false,
            }
        } else {
            None
        };
        self.codes.push(code);
        end_run(&mut self.runs, style, self.codes.len());
        if let Some(spacer) = spacer {
            self.codes.push(0x20);
            end_run(&mut self.runs, spacer, self.codes.len());
        }
        true
    }

    /// Fills the line with text of the default style given as code points of the basic plane,
    /// each wide character followed by 0xFFFF for its second half.
    pub fn plain_with_wide(&mut self, codes: &[u16]) {
        self.clear();
        // Registers the two styles of wide characters on the first use.
        let plain = default_cells();
        let _ = style_number(plain.fg, plain.bg, Flags::WIDE_CHAR);
        for (i, &code) in codes.iter().enumerate() {
            let (style, code) = if code == 0xFFFF {
                (2, 0x20)
            } else if codes.get(i + 1) == Some(&0xFFFF) {
                (1, code)
            } else {
                (0, code)
            };
            self.codes.push(code);
            end_run(&mut self.runs, style, self.codes.len());
        }
    }

    /// Drops the untouched cells at the end, which a line does not keep.
    pub fn trim_blanks(&mut self) {
        while self.codes.last() == Some(&0x20) && self.runs.last().is_some_and(|r| r.0 == 0) {
            self.codes.pop();
            let len = self.codes.len();
            let start = self.runs.len().checked_sub(2).map_or(0, |i| self.runs[i].1);
            if len <= usize::from(start) {
                self.runs.pop();
            } else if let Some(run) = self.runs.last_mut() {
                run.1 -= 1;
            }
        }
    }

    /// The line so far as cells, for when the rest of it cannot be packed.
    pub fn cells(&self, out: &mut Vec<Cell>) {
        let mut at = 0;
        for &(style, end) in &self.runs {
            let end = usize::from(end);
            out.extend(
                self.codes[at..end]
                    .iter()
                    .map(|&code| shared_cell(style, code).clone()),
            );
            at = end;
        }
    }

    pub(crate) fn line(&self) -> (Text<'_>, &[(u16, u16)]) {
        (Text::Codes(&self.codes), &self.runs)
    }
}

impl GridCell for Cell {
    #[inline]
    fn packed_at(line: &Packed, at: usize) -> &'static Self {
        shared_cell(line.style(at), line.code(at))
    }

    #[inline]
    fn pack_into(cells: &[Self], line: &mut Packed) -> bool {
        pack_cells(cells, line)
    }

    #[inline]
    fn blank() -> &'static Self {
        &BLANK
    }

    #[inline]
    fn extend_copy(dst: &mut Vec<Self>, src: &[Self]) {
        // Most cells carry no extra data; copying those is plain field moves, which the compiler
        // can vectorise, unlike a clone that has to look at a shared pointer in every cell.
        dst.extend(src.iter().map(|c| match c.extra {
            None => Cell {
                c: c.c,
                fg: c.fg,
                bg: c.bg,
                flags: c.flags,
                extra: None,
            },
            Some(_) => c.clone(),
        }));
    }

    #[inline]
    fn is_blank(&self) -> bool {
        self.c == ' '
            && self.flags.is_empty()
            && self.extra.is_none()
            && self.bg == Color::Named(NamedColor::Background)
            && self.fg == Color::Named(NamedColor::Foreground)
    }

    #[inline]
    fn is_empty(&self) -> bool {
        (self.c == ' ' || self.c == '\t')
            && self.bg == Color::Named(NamedColor::Background)
            && self.fg == Color::Named(NamedColor::Foreground)
            && !self.flags.intersects(
                Flags::INVERSE
                    | Flags::ALL_UNDERLINES
                    | Flags::STRIKEOUT
                    | Flags::WRAPLINE
                    | Flags::WIDE_CHAR_SPACER
                    | Flags::LEADING_WIDE_CHAR_SPACER,
            )
            && self.extra.as_ref().map(|extra| extra.zerowidth.is_empty()) != Some(false)
    }

    #[inline]
    fn flags(&self) -> &Flags {
        &self.flags
    }

    #[inline]
    fn flags_mut(&mut self) -> &mut Flags {
        &mut self.flags
    }

    #[inline]
    fn reset(&mut self, template: &Self) {
        *self = Cell {
            bg: template.bg,
            ..Cell::default()
        };
    }
}

impl From<Color> for Cell {
    #[inline]
    fn from(color: Color) -> Self {
        Self {
            bg: color,
            ..Cell::default()
        }
    }
}

/// Get the length of occupied cells in a line.
pub trait LineLength {
    /// Calculate the occupied line length.
    fn line_length(&self) -> Column;
}

impl LineLength for grid::Row<Cell> {
    fn line_length(&self) -> Column {
        let mut length = Column(0);

        // A line of plain text: the length is up to the last character that is not a space.
        if let Some(length) = self.plain_length() {
            return Column(length);
        }
        // A line of the history may hold fewer cells than the screen is wide.
        let Some(last) = self.last() else {
            return length;
        };
        if last.flags.contains(Flags::WRAPLINE) {
            return Column(self.len());
        }

        for (index, cell) in (0..self.len()).rev().map(|i| &self[Column(i)]).enumerate() {
            if cell.c != ' '
                || cell.extra.as_ref().map(|extra| extra.zerowidth.is_empty()) == Some(false)
            {
                length = Column(self.len() - index);
                break;
            }
        }

        length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::mem;

    use crate::grid::Row;
    use crate::index::Column;

    #[test]
    fn cell_size_is_below_cap() {
        // Expected cell size on 64-bit architectures.
        const EXPECTED_CELL_SIZE: usize = 24;

        // Ensure that cell size isn't growing by accident.
        assert!(mem::size_of::<Cell>() <= EXPECTED_CELL_SIZE);
    }

    #[test]
    fn line_length_works() {
        let mut row = Row::<Cell>::new(10);
        row[Column(5)].c = 'a';

        assert_eq!(row.line_length(), Column(6));
    }

    #[test]
    fn line_length_works_with_wrapline() {
        let mut row = Row::<Cell>::new(10);
        row[Column(9)].flags.insert(super::Flags::WRAPLINE);

        assert_eq!(row.line_length(), Column(10));
    }
}
