//! The card shown the first time Tessarum is opened: servers, colours and AI in one place.

use crate::press::button;
use iced::widget::{column, row, text};
use iced::{Element, Fill};

use crate::i18n::{tr, trf};

/// The colour schemes offered on the card; the rest are in Settings.
const SCHEMES: [&str; 6] = [
    "tokyo-night",
    "catppuccin-mocha",
    "dracula",
    "nord",
    "gruvbox-dark",
    "light",
];

/// What a button of the card does.
#[derive(Debug, Clone)]
pub enum Act {
    Scheme(String),
    Import,
    Imported(Option<std::path::PathBuf>),
    SetUpAi,
    Done,
}

/// What the card says.
pub struct Facts<'a> {
    /// Hosts found in `~/.ssh/config`.
    pub ssh_hosts: usize,
    /// The scheme in use.
    pub scheme: &'a str,
    /// Who answers Explain and Fix now.
    pub ai: String,
    /// What the last import did.
    pub imported: Option<&'a str>,
}

/// The inside of the card.
pub fn view<'a, M: Clone + 'a>(facts: Facts<'a>, msg: fn(Act) -> M) -> Element<'a, M> {
    let plain = |label: &'static str, act: Act| {
        button(text(tr(label)).size(13))
            .padding([6, 12])
            .style(crate::kit::secondary)
            .on_press(msg(act))
    };
    let have = term_config::builtin_schemes();
    let schemes = SCHEMES
        .iter()
        .filter(|name| have.iter().any(|s| s.name == **name))
        .fold(row![].spacing(6), |all, name| {
            let chosen = *name == facts.scheme;
            let Some(scheme) = have.iter().find(|s| s.name == **name) else {
                return all;
            };
            let paint = crate::app::rgb;
            let (bg, fg) = (paint(scheme.background), paint(scheme.foreground));
            // Each one is shown in its own colours, with a few of them beside the name.
            let dots = [1, 2, 3, 4, 5]
                .into_iter()
                .fold(row![].spacing(2), |dots, i| {
                    dots.push(text("\u{25cf}").size(9).color(paint(scheme.ansi[i])))
                });
            all.push(
                button(
                    row![text(*name).size(12).color(fg), dots]
                        .spacing(8)
                        .align_y(iced::Center),
                )
                .padding([5, 10])
                .style(move |theme: &iced::Theme, _| iced::widget::button::Style {
                    background: Some(iced::Background::Color(bg)),
                    text_color: fg,
                    border: iced::Border {
                        color: if chosen {
                            crate::kit::tk(theme).accent
                        } else {
                            crate::kit::tk(theme).border_default
                        },
                        width: if chosen { 2.0 } else { 1.0 },
                        radius: 8.0.into(),
                    },
                    ..iced::widget::button::Style::default()
                })
                .on_press(msg(Act::Scheme((*name).to_string()))),
            )
        });
    let servers = if facts.ssh_hosts == 0 {
        tr("Add them in the server list on the left, or bring them from another terminal.")
            .to_string()
    } else {
        trf(
            "{} from your .ssh/config are already in the server list on the left.",
            &[&facts.ssh_hosts.to_string()],
        )
    };
    let mut all = column![
        text(tr("Welcome to Tessarum")).size(22),
        text(tr("Your servers")).size(15),
        text(servers).size(13),
        plain("Import from another terminal", Act::Import),
    ]
    .spacing(8);
    if let Some(done) = facts.imported {
        all = all.push(text(done).size(12));
    }
    all.push(text(tr("Colours")).size(15))
        .push(schemes.wrap())
        .push(text(crate::i18n::tr("AI")).size(15))
        .push(text(facts.ai).size(13))
        .push(plain("Set up AI", Act::SetUpAi))
        .push(
            row![
                iced::widget::space().width(Fill),
                button(text(tr("Begin")).size(14))
                    .padding([7, 18])
                    .style(crate::kit::primary)
                    .on_press(msg(Act::Done)),
            ]
            .width(Fill),
        )
        .into()
}
