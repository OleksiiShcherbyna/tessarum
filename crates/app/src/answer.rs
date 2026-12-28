//! The answer card: what Explain and Fix bring back, laid out as headings, short paragraphs,
//! bullets and code blocks, with commands coloured like a shell would show them.

use crate::press::button;
use iced::widget::text::Span;
use iced::widget::{column, container, rich_text, row, span, text};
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
    /// The request whose answer this card waits for.
    pub ticket: u64,
}

/// One piece of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// Where the comment of a shell line starts, and whether a quote is left open at its end.
fn comment_and_quote(line: &str) -> (Option<usize>, bool) {
    let (mut quote, mut escaped, mut after_space) = (None, false, true);
    for (i, c) in line.char_indices() {
        let start_of_word = std::mem::replace(&mut after_space, c.is_whitespace());
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') | (None, '\\') => escaped = true,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') if start_of_word => return (Some(i), false),
            (None, _) => {}
        }
    }
    (None, quote.is_some())
}

/// The line without its comment. An interactive zsh does not know comments, and a line joined
/// to the next would lose what follows.
fn without_comment(line: &str) -> &str {
    let (at, _) = comment_and_quote(line);
    line[..at.unwrap_or(line.len())].trim_end()
}

/// Whether joining these lines into one would make a comment swallow what follows it.
pub(crate) fn a_comment_would_swallow(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines
        .iter()
        .take(lines.len().saturating_sub(1))
        .any(|l| comment_and_quote(l).0.is_some())
}

/// A piece of a block of code: the lines as shown and, when they are a command of their own,
/// what is typed for it.
type Unit<'a> = (Vec<&'a str>, Option<String>);

/// The commands of a block one by one. `None` when they cannot be told apart: a loop, a
/// condition, a here-document, a quote over several lines, or only one command.
fn commands(code: &str) -> Option<Vec<Unit<'_>>> {
    let mut out: Vec<Unit<'_>> = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    let mut so_far = String::new();
    let mut count = 0;
    for line in code.lines() {
        let bare = without_comment(line).trim();
        if bare.is_empty() && open.is_empty() {
            if !line.trim().is_empty() {
                out.push((vec![line], None));
            }
            continue;
        }
        let first = bare.split_whitespace().next().unwrap_or_default();
        if matches!(
            first,
            "if" | "for" | "while" | "until" | "case" | "function" | "select" | "{" | "("
        ) || bare.ends_with('{')
            || bare.contains("<<")
            || comment_and_quote(line).1
        {
            return None;
        }
        open.push(line);
        if let Some(part) = bare.strip_suffix('\\') {
            so_far.push_str(part);
        } else if bare.ends_with('|') || bare.ends_with("&&") {
            so_far.push_str(bare);
            so_far.push(' ');
        } else {
            so_far.push_str(bare);
            out.push((std::mem::take(&mut open), Some(std::mem::take(&mut so_far))));
            count += 1;
        }
    }
    if !open.is_empty() {
        return None;
    }
    (count > 1).then_some(out)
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

/// The card's own look, the same as every other floating layer.
pub fn glass_panel(theme: &Theme) -> container::Style {
    crate::tokens::raised(theme)
}

/// A button with an icon and a label, in the translucent style.
pub fn glass_button<'a, M: Clone + 'a>(
    glyph: Icon,
    label: String,
    on_press: M,
) -> crate::press::Press<'a, M> {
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
    spot: Spot,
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
    let mut body = column![].spacing(8).width(Fill);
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
                body = body.push(block_view(
                    block, card.pane, tk, mono, &on_type, &on_copy, None,
                ));
            }
        }
    }
    let mut card_column =
        column![head, crate::tokens::vscroll(body).height(Length::Shrink)].spacing(8);
    if matches!(card.body, Some(Ok(_))) {
        // One button until it is wanted: an open field would take the keys from the terminal.
        card_column = card_column.push(match follow {
            Some(typed) => Element::from(
                crate::kit::text_input(crate::i18n::tr("Ask a follow-up, then press Enter"), typed)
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
        .width(spot.width)
        .max_height(spot.height)
        .style(glass_panel);
    iced::widget::pin(iced::widget::opaque(panel))
        .x(spot.x)
        .y(spot.y)
        .into()
}

/// Where the card stands: its corner, its width and the most height it may take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The lines a question was about, in the coordinates of the window.
#[derive(Debug, Clone, Copy)]
pub struct Asked {
    pub top: f32,
    pub bottom: f32,
    /// Where the longest of them ends.
    pub right: f32,
}

/// A place for the card in the pane `(x, y, width, height)` that leaves the lines asked about in
/// view: under them, else beside them, else over what came before them.
pub fn spot(pane: (f32, f32, f32, f32), asked: Option<Asked>) -> Spot {
    const EDGE: f32 = 12.0;
    const GAP: f32 = 8.0;
    const WIDTH: f32 = 560.0;
    const HEIGHT: f32 = 460.0;
    let (px, py, pw, ph) = pane;
    let (right, bottom) = (px + pw - EDGE, py + ph - EDGE);
    let whole = (pw - 2.0 * EDGE).max(1.0);
    let width = WIDTH.min(whole);
    let anywhere = Spot {
        x: right - width,
        y: py + EDGE,
        width,
        height: HEIGHT.min((ph - 2.0 * EDGE).max(1.0)),
    };
    let Some(asked) = asked else {
        return anywhere;
    };
    let under = bottom - asked.bottom - GAP;
    if under >= 220.0 {
        return Spot {
            x: px + EDGE,
            y: asked.bottom + GAP,
            width,
            height: HEIGHT.min(under),
        };
    }
    let beside = right - asked.right - 2.0 * EDGE;
    if beside >= 340.0 {
        let width = WIDTH.min(beside);
        return Spot {
            x: right - width,
            y: asked.top.min(bottom - anywhere.height).max(py + EDGE),
            width,
            ..anywhere
        };
    }
    let over = asked.top - GAP - anywhere.y;
    if over >= 140.0 {
        return Spot {
            height: HEIGHT.min(over),
            ..anywhere
        };
    }
    anywhere
}

pub(crate) fn block_view<'a, M: Clone + 'a>(
    block: Block,
    pane: PaneId,
    tk: Tokens,
    mono: Font,
    on_type: &impl Fn(PaneId, String) -> M,
    on_copy: &impl Fn(String) -> M,
    on_run: Option<&dyn Fn(String) -> M>,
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
            let shown = |l: &str| rich_text(shell_spans(l, tk, mono)).size(13);
            let mut lines = column![].spacing(2);
            let apart = commands(&code);
            let several = apart.is_some();
            match apart {
                // Each command of several has its own buttons, to take just the one wanted.
                Some(units) => {
                    for (text_lines, command) in units {
                        let words = text_lines
                            .into_iter()
                            .fold(column![].spacing(2), |all, l| all.push(shown(l)));
                        let mut line = row![words.width(Fill)].spacing(2).align_y(iced::Center);
                        if let Some(command) = command {
                            let small = |glyph: Icon, label: &'static str, message: M| {
                                crate::kit::hint(
                                    button(icon(glyph, 11.0).center())
                                        .padding([3, 5])
                                        .style(crate::kit::ghost)
                                        .on_press(message),
                                    label,
                                    None,
                                )
                            };
                            if let Some(run) = on_run {
                                line = line.push(small(Icon::Play, "Run", run(command.clone())));
                            }
                            line = line
                                .push(small(Icon::Copy, "Copy", on_copy(command.clone())))
                                .push(small(
                                    Icon::Terminal,
                                    "Type at prompt",
                                    on_type(pane, command),
                                ));
                        }
                        lines = lines.push(line);
                    }
                }
                None => {
                    for l in code.lines() {
                        lines = lines.push(shown(l));
                    }
                }
            }
            let part = |glyph: Icon, label: &'static str| {
                row![
                    icon(glyph, 11.0),
                    // A narrow panel keeps the words on one line.
                    text(crate::i18n::tr(label))
                        .size(12)
                        .wrapping(iced::widget::text::Wrapping::None)
                ]
                .spacing(6)
                .align_y(iced::Center)
            };
            let whole = if several { "Copy all" } else { "Copy" };
            // One command can be typed at the prompt; a longer piece is only copied.
            let one = code.lines().filter(|l| !l.trim().is_empty()).count() == 1;
            let ghost = |glyph, label, message| {
                button(part(glyph, label))
                    .padding([4, 8])
                    .style(crate::kit::ghost)
                    .on_press(message)
            };
            // The one wanted most comes last, at the edge, as in a runbook.
            let mut actions = row![ghost(Icon::Copy, whole, on_copy(code.clone()))]
                .spacing(4)
                .align_y(iced::Center);
            if one {
                let command = code.trim().to_string();
                actions = actions.push(ghost(
                    Icon::Terminal,
                    "Type at prompt",
                    on_type(pane, command.clone()),
                ));
                if let Some(run) = on_run {
                    actions = actions.push(
                        button(part(Icon::Play, "Run"))
                            .padding([4, 10])
                            .style(crate::kit::primary)
                            .on_press(run(command)),
                    );
                }
            }
            // A panel too narrow for all of them has two lines.
            let actions = container(actions.wrap().vertical_spacing(4).align_x(iced::Right))
                .align_right(Fill);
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
    fn the_card_leaves_the_lines_asked_about_in_view() {
        let pane = (100.0, 60.0, 1100.0, 700.0);
        let asked = |top, bottom, right| Some(Asked { top, bottom, right });
        let covers = |s: Spot, a: Asked| {
            s.y < a.bottom && s.y + s.height > a.top && s.x < a.right && s.x + s.width > 100.0
        };
        // High on the screen: under it. Low and short: beside it. Low and long: over older text.
        for (a, x) in [
            (asked(80.0, 200.0, 1100.0), 112.0),
            (asked(500.0, 740.0, 600.0), 628.0),
            (asked(500.0, 740.0, 1190.0), 628.0),
        ] {
            let s = spot(pane, a);
            assert!(!covers(s, a.expect("lines")), "{s:?}");
            assert_eq!(s.x, x);
            assert!(s.y >= 60.0 && s.y + s.height <= 760.0, "{s:?}");
        }
        // The smallest pane still has a card inside it.
        let s = spot((0.0, 0.0, 200.0, 120.0), asked(0.0, 110.0, 190.0));
        assert!(s.width <= 200.0 && s.height <= 120.0);
    }

    #[test]
    fn each_command_of_a_block_can_be_taken_alone() {
        let code = "last -a | head -20   # who came in\nfree -h\n# disks\ndf -h |\n  sort\necho '#1' \\\n  done";
        let typed: Vec<String> = commands(code)
            .expect("apart")
            .into_iter()
            .filter_map(|(_, c)| c)
            .collect();
        assert_eq!(
            typed,
            [
                "last -a | head -20",
                "free -h",
                "df -h | sort",
                "echo '#1' done"
            ]
        );
        // What cannot be told apart stays whole.
        for whole in [
            "for i in 1 2; do\n  echo $i\ndone",
            "cat <<EOF\nx\nEOF",
            "echo 'a\nb'",
            "ls",
        ] {
            assert!(commands(whole).is_none(), "{whole}");
        }
        assert!(a_comment_would_swallow("ls # here\nfree -h"));
        assert!(!a_comment_would_swallow("free -h\nls # here"));
        assert!(!a_comment_would_swallow("echo '# x' a#b\nls"));
    }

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
