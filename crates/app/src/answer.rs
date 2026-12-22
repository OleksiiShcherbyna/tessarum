//! The answer card: what Explain and Fix bring back, laid out as headings, short paragraphs,
//! bullets and code blocks, with commands coloured like a shell would show them.

use iced::widget::text::Span;
use iced::widget::{button, column, container, rich_text, row, scrollable, span, text, text_input};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Theme};
use term_ui::workspace::PaneId;

use crate::icons::{Icon, icon};
use crate::tokens::{Tokens, radius};

/// An answer being waited for or shown.
pub struct Card {
    /// The pane the question was about; a suggested command is typed there.
    pub pane: PaneId,
    /// A fix (a command) rather than an explanation.
    pub fix: bool,
    /// A fixed heading; `None` picks "Explanation" or "Suggested fix" from `fix`.
    pub title: Option<&'static str>,
    /// `None` while the model is thinking.
    pub body: Option<Result<String, String>>,
    /// What was asked about, for a question that follows the answer.
    pub context: String,
}

/// One piece of an answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    /// A short title.
    Heading(String),
    /// A paragraph.
    Para(String),
    /// One item of a list.
    Bullet(String),
    /// Lines of code or commands.
    Code(String),
}

/// Splits a model's answer (light markdown) into blocks.
pub fn parse(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(para.join(" ")));
            para.clear();
        }
    };
    for line in text.lines() {
        let t = line.trim_end();
        if t.trim_start().starts_with("```") {
            match code.take() {
                Some(lines) => out.push(Block::Code(lines.join("\n"))),
                None => {
                    flush(&mut para, &mut out);
                    code = Some(Vec::new());
                }
            }
            continue;
        }
        if let Some(lines) = &mut code {
            lines.push(t);
            continue;
        }
        let s = t.trim();
        if s.is_empty() {
            flush(&mut para, &mut out);
        } else if s.starts_with('#')
            && let Some(h) = s.trim_start_matches('#').strip_prefix(' ')
        {
            flush(&mut para, &mut out);
            out.push(Block::Heading(h.trim().to_string()));
        } else if let Some(b) = s
            .strip_prefix("- ")
            .or_else(|| s.strip_prefix("* "))
            .or_else(|| s.strip_prefix("• "))
        {
            flush(&mut para, &mut out);
            out.push(Block::Bullet(b.trim().to_string()));
        } else if let Some((n, rest)) = s.split_once(". ")
            && !n.is_empty()
            && n.len() <= 2
            && n.chars().all(|c| c.is_ascii_digit())
        {
            flush(&mut para, &mut out);
            out.push(Block::Bullet(format!("{n}. {}", rest.trim())));
        } else {
            para.push(s);
        }
    }
    if let Some(lines) = code {
        out.push(Block::Code(lines.join("\n")));
    }
    flush(&mut para, &mut out);
    out
}

/// Text with `code` and **bold** marks turned into styled spans.
fn inline(text: &str, tk: Tokens, mono: Font) -> Vec<Span<'static, (), Font>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let next = match (rest.find('`'), rest.find("**")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let Some(at) = next else {
            spans.push(span(rest.to_string()).color(tk.text_primary));
            break;
        };
        if at > 0 {
            spans.push(span(rest[..at].to_string()).color(tk.text_primary));
        }
        let tail = &rest[at..];
        if let Some(body) = tail.strip_prefix('`')
            && let Some(end) = body.find('`')
        {
            spans.push(
                span(body[..end].to_string())
                    .font(mono)
                    .color(tk.accent_hover)
                    .background(Background::Color(tk.surface_3))
                    .border(Border {
                        radius: radius::XS.into(),
                        ..Border::default()
                    })
                    .padding([0, 4]),
            );
            rest = &body[end + 1..];
        } else if let Some(body) = tail.strip_prefix("**")
            && let Some(end) = body.find("**")
        {
            // Marked by colour: the variable interface font has no bold face to switch to.
            spans.push(span(body[..end].to_string()).color(tk.accent_hover));
            rest = &body[end + 2..];
        } else {
            // A lone mark: keep it as text.
            let mark = if tail.starts_with('`') { 1 } else { 2 };
            spans.push(span(tail[..mark].to_string()).color(tk.text_primary));
            rest = &tail[mark..];
        }
    }
    spans
}

/// One shell line split into coloured pieces: the command, its flags, strings, variables,
/// operators and comments.
pub fn shell_spans(line: &str, tk: Tokens, mono: Font) -> Vec<Span<'static, (), Font>> {
    let mut spans = Vec::new();
    let mut expect_command = true;
    let mut push = |s: &str, c: Color| {
        if !s.is_empty() {
            spans.push(span(s.to_string()).font(mono).color(c));
        }
    };
    let mut i = 0;
    while i < line.len() {
        let Some(c) = line[i..].chars().next() else {
            break;
        };
        if c.is_whitespace() {
            let end = line[i..]
                .find(|c: char| !c.is_whitespace())
                .map_or(line.len(), |n| i + n);
            push(&line[i..end], tk.text_primary);
            i = end;
        } else if c == '#' && (i == 0 || line[..i].ends_with(char::is_whitespace)) {
            push(&line[i..], tk.text_muted);
            break;
        } else if c == '"' || c == '\'' {
            let end = line[i + 1..].find(c).map_or(line.len(), |n| i + 1 + n + 1);
            push(&line[i..end], tk.success);
            expect_command = false;
            i = end;
        } else {
            let end = line[i..]
                .find(char::is_whitespace)
                .map_or(line.len(), |n| i + n);
            let word = &line[i..end];
            let colour = if matches!(
                word,
                "|" | "||" | "&&" | ";" | ">" | ">>" | "<" | "2>&1" | "&"
            ) {
                expect_command = !matches!(word, ">" | ">>" | "<" | "2>&1");
                tk.text_muted
            } else if expect_command && matches!(word, "sudo" | "time" | "env" | "exec" | "nohup") {
                tk.accent
            } else if expect_command {
                expect_command = false;
                tk.accent
            } else if word.starts_with('-') {
                tk.warning
            } else if word.starts_with('$') {
                tk.info
            } else {
                tk.text_primary
            };
            push(word, colour);
            i = end;
        }
    }
    spans
}

/// A small translucent button: a faint fill and a thin line, brighter under the pointer.
pub fn glass(theme: &Theme, status: button::Status) -> button::Style {
    let tk = crate::kit::tk(theme);
    let (fill, line) = match status {
        button::Status::Active | button::Status::Disabled => (0.07, 0.12),
        button::Status::Hovered => (0.14, 0.22),
        button::Status::Pressed => (0.20, 0.28),
    };
    button::Style {
        background: Some(Background::Color(Color {
            a: fill,
            ..tk.text_primary
        })),
        text_color: tk.text_primary,
        border: Border {
            color: Color {
                a: line,
                ..tk.text_primary
            },
            width: 1.0,
            radius: radius::MD.into(),
        },
        ..button::Style::default()
    }
}

/// The card's own look: a see-through panel with a faint outline and a soft shadow.
pub fn glass_panel(theme: &Theme) -> container::Style {
    let tk = crate::kit::tk(theme);
    container::Style {
        background: Some(Background::Color(Color {
            a: 0.985,
            ..tk.surface_1
        })),
        border: Border {
            color: Color {
                a: 0.16,
                ..tk.text_primary
            },
            width: 1.0,
            radius: radius::LG.into(),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
            offset: iced::Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..container::Style::default()
    }
}

/// A button with an icon and a label, in the translucent style.
pub fn glass_button<'a, M: Clone + 'a>(
    glyph: Icon,
    label: String,
    on_press: M,
) -> iced::widget::Button<'a, M> {
    button(
        row![icon(glyph, 11.0), text(label).size(12)]
            .spacing(6)
            .align_y(iced::Center),
    )
    .padding([4, 10])
    .style(glass)
    .on_press(on_press)
}

/// The card. `on_type` types a command at the prompt, `on_copy` copies one.
#[allow(clippy::too_many_arguments)] // The card's messages, each its own.
pub fn view<'a, M: Clone + 'a>(
    card: &'a Card,
    tk: Tokens,
    mono: Font,
    top: f32,
    on_close: M,
    on_type: impl Fn(PaneId, String) -> M,
    on_copy: impl Fn(String) -> M,
    follow: Option<&'a str>,
    on_follow: impl Fn(String) -> M + 'a,
    on_follow_go: M,
) -> Element<'a, M> {
    let title = if let Some(t) = card.title {
        crate::i18n::tr(t)
    } else if card.fix {
        crate::i18n::tr("Suggested fix")
    } else {
        crate::i18n::tr("Explanation")
    };
    let head = row![
        icon(Icon::Agent, 13.0).color(tk.accent),
        text(title).size(13).color(tk.text_secondary),
        text("").width(Fill),
        button(icon(Icon::Close, 10.0).center())
            .padding(5)
            .style(button::text)
            .on_press(on_close),
    ]
    .spacing(8)
    .align_y(iced::Center);
    let mut body = column![].spacing(10).width(Fill);
    match &card.body {
        None => {
            body = body.push(
                text(crate::i18n::tr("Thinking…"))
                    .size(14)
                    .color(tk.text_muted),
            );
        }
        Some(Err(e)) => {
            body = body.push(text(e.clone()).size(14).color(tk.danger));
        }
        Some(Ok(answer)) => {
            let source = if card.fix && !answer.contains("```") {
                // A fix is one command: show it as code.
                format!("```\n{}\n```", answer.trim())
            } else {
                answer.clone()
            };
            for block in parse(&source) {
                body = body.push(block_view(block, card.pane, tk, mono, &on_type, &on_copy));
            }
        }
    }
    let mut card_column = column![head, scrollable(body).height(Length::Shrink)].spacing(10);
    if matches!(card.body, Some(Ok(_))) {
        // One button until it is wanted: an open field would take the keys from the terminal.
        card_column = card_column.push(match follow {
            Some(typed) => Element::from(
                text_input(crate::i18n::tr("Ask a follow-up, then press Enter"), typed)
                    .id(iced::widget::Id::new("follow"))
                    .size(13)
                    .padding(8)
                    .on_input(on_follow)
                    .on_submit(on_follow_go),
            ),
            None => glass_button(
                Icon::Agent,
                crate::i18n::tr("Ask a follow-up").to_string(),
                on_follow(String::new()),
            )
            .into(),
        });
    }
    let panel = container(card_column)
        .padding(16)
        .max_width(560)
        .max_height(460)
        .style(glass_panel);
    container(panel)
        .width(Fill)
        .padding([top, 12.0])
        .center_x(Fill)
        .align_top(Fill)
        .into()
}

fn block_view<'a, M: Clone + 'a>(
    block: Block,
    pane: PaneId,
    tk: Tokens,
    mono: Font,
    on_type: &impl Fn(PaneId, String) -> M,
    on_copy: &impl Fn(String) -> M,
) -> Element<'a, M> {
    match block {
        Block::Heading(h) => text(h).size(15).color(tk.text_primary).into(),
        Block::Para(p) => rich_text(inline(&p, tk, mono)).size(14).into(),
        Block::Bullet(b) => row![
            text("•").size(14).color(tk.accent),
            rich_text(inline(&b, tk, mono)).size(14).width(Fill)
        ]
        .spacing(8)
        .into(),
        Block::Code(code) => {
            let mut lines = column![].spacing(2);
            for l in code.lines() {
                lines = lines.push(rich_text(shell_spans(l, tk, mono)).size(13));
            }
            let part = |glyph: Icon, label: &'static str| -> Element<'a, M> {
                row![icon(glyph, 11.0), text(crate::i18n::tr(label)).size(12)]
                    .spacing(6)
                    .align_y(iced::Center)
                    .into()
            };
            let mut parts = vec![(part(Icon::Copy, "Copy"), on_copy(code.clone()))];
            // One command can be typed at the prompt; several lines are only copied.
            if code.lines().filter(|l| !l.trim().is_empty()).count() == 1 {
                parts.push((
                    part(Icon::Terminal, "Type at prompt"),
                    on_type(pane, code.trim().to_string()),
                ));
            }
            let actions = row![text("").width(Fill), crate::segments::segmented(parts)];
            container(column![lines, actions].spacing(8))
                .padding(10)
                .width(Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color {
                        a: 0.9,
                        ..tk.surface_0
                    })),
                    border: Border {
                        color: tk.border_default,
                        width: 1.0,
                        radius: radius::MD.into(),
                    },
                    ..container::Style::default()
                })
                .into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_split_into_blocks() {
        let blocks = parse(
            "# Why\nThe port is busy\nso it fails.\n\n- one\n* two\n1. three\n\n```bash\nlsof -i :80\n```\nDone.",
        );
        assert_eq!(
            blocks,
            vec![
                Block::Heading("Why".into()),
                Block::Para("The port is busy so it fails.".into()),
                Block::Bullet("one".into()),
                Block::Bullet("two".into()),
                Block::Bullet("1. three".into()),
                Block::Code("lsof -i :80".into()),
                Block::Para("Done.".into()),
            ]
        );
    }

    #[test]
    fn an_unclosed_fence_still_shows_its_code() {
        assert_eq!(parse("```\nls"), vec![Block::Code("ls".into())]);
    }

    #[test]
    fn a_shell_line_is_cut_into_coloured_words() {
        let tk = crate::tokens::MIDNIGHT;
        let spans = shell_spans("sudo ls -la \"a b\" | wc # count", tk, Font::MONOSPACE);
        let joined: String = spans.iter().map(|s| s.text.to_string()).collect();
        assert_eq!(joined, "sudo ls -la \"a b\" | wc # count");
        let colour_of = |word: &str| spans.iter().find(|s| s.text == word).and_then(|s| s.color);
        assert_eq!(colour_of("sudo"), Some(tk.accent));
        assert_eq!(colour_of("ls"), Some(tk.accent));
        assert_eq!(colour_of("-la"), Some(tk.warning));
        assert_eq!(colour_of("\"a b\""), Some(tk.success));
        assert_eq!(colour_of("|"), Some(tk.text_muted));
        assert_eq!(colour_of("wc"), Some(tk.accent));
        assert_eq!(colour_of("# count"), Some(tk.text_muted));
    }
}
