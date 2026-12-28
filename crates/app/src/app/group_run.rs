//! One command on every server of the tab in front, with the answers side by side: servers that
//! said the same thing are put together, so the one that differs stands out.
//!
//! Each runs on a channel of its own, so the shells in the panes are not touched. A command that
//! deletes, stops or restarts something is asked about once more, with the servers named.

use super::*;
use crate::press::button;
use iced::widget::{Column, column, container, row, text};

/// What one server may answer.
const MOST: usize = 4000;

#[derive(Debug, Clone)]
pub(super) enum Msg3 {
    Command(String),
    /// Enter in the box.
    Enter,
    /// The button.
    Run,
    Done(u64, Vec<(String, String)>),
    Close,
}

pub(super) struct GroupRun {
    /// The servers, as they were when the box was opened.
    pub(super) servers: Vec<(String, Arc<dyn term_api::Transport>)>,
    pub(super) command: String,
    /// The command that was warned about; a second press on Run with it unchanged runs it.
    pub(super) warned: Option<String>,
    pub(super) running: Option<u64>,
    /// Servers by what they answered, the largest group first.
    pub(super) answers: Vec<(Vec<String>, String)>,
}

/// A command that deletes, stops or restarts something runs only from the button, and only after
/// its warning has been on screen: Enter, however many times, is not enough.
fn may_run(command: &str, warned: Option<&str>, pressed: bool) -> bool {
    !crate::guard::dangerous(command) || (pressed && warned == Some(command))
}

/// The line a server is given: whatever its login shell is, `sh` runs the command, with what
/// goes wrong and the exit code in the answer.
pub(super) fn wrapped(command: &str) -> String {
    let script = format!("{{\n{command}\n}} 2>&1; echo \"[exit $?]\"");
    format!("sh -c '{}'", script.replace('\'', r"'\''"))
}

/// Puts servers with the same answer together, the largest group first; within that the order of
/// the panes is kept.
pub(super) fn grouped(answers: Vec<(String, String)>) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = Vec::new();
    for (name, answer) in answers {
        match out.iter_mut().find(|(_, a)| *a == answer) {
            Some((names, _)) => names.push(name),
            None => out.push((vec![name], answer)),
        }
    }
    out.sort_by_key(|(names, _)| std::cmp::Reverse(names.len()));
    out
}

pub(super) fn box_id() -> iced::widget::Id {
    iced::widget::Id::new("group-run")
}

impl App {
    pub(super) fn open_group_run(&mut self) -> Task<Msg> {
        let panes = self
            .workspace
            .active_tab()
            .map(|t| t.root.panes())
            .unwrap_or_default();
        let servers: Vec<(String, Arc<dyn term_api::Transport>)> = panes
            .into_iter()
            .filter_map(|id| {
                let name = self.panes.get(&id)?.profile.clone();
                Some((name, self.ssh_transport(id)?))
            })
            .collect();
        if servers.len() < 2 {
            self.notice = Some(
                crate::i18n::tr(
                    "Open a group of servers first: the command runs on the SSH panes of one tab.",
                )
                .to_string(),
            );
            return Task::none();
        }
        self.group_run = Some(GroupRun {
            servers,
            command: String::new(),
            warned: None,
            running: None,
            answers: Vec::new(),
        });
        iced::widget::operation::focus(box_id())
    }

    pub(super) fn on_group_run(&mut self, msg: Msg3) -> Task<Msg> {
        match msg {
            Msg3::Close => self.group_run = None,
            Msg3::Command(text) => {
                if let Some(run) = &mut self.group_run {
                    run.command = text;
                    run.warned = None;
                }
            }
            Msg3::Done(ticket, answers) => {
                if let Some(run) = self.group_run.as_mut()
                    && run.running == Some(ticket)
                {
                    run.running = None;
                    run.answers = grouped(answers);
                }
            }
            msg @ (Msg3::Enter | Msg3::Run) => {
                self.group_ticket += 1;
                let ticket = self.group_ticket;
                let Some(run) = &mut self.group_run else {
                    return Task::none();
                };
                let command = run.command.trim().to_string();
                if command.is_empty() || run.running.is_some() {
                    return Task::none();
                }
                let pressed = matches!(msg, Msg3::Run);
                if !may_run(&command, run.warned.as_deref(), pressed) {
                    run.warned = Some(command);
                    return Task::none();
                }
                run.warned = None;
                run.running = Some(ticket);
                run.answers.clear();
                let servers = run.servers.clone();
                let line = wrapped(&command);
                return Task::perform(
                    blocking(move || {
                        // All at once: a slow server does not hold the others back.
                        let answers = std::thread::scope(|scope| {
                            let asked: Vec<_> = servers
                                .iter()
                                .map(|(name, transport)| {
                                    let line = &line;
                                    scope.spawn(move || {
                                        let answer = transport
                                            .as_any()
                                            .and_then(|a| {
                                                a.downcast_ref::<term_ssh::SshTransport>()
                                            })
                                            .ok_or_else(String::new)
                                            .and_then(|t| t.exec(line))
                                            .unwrap_or_else(|e| format!("could not run: {e}"));
                                        let answer: String =
                                            answer.trim_end().chars().take(MOST).collect();
                                        (name.clone(), answer)
                                    })
                                })
                                .collect();
                            asked.into_iter().filter_map(|t| t.join().ok()).collect()
                        });
                        Ok(answers)
                    }),
                    move |r: Result<Vec<(String, String)>, String>| {
                        super::Msg::GroupRun(Msg3::Done(ticket, r.unwrap_or_default()))
                    },
                );
            }
        }
        Task::none()
    }

    pub(super) fn group_run_box<'a>(&'a self, run: &'a GroupRun) -> Element<'a, super::Msg> {
        let tr = crate::i18n::tr;
        let names: Vec<&str> = run.servers.iter().map(|(n, _)| n.as_str()).collect();
        let careful = run.warned.is_some();
        let mut all = column![
            text(tr("Run on the servers of this tab")).size(18),
            text(names.join(", ")).size(12).style(crate::kit::muted),
            crate::kit::text_input(tr("Command, such as: uptime"), &run.command)
                .id(box_id())
                .on_input(|t| super::Msg::GroupRun(Msg3::Command(t)))
                .on_submit(super::Msg::GroupRun(Msg3::Enter))
                .font(iced::Font::MONOSPACE)
                .padding([8, 12]),
        ]
        .spacing(10);
        if careful {
            all = all.push(
                text(crate::i18n::trf(
                    "This command deletes, stops or restarts something, on {} servers. Press Run again to go on.",
                    &[&names.len().to_string()],
                ))
                .size(12)
                .style(crate::kit::danger_text),
            );
        }
        if run.running.is_some() {
            all = all.push(text(tr("Running...")).size(13).style(crate::kit::muted));
        }
        if !run.answers.is_empty() {
            let mut list = Column::new().spacing(10);
            for (names, answer) in &run.answers {
                list = list.push(
                    column![
                        text(format!("{} · {}", names.len(), names.join(", "))).size(12),
                        container(
                            text(visible_lines(answer))
                                .size(12)
                                .font(iced::Font::MONOSPACE)
                        )
                        .padding(8)
                        .width(Fill)
                        .style(crate::kit::card),
                    ]
                    .spacing(4),
                );
            }
            all = all.push(
                container(crate::tokens::vscroll(list).height(Length::Shrink))
                    .max_height((self.window.height - 280.0).max(80.0)),
            );
        }
        let ready = !run.command.trim().is_empty() && run.running.is_none();
        all = all.push(
            row![
                text("").width(Fill),
                button(text(tr("Close")).size(13))
                    .style(crate::kit::secondary)
                    .on_press(super::Msg::GroupRun(Msg3::Close)),
                button(text(tr("Run")).size(13))
                    .style(if careful {
                        crate::kit::danger
                    } else {
                        crate::kit::primary
                    })
                    .on_press_maybe(ready.then_some(super::Msg::GroupRun(Msg3::Run))),
            ]
            .spacing(8),
        );
        dialogs::modal(all, 720.0)
    }
}

/// What a server printed, safe to show: nothing in it moves the cursor or turns the text around.
fn visible_lines(answer: &str) -> String {
    answer
        .chars()
        .filter(|c| {
            matches!(c, '\n' | '\t')
                || !(c.is_control()
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_with_the_same_answer_are_put_together() {
        let said = |name: &str, what: &str| (name.to_string(), what.to_string());
        let out = grouped(vec![said("a", "old"), said("b", "new"), said("c", "new")]);
        assert_eq!(
            out,
            vec![
                (vec!["b".to_string(), "c".to_string()], "new".to_string()),
                (vec!["a".to_string()], "old".to_string()),
            ]
        );
    }

    #[test]
    fn enter_alone_never_runs_a_command_that_deletes() {
        let rm = "rm -rf /srv/old";
        assert!(!may_run(rm, None, false) && !may_run(rm, None, true));
        assert!(!may_run(rm, Some(rm), false));
        assert!(may_run(rm, Some(rm), true));
        assert!(!may_run(rm, Some("rm -rf /srv/other"), true));
        assert!(may_run("uptime", None, false));
    }

    #[cfg(unix)]
    #[test]
    fn the_command_keeps_its_quotes_and_tells_how_it_ended() {
        let line = wrapped("echo 'it'\\''s here'; echo oops >&2; false");
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &line])
            .output()
            .expect("sh");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "it's here\noops\n[exit 1]\n"
        );
    }
}
