//! The AI chat: a panel on the right of the window. You pick who answers (a signed-in Claude
//! Code or Codex, or a provider whose API key you stored) and which model, and talk to it.
//!
//! Nothing from the terminal is sent: only what is typed here. The model gets no tools and can
//! run nothing; a command in an answer can be copied or typed at your prompt, not run.

use std::collections::HashMap;

use iced::widget::{Column, column, container, rich_text, row, scrollable, text};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Theme};
use term_ui::workspace::PaneId;

use crate::icons::{Icon, icon};
use crate::kit::{self, button};
use crate::models::{self, Model};
use crate::tokens::{Tokens, radius};

/// The panel at its widest; a small window gives it less.
const WIDTH: f32 = 380.0;
/// The conversation sent along is cut to about this many characters, the oldest first.
const MOST_SENT: usize = 24_000;

/// Who can answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    Claude,
    Codex,
    Anthropic,
    OpenAi,
    OpenRouter,
}

impl Backend {
    /// The provider id of an API backend; `None` for a program.
    pub fn provider(self) -> Option<&'static str> {
        match self {
            Backend::Anthropic => Some("anthropic"),
            Backend::OpenAi => Some("openai"),
            Backend::OpenRouter => Some("openrouter"),
            Backend::Claude | Backend::Codex => None,
        }
    }

    /// The name in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Backend::Claude => "claude",
            Backend::Codex => "codex",
            Backend::Anthropic => "anthropic",
            Backend::OpenAi => "openai",
            Backend::OpenRouter => "openrouter",
        }
    }

    pub const ALL: [Backend; 5] = [
        Backend::Claude,
        Backend::Codex,
        Backend::Anthropic,
        Backend::OpenAi,
        Backend::OpenRouter,
    ];

    pub fn from_id(id: &str) -> Option<Backend> {
        Backend::ALL.into_iter().find(|b| b.id() == id)
    }
}

impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Backend::Claude => "Claude Code",
            Backend::Codex => "Codex",
            Backend::Anthropic => "Anthropic API",
            Backend::OpenAi => "OpenAI API",
            Backend::OpenRouter => "OpenRouter",
        })
    }
}

/// Who answers, as chosen in the settings: somebody, or whoever answers the other questions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice(pub Option<Backend>);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(b) => b.fmt(f),
            None => f.write_str(crate::i18n::tr("Automatic")),
        }
    }
}

/// One message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub mine: bool,
    pub text: String,
    /// The answer did not come: the text says why, and it is not sent back to the model.
    pub failed: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Input(String),
    Send,
    Answer(u64, Result<String, String>),
    Pick(Backend),
    Model(Model),
    /// What a provider says it has.
    Listed(Backend, Vec<Model>),
    Clear,
    Close,
    Focus,
    Copy(String),
    Type(String),
    Settings,
}

/// What the window has to do for the chat.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Ask {
        backend: Backend,
        /// Empty: the backend's own choice.
        model: String,
        prompt: String,
        ticket: u64,
    },
    Copy(String),
    Type(String),
    Settings,
    Closed,
}

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    /// The keyboard is here, not in the terminal.
    pub focused: bool,
    input: String,
    pub turns: Vec<Turn>,
    /// Who can answer on this computer, found when the panel is opened.
    pub backends: Vec<Backend>,
    pub backend: Option<Backend>,
    /// The id of the chosen model; empty leaves the choice to whoever answers.
    model: String,
    /// The models each one has.
    lists: HashMap<Backend, Vec<Model>>,
    /// The question waited for. An answer with another number is out of date.
    waiting: Option<u64>,
    ticket: u64,
}

impl Chat {
    /// Takes note of who can answer now; keeps the choice while it still can.
    pub fn offer(&mut self, backends: Vec<Backend>, usual: Option<Backend>) {
        if !self.backend.is_some_and(|b| backends.contains(&b)) {
            self.backend = usual
                .filter(|b| backends.contains(b))
                .or_else(|| backends.first().copied());
            self.model.clear();
        }
        for b in &backends {
            let known = models::known(*b);
            // A provider's own list, fetched earlier, is better than none.
            if !known.is_empty() || !self.lists.contains_key(b) {
                self.lists.insert(*b, known);
            }
        }
        self.backends = backends;
    }

    /// Takes the choice written in the settings. Who cannot answer on this computer is passed
    /// over, and the model goes with the one it was chosen for.
    pub fn prefer(&mut self, provider: &str, model: &str) {
        let wanted = Backend::from_id(provider);
        if let Some(b) = wanted
            && self.backends.contains(&b)
        {
            self.backend = Some(b);
        }
        self.model = if wanted == self.backend {
            model.to_string()
        } else {
            String::new()
        };
    }

    /// What to write in the settings for the choice made in the panel.
    pub fn choice(&self) -> Option<(&'static str, &str)> {
        Some((self.backend?.id(), &self.model))
    }

    /// The models to choose from: the choice left to whoever answers, then what they have.
    pub fn models(&self, backend: Backend) -> Vec<Model> {
        let mut list = vec![Model::default_choice()];
        match self.lists.get(&backend) {
            Some(known) => list.extend(known.iter().cloned()),
            None => list.extend(models::known(backend)),
        }
        list
    }

    /// The entry of the list for a model id. One the list does not have (written by hand, or
    /// the list is not here yet) is shown by its id.
    pub fn model_of(&self, backend: Backend, id: &str) -> Model {
        self.models(backend)
            .into_iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| Model::new(id, id))
    }

    /// How much of a window this wide the panel takes.
    pub fn width(&self, window: f32) -> f32 {
        if self.open {
            WIDTH.min(window * 0.45).max(240.0)
        } else {
            0.0
        }
    }

    pub fn update(&mut self, msg: Msg) -> Option<Action> {
        match msg {
            Msg::Input(s) => {
                self.input = s;
                self.focused = true;
            }
            Msg::Focus => self.focused = true,
            Msg::Send => {
                let question = self.input.trim().to_string();
                let backend = self.backend?;
                if question.is_empty() || self.waiting.is_some() {
                    return None;
                }
                self.input.clear();
                self.turns.push(Turn {
                    mine: true,
                    text: question,
                    failed: false,
                });
                self.ticket += 1;
                self.waiting = Some(self.ticket);
                let model = self.model.clone();
                return Some(Action::Ask {
                    backend,
                    model,
                    prompt: self.prompt(),
                    ticket: self.ticket,
                });
            }
            Msg::Answer(ticket, answer) => {
                if self.waiting == Some(ticket) {
                    self.waiting = None;
                    let failed = answer.is_err();
                    let text = answer.unwrap_or_else(|e| e);
                    self.turns.push(Turn {
                        mine: false,
                        text,
                        failed,
                    });
                }
            }
            Msg::Pick(b) => {
                if self.backend != Some(b) {
                    self.backend = Some(b);
                    self.model.clear();
                }
            }
            Msg::Model(m) => self.model = m.id,
            Msg::Listed(backend, list) => {
                // Nothing back (no network, a refused key) leaves what there was.
                if !list.is_empty() {
                    self.lists.insert(backend, list);
                }
            }
            Msg::Clear => {
                self.turns.clear();
                self.waiting = None;
            }
            Msg::Close => {
                self.open = false;
                self.focused = false;
                return Some(Action::Closed);
            }
            Msg::Copy(s) => return Some(Action::Copy(s)),
            Msg::Type(s) => {
                self.focused = false;
                return Some(Action::Type(s));
            }
            Msg::Settings => {
                self.focused = false;
                return Some(Action::Settings);
            }
        }
        None
    }

    /// What is sent: the question alone, or with the conversation before it.
    fn prompt(&self) -> String {
        let said: Vec<&Turn> = self.turns.iter().filter(|t| !t.failed).collect();
        if let [only] = said.as_slice() {
            return only.text.clone();
        }
        let mut lines = Vec::new();
        let mut size = 0;
        for turn in said.iter().rev() {
            let who = if turn.mine { "User" } else { "Assistant" };
            let line = format!("{who}: {}", turn.text);
            size += line.len();
            // The question itself is sent whatever its size.
            if size > MOST_SENT && !lines.is_empty() {
                break;
            }
            lines.push(line);
        }
        lines.reverse();
        format!(
            "The conversation so far. Answer the last message of the user.\n\n{}",
            lines.join("\n\n")
        )
    }

    pub fn view<'a>(
        &'a self,
        theme: &Theme,
        mono: Font,
        pane: PaneId,
        width: f32,
    ) -> Element<'a, Msg> {
        let tk = kit::tk(theme);
        let tool = |glyph: Icon, label: &'static str, msg: Msg| {
            kit::hint(
                button(icon(glyph, 12.0).center())
                    .padding([5, 8])
                    .style(kit::ghost)
                    .on_press(msg),
                label,
                None,
            )
        };
        let head = row![
            text(crate::i18n::tr("AI chat")).size(14).width(Fill),
            tool(Icon::Trash, "New chat", Msg::Clear),
            tool(Icon::Close, "Close", Msg::Close),
        ]
        .spacing(2)
        .align_y(iced::Center);
        let choice = self.backend.map(|backend| {
            column![
                kit::pick_list(self.backends.clone(), Some(backend), Msg::Pick)
                    .text_size(12)
                    .width(Fill),
                kit::pick_list(
                    self.models(backend),
                    Some(self.model_of(backend, &self.model)),
                    Msg::Model,
                )
                .text_size(12)
                .width(Fill),
            ]
            .spacing(6)
        });

        let mut talk = Column::new().spacing(12).width(Fill);
        if self.backend.is_none() {
            talk = talk
                .push(
                    text(crate::i18n::tr(
                        "No model is connected yet. Sign in to Claude Code or Codex, or add an API key in Settings, AI agents.",
                    ))
                    .size(13)
                    .color(tk.text_muted),
                )
                .push(
                    button(text(crate::i18n::tr("Open settings")).size(13))
                        .style(kit::primary)
                        .on_press(Msg::Settings),
                );
        } else if self.turns.is_empty() {
            talk = talk.push(
                text(crate::i18n::tr(
                    "Ask anything. Only what you type here is sent, nothing from the terminal.",
                ))
                .size(13)
                .color(tk.text_muted),
            );
        }
        for turn in &self.turns {
            talk = talk.push(said(turn, tk, mono, pane));
        }
        if self.waiting.is_some() {
            talk = talk.push(
                text(crate::i18n::tr("Thinking…"))
                    .size(13)
                    .color(tk.text_muted),
            );
        }

        let ready = self.backend.is_some() && self.waiting.is_none() && !self.input.is_empty();
        let send = button(icon(Icon::ArrowUp, 13.0).center())
            .padding([8, 11])
            .style(kit::primary)
            .on_press_maybe(ready.then_some(Msg::Send));
        let ask = row![
            kit::text_input(crate::i18n::tr("Message"), &self.input)
                .id(input_id())
                .on_input(Msg::Input)
                .on_submit(Msg::Send)
                .size(13)
                .padding([8, 12])
                .width(Fill),
            send,
        ]
        .spacing(6)
        .align_y(iced::Center);

        let body = column![
            head,
            choice,
            scrollable(container(talk).padding(iced::Padding::ZERO.right(10)))
                .anchor_bottom()
                .height(Fill),
            ask,
        ]
        .spacing(10)
        .padding(12);
        // A press anywhere in the panel brings the keyboard here.
        iced::widget::mouse_area(
            container(body)
                .width(Length::Fixed(width))
                .height(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tk.surface_1)),
                    border: Border {
                        color: tk.border_default,
                        width: 1.0,
                        radius: 0.0.into(),
                    },
                    ..container::Style::default()
                }),
        )
        .on_press(Msg::Focus)
        .into()
    }
}

pub fn input_id() -> iced::widget::Id {
    iced::widget::Id::new("chat-input")
}

/// One message: mine in a tinted box to the right, an answer as formatted text.
fn said<'a>(turn: &'a Turn, tk: Tokens, mono: Font, pane: PaneId) -> Element<'a, Msg> {
    if turn.mine {
        let bubble = container(text(turn.text.as_str()).size(13))
            .padding([8, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.22,
                    ..tk.accent
                })),
                border: Border {
                    radius: radius::MD.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        return container(bubble)
            .padding(iced::Padding::ZERO.left(36))
            .align_right(Fill)
            .into();
    }
    if turn.failed {
        return text(turn.text.as_str()).size(13).color(tk.danger).into();
    }
    let mut blocks = Column::new().spacing(8).width(Fill);
    for block in crate::answer::parse(&turn.text) {
        blocks = blocks.push(crate::answer::block_view(
            block,
            pane,
            tk,
            mono,
            &|_, command| Msg::Type(command),
            &Msg::Copy,
        ));
    }
    let copy = button(
        row![
            icon(Icon::Copy, 11.0),
            rich_text![iced::widget::span::<(), Font>(crate::i18n::tr("Copy"))].size(11)
        ]
        .spacing(5)
        .align_y(iced::Center),
    )
    .padding([2, 6])
    .style(kit::ghost)
    .on_press(Msg::Copy(turn.text.clone()));
    column![blocks, copy].spacing(4).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Chat {
        let mut c = Chat::default();
        c.offer(vec![Backend::Claude, Backend::Anthropic], None);
        c
    }

    fn send(c: &mut Chat, text: &str) -> Option<Action> {
        c.update(Msg::Input(text.into()));
        c.update(Msg::Send)
    }

    #[test]
    fn a_question_goes_to_the_chosen_model_and_the_conversation_goes_with_the_next() {
        let mut c = ready();
        c.update(Msg::Pick(Backend::Anthropic));
        c.update(Msg::Model(Model::new("claude-opus-5-6", "Claude Opus 5.6")));
        assert_eq!(
            send(&mut c, " hello "),
            Some(Action::Ask {
                backend: Backend::Anthropic,
                model: "claude-opus-5-6".into(),
                prompt: "hello".into(),
                ticket: 1
            })
        );
        // One question at a time.
        assert_eq!(send(&mut c, "again"), None);
        c.update(Msg::Answer(1, Err("no network".into())));
        c.update(Msg::Answer(1, Ok("late".into())));
        assert_eq!(
            c.turns.len(),
            2,
            "a second answer to one question is dropped"
        );
        let Some(Action::Ask { prompt, .. }) = send(&mut c, "and now?") else {
            panic!("not asked");
        };
        assert!(prompt.contains("User: hello") && prompt.ends_with("User: and now?"));
        assert!(!prompt.contains("no network"), "a failure is not sent back");
    }

    #[test]
    fn an_answer_to_a_cleared_chat_is_dropped() {
        let mut c = ready();
        send(&mut c, "q");
        c.update(Msg::Clear);
        c.update(Msg::Answer(1, Ok("old".into())));
        assert!(c.turns.is_empty());
    }

    #[test]
    fn the_choice_is_taken_from_the_settings_and_given_back_to_them() {
        let mut c = ready();
        c.prefer("anthropic", "claude-opus-5-6");
        assert_eq!(c.choice(), Some(("anthropic", "claude-opus-5-6")));
        // Codex is not on this computer: the choice stays, its model is not passed to another.
        c.prefer("codex", "gpt-x");
        assert_eq!(c.choice(), Some(("anthropic", "")));
    }

    #[test]
    fn the_choice_stays_while_it_can_answer() {
        let mut c = ready();
        c.update(Msg::Pick(Backend::Anthropic));
        c.offer(vec![Backend::Claude, Backend::Anthropic], None);
        assert_eq!(c.backend, Some(Backend::Anthropic));
        c.offer(vec![Backend::Codex], None);
        assert_eq!(c.backend, Some(Backend::Codex));
        c.offer(Vec::new(), None);
        assert_eq!(c.backend, None);
        assert_eq!(send(&mut c, "q"), None);
    }
}
