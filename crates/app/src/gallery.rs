//! `tessarum --gallery`: every interface component on one page, in both themes, with a few
//! accent and corner choices to compare. It is the place to look at a change before it reaches the
//! real screens, and the page golden screenshots are taken from.

use iced::widget::{
    Column, Row, button, column, container, pick_list, row, scrollable, text, text_input, toggler,
};
use iced::{Background, Border, Color, Element, Fill, Theme};

use crate::tokens::{self, Tokens};

/// Accent choices to compare: (name, dark, light).
pub const ACCENTS: [(&str, u32, u32); 3] = [
    ("Blue", 0x5b9dff, 0x2a64d0),
    ("Violet", 0x9b8cff, 0x5a45d6),
    ("Teal", 0x3fc7b8, 0x137a6f),
];

/// Corner choices to compare: (name, small, medium).
pub const CORNERS: [(&str, f32, f32); 3] = [
    ("Sharp", 2.0, 4.0),
    ("Soft", 6.0, 8.0),
    ("Round", 10.0, 14.0),
];

#[derive(Debug, Clone)]
enum Msg {
    Dark(bool),
    Accent(String),
    Corners(String),
    Noop,
    Text(String),
}

struct Gallery {
    dark: bool,
    accent: usize,
    corners: usize,
    typed: String,
}

/// Opens the gallery window.
pub fn run() -> iced::Result {
    iced::application(
        || Gallery {
            dark: true,
            accent: 0,
            corners: 1,
            typed: String::new(),
        },
        update,
        view,
    )
    .title("Tessarum components")
    .theme(
        |g: &Gallery| {
            if g.dark { Theme::Dark } else { Theme::Light }
        },
    )
    .run()
}

fn update(g: &mut Gallery, m: Msg) {
    match m {
        Msg::Dark(d) => g.dark = d,
        Msg::Accent(n) => g.accent = ACCENTS.iter().position(|a| a.0 == n).unwrap_or(0),
        Msg::Corners(n) => g.corners = CORNERS.iter().position(|a| a.0 == n).unwrap_or(1),
        Msg::Text(t) => g.typed = t,
        Msg::Noop => {}
    }
}

fn hex(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn swatch<'a>(name: &'a str, c: Color, fg: Color) -> Element<'a, Msg> {
    column![
        container(text(""))
            .width(72)
            .height(40)
            .style(move |_| container::Style {
                background: Some(Background::Color(c)),
                border: Border {
                    color: Color { a: 0.25, ..fg },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        text(name).size(11).color(Color { a: 0.7, ..fg }),
    ]
    .spacing(4)
    .into()
}

fn card_of<'a>(body: Element<'a, Msg>, t: Tokens, radius: f32) -> Element<'a, Msg> {
    container(body)
        .padding(16)
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.surface_2)),
            border: Border {
                color: t.border_default,
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn view<'a>(g: &'a Gallery) -> Element<'a, Msg> {
    let t: Tokens = if g.dark {
        tokens::MIDNIGHT
    } else {
        tokens::DAYLIGHT
    };
    let accent = if g.dark {
        hex(ACCENTS[g.accent].1)
    } else {
        hex(ACCENTS[g.accent].2)
    };
    let (_, small, medium) = CORNERS[g.corners];
    let fg = t.text_primary;
    let muted = t.text_secondary;

    let heading = |s: &'static str| text(s).size(15).color(fg);
    let card = move |body: Element<'a, Msg>| card_of(body, t, medium);

    let controls = row![
        text("Theme").size(13).color(muted),
        toggler(g.dark).label("dark").on_toggle(Msg::Dark),
        text("Accent").size(13).color(muted),
        pick_list(
            ACCENTS.map(|a| a.0.to_string()).to_vec(),
            Some(ACCENTS[g.accent].0.to_string()),
            Msg::Accent
        ),
        text("Corners").size(13).color(muted),
        pick_list(
            CORNERS.map(|a| a.0.to_string()).to_vec(),
            Some(CORNERS[g.corners].0.to_string()),
            Msg::Corners
        ),
    ]
    .spacing(12)
    .align_y(iced::Center);

    let mut surfaces = Row::new().spacing(8);
    for (n, c) in [
        ("surface 0", t.surface_0),
        ("surface 1", t.surface_1),
        ("surface 2", t.surface_2),
        ("surface 3", t.surface_3),
        ("surface 4", t.surface_4),
        ("border", t.border_default),
        ("accent", accent),
        ("success", t.success),
        ("warning", t.warning),
        ("danger", t.danger),
        ("info", t.info),
    ] {
        surfaces = surfaces.push(swatch(n, c, fg));
    }

    let pill = move |label: &'static str, bg: Color, color: Color, border: Option<Color>| {
        button(text(label).size(13).color(color))
            .padding([6, 14])
            .style(move |_: &Theme, _| button::Style {
                background: Some(Background::Color(bg)),
                text_color: color,
                border: Border {
                    color: border.unwrap_or(Color::TRANSPARENT),
                    width: if border.is_some() { 1.0 } else { 0.0 },
                    radius: small.into(),
                },
                ..button::Style::default()
            })
            .on_press(Msg::Noop)
    };
    let buttons = row![
        pill("Primary", accent, t.text_on_accent, None),
        pill("Secondary", t.surface_2, fg, Some(t.border_default)),
        pill("Ghost", Color::TRANSPARENT, fg, None),
        pill("Danger", t.danger, t.text_on_accent, None),
    ]
    .spacing(8);

    let mut types = Column::new().spacing(4);
    for (n, size) in [
        ("caption 11", 11.0),
        ("small 12", 12.0),
        ("body 13", 13.0),
        ("subtitle 15", 15.0),
        ("title 18", 18.0),
        ("display 22", 22.0),
    ] {
        types = types.push(text(n).size(size).color(fg));
    }

    let page = column![
        text("Components").size(22).color(fg),
        controls,
        heading("Colours"),
        card(surfaces.into()),
        heading("Buttons"),
        card(buttons.into()),
        heading("Fields"),
        card(
            column![
                text_input("Text field", &g.typed).on_input(Msg::Text),
                toggler(true).label("A switch").on_toggle(|_| Msg::Noop),
                pick_list(
                    vec!["one".to_string(), "two".into()],
                    Some("one".to_string()),
                    |_| Msg::Noop
                ),
            ]
            .spacing(10)
            .into()
        ),
        heading("Type"),
        card(types.into()),
        heading("Setting row"),
        card(
            row![
                column![
                    text("Scrollback").size(15).color(fg),
                    text("Lines kept per pane. Applies to new panes.")
                        .size(12)
                        .color(muted),
                ]
                .width(Fill),
                text("100000").size(14).color(fg),
            ]
            .into()
        ),
    ]
    .spacing(14)
    .padding(24)
    .max_width(820);

    container(scrollable(page))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.surface_0)),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accent_choice_is_readable_in_its_theme() {
        for (name, dark, light) in ACCENTS {
            assert!(
                tokens::contrast(hex(dark), tokens::MIDNIGHT.surface_0) >= 4.5,
                "{name} on dark"
            );
            assert!(
                tokens::contrast(hex(light), tokens::DAYLIGHT.surface_0) >= 4.5,
                "{name} on light"
            );
        }
    }

    #[test]
    fn corner_choices_grow() {
        assert!(
            CORNERS
                .windows(2)
                .all(|w| w[0].1 < w[1].1 && w[0].2 < w[1].2)
        );
    }
}
