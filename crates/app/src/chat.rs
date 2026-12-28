//! The AI chat: a panel on the right of the window. You pick who answers (a signed-in Claude
//! Code or Codex, or a provider whose API key you stored) and which model, and talk to it.
//!
//! Nothing from the terminal is sent unless asked for: a piece attached to one question, or, while
//! the person has switched it on, the end of the active terminal with each. The model gets no
//! tools and runs nothing by itself. A command in an answer can be copied, typed at your prompt,
//! or run there after you have read it and said yes; what it printed then goes back, with secrets
//! hidden, and the answer goes on from it.

use std::collections::HashMap;

use iced::widget::{Column, column, container, rich_text, row, text};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Theme};
use term_ui::workspace::PaneId;

use crate::icons::{Icon, icon};
use crate::kit::{self, button};
use crate::models::{self, Model};
use crate::tokens::{Tokens, radius};

/// The panel at its widest; a small window gives it less.
pub const WIDTH: f32 = 380.0;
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
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Turn {
    pub mine: bool,
    pub text: String,
    /// What was attached from the terminal to this question, secrets already hidden.
    #[serde(default)]
    pub attached: String,
    /// The answer did not come: the text says why, and it is not sent back to the model.
    pub failed: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Input(String),
    Send,
    Answer(u64, Result<String, String>),
    /// A piece of the answer being written.
    Delta(u64, String),
    Stop,
    Attach(Source),
    Attached(Option<String>),
    Detach,
    /// Send the end of the active terminal with each question, or stop doing that.
    Follow(bool),
    Pick(Backend),
    Model(Model),
    /// What a provider says it has.
    Listed(Backend, Vec<Model>),
    Clear,
    /// Put this conversation away and start another.
    New,
    /// Show the conversations put away, or hide them.
    History,
    /// Go back to one of them.
    Open(usize),
    /// Switch on the marking of commands for this server's profile.
    MarkCommands(String),
    Close,
    Focus,
    Copy(String),
    Type(String),
    /// Run a command of an answer, once the person has said yes.
    Run(String),
    /// What it printed. The number is the conversation that asked.
    Ran(u64, String),
    Settings,
}

/// What of the terminal can go with a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Selection,
    LastOutput,
    /// What the active terminal shows, with some of what scrolled above it.
    Screen,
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
    /// Ask the person, run it, and bring back what it printed.
    Run {
        command: String,
        conversation: u64,
    },
    Attach(Source),
    Stop,
    Settings,
    MarkCommands(String),
    Closed,
}

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    /// The keyboard is here, not in the terminal.
    pub focused: bool,
    input: String,
    pub turns: Vec<Turn>,
    /// Taken from the terminal for the next question.
    attached: Option<String>,
    /// Each question takes the end of the active terminal along. Off again at the next launch.
    follow: bool,
    /// The answer as far as it has come.
    partial: String,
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
    /// Counts the conversations: what a command of a cleared one printed is dropped.
    conversation: u64,
    /// The conversations put away, the newest last.
    past: Vec<Vec<Turn>>,
    /// Their list is shown in place of the conversation.
    history: bool,
    /// A server's profile where a command could not be run for want of marks.
    pub unmarked: Option<String>,
}

/// How many conversations are kept besides the one in front.
const MOST_PAST: usize = 20;

/// What is kept between launches. A file of an earlier version is the turns alone.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Kept {
    current: Vec<Turn>,
    past: Vec<Vec<Turn>>,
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

    /// The conversations to keep for the next launch; failures are not worth keeping.
    pub fn to_text(&self) -> String {
        let kept = |turns: &[Turn]| {
            let whole: Vec<Turn> = turns.iter().filter(|t| !t.failed).cloned().collect();
            whole[whole.len().saturating_sub(100)..].to_vec()
        };
        serde_json::to_string(&Kept {
            current: kept(&self.turns),
            past: self.past.iter().map(|t| kept(t)).collect(),
        })
        .unwrap_or_default()
    }

    /// Takes up what was kept; a file that cannot be read is no conversation.
    pub fn restore(&mut self, text: &str) {
        let kept = serde_json::from_str::<Kept>(text).unwrap_or_else(|_| Kept {
            current: serde_json::from_str(text).unwrap_or_default(),
            past: Vec::new(),
        });
        (self.turns, self.past) = (kept.current, kept.past);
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

    /// Sending now would be a question that wants the screen: it is on, a question is written and
    /// nothing was attached by hand.
    pub fn wants_screen(&self, msg: &Msg) -> bool {
        matches!(msg, Msg::Send)
            && self.follow
            && self.attached.is_none()
            && self.waiting.is_none()
            && self.backend.is_some()
            && !self.input.trim().is_empty()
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
                let attached = self.attached.take().unwrap_or_default();
                return Some(self.ask(backend, question, attached));
            }
            Msg::Run(command) => {
                self.focused = false;
                return Some(Action::Run {
                    command,
                    conversation: self.conversation,
                });
            }
            Msg::Ran(conversation, printed) => {
                if conversation != self.conversation {
                    return None;
                }
                match self.backend {
                    Some(backend) if self.waiting.is_none() => {
                        let said = crate::i18n::tr("I ran the command.").to_string();
                        return Some(self.ask(backend, said, printed));
                    }
                    // Another answer is being written: it goes with the next question.
                    _ => self.attached = Some(printed),
                }
            }
            Msg::Answer(ticket, answer) => {
                if self.waiting == Some(ticket) {
                    self.waiting = None;
                    let failed = answer.is_err();
                    // What had come of a failed answer is shown with the reason, as a failed
                    // turn: nothing in it can be typed at the prompt.
                    let text = match answer {
                        Ok(text) => text,
                        Err(why) if self.partial.is_empty() => why,
                        Err(why) => format!("{}\n\n{why}", self.partial),
                    };
                    self.partial.clear();
                    self.turns.push(Turn {
                        mine: false,
                        text,
                        attached: String::new(),
                        failed,
                    });
                }
            }
            Msg::Delta(ticket, piece) => {
                if self.waiting == Some(ticket) {
                    self.partial.push_str(&piece);
                }
            }
            Msg::Stop => {
                if self.waiting.take().is_some() {
                    // What had come stays; without any, the question is left unanswered.
                    let text = std::mem::take(&mut self.partial);
                    if !text.is_empty() {
                        // Stopped inside a block of code, its command is not whole.
                        let cut = text.matches("```").count() % 2 == 1;
                        self.turns.push(Turn {
                            mine: false,
                            text,
                            attached: String::new(),
                            failed: cut,
                        });
                    }
                    return Some(Action::Stop);
                }
            }
            Msg::Attach(source) => return Some(Action::Attach(source)),
            Msg::Attached(text) => self.attached = text,
            Msg::Detach => self.attached = None,
            Msg::Follow(on) => self.follow = on,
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
            Msg::New => {
                let stop = self.leave();
                self.history = false;
                return stop.then_some(Action::Stop);
            }
            Msg::History => self.history = !self.history && !self.past.is_empty(),
            Msg::Open(i) => {
                if i < self.past.len() {
                    let wanted = self.past.remove(i);
                    let stop = self.leave();
                    self.turns = wanted;
                    self.history = false;
                    return stop.then_some(Action::Stop);
                }
            }
            Msg::MarkCommands(profile) => {
                self.unmarked = None;
                return Some(Action::MarkCommands(profile));
            }
            Msg::Clear => {
                self.history = false;
                self.unmarked = None;
                self.conversation += 1;
                self.turns.clear();
                self.attached = None;
                self.partial.clear();
                if self.waiting.take().is_some() {
                    return Some(Action::Stop);
                }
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

    /// Puts the conversation in front away, and says whether an answer was still coming.
    fn leave(&mut self) -> bool {
        let stop = self.waiting.take().is_some();
        self.conversation += 1;
        self.partial.clear();
        self.attached = None;
        self.unmarked = None;
        let turns = std::mem::take(&mut self.turns);
        if turns.iter().any(|t| !t.failed) {
            self.past.push(turns);
            let extra = self.past.len().saturating_sub(MOST_PAST);
            self.past.drain(..extra);
        }
        stop
    }

    /// Whether there is anything to keep.
    pub fn is_empty(&self) -> bool {
        self.turns.is_empty() && self.past.is_empty()
    }

    /// Puts a turn of the person's into the conversation and asks for the answer.
    fn ask(&mut self, backend: Backend, question: String, attached: String) -> Action {
        self.turns.push(Turn {
            mine: true,
            text: question,
            attached,
            failed: false,
        });
        self.partial.clear();
        self.ticket += 1;
        self.waiting = Some(self.ticket);
        Action::Ask {
            backend,
            model: self.model.clone(),
            prompt: self.prompt(),
            ticket: self.ticket,
        }
    }

    /// What is sent: the question alone, or with the conversation before it.
    fn prompt(&self) -> String {
        let said: Vec<&Turn> = self.turns.iter().filter(|t| !t.failed).collect();
        let whole = |t: &Turn| {
            if t.attached.is_empty() {
                t.text.clone()
            } else {
                format!("{}\n\nFrom the terminal:\n```\n{}\n```", t.text, t.attached)
            }
        };
        if let [only] = said.as_slice() {
            return whole(only);
        }
        let mut lines = Vec::new();
        let mut size = 0;
        for turn in said.iter().rev() {
            let who = if turn.mine { "User" } else { "Assistant" };
            let line = format!("{who}: {}", whole(turn));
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
        let mut head = row![
            text(crate::i18n::tr("AI chat")).size(14).width(Fill),
            tool(Icon::Plus, "New chat", Msg::New),
        ]
        .spacing(6)
        .align_y(iced::Center);
        // A button is there when it has something to do.
        if !self.past.is_empty() {
            head = head.push(tool(Icon::Book, "Earlier chats", Msg::History));
        }
        if !self.turns.is_empty() {
            head = head.push(tool(Icon::Trash, "Delete this chat", Msg::Clear));
        }
        let head = head.push(tool(Icon::Close, "Close", Msg::Close));
        let choice = self.backend.map(|backend| {
            row![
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
                    "Ask anything. Only what you type here and what you attach is sent.",
                ))
                .size(13)
                .color(tk.text_muted),
            );
        }
        for turn in &self.turns {
            talk = talk.push(said(turn, tk, mono, pane));
        }
        if self.waiting.is_some() {
            talk = talk.push(if self.partial.is_empty() {
                text(crate::i18n::tr("Thinking…"))
                    .size(13)
                    .color(tk.text_muted)
                    .into()
            } else {
                written(&self.partial, tk, mono, pane)
            });
        }

        if let Some(profile) = &self.unmarked {
            talk = talk
                .push(
                    text(crate::i18n::tr(
                        "To run commands from the chat, this server has to mark them. It takes effect in a new tab.",
                    ))
                    .size(13)
                    .color(tk.text_muted),
                )
                .push(
                    button(text(crate::i18n::tr("Switch on")).size(13))
                        .style(kit::primary)
                        .on_press(Msg::MarkCommands(profile.clone())),
                );
        }
        if self.history {
            talk = Column::new().spacing(4).width(Fill);
            for (i, turns) in self.past.iter().enumerate().rev() {
                let first = turns.first().map_or("", |t| t.text.as_str());
                let name: String = first
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(60)
                    .collect();
                talk = talk.push(
                    button(text(name).size(13))
                        .width(Fill)
                        .padding([6, 8])
                        .style(kit::ghost)
                        .on_press(Msg::Open(i)),
                );
            }
        }

        let ready = self.backend.is_some() && self.waiting.is_none() && !self.input.is_empty();
        // While an answer is coming the same button stops it.
        let send: Element<'a, Msg> = if self.waiting.is_some() {
            kit::hint(
                button(icon(Icon::Stop, 13.0).center())
                    .padding([8, 11])
                    .style(kit::secondary)
                    .on_press(Msg::Stop),
                "Stop",
                None,
            )
        } else {
            button(icon(Icon::ArrowUp, 13.0).center())
                .padding([8, 11])
                .style(kit::primary)
                .on_press_maybe(ready.then_some(Msg::Send))
                .into()
        };
        let take = |glyph: Icon, label: &'static str, source: Source| {
            button(
                row![
                    icon(glyph, 11.0),
                    text(crate::i18n::tr(label))
                        .size(12)
                        .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(iced::Center),
            )
            .padding([3, 8])
            .style(kit::ghost)
            .on_press(Msg::Attach(source))
        };
        let from_terminal: Element<'a, Msg> = match &self.attached {
            Some(taken) => row![
                icon(Icon::Terminal, 11.0).color(tk.accent),
                text(lines_of(taken)).size(12).color(tk.accent).width(Fill),
                tool(Icon::Close, "Remove", Msg::Detach),
            ]
            .spacing(6)
            .align_y(iced::Center)
            .into(),
            None => row![
                take(Icon::Copy, "Selection", Source::Selection),
                take(Icon::Terminal, "Last output", Source::LastOutput),
            ]
            .spacing(4)
            .into(),
        };
        let follow = button(
            row![
                icon(
                    if self.follow {
                        Icon::Check
                    } else {
                        Icon::Terminal
                    },
                    11.0
                ),
                text(crate::i18n::tr(if self.follow {
                    "The screen goes with each question"
                } else {
                    "Send the screen with each question"
                }))
                .size(12),
            ]
            .spacing(4)
            .align_y(iced::Center),
        )
        .padding([3, 8])
        .style(if self.follow {
            kit::secondary
        } else {
            kit::ghost
        })
        .on_press(Msg::Follow(!self.follow));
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
            crate::tokens::vscroll(container(talk).padding(iced::Padding::ZERO.right(4)))
                .anchor_bottom()
                .height(Fill),
            from_terminal,
            follow,
            ask,
        ]
        .spacing(8)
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
        let mut mine = Column::new().spacing(4).align_x(iced::Right).push(bubble);
        if !turn.attached.is_empty() {
            mine = mine.push(text(lines_of(&turn.attached)).size(11).color(tk.text_muted));
        }
        return container(mine)
            .padding(iced::Padding::ZERO.left(36))
            .align_right(Fill)
            .into();
    }
    if turn.failed {
        return text(turn.text.as_str()).size(13).color(tk.danger).into();
    }
    written(&turn.text, tk, mono, pane)
}

/// How much is attached, in words.
fn lines_of(text: &str) -> String {
    crate::i18n::tr("From the terminal, lines: {n}")
        .replace("{n}", &text.lines().count().to_string())
}

/// An answer: words, and commands that can be copied or typed.
fn written<'a>(answer: &str, tk: Tokens, mono: Font, pane: PaneId) -> Element<'a, Msg> {
    let mut blocks = Column::new().spacing(8).width(Fill);
    for block in crate::answer::parse(answer) {
        blocks = blocks.push(crate::answer::block_view(
            block,
            pane,
            tk,
            mono,
            &|_, command| Msg::Type(command),
            &Msg::Copy,
            Some(&Msg::Run),
        ));
    }
    let copy = button(
        row![
            icon(Icon::Copy, 11.0),
            rich_text![iced::widget::span::<(), Font>(crate::i18n::tr("Copy"))].size(11)
        ]
        .spacing(4)
        .align_y(iced::Center),
    )
    .padding([2, 6])
    .style(kit::ghost)
    .on_press(Msg::Copy(answer.to_string()));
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
    fn the_screen_is_wanted_only_while_switched_on_and_for_a_real_question() {
        let mut c = ready();
        c.update(Msg::Input("why?".into()));
        assert!(!c.wants_screen(&Msg::Send), "off unless switched on");
        c.update(Msg::Follow(true));
        assert!(c.wants_screen(&Msg::Send));
        assert!(!c.wants_screen(&Msg::Stop));
        c.update(Msg::Attached(Some("chosen by hand".into())));
        assert!(!c.wants_screen(&Msg::Send), "what was chosen goes instead");
        c.update(Msg::Detach);
        c.update(Msg::Input("   ".into()));
        assert!(!c.wants_screen(&Msg::Send));
    }

    #[test]
    fn what_a_command_printed_goes_back_and_the_answer_goes_on() {
        let mut c = ready();
        send(&mut c, "how full is the disk");
        c.update(Msg::Answer(1, Ok("```\ndf -h\n```".into())));
        let Some(Action::Run { conversation, .. }) = c.update(Msg::Run("df -h".into())) else {
            panic!("the window is asked to run it");
        };
        let Some(Action::Ask { prompt, .. }) =
            c.update(Msg::Ran(conversation, "output:\n/ 58%".into()))
        else {
            panic!("the model is shown the output");
        };
        assert!(prompt.contains("/ 58%"));
        c.update(Msg::Clear);
        assert!(c.update(Msg::Ran(conversation, "late".into())).is_none());
        assert!(c.turns.is_empty());
    }

    #[test]
    fn earlier_conversations_are_kept_and_come_back() {
        let mut c = ready();
        send(&mut c, "first");
        c.update(Msg::Answer(1, Ok("one".into())));
        c.update(Msg::New);
        assert!(c.turns.is_empty());
        send(&mut c, "second");
        c.update(Msg::Open(0));
        assert_eq!(c.turns[0].text, "first");
        let mut other = ready();
        other.restore(&c.to_text());
        assert_eq!(other.turns[0].text, "first");
        other.update(Msg::Open(0));
        assert_eq!(other.turns[0].text, "second");
        // A file of the version before held one conversation.
        other.restore(r#"[{"mine":true,"text":"old","failed":false}]"#);
        assert_eq!(other.turns[0].text, "old");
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
