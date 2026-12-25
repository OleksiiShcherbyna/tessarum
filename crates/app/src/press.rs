//! The buttons of the window: iced's own, which can also be reached with Tab and pressed with
//! Enter or Space. A button reached that way wears a ring; any click takes it off again.

use iced::advanced::widget::{Operation, Tree, operation::Focusable, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::keyboard::{self, key::Named};
use iced::widget::button::{Button, Status, Style};
use iced::{
    Border, Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme, Vector, mouse,
};

use crate::kit::tk;

/// What a `use` of `button` brings in: the function below and, under the same name, the
/// styles of iced's buttons.
pub mod button {
    pub use iced::widget::button::*;
}

/// A button with `content` in it.
pub fn button<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>) -> Press<'a, M> {
    Press {
        inner: Button::new(content),
        message: None,
    }
}

/// A button the keyboard reaches.
pub struct Press<'a, M> {
    inner: Button<'a, M>,
    message: Option<M>,
}

impl<'a, M: Clone + 'a> Press<'a, M> {
    pub fn on_press(mut self, message: M) -> Self {
        self.message = Some(message.clone());
        self.inner = self.inner.on_press(message);
        self
    }

    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.message.clone_from(&message);
        self.inner = self.inner.on_press_maybe(message);
        self
    }

    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.inner = self.inner.style(style);
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.inner = self.inner.clip(clip);
        self
    }
}

impl<'a, M: Clone + 'a> From<Press<'a, M>> for Element<'a, M> {
    fn from(press: Press<'a, M>) -> Self {
        Element::new(Reached {
            content: press.inner.into(),
            message: press.message,
        })
    }
}

struct Reached<'a, M> {
    content: Element<'a, M>,
    message: Option<M>,
}

#[derive(Default)]
struct Keyboard {
    focused: bool,
}

impl Focusable for Keyboard {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Reached<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Keyboard>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Keyboard::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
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
        if self.message.is_some() {
            operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<Keyboard>());
        }
        self.content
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
        let state = tree.state.downcast_mut::<Keyboard>();
        if state.focused {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                    state.focused = false;
                    shell.request_redraw();
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(Named::Enter | Named::Space),
                    repeat: false,
                    ..
                }) if !shell.is_event_captured() => {
                    if let Some(message) = &self.message {
                        shell.publish(message.clone());
                        shell.capture_event();
                        return;
                    }
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if tree.state.downcast_ref::<Keyboard>().focused {
            renderer::Renderer::fill_quad(
                renderer,
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        color: tk(theme).focus_ring,
                        width: 2.0,
                        radius: crate::tokens::radius::MD.into(),
                    },
                    ..renderer::Quad::default()
                },
                iced::Color::TRANSPARENT,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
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
        self.content.as_widget_mut().overlay(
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
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::operation::{Outcome, focusable};
    use iced::widget::column;
    use iced_runtime::{UserInterface, user_interface::Cache};

    use super::*;

    #[test]
    fn tab_reaches_a_button_and_enter_presses_it() {
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            iced::Font::DEFAULT,
            iced::Pixels(14.0),
            None,
        ))
        .expect("renderer");
        let view: Element<'_, u8> = column![
            button("one").on_press(1),
            button("off"),
            button("two").on_press(2),
        ]
        .into();
        let mut ui =
            UserInterface::build(view, Size::new(300.0, 300.0), Cache::new(), &mut renderer);
        let press = |ui: &mut UserInterface<'_, u8, Theme, Renderer>,
                     renderer: &mut Renderer,
                     tabs: usize| {
            for _ in 0..tabs {
                let mut next: Box<dyn Operation> = Box::new(focusable::focus_next::<()>());
                loop {
                    ui.operate(renderer, &mut *next);
                    match next.finish() {
                        Outcome::Chain(more) => next = more,
                        _ => break,
                    }
                }
            }
            let mut sent = Vec::new();
            let key = keyboard::Key::Named(Named::Enter);
            let _ = ui.update(
                &[Event::Keyboard(keyboard::Event::KeyPressed {
                    key: key.clone(),
                    modified_key: key,
                    physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::default(),
                    text: None,
                    repeat: false,
                })],
                mouse::Cursor::Unavailable,
                renderer,
                &mut iced::advanced::clipboard::Null,
                &mut sent,
            );
            sent
        };
        assert!(press(&mut ui, &mut renderer, 0).is_empty());
        assert_eq!(press(&mut ui, &mut renderer, 1), [1]);
        // A button that does nothing is passed over.
        assert_eq!(press(&mut ui, &mut renderer, 1), [2]);
    }
}
