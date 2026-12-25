//! The terminal widget: draws a [`Snapshot`] on a canvas and turns events into [`Message`]s.

use std::time::{Duration, Instant};

use iced::keyboard::{self, Modifiers};
use iced::mouse::{self, Button, ScrollDelta};
use iced::widget::canvas::{self, Action, Frame, Geometry, Path, Program, Text};
use iced::{Color, Event, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment};
use term_core::{CursorShape, Rgb, Snapshot, Underline};

use crate::input::{self, MouseButton};
use crate::keymap::{Bindings, Command};
use crate::metrics::CellMetrics;
use crate::selection::{Mode, Selection};

/// What the widget asks the application to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Bytes for the program (keys, mouse reports).
    Input(Vec<u8>),
    /// The widget got a new size in cells.
    Resize {
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
    /// Scroll the history view by lines (positive goes back).
    Scroll(i32),
    /// The selection changed (`None` clears it).
    Select(Option<Selection>),
    /// A drag selection ended with something selected.
    SelectionDone,
    /// The user clicked this pane: give it focus.
    Focus,
    /// A click with Cmd (Ctrl elsewhere) held: open the link at this line and column, if any.
    OpenLink(i32, usize),
    /// A click with Alt (Option) held at the prompt: move the cursor to this row and column.
    MoveCursor(usize, usize),
    /// An application shortcut was pressed (new tab, split, copy, paste, ...).
    Command(Command),
}

/// The little rectangles, one point high, that draw one cell's underline: left offset, offset
/// from the line of a plain underline, and width. `x` is where the cell starts, so that waves,
/// dots and dashes go on evenly from one cell to the next.
fn underline_marks(style: Underline, x: f32, width: f32) -> Vec<(f32, f32, f32)> {
    let pattern = |period: f32, on: f32, dy: &dyn Fn(f32) -> f32, step: f32| {
        let mut out = Vec::new();
        let mut dx = 0.0;
        while dx < width {
            if (x + dx).rem_euclid(period) < on {
                out.push((dx, dy(x + dx), step.min(width - dx)));
            }
            dx += step;
        }
        out
    };
    match style {
        Underline::None => Vec::new(),
        Underline::Single => vec![(0.0, 0.0, width)],
        Underline::Double => vec![(0.0, -1.0, width), (0.0, 1.0, width)],
        Underline::Curly => pattern(
            1.0,
            1.0,
            &|at| (at * std::f32::consts::TAU / 6.0).sin() * 1.2,
            1.0,
        ),
        Underline::Dotted => pattern(3.0, 1.0, &|_| 0.0, 1.0),
        Underline::Dashed => pattern(7.0, 4.0, &|_| 0.0, 1.0),
    }
}

/// Draws a snapshot. Build one per frame from the application state.
/// Powerline separators (U+E0B0 to U+E0BF) are drawn as shapes that fill the whole cell, so
/// neighbouring colours meet without gaps whatever font is in use.
fn is_powerline(c: char) -> bool {
    ('\u{e0b0}'..='\u{e0bf}').contains(&c)
}

/// Icons from the Nerd Font ranges (private use areas); drawn one per cell from the symbols
/// font that comes with the app.
/// The picture as the renderer wants it. Made once per placement and kept, so it is uploaded
/// once and not on every frame.
fn picture_handle(spot: &term_core::ImageSpot) -> iced::widget::image::Handle {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<u32, iced::widget::image::Handle>>> = OnceLock::new();
    let make = || {
        let img = &spot.placement.image;
        iced::widget::image::Handle::from_rgba(img.width, img.height, img.rgba.clone())
    };
    let Ok(mut cache) = CACHE.get_or_init(Default::default).lock() else {
        return make();
    };
    if cache.len() > 96 && !cache.contains_key(&spot.id) {
        cache.clear();
    }
    cache.entry(spot.id).or_insert_with(make).clone()
}

fn is_symbol(c: char) -> bool {
    !is_powerline(c)
        && (('\u{e000}'..='\u{f8ff}').contains(&c) || ('\u{f0000}'..='\u{ffffd}').contains(&c))
}

/// The widget that draws one terminal pane and turns mouse and key events into messages.
pub struct TerminalView<'a> {
    /// How opaque the screen's own background is (1 is solid).
    pub opacity: f32,
    /// The screen to draw.
    pub snapshot: &'a Snapshot,
    /// Cell size.
    pub metrics: CellMetrics,
    /// Current selection, if any.
    pub selection: Option<Selection>,
    /// Font used for every cell.
    pub font: Font,
    /// Cursor color.
    pub cursor_color: Rgb,
    /// Selection highlight color.
    pub selection_color: Rgb,
    /// This pane has keyboard focus.
    pub focused: bool,
    /// Keyboard shortcuts.
    pub bindings: &'a Bindings,
    /// Middle click pastes (unless the program takes the mouse).
    pub middle_click_paste: bool,
    /// Right click pastes (PuTTY style) unless the program takes the mouse.
    pub right_click_paste: bool,
    /// Draw ligatures. Off uses plain per-character shaping.
    pub ligatures: bool,
    /// Shape that replaces the one the program asks for; `None` keeps the program's.
    pub cursor_shape: Option<CursorShape>,
    /// False during the dark half of a blink.
    pub cursor_on: bool,
    /// Characters that end a word.
    pub word_separators: &'a str,
    /// Weight of ordinary text and of bold text.
    pub weights: (iced::font::Weight, iced::font::Weight),
    /// Search matches to highlight.
    pub matches: &'a [term_core::Match],
    /// The match search is on now.
    pub current_match: Option<usize>,
}

#[derive(Default)]
pub struct State {
    modifiers: Modifiers,
    dragging: bool,
    /// What the pointer has selected so far. A quick click or tap is released before the widget
    /// is built again, so `self.selection` cannot be asked then.
    selected: Option<Selection>,
    last_grid: Option<(u16, u16)>,
    last_click: Option<(Instant, (i32, usize), u8)>,
    pressed_button: Option<MouseButton>,
}

fn color(c: Rgb) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

impl TerminalView<'_> {
    fn cell_at(&self, p: Point) -> (usize, usize) {
        let col = (p.x / self.metrics.width).floor().max(0.0) as usize;
        let row = (p.y / self.metrics.height).floor().max(0.0) as usize;
        (
            row.min(self.snapshot.rows.saturating_sub(1)),
            col.min(self.snapshot.cols.saturating_sub(1)),
        )
    }

    fn point_of(&self, row: usize, col: usize) -> (i32, usize) {
        (row as i32 - self.snapshot.display_offset as i32, col)
    }

    /// Widens a point to the word or line around it.
    fn expand(&self, mode: Mode, (line, col): (i32, usize), end: bool) -> (i32, usize) {
        let row = line + self.snapshot.display_offset as i32;
        let Ok(row) = usize::try_from(row) else {
            return (line, col);
        };
        if row >= self.snapshot.rows {
            return (line, col);
        }
        match mode {
            Mode::Simple => (line, col),
            Mode::Line => (
                line,
                if end {
                    self.snapshot.cols.saturating_sub(1)
                } else {
                    0
                },
            ),
            Mode::Word => {
                let is_word = |c: usize| {
                    self.snapshot.cell(row, c).is_some_and(|x| {
                        !x.ch.is_whitespace() && !self.word_separators.contains(x.ch)
                    })
                };
                let mut c = col;
                if end {
                    while c + 1 < self.snapshot.cols && is_word(c + 1) && is_word(col) {
                        c += 1;
                    }
                } else {
                    while c > 0 && is_word(c - 1) && is_word(col) {
                        c -= 1;
                    }
                }
                (line, c)
            }
        }
    }
}

fn button_of(b: Button) -> Option<MouseButton> {
    match b {
        Button::Left => Some(MouseButton::Left),
        Button::Middle => Some(MouseButton::Middle),
        Button::Right => Some(MouseButton::Right),
        _ => None,
    }
}

impl Program<Message> for TerminalView<'_> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let modes = &self.snapshot.modes;
        match event {
            Event::Window(iced::window::Event::RedrawRequested(_)) => {
                let grid = self.metrics.grid_for(bounds.width, bounds.height);
                let current = (self.snapshot.cols as u16, self.snapshot.rows as u16);
                if grid != current && state.last_grid != Some(grid) {
                    state.last_grid = Some(grid);
                    return Some(Action::publish(Message::Resize {
                        cols: grid.0,
                        rows: grid.1,
                    }));
                }
                if grid == current {
                    state.last_grid = None;
                }
                None
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.modifiers = *m;
                None
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                text,
                modifiers,
                physical_key,
                ..
            }) => {
                state.modifiers = *modifiers;
                if !self.focused {
                    return None;
                }
                let key = &input::shortcut_key(key, *physical_key, *modifiers);
                if let Some(cmd) = self
                    .bindings
                    .lookup(key, *modifiers, cfg!(target_os = "macos"))
                {
                    return Some(Action::publish(Message::Command(cmd)).and_capture());
                }
                let bytes = input::key_bytes(key, text.as_deref(), *modifiers, modes)?;
                Some(Action::publish(Message::Input(bytes)).and_capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let pos = cursor.position_in(bounds)?;
                let lines = match delta {
                    ScrollDelta::Lines { y, .. } => (*y * 3.0).round() as i32,
                    ScrollDelta::Pixels { y, .. } => (*y / self.metrics.height).round() as i32,
                };
                if lines == 0 {
                    return None;
                }
                let (row, col) = self.cell_at(pos);
                if modes.mouse_report && !state.modifiers.shift() {
                    let b = if lines > 0 {
                        MouseButton::WheelUp
                    } else {
                        MouseButton::WheelDown
                    };
                    let mut out = Vec::new();
                    for _ in 0..lines.unsigned_abs().min(10) {
                        out.extend(input::mouse_report(
                            b,
                            true,
                            col,
                            row,
                            state.modifiers,
                            modes,
                        )?);
                    }
                    return Some(Action::publish(Message::Input(out)).and_capture());
                }
                if modes.alt_screen && modes.alternate_scroll {
                    let key: &[u8] = match (lines > 0, modes.app_cursor) {
                        (true, true) => b"\x1bOA",
                        (true, false) => b"\x1b[A",
                        (false, true) => b"\x1bOB",
                        (false, false) => b"\x1b[B",
                    };
                    let out = key.repeat(lines.unsigned_abs().min(10) as usize);
                    return Some(Action::publish(Message::Input(out)).and_capture());
                }
                Some(Action::publish(Message::Scroll(lines)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(b)) => {
                let pos = cursor.position_in(bounds)?;
                if !self.focused {
                    return Some(Action::publish(Message::Focus).and_capture());
                }
                let (row, col) = self.cell_at(pos);
                let button = button_of(*b)?;
                let link_key = if cfg!(target_os = "macos") {
                    state.modifiers.logo()
                } else {
                    state.modifiers.control() && !state.modifiers.shift()
                };
                if button == MouseButton::Left && link_key {
                    let (line, col) = self.point_of(row, col);
                    return Some(Action::publish(Message::OpenLink(line, col)).and_capture());
                }
                if button == MouseButton::Left
                    && state.modifiers.alt()
                    && !modes.mouse_report
                    && !modes.alt_screen
                {
                    return Some(Action::publish(Message::MoveCursor(row, col)).and_capture());
                }
                if modes.mouse_report && !state.modifiers.shift() {
                    state.pressed_button = Some(button);
                    let out = input::mouse_report(button, true, col, row, state.modifiers, modes)?;
                    return Some(Action::publish(Message::Input(out)).and_capture());
                }
                if button == MouseButton::Middle && self.middle_click_paste {
                    return Some(Action::publish(Message::Command(Command::Paste)).and_capture());
                }
                if button == MouseButton::Right && self.right_click_paste {
                    return Some(Action::publish(Message::Command(Command::Paste)).and_capture());
                }
                if button != MouseButton::Left {
                    return None;
                }
                let at = self.point_of(row, col);
                let now = Instant::now();
                let count = match state.last_click {
                    Some((t, p, n))
                        if p == at && now.duration_since(t) < Duration::from_millis(400) =>
                    {
                        n % 3 + 1
                    }
                    _ => 1,
                };
                state.last_click = Some((now, at, count));
                let mode = match count {
                    2 => Mode::Word,
                    3 => Mode::Line,
                    _ => Mode::Simple,
                };
                state.dragging = true;
                let sel = Selection {
                    anchor: self.expand(mode, at, false),
                    head: self.expand(mode, at, true),
                    mode,
                };
                state.selected = Some(sel);
                Some(Action::publish(Message::Select(Some(sel))).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let pos = cursor.position_in(bounds)?;
                let (row, col) = self.cell_at(pos);
                if state.dragging {
                    let sel = state.selected?;
                    let at = self.point_of(row, col);
                    let (anchor, head) = if at >= sel.anchor {
                        (
                            self.expand(sel.mode, sel.anchor, false),
                            self.expand(sel.mode, at, true),
                        )
                    } else {
                        (
                            self.expand(sel.mode, sel.anchor, true),
                            self.expand(sel.mode, at, false),
                        )
                    };
                    let sel = Selection {
                        anchor,
                        head,
                        ..sel
                    };
                    state.selected = Some(sel);
                    return Some(Action::publish(Message::Select(Some(sel))).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(b)) => {
                let button = button_of(*b)?;
                if state.pressed_button == Some(button) {
                    state.pressed_button = None;
                    let pos = cursor.position_in(bounds)?;
                    let (row, col) = self.cell_at(pos);
                    let out = input::mouse_report(button, false, col, row, state.modifiers, modes)?;
                    return Some(Action::publish(Message::Input(out)).and_capture());
                }
                if state.dragging && button == MouseButton::Left {
                    state.dragging = false;
                    return state.selected.take().map(|s| {
                        Action::publish(if s.is_empty() {
                            Message::Select(None)
                        } else {
                            Message::SelectionDone
                        })
                    });
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let snap = self.snapshot;
        let m = self.metrics;
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            Color {
                a: self.opacity,
                ..color(snap.background)
            },
        );

        // Backgrounds: one rectangle per run of equal color.
        for row in 0..snap.rows {
            let y = row as f32 * m.height;
            let mut col = 0;
            while col < snap.cols {
                let bg = snap.cells[row * snap.cols + col].bg;
                let start = col;
                while col < snap.cols && snap.cells[row * snap.cols + col].bg == bg {
                    col += 1;
                }
                if bg != snap.background {
                    frame.fill_rectangle(
                        Point::new(start as f32 * m.width, y),
                        Size::new((col - start) as f32 * m.width + 0.5, m.height),
                        color(bg),
                    );
                }
            }
        }

        // Pictures, over the backgrounds and under the text.
        for spot in &snap.images {
            let rect = Rectangle {
                x: (spot.col as f32 * m.width).round(),
                y: (spot.row as f32 * m.height).round(),
                width: (f32::from(spot.placement.cols) * m.width).round(),
                height: (f32::from(spot.placement.rows) * m.height).round(),
            };
            frame.draw_image(
                rect,
                iced::advanced::image::Image::new(picture_handle(spot)),
            );
        }

        // Search matches.
        for (i, m) in self.matches.iter().enumerate() {
            let row = m.line + snap.display_offset as i32;
            let Ok(row) = usize::try_from(row) else {
                continue;
            };
            if row >= snap.rows {
                continue;
            }
            let current = self.current_match == Some(i);
            frame.fill_rectangle(
                Point::new(
                    m.start_col as f32 * self.metrics.width,
                    row as f32 * self.metrics.height,
                ),
                Size::new(
                    (m.end_col - m.start_col + 1) as f32 * self.metrics.width,
                    self.metrics.height,
                ),
                if current {
                    Color::from_rgba8(0xf0, 0xc6, 0x74, 0.75)
                } else {
                    Color::from_rgba8(0xf0, 0xc6, 0x74, 0.28)
                },
            );
        }

        // Selection.
        if let Some(sel) = self.selection {
            for row in 0..snap.rows {
                let line = row as i32 - snap.display_offset as i32;
                let mut col = 0;
                while col < snap.cols {
                    if !sel.contains(line, col) {
                        col += 1;
                        continue;
                    }
                    let start = col;
                    while col < snap.cols && sel.contains(line, col) {
                        col += 1;
                    }
                    frame.fill_rectangle(
                        Point::new(start as f32 * m.width, row as f32 * m.height),
                        Size::new((col - start) as f32 * m.width, m.height),
                        Color {
                            a: 0.45,
                            ..color(self.selection_color)
                        },
                    );
                }
            }
        }

        // Text: runs of cells with the same style are shaped together, so ligatures work.
        // Double-width characters are placed on their own so the grid never drifts.
        for row in 0..snap.rows {
            let y = row as f32 * m.height;
            let mut col = 0;
            while col < snap.cols {
                let cell = snap.cells[row * snap.cols + col];
                if cell.attrs.spacer || cell.ch == ' ' || cell.ch == '\0' {
                    col += 1;
                    continue;
                }
                if is_powerline(cell.ch) {
                    self.draw_powerline(&mut frame, cell.ch, col, y, color(cell.fg));
                    col += 1;
                    continue;
                }
                if crate::boxdraw::is_box(cell.ch) {
                    self.draw_box(&mut frame, cell.ch, col, y, color(cell.fg));
                    col += 1;
                    continue;
                }
                if is_symbol(cell.ch) {
                    self.draw_symbol(&mut frame, cell.ch, col, y, &cell);
                    col += 1;
                    continue;
                }
                let marks = snap.marks_at(row * snap.cols + col);
                if !marks.is_empty() {
                    // On its own, so that its marks are shaped with it and nothing shifts.
                    let text = format!("{}{marks}", cell.ch);
                    self.draw_marked(&mut frame, text, col, y, &cell);
                    col += if cell.attrs.wide { 2 } else { 1 };
                    continue;
                }
                if cell.attrs.wide {
                    self.draw_text(&mut frame, cell.ch.to_string(), col, y, &cell);
                    col += 2;
                    continue;
                }
                let start = col;
                let mut text = String::new();
                while col < snap.cols {
                    let c = snap.cells[row * snap.cols + col];
                    if c.attrs.wide
                        || is_powerline(c.ch)
                        || crate::boxdraw::is_box(c.ch)
                        || is_symbol(c.ch)
                        || !snap.marks_at(row * snap.cols + col).is_empty()
                        || c.fg != cell.fg
                        || c.attrs.bold != cell.attrs.bold
                        || c.attrs.italic != cell.attrs.italic
                    {
                        break;
                    }
                    if !c.attrs.spacer {
                        text.push(if c.ch == '\0' { ' ' } else { c.ch });
                    }
                    col += 1;
                }
                let trimmed = text.trim_end();
                if !trimmed.is_empty() {
                    self.draw_text(&mut frame, trimmed.to_string(), start, y, &cell);
                }
            }
        }

        // Underline and strikeout.
        for row in 0..snap.rows {
            for col in 0..snap.cols {
                let c = &snap.cells[row * snap.cols + col];
                let x = col as f32 * m.width;
                let y = row as f32 * m.height;
                if c.attrs.underline != Underline::None {
                    let ink = color(c.attrs.underline_color.unwrap_or(c.fg));
                    for (dx, dy, w) in underline_marks(c.attrs.underline, x, m.width) {
                        frame.fill_rectangle(
                            Point::new(x + dx, y + m.height - 2.0 + dy),
                            Size::new(w, 1.0),
                            ink,
                        );
                    }
                }
                if c.attrs.strikeout {
                    frame.fill_rectangle(
                        Point::new(x, y + m.height / 2.0),
                        Size::new(m.width, 1.0),
                        color(c.fg),
                    );
                }
            }
        }

        // Cursor.
        if let Some(cur) = snap.cursor.filter(|_| self.cursor_on || !self.focused) {
            let (x, y) = (cur.col as f32 * m.width, cur.row as f32 * m.height);
            let c = color(self.cursor_color);
            let shape = match (self.cursor_shape, cur.shape) {
                (Some(forced), CursorShape::Block | CursorShape::Beam | CursorShape::Underline) => {
                    forced
                }
                (_, own) => own,
            };
            match shape {
                CursorShape::Block => {
                    frame.fill_rectangle(Point::new(x, y), Size::new(m.width, m.height), c);
                    if let Some(cell) = snap.cell(cur.row, cur.col)
                        && cell.ch != ' '
                        && !cell.attrs.spacer
                    {
                        let mut inverted = *cell;
                        inverted.fg = snap.background;
                        self.draw_text(&mut frame, cell.ch.to_string(), cur.col, y, &inverted);
                    }
                }
                CursorShape::Underline => {
                    frame.fill_rectangle(
                        Point::new(x, y + m.height - 2.0),
                        Size::new(m.width, 2.0),
                        c,
                    );
                }
                CursorShape::Beam => {
                    frame.fill_rectangle(Point::new(x, y), Size::new(2.0, m.height), c);
                }
                CursorShape::HollowBlock => {
                    let outline = Path::rectangle(
                        Point::new(x + 0.5, y + 0.5),
                        Size::new(m.width - 1.0, m.height - 1.0),
                    );
                    frame.stroke(
                        &outline,
                        canvas::Stroke::default().with_color(c).with_width(1.0),
                    );
                }
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _s: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) && !self.snapshot.modes.mouse_report {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }
}

impl TerminalView<'_> {
    /// A box-drawing or block character, drawn as shapes that fill its cell exactly.
    fn draw_box(&self, frame: &mut Frame, ch: char, col: usize, y: f32, c: Color) {
        let m = self.metrics;
        // Whole pixels at both edges, so neighbouring cells meet without a seam or an overlap.
        let x0 = (col as f32 * m.width).round();
        let x1 = ((col + 1) as f32 * m.width).round();
        let y0 = y.round();
        let y1 = (y + m.height).round();
        let (w, h) = (x1 - x0, y1 - y0);
        let t = (m.font_size / 12.0).round().max(1.0);
        let Some(shape) = crate::boxdraw::shape(ch, w, h, t) else {
            return;
        };
        for p in &shape.pieces {
            frame.fill_rectangle(
                Point::new(x0 + p.rect[0], y0 + p.rect[1]),
                Size::new(p.rect[2] - p.rect[0], p.rect[3] - p.rect[1]),
                Color {
                    a: c.a * p.alpha,
                    ..c
                },
            );
        }
        let stroke = || canvas::Stroke::default().with_color(c).with_width(t);
        if let Some((right, down)) = shape.round {
            let (cx, cy) = (x0 + (w / 2.0).round(), y0 + (h / 2.0).round());
            let r = (w.min(h) / 2.0).floor().max(1.0);
            let (sx, sy) = (
                if right { 1.0 } else { -1.0 },
                if down { 1.0 } else { -1.0 },
            );
            let path = Path::new(|b| {
                b.move_to(Point::new(if right { x1 } else { x0 }, cy));
                b.line_to(Point::new(cx + sx * r, cy));
                b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx, cy + sy * r));
                b.line_to(Point::new(cx, if down { y1 } else { y0 }));
            });
            frame.stroke(&path, stroke());
        }
        if shape.slash {
            frame.stroke(
                &Path::line(Point::new(x1, y0), Point::new(x0, y1)),
                stroke(),
            );
        }
        if shape.backslash {
            frame.stroke(
                &Path::line(Point::new(x0, y0), Point::new(x1, y1)),
                stroke(),
            );
        }
    }

    /// A glyph from the symbols font, alone in its cell.
    fn draw_symbol(&self, frame: &mut Frame, ch: char, col: usize, y: f32, cell: &term_core::Cell) {
        frame.fill_text(Text {
            content: ch.to_string(),
            position: Point::new(col as f32 * self.metrics.width, y),
            color: color(cell.fg),
            size: Pixels(self.metrics.font_size),
            line_height: iced::advanced::text::LineHeight::Absolute(Pixels(self.metrics.height)),
            font: Font::with_name("Symbols Nerd Font Mono"),
            align_x: iced::advanced::text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: iced::advanced::text::Shaping::Basic,
            ..Text::default()
        });
    }

    /// The Powerline separators: triangles, chevrons, half circles and slashes.
    fn draw_powerline(&self, frame: &mut Frame, ch: char, col: usize, y: f32, c: Color) {
        let (w, h) = (self.metrics.width, self.metrics.height);
        let x = col as f32 * w;
        let p = |dx: f32, dy: f32| Point::new(x + dx, y + dy);
        // Reach a hair beyond the cell so there is no seam against the neighbour.
        let e = 0.5;
        let fill = |frame: &mut Frame, pts: &[Point]| {
            let path = Path::new(|b| {
                if let Some((first, rest)) = pts.split_first() {
                    b.move_to(*first);
                    for q in rest {
                        b.line_to(*q);
                    }
                    b.close();
                }
            });
            frame.fill(&path, c);
        };
        let stroke = |frame: &mut Frame, pts: &[Point]| {
            let path = Path::new(|b| {
                if let Some((first, rest)) = pts.split_first() {
                    b.move_to(*first);
                    for q in rest {
                        b.line_to(*q);
                    }
                }
            });
            frame.stroke(
                &path,
                canvas::Stroke::default().with_color(c).with_width(1.2),
            );
        };
        let half_circle = |frame: &mut Frame, right: bool, filled: bool| {
            let steps = 16;
            let mut pts = Vec::with_capacity(steps + 3);
            for i in 0..=steps {
                let a =
                    std::f32::consts::PI * (i as f32 / steps as f32) - std::f32::consts::FRAC_PI_2;
                let dx = a.cos() * w;
                let dy = h / 2.0 + a.sin() * h / 2.0;
                pts.push(if right { p(dx, dy) } else { p(w - dx, dy) });
            }
            if filled {
                fill(frame, &pts);
            } else {
                stroke(frame, &pts);
            }
        };
        match ch {
            '\u{e0b0}' => fill(frame, &[p(-e, -e), p(w, h / 2.0), p(-e, h + e)]),
            '\u{e0b1}' => stroke(frame, &[p(0.0, 0.0), p(w, h / 2.0), p(0.0, h)]),
            '\u{e0b2}' => fill(frame, &[p(w + e, -e), p(0.0, h / 2.0), p(w + e, h + e)]),
            '\u{e0b3}' => stroke(frame, &[p(w, 0.0), p(0.0, h / 2.0), p(w, h)]),
            '\u{e0b4}' => half_circle(frame, true, true),
            '\u{e0b5}' => half_circle(frame, true, false),
            '\u{e0b6}' => half_circle(frame, false, true),
            '\u{e0b7}' => half_circle(frame, false, false),
            '\u{e0b8}' => fill(frame, &[p(0.0, 0.0), p(0.0, h + e), p(w + e, h + e)]),
            '\u{e0b9}' | '\u{e0bf}' => stroke(frame, &[p(0.0, 0.0), p(w, h)]),
            '\u{e0ba}' => fill(frame, &[p(w + e, 0.0), p(w + e, h + e), p(0.0, h + e)]),
            '\u{e0bb}' | '\u{e0bd}' => stroke(frame, &[p(w, 0.0), p(0.0, h)]),
            '\u{e0bc}' => fill(frame, &[p(0.0, -e), p(w + e, -e), p(0.0, h)]),
            '\u{e0be}' => fill(frame, &[p(-e, -e), p(w, -e), p(w, h)]),
            _ => {}
        }
    }

    /// A character with its marks: shaped in full, whatever the ligature setting.
    fn draw_marked(
        &self,
        frame: &mut Frame,
        content: String,
        col: usize,
        y: f32,
        cell: &term_core::Cell,
    ) {
        self.draw_shaped(frame, content, col, y, cell, true);
    }

    fn draw_text(
        &self,
        frame: &mut Frame,
        content: String,
        col: usize,
        y: f32,
        cell: &term_core::Cell,
    ) {
        self.draw_shaped(frame, content, col, y, cell, self.ligatures);
    }

    fn draw_shaped(
        &self,
        frame: &mut Frame,
        content: String,
        col: usize,
        y: f32,
        cell: &term_core::Cell,
        full: bool,
    ) {
        let mut font = self.font;
        font.weight = if cell.attrs.bold {
            self.weights.1
        } else {
            self.weights.0
        };
        if cell.attrs.italic {
            font.style = iced::font::Style::Italic;
        }
        frame.fill_text(Text {
            content,
            position: Point::new(col as f32 * self.metrics.width, y),
            color: color(cell.fg),
            size: Pixels(self.metrics.font_size),
            line_height: iced::advanced::text::LineHeight::Absolute(Pixels(self.metrics.height)),
            font,
            align_x: iced::advanced::text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: if full {
                iced::advanced::text::Shaping::Advanced
            } else {
                iced::advanced::text::Shaping::Basic
            },
            ..Text::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{is_powerline, is_symbol};

    #[test]
    fn powerline_shapes_and_icons_are_told_apart() {
        for c in ['\u{e0b0}', '\u{e0b2}', '\u{e0b4}', '\u{e0bf}'] {
            assert!(is_powerline(c) && !is_symbol(c), "{c:?}");
        }
        // A Nerd Font icon (the folder in a prompt) and one from the plane-15 range.
        for c in ['\u{f07b}', '\u{e5ff}', '\u{f0001}'] {
            assert!(is_symbol(c) && !is_powerline(c), "{c:?}");
        }
        for c in ['a', 'я', '─', '█', '❯', ' '] {
            assert!(!is_symbol(c) && !is_powerline(c), "{c:?}");
        }
    }
}
