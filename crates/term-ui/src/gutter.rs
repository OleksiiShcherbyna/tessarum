//! The marks of the "command marks" plugin: a dot at the right of the line of each command that
//! ended. Pointing at one says what a click does. They are on the right because the left edge
//! brings out the list of servers, and only on the command's own line: a long command, such as a
//! session on a server, would otherwise be a stripe down the window.

use iced::widget::canvas::{Action, Frame, Geometry, Path, Program, Text};
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};
use term_core::VisibleBlock;

/// The marks of one pane. The canvas lies over the right side of the pane, wide enough for the
/// words; only its last `edge` points take the pointer.
pub struct Gutter<'a> {
    /// The commands in view.
    pub blocks: &'a [VisibleBlock],
    /// The height of a row of text.
    pub row: f32,
    /// How wide the strip of dots at the right is.
    pub edge: f32,
    /// Mark commands that ended well too.
    pub successful: bool,
    /// What a click does, in words.
    pub label: &'a str,
    /// The colour of a command that ended well.
    pub ok: Color,
    /// Of one that failed.
    pub failed: Color,
    /// Behind the words.
    pub paper: Color,
    /// The words.
    pub ink: Color,
}

/// The mark the pointer is on.
#[derive(Default)]
pub struct Hover(Option<usize>);

impl Gutter<'_> {
    /// A command still running has no mark, and neither has one whose line is above the view.
    fn marked(&self, b: &VisibleBlock) -> bool {
        b.command.is_some() && !b.running && b.exit.is_some_and(|code| self.successful || code != 0)
    }

    fn at(&self, p: Point, width: f32) -> Option<&VisibleBlock> {
        let row = (p.y / self.row).floor();
        if row < 0.0 || p.x < width - self.edge {
            return None;
        }
        let row = row as usize;
        self.blocks
            .iter()
            .find(|b| self.marked(b) && b.command == Some(row))
    }

    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<&VisibleBlock> {
        cursor
            .position_in(bounds)
            .and_then(|p| self.at(p, bounds.width))
    }
}

/// A click on the mark of the command with this place in the list of blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pressed(pub usize);

impl Program<Pressed> for Gutter<'_> {
    type State = Hover;

    fn update(
        &self,
        state: &mut Hover,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Pressed>> {
        let under = self.under(bounds, cursor);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                under.map(|b| Action::publish(Pressed(b.index)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let now = under.map(|b| b.index);
                (now != state.0).then(|| {
                    state.0 = now;
                    Action::request_redraw()
                })
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Hover,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        // The state is from the last move; what is under the pointer now is what counts.
        let under = self
            .under(bounds, cursor)
            .map(|b| b.index)
            .filter(|i| state.0.is_none_or(|s| s == *i));
        for (b, row) in self
            .blocks
            .iter()
            .filter(|b| self.marked(b))
            .filter_map(|b| b.command.map(|row| (b, row)))
        {
            let failed = b.exit != Some(0);
            let hot = under == Some(b.index);
            let colour = if failed { self.failed } else { self.ok };
            // Quiet until wanted, except for what went wrong.
            let alpha = if hot || failed { 1.0 } else { 0.8 };
            let middle = (row as f32 + 0.5) * self.row;
            let centre = Point::new(bounds.width - self.edge / 2.0, middle);
            frame.fill(
                &Path::circle(centre, if hot { 5.5 } else { 4.5 }),
                colour.scale_alpha(alpha),
            );
            if !hot {
                continue;
            }
            let size = (self.row * 0.68).clamp(11.0, 13.0);
            let words = match b.exit {
                Some(code) if code != 0 => format!("exit {code} · {}", self.label),
                _ => self.label.to_string(),
            };
            let wide = words.chars().count() as f32 * size * 0.56 + 18.0;
            let high = size + 10.0;
            let right = bounds.width - self.edge - 2.0;
            let top = (middle - high / 2.0).max(0.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(right - wide, top),
                    Size::new(wide, high),
                    6.0.into(),
                ),
                self.paper,
            );
            frame.fill_text(Text {
                content: words,
                position: Point::new(right - wide / 2.0, top + high / 2.0),
                color: self.ink,
                size: Pixels(size),
                align_x: iced::widget::text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Hover,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match self.under(bounds, cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(index: usize, rows: (usize, usize), exit: Option<i32>, above: bool) -> VisibleBlock {
        VisibleBlock {
            index,
            rows,
            exit,
            running: exit.is_none(),
            above,
            // The second row of the block, under an empty line of the prompt.
            command: (!above).then_some(rows.0 + 1),
        }
    }

    fn marks(blocks: &[VisibleBlock], successful: bool) -> Gutter<'_> {
        Gutter {
            blocks,
            row: 10.0,
            edge: 14.0,
            successful,
            label: "Copy output",
            ok: Color::BLACK,
            failed: Color::BLACK,
            paper: Color::BLACK,
            ink: Color::WHITE,
        }
    }

    #[test]
    fn a_mark_is_at_the_right_of_the_line_of_a_command_that_ended() {
        let blocks = [
            block(0, (0, 2), Some(1), true),
            block(1, (3, 4), Some(1), false),
            block(2, (5, 8), Some(0), false),
            block(3, (9, 40), None, false),
        ];
        let at = |successful, x, y| {
            marks(&blocks, successful)
                .at(Point::new(x, y), 200.0)
                .map(|b| b.index)
        };
        assert_eq!(at(false, 195.0, 45.0), Some(1));
        assert_eq!(at(false, 195.0, 35.0), None, "the empty line of the prompt");
        assert_eq!(at(false, 5.0, 45.0), None, "the left edge");
        assert_eq!(at(true, 195.0, 5.0), None, "its line is above the view");
        assert_eq!(at(false, 195.0, 65.0), None, "it ended well");
        assert_eq!(at(true, 195.0, 65.0), Some(2));
        assert_eq!(at(true, 195.0, 105.0), None, "it still runs");
    }
}
