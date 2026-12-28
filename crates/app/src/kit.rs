//! The look of the settings controls in one place: buttons, inputs, lists, cards and lines.
//!
//! Every style reads its colours from the design tokens of the theme in use, so a control looks
//! the same on every page, in the dark and the light theme.

use std::borrow::Borrow;

use crate::press::button as iced_button;
use iced::widget::{PickList, TextInput, container};
use iced::widget::{pick_list as iced_pick_list, text_input as iced_text_input};
use iced::{Background, Border, Color, Element, Fill, Shadow, Theme, Vector};

use crate::tokens::{Tokens, radius};

/// The tokens of the theme being drawn.
pub fn tk(theme: &Theme) -> Tokens {
    Tokens::for_background(theme.palette().background)
}

/// `style`, with a ring when the keyboard is on this button.
pub fn ringed(
    style: fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style,
    on: bool,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |theme, status| {
        let mut look = style(theme, status);
        if on {
            look.border.width = 2.0;
            look.border.color = tk(theme).focus_ring;
        }
        look
    }
}

/// Text of the second rank: hints, group names, what stands beside a title.
pub fn muted(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(tk(theme).text_muted),
    }
}

/// Words about a failure or a danger.
pub fn danger_text(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(tk(theme).danger),
    }
}

/// Words of caution.
pub fn warning_text(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(tk(theme).warning),
    }
}

/// Words saying that something worked.
pub fn success_text(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(tk(theme).success),
    }
}

fn fade(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// A button. Primary unless a style says otherwise.
pub fn button<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>) -> crate::press::Press<'a, M> {
    crate::press::button(content)
        .padding([6, 14])
        .style(primary)
}

/// The main action of a page or form: filled with the accent.
pub fn primary(theme: &Theme, status: iced_button::Status) -> iced_button::Style {
    let t = tk(theme);
    let (bg, text) = match status {
        iced_button::Status::Active => (t.accent, t.text_on_accent),
        iced_button::Status::Hovered => (t.accent_hover, t.text_on_accent),
        iced_button::Status::Pressed => (t.accent_pressed, t.text_on_accent),
        iced_button::Status::Disabled => (t.accent_subtle, t.text_disabled),
    };
    iced_button::Style {
        background: Some(Background::Color(bg)),
        text_color: text,
        border: Border {
            radius: radius::MD.into(),
            ..Border::default()
        },
        ..iced_button::Style::default()
    }
}

/// An ordinary action: a quiet raised button with a thin line.
pub fn secondary(theme: &Theme, status: iced_button::Status) -> iced_button::Style {
    let t = tk(theme);
    let (bg, line, text) = match status {
        iced_button::Status::Active => (t.surface_3, t.border_default, t.text_primary),
        iced_button::Status::Hovered => (t.surface_4, t.border_strong, t.text_primary),
        iced_button::Status::Pressed => (t.surface_4, t.border_strong, t.text_primary),
        iced_button::Status::Disabled => (t.surface_2, t.border_subtle, t.text_disabled),
    };
    iced_button::Style {
        background: Some(Background::Color(bg)),
        text_color: text,
        border: Border {
            color: line,
            width: 1.0,
            radius: radius::MD.into(),
        },
        ..iced_button::Style::default()
    }
}

/// A button with no box until the pointer is on it: icons and small actions.
pub fn ghost(theme: &Theme, status: iced_button::Status) -> iced_button::Style {
    let t = tk(theme);
    let (bg, text) = match status {
        iced_button::Status::Active => (None, t.text_secondary),
        iced_button::Status::Hovered => (Some(t.surface_3), t.text_primary),
        iced_button::Status::Pressed => (Some(t.surface_4), t.text_primary),
        iced_button::Status::Disabled => (None, t.text_disabled),
    };
    iced_button::Style {
        background: bg.map(Background::Color),
        text_color: text,
        border: Border {
            radius: radius::MD.into(),
            ..Border::default()
        },
        ..iced_button::Style::default()
    }
}

/// A destructive action: red text on a faint red.
pub fn danger(theme: &Theme, status: iced_button::Status) -> iced_button::Style {
    let t = tk(theme);
    let a = match status {
        iced_button::Status::Active => 0.12,
        iced_button::Status::Hovered | iced_button::Status::Pressed => 0.22,
        iced_button::Status::Disabled => 0.05,
    };
    iced_button::Style {
        background: Some(Background::Color(fade(t.danger, a))),
        text_color: if matches!(status, iced_button::Status::Disabled) {
            t.text_disabled
        } else {
            t.danger
        },
        border: Border {
            color: fade(t.danger, 0.35),
            width: 1.0,
            radius: radius::MD.into(),
        },
        ..iced_button::Style::default()
    }
}

/// What a button says when the pointer rests on it: its name, and under it what it does.
pub fn hint<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    title: &'static str,
    detail: Option<&'static str>,
) -> Element<'a, M> {
    let mut words = iced::widget::Column::new().spacing(2).push(
        iced::widget::text(crate::i18n::tr(title))
            .size(12)
            .style(|theme: &Theme| iced::widget::text::Style {
                color: Some(tk(theme).text_primary),
            }),
    );
    if let Some(detail) = detail {
        words = words.push(iced::widget::text(crate::i18n::tr(detail)).size(11).style(
            |theme: &Theme| iced::widget::text::Style {
                color: Some(tk(theme).text_muted),
            },
        ));
    }
    iced::widget::tooltip(
        content,
        iced::widget::container(words)
            .padding([6, 10])
            .style(crate::tokens::raised),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(6)
    // Not at once: moving across a row of buttons should not flicker.
    .delay(std::time::Duration::from_millis(250))
    .into()
}

/// A text field.
pub fn text_input<'a, M: Clone + 'a>(placeholder: &str, value: &str) -> TextInput<'a, M> {
    iced_text_input(placeholder, value)
        .padding([6, 10])
        .size(13)
        .style(input)
}

/// The style of a text field: a sunken box whose line turns to the accent when it has focus.
pub fn input(theme: &Theme, status: iced_text_input::Status) -> iced_text_input::Style {
    let t = tk(theme);
    let line = match status {
        iced_text_input::Status::Active => t.border_default,
        iced_text_input::Status::Hovered => t.border_strong,
        iced_text_input::Status::Focused { .. } => t.accent,
        iced_text_input::Status::Disabled => t.border_subtle,
    };
    iced_text_input::Style {
        background: Background::Color(t.surface_2),
        border: Border {
            color: line,
            width: 1.0,
            radius: radius::MD.into(),
        },
        icon: t.text_muted,
        placeholder: t.text_muted,
        value: if matches!(status, iced_text_input::Status::Disabled) {
            t.text_disabled
        } else {
            t.text_primary
        },
        selection: t.selection,
    }
}

/// A drop-down list, drawn like a text field with a menu in the same style.
pub fn pick_list<'a, T, L, V, M>(
    options: L,
    selected: Option<V>,
    on_selected: impl Fn(T) -> M + 'a,
) -> PickList<'a, T, L, V, M>
where
    T: ToString + PartialEq + Clone + 'a,
    L: Borrow<[T]> + 'a,
    V: Borrow<T> + 'a,
    M: Clone,
{
    iced_pick_list(options, selected, on_selected)
        .padding([6, 10])
        .text_size(13)
        .style(list)
        .menu_style(menu)
}

fn list(theme: &Theme, status: iced_pick_list::Status) -> iced_pick_list::Style {
    let t = tk(theme);
    let line = match status {
        iced_pick_list::Status::Active => t.border_default,
        iced_pick_list::Status::Hovered => t.border_strong,
        iced_pick_list::Status::Opened { .. } => t.accent,
    };
    iced_pick_list::Style {
        text_color: t.text_primary,
        placeholder_color: t.text_muted,
        handle_color: t.text_secondary,
        background: Background::Color(t.surface_2),
        border: Border {
            color: line,
            width: 1.0,
            radius: radius::MD.into(),
        },
    }
}

fn menu(theme: &Theme) -> iced::overlay::menu::Style {
    let t = tk(theme);
    let (surface, edge) = crate::tokens::floating(theme);
    iced::overlay::menu::Style {
        background: Background::Color(surface),
        border: Border {
            color: edge,
            width: 1.0,
            radius: radius::MD.into(),
        },
        text_color: t.text_primary,
        selected_text_color: t.text_primary,
        selected_background: Background::Color(t.accent_subtle),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
    }
}

/// The style of a box of several lines: that of a text field.
pub fn editor(
    theme: &Theme,
    status: iced::widget::text_editor::Status,
) -> iced::widget::text_editor::Style {
    use iced::widget::text_editor::Status;
    let t = tk(theme);
    let line = match status {
        Status::Active => t.border_default,
        Status::Hovered => t.border_strong,
        Status::Focused { .. } => t.accent,
        Status::Disabled => t.border_subtle,
    };
    let mut style = iced::widget::text_editor::default(theme, status);
    style.background = Background::Color(t.surface_2);
    style.border = Border {
        color: line,
        width: 1.0,
        radius: radius::MD.into(),
    };
    style
}

/// A row or panel of the page.
pub fn card(_theme: &Theme) -> container::Style {
    // No panel and no frame: content sits on the page itself and is told apart by spacing
    // and thin lines, the way the system settings of the desktops do it.
    container::Style::default()
}

/// The same panel, a step lighter, for a card inside a card or something that is chosen.
pub fn card_raised(theme: &Theme) -> container::Style {
    let t = tk(theme);
    container::Style {
        background: Some(Background::Color(t.surface_2)),
        border: Border {
            color: t.border_default,
            width: 1.0,
            radius: radius::LG.into(),
        },
        ..container::Style::default()
    }
}

fn line(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(tk(theme).border_default)),
        ..container::Style::default()
    }
}

/// How wide a line of interface text is when nothing cuts it.
pub fn text_width(content: &str, size: f32) -> f32 {
    use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Shaping, Text, Wrapping};
    iced::advanced::graphics::text::Paragraph::with_text(Text {
        content,
        bounds: iced::Size::INFINITE,
        size: iced::Pixels(size),
        line_height: LineHeight::default(),
        font: crate::app::UI_FONT,
        align_x: Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
    .min_width()
}

/// The text, or as much of its beginning as fits with "…" after it: a word cut through the
/// middle of a letter reads as a fault.
pub fn elide(content: &str, size: f32, room: f32) -> String {
    if text_width(content, size) <= room {
        return content.to_string();
    }
    let ends: Vec<usize> = content.char_indices().map(|(at, _)| at).collect();
    let cut = |n: usize| format!("{}…", content[..ends[n]].trim_end());
    let (mut fits, mut over) = (0, ends.len());
    while over - fits > 1 {
        let n = (fits + over) / 2;
        if text_width(&cut(n), size) <= room {
            fits = n;
        } else {
            over = n;
        }
    }
    cut(fits)
}

/// One line that takes the width it is given and is elided to it.
pub fn fitted<'a, M: 'a>(
    content: String,
    size: f32,
    style: fn(&Theme) -> iced::widget::text::Style,
) -> Element<'a, M> {
    iced::widget::responsive(move |room| {
        iced::widget::text(elide(&content, size, room.width))
            .size(size)
            .style(style)
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    })
    .width(Fill)
    .height((size * 1.3).ceil())
    .into()
}

/// One of the tabs over what they switch: the open one underlined, the others quiet.
pub fn tab<'a, M: Clone + 'a>(label: String, on: bool, message: M) -> Element<'a, M> {
    let words = iced::widget::text(label)
        .size(13)
        .wrapping(iced::widget::text::Wrapping::None);
    let line = container(iced::widget::Space::new())
        .width(Fill)
        .height(2)
        .style(move |theme: &Theme| container::Style {
            background: on.then(|| Background::Color(tk(theme).accent)),
            ..container::Style::default()
        });
    iced::widget::column![
        crate::press::button(words)
            .padding([5, 10])
            .style(move |theme, status| {
                let mut style = ghost(theme, status);
                if on {
                    style.text_color = tk(theme).text_primary;
                }
                style
            })
            .on_press(message),
        line
    ]
    .width(iced::Length::Shrink)
    .spacing(2)
    .into()
}

/// A small round light beside a state said in words.
pub fn dot<'a, M: 'a>(colour: fn(&Tokens) -> Color) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(8)
        .height(8)
        .style(move |theme: &Theme| container::Style {
            background: Some(Background::Color(colour(&tk(theme)))),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A thin horizontal line across the width.
pub fn hline<'a, M: 'a>() -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(Fill)
        .height(1)
        .style(line)
        .into()
}

/// A thin vertical line down the height.
pub fn vline<'a, M: 'a>() -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(1)
        .height(Fill)
        .style(line)
        .into()
}

/// A small badge: a short word on a tinted pill. `tone` picks the colour.
pub fn badge<'a, M: 'a>(label: String, tone: Tone) -> Element<'a, M> {
    container(iced::widget::text(label).size(11))
        .padding([2, 8])
        .style(move |theme: &Theme| {
            let t = tk(theme);
            let c = match tone {
                Tone::Good => t.success,
                Tone::Warn => t.warning,
                Tone::Info => t.accent,
                Tone::Quiet => t.text_muted,
                Tone::Bad => t.danger,
            };
            container::Style {
                background: Some(Background::Color(fade(c, 0.14))),
                text_color: Some(c),
                border: Border {
                    color: fade(c, 0.35),
                    width: 1.0,
                    radius: 99.0.into(),
                },
                ..container::Style::default()
            }
        })
        .into()
}

/// The colour of a [`badge`].
#[derive(Debug, Clone, Copy)]
pub enum Tone {
    Good,
    Warn,
    Info,
    Quiet,
    Bad,
}
