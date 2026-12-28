//! The boxes drawn over the window.

use super::*;
use iced::widget::column;
use term_config::Density;

/// A box just under the top of the window that takes its own presses.
pub(super) fn top_box<'a>(content: impl Into<Element<'a, Msg>>, width: f32) -> Element<'a, Msg> {
    let bar = container(content)
        .padding(8)
        .max_width(width)
        .style(crate::tokens::raised);
    container(iced::widget::opaque(bar))
        .width(Fill)
        .padding([TAB_BAR + 8.0, 12.0])
        .center_x(Fill)
        .align_top(Fill)
        .into()
}

/// The box under the buttons: what to tell the model about the text, in as many words as wanted.
pub(super) fn detail_box(d: &AiDetail, width: f32) -> Element<'_, Msg> {
    let words = text_editor(&d.words)
        .id(iced::widget::Id::new("detail"))
        .placeholder(crate::i18n::tr(
            "Describe the problem, or what you want done",
        ))
        .size(13)
        .height(78)
        .style(crate::kit::editor)
        .on_action(Msg::AiDetailEdit)
        .key_binding(|press| {
            use text_editor::{Binding, KeyPress};
            let KeyPress { key, modifiers, .. } = &press;
            match key {
                // Enter asks; Shift+Enter is a new line.
                keyboard::Key::Named(keyboard::key::Named::Enter) if modifiers.shift() => {
                    Some(Binding::Enter)
                }
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    Some(Binding::Custom(Msg::AiDetailGo(false)))
                }
                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                    Some(Binding::Custom(Msg::AiDetailClose))
                }
                _ => Binding::from_key_press(press),
            }
        });
    let head = row![
        icon(Icon::Agent, 12.0),
        text(crate::i18n::tr("Tell more")).size(12).width(Fill),
        button(icon(Icon::Close, 9.0))
            .padding(4)
            .style(button::text)
            .on_press(Msg::AiDetailClose),
    ]
    .spacing(8)
    .align_y(iced::Center);
    let actions = row![
        text(crate::i18n::tr("Shift+Enter: new line"))
            .size(11)
            .style(crate::kit::muted)
            .width(Fill),
        crate::segments::segmented(vec![
            (
                text(crate::i18n::tr("Explain")).size(12).into(),
                Msg::AiDetailGo(false),
            ),
            (
                text(crate::i18n::tr("Fix")).size(12).into(),
                Msg::AiDetailGo(true),
            ),
        ]),
    ]
    .spacing(8)
    .align_y(iced::Center);
    container(column![head, words, actions].spacing(8))
        .padding(10)
        .width(width)
        .style(crate::answer::glass_panel)
        .into()
}

pub(super) fn zsend_bar(typed: &str) -> Element<'_, Msg> {
    top_box(
        column![
            text(crate::i18n::tr(
                "The other side waits for files (ZMODEM or trz). Paths, separated by ;"
            ))
            .size(13),
            row![
                crate::kit::text_input("~/file.zip; /tmp/notes.txt", typed)
                    .id(iced::widget::Id::new("zsend"))
                    .on_input(Msg::ZsendInput)
                    .on_submit(Msg::ZsendDone)
                    .width(Fill),
                button(text(crate::i18n::tr("Send")).size(13))
                    .style(crate::kit::primary)
                    .on_press(Msg::ZsendDone),
                button(text(crate::i18n::tr("Cancel")).size(13))
                    .on_press(Msg::ZsendCancel)
                    .style(crate::kit::secondary),
            ]
            .spacing(8)
            .align_y(iced::Center),
        ]
        .spacing(8),
        DIALOG,
    )
}

pub(super) fn ask_bar(a: &AskAi) -> Element<'_, Msg> {
    top_box(
        row![
            icon(Icon::Agent, 13.0).style(crate::kit::muted),
            crate::kit::text_input(
                crate::i18n::tr(if a.busy {
                    "Asking…"
                } else {
                    "Describe what you want to do"
                }),
                &a.text
            )
            .id(iced::widget::Id::new("ask-ai"))
            .on_input(Msg::AskInput)
            .on_submit(Msg::AskGo)
            .width(Fill),
        ]
        .spacing(8)
        .align_y(iced::Center),
        470.0,
    )
}

pub(super) fn rename_bar(r: &Rename) -> Element<'_, Msg> {
    top_box(
        row![
            text(crate::i18n::tr("Tab name")).size(13),
            crate::kit::text_input(
                crate::i18n::tr("empty restores the automatic name"),
                &r.text
            )
            .id(iced::widget::Id::new("rename"))
            .on_input(Msg::RenameInput)
            .on_submit(Msg::RenameDone)
            .width(Fill),
            button(text(crate::i18n::tr("Rename")).size(13))
                .style(crate::kit::primary)
                .on_press(Msg::RenameDone),
        ]
        .spacing(8)
        .align_y(iced::Center),
        480.0,
    )
}

/// How many palette lines fit in a window this tall.
pub(super) fn palette_rows(window: Size, density: Density) -> usize {
    let row = density.pick(26.0, 32.0, 40.0);
    let most = density.pick(16, 12, 10);
    (((window.height - TAB_BAR - 148.0) / row).max(0.0) as usize).clamp(4, most)
}

/// What stands to the right of a line in the palette: its keys, or what tells it from its
/// neighbours. Never the name the program knows it by.
fn beside<'a>(p: &'a CommandPalette, item: &'a palette::Item) -> &'a str {
    match &item.action {
        palette::Action::Builtin(_) => p.keys.get(&item.hint).map_or("", String::as_str),
        palette::Action::Profile(_)
        | palette::Action::GoTo(_)
        | palette::Action::Recall(_)
        | palette::Action::Plugin { .. } => {
            if item.hint.starts_with("agent.") {
                ""
            } else {
                &item.hint
            }
        }
        _ => "",
    }
}

pub(super) fn palette_view(p: &CommandPalette, window: Size, density: Density) -> Element<'_, Msg> {
    let shown = palette::filter(&p.items, &p.query);
    let mut list = Column::new().spacing(1);
    // The list moves along with the highlight.
    let rows = palette_rows(window, density);
    let first = (p.selected + 1).saturating_sub(rows);
    for (row_index, i) in shown.iter().enumerate().skip(first).take(rows) {
        let item = &p.items[*i];
        let selected = row_index == p.selected;
        list = list.push(
            button(
                row![
                    text(item.title.as_str()).size(14).width(Fill),
                    text(beside(p, item)).size(12).style(crate::kit::muted),
                ]
                .spacing(12)
                .align_y(iced::Center),
            )
            .width(Fill)
            .padding([density.pick(3, 6, 10), 10])
            .style(move |t: &Theme, status| {
                let text_color = t.palette().text;
                button::Style {
                    background: (selected || matches!(status, button::Status::Hovered)).then(
                        || {
                            Background::Color(if selected {
                                crate::kit::tk(t).accent_subtle
                            } else {
                                Color {
                                    a: 0.08,
                                    ..text_color
                                }
                            })
                        },
                    ),
                    text_color,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Msg::PaletteRun(Some(row_index))),
        );
    }
    if shown.is_empty() {
        list = list.push(
            text(crate::i18n::tr("Nothing matches"))
                .size(13)
                .style(crate::kit::muted),
        );
    }
    let panel = container(
        column![
            crate::kit::text_input(crate::i18n::tr("Type a command"), &p.query)
                .id(iced::widget::Id::new("palette"))
                .on_input(Msg::PaletteInput)
                .on_submit(Msg::PaletteRun(None))
                .size(15)
                .padding(8),
            list,
            text(crate::i18n::tr("↑↓ choose · Enter run · Esc close"))
                .size(11)
                .style(crate::kit::muted),
        ]
        .spacing(8),
    )
    .padding(10)
    .max_width(560)
    .style(crate::tokens::raised);
    container(iced::widget::opaque(panel))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .padding(iced::Padding {
            top: TAB_BAR + 24.0,
            left: 8.0,
            right: 8.0,
            bottom: 0.0,
        })
        .into()
}

/// Applies the paste settings: trims blank space around the text and, if asked, turns line breaks
/// into spaces.
pub(super) fn prepare_paste(text: &str, t: &term_config::Terminal) -> String {
    let text = if t.trim_paste { text.trim() } else { text };
    // Not where a comment would take the commands after it along: they would be lost unseen.
    if t.paste_newlines_as_spaces && !crate::answer::a_comment_would_swallow(text) {
        text.replace("\r\n", " ").replace(['\n', '\r'], " ")
    } else {
        text.to_string()
    }
}

pub(super) fn unlock_dialog(u: &Unlock) -> Element<'_, Msg> {
    let mut col = column![
        text(crate::i18n::tr("Unlock the vault")).size(18),
        text(crate::i18n::tr(
            "Type the vault passphrase. It is checked on this computer and never stored."
        ))
        .size(13),
        crate::kit::text_input(crate::i18n::tr("Passphrase"), &u.pass)
            .id(iced::widget::Id::new("unlock"))
            .secure(true)
            .on_input(Msg::UnlockInput)
            .on_submit(Msg::UnlockSubmit)
            .width(Fill),
    ]
    .spacing(12);
    if let Some(e) = &u.error {
        col = col.push(text(e.as_str()).size(13).style(crate::kit::danger_text));
    }
    col = col.push(actions(
        button(text(crate::i18n::tr("Cancel")))
            .style(crate::kit::secondary)
            .on_press(Msg::UnlockCancel)
            .into(),
        button(text(crate::i18n::tr("Unlock")))
            .style(crate::kit::primary)
            .on_press(Msg::UnlockSubmit)
            .into(),
    ));
    modal(col, DIALOG)
}

/// The text of a dialog's preview: scrolls, and leaves room for the buttons under it.
pub(super) fn preview<'a>(shown: String, window: Size, taken: f32) -> Element<'a, Msg> {
    container(
        crate::tokens::vscroll(
            container(text(shown).font(Font::MONOSPACE).size(13))
                .padding(8)
                .width(Fill),
        )
        .height(Length::Shrink),
    )
    .max_height((window.height - taken).clamp(48.0, 320.0))
    .width(Fill)
    .style(crate::kit::card_raised)
    .into()
}

pub(super) fn paste_dialog(p: &PendingPaste, window: Size, picked: bool) -> Element<'_, Msg> {
    let reasons: Vec<&str> = p
        .warnings
        .iter()
        .map(|w| {
            crate::i18n::tr(match w {
                Warning::ControlCharacters => "it contains control characters",
                Warning::MultipleLines => "it contains several lines, which the shell runs at once",
                Warning::PasteEndMarker => "it tries to end the paste early",
            })
        })
        .collect();
    modal(
        column![
            text(crate::i18n::tr("Paste this text?")).size(18),
            text(crate::i18n::trf("Careful: {}.", &[&reasons.join("; ")])),
            preview(visible(&p.text), window, 260.0),
            actions(
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::ringed(crate::kit::secondary, !picked))
                    .on_press(Msg::CancelPaste)
                    .into(),
                button(text(crate::i18n::tr("Paste anyway")))
                    .on_press(Msg::ConfirmPaste)
                    .style(crate::kit::ringed(crate::kit::danger, picked))
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG_WIDE,
    )
}

pub(super) fn mcp_dialog(m: &McpSend, window: Size, picked: bool) -> Element<'_, Msg> {
    let (question, yes) = if m.chat {
        ("Run this command from the chat?", "Run it")
    } else if m.run {
        ("An agent wants to run a command.", "Run it")
    } else {
        ("An agent wants to type into a terminal.", "Type it")
    };
    let goes = m.chat.then(|| {
        text(crate::i18n::tr(
            "What it prints goes to the chat's model, with secrets hidden.",
        ))
        .size(13)
        .style(crate::kit::muted)
    });
    let mut warnings = Vec::new();
    if m.production {
        warnings.push(crate::i18n::tr("This is a production server."));
    }
    if m.run && crate::guard::dangerous(&m.text) {
        warnings.push(crate::i18n::tr(
            "The command deletes, stops or restarts something.",
        ));
    }
    if !m.run && m.text.contains(['\n', '\r']) {
        warnings.push(crate::i18n::tr(
            "The text ends a line: what is on it will run.",
        ));
    }
    let warnings = column(warnings.into_iter().map(|w| {
        text(w)
            .size(13)
            .style(|t: &iced::Theme| iced::widget::text::Style {
                color: Some(crate::kit::tk(t).danger),
            })
            .into()
    }))
    .spacing(4);
    modal(
        column![
            text(crate::i18n::tr(question)).size(18),
            text(visible(&m.place)).size(13),
            warnings,
            preview(visible(&m.text), window, 190.0),
            column![].push(goes),
            actions(
                button(text(crate::i18n::tr("Decline")))
                    .style(crate::kit::ringed(crate::kit::secondary, !picked))
                    .on_press(Msg::McpAnswer(false))
                    .into(),
                button(text(crate::i18n::tr(yes)))
                    .style(crate::kit::ringed(crate::kit::danger, picked))
                    .on_press(Msg::McpAnswer(true))
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG,
    )
}

/// Text that leaves for an agent: its secrets hidden, and no longer than an answer should be.
pub(super) fn for_agent(text: &str) -> String {
    let clean = crate::redact::redact(text);
    let extra = clean.chars().count().saturating_sub(30_000);
    clean.chars().skip(extra).collect()
}

/// A command that waits for a yes, and where it would run.
pub(super) struct Danger {
    pub(super) pane: PaneId,
    pub(super) bytes: Vec<u8>,
    pub(super) server: String,
    pub(super) command: String,
    /// The place is a Kubernetes context, not a server.
    pub(super) kube: bool,
}

/// The text of the line the cursor is on.
/// The arrow keys that take the cursor of a line editor to the cell at `row` and `col`. The
/// shell stops at the ends of what was typed, so a press past them does no harm; a press far
/// from the line being typed is left alone.
pub(super) fn arrows_to(snapshot: &Snapshot, row: usize, col: usize) -> Option<Vec<u8>> {
    const ROWS: usize = 4;
    let cursor = snapshot.cursor.as_ref()?;
    if snapshot.display_offset > 0 || row.abs_diff(cursor.row) > ROWS || col >= snapshot.cols {
        return None;
    }
    let from = cursor.row * snapshot.cols + cursor.col;
    let to = row * snapshot.cols + col;
    // The second half of a wide character is not a step of its own.
    let steps = snapshot
        .cells
        .get(from.min(to)..from.max(to))?
        .iter()
        .filter(|c| !c.attrs.spacer)
        .count();
    let key: &[u8] = match (to > from, snapshot.modes.app_cursor) {
        (true, true) => b"\x1bOC",
        (true, false) => b"\x1b[C",
        (false, true) => b"\x1bOD",
        (false, false) => b"\x1b[D",
    };
    (steps > 0).then(|| key.repeat(steps))
}

pub(super) fn cursor_line(snapshot: &Snapshot) -> String {
    let Some(cursor) = snapshot.cursor.as_ref() else {
        return String::new();
    };
    let from = cursor.row * snapshot.cols;
    let line: String = snapshot
        .cells
        .iter()
        .skip(from)
        .take(snapshot.cols)
        .map(|c| c.ch)
        .collect();
    line.trim_end().to_string()
}

pub(super) fn danger_dialog(d: &Danger, picked: bool) -> Element<'_, Msg> {
    modal(
        column![
            text(crate::i18n::trf("Run this on {}?", &[&d.server])).size(18),
            text(d.command.clone())
                .size(13)
                .font(iced::Font::MONOSPACE),
            text(crate::i18n::tr(if d.kube {
                "This Kubernetes context looks like production, and the command deletes or drains something."
            } else {
                "This server is marked as production, and the command deletes, stops or restarts something."
            }))
            .size(13),
            actions(
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::ringed(crate::kit::secondary, !picked))
                    .on_press(Msg::CancelDanger)
                    .into(),
                button(text(crate::i18n::tr("Run it")))
                    .style(crate::kit::ringed(crate::kit::danger, picked))
                    .on_press(Msg::ConfirmDanger)
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG,
    )
}

/// Who answers a question to a model.
pub(super) enum Who {
    Cli(crate::ai_ask::Cli, PathBuf),
    Key {
        id: &'static str,
        key: String,
        model: String,
    },
}

impl Who {
    pub(super) async fn ask(
        self,
        mode: crate::ai_ask::Mode,
        machine: String,
        prompt: String,
    ) -> Result<String, String> {
        match self {
            Who::Cli(cli, program) => {
                crate::ai_ask::ask_cli(cli, program, mode, String::new(), machine, prompt).await
            }
            Who::Key { id, key, model } => {
                crate::ai_ask::ask(id, model, mode, key, machine, prompt).await
            }
        }
    }
}

/// A saved command with blanks, and what is being written into them.
pub(super) struct QuickForm {
    pub(super) pane: PaneId,
    pub(super) title: String,
    pub(super) command: String,
    pub(super) enter: bool,
    pub(super) names: Vec<String>,
    pub(super) values: Vec<String>,
}

impl QuickForm {
    pub(super) fn ready(&self) -> bool {
        self.values.iter().all(|v| !v.trim().is_empty())
    }
}

pub(super) fn blank_id(i: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("blank-{i}"))
}

/// A name of a quick command as the menu shows it: a long one ends in dots, not mid-letter.
pub(super) fn quick_search_id() -> iced::widget::Id {
    iced::widget::Id::new("quick-search")
}

/// Whether a server with `found` has a use for a category: the ready ones need their program.
pub(super) fn has(found: &[&str], id: &str) -> bool {
    found.contains(&id) || crate::quick::SETS.iter().all(|s| s.id != id)
}

/// The commands whose name or text has what is typed.
pub(super) fn matching(commands: &[term_config::QuickCommand], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    (0..commands.len())
        .filter(|&i| {
            commands[i].name.to_lowercase().contains(&query)
                || commands[i].command.to_lowercase().contains(&query)
        })
        .collect()
}

pub(super) fn short_name(name: &str) -> String {
    const MOST: usize = 24;
    if name.chars().count() <= MOST {
        return name.to_string();
    }
    let head: String = name.chars().take(MOST - 1).collect();
    format!("{}…", head.trim_end())
}

pub(super) fn quick_dialog(f: &QuickForm) -> Element<'_, Msg> {
    let mut fields = Column::new().spacing(8);
    for (i, (name, value)) in f.names.iter().zip(&f.values).enumerate() {
        fields = fields.push(
            column![
                text(name.clone()).size(12).style(crate::kit::muted),
                crate::kit::text_input(name, value)
                    .id(blank_id(i))
                    .on_input(move |v| Msg::QuickValue(i, v))
                    .on_submit(Msg::QuickSubmit)
                    .size(13)
                    .padding([6, 10]),
            ]
            .spacing(4),
        );
    }
    modal(
        column![
            text(f.title.clone()).size(18),
            fields,
            // What will be typed, as it stands now.
            text(crate::vars::fill(&f.command, &f.names, &f.values))
                .size(13)
                .font(iced::Font::MONOSPACE),
            actions(
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::secondary)
                    .on_press(Msg::QuickCancel)
                    .into(),
                button(text(crate::i18n::tr("Run")))
                    .style(crate::kit::primary)
                    .on_press_maybe(f.ready().then_some(Msg::QuickSubmit))
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG,
    )
}

pub(super) fn close_dialog(c: &Closing, picked: bool) -> Element<'_, Msg> {
    if let Closing::Restart(back) = c {
        return restart_dialog(*back, picked);
    }
    let mut many = false;
    let what = match c {
        Closing::Pane(_) | Closing::Restart(_) => crate::i18n::tr("Close this pane?").to_string(),
        Closing::Tabs(list) if list.len() == 1 => crate::i18n::tr("Close this tab?").to_string(),
        Closing::Tabs(list) => {
            many = true;
            crate::i18n::trf("Close {} tabs?", &[&list.len().to_string()])
        }
    };
    modal(
        column![
            text(what).size(18),
            text(crate::i18n::tr(if many {
                "Programs running in them will be stopped."
            } else {
                "Programs running in it will be stopped."
            }))
            .size(13),
            actions(
                button(text(crate::i18n::tr("Cancel")))
                    .style(crate::kit::ringed(crate::kit::secondary, !picked))
                    .on_press(Msg::CancelClose)
                    .into(),
                button(text(crate::i18n::tr("Close")))
                    .style(crate::kit::ringed(crate::kit::danger, picked))
                    .on_press(Msg::ConfirmClose)
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG,
    )
}

/// Asked before the program starts again while something runs in it.
fn restart_dialog<'a>(back: bool, picked: bool) -> Element<'a, Msg> {
    let tr = crate::i18n::tr;
    modal(
        column![
            text(tr("Restart Tessarum?")).size(18),
            text(tr(if back {
                "Programs running in the tabs will be stopped. The tabs will open again."
            } else {
                "Programs running in the tabs will be stopped. The tabs of this window will not come back."
            }))
            .size(13),
            actions(
                button(text(tr("Cancel")))
                    .style(crate::kit::ringed(crate::kit::secondary, !picked))
                    .on_press(Msg::CancelClose)
                    .into(),
                button(text(tr("Restart")))
                    .style(crate::kit::ringed(crate::kit::primary, picked))
                    .on_press(Msg::ConfirmClose)
                    .into(),
            ),
        ]
        .spacing(12),
        DIALOG,
    )
}

/// A dialog at most `width` wide in the middle of the window, over a dimmed backdrop that
/// keeps every press from what is behind it.
/// The buttons at the foot of a dialog: at the right, the way out first and the action last.
fn actions<'a>(cancel: Element<'a, Msg>, confirm: Element<'a, Msg>) -> Element<'a, Msg> {
    row![iced::widget::Space::new().width(Fill), cancel, confirm]
        .spacing(8)
        .into()
}

/// The widths of the dialogs: a question, and one that shows text to be read first.
pub(super) const DIALOG: f32 = 520.0;
pub(super) const DIALOG_WIDE: f32 = 720.0;

pub(super) fn modal<'a>(content: impl Into<Element<'a, Msg>>, width: f32) -> Element<'a, Msg> {
    let dialog = container(content)
        .padding(20)
        .max_width(width)
        .style(crate::tokens::raised);
    iced::widget::opaque(
        container(center(dialog))
            .width(Fill)
            .height(Fill)
            .padding(12)
            .style(|theme| container::Style {
                background: Some(Background::Color(crate::tokens::backdrop(theme))),
                ..container::Style::default()
            }),
    )
}

/// Shows control characters in a paste preview instead of acting on them.
pub(super) fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(4000) {
        match c {
            '\n' => out.push_str("↵\n"),
            '\r' => out.push('↵'),
            '\t' => out.push('⇥'),
            // Also what turns the reading order around or takes no room.
            c if c.is_control()
                || paste_guard::is_deceptive(c)
                || matches!(
                    c,
                    '\u{ad}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2060}'
                        ..='\u{2064}' | '\u{feff}'
                ) =>
            {
                out.push_str(&format!("<{:02X}>", c as u32))
            }
            c => out.push(c),
        }
    }
    if text.chars().count() > 4000 {
        out.push('…');
    }
    out
}
