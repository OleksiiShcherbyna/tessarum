//! Find in all tabs: one box, the lines that match in every pane, and a click goes there.

use crate::press::button;
use iced::widget::{column, container, row, text};
use std::sync::Arc;

use super::*;

/// The most lines listed from one pane, and in all: enough to choose from, quick to draw.
const PER_PANE: usize = 30;
const IN_ALL: usize = 200;
/// Shorter words match nearly every line.
const SHORTEST: usize = 2;

/// The box and what it found.
#[derive(Default)]
pub(super) struct Everywhere {
    pub(super) query: String,
    pub(super) hits: Vec<Hit>,
    /// The list was cut at its most.
    pub(super) more: bool,
}

/// One line that matches.
pub(super) struct Hit {
    pub(super) pane: PaneId,
    /// Where it was when found: 0 is the top of the live screen, history is negative.
    pub(super) line: i32,
    pub(super) tab: String,
    pub(super) text: String,
}

fn box_id() -> iced::widget::Id {
    iced::widget::Id::new("find-all")
}

/// The words of one line of a pane, without the blank end.
fn line_text(session: &Session, line: i32) -> Option<String> {
    let text = session
        .text_in_range((line, 0), (line, usize::MAX))
        .ok()?
        .trim()
        .to_string();
    (!text.is_empty()).then_some(text)
}

/// The lines of a pane that hold the words, newest first, each once.
fn lines_with(session: &Session, query: &str) -> Vec<i32> {
    let mut lines: Vec<i32> = session
        .search(query, false)
        .unwrap_or_default()
        .iter()
        .map(|m| m.line)
        .collect();
    lines.reverse();
    lines.dedup();
    lines
}

impl App {
    pub(super) fn open_everywhere(&mut self) -> Task<Msg> {
        self.search = None;
        self.everywhere = Some(Everywhere::default());
        iced::widget::operation::focus(box_id())
    }

    /// Looks through every pane of every tab for the words in the box.
    pub(super) fn find_everywhere(&mut self, query: String) {
        let mut found = Everywhere {
            query,
            ..Everywhere::default()
        };
        if found.query.trim().chars().count() >= SHORTEST {
            let panes: Vec<_> = self
                .workspace
                .tabs()
                .iter()
                .flat_map(|tab| tab.root.panes().into_iter().map(move |pane| (tab, pane)))
                .filter_map(|(tab, pane)| {
                    let session = Arc::clone(&self.panes.get(&pane)?.session);
                    Some((tab.shown_title().to_string(), pane, session))
                })
                .collect();
            // A long history takes a while to look through: all panes at once, as this is done
            // again at every letter typed.
            let lines: Vec<Vec<i32>> = std::thread::scope(|scope| {
                let query = &found.query;
                let work: Vec<_> = panes
                    .iter()
                    .map(|(_, _, session)| scope.spawn(move || lines_with(session, query)))
                    .collect();
                work.into_iter()
                    .map(|w| w.join().unwrap_or_default())
                    .collect()
            });
            'panes: for ((tab, pane, session), lines) in panes.iter().zip(lines) {
                for (n, line) in lines.into_iter().enumerate() {
                    if n == PER_PANE {
                        found.more = true;
                        break;
                    }
                    if found.hits.len() == IN_ALL {
                        found.more = true;
                        break 'panes;
                    }
                    if let Some(text) = line_text(session, line) {
                        found.hits.push(Hit {
                            pane: *pane,
                            line,
                            tab: tab.clone(),
                            text,
                        });
                    }
                }
            }
        }
        self.everywhere = Some(found);
    }

    /// Shows the tab and the pane of a found line, scrolled to it, with the words marked.
    pub(super) fn go_to_hit(&mut self, index: usize) {
        let Some(mut found) = self.everywhere.take() else {
            return;
        };
        if index >= found.hits.len() {
            self.everywhere = Some(found);
            return;
        }
        let hit = found.hits.swap_remove(index);
        let Some(tab) = self
            .workspace
            .tabs()
            .iter()
            .position(|t| t.root.panes().contains(&hit.pane))
        else {
            return;
        };
        self.workspace.activate(tab);
        self.workspace.focus_pane(hit.pane);
        self.settings_active = false;
        self.maximized = None;
        let Some(p) = self.panes.get(&hit.pane) else {
            return;
        };
        // Output may have come since the search, moving the line up: take the one with the same
        // words that is nearest to where it was.
        let line = lines_with(&p.session, &found.query)
            .into_iter()
            .filter(|l| line_text(&p.session, *l).as_deref() == Some(hit.text.as_str()))
            .min_by_key(|l| l.abs_diff(hit.line))
            .unwrap_or(hit.line);
        let matches = p.session.search(&found.query, false).unwrap_or_default();
        let current = matches.iter().position(|m| m.line == line);
        let _ = p.session.scroll_to_line(line);
        self.search = Some(Search {
            query: found.query,
            case_sensitive: false,
            whole_word: false,
            regex: false,
            error: None,
            pane: hit.pane,
            matches,
            current,
        });
        self.refresh(hit.pane);
    }

    pub(super) fn everywhere_box<'a>(&self, found: &'a Everywhere) -> Element<'a, Msg> {
        let note = if found.query.trim().chars().count() < SHORTEST {
            crate::i18n::tr("Type at least two letters.").to_string()
        } else if found.hits.is_empty() {
            crate::i18n::tr("no matches").to_string()
        } else if found.more {
            crate::i18n::trf("The first {} lines", &[&found.hits.len().to_string()])
        } else {
            crate::i18n::trf("Lines found: {}", &[&found.hits.len().to_string()])
        };
        let one_line = iced::widget::text::Wrapping::None;
        let mut list = Column::new().spacing(2);
        for (i, hit) in found.hits.iter().enumerate() {
            list = list.push(
                button(
                    container(
                        row![
                            container(
                                text(&hit.tab)
                                    .size(11)
                                    .style(crate::kit::muted)
                                    .wrapping(one_line)
                            )
                            .width(110)
                            .clip(true),
                            text(&hit.text)
                                .size(13)
                                .font(iced::Font::MONOSPACE)
                                .wrapping(one_line),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .width(Fill)
                    .clip(true),
                )
                .width(Fill)
                .padding([4, 8])
                .style(button::text)
                .on_press(Msg::EverywhereGo(i)),
            );
        }
        let panel = container(
            column![
                crate::kit::text_input(crate::i18n::tr("Find in all tabs"), &found.query)
                    .id(box_id())
                    .on_input(Msg::EverywhereInput)
                    .on_submit(Msg::EverywhereGo(0))
                    .padding([8, 12]),
                text(note).size(11).style(crate::kit::muted),
                crate::tokens::vscroll(list).height(Length::Shrink),
            ]
            .spacing(8),
        )
        .padding(10)
        .max_width(760)
        .max_height((self.window.height - TAB_BAR - 24.0).max(120.0))
        .style(crate::tokens::raised);
        container(iced::widget::opaque(panel))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .padding(iced::Padding::ZERO.top(TAB_BAR + 8.0).left(12).right(12))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_found_in_another_tab_and_a_click_goes_to_it() {
        let (mut app, _) = App::boot();
        app.paths = None;
        app.welcome = None;
        let first = app.workspace.active_pane().expect("pane");
        app.workspace.open_tab("logs");
        let second = app.workspace.active_pane().expect("pane");
        crate::app::tests::show(&mut app, first, (80, 24), "all is well\n");
        let mut script = String::from("error: disk is full\n");
        for i in 0..60 {
            script.push_str(&format!("line {i}\n"));
        }
        crate::app::tests::show(&mut app, second, (80, 24), &script);
        app.workspace.activate(0);

        app.find_everywhere("e".into());
        assert!(
            app.everywhere.as_ref().is_some_and(|f| f.hits.is_empty()),
            "one letter is not looked for"
        );
        app.find_everywhere("disk is".into());
        let found = app.everywhere.as_ref().expect("box");
        assert_eq!(found.hits.len(), 1);
        assert_eq!(found.hits[0].pane, second);
        assert_eq!(found.hits[0].text, "error: disk is full");

        app.go_to_hit(0);
        assert!(app.everywhere.is_none());
        assert_eq!(app.workspace.active_pane(), Some(second));
        let search = app.search.as_ref().expect("marked");
        assert_eq!(search.current, Some(0));
        assert!(
            app.panes[&second].snapshot.display_offset > 0,
            "scrolled back to the line"
        );
    }
}
