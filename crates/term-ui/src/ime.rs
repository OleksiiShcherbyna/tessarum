//! Input methods: text composed from several key presses (Chinese, Japanese, Korean, dead keys).
//!
//! The widget draws nothing and takes no room of its own. It asks the window for the input
//! method while the terminal has the keyboard, shows what is being composed beside the cursor,
//! and hands over the text once it is chosen.

use iced::advanced::input_method::{Event as Ime, InputMethod, Preedit, Purpose};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector, window};

/// Asks for the input method on behalf of one terminal.
pub struct ImeInput<M> {
    /// The cell of the cursor, measured from the corner of the text.
    cursor: Rectangle,
    /// What to do with the text once it is composed.
    commit: Box<dyn Fn(String) -> M>,
}

impl<M> ImeInput<M> {
    /// For a terminal whose cursor cell is `cursor`, from the corner of its text.
    pub fn new(cursor: Rectangle, commit: impl Fn(String) -> M + 'static) -> Self {
        Self {
            cursor,
            commit: Box::new(commit),
        }
    }
}

/// What is being composed.
#[derive(Default)]
struct State {
    preedit: Option<Preedit>,
}

impl<M, Theme, Renderer: renderer::Renderer> Widget<M, Theme, Renderer> for ImeInput<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::InputMethod(Ime::Opened | Ime::Closed) => {
                state.preedit = None;
                shell.request_redraw();
            }
            Event::InputMethod(Ime::Preedit(content, selection)) => {
                state.preedit = (!content.is_empty()).then(|| Preedit {
                    content: content.clone(),
                    selection: selection.clone(),
                    text_size: None,
                });
                shell.request_redraw();
            }
            Event::InputMethod(Ime::Commit(text)) => {
                state.preedit = None;
                shell.publish((self.commit)(text.clone()));
                shell.capture_event();
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                let origin: Point = layout.position();
                shell.request_input_method(&InputMethod::Enabled {
                    cursor: self.cursor + Vector::new(origin.x, origin.y),
                    purpose: Purpose::Terminal,
                    preedit: state.preedit.as_ref().map(Preedit::as_ref),
                });
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}

impl<'a, M: 'a, Theme: 'a, Renderer: renderer::Renderer + 'a> From<ImeInput<M>>
    for Element<'a, M, Theme, Renderer>
{
    fn from(ime: ImeInput<M>) -> Self {
        Element::new(ime)
    }
}
