//! The window of containers and pods: those of this computer or of the server in front, what
//! each is doing, and what can be done with it. Stopping, restarting and deleting name their
//! target and wait for a second press.

use crate::press::button;
use iced::widget::{Column, Row, column, container, row, text};
use iced::{Background, Element, Fill, Length, Task};
use term_config::browse::{self, Action, Item, Kind};

use super::*;

/// The filter of the window.
pub(super) const FILTER: &str = "containers-filter";

/// How long a program here may take.
const WAIT: Duration = Duration::from_secs(30);
/// Most rows drawn; the filter finds the rest.
const SHOWN: usize = 200;

/// Where the programs run.
#[derive(Clone)]
pub(super) enum Place {
    Here,
    /// The server of an SSH pane, and the profile it was opened from.
    Server(PaneId, String),
}

/// One open window.
pub(super) struct Browser {
    /// The server of the pane that was in front, to switch to.
    server: Option<(PaneId, String)>,
    pub place: Place,
    pub kind: Kind,
    /// `None` while the listing is being read.
    pub rows: Option<Result<Vec<Item>, String>>,
    /// The cluster `kubectl` talks to.
    pub context: String,
    pub filter: String,
    /// The action waiting for its second press.
    pub ask: Option<(Action, Item)>,
    /// How the last action ended.
    pub said: Option<Result<String, String>>,
    /// Answers to older questions are dropped.
    turn: u64,
}

#[derive(Debug, Clone)]
pub(super) enum Msg3 {
    Close,
    Kind(Kind),
    Place(bool),
    Refresh,
    Filter(String),
    Listed(u64, Result<(Vec<Item>, String), String>),
    Act(Action, Item),
    Confirm,
    Keep,
    Done(u64, Result<String, String>),
    Explain(String),
}

/// How the programs are reached: found here once, or the connection.
enum Runner {
    Here,
    Server(Arc<dyn term_api::Transport>),
}

/// Runs a program of this computer; what it printed, or why it failed.
fn run_here(name: &str, args: &[String]) -> Result<String, String> {
    let path = std::env::var_os("PATH");
    let more = term_config::search_path(path.as_deref(), dirs::home_dir().as_deref());
    let exe = term_config::find_program(name, path.as_deref())
        .or_else(|| term_config::find_program(name, more.as_deref()))
        .ok_or_else(|| crate::i18n::trf("`{}` is not installed here", &[name]))?;
    let mut command = std::process::Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let child = command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let id = child.id();
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(child.wait_with_output());
    });
    let out = match ended.recv_timeout(WAIT) {
        Ok(out) => out.map_err(|e| e.to_string())?,
        Err(_) => {
            stop_process(id);
            return Err(crate::i18n::tr("no answer in time").to_string());
        }
    };
    let said = String::from_utf8_lossy(if out.status.success() {
        &out.stdout
    } else {
        &out.stderr
    });
    if out.status.success() {
        Ok(said.into_owned())
    } else {
        Err(said.trim().chars().take(400).collect())
    }
}

/// Ends a program that did not answer.
fn stop_process(id: u32) {
    let id = id.to_string();
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/F", "/PID", &id]);
        c
    } else {
        let mut c = std::process::Command::new("kill");
        c.arg(&id);
        c
    };
    let _ = command.status();
}

/// The line that ends what a server printed, with how the command ended.
const ENDED: &str = "tessarum-ended:";

/// What a server printed, or why it failed.
fn server_said(out: &str) -> Result<String, String> {
    let (said, code) = out
        .rsplit_once(ENDED)
        .ok_or_else(|| crate::i18n::tr("the server did not answer").to_string())?;
    if code.trim() == "0" {
        Ok(said.to_string())
    } else {
        Err(said.trim().chars().take(400).collect())
    }
}

impl Runner {
    fn run(&self, kind: Kind, args: &[String]) -> Result<String, String> {
        match self {
            Runner::Here => run_here(browse::program(kind), args),
            Runner::Server(t) => {
                let ssh = t
                    .as_any()
                    .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                    .ok_or_else(|| crate::i18n::tr("the server did not answer").to_string())?;
                let line = browse::command_line(kind, args);
                server_said(&ssh.exec(&format!("{line} 2>&1; echo \"{ENDED}$?\""))?)
            }
        }
    }
}

impl App {
    /// Opens the window on the server in front, when the pane in front is one, else here.
    pub(super) fn open_browser(&mut self) -> Task<Msg> {
        let server = self.workspace.active_pane().and_then(|p| {
            self.ssh_transport(p)?;
            Some((p, self.panes.get(&p)?.profile.clone()))
        });
        let place = match &server {
            Some((pane, name)) => Place::Server(*pane, name.clone()),
            None => Place::Here,
        };
        self.palette = None;
        self.browser = Some(Browser {
            server,
            place,
            kind: Kind::Docker,
            rows: None,
            context: String::new(),
            filter: String::new(),
            ask: None,
            said: None,
            turn: 0,
        });
        Task::batch([self.browser_list(), iced::widget::operation::focus(FILTER)])
    }

    /// The window with these rows, for the pictures.
    #[cfg(test)]
    pub(crate) fn fake_browser(&mut self, rows: Vec<Item>, ask: bool) {
        let ask = ask.then(|| rows.first().map(|r| (Action::Stop, r.clone())));
        self.browser = Some(Browser {
            server: None,
            place: Place::Here,
            kind: Kind::Docker,
            rows: Some(Ok(rows)),
            context: String::new(),
            filter: String::new(),
            ask: ask.flatten(),
            said: None,
            turn: 0,
        });
    }

    fn runner(&self, place: &Place) -> Result<Runner, String> {
        match place {
            Place::Here => Ok(Runner::Here),
            Place::Server(pane, _) => self
                .ssh_transport(*pane)
                .map(Runner::Server)
                .ok_or_else(|| crate::i18n::tr("the connection is closed").to_string()),
        }
    }

    /// Reads the list again.
    fn browser_list(&mut self) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        b.turn += 1;
        b.rows = None;
        b.ask = None;
        let (turn, kind, place) = (b.turn, b.kind, b.place.clone());
        let runner = self.runner(&place);
        Task::perform(
            blocking(move || {
                let runner = runner?;
                let rows = browse::parse(kind, &runner.run(kind, &browse::list_args(kind))?);
                let context = if kind == Kind::Kubernetes {
                    let args = ["config", "current-context"].map(String::from);
                    runner
                        .run(kind, &args)
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                } else {
                    String::new()
                };
                Ok((rows, context))
            }),
            move |r| Msg::Browser(Msg3::Listed(turn, r)),
        )
    }

    pub(super) fn on_browser(&mut self, m: Msg3) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        match m {
            Msg3::Close => self.browser = None,
            Msg3::Kind(kind) => {
                b.kind = kind;
                b.said = None;
                return self.browser_list();
            }
            Msg3::Place(server) => {
                b.place = match (&b.server, server) {
                    (Some((pane, name)), true) => Place::Server(*pane, name.clone()),
                    _ => Place::Here,
                };
                b.said = None;
                return self.browser_list();
            }
            Msg3::Refresh => return self.browser_list(),
            Msg3::Filter(f) => b.filter = f,
            Msg3::Listed(turn, result) => {
                if turn == b.turn {
                    b.rows = Some(result.map(|(rows, context)| {
                        b.context = context;
                        rows
                    }));
                }
            }
            Msg3::Act(action, item) => {
                if action.destructive() {
                    b.ask = Some((action, item));
                } else if action.in_terminal() {
                    return self.browser_open(action, &item);
                } else {
                    return self.browser_do(action, item);
                }
            }
            Msg3::Keep => b.ask = None,
            Msg3::Explain(why) => {
                if let Some(d) = term_config::diagnose::diagnose(&why) {
                    self.browser = None;
                    self.insight = Some(insight::Insight::Why(d));
                }
            }
            Msg3::Confirm => {
                if let Some((action, item)) = b.ask.take() {
                    return self.browser_do(action, item);
                }
            }
            Msg3::Done(turn, result) => {
                if turn == b.turn {
                    b.said = Some(result);
                    return self.browser_list();
                }
            }
        }
        Task::none()
    }

    /// Does an action and says how it went.
    fn browser_do(&mut self, action: Action, item: Item) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        let Some(args) = browse::action_args(b.kind, action, &item) else {
            return Task::none();
        };
        // The list is not to be pressed again while this runs.
        b.rows = None;
        b.said = None;
        let (turn, kind, place) = (b.turn, b.kind, b.place.clone());
        let runner = self.runner(&place);
        let done = format!("{}: {}", crate::i18n::tr(label(action)), item.name);
        Task::perform(
            blocking(move || runner?.run(kind, &args).map(|_| done)),
            move |r| Msg::Browser(Msg3::Done(turn, r)),
        )
    }

    /// Opens a tab that shows an action: the program itself here, or a new connection to the
    /// server with the command typed into it.
    fn browser_open(&mut self, action: Action, item: &Item) -> Task<Msg> {
        let Some(b) = self.browser.as_ref() else {
            return Task::none();
        };
        let Some(args) = browse::action_args(b.kind, action, item) else {
            return Task::none();
        };
        let kind = b.kind;
        let what = format!("{}: {}", crate::i18n::tr(label(action)), item.name);
        let (name, profile) = match &b.place {
            Place::Here => {
                let program = browse::program(kind);
                let path = std::env::var_os("PATH");
                let more = term_config::search_path(path.as_deref(), dirs::home_dir().as_deref());
                let exe = term_config::find_program(program, path.as_deref())
                    .or_else(|| term_config::find_program(program, more.as_deref()));
                let profile = term_config::Profile {
                    kind: "local".into(),
                    program: Some(exe.map_or_else(|| program.into(), |p| p.display().to_string())),
                    args,
                    ..Default::default()
                };
                (what, profile)
            }
            Place::Server(_, server) => {
                let Some(mut profile) = self.settings.profile(server).cloned() else {
                    return Task::none();
                };
                profile.after_connect = Some(browse::command_line(kind, &args));
                // A session kept on the server types its line only when it is first made.
                (profile.persist, profile.tmux) = (None, None);
                (format!("{what} @ {server}"), profile)
            }
        };
        self.settings.add_session_profile(name.clone(), profile);
        self.browser = None;
        self.begin(Pending::NewTab(name, None))
    }

    pub(super) fn browser_box<'a>(&'a self, b: &'a Browser) -> Element<'a, Msg> {
        let send = |m| Msg::Browser(m);
        let chip = |label: String, on: bool, m: Msg3| {
            button(text(label).size(13))
                .padding([4, 10])
                .style(if on {
                    crate::kit::primary
                } else {
                    crate::kit::secondary
                })
                .on_press(send(m))
        };
        let mut picks = Row::new()
            .spacing(6)
            .align_y(iced::Center)
            .push(chip(
                "Docker".into(),
                b.kind == Kind::Docker,
                Msg3::Kind(Kind::Docker),
            ))
            .push(chip(
                "Kubernetes".into(),
                b.kind == Kind::Kubernetes,
                Msg3::Kind(Kind::Kubernetes),
            ))
            .push(container(text("")).width(Fill));
        let here = matches!(b.place, Place::Here);
        if let Some((_, server)) = &b.server {
            picks = picks
                .push(chip(
                    crate::i18n::tr("This computer").into(),
                    here,
                    Msg3::Place(false),
                ))
                .push(chip(server.clone(), !here, Msg3::Place(true)));
        }
        let target = match &b.place {
            Place::Here => crate::i18n::tr("This computer").to_string(),
            Place::Server(_, server) => server.clone(),
        };
        let production = matches!(&b.place, Place::Server(_, s)
            if self.settings.profile(s).is_some_and(|p| p.production == Some(true)));
        let mut head = row![
            text(crate::i18n::tr("Containers and pods"))
                .size(16)
                .width(Fill)
        ]
        .spacing(8)
        .align_y(iced::Center);
        if production {
            head = head.push(text("PRODUCTION").size(12).style(crate::kit::danger_text));
        }
        head = head.push(chip(
            crate::i18n::tr("Refresh").into(),
            false,
            Msg3::Refresh,
        ));
        let mut all = column![head, picks].spacing(10);
        if b.kind == Kind::Kubernetes && !b.context.is_empty() {
            all = all.push(
                text(crate::i18n::trf("Cluster: {}", &[&b.context]))
                    .size(12)
                    .style(crate::kit::muted),
            );
        }
        all = all.push(
            crate::kit::text_input(crate::i18n::tr("Filter"), &b.filter)
                .id(FILTER)
                .size(13)
                .padding([6, 10])
                .on_input(move |f| send(Msg3::Filter(f))),
        );
        if let Some((action, item)) = &b.ask {
            let what = match b.kind {
                Kind::Docker => item.name.clone(),
                Kind::Kubernetes => format!("{}/{}", item.space, item.name),
            };
            let place = if b.context.is_empty() || b.kind == Kind::Docker {
                target
            } else {
                format!("{target}, {}", b.context)
            };
            let question = column![
                text(crate::i18n::trf(
                    "{} `{}`? Where: {}",
                    &[crate::i18n::tr(label(*action)), &what, &place],
                ))
                .size(14),
                row![
                    chip(crate::i18n::tr("Cancel").into(), false, Msg3::Keep),
                    button(text(crate::i18n::tr(label(*action))).size(13))
                        .padding([4, 10])
                        .style(crate::kit::danger)
                        .on_press(send(Msg3::Confirm)),
                ]
                .spacing(8),
            ]
            .spacing(8);
            all = all.push(
                container(question)
                    .padding(10)
                    .width(Fill)
                    .style(crate::kit::card),
            );
        }
        match &b.said {
            Some(Ok(done)) => {
                all = all.push(text(done.clone()).size(12).style(crate::kit::success_text));
            }
            Some(Err(why)) => {
                all = all.push(text(why.clone()).size(12).style(crate::kit::danger_text));
            }
            None => {}
        }
        let room = (self.window.height - 280.0).max(80.0);
        let body: Element<'_, Msg> = match &b.rows {
            None => text(crate::i18n::tr("Looking..."))
                .size(13)
                .style(crate::kit::muted)
                .into(),
            Some(Err(why)) => {
                let mut said = column![text(why.clone()).size(13).style(crate::kit::danger_text)]
                    .spacing(8);
                if term_config::diagnose::diagnose(why).is_some() {
                    said = said.push(chip(
                        crate::i18n::tr("Why?").into(),
                        false,
                        Msg3::Explain(why.clone()),
                    ));
                }
                said.into()
            }
            Some(Ok(rows)) => {
                let needle = b.filter.to_lowercase();
                let mut list = Column::new()
                    .spacing(2)
                    .padding(iced::Padding::ZERO.right(10));
                let mut found = 0;
                for item in rows.iter().filter(|i| {
                    needle.is_empty()
                        || [&i.name, &i.space, &i.detail, &i.state]
                            .iter()
                            .any(|f| f.to_lowercase().contains(&needle))
                }) {
                    found += 1;
                    if found <= SHOWN {
                        list = list.push(self.browser_row(b.kind, item));
                    }
                }
                if found == 0 {
                    list = list.push(
                        text(crate::i18n::tr(if rows.is_empty() {
                            "Nothing here"
                        } else {
                            "Nothing matches"
                        }))
                        .size(13)
                        .style(crate::kit::muted),
                    );
                } else if found > SHOWN {
                    list = list.push(
                        text(crate::i18n::tr(
                            "More are not shown: type to narrow the list.",
                        ))
                        .size(12)
                        .style(crate::kit::muted),
                    );
                }
                container(crate::tokens::vscroll(list).height(Length::Shrink))
                    .max_height(room)
                    .into()
            }
        };
        all = all.push(body);
        all = all.push(
            row![
                container(text("")).width(Fill),
                chip(crate::i18n::tr("Close").into(), false, Msg3::Close),
            ]
            .spacing(8),
        );
        let panel = container(all)
            .padding(16)
            .max_width(760)
            .max_height((self.window.height - 40.0).max(160.0))
            .style(crate::tokens::raised);
        container(iced::widget::opaque(panel))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .padding(12)
            .style(|theme| container::Style {
                background: Some(Background::Color(crate::tokens::backdrop(theme))),
                ..container::Style::default()
            })
            .into()
    }

    fn browser_row<'a>(&self, kind: Kind, item: &'a Item) -> Element<'a, Msg> {
        let running = item.running();
        let name = match kind {
            Kind::Docker => item.name.clone(),
            Kind::Kubernetes => format!("{}/{}", item.space, item.name),
        };
        let note = match kind {
            Kind::Docker => format!("{} · {}", item.detail, item.note),
            Kind::Kubernetes => format!(
                "{} · {}",
                item.detail,
                crate::i18n::trf("restarts: {}", &[&item.note])
            ),
        };
        let words = column![
            text(name).size(13).wrapping(text::Wrapping::None),
            text(note)
                .size(11)
                .style(crate::kit::muted)
                .wrapping(text::Wrapping::None),
        ];
        // The state in words, the colour only helps.
        let state = text(item.state.clone())
            .size(12)
            .width(88)
            .style(if running {
                crate::kit::success_text
            } else {
                crate::kit::warning_text
            });
        let actions: &[Action] = match (kind, running) {
            (Kind::Docker, true) => &[Action::Shell, Action::Logs, Action::Restart, Action::Stop],
            (Kind::Docker, false) => &[Action::Logs, Action::Start],
            (Kind::Kubernetes, _) => &[
                Action::Shell,
                Action::Logs,
                Action::Describe,
                Action::Delete,
            ],
        };
        let mut buttons = Row::new().spacing(4);
        for action in actions {
            buttons = buttons.push(
                button(text(crate::i18n::tr(label(*action))).size(12))
                    .padding([3, 8])
                    .style(crate::kit::secondary)
                    .on_press(Msg::Browser(Msg3::Act(*action, item.clone()))),
            );
        }
        let top = row![state, container(words).width(Fill).clip(true)]
            .spacing(8)
            .align_y(iced::Center);
        // A narrow window has no room for both on one line.
        if self.window.width < 720.0 {
            column![top, buttons.wrap()]
                .spacing(4)
                .padding([4, 0])
                .into()
        } else {
            row![top.width(Fill), buttons]
                .spacing(8)
                .padding([4, 0])
                .align_y(iced::Center)
                .into()
        }
    }
}

fn label(action: Action) -> &'static str {
    match action {
        Action::Shell => "Shell",
        Action::Logs => "Logs",
        Action::Describe => "Describe",
        Action::Start => "Start",
        Action::Stop => "Stop",
        Action::Restart => "Restart",
        Action::Delete => "Delete",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_says_how_its_command_ended() {
        assert_eq!(server_said("a\nb\ntessarum-ended:0\n"), Ok("a\nb\n".into()));
        assert_eq!(
            server_said("docker: not found\ntessarum-ended:127\n"),
            Err("docker: not found".into())
        );
        assert!(server_said("cut off").is_err());
    }
}
