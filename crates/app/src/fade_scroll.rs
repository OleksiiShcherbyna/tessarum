//! A vertical scroll area with a thin bar that comes softly when you scroll or point at the
//! area, and fades away again when you leave it alone.
//!
//! The library's scroll area styles its bar by what the pointer does and has no notion of time,
//! so this wraps it: the wrapper keeps how visible the bar is, steps it while it changes, and
//! the bar's style reads it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::widget::{Scrollable, scrollable};
use iced::{Background, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

/// How long the bar stays after the last move or scroll.
const STAYS: Duration = Duration::from_millis(900);
/// Seconds to appear and to fade.
const IN: f32 = 0.15;
const OUT: f32 = 0.45;
const WIDTH: u32 = 4;

pub struct FadeScroll<'a, M> {
    inner: Scrollable<'a, M>,
    shown: Rc<Cell<f32>>,
}

/// A vertical scroll area whose bar keeps its distance from the content, so nothing runs under
/// it.
pub fn vscroll<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> FadeScroll<'a, M> {
    use scrollable::{Direction, Scrollbar};
    let shown = Rc::new(Cell::new(0.0_f32));
    let read = shown.clone();
    let inner = scrollable(content)
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(WIDTH)
                .scroller_width(WIDTH)
                .margin(2)
                .spacing(6),
        ))
        .style(move |theme: &Theme, status| {
            let held = matches!(
                status,
                scrollable::Status::Dragged {
                    is_vertical_scrollbar_dragged: true,
                    ..
                }
            );
            let on_bar = matches!(
                status,
                scrollable::Status::Hovered {
                    is_vertical_scrollbar_hovered: true,
                    ..
                }
            );
            let alpha = if held { 1.0 } else { read.get() };
            let ink = theme.palette().text;
            let mut style = scrollable::default(theme, status);
            style.vertical_rail.background = None;
            style.vertical_rail.scroller.background = Background::Color(Color {
                a: alpha * if held || on_bar { 0.55 } else { 0.28 },
                ..ink
            });
            style.vertical_rail.scroller.border.radius = (WIDTH as f32 / 2.0).into();
            style.vertical_rail.scroller.border.width = 0.0;
            style
        });
    FadeScroll { inner, shown }
}

impl<'a, M> FadeScroll<'a, M> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    pub fn anchor_bottom(mut self) -> Self {
        self.inner = self.inner.anchor_bottom();
        self
    }
}

impl<'a, M: 'a> From<FadeScroll<'a, M>> for Element<'a, M> {
    fn from(scroll: FadeScroll<'a, M>) -> Self {
        Element::new(Fading {
            inner: scroll.inner.into(),
            shown: scroll.shown,
        })
    }
}

struct Fading<'a, M> {
    inner: Element<'a, M>,
    shown: Rc<Cell<f32>>,
}

#[derive(Default)]
struct State {
    alpha: f32,
    /// The last time the area was scrolled or pointed at.
    used: Option<Instant>,
    frame: Option<Instant>,
}

/// How visible the bar is after `dt` more, on its way to being seen or not.
fn step(alpha: f32, wanted: bool, dt: f32) -> f32 {
    if wanted {
        (alpha + dt / IN).min(1.0)
    } else {
        (alpha - dt / OUT).max(0.0)
    }
}

impl<M> Widget<M, Theme, Renderer> for Fading<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.inner));
    }

    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.inner.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.inner
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.inner
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::CursorMoved { .. })
                if over =>
            {
                state.used = Some(Instant::now());
                shell.request_redraw();
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) => {
                let now = *now;
                let until = state.used.map(|t| t + STAYS);
                let wanted = until.is_some_and(|t| now < t);
                let dt = state
                    .frame
                    .map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32())
                    .min(0.05);
                state.alpha = step(state.alpha, wanted, dt);
                let moving = state.alpha > 0.0 && state.alpha < 1.0;
                state.frame = moving.then_some(now);
                if moving || (!wanted && state.alpha > 0.0) {
                    shell.request_redraw();
                } else if wanted {
                    if state.alpha < 1.0 {
                        shell.request_redraw();
                    } else if let Some(t) = until {
                        // Nothing to draw until it is time to go.
                        shell.request_redraw_at(t);
                    }
                }
            }
            _ => {}
        }
        self.shown.set(state.alpha);
        self.inner.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.shown.set(tree.state.downcast_ref::<State>().alpha);
        self.inner.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.inner.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn the_bar_comes_quickly_and_goes_slowly_and_stops_at_the_ends() {
        assert_eq!(step(0.0, true, 0.15), 1.0);
        assert!(step(1.0, false, 0.15) > 0.6);
        assert_eq!(step(0.1, false, 1.0), 0.0);
        assert_eq!(step(0.9, true, 1.0), 1.0);
    }
}
