//! One-time advice, said when it first has a use: what can be done with a server is easy to miss.

use super::*;
use crate::press::button;
use iced::widget::{column, container, row, text};

/// What a button of the card does.
#[derive(Debug, Clone, Copy)]
pub(super) enum Tip {
    /// Open the panel with the server's files.
    Files,
    /// Open the profile, where the server is marked and command blocks are switched on.
    Profile,
    Done,
}

impl App {
    /// The file whose presence says the advice about servers was given.
    fn server_tip_mark(&self) -> Option<PathBuf> {
        Some(self.paths.as_ref()?.root().join("tip-server"))
    }

    /// Called for a new pane: the first one on a server gets the card, once ever.
    pub(super) fn offer_server_tip(&mut self, pane: PaneId, kind: &str) {
        if kind != "ssh" || self.server_tip_given {
            return;
        }
        let mark = self.server_tip_mark();
        self.server_tip_given = true;
        if mark.as_ref().is_some_and(|m| m.exists()) {
            return;
        }
        if let Some(mark) = mark
            && let Err(e) = std::fs::write(mark, "")
        {
            tracing::warn!(%e, "cannot remember that the tip was shown");
        }
        self.tip = Some(pane);
    }

    pub(super) fn on_tip(&mut self, tip: Tip) -> Task<Msg> {
        let Some(pane) = self.tip.take() else {
            return Task::none();
        };
        match tip {
            Tip::Files => return self.sftp_toggle(pane),
            Tip::Profile => {
                let name = self.panes.get(&pane).map(|p| p.profile.clone());
                self.open_settings();
                if let Some(page) = &mut self.settings_page {
                    page.section = settings_ui::Section::Profiles;
                    // A host from the SSH config has no profile of its own to open.
                    page.profile_form = name.and_then(|name| {
                        let p = self.settings.config.profiles.get(&name)?;
                        Some(crate::profile_form::ProfileForm::from_profile(&name, p))
                    });
                }
            }
            Tip::Done => {}
        }
        Task::none()
    }

    /// The card, over the bottom of the window while its pane is the one in front.
    pub(super) fn server_tip(&self) -> Option<Element<'_, Msg>> {
        let pane = self.tip?;
        if self.settings_active || self.workspace.active_pane() != Some(pane) {
            return None;
        }
        let tr = crate::i18n::tr;
        let act = |label: &'static str, tip: Tip| {
            button(text(crate::i18n::tr(label)).size(13))
                .padding([6, 12])
                .style(crate::kit::secondary)
                .on_press(Msg::Tip(tip))
        };
        let body = container(
            column![
                text(tr("On a server")).size(14),
                text(tr(
                    "Its files open in a panel beside the terminal. In its profile you can mark it as production, so that a risky command is asked about, and switch on command blocks.",
                ))
                .size(13),
                row![
                    act("Show files", Tip::Files),
                    act("Open the profile", Tip::Profile),
                    act("Got it", Tip::Done),
                ]
                .spacing(8),
            ]
            .spacing(8),
        )
        .padding(12)
        .max_width(520)
        .style(crate::tokens::raised);
        Some(
            container(iced::widget::opaque(body))
                .width(Fill)
                .height(Fill)
                .align_bottom(Fill)
                .center_x(Fill)
                .padding(12)
                .into(),
        )
    }
}
