//! What a screen reader is told: the tabs, the terminal in front, and what is asked or said over
//! it. Words are put together only once somebody has asked.

use super::*;

impl App {
    /// What is on screen, in words. It goes to the person's own screen reader, so nothing that
    /// can be seen is left out; a passphrase being typed is not part of it.
    pub(super) fn screen_words(&self) -> term_access::Screen {
        let tr = crate::i18n::tr;
        let front = self.workspace.active_pane();
        let tabs = self
            .workspace
            .tabs()
            .iter()
            .map(|t| {
                let panes = t.root.panes();
                let shown = front.is_some_and(|p| panes.contains(&p));
                let pane = front.filter(|_| shown).or_else(|| panes.first().copied());
                (pane.map_or_else(String::new, |p| self.tab_name(p)), shown)
            })
            .collect();
        let pane = front.and_then(|id| self.panes.get(&id));
        let lines = pane.map_or_else(Vec::new, |p| {
            p.snapshot
                .text()
                .lines()
                .map(|l| l.trim_end().to_string())
                .collect()
        });
        // The column counts cells; the line has one character for a wide one.
        let cursor = pane
            .and_then(|p| p.snapshot.cursor.as_ref())
            .map(|c| (c.row, c.col));
        let says = if let Some(m) = &self.pending_mcp {
            Some(format!("{}: {}", m.place, visible(&m.text)))
        } else if let Some(d) = &self.danger {
            Some(format!("{}: {}", d.server, visible(&d.command)))
        } else if let Some(p) = &self.pending_paste {
            Some(format!("{} {}", tr("Paste this text?"), visible(&p.text)))
        } else if self.pending_close.is_some() {
            Some(tr("Close").to_string())
        } else if self.unlock.is_some() {
            Some(tr("Unlock the vault").to_string())
        } else {
            self.notice.clone()
        };
        term_access::Screen {
            title: self.title.clone(),
            tabs,
            lines,
            cursor,
            says,
        }
    }

    /// Tells the system what changed. The first call puts the bridge on the window.
    pub(super) fn tell_screen_reader(&mut self) -> Task<Msg> {
        if self.heard.is_some() && !term_access::watched() {
            return Task::none();
        }
        let screen = if term_access::watched() {
            self.screen_words()
        } else {
            term_access::Screen::default()
        };
        if self.heard.as_ref() == Some(&screen) {
            return Task::none();
        }
        window::oldest().and_then({
            // Kept only when there is a window to tell: before that the next call tries again.
            move |id| {
                let screen = screen.clone();
                window::run(id, move |w| {
                    term_access::show(w, screen.clone());
                    screen
                })
                .map(Msg::Heard)
            }
        })
    }
}

/// Somebody started to read the window.
pub(super) fn access_events() -> impl iced::futures::Stream<Item = Msg> {
    term_access::activations().map(|()| Msg::Watched)
}
