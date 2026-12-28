//! The window of containers and pods: those of this computer or of the server in front, what
//! each is doing, and what can be done with it. Stopping, restarting and deleting name their
//! target and wait for a second press.

use crate::press::button;
use iced::widget::{Column, Row, column, container, row, text};
use iced::{Background, Element, Fill, Length, Task};
use term_config::browse::{self, Action, Item, Kind, View};

use super::*;

/// The filter of the window.
pub(super) const FILTER: &str = "containers-filter";

/// How long a program here may take.
const WAIT: Duration = Duration::from_secs(30);
/// Most rows drawn; the filter finds the rest.
const SHOWN: usize = 200;
/// Most lines of a log or a description.
const READ: usize = 600;

/// Where the programs run.
#[derive(Clone)]
pub(super) enum Place {
    Here,
    /// The server of an SSH pane, and the profile it was opened from.
    Server(PaneId, String),
}

/// The item looked at, what of it, and the text once read.
type Opened = (Item, View, Option<Result<String, String>>);

/// One open window.
pub(super) struct Browser {
    /// The server of the pane that was in front, to switch to.
    server: Option<(PaneId, String)>,
    pub place: Place,
    pub kind: Kind,
    /// `None` while the listing is being read.
    pub rows: Option<Result<Vec<Item>, String>>,
    /// The cluster `kubectl` talks to, or the Docker context.
    pub context: String,
    /// The clusters that can be chosen, and the one chosen here instead of the current.
    pub contexts: Vec<String>,
    pub chosen: Option<String>,
    /// Only the pods of this namespace.
    pub space: Option<String>,
    /// The item looked at, what of it, and the text read.
    pub open: Option<Opened>,
    /// The containers and the ports of the pod looked at, and the container chosen.
    inside: (Vec<String>, Vec<u16>),
    container: Option<String>,
    pub filter: String,
    /// The action waiting for its second press.
    pub ask: Option<(Action, Item)>,
    /// How the last action ended.
    pub said: Option<Result<String, String>>,
    /// Answers to older questions are dropped.
    turn: u64,
    /// The list asked for and not here yet.
    asked: Option<u64>,
}

/// What one reading of the list brought.
#[derive(Debug, Clone)]
pub(super) struct Listing {
    rows: Vec<Item>,
    context: String,
    contexts: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) enum Msg3 {
    Close,
    Kind(Kind),
    /// Pods, deployments or services of the same cluster.
    Resource(Kind),
    Place(bool),
    /// From "not installed here" to the form of a new server.
    AddServer,
    Refresh,
    /// Time to read the list again by itself.
    Tick,
    Filter(String),
    Listed(u64, Result<Listing, String>),
    Context(String),
    Space(Option<String>),
    Open(Item, View),
    Shut,
    /// What the pod looked at has in it, by its namespace and name.
    Inside(String, String, (Vec<String>, Vec<u16>)),
    Container(String),
    Read(u64, Result<String, String>),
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
        .ok_or_else(|| crate::i18n::trf("“{}” is not installed here", &[name]))?;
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
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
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
    pub(super) fn open_browser(&mut self, kind: Kind) -> Task<Msg> {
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
            kind,
            rows: None,
            context: String::new(),
            contexts: Vec::new(),
            chosen: None,
            space: None,
            open: None,
            inside: Default::default(),
            container: None,
            filter: String::new(),
            ask: None,
            said: None,
            turn: 0,
            asked: None,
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
            contexts: Vec::new(),
            chosen: None,
            space: None,
            open: None,
            inside: Default::default(),
            container: None,
            filter: String::new(),
            ask: ask.flatten(),
            said: None,
            turn: 0,
            asked: None,
        });
    }

    /// The first row looked at, for the pictures.
    #[cfg(test)]
    pub(crate) fn fake_detail(&mut self, view: View, said: &str) {
        if let Some(b) = self.browser.as_mut()
            && let Some(Ok(rows)) = &b.rows
            && let Some(first) = rows.first()
        {
            b.open = Some((first.clone(), view, Some(Ok(said.to_string()))));
        }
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

    /// Whether the list is on screen with nothing that a new reading would disturb.
    pub(super) fn browser_watching(&self) -> bool {
        self.browser
            .as_ref()
            .is_some_and(|b| matches!(b.rows, Some(Ok(_))) && b.open.is_none() && b.ask.is_none())
    }

    /// Escape: back from a question, then from the item looked at, then out of the window.
    pub(super) fn browser_back(&mut self) -> bool {
        let inside = self
            .browser
            .as_mut()
            .is_some_and(|b| b.ask.take().is_some() || b.open.take().is_some());
        inside || self.browser.take().is_some()
    }

    /// Reads the list again.
    fn browser_list(&mut self) -> Task<Msg> {
        if let Some(b) = self.browser.as_mut() {
            b.rows = None;
            b.ask = None;
        }
        self.browser_fetch()
    }

    /// Asks for the list; what is on screen stays until it comes.
    fn browser_fetch(&mut self) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        b.turn += 1;
        b.asked = Some(b.turn);
        let (turn, kind, place) = (b.turn, b.kind, b.place.clone());
        let chosen = b.chosen.clone();
        let runner = self.runner(&place);
        Task::perform(
            blocking(move || {
                let runner = runner?;
                let ask = |args: &[&str]| {
                    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
                    runner.run(kind, &args).unwrap_or_default()
                };
                let list = browse::in_context(kind, chosen.as_deref(), browse::list_args(kind));
                let rows = browse::parse(kind, &runner.run(kind, &list)?);
                let (context, contexts) = if kind.cluster() {
                    (
                        chosen.unwrap_or_else(|| ask(&["config", "current-context"])),
                        browse::contexts(&ask(&["config", "get-contexts", "-o", "name"])),
                    )
                } else {
                    (ask(&["context", "show"]), Vec::new())
                };
                Ok(Listing {
                    rows,
                    // A warning of the program may come first.
                    context: context
                        .lines()
                        .rfind(|l| !l.trim().is_empty())
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                    contexts,
                })
            }),
            move |r| Msg::Browser(Msg3::Listed(turn, r)),
        )
    }

    /// Reads one view of an item; nothing is changed by it.
    fn browser_read(&mut self, item: Item, view: View) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        b.turn += 1;
        b.ask = None;
        b.open = Some((item.clone(), view, None));
        let Some(args) = browse::view_args(b.kind, view, &item) else {
            return Task::none();
        };
        let (turn, kind, place) = (b.turn, b.kind, b.place.clone());
        let args = if matches!(view, View::Logs | View::Previous) {
            browse::in_container(args, b.container.as_deref())
        } else {
            args
        };
        let args = browse::in_context(kind, b.chosen.as_deref(), args);
        let runner = self.runner(&place);
        Task::perform(
            blocking(move || {
                let said = runner?.run(kind, &args)?;
                // A description holds the variables of the container: secrets are blanked.
                let lines: Vec<&str> = said.lines().take(READ).collect();
                Ok(crate::redact::redact(&lines.join("\n")))
            }),
            move |r| Msg::Browser(Msg3::Read(turn, r)),
        )
    }

    /// Asks which containers and ports a pod has; nothing for anything else.
    fn browser_inside(&mut self, item: &Item) -> Task<Msg> {
        let Some(b) = self.browser.as_ref() else {
            return Task::none();
        };
        let Some(args) = browse::inside_args(item).filter(|_| b.kind == Kind::Kubernetes) else {
            return Task::none();
        };
        let (kind, place) = (b.kind, b.place.clone());
        let args = browse::in_context(kind, b.chosen.as_deref(), args);
        let runner = self.runner(&place);
        let (space, name) = (item.space.clone(), item.name.clone());
        Task::perform(blocking(move || runner?.run(kind, &args)), move |said| {
            let inside = browse::inside(&said.unwrap_or_default());
            Msg::Browser(Msg3::Inside(space, name, inside))
        })
    }

    pub(super) fn on_browser(&mut self, m: Msg3) -> Task<Msg> {
        let Some(b) = self.browser.as_mut() else {
            return Task::none();
        };
        match m {
            Msg3::AddServer => {
                self.browser = None;
                return Task::done(Msg::SidebarNew);
            }
            Msg3::Close => self.browser = None,
            Msg3::Kind(kind) => {
                b.kind = kind;
                b.said = None;
                (b.open, b.space, b.chosen) = (None, None, None);
                b.context.clear();
                b.contexts.clear();
                return self.browser_list();
            }
            Msg3::Resource(kind) => {
                b.kind = kind;
                (b.open, b.said) = (None, None);
                return self.browser_list();
            }
            Msg3::Place(server) => {
                b.place = match (&b.server, server) {
                    (Some((pane, name)), true) => Place::Server(*pane, name.clone()),
                    _ => Place::Here,
                };
                b.said = None;
                (b.open, b.space, b.chosen) = (None, None, None);
                b.context.clear();
                b.contexts.clear();
                return self.browser_list();
            }
            Msg3::Context(name) => {
                (b.open, b.space, b.said) = (None, None, None);
                b.chosen = Some(name);
                return self.browser_list();
            }
            Msg3::Space(space) => b.space = space,
            Msg3::Open(item, view) => {
                let new = b
                    .open
                    .as_ref()
                    .is_none_or(|(o, ..)| (&o.space, &o.name) != (&item.space, &item.name));
                if !new {
                    return self.browser_read(item, view);
                }
                (b.inside, b.container) = (Default::default(), None);
                let inside = self.browser_inside(&item);
                return Task::batch([self.browser_read(item, view), inside]);
            }
            Msg3::Inside(space, name, inside) => {
                if b.open
                    .as_ref()
                    .is_some_and(|(o, ..)| o.space == space && o.name == name)
                {
                    b.inside = inside;
                }
            }
            Msg3::Container(name) => {
                b.container = Some(name);
                if let Some((item, view, _)) = b.open.clone() {
                    return self.browser_read(item, view);
                }
            }
            Msg3::Shut => b.open = None,
            Msg3::Read(turn, result) => {
                if turn == b.turn
                    && let Some(open) = b.open.as_mut()
                {
                    open.2 = Some(result);
                }
            }
            Msg3::Refresh => {
                if let Some((item, view, _)) = b.open.clone() {
                    return self.browser_read(item, view);
                }
                return self.browser_list();
            }
            Msg3::Tick => {
                // A slow cluster is not asked again before it has answered.
                if self.browser_watching()
                    && self
                        .browser
                        .as_ref()
                        .is_some_and(|b| b.asked != Some(b.turn))
                {
                    return self.browser_fetch();
                }
            }
            Msg3::Filter(f) => b.filter = f,
            Msg3::Listed(turn, result) => {
                if turn == b.turn {
                    b.asked = None;
                    // The item looked at may have been stopped or started meanwhile.
                    if let (Some((open, ..)), Ok(l)) = (&mut b.open, &result)
                        && let Some(now) = l
                            .rows
                            .iter()
                            .find(|i| i.space == open.space && i.name == open.name)
                    {
                        *open = now.clone();
                    }
                    b.rows = Some(result.map(|l| {
                        b.context = l.context;
                        b.contexts = l.contexts;
                        l.rows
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
        let args = browse::in_context(b.kind, b.chosen.as_deref(), args);
        // The list is not to be pressed again while this runs.
        b.rows = None;
        b.said = None;
        b.open = None;
        // A list on its way is of before, and must not bring the buttons back.
        b.turn += 1;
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
        // The container chosen is of the pod looked at, not of another row.
        let looked = b
            .open
            .as_ref()
            .is_some_and(|(o, ..)| (&o.space, &o.name) == (&item.space, &item.name));
        let args = if matches!(action, Action::Shell | Action::Logs) && looked {
            browse::in_container(args, b.container.as_deref())
        } else {
            args
        };
        let args = browse::in_context(b.kind, b.chosen.as_deref(), args);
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
                // The server listens only to itself: the port is brought on from there.
                if let Action::Forward(port) = action {
                    let port = browse::local_port(port);
                    profile.forwards = vec![format!("{port}:localhost:{port}")];
                }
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
                b.kind.cluster(),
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
        let mut all = column![head].spacing(10);
        // One item is looked at: what picks another place waits behind "Back".
        if b.open.is_none() {
            all = all.push(picks);
        }
        if b.kind.cluster() && b.open.is_none() {
            let mut line = Row::new().spacing(4);
            for (kind, name) in [
                (Kind::Kubernetes, "Pods"),
                (Kind::Deployments, "Deployments"),
                (Kind::Services, "Services"),
            ] {
                line = line.push(chip(
                    crate::i18n::tr(name).into(),
                    b.kind == kind,
                    Msg3::Resource(kind),
                ));
            }
            all = all.push(line.wrap());
        }
        if b.server.is_none() && b.open.is_none() {
            all = all.push(
                text(crate::i18n::tr(
                    "These are of this computer. For a server's, open a tab to it and come here from there.",
                ))
                .size(12)
                .style(crate::kit::muted),
            );
        }
        if !b.context.is_empty() {
            let label = if b.kind.cluster() {
                "Cluster: {}"
            } else {
                "Docker context: {}"
            };
            all = all.push(
                text(crate::i18n::trf(label, &[&b.context]))
                    .size(12)
                    .style(crate::kit::muted),
            );
        }
        if b.contexts.len() > 1 && b.open.is_none() {
            let mut line = Row::new().spacing(4);
            for name in &b.contexts {
                line = line.push(chip(
                    name.clone(),
                    *name == b.context,
                    Msg3::Context(name.clone()),
                ));
            }
            all = all.push(line.wrap());
        }
        if let Some(Ok(rows)) = &b.rows
            && b.open.is_none()
        {
            let spaces: std::collections::BTreeSet<&str> = rows
                .iter()
                .filter(|i| !i.space.is_empty())
                .map(|i| i.space.as_str())
                .collect();
            if spaces.len() > 1 {
                let mut line = Row::new().spacing(4).push(chip(
                    crate::i18n::tr("All namespaces").into(),
                    b.space.is_none(),
                    Msg3::Space(None),
                ));
                for space in spaces {
                    line = line.push(chip(
                        space.to_string(),
                        b.space.as_deref() == Some(space),
                        Msg3::Space(Some(space.to_string())),
                    ));
                }
                all = all.push(line.wrap());
            }
        }
        if b.open.is_none() {
            all = all.push(
                crate::kit::text_input(crate::i18n::tr("Filter"), &b.filter)
                    .id(FILTER)
                    .size(13)
                    .padding([6, 10])
                    .on_input(move |f| send(Msg3::Filter(f))),
            );
        }
        if let Some((action, item)) = &b.ask {
            let mut what = full_name(b.kind, item);
            if let Some(now) = item.replicas() {
                match action {
                    Action::ScaleUp => what = format!("{what} ({now} → {})", now + 1),
                    Action::ScaleDown => {
                        what = format!("{what} ({now} → {})", now.saturating_sub(1));
                    }
                    _ => {}
                }
            }
            let place = if b.context.is_empty() {
                target
            } else {
                format!("{target}, {}", b.context)
            };
            let question = column![
                text(crate::i18n::trf(
                    "{} “{}”? Where: {}",
                    &[crate::i18n::tr(label(*action)), &what, &place],
                ))
                .size(14),
                row![
                    container(text("")).width(Fill),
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
        let room = f32::INFINITY;
        let body: Element<'_, Msg> = match &b.rows {
            None => text(crate::i18n::tr("Looking..."))
                .size(13)
                .style(crate::kit::muted)
                .into(),
            Some(Err(why)) => {
                let mut said =
                    column![text(why.clone()).size(13).style(crate::kit::danger_text)].spacing(8);
                if term_config::diagnose::diagnose(why).is_some() {
                    said = said.push(chip(
                        crate::i18n::tr("Why?").into(),
                        false,
                        Msg3::Explain(why.clone()),
                    ));
                }
                // A server reached by a command typed in a local tab looks like that server,
                // but this window still sees the computer the tab runs on.
                let missing =
                    crate::i18n::trf("“{}” is not installed here", &[browse::program(b.kind)]);
                if matches!(b.place, Place::Here) && *why == missing {
                    said = said
                        .push(
                            text(crate::i18n::tr(
                                "In a tab where you typed ssh or multipass shell, this still looks at this computer. Add that server to the list and come here from its own tab.",
                            ))
                            .size(12)
                            .style(crate::kit::muted),
                        )
                        .push(chip(
                            crate::i18n::tr("Add a server").into(),
                            false,
                            Msg3::AddServer,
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
                    if b.space.as_ref().is_some_and(|s| *s != item.space) {
                        continue;
                    }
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
        let body = match &b.open {
            Some((item, view, read)) => self.browser_detail(b, item, *view, read.as_ref(), room),
            None => body,
        };
        // The window keeps its size while lists come and go: its buttons stay under the pointer.
        all = all.push(container(body).height(Fill));
        all = all.push(
            row![
                container(text("")).width(Fill),
                chip(crate::i18n::tr("Close").into(), false, Msg3::Close),
            ]
            .spacing(8),
        );
        let panel = container(all)
            .padding(16)
            .max_width(960)
            .height(Length::Fixed(
                (self.window.height - 40.0).clamp(160.0, 600.0),
            ))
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
        let name = full_name(kind, item);
        let mut note = match kind {
            Kind::Docker => format!("{} · {}", item.detail, item.note),
            Kind::Kubernetes => format!(
                "{} · {}",
                item.detail,
                crate::i18n::trf("restarts: {}", &[&item.note])
            ),
            Kind::Deployments => item.detail.clone(),
            Kind::Services => format!("{} · {}", item.detail, item.note),
        };
        if !item.extra.is_empty() {
            note = format!("{note} · {}", item.extra);
        }
        let title = button(text(name).size(13).wrapping(text::Wrapping::None))
            .padding(0)
            .style(button::text)
            .on_press(Msg::Browser(Msg3::Open(item.clone(), View::Overview)));
        let words = column![
            title,
            text(note)
                .size(11)
                .style(crate::kit::muted)
                .wrapping(text::Wrapping::None),
        ];
        // The state in words, the colour only helps.
        let state = container(state_mark(kind, item)).width(104);
        let actions: &[Action] = match (kind, running) {
            (Kind::Docker, true) => &[Action::Shell, Action::Logs, Action::Restart, Action::Stop],
            (Kind::Docker, false) => &[Action::Logs, Action::Start],
            (Kind::Kubernetes, _) => &[
                Action::Shell,
                Action::Logs,
                Action::Describe,
                Action::Delete,
            ],
            (Kind::Deployments, _) if item.replicas() == Some(0) => {
                &[Action::Describe, Action::ScaleUp]
            }
            (Kind::Deployments, _) => &[
                Action::Logs,
                Action::Describe,
                Action::ScaleDown,
                Action::ScaleUp,
                Action::Restart,
            ],
            (Kind::Services, _) => &[Action::Describe],
        };
        let mut buttons = Row::new().spacing(4);
        for action in actions {
            buttons = buttons.push(
                button(text(crate::i18n::tr(label(*action))).size(12))
                    .padding([4, 8])
                    .style(crate::kit::ghost)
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

    /// One item, looked at: what the list knows, its log, its events, its description.
    fn browser_detail<'a>(
        &self,
        b: &'a Browser,
        item: &'a Item,
        view: View,
        read: Option<&'a Result<String, String>>,
        room: f32,
    ) -> Element<'a, Msg> {
        let tr = crate::i18n::tr;
        let send = Msg::Browser;
        let kind = b.kind;
        let mut tabs = Row::new().spacing(4);
        let views: &[(View, &str)] = match kind {
            Kind::Docker => &[
                (View::Overview, "Overview"),
                (View::Logs, "Logs"),
                (View::Source, "Inspect"),
            ],
            Kind::Services => &[
                (View::Overview, "Overview"),
                (View::Events, "Events"),
                (View::Source, "YAML"),
            ],
            Kind::Deployments => &[
                (View::Overview, "Overview"),
                (View::Logs, "Logs"),
                (View::Events, "Events"),
                (View::Source, "YAML"),
            ],
            Kind::Kubernetes => &[
                (View::Overview, "Overview"),
                (View::Logs, "Logs"),
                (View::Previous, "Previous run"),
                (View::Events, "Events"),
                (View::Source, "YAML"),
            ],
        };
        for (v, name) in views {
            tabs = tabs.push(crate::kit::tab(
                tr(name).to_string(),
                *v == view,
                send(Msg3::Open(item.clone(), *v)),
            ));
        }
        let body: Element<'a, Msg> = if view == View::Overview {
            let [detail, note, extra] = match kind {
                Kind::Docker => ["Image", "Status", "Ports"],
                Kind::Kubernetes => ["Ready", "Restarts", "Age"],
                Kind::Deployments => ["Ready", "Available", "Age"],
                Kind::Services => ["Address", "Ports", "Age"],
            };
            let state = if kind == Kind::Services {
                "Type"
            } else {
                "State"
            };
            let facts = [
                ("Name", item.name.clone()),
                ("Namespace", item.space.clone()),
                (state, state_word(&item.state)),
                (
                    "Health",
                    item.health().map(tr).unwrap_or_default().to_string(),
                ),
                (detail, item.detail.clone()),
                (note, item.note.clone()),
                (extra, item.extra.clone()),
            ];
            let mut list = Column::new().spacing(4);
            // Only what is known has a line.
            for (name, value) in facts.into_iter().filter(|f| !f.1.is_empty()) {
                list = list.push(
                    row![
                        text(tr(name)).size(12).width(100).style(crate::kit::muted),
                        text(value).size(13).width(Fill),
                    ]
                    .spacing(8),
                );
            }
            list.into()
        } else {
            let (said, style): (String, fn(&iced::Theme) -> iced::widget::text::Style) = match read
            {
                None => (tr("Looking...").to_string(), crate::kit::muted),
                Some(Ok(t)) if t.trim().is_empty() => {
                    (tr("Nothing here").to_string(), crate::kit::muted)
                }
                Some(Ok(t)) => (t.clone(), text::default),
                Some(Err(why)) => (why.clone(), crate::kit::danger_text),
            };
            let told = matches!(view, View::Logs | View::Previous | View::Events)
                && matches!(read, Some(Ok(t)) if !t.trim().is_empty());
            let words: Element<'a, Msg> = if told {
                crate::log_lines::view(&said, crate::kit::tk(&self.theme()), self.font)
            } else {
                text(said).size(12).font(self.font).style(style).into()
            };
            let mut words = crate::tokens::vscroll(container(words).width(Fill));
            // The newest lines of a log are its last.
            if matches!(view, View::Logs | View::Previous) {
                words = words.anchor_bottom();
            }
            container(words.height(Length::Shrink))
                .max_height(room)
                .padding(8)
                .width(Fill)
                .style(crate::kit::card)
                .into()
        };
        let small = |label: String, on: bool, m: Msg3| {
            button(text(label).size(12))
                .padding([3, 8])
                .style(if on {
                    crate::kit::primary
                } else {
                    crate::kit::secondary
                })
                .on_press(send(m))
        };
        let mut all = Column::new().spacing(8);
        // With several containers, the log and the shell are of the one chosen.
        if b.inside.0.len() > 1 {
            let chosen = b.container.as_ref().or(b.inside.0.first());
            let mut line = Row::new()
                .spacing(4)
                .align_y(iced::Center)
                .push(text(tr("Container")).size(12).style(crate::kit::muted));
            for name in &b.inside.0 {
                line = line.push(small(
                    name.clone(),
                    chosen == Some(name),
                    Msg3::Container(name.clone()),
                ));
            }
            all = all.push(line.wrap());
        }
        let ports = match kind {
            Kind::Services => browse::service_ports(&item.note),
            _ => b.inside.1.clone(),
        };
        let mut does = Row::new().spacing(6);
        let shell: &[Action] = match kind {
            Kind::Kubernetes => &[Action::Shell, Action::Logs],
            Kind::Docker if item.running() => &[Action::Shell, Action::Logs],
            _ => &[],
        };
        for action in shell {
            let name = if *action == Action::Logs {
                "Follow the log"
            } else {
                "Shell"
            };
            does = does.push(small(
                tr(name).to_string(),
                false,
                Msg3::Act(*action, item.clone()),
            ));
        }
        for port in ports.into_iter().take(6) {
            let label = crate::i18n::trf(
                "Forward port {}",
                &[&format!("{port} → {}", browse::local_port(port))],
            );
            does = does.push(small(
                label,
                false,
                Msg3::Act(Action::Forward(port), item.clone()),
            ));
        }
        // What can be done to it in the list can be done here too.
        let more: &[Action] = match kind {
            Kind::Docker if item.running() => &[Action::Restart, Action::Stop],
            Kind::Docker => &[Action::Start],
            Kind::Deployments => &[Action::Restart],
            _ => &[],
        };
        for action in more {
            does = does.push(small(
                tr(label(*action)).to_string(),
                false,
                Msg3::Act(*action, item.clone()),
            ));
        }
        let name = row![
            button(
                row![icon(Icon::ChevronLeft, 12.0), text(tr("Back")).size(13)]
                    .spacing(4)
                    .align_y(iced::Center)
            )
            .padding([4, 8])
            .style(crate::kit::ghost)
            .on_press(send(Msg3::Shut)),
            crate::kit::fitted(full_name(kind, item), 16.0, text::default),
            state_mark(kind, item),
        ]
        .spacing(10)
        .align_y(iced::Center);
        let tabs = column![tabs.wrap(), crate::kit::hline()];
        column![name, does.wrap(), tabs, all.push(body)]
            .spacing(10)
            .into()
    }
}

/// The state of an item: a light and the word, for the colour alone does not tell everyone.
fn state_mark<'a>(kind: Kind, item: &Item) -> Element<'a, Msg> {
    let word = state_word(&item.state);
    // A kind of service is neither good nor bad.
    if kind == Kind::Services {
        return text(word).size(12).style(crate::kit::muted).into();
    }
    let (light, style): (Element<'a, Msg>, fn(&Theme) -> iced::widget::text::Style) =
        if item.running() {
            (crate::kit::dot(|t| t.success), crate::kit::success_text)
        } else {
            (crate::kit::dot(|t| t.warning), crate::kit::warning_text)
        };
    row![light, text(word).size(12).style(style)]
        .spacing(6)
        .align_y(iced::Center)
        .into()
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
        Action::ScaleUp => "+1 replica",
        Action::ScaleDown => "−1 replica",
        Action::Forward(_) => "Port",
    }
}

/// A container by its name; what is in a cluster, with its namespace.
fn full_name(kind: Kind, item: &Item) -> String {
    if kind.cluster() {
        format!("{}/{}", item.space, item.name)
    } else {
        item.name.clone()
    }
}

/// The state of a container in the person's language. What a cluster says of a pod
/// (`Pending`, `CrashLoopBackOff`) is what one searches for, and stays as it is.
fn state_word(state: &str) -> String {
    let known = [
        "running",
        "exited",
        "paused",
        "restarting",
        "created",
        "dead",
        "stopped",
        "degraded",
    ];
    known
        .into_iter()
        .find(|k| *k == state)
        .map_or_else(|| state.to_string(), |k| crate::i18n::tr(k).to_string())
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

    #[test]
    fn a_slow_list_is_waited_for_and_an_older_one_does_not_undo_an_action() {
        let (mut app, _) = App::boot();
        app.paths = None;
        let item = Item {
            space: String::new(),
            name: "web".into(),
            detail: String::new(),
            state: "running".into(),
            note: String::new(),
            extra: String::new(),
        };
        let listing = || Listing {
            rows: vec![],
            context: String::new(),
            contexts: vec![],
        };
        app.fake_browser(vec![item.clone()], false);
        let turn = |app: &App| app.browser.as_ref().map_or(0, |b| b.turn);
        let _ = app.on_browser(Msg3::Tick);
        let asked = turn(&app);
        let _ = app.on_browser(Msg3::Tick);
        assert_eq!(turn(&app), asked, "asked again before the answer");
        let _ = app.browser_do(Action::Stop, item);
        let _ = app.on_browser(Msg3::Listed(asked, Ok(listing())));
        assert!(app.browser.as_ref().is_some_and(|b| b.rows.is_none()));
        let _ = app.on_browser(Msg3::Done(turn(&app), Ok("Stop: web".into())));
        assert!(app.browser.as_ref().is_some_and(|b| b.said.is_some()));
        let _ = app.on_browser(Msg3::Listed(turn(&app), Ok(listing())));
        let _ = app.on_browser(Msg3::Tick);
        assert!(app.browser.as_ref().is_some_and(|b| b.asked.is_some()));
    }
}
