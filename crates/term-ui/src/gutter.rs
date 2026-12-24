//! The marks beside the screen: one line for each command that ran, in the colour of how it
//! ended. A click copies what the command printed.

use iced::widget::canvas::{Action, Frame, Geometry, Path, Program};
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, mouse};
use term_core::VisibleBlock;

/// The column of marks of one pane.
pub struct Gutter<'a> {
    /// The commands in view.
    pub blocks: &'a [VisibleBlock],
    /// The height of a row of text.
    pub row: f32,
    /// The colour of a command that ended well.
    pub ok: Color,
    /// Of one that failed.
    pub failed: Color,
    /// Of one that runs, or whose end the shell did not tell.
    pub other: Color,
}

/// The mark the pointer is on.
#[derive(Default)]
pub struct Hover(Option<usize>);

impl Gutter<'_> {
    fn at(&self, p: Point) -> Option<&VisibleBlock> {
        let row = (p.y / self.row).floor();
        if row < 0.0 {
            return None;
        }
        let row = row as usize;
        self.blocks
            .iter()
            .find(|b| b.rows.0 <= row && row <= b.rows.1)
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
        let under = cursor.position_in(bounds).and_then(|p| self.at(p));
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
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for b in self.blocks {
            let colour = match b.exit {
                Some(0) => self.ok,
                Some(_) => self.failed,
                None => self.other,
            };
            let hot = state.0 == Some(b.index);
            // Quiet until wanted, except for what went wrong.
            let alpha = match (hot, b.exit) {
                (true, _) => 1.0,
                (false, Some(0)) => 0.55,
                (false, _) => 0.85,
            };
            let width = if hot { 5.0_f32 } else { 3.0 }.min(bounds.width);
            let top = b.rows.0 as f32 * self.row + 2.0;
            let height = ((b.rows.1 - b.rows.0 + 1) as f32 * self.row - 4.0).max(width);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new((bounds.width - width) / 2.0, top),
                    Size::new(width, height),
                    (width / 2.0).into(),
                ),
                colour.scale_alpha(alpha),
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Hover,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match cursor.position_in(bounds).and_then(|p| self.at(p)) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}
