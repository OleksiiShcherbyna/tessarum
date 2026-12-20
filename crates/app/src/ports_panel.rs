//! The ports panel of an SSH pane: local ports forwarded through the connection, with a form to
//! add one while connected.

use iced::widget::{Column, button, column, container, row, scrollable, text, text_input};
use iced::{Background, Border, Color, Element, Fill, Length, Theme};
use term_ssh::{Forward, ForwardStatus};

use crate::icons::{Icon, icon};

/// Width of the panel.
pub const WIDTH: f32 = 300.0;

/// What the user can do in the panel.
#[derive(Debug, Clone)]
pub enum Msg {
    Input(String),
    Add,
    Remove(usize),
    Close,
}

/// One panel.
#[derive(Default)]
pub struct Panel {
    pub input: String,
    pub error: Option<String>,
}

/// Reads what was typed: `[bind:]listen:host:port`, as in a profile.
pub fn parse(text: &str) -> Result<Forward, String> {
    Forward::parse(text.trim())
}

fn muted(fg: Color) -> Color {
    Color { a: 0.55, ..fg }
}

/// Draws the panel.
pub fn view<'a>(
    panel: &'a Panel,
    forwards: Vec<ForwardStatus>,
    fg: Color,
    chrome: Color,
    height: f32,
) -> Element<'a, Msg> {
    let header = row![
        text(crate::i18n::tr("Forwarded ports"))
            .size(13)
            .width(Fill),
        button(icon(Icon::Close, 12.0).center())
            .padding([2, 8])
            .style(button::text)
            .on_press(Msg::Close),
    ]
    .align_y(iced::Center);
    let mut list = Column::new().spacing(6);
    if forwards.is_empty() {
        list = list.push(
            text(crate::i18n::tr("Nothing is forwarded. Add a port below: a local port that leads to a port on the server's side."))
                .size(12)
                .color(muted(fg)),
        );
    }
    for (i, s) in forwards.iter().enumerate() {
        let dot = if s.error.is_none() {
            Color::from_rgb8(0x5c, 0xb8, 0x5c)
        } else {
            Color::from_rgb8(0xd9, 0x53, 0x4f)
        };
        let mut item = Column::new().spacing(2).push(
            row![
                container(text(""))
                    .width(8)
                    .height(8)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dot)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                text(s.forward.to_string()).size(13).width(Fill),
                button(icon(Icon::Trash, 12.0).center())
                    .padding([2, 8])
                    .style(button::text)
                    .on_press(Msg::Remove(i)),
            ]
            .spacing(8)
            .align_y(iced::Center),
        );
        if let Some(e) = &s.error {
            item = item.push(
                text(e.clone())
                    .size(11)
                    .color(Color::from_rgb8(0xd9, 0x53, 0x4f)),
            );
        }
        list = list.push(item);
    }
    let mut form = Column::new().spacing(6).push(
        text_input("8080:localhost:80", &panel.input)
            .on_input(Msg::Input)
            .on_submit(Msg::Add)
            .size(13),
    );
    if let Some(e) = &panel.error {
        form = form.push(
            text(e.as_str())
                .size(11)
                .color(Color::from_rgb8(0xd9, 0x53, 0x4f)),
        );
    }
    form = form.push(button(text(crate::i18n::tr("Add")).size(13)).on_press(Msg::Add));
    container(
        column![header, scrollable(list).height(Fill), form]
            .spacing(10)
            .height(Fill),
    )
    .padding(10)
    .width(Length::Fixed(WIDTH))
    .height(Length::Fixed(height))
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(chrome)),
        border: Border {
            color: Color { a: 0.15, ..fg },
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_forwards_are_checked() {
        let f = parse(" 8080:localhost:80 ").expect("ok");
        assert_eq!((f.listen, f.host.as_str(), f.port), (8080, "localhost", 80));
        assert!(parse("nonsense").is_err());
        assert!(parse("").is_err());
        assert!(parse("0:h:80").is_err());
    }
}
