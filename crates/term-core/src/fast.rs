//! A fast road for plain text. Most of what a terminal prints is runs of ordinary letters, and
//! the emulator's general path pays for the full machinery on each one (width lookup, wrap and
//! insert checks, character set, a copy of the cursor's style). Here a run is written into the
//! line of cells in one go, and everything else goes to the usual parser untouched.
//!
//! The run is only taken when it is certain to come out exactly as the general path would make
//! it: the parser is between sequences, no synchronized update is holding output back, no
//! special character set is active, the text is not being inserted, and the cells to write over
//! are plain. A test compares the two roads cell by cell on random streams.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, GridCell};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags, LineBuilder};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Attr, CharsetIndex, Color, Handler, NamedColor, Processor, Rgb, StandardCharset,
};

/// Where the parser is in the stream, as far as the fast road needs to know. It errs on the side
/// of "inside a sequence", where nothing is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pos {
    Ground,
    /// After `ESC`.
    Esc,
    /// Inside `ESC [ ...`.
    Csi,
    /// Inside an operating system command (ends with BEL or `ESC \`).
    Osc,
    /// Inside another string (device control and the like; ends with `ESC \`).
    Str,
}

/// Follows the stream and writes plain runs itself.
#[derive(Debug)]
pub struct Fast {
    pos: Pos,
    /// Continuation bytes still owed to a character the parser has begun.
    need: u8,
    /// The start of a character cut off by the end of a read, kept until the rest arrives. The
    /// parser is never given half a character: it loses a byte after one.
    carry: Vec<u8>,
    /// Lines found by the scan for a flood: where each starts and ends, and whether it has
    /// colour or style sequences inside.
    lines: Vec<Scanned>,
    /// The text of the lines without sequences, one after another, ready for the history.
    text: Vec<u16>,
    /// What the lines with sequences are made of, in order, so that each sequence is read once.
    ops: Vec<Op>,
    /// A line with a style on its way into the history.
    builder: LineBuilder,
    /// The same as cells, for a line that cannot be packed.
    cells: Vec<Cell>,
    /// The last character written directly, which the parser has not heard of. It needs it
    /// for `CSI b`, which repeats the character printed last.
    unheard: Option<char>,
}

impl Default for Fast {
    fn default() -> Self {
        Self::new()
    }
}

impl Fast {
    /// At the start of a stream.
    pub fn new() -> Self {
        Self {
            pos: Pos::Ground,
            need: 0,
            carry: Vec::new(),
            lines: Vec::new(),
            text: Vec::new(),
            ops: Vec::new(),
            builder: LineBuilder::default(),
            cells: Vec::new(),
            unheard: None,
        }
    }

    fn step(&mut self, b: u8) {
        self.need = match b {
            0xc0..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            0x80..=0xbf => self.need.saturating_sub(1),
            _ => 0,
        };
        self.pos = match (self.pos, b) {
            (_, 0x18 | 0x1a) => Pos::Ground,
            (Pos::Ground, 0x1b) => Pos::Esc,
            (Pos::Ground, _) => Pos::Ground,
            (Pos::Esc, b'[') => Pos::Csi,
            (Pos::Esc, b']') => Pos::Osc,
            (Pos::Esc, b'P' | b'X' | b'^' | b'_') => Pos::Str,
            (Pos::Esc, 0x1b) => Pos::Esc,
            // Intermediate bytes and controls keep the escape open; a final byte closes it.
            (Pos::Esc, 0x00..=0x2f) => Pos::Esc,
            // The parser skips these after `ESC` and goes on waiting for the final byte.
            (Pos::Esc, 0x7f..=0xff) => Pos::Esc,
            (Pos::Esc, _) => Pos::Ground,
            (Pos::Csi, 0x1b) => Pos::Esc,
            (Pos::Csi, 0x40..=0x7e) => Pos::Ground,
            (Pos::Csi, _) => Pos::Csi,
            (Pos::Osc, 0x07) => Pos::Ground,
            (Pos::Osc, 0x1b) | (Pos::Str, 0x1b) => Pos::Esc,
            (p @ (Pos::Osc | Pos::Str), _) => p,
        };
    }

    /// Feeds `bytes` to the terminal: plain runs directly, the rest through `parser`.
    pub fn advance<L: EventListener>(
        &mut self,
        parser: &mut Processor,
        term: &mut Term<L>,
        bytes: &[u8],
    ) {
        if self.carry.is_empty() {
            self.advance_whole(parser, term, bytes);
        } else {
            let mut joined = std::mem::take(&mut self.carry);
            joined.extend_from_slice(bytes);
            self.advance_whole(parser, term, &joined);
        }
    }

    /// Like [`advance`](Self::advance), after the carried bytes are put in front.
    fn advance_whole<L: EventListener>(
        &mut self,
        parser: &mut Processor,
        term: &mut Term<L>,
        bytes: &[u8],
    ) {
        let tail = cut_off_tail(bytes);
        let (body, tail) = bytes.split_at(bytes.len() - tail);
        self.advance_now(parser, term, body);
        if tail.is_empty() {
            return;
        }
        if self.pos == Pos::Ground {
            self.carry.extend_from_slice(tail);
        } else {
            // Inside a string the bytes are only collected: no need to wait for the rest.
            self.advance_now(parser, term, tail);
        }
    }

    fn advance_now<L: EventListener>(
        &mut self,
        parser: &mut Processor,
        term: &mut Term<L>,
        bytes: &[u8],
    ) {
        let n = bytes.len();
        let mut i = 0;
        let mut pending = 0; // bytes[pending..i] wait to go to the parser
        // Whether a direct write is allowed; only the parser can change it, so it is looked at
        // again after the parser has been given something.
        let mut ok: Option<bool> = None;
        // Where the last scan for a flood gave up: looking again before that finds no more.
        let mut scanned = 0;
        while i < n {
            if self.pos == Pos::Ground {
                // A complete colour/style sequence is applied directly.
                if self.need == 0
                    && let Some(body) = sgr_at(bytes, i)
                {
                    if pending < i {
                        self.pass(parser, term, &bytes[pending..i]);
                        pending = i;
                        ok = None;
                    }
                    if *ok.get_or_insert_with(|| ready(parser, term)) {
                        // It may be the start of a flood of coloured lines.
                        if i >= scanned {
                            match self.flood(term, bytes, i) {
                                Ok(next) => {
                                    i = next;
                                    pending = i;
                                    continue;
                                }
                                Err(seen) => scanned = seen,
                            }
                        }
                        i += body.len() + 3;
                        apply(term, body);
                        pending = i;
                        continue;
                    }
                }
                if self.need == 0 && (0x20..0x7f).contains(&bytes[i]) | (bytes[i] >= 0xc2) {
                    if pending < i {
                        self.pass(parser, term, &bytes[pending..i]);
                        pending = i;
                        ok = None;
                    }
                    if i >= scanned && *ok.get_or_insert_with(|| ready(parser, term)) {
                        match self.flood(term, bytes, i) {
                            Ok(next) => {
                                i = next;
                                pending = i;
                                continue;
                            }
                            Err(seen) => scanned = seen,
                        }
                    }
                }
                let end = text_end(bytes, i);
                let line_end = end < n && matches!(bytes[end], b'\r' | b'\n') && self.need == 0;
                if (end > i || line_end) && self.need == 0 {
                    // What came before has to take effect first: it may have changed the
                    // character set or switched on insert mode.
                    if pending < i {
                        self.pass(parser, term, &bytes[pending..i]);
                        pending = i;
                        ok = None;
                    }
                    if *ok.get_or_insert_with(|| ready(parser, term)) {
                        if end > i {
                            print_run(term, &bytes[i..end]);
                            self.unheard = last_char(&bytes[i..end]);
                        }
                        i = end;
                        while i < n && matches!(bytes[i], b'\r' | b'\n') {
                            if bytes[i] == b'\n' {
                                term.linefeed();
                            } else {
                                term.carriage_return();
                            }
                            i += 1;
                        }
                        pending = i;
                        continue;
                    }
                }
                i = end;
                if i < n {
                    self.step(bytes[i]);
                    i += 1;
                }
            } else {
                self.step(bytes[i]);
                i += 1;
            }
        }
        if pending < n {
            self.pass(parser, term, &bytes[pending..n]);
        }
    }

    /// Gives the parser its share of the stream.
    fn pass<L: EventListener>(&mut self, parser: &mut Processor, term: &mut Term<L>, bytes: &[u8]) {
        if let Some(c) = self.unheard.take() {
            parser.advance(&mut Deaf, c.encode_utf8(&mut [0; 4]).as_bytes());
        }
        parser.advance(term, bytes);
    }

    /// A long run of lines at the bottom of a quiet screen: most of them only ever pass into
    /// the history, so they are built there directly instead of being drawn on the screen and
    /// moved. A line may change colours and styles, but has to end with the plain background,
    /// which is what the line opened under it is filled with. Returns where the stream goes on,
    /// or, when the general road has to take it (nothing has been changed then), how far it is
    /// no use to look again.
    fn flood<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        bytes: &[u8],
        from: usize,
    ) -> Result<usize, usize> {
        if !term.flood_ready() {
            return Err(0);
        }
        let columns = term.columns();
        let rows = term.screen_lines();
        if rows < 2 {
            return Err(0);
        }
        self.lines.clear();
        self.text.clear();
        self.ops.clear();
        let mut p = from;
        while let Some(line) = scan_line(bytes, p, columns, &mut self.text, &mut self.ops) {
            p = line.end + 2;
            self.lines.push(line);
        }
        let k = self.lines.len();
        if k < rows * 2 {
            return Err(p);
        }
        #[cfg(test)]
        FLOODS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        term.flood_make_room();
        #[cfg(test)]
        if self.lines.iter().any(|l| l.styled) {
            STYLED_FLOODS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let direct = k - (rows - 1);
        // Whether the style in force is still the plain one.
        let mut plain = true;
        for scanned in &self.lines[..direct] {
            if plain && !scanned.styled {
                match &scanned.text {
                    Plain::Ascii(at) => term.push_history_ascii(&bytes[at.clone()]),
                    Plain::Codes(at) => {
                        let codes = &self.text[at.clone()];
                        if codes.contains(&0xFFFF) {
                            self.builder.plain_with_wide(codes);
                            term.push_history_built(&self.builder);
                        } else {
                            term.push_history_codes(codes);
                        }
                    }
                }
                continue;
            }
            // A line without sequences is here because of a style left on: it is one run of text.
            let mut whole = [Op::Text(scanned.start..scanned.end)];
            let ops = if scanned.styled {
                &mut self.ops[scanned.ops.clone()]
            } else {
                &mut whole[..]
            };
            styled_line(term, &mut self.builder, &mut self.cells, bytes, ops);
            plain = is_plain(&term.grid().cursor.template);
        }
        for (row, scanned) in self.lines[direct..].iter().enumerate() {
            let (s, e) = (scanned.start, scanned.end);
            let cursor = &mut term.grid_mut().cursor;
            cursor.point = Point::new(Line(row as i32), Column(0));
            cursor.input_needs_wrap = false;
            let mut i = s;
            while i < e {
                if let Some(body) = sgr_shape(bytes, i) {
                    apply(term, body);
                    i += body.len() + 3;
                } else {
                    let end = run_end(&bytes[..e], i);
                    print_run(term, &bytes[i..end]);
                    i = end;
                }
            }
        }
        let cursor = &mut term.grid_mut().cursor;
        cursor.point = Point::new(Line(rows as i32 - 1), Column(0));
        cursor.input_needs_wrap = false;
        // The last character of the flood, wherever the line that has it went.
        if let Some(c) = self
            .lines
            .iter()
            .rev()
            .find_map(|l| last_text(&bytes[l.start..l.end]))
        {
            self.unheard = Some(c);
        }
        Ok(p)
    }
}

/// A handler that does nothing: for telling the parser something without the terminal.
struct Deaf;

impl Handler for Deaf {}

/// The last character of a run of accepted text.
fn last_char(run: &[u8]) -> Option<char> {
    let at = run.iter().rposition(|b| b & 0xc0 != 0x80)?;
    Some(decode(run, at).0)
}

/// The last character of a line a flood has taken.
fn last_text(line: &[u8]) -> Option<char> {
    let (mut i, mut last) = (0, None);
    while i < line.len() {
        if let Some(body) = sgr_shape(line, i) {
            i += body.len() + 3;
        } else {
            let end = run_end(line, i);
            last = last_char(&line[i..end]).or(last);
            i = end;
        }
    }
    last
}

/// The parameters of the complete sequence of the colour/style shape at `bytes[at]`; whether
/// [`sgr`] understands them is for the caller to find out.
fn sgr_shape(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let rest = bytes.get(at..)?.strip_prefix(b"\x1b[")?;
    let m = rest
        .iter()
        .position(|b| !(b.is_ascii_digit() || *b == b';'))?;
    (rest[m] == b'm').then(|| &rest[..m])
}

/// The same, only for a sequence [`sgr`] understands.
fn sgr_at(bytes: &[u8], at: usize) -> Option<&[u8]> {
    sgr_shape(bytes, at).filter(|body| sgr(body, &mut |_| {}))
}

/// Puts a sequence found by [`sgr_at`] into force.
fn apply<L: EventListener>(term: &mut Term<L>, body: &[u8]) {
    if body.is_empty() {
        term.terminal_attribute(Attr::Reset);
    } else {
        sgr(body, &mut |a| term.terminal_attribute(a));
    }
}

/// A line found by [`scan_line`].
#[derive(Debug)]
struct Scanned {
    /// Where it starts in the stream, and where its `CR` is.
    start: usize,
    end: usize,
    /// Whether it has colour or style sequences.
    styled: bool,
    /// Its text, when it has no sequences.
    text: Plain,
    /// Its parts, when it has.
    ops: Range<usize>,
}

/// Where the cells of a line without sequences are.
#[derive(Debug)]
enum Plain {
    /// In the stream itself: nothing but printable ASCII.
    Ascii(Range<usize>),
    /// Decoded into code points.
    Codes(Range<usize>),
}

/// A part of a line with sequences.
#[derive(Debug)]
enum Op {
    /// Text at this place in the stream.
    Text(Range<usize>),
    /// A colour or style to put into force; taken out when it is.
    Set(Option<Attr>),
}

/// A line a flood can take, starting at `from`: text and colour/style sequences that fit in
/// `columns` cells, leave the background plain and end with `CR LF`. The text of a line without
/// sequences is added to `out` on the way, and the parts of a line with them to `ops`, so that
/// nothing is read twice.
fn scan_line(
    bytes: &[u8],
    from: usize,
    columns: usize,
    out: &mut Vec<u16>,
    ops: &mut Vec<Op>,
) -> Option<Scanned> {
    let (mark, first_op) = (out.len(), ops.len());
    let (mut p, mut cells, mut styled, mut background) = (from, 0, false, false);
    loop {
        let e = if styled {
            let e = text_end(bytes, p);
            cells += cells_of(&bytes[p..e]);
            if e > p {
                ops.push(Op::Text(p..e));
            }
            e
        } else {
            let e = ascii_end(bytes, p);
            if bytes.get(e).is_some_and(|b| *b >= 0x80) {
                out.extend(bytes[p..e].iter().map(|b| u16::from(*b)));
                let e = take_text(bytes, e, out);
                cells = out.len() - mark;
                e
            } else {
                cells = e - p;
                e
            }
        };
        if cells > columns {
            break;
        }
        if bytes.get(e..e + 2) == Some(b"\r\n") {
            if background {
                break;
            }
            // Blanks at the end of a line are not kept.
            while out.len() > mark && out.last() == Some(&0x20) {
                out.pop();
            }
            let text = if styled || out.len() > mark {
                Plain::Codes(mark..out.len())
            } else {
                let line = &bytes[from..e];
                let used = line.iter().rposition(|b| *b != b' ').map_or(0, |i| i + 1);
                Plain::Ascii(from..from + used)
            };
            return Some(Scanned {
                start: from,
                end: e,
                styled,
                text,
                ops: first_op..ops.len(),
            });
        }
        let Some(body) = sgr_shape(bytes, e) else {
            break;
        };
        if !styled {
            styled = true;
            out.truncate(mark);
            if e > from {
                ops.push(Op::Text(from..e));
            }
        }
        let mut note = |a: Attr| {
            match a {
                Attr::Reset => background = false,
                Attr::Background(c) => background = c != Color::Named(NamedColor::Background),
                _ => {}
            }
            ops.push(Op::Set(Some(a)));
        };
        if body.is_empty() {
            note(Attr::Reset);
        } else if !sgr(body, &mut note) {
            break;
        }
        p = e + body.len() + 3;
    }
    out.truncate(mark);
    ops.truncate(first_op);
    None
}

/// Like [`text_end`], adding the cells of the run to `out` as code points (a wide character is
/// followed by 0xFFFF). Everything [`glyph`] accepts is below that.
fn take_text(bytes: &[u8], from: usize, out: &mut Vec<u16>) -> usize {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] >= 0x80 {
            let Some((cp, len, width)) = glyph(bytes, i) else {
                break;
            };
            out.push(cp);
            if width == 2 {
                out.push(0xFFFF);
            }
            i += len;
        } else if let Some(&eight) = bytes[i..].first_chunk::<8>() {
            let n = printable(eight);
            out.extend(eight[..n].iter().map(|b| u16::from(*b)));
            i += n;
            if n == 8 {
                while let Some(block) = bytes.get(i..i + 16)
                    && all_printable(block)
                {
                    out.extend(block.iter().map(|b| u16::from(*b)));
                    i += 16;
                }
            } else if n == 0 {
                break;
            }
        } else if (0x20..=0x7e).contains(&bytes[i]) {
            out.push(u16::from(bytes[i]));
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// Whether text written now would look like text written with nothing set.
fn is_plain(template: &Cell) -> bool {
    template.fg == Color::Named(NamedColor::Foreground)
        && template.bg == Color::Named(NamedColor::Background)
        && template.flags.is_empty()
}

/// Where the run of text at `from` ends in a line [`scan_line`] has accepted: such a line holds
/// nothing but text and sequences, so there is only an `ESC` to look for.
fn run_end(line: &[u8], from: usize) -> usize {
    line[from..]
        .iter()
        .position(|b| *b == 0x1b)
        .map_or(line.len(), |p| from + p)
}

/// Puts a line with colour and style sequences into the history, without the blanks at its end.
/// The sequences are put into force on `term` as they come. The line is packed straight from
/// the text; cells are made only if that cannot be done.
fn styled_line<L: EventListener>(
    term: &mut Term<L>,
    builder: &mut LineBuilder,
    cells: &mut Vec<Cell>,
    bytes: &[u8],
    ops: &mut [Op],
) {
    builder.clear();
    cells.clear();
    let mut spilled = false;
    for op in ops {
        let (start, end) = match op {
            Op::Set(attr) => {
                if let Some(attr) = attr.take() {
                    term.terminal_attribute(attr);
                }
                continue;
            }
            Op::Text(at) => (at.start, at.end),
        };
        let line = &bytes[..end];
        let t = &term.grid().cursor.template;
        let style = (t.fg, t.bg, t.flags);
        let mut from = start;
        if !spilled {
            match build_run(builder, style, line, start) {
                Ok(()) => continue,
                Err(stopped) => {
                    builder.cells(cells);
                    spilled = true;
                    from = stopped;
                }
            }
        }
        push_cells(cells, style, line, from);
    }
    if spilled {
        while cells.last().is_some_and(GridCell::is_blank) {
            cells.pop();
        }
        // The row takes the buffer as it is and leaves its old one for the next line.
        term.push_history_line(|row| std::mem::swap(row, cells));
    } else {
        builder.trim_blanks();
        term.push_history_built(builder);
    }
}

/// Adds the text of `line` from `from` on to the builder; where it stopped if it could not.
fn build_run(
    builder: &mut LineBuilder,
    (fg, bg, flags): (Color, Color, Flags),
    line: &[u8],
    from: usize,
) -> Result<(), usize> {
    let mut i = from;
    while i < line.len() {
        let ascii = ascii_end(line, i);
        if ascii > i {
            if !builder.ascii(fg, bg, flags, &line[i..ascii]) {
                return Err(i);
            }
            i = ascii;
        } else {
            let (c, len, width) = decode(line, i);
            if !builder.glyph(fg, bg, flags, c, width == 2) {
                return Err(i);
            }
            i += len;
        }
    }
    Ok(())
}

/// Adds the text of `line` from `from` on as cells of the given style.
fn push_cells(
    cells: &mut Vec<Cell>,
    (fg, bg, flags): (Color, Color, Flags),
    line: &[u8],
    from: usize,
) {
    let mut i = from;
    while i < line.len() {
        let (c, len, width) = decode(line, i);
        let mut cell = Cell {
            c,
            fg,
            bg,
            flags,
            ..Cell::default()
        };
        if width == 2 {
            cell.flags |= Flags::WIDE_CHAR;
            cells.push(cell);
            cells.push(Cell {
                fg,
                bg,
                flags: flags | Flags::WIDE_CHAR_SPACER,
                ..Cell::default()
            });
        } else {
            cells.push(cell);
        }
        i += len;
    }
}

/// How many bytes at the end of `bytes` are the beginning of a character that is not all there.
fn cut_off_tail(bytes: &[u8]) -> usize {
    let n = bytes.len();
    for back in 1..=3.min(n) {
        let b = bytes[n - back];
        let need = match b {
            0xc0..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            0x80..=0xbf => continue,
            _ => return 0,
        };
        return if back <= need { back } else { 0 };
    }
    0
}

/// Whether a code point may take the fast road: it is printed alone in one cell (1) or two
/// (2), never combines with what is before it, and the general road would treat it as plain.
fn fast_width(cp: u32) -> usize {
    match cp {
        // Latin letters and symbols (without the soft hyphen), Cyrillic without its marks.
        0xa1..=0x2ff if cp != 0xad => 1,
        0x400..=0x52f if !(0x483..=0x489).contains(&cp) => 1,
        // Punctuation, arrows, mathematical signs, box drawing, blocks, shapes, braille.
        0x2010..=0x2027 | 0x2190..=0x22ff | 0x2500..=0x25fc | 0x2800..=0x28ff => 1,
        // Kana, ideographs, Hangul syllables, full-width forms.
        0x3041..=0x3096 | 0x30a1..=0x30fa | 0x4e00..=0x9fff | 0xac00..=0xd7a3 | 0xff01..=0xff60 => {
            2
        }
        _ => 0,
    }
}

/// The letter or sign of two or three bytes at `bytes[at]`, if [`fast_width`] accepts it: its
/// code point, how many bytes it has and how many cells it takes.
#[inline(always)]
fn glyph(bytes: &[u8], at: usize) -> Option<(u16, usize, usize)> {
    let tail = |k: usize| {
        let b = *bytes.get(at + k)?;
        (b & 0xc0 == 0x80).then_some(u32::from(b & 0x3f))
    };
    let b = *bytes.get(at)?;
    let (cp, len) = match b {
        0xc2..=0xd4 => ((u32::from(b & 0x1f) << 6) | tail(1)?, 2),
        0xe2..=0xed | 0xef => ((u32::from(b & 0x0f) << 12) | (tail(1)? << 6) | tail(2)?, 3),
        _ => return None,
    };
    // The Cyrillic letters, met often enough to be worth not looking them up.
    let width = if (0x400..0x480).contains(&cp) {
        1
    } else {
        fast_width(cp)
    };
    (width != 0).then_some((cp as u16, len, width))
}

/// How many bytes of text are at `bytes[at]`: 1 for a printable ASCII byte, 2 or 3 for a letter
/// or sign that [`fast_width`] accepts, 0 for anything else.
#[inline]
fn text_len(bytes: &[u8], at: usize) -> usize {
    if (0x20..=0x7e).contains(&bytes[at]) {
        return 1;
    }
    glyph(bytes, at).map_or(0, |(_, len, _)| len)
}

/// How many of the eight bytes are printable ASCII before the first one that is not.
#[inline]
fn printable(eight: [u8; 8]) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x80 * ONES;
    let x = u64::from_le_bytes(eight);
    // With the high bits off no addition carries into the next byte.
    let low = x & !HIGH;
    let space_or_more = low + 0x60 * ONES;
    let delete = low + ONES;
    ((!space_or_more | delete | x) & HIGH).trailing_zeros() as usize / 8
}

fn all_printable(block: &[u8]) -> bool {
    block.iter().all(|b| b.wrapping_sub(0x20) < 0x5f)
}

/// The end of the run of printable ASCII that starts at `from`.
fn ascii_end(bytes: &[u8], from: usize) -> usize {
    let mut i = from;
    while let Some(&eight) = bytes[i..].first_chunk::<8>() {
        let n = printable(eight);
        i += n;
        if n < 8 {
            return i;
        }
        // A long run: sixteen at a time (the compiler turns this into vector code).
        while let Some(block) = bytes.get(i..i + 16)
            && all_printable(block)
        {
            i += 16;
        }
    }
    while bytes.get(i).is_some_and(|b| b.wrapping_sub(0x20) < 0x5f) {
        i += 1;
    }
    i
}

/// The end of the run of text that starts at `from`.
fn text_end(bytes: &[u8], from: usize) -> usize {
    let mut i = from;
    while i < bytes.len() {
        // Eight bytes of ASCII at a time, which also says where a short run ends.
        if let Some(&eight) = bytes[i..].first_chunk::<8>() {
            let n = printable(eight);
            i += n;
            if n == 8 {
                // A long run: sixteen at a time (the compiler turns this into vector code).
                while let Some(block) = bytes.get(i..i + 16)
                    && all_printable(block)
                {
                    i += 16;
                }
                continue;
            }
        }
        let l = text_len(bytes, i);
        if l == 0 {
            break;
        }
        i += l;
    }
    i
}

/// May a run be written directly right now?
fn ready<L: EventListener>(parser: &Processor, term: &Term<L>) -> bool {
    if parser.sync_bytes_count() != 0 || parser.sync_timeout().sync_timeout().is_some() {
        return false;
    }
    if term.mode().contains(TermMode::INSERT) {
        return false;
    }
    let cs = &term.grid().cursor.charsets;
    [
        CharsetIndex::G0,
        CharsetIndex::G1,
        CharsetIndex::G2,
        CharsetIndex::G3,
    ]
    .into_iter()
    .all(|g| cs[g] == StandardCharset::Ascii)
}

/// The character at `run[at]` (already known to be accepted), its length in bytes and its width.
fn decode(run: &[u8], at: usize) -> (char, usize, usize) {
    let b = run[at];
    if b < 0x80 {
        (char::from(b), 1, 1)
    } else if b < 0xe0 {
        let cp = (u32::from(b & 0x1f) << 6) | u32::from(run[at + 1] & 0x3f);
        (char::from_u32(cp).unwrap_or('\u{fffd}'), 2, 1)
    } else {
        let cp = (u32::from(b & 0x0f) << 12)
            | (u32::from(run[at + 1] & 0x3f) << 6)
            | u32::from(run[at + 2] & 0x3f);
        (
            char::from_u32(cp).unwrap_or('\u{fffd}'),
            3,
            fast_width(cp).max(1),
        )
    }
}

const NAMED: [NamedColor; 8] = [
    NamedColor::Black,
    NamedColor::Red,
    NamedColor::Green,
    NamedColor::Yellow,
    NamedColor::Blue,
    NamedColor::Magenta,
    NamedColor::Cyan,
    NamedColor::White,
];
const BRIGHT: [NamedColor; 8] = [
    NamedColor::BrightBlack,
    NamedColor::BrightRed,
    NamedColor::BrightGreen,
    NamedColor::BrightYellow,
    NamedColor::BrightBlue,
    NamedColor::BrightMagenta,
    NamedColor::BrightCyan,
    NamedColor::BrightWhite,
];

/// Reads the parameters of an `SGR` sequence (digits and `;` only) and hands each attribute to
/// `emit`. Returns false, and the general road should take the sequence, for anything unusual:
/// too many or too large numbers, colours cut short, parameters it does not know.
fn sgr(body: &[u8], emit: &mut impl FnMut(Attr)) -> bool {
    let mut nums = [0u16; 24];
    let mut count = 0;
    let mut cur: Option<u32> = None;
    for &b in body.iter().chain(std::iter::once(&b';')) {
        if b == b';' {
            if count == nums.len() {
                return false;
            }
            nums[count] = cur.take().unwrap_or(0) as u16;
            count += 1;
        } else {
            let v = cur.unwrap_or(0) * 10 + u32::from(b - b'0');
            if v > 999 {
                return false;
            }
            cur = Some(v);
        }
    }
    let mut k = 0;
    while k < count {
        let n = nums[k];
        k += 1;
        let attr = match n {
            0 => Attr::Reset,
            1 => Attr::Bold,
            2 => Attr::Dim,
            3 => Attr::Italic,
            4 => Attr::Underline,
            5 => Attr::BlinkSlow,
            6 => Attr::BlinkFast,
            7 => Attr::Reverse,
            8 => Attr::Hidden,
            9 => Attr::Strike,
            21 => Attr::CancelBold,
            22 => Attr::CancelBoldDim,
            23 => Attr::CancelItalic,
            24 => Attr::CancelUnderline,
            25 => Attr::CancelBlink,
            27 => Attr::CancelReverse,
            28 => Attr::CancelHidden,
            29 => Attr::CancelStrike,
            30..=37 => Attr::Foreground(Color::Named(NAMED[usize::from(n - 30)])),
            39 => Attr::Foreground(Color::Named(NamedColor::Foreground)),
            40..=47 => Attr::Background(Color::Named(NAMED[usize::from(n - 40)])),
            49 => Attr::Background(Color::Named(NamedColor::Background)),
            90..=97 => Attr::Foreground(Color::Named(BRIGHT[usize::from(n - 90)])),
            100..=107 => Attr::Background(Color::Named(BRIGHT[usize::from(n - 100)])),
            38 | 48 => {
                let color = match nums.get(k..count) {
                    Some([5, i, ..]) if *i <= 255 => {
                        k += 2;
                        Color::Indexed(*i as u8)
                    }
                    Some([2, r, g, b, ..]) if *r <= 255 && *g <= 255 && *b <= 255 => {
                        k += 4;
                        Color::Spec(Rgb {
                            r: *r as u8,
                            g: *g as u8,
                            b: *b as u8,
                        })
                    }
                    _ => return false,
                };
                if n == 38 {
                    Attr::Foreground(color)
                } else {
                    Attr::Background(color)
                }
            }
            _ => return false,
        };
        emit(attr);
    }
    true
}

/// How many times the direct road into the history was taken (counted in tests only).
#[cfg(test)]
static FLOODS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
static STYLED_FLOODS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many cells a run of accepted text takes.
fn cells_of(run: &[u8]) -> usize {
    if run.is_ascii() {
        return run.len();
    }
    let (mut n, mut j) = (0, 0);
    while j < run.len() {
        let (len, w) = match run[j] {
            0..=0x7f => (1, 1),
            0x80..=0xdf => (2, 1),
            0xe0..=0xe2 => (3, 1),
            _ => (3, 2),
        };
        j += len;
        n += w;
    }
    n
}

/// Writes a run of text at the cursor: whole stretches of a line at once, and the character at
/// a line end (where the line wraps) or over an odd cell by the general road.
fn print_run<L: EventListener>(term: &mut Term<L>, run: &[u8]) {
    let columns = term.columns();
    let mut i = 0;
    while i < run.len() {
        let grid = term.grid_mut();
        let plain_style = grid.cursor.template.extra.is_none();
        if grid.cursor.input_needs_wrap || !plain_style {
            let (c, len, _) = decode(run, i);
            term.input(c);
            i += len;
            continue;
        }
        let (line, start) = (grid.cursor.point.line, grid.cursor.point.column.0);
        let (fg, bg, flags) = {
            let t = &grid.cursor.template;
            (t.fg, t.bg, t.flags)
        };
        // How many cells the rest of the run fills, at most; a wide character that does not fit
        // in what is left of the line is left for the general road.
        let room = columns - start;
        let rest = &run[i..];
        let cells_needed = {
            let k = room.min(rest.len());
            if rest[..k].is_ascii() {
                k
            } else {
                let (mut n, mut j) = (0, 0);
                while j < rest.len() {
                    let (len, w) = match rest[j] {
                        0..=0x7f => (1, 1),
                        0x80..=0xdf => (2, 1),
                        0xe0..=0xe2 => (3, 1),
                        _ => (3, 2),
                    };
                    if n + w > room {
                        break;
                    }
                    j += len;
                    n += w;
                }
                n
            }
        };
        let row = &mut grid[line];
        let cells = &mut row[Column(start)..Column(start + cells_needed)];
        let mut k = 0;
        while k < cells_needed {
            let (c, len, w) = decode(run, i);
            let odd = |cell: &alacritty_terminal::term::cell::Cell| {
                cell.extra.is_some()
                    || cell
                        .flags
                        .intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER)
            };
            if odd(&cells[k]) || (w == 2 && odd(&cells[k + 1])) {
                break;
            }
            let cell = &mut cells[k];
            cell.c = c;
            cell.fg = fg;
            cell.bg = bg;
            cell.flags = if w == 2 {
                flags | Flags::WIDE_CHAR
            } else {
                flags
            };
            if w == 2 {
                let spacer = &mut cells[k + 1];
                spacer.c = ' ';
                spacer.fg = fg;
                spacer.bg = bg;
                spacer.flags = flags | Flags::WIDE_CHAR_SPACER;
            }
            i += len;
            k += w;
        }
        let col = start + k;
        if col == start {
            // The first cell is not plain: the general road deals with this character.
            let (c, len, _) = decode(run, i);
            term.input(c);
            i += len;
            continue;
        }
        let cursor = &mut term.grid_mut().cursor;
        if col < columns {
            cursor.point.column = Column(col);
        } else {
            cursor.point.column = Column(columns - 1);
            cursor.input_needs_wrap = true;
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use alacritty_terminal::event::Event;
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::term::Config;

    #[derive(Clone)]
    struct Null;
    impl EventListener for Null {
        fn send_event(&self, _: Event) {}
    }
    struct Size(usize, usize);
    impl Dimensions for Size {
        fn total_lines(&self) -> usize {
            self.1
        }
        fn screen_lines(&self) -> usize {
            self.1
        }
        fn columns(&self) -> usize {
            self.0
        }
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    const PARTS: &[&str] = &[
        "hello world, plain text here ",
        "The quick brown fox jumps over the lazy dog ",
        "Привет, мир! Это обычный текст ",
        "caf\u{e9} na\u{ef}ve \u{fc}ber ",
        "日本語のテキスト ",
        "┌──┬──┐ │ ░▒▓█ ⣿⣷ → ≠ ",
        "한국어 ｆｕｌｌ ",
        "e\u{301}\u{301} combining ",
        "\r\n",
        "\r",
        "\n",
        "\t",
        "\x08",
        "\x1b[31m",
        "\x1b[1;32m",
        "\x1b[0m",
        "\x1b[m",
        "\x1b[1;3;4;7;9m",
        "\x1b[91m",
        "\x1b[104m",
        "\x1b[22;23;24;27;29m",
        "\x1b[39;49m",
        "\x1b[38;5;200;1m",
        "\x1b[48;2;9;8;7;4m",
        "\x1b[38;5m",
        "\x1b[5;6;8;21;25;28m",
        "\x1b[99m",
        "\x1b[4:3m",
        "\x1b[58;5;3m",
        "\x1b[38;2;10;20;30m",
        "\x1b[48;5;100m",
        "\x1b[2K",
        "\x1b[K",
        "\x1b[3J",
        "\x1b[2J",
        "\x1b[H",
        "\x1b[5;7H",
        "\x1b[3A",
        "\x1b[2B",
        "\x1b[4C",
        "\x1b[3D",
        "\x1b[2L",
        "\x1b[2M",
        "\x1b[3@",
        "\x1b[2P",
        "\x1b[4h",
        "\x1b[20h",
        "\x1b[20l",
        "\x1b[4l",
        "\x1b[?7l",
        "\x1b[?7h",
        "\x1b[?25l",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1b[3;10r",
        "\x1b[r",
        "\x1b(0",
        "\x1b(B",
        "\x1b)0",
        "\x0e",
        "\x0f",
        "\x1b7",
        "\x1b8",
        "\x1bM",
        "\x1bD",
        "\x1bE",
        "\x1b]0;window title\x07",
        "\x1b]8;;http://example.org\x1b\\",
        "\x1b]8;;\x1b\\",
        "\x1b]52;c;SGVsbG8=\x07",
        "\x1bPq#0;2;0;0;0~-\x1b\\",
        "\x1b[?2026h",
        "\x1b[?2026l",
        "\x1b[2;4Hxx",
        "\x1b\u{e9}",
        "\x1b\x7f",
        "\x1b[b",
        "\x1b[3b",
        "\x1b[1;1H",
    ];

    fn stream(rng: &mut Rng) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..(20 + rng.below(120)) {
            if rng.below(6) == 0 {
                // A long run, so lines wrap.
                let ch = b'a' + rng.below(26) as u8;
                out.extend(std::iter::repeat_n(ch, 1 + rng.below(300)));
            } else {
                out.extend_from_slice(PARTS[rng.below(PARTS.len())].as_bytes());
            }
        }
        out
    }

    /// A stream that is mostly a flood of lines: some of every length, empty ones, ones that
    /// wrap, wide ones, odd line ends, after a start that may leave the terminal in any state.
    fn flood_stream(rng: &mut Rng, cols: usize) -> Vec<u8> {
        const ALPHABET: &[&str] = &["a", "b", "x", " ", "7", "Я", "ж", "日", "本", "│", "─", "é"];
        const STYLES: &[&str] = &[
            "\x1b[31m",
            "\x1b[1;32m",
            "\x1b[38;5;200m",
            "\x1b[38;2;1;2;3;4m",
            "\x1b[7m",
            "\x1b[9m",
            "\x1b[39m",
            "\x1b[0m",
            "\x1b[m",
            "\x1b[44m",
            "\x1b[49m",
            "\x1b[0;3m",
        ];
        let coloured = rng.below(2) == 0;
        let mut out = Vec::new();
        match rng.below(4) {
            0 => out.extend(stream(rng)),
            1 => out.extend_from_slice(b"first line\r\nsecond\r\n"),
            2 => out.extend_from_slice(b"\x1b[31mred start\x1b[0m\r\n"),
            _ => {}
        }
        for _ in 0..rng.below(140) {
            let len = match rng.below(9) {
                0 => 0,
                1 => cols,
                2 => cols + 1 + rng.below(5),
                _ => rng.below(cols),
            };
            // Some streams are coloured: sequences inside the lines, some of them leaving a
            // background or a style set over the line end.
            for _ in 0..len {
                if coloured && rng.below(12) == 0 {
                    out.extend_from_slice(STYLES[rng.below(STYLES.len())].as_bytes());
                }
                out.extend_from_slice(ALPHABET[rng.below(ALPHABET.len())].as_bytes());
            }
            if coloured && rng.below(3) != 0 {
                out.extend_from_slice(b"\x1b[0m");
            }
            match rng.below(40) {
                0 => out.push(b'\n'),
                1 => out.push(b'\r'),
                2 => out.extend_from_slice(b"\x1b[1m"),
                _ => out.extend_from_slice(b"\r\n"),
            }
        }
        if rng.below(3) == 0 {
            out.extend_from_slice(b"\x1b[2b");
        }
        for _ in 0..rng.below(20) {
            out.push(b'a' + rng.below(26) as u8);
        }
        out
    }

    #[test]
    fn a_flood_of_lines_makes_the_same_screen_as_the_general_road() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut went_direct = 0;
        for round in 0..800 {
            let (cols, rows) = (6 + rng.below(40), 3 + rng.below(12));
            let data = flood_stream(&mut rng, cols);
            let cut = 1 + rng.below(if round % 3 == 0 { 50 } else { 100_000 });
            if differs(cols, rows, &data, cut) {
                let small = shrink(cols, rows, data, cut);
                panic!(
                    "round {round} ({cols}x{rows}, chunks of {cut}) differs\nstream: {:?}",
                    String::from_utf8_lossy(&small)
                );
            }
            if cut > 5000 {
                let mut t = make(cols, rows);
                let (mut p, mut f): (Processor, Processor) = (Processor::new(), Processor::new());
                let mut fast = Fast::new();
                fast.advance(&mut f, &mut t, &data);
                let _ = &mut p;
                if t.history_size() > 0 {
                    went_direct += 1;
                }
            }
        }
        assert!(went_direct > 100, "floods were rarely tried: {went_direct}");
        let taken = FLOODS.load(std::sync::atomic::Ordering::Relaxed);
        assert!(taken > 50, "the direct road was taken only {taken} times");
        let styled = STYLED_FLOODS.load(std::sync::atomic::Ordering::Relaxed);
        assert!(
            styled > 20,
            "coloured floods were taken only {styled} times"
        );
    }

    fn dump(term: &Term<Null>) -> String {
        use alacritty_terminal::index::{Line, Point};
        let g = term.grid();
        let mut s = String::new();
        let top = -(term.history_size() as i32);
        for line in top..term.screen_lines() as i32 {
            for col in 0..term.columns() {
                let c = &g[Point::new(Line(line), Column(col))];
                s.push_str(&format!(
                    "{}{:?}{:?}{:?}{:?}|",
                    c.c,
                    c.fg,
                    c.bg,
                    c.flags,
                    c.hyperlink().map(|h| h.uri().to_string())
                ));
            }
            s.push('\n');
        }
        s.push_str(&format!(
            "{:?} wrap={} mode={:?}",
            g.cursor.point,
            g.cursor.input_needs_wrap,
            term.mode()
        ));
        s
    }

    fn make(cols: usize, rows: usize) -> Term<Null> {
        Term::new(Config::default(), &Size(cols, rows), Null)
    }

    fn differs(cols: usize, rows: usize, data: &[u8], cut: usize) -> bool {
        // The general road gets the whole stream at once, so how it was cut cannot matter to it;
        // the fast road gets it in pieces.
        let (mut slow_t, mut fast_t) = (make(cols, rows), make(cols, rows));
        let mut slow_p: Processor = Processor::new();
        let mut fast_p: Processor = Processor::new();
        let mut fast = Fast::new();
        slow_p.advance(&mut slow_t, data);
        let mut at = 0;
        while at < data.len() {
            let end = (at + cut).min(data.len());
            fast.advance(&mut fast_p, &mut fast_t, &data[at..end]);
            at = end;
        }
        dump(&slow_t) != dump(&fast_t)
    }

    /// Cuts a failing stream down to a short one that still fails.
    fn shrink(cols: usize, rows: usize, mut data: Vec<u8>, cut: usize) -> Vec<u8> {
        let mut size = data.len() / 2;
        while size >= 1 {
            let mut at = 0;
            while at < data.len() {
                let end = (at + size).min(data.len());
                let mut trial = data.clone();
                trial.drain(at..end);
                if differs(cols, rows, &trial, cut) {
                    data = trial;
                } else {
                    at += size;
                }
            }
            size /= 2;
        }
        data
    }

    #[test]
    fn a_flood_with_more_colours_than_can_be_packed_stays_the_same() {
        // Far more styles than the shared table holds: lines start packed and go on as cells,
        // some in the middle of a line, with wide characters and blanks at the end.
        let mut data = Vec::new();
        for i in 0..900u32 {
            let (r, g) = (i % 256, i / 256);
            data.extend_from_slice(
                format!("\x1b[38;2;{r};{g};1mab \x1b[38;2;{r};{g};2m漢字 \x1b[0m   \r\n")
                    .as_bytes(),
            );
        }
        for cut in [data.len(), 40_000] {
            assert!(!differs(40, 10, &data, cut), "cut at {cut}");
        }
    }

    #[test]
    fn the_fast_road_makes_the_same_screen_as_the_general_one() {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for round in 0..1500 {
            let (cols, rows) = (8 + rng.below(70), 3 + rng.below(20));
            let data = stream(&mut rng);
            let cut = 1 + rng.below(if round % 2 == 0 { 40 } else { 4000 });
            if differs(cols, rows, &data, cut) {
                let small = shrink(cols, rows, data, cut);
                panic!(
                    "round {round} ({cols}x{rows}, chunks of {cut}) differs\nstream: {:?}",
                    String::from_utf8_lossy(&small)
                );
            }
        }
    }

    fn rate(name: &str, scroll: usize, data: &[u8], total: usize) {
        if let Ok(only) = std::env::var("ONLY")
            && !name.contains(&only)
        {
            return;
        }
        let cfg = Config {
            scrolling_history: scroll,
            ..Config::default()
        };
        for fast_road in [false, true] {
            let mut term = Term::new(cfg.clone(), &Size(120, 40), Null);
            if std::env::var("NOCOMPACT").is_ok() {
                term.grid_mut().set_compact_history(false);
            }
            let mut p: Processor = Processor::new();
            let mut f = Fast::new();
            let t = std::time::Instant::now();
            let mut done = 0;
            while done < total {
                for c in data.chunks(65536) {
                    if fast_road {
                        f.advance(&mut p, &mut term, c);
                    } else {
                        p.advance(&mut term, c);
                    }
                }
                done += data.len();
            }
            let mbs = done as f64 / 1e6 / t.elapsed().as_secs_f64();
            println!(
                "{name:<28} {:<8} {mbs:>6.0} MB/s",
                if fast_road { "fast" } else { "general" }
            );
        }
    }

    #[test]
    #[ignore = "measurement"]
    fn speed() {
        let total = 200_000_000;
        let line = b"The quick brown fox jumps over the lazy dog 0123456789\r\n";
        let text: Vec<u8> = line.iter().cycle().take(1 << 20).copied().collect();
        for h in [1_000usize, 10_000, 30_000, 100_000] {
            rate(&format!("ascii lines, {h} history"), h, &text, total);
        }
        let mut flat = Vec::new();
        for _ in 0..600 {
            flat.extend(std::iter::repeat_n(b'x', 119));
            flat.push(b'\r');
        }
        rate("ascii, no scrolling", 0, &flat, total);
        let short: Vec<u8> = (1..400_000)
            .flat_map(|n| format!("{n}\r\n").into_bytes())
            .collect();
        for h in [5_000usize, 10_000, 15_000, 20_000, 25_000, 30_000, 50_000] {
            rate(&format!("seq-like, {h} history"), h, &short, total / 2);
        }
        let mut colored = Vec::new();
        for i in 0..20_000u32 {
            colored.extend(format!("\x1b[3{}mhello world \x1b[0m{}\r\n", i % 8, i).into_bytes());
        }
        rate("sgr colors", 100_000, &colored, total);
        if let Ok(dir) = std::env::var("STREAMS") {
            for name in ["ascii", "sgr", "truecolor", "unicode", "seq"] {
                let raw = std::fs::read(format!("{dir}/{name}")).unwrap_or_default();
                let mut data = Vec::with_capacity(raw.len() * 11 / 10);
                for b in raw {
                    if b == b'\n' {
                        data.push(b'\r');
                    }
                    data.push(b);
                }
                rate(&format!("file {name}"), 100_000, &data, data.len());
            }
        }
        let nl_only: Vec<u8> = b"\r\n".iter().cycle().take(1 << 20).copied().collect();
        rate("newlines only (100k history)", 100_000, &nl_only, total / 4);
        let digits: Vec<u8> = b"1234567\r".iter().cycle().take(1 << 20).copied().collect();
        rate("7 digits + CR, no scroll", 0, &digits, total / 2);
        let sgr_only: Vec<u8> = "\x1b[31m\x1b[0m\x1b[1;32m\x1b[0m"
            .as_bytes()
            .iter()
            .cycle()
            .take(1 << 20)
            .copied()
            .collect();
        rate("sgr only", 0, &sgr_only, total / 2);
        let mut sgr_long = Vec::new();
        for i in 0..20_000u32 {
            sgr_long.extend(format!("\x1b[3{}mhello world \x1b[0m{} some more plain text here to fill the line out\r\n", i % 8, i).into_bytes());
        }
        rate("sgr, longer lines", 100_000, &sgr_long, total);
        let ru: Vec<u8> = "Привет, мир! Это обычный русский текст для проверки скорости\r\n"
            .as_bytes()
            .iter()
            .cycle()
            .take(1 << 20)
            .copied()
            .collect();
        let mixed: Vec<u8> =
            "Привет, мир! Это обычный русский текст │ 日本語のテキストと漢字 ┌──┬──┐ ░▒▓█ café\r\n"
                .as_bytes()
                .iter()
                .cycle()
                .take(1 << 20)
                .copied()
                .collect();
        rate("unicode mix (may cut chars)", 100_000, &mixed, total);
        rate("cyrillic (may cut chars)", 100_000, &ru, total);
    }

    #[test]
    #[ignore = "measurement"]
    fn scroll_cost() {
        use alacritty_terminal::index::Line;
        for history in [0usize, 100_000] {
            let cfg = Config {
                scrolling_history: history,
                ..Config::default()
            };
            let mut term = Term::new(cfg, &Size(120, 40), Null);
            let n = 5_000_000u32;
            // Fill the history first so the ring is in its steady state.
            for _ in 0..(history + 100) {
                term.linefeed();
            }
            let t = std::time::Instant::now();
            for _ in 0..n {
                term.linefeed();
            }
            println!(
                "history {history:>6}: linefeed {:>5.0} ns",
                t.elapsed().as_nanos() as f64 / f64::from(n)
            );
            let region = Line(0)..Line(40);
            let t = std::time::Instant::now();
            for _ in 0..n {
                term.grid_mut().scroll_up(&region, 1);
            }
            println!(
                "history {history:>6}: Grid::scroll_up {:>5.0} ns",
                t.elapsed().as_nanos() as f64 / f64::from(n)
            );
        }
    }

    #[test]
    fn plain_text_does_take_the_fast_road() {
        let mut t = make(40, 5);
        let mut p: Processor = Processor::new();
        let mut f = Fast::new();
        f.advance(&mut p, &mut t, b"hello fast world\r\nsecond line of text");
        assert_eq!(t.grid().cursor.point.column.0, 19);
        let row: String = (0..16)
            .map(|c| t.grid()[alacritty_terminal::index::Line(0)][Column(c)].c)
            .collect();
        assert_eq!(row, "hello fast world");
    }

    #[test]
    fn a_character_cut_by_the_end_of_a_read_is_not_damaged() {
        for (text, cut) in [
            ("Это обы", 5),
            ("аб вг", 3),
            ("日本 語", 4),
            ("a\u{e9} b", 2),
        ] {
            let data = text.as_bytes();
            let mut t = make(20, 2);
            let mut p: Processor = Processor::new();
            let mut f = Fast::new();
            f.advance(&mut p, &mut t, &data[..cut]);
            f.advance(&mut p, &mut t, &data[cut..]);
            let row: String = (0..text.chars().count() + 3)
                .map(|c| t.grid()[alacritty_terminal::index::Line(0)][Column(c)].c)
                .collect();
            let wide = text.contains('日');
            if !wide {
                assert_eq!(row.trim_end(), text, "cut at {cut}");
            }
        }
    }

    #[test]
    fn the_tracker_ignores_text_inside_strings() {
        let mut t = make(40, 3);
        let mut p: Processor = Processor::new();
        let mut f = Fast::new();
        // A title that is long enough to look like a run must not reach the screen.
        f.advance(
            &mut p,
            &mut t,
            b"\x1b]0;a long window title that is plain text\x07ok",
        );
        let row: String = (0..2)
            .map(|c| t.grid()[alacritty_terminal::index::Line(0)][Column(c)].c)
            .collect();
        assert_eq!(row, "ok");
    }
}

#[cfg(test)]
mod width_table {
    use super::*;
    use unicode_width::UnicodeWidthChar;

    /// Every code point the fast road takes must be exactly as wide as the emulator thinks, and
    /// the bytes taken must be the whole character.
    #[test]
    fn the_fast_widths_agree_with_the_width_table() {
        for cp in 0u32..=0x10ffff {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            let mut buf = [0u8; 4];
            let bytes = c.encode_utf8(&mut buf).as_bytes();
            let taken = text_len(bytes, 0);
            if taken == 0 {
                continue;
            }
            assert_eq!(taken, bytes.len(), "U+{cp:04X} length");
            let mine = if cp < 0x80 { 1 } else { fast_width(cp) };
            assert_eq!(Some(mine), c.width(), "U+{cp:04X} width");
            let (back, len, w) = decode(bytes, 0);
            assert_eq!((back, len, w), (c, bytes.len(), mine));
        }
    }
}
