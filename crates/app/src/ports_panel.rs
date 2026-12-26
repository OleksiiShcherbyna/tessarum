//! The ports window of an SSH pane: a card over the pane with the forwards of the connection and
//! a form to add one while connected. A forward is local (a port here leads to a host seen from
//! the server), remote (a port on the server leads to a host seen from here) or dynamic (a SOCKS5
//! proxy here that goes out through the server).

use crate::press::button;
use iced::widget::{Column, Row, container, row, text};
use iced::{Background, Border, Color, Element, Fill, Length, Theme};
use term_ssh::{Forward, ForwardKind, ForwardStatus};

use crate::icons::{Icon, icon};
use crate::kit;

/// Width of the window.
pub const WIDTH: f32 = 560.0;
/// Below this width the window is laid out one thing under another.
const NARROW: f32 = 520.0;

/// Which field of the form changed.
#[derive(Debug, Clone, Copy)]
pub enum Field {
    BindHost,
    BindPort,
    Host,
    Port,
    Description,
}

/// What the user can do in the window.
#[derive(Debug, Clone)]
pub enum Msg {
    Edit(Field, String),
    Kind(ForwardKind),
    Add,
    Remove(usize),
    Close,
}

/// One window.
pub struct Panel {
    pub kind: ForwardKind,
    pub bind_host: String,
    pub bind_port: String,
    pub host: String,
    pub port: String,
    pub description: String,
    pub error: Option<String>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            kind: ForwardKind::Local,
            bind_host: "127.0.0.1".into(),
            bind_port: String::new(),
            host: "127.0.0.1".into(),
            port: String::new(),
            description: String::new(),
            error: None,
        }
    }
}

impl Panel {
    /// Sets a field and clears the last error.
    pub fn edit(&mut self, field: Field, value: String) {
        match field {
            Field::BindHost => self.bind_host = value,
            Field::BindPort => self.bind_port = value,
            Field::Host => self.host = value,
            Field::Port => self.port = value,
            Field::Description => self.description = value,
        }
        self.error = None;
    }

    /// The form emptied after a forward was added; the kind and the addresses stay.
    pub fn added(&mut self) {
        self.bind_port.clear();
        self.port.clear();
        self.description.clear();
        self.error = None;
    }

    /// Reads the form. The error says what is wrong.
    pub fn forward(&self) -> Result<Forward, String> {
        let port = |s: &str, what: &str| {
            s.trim()
                .parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .ok_or_else(|| format!("{what}: `{}` is not a port between 1 and 65535", s.trim()))
        };
        let host = |s: &str, what: &str| {
            let h = s.trim().trim_matches(['[', ']']);
            if h.is_empty() || h.contains(char::is_whitespace) {
                Err(crate::i18n::trf(
                    "{}: the address is empty or has spaces",
                    &[what],
                ))
            } else {
                Ok(h.to_string())
            }
        };
        let (target_host, target_port) = if self.kind == ForwardKind::Dynamic {
            (String::new(), 0)
        } else {
            (host(&self.host, "Target")?, port(&self.port, "Target")?)
        };
        Ok(Forward {
            kind: self.kind,
            bind: host(&self.bind_host, "Listen")?,
            listen: port(&self.bind_port, "Listen")?,
            host: target_host,
            port: target_port,
            description: self.description.trim().to_string(),
        })
    }
}

fn muted(fg: Color) -> Color {
    Color { a: 0.55, ..fg }
}

/// A field with a fixed width in the one-line address row.
fn cell<'a>(placeholder: &str, value: &str, field: Field, width: Length) -> Element<'a, Msg> {
    kit::text_input(placeholder, value)
        .on_input(move |v| Msg::Edit(field, v))
        .on_submit(Msg::Add)
        .width(width)
        .into()
}

/// The joint between two fields: a colon or an arrow.
fn joint<'a>(label: Element<'a, Msg>) -> Element<'a, Msg> {
    container(label)
        .padding([0, 8])
        .center_y(Length::Shrink)
        .into()
}

/// Draws the window.
pub fn view<'a>(
    panel: &'a Panel,
    forwards: Vec<ForwardStatus>,
    fg: Color,
    height: f32,
    width: f32,
) -> Element<'a, Msg> {
    // In a narrow pane the two ends of the forwarding go one under the other, and the buttons
    // each in a row of their own: side by side they would be squeezed out of shape.
    let narrow = width < NARROW;
    let header = row![
        text(crate::i18n::tr("Add port forwarding"))
            .size(18)
            .width(Fill),
        button(icon(Icon::Close, 12.0).center())
            .padding([4, 8])
            .style(kit::ghost)
            .on_press(Msg::Close),
    ]
    .align_y(iced::Center);

    let end = |host: &str, value: &str, field, port: &str, number: &str, number_field| {
        Row::new()
            .align_y(iced::Center)
            .push(cell(host, value, field, Length::FillPortion(5)))
            .push(joint(text(":").size(14).into()))
            .push(cell(port, number, number_field, Length::FillPortion(3)))
    };
    let from = end(
        "127.0.0.1",
        &panel.bind_host,
        Field::BindHost,
        "8000",
        &panel.bind_port,
        Field::BindPort,
    );
    let to = (panel.kind != ForwardKind::Dynamic).then(|| {
        end(
            "127.0.0.1",
            &panel.host,
            Field::Host,
            "80",
            &panel.port,
            Field::Port,
        )
    });
    let address: Element<'a, Msg> = match to {
        None => from.into(),
        Some(to) if narrow => {
            let arrow = container(icon(Icon::ArrowDown, 12.0)).center_x(Fill);
            Column::new()
                .spacing(4)
                .push(from)
                .push(arrow)
                .push(to)
                .into()
        }
        Some(to) => Row::new()
            .align_y(iced::Center)
            .push(from)
            .push(joint(icon(Icon::ArrowRight, 12.0).into()))
            .push(to)
            .into(),
    };

    let description = kit::text_input(crate::i18n::tr("Description"), &panel.description)
        .on_input(|v| Msg::Edit(Field::Description, v))
        .on_submit(Msg::Add);

    let segment = |label: &'static str, kind: ForwardKind| -> Element<'a, Msg> {
        let on = panel.kind == kind;
        button(
            text(crate::i18n::tr(label))
                .size(13)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(if narrow { Fill } else { Length::Shrink })
                .center(),
        )
        // In a narrow window each has room by the length of its word.
        .width(if narrow {
            Length::FillPortion(crate::i18n::tr(label).chars().count() as u16 + 3)
        } else {
            Length::Shrink
        })
        .padding([7, if narrow { 4 } else { 16 }])
        .style(move |theme: &Theme, status| {
            let t = kit::tk(theme);
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if on {
                    t.accent_subtle
                } else if hovered {
                    t.surface_3
                } else {
                    t.surface_2
                })),
                text_color: if on { t.accent } else { t.text_secondary },
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(Msg::Kind(kind))
        .into()
    };
    let kinds = row![
        segment("Local", ForwardKind::Local),
        segment("Remote", ForwardKind::Remote),
        segment("Dynamic", ForwardKind::Dynamic),
    ]
    .spacing(2);
    let words = row![
        icon(Icon::Check, 13.0),
        text(crate::i18n::tr("Forward port"))
            .size(13)
            .wrapping(iced::widget::text::Wrapping::None)
    ]
    .spacing(8)
    .align_y(iced::Center);
    let actions: Element<'a, Msg> = if narrow {
        let go = kit::button(container(words).center_x(Fill))
            .padding([8, 12])
            .width(Fill)
            .on_press(Msg::Add);
        Column::new()
            .spacing(8)
            .push(kinds.width(Fill))
            .push(go)
            .into()
    } else {
        let go = kit::button(words).padding([8, 18]).on_press(Msg::Add);
        row![kinds, iced::widget::space::horizontal(), go]
            .align_y(iced::Center)
            .into()
    };

    let hint = match panel.kind {
        ForwardKind::Local => "A port on this computer leads to an address seen from the server.",
        ForwardKind::Remote => "A port on the server leads to an address seen from this computer.",
        ForwardKind::Dynamic => {
            "A SOCKS5 proxy on this computer: each connection goes out through the server."
        }
    };
    let mut form = Column::new()
        .spacing(8)
        .push(address)
        .push(description)
        .push(text(crate::i18n::tr(hint)).size(12).color(muted(fg)));
    if let Some(e) = &panel.error {
        form = form.push(text(e.as_str()).size(12).style(crate::kit::danger_text));
    }
    form = form.push(actions);

    let mut list = Column::new().spacing(6);
    for (i, s) in forwards.iter().enumerate() {
        let ok = s.error.is_none();
        let mut label = Column::new()
            .spacing(1)
            .push(text(s.forward.to_string()).size(13));
        if !s.forward.description.is_empty() {
            label = label.push(
                text(s.forward.description.clone())
                    .size(11)
                    .color(muted(fg)),
            );
        }
        if let Some(e) = &s.error {
            label = label.push(text(e.clone()).size(11).style(crate::kit::danger_text));
        }
        list = list.push(
            row![
                container(text(""))
                    .width(8)
                    .height(8)
                    .style(move |t: &Theme| container::Style {
                        background: Some(Background::Color(if ok {
                            kit::tk(t).success
                        } else {
                            kit::tk(t).danger
                        })),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
                container(label).width(Fill),
                crate::kit::hint(
                    button(icon(Icon::Trash, 12.0).center())
                        .padding([4, 8])
                        .style(kit::ghost)
                        .on_press(Msg::Remove(i)),
                    "Delete",
                    None
                ),
            ]
            .spacing(8)
            .align_y(iced::Center),
        );
    }
    let mut body = Column::new().spacing(12).push(header).push(form);
    if !forwards.is_empty() {
        body = body
            .push(kit::hline())
            .push(crate::tokens::vscroll(list).height(Length::Shrink));
    }
    container(body)
        .padding(if narrow { 12 } else { 18 })
        .width(Length::Fixed(width))
        .max_height(height)
        .style(crate::tokens::raised)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(kind: ForwardKind) -> Panel {
        Panel {
            kind,
            bind_port: "8000".into(),
            port: "80".into(),
            description: " web ".into(),
            ..Panel::default()
        }
    }

    #[test]
    fn the_form_makes_a_forward_of_each_kind() {
        let f = filled(ForwardKind::Local).forward().expect("ok");
        assert_eq!(
            (f.bind.as_str(), f.listen, f.host.as_str(), f.port),
            ("127.0.0.1", 8000, "127.0.0.1", 80)
        );
        assert_eq!(f.description, "web");
        let d = filled(ForwardKind::Dynamic).forward().expect("ok");
        assert_eq!((d.kind, d.port), (ForwardKind::Dynamic, 0));
        assert_eq!(
            filled(ForwardKind::Remote).forward().expect("ok").kind,
            ForwardKind::Remote
        );
    }

    #[test]
    fn mistakes_in_the_form_are_explained() {
        let mut p = filled(ForwardKind::Local);
        p.bind_port = "nope".into();
        assert!(p.forward().expect_err("bad").starts_with("Listen"));
        let mut p = filled(ForwardKind::Local);
        p.port = "0".into();
        assert!(p.forward().expect_err("bad").starts_with("Target"));
        let mut p = filled(ForwardKind::Local);
        p.host = " ".into();
        assert!(p.forward().is_err());
        // A dynamic forward has no target to check.
        let mut p = filled(ForwardKind::Dynamic);
        p.port.clear();
        p.host.clear();
        assert!(p.forward().is_ok());
    }

    fn snapshot(element: Element<'_, ()>, size: iced::Size) -> iced_test::simulator::Snapshot {
        use std::borrow::Cow;
        let t = crate::tokens::MIDNIGHT;
        let font = include_bytes!("../assets/fonts/SourceSans3-Variable.ttf").as_slice();
        let symbols = include_bytes!("../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice();
        let settings = iced::Settings {
            fonts: vec![Cow::Borrowed(font), Cow::Borrowed(symbols)],
            default_font: iced::Font::with_name("Source Sans 3"),
            ..iced::Settings::default()
        };
        let mut ui = iced_test::Simulator::with_size(
            settings,
            size,
            container(element)
                .padding(10)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.surface_0)),
                    ..container::Style::default()
                }),
        );
        let theme = Theme::custom(
            "t".to_string(),
            iced::theme::Palette {
                background: t.surface_0,
                text: t.text_primary,
                primary: t.accent,
                success: t.success,
                warning: t.warning,
                danger: t.danger,
            },
        );
        ui.snapshot(&theme).expect("draw")
    }

    /// The window and the transfer card, drawn to a file for a look: `GALLERY_OUT=dir`.
    #[test]
    #[ignore = "writes files; run by hand"]
    fn pictures_of_the_ports_window_and_the_transfer_card() {
        let Some(out) = std::env::var_os("GALLERY_OUT") else {
            return;
        };
        let fg = crate::tokens::MIDNIGHT.text_primary;
        let panel = Panel::default();
        let list = vec![
            ForwardStatus {
                forward: Forward {
                    kind: ForwardKind::Local,
                    bind: "127.0.0.1".into(),
                    listen: 8000,
                    host: "127.0.0.1".into(),
                    port: 80,
                    description: "web".into(),
                },
                error: None,
            },
            ForwardStatus {
                forward: Forward {
                    kind: ForwardKind::Dynamic,
                    bind: "127.0.0.1".into(),
                    listen: 1080,
                    host: String::new(),
                    port: 0,
                    description: String::new(),
                },
                error: Some("address already in use".into()),
            },
        ];
        let path = std::path::Path::new(&out).join("ports-window");
        assert!(
            snapshot(
                view(&panel, list, fg, 600.0, WIDTH).map(|_| ()),
                iced::Size::new(600.0, 420.0)
            )
            .matches_image(path)
            .expect("write")
        );
        let progress = term_sftp::Progress::new();
        progress
            .total
            .store(1000, std::sync::atomic::Ordering::Relaxed);
        progress
            .done
            .store(370, std::sync::atomic::Ordering::Relaxed);
        progress
            .files_total
            .store(12, std::sync::atomic::Ordering::Relaxed);
        progress
            .files_done
            .store(4, std::sync::atomic::Ordering::Relaxed);
        let transfer = crate::sftp_panel::Transfer {
            label: "Uploading project".into(),
            progress,
            meter: Default::default(),
        };
        let path = std::path::Path::new(&out).join("transfer-card");
        assert!(
            snapshot(
                crate::sftp_panel::toast(&crate::sftp_panel::Card::Running(&transfer), fg),
                iced::Size::new(420.0, 110.0)
            )
            .matches_image(path)
            .expect("write")
        );
    }
}
