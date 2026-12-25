//! A group of buttons drawn as one block: rounded on the outside, straight where the buttons
//! meet.

use crate::press::button;
use iced::widget::{Row, container};
use iced::{Background, Border, Color, Element, Theme, border};

use crate::tokens::radius;

/// Height of a button in the group.
const HEIGHT: f32 = 26.0;

/// The buttons of one block, left to right, each a label and what a press sends.
pub fn segmented<'a, M: Clone + 'a>(items: Vec<(Element<'a, M>, M)>) -> Element<'a, M> {
    let last = items.len().saturating_sub(1);
    let mut row = Row::new().align_y(iced::Center);
    for (i, (label, press)) in items.into_iter().enumerate() {
        if i > 0 {
            row = row.push(
                container(iced::widget::text(""))
                    .width(1)
                    .height(HEIGHT)
                    .style(|theme: &Theme| container::Style {
                        background: Some(Background::Color(Color {
                            a: 0.14,
                            ..crate::kit::tk(theme).text_primary
                        })),
                        ..container::Style::default()
                    }),
            );
        }
        row = row.push(
            button(container(label).center_y(iced::Fill))
                .height(HEIGHT)
                .padding([0, 10])
                .style(move |theme: &Theme, status| segment(theme, status, i == 0, i == last))
                .on_press(press),
        );
    }
    container(row)
        .padding(2)
        .style(|theme: &Theme| {
            let mut style = crate::answer::glass_panel(theme);
            style.border.radius = radius::MD.into();
            style
        })
        .into()
}

/// One button of the block: round only on the side that is the outside of the block.
fn segment(theme: &Theme, status: button::Status, first: bool, last: bool) -> button::Style {
    let tk = crate::kit::tk(theme);
    let fill = match status {
        button::Status::Active | button::Status::Disabled => 0.06,
        button::Status::Hovered => 0.14,
        button::Status::Pressed => 0.20,
    };
    let round = radius::SM;
    let corners = match (first, last) {
        (true, true) => round.into(),
        (true, false) => border::left(round),
        (false, true) => border::right(round),
        (false, false) => border::Radius::default(),
    };
    button::Style {
        background: Some(Background::Color(Color {
            a: fill,
            ..tk.text_primary
        })),
        text_color: tk.text_primary,
        border: Border {
            radius: corners,
            ..Border::default()
        },
        ..button::Style::default()
    }
}
