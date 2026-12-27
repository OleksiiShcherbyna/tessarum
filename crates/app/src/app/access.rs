//! What a screen reader is told: the tabs, the terminal in front, and what is asked or said over
//! it. Words are put together only once somebody has asked.

use super::*;
use iced::advanced::widget::{Id, Operation, operation::Outcome};

/// Reads the words off the widgets on screen, in the order they are laid out. The toolkit's own
/// text reports itself; a field, and what is typed into it, is left out.
#[derive(Default)]
pub(super) struct Words(Vec<String>);

impl Operation<Vec<String>> for Words {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Vec<String>>)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, _bounds: iced::Rectangle, text: &str) {
        // An icon is a character of its own font, with no words in it.
        if text.chars().any(char::is_alphanumeric) {
            self.0.push(text.to_string());
        }
    }

    fn finish(&self) -> Outcome<Vec<String>> {
        Outcome::Some(self.0.clone())
    }
}

impl App {
    /// What is on screen, in words. It goes to the person's own screen reader, so nothing that
    /// can be seen is left out; a passphrase being typed is not part of it.
    pub(super) fn screen_words(&self) -> term_access::Screen {
        let tr = crate::i18n::tr;
        let front = self.workspace.active_pane();
        let tabs = self
            .workspace
            .tabs()
            .iter()
            .map(|t| {
                let panes = t.root.panes();
                let shown = front.is_some_and(|p| panes.contains(&p));
                let pane = front.filter(|_| shown).or_else(|| panes.first().copied());
                (pane.map_or_else(String::new, |p| self.tab_name(p)), shown)
            })
            .collect();
        let pane = front.and_then(|id| self.panes.get(&id));
        let lines = pane.map_or_else(Vec::new, |p| {
            p.snapshot
                .text()
                .lines()
                .map(|l| l.trim_end().to_string())
                .collect()
        });
        // The column counts cells; the line has one character for a wide one.
        let cursor = pane
            .and_then(|p| p.snapshot.cursor.as_ref())
            .map(|c| (c.row, c.col));
        let says = if let Some(m) = &self.pending_mcp {
            Some(format!("{}: {}", m.place, visible(&m.text)))
        } else if let Some(d) = &self.danger {
            Some(format!("{}: {}", d.server, visible(&d.command)))
        } else if let Some(p) = &self.pending_paste {
            Some(format!("{} {}", tr("Paste this text?"), visible(&p.text)))
        } else if self.pending_close.is_some() {
            Some(tr("Close").to_string())
        } else if self.unlock.is_some() {
            Some(tr("Unlock the vault").to_string())
        } else {
            self.notice.clone()
        };
        // Answers are drawn as styled text, which says nothing of itself.
        let mut page = self.page.clone();
        if self.chat.open {
            let answer = self.chat.turns.iter().rev().find(|t| !t.mine);
            page.extend(answer.map(|t| t.text.clone()));
        }
        if let Some(Ok(answer)) = self.ai_answer.as_ref().and_then(|c| c.body.as_ref()) {
            page.push(answer.clone());
        }
        term_access::Screen {
            page,
            title: self.title.clone(),
            tabs,
            lines,
            cursor,
            says,
        }
    }

    /// Reads the words on the window again, while somebody listens.
    pub(super) fn read_window(&self) -> Task<Msg> {
        if !term_access::watched() {
            return Task::none();
        }
        iced::advanced::widget::operate(Words::default()).map(Msg::Words)
    }

    /// Tells the system what changed. The first call puts the bridge on the window.
    pub(super) fn tell_screen_reader(&mut self) -> Task<Msg> {
        if self.heard.is_some() && !term_access::watched() {
            return Task::none();
        }
        let screen = if term_access::watched() {
            self.screen_words()
        } else {
            term_access::Screen::default()
        };
        if self.heard.as_ref() == Some(&screen) {
            return Task::none();
        }
        window::oldest().and_then({
            // Kept only when there is a window to tell: before that the next call tries again.
            move |id| {
                let screen = screen.clone();
                window::run(id, move |w| {
                    term_access::show(w, screen.clone());
                    screen
                })
                .map(Msg::Heard)
            }
        })
    }
}

/// Somebody started to read the window.
pub(super) fn access_events() -> impl iced::futures::Stream<Item = Msg> {
    term_access::activations().map(|()| Msg::Watched)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;
    use iced::advanced::renderer::Headless;

    #[test]
    fn the_words_of_the_settings_are_read_off_the_window() {
        let (mut app, _) = App::boot();
        app.paths = None;
        crate::i18n::set(crate::i18n::Lang::En);
        app.open_settings();
        let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            iced::Font::DEFAULT,
            iced::Pixels(14.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer");
        let mut ui = iced_runtime::UserInterface::build(
            app.view(),
            iced::Size::new(1280.0, 800.0),
            iced_runtime::user_interface::Cache::default(),
            &mut renderer,
        );
        let mut words = Words::default();
        ui.operate(
            &renderer,
            &mut iced::advanced::widget::operation::black_box(&mut words),
        );
        assert!(words.0.iter().any(|w| w == "Settings"), "{:?}", words.0);
        assert!(words.0.len() > 10, "{:?}", words.0);
    }
}
