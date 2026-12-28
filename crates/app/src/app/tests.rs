#[test]
fn tabs_narrow_to_leave_room_for_the_buttons() {
    assert_eq!(tab_width_for(1400.0, 3), TAB_WIDTH);
    let w = tab_width_for(600.0, 5);
    assert!((TAB_MIN_WIDTH..TAB_WIDTH).contains(&w));
    assert!(w * 5.0 + STRIP_EXTRAS <= 600.0 + 0.01);
    assert_eq!(tab_width_for(300.0, 40), TAB_MIN_WIDTH);
    assert_eq!(tab_width_for(f32::NAN, 3), TAB_WIDTH);
}

use super::*;

/// A local profile in tmux mode shows tmux's pane as a tab, and what is typed reaches it.
/// The tmux server lives in a folder of its own, so the person's tmux is left alone.
#[test]
fn the_ai_buttons_wait_until_the_mouse_is_let_go() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    let sel = Selection {
        anchor: (0, 0),
        head: (0, 5),
        mode: term_ui::selection::Mode::Simple,
    };
    let _ = app.on_term(id, TermMessage::Select(Some(sel)));
    assert!(!app.panes[&id].selection_done, "still dragging");
    let _ = app.on_term(id, TermMessage::SelectionDone);
    assert!(app.panes[&id].selection_done);
    let _ = app.on_term(id, TermMessage::Select(Some(sel)));
    assert!(!app.panes[&id].selection_done, "a new drag starts again");
}

#[test]
fn the_setup_card_shows_a_snippet_for_each_shell() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    let _ = app.command(id, Command::ShellSetup);
    let card = app.ai_answer.as_ref().expect("card");
    let Some(Ok(body)) = &card.body else {
        panic!("the card has no text");
    };
    assert!(
        body.contains("133;A") && body.contains("add-zsh-hook") && body.contains("fish_preexec")
    );
    // Jumping with nothing marked says what to do instead of doing nothing.
    let _ = app.command(id, Command::PrevPrompt);
    assert!(app.notice.is_some());
}

#[test]
fn the_right_arrow_takes_the_grey_suggestion() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    app.panes.get_mut(&id).expect("pane").suggestion = Some("tus".into());
    let _ = app.on_term(id, TermMessage::Input(b"\x1b[C".to_vec()));
    assert!(app.panes[&id].suggestion.is_none(), "taken");
    // Without a suggestion the key goes on to the program as it is.
    let _ = app.on_term(id, TermMessage::Input(b"\x1b[C".to_vec()));
}

#[test]
fn a_click_outside_closes_the_open_boxes() {
    let (mut app, _) = App::boot();
    app.profile_menu = true;
    app.tab_menu = Some(0);
    app.ai_answer = Some(crate::answer::Card {
        ticket: 0,
        pane: 1,
        title: None,
        fix: false,
        body: None,
        context: String::new(),
    });
    let _ = app.update(Msg::Dismiss);
    assert!(!app.profile_menu && app.tab_menu.is_none() && app.ai_answer.is_none());
}

#[test]
fn the_sidebar_closes_when_the_pointer_is_off_it_whatever_the_widgets_said() {
    let (mut app, _) = App::boot();
    let _ = app.update(Msg::SidebarHover(true));
    assert!(app.sidebar_hover);
    // Still on the sidebar: it stays.
    let _ = app.update(Msg::SidebarPointer(Point::new(100.0, 300.0)));
    assert!(app.sidebar_hover);
    // Over the terminal: it goes.
    let _ = app.update(Msg::SidebarPointer(Point::new(SIDEBAR_W + 50.0, 300.0)));
    assert!(!app.sidebar_hover);
    // The pointer leaving the window closes it too.
    let _ = app.update(Msg::SidebarHover(true));
    let _ = app.update(Msg::SidebarHover(false));
    assert!(!app.sidebar_hover);
    // A pinned sidebar is not closed by the pointer.
    let _ = app.update(Msg::SidebarToggle);
    assert!(app.sidebar_pinned);
    let _ = app.update(Msg::SidebarPointer(Point::new(900.0, 300.0)));
    assert!(app.sidebar_pinned);
}

#[test]
fn a_servers_system_is_one_short_clean_line() {
    let answer = "Linux 6.8.0 x86_64\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n";
    assert_eq!(
        server_system(answer).as_deref(),
        Some("Ubuntu 24.04 LTS, Linux 6.8.0 x86_64")
    );
    assert_eq!(server_system("FreeBSD 14").as_deref(), Some("FreeBSD 14"));
    assert_eq!(server_system(""), None);
    let long = "x".repeat(500);
    assert_eq!(server_system(&long).map(|s| s.len()), Some(120));
}

#[test]
fn a_pinned_sidebar_takes_room_from_the_panes() {
    let (mut app, _) = App::boot();
    let (width, left) = (app.area().w, app.origin().0);
    let _ = app.update(Msg::SidebarToggle);
    assert_eq!(app.area().w, width - SIDEBAR_W);
    assert_eq!(app.origin().0, left + SIDEBAR_W);
    let _ = app.update(Msg::SidebarToggle);
    assert_eq!(app.area().w, width);
}

#[test]
fn a_tmux_profile_opens_a_tmux_pane_as_a_tab() {
    if std::process::Command::new("tmux")
        .arg("-V")
        .output()
        .is_err()
    {
        return;
    }
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, _) = App::boot();
    let mut profile = app
        .settings
        .config
        .profiles
        .get(&app.settings.config.default_profile)
        .cloned()
        .expect("default profile");
    profile.kind = "local".into();
    profile.program = None;
    profile.tmux = Some("tessarum_test".into());
    profile.env.insert(
        "TMUX_TMPDIR".into(),
        dir.path().to_string_lossy().into_owned(),
    );
    profile.env.insert("TMUX".into(), String::new());
    app.settings.config.profiles.insert("tm".into(), profile);
    app.new_tab("tm", None);
    let pane = app.workspace.active_pane().expect("pane");
    assert_eq!(app.tmux.len(), 1);
    let start = std::time::Instant::now();
    let mut shown = String::new();
    let mut typed = false;
    while start.elapsed() < Duration::from_secs(15) && !shown.contains("TMUXOK2") {
        if !typed
            && app.panes[&pane]
                .session
                .write(b"echo TMUXOK$((1+1))\n")
                .is_ok()
        {
            typed = true;
        }
        std::thread::sleep(Duration::from_millis(100));
        shown = app.panes[&pane]
            .session
            .snapshot()
            .map(|s| s.text())
            .unwrap_or_default();
    }
    let _ = std::process::Command::new("tmux")
        .arg("kill-server")
        .env("TMUX_TMPDIR", dir.path())
        .env_remove("TMUX")
        .output();
    assert!(shown.contains("TMUXOK2"), "the pane showed: {shown:?}");
}

/// What an agent may do over MCP: list and read at once, type only after a yes.
#[test]
fn an_agent_can_list_and_read_but_typing_waits_for_the_person() {
    use term_mcp::{Call, Request};
    let (mut app, _) = App::boot();
    let pane = app.workspace.active_pane().expect("pane");
    let ask = |app: &mut App, call: Call| {
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        app.on_mcp(Request { call, reply: tx });
        rx.try_recv().ok()
    };
    let list = ask(&mut app, Call::List).expect("answered").expect("ok");
    assert!(list.starts_with(&format!("{pane}:")));
    assert!(ask(&mut app, Call::Read { id: pane }).is_some());
    assert_eq!(
        ask(&mut app, Call::Read { id: 9999 }),
        Some(Err("no such terminal".to_string()))
    );
    // Typing is not answered until the person decides.
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    app.on_mcp(Request {
        call: Call::Send {
            id: pane,
            text: "ls\n".into(),
        },
        reply: tx,
    });
    assert!(rx.try_recv().is_err());
    assert!(app.pending_mcp.is_some());
    let _ = app.update(Msg::McpAnswer(false));
    assert_eq!(
        rx.try_recv().expect("answered"),
        Err("the person declined".to_string())
    );
}

#[test]
fn an_agent_runs_a_command_only_at_an_empty_prompt_and_after_a_yes() {
    use term_mcp::{Call, Request};
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let ask = |app: &mut App, command: &str| {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.on_mcp(Request {
            call: Call::Run {
                id: pane,
                command: command.into(),
            },
            reply: tx,
        });
        rx
    };
    let mark = |m: &str| format!("\x1b]133;{m}\x07");
    // Something typed at the prompt: the agent's command would be appended to it.
    let typed = format!("{}$ {}rm -rf ", mark("A"), mark("B"));
    show(&mut app, pane, (60, 8), &typed);
    assert!(ask(&mut app, "ls").try_recv().expect("answered").is_err());
    assert!(app.pending_mcp.is_none());
    // An empty prompt after one command that ran.
    let ready = format!(
        "{}$ {}false\n{}password=hunter2\n{}{}$ {}",
        mark("A"),
        mark("B"),
        mark("C"),
        mark("D;1"),
        mark("A"),
        mark("B")
    );
    show(&mut app, pane, (60, 8), &ready);
    assert!(ask(&mut app, "a\nb").try_recv().expect("answered").is_err());
    let last = app.last_command(pane).expect("marked");
    assert!(
        last.contains("command: false") && last.contains("exit code: 1"),
        "{last}"
    );
    assert!(!last.contains("hunter2"), "{last}");
    let mut waiting = ask(&mut app, "uptime");
    assert!(waiting.try_recv().is_err());
    let _ = app.update(Msg::McpAnswer(true));
    assert!(
        waiting.try_recv().is_err(),
        "answered before the command ended"
    );
    assert!(app.agent_runs.contains_key(&pane));
    let _ = app.update(Msg::Session(
        pane,
        SessionEvent::CommandDone {
            code: Some(0),
            took: Duration::ZERO,
        },
    ));
    assert!(waiting.try_recv().expect("answered").is_ok());
}

#[test]
fn the_chat_runs_a_command_only_after_a_yes() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let mark = |m: &str| format!("\x1b]133;{m}\x07");
    let run = |app: &mut App| {
        let _ = app.update(Msg::Chat(crate::chat::Msg::Run("uptime".into())));
    };
    // The shell marks nothing yet: there is no telling when the command would end.
    run(&mut app);
    assert!(app.pending_mcp.is_none());
    assert!(app.notice.take().is_some());
    let ready = format!("{}$ {}", mark("A"), mark("B"));
    show(&mut app, pane, (60, 8), &ready);
    run(&mut app);
    assert!(app.pending_mcp.as_ref().is_some_and(|m| m.chat && m.run));
    assert!(app.agent_runs.is_empty(), "nothing runs before the yes");
    let _ = app.update(Msg::McpAnswer(false));
    assert!(app.agent_runs.is_empty());
    run(&mut app);
    let _ = app.update(Msg::McpAnswer(true));
    assert!(app.agent_runs.contains_key(&pane));
}

#[test]
fn the_agents_list_puts_the_one_that_waits_first_and_leads_to_it() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let first = app.workspace.active_pane().expect("pane");
    app.workspace.open_tab("shell");
    let second = app.workspace.active_pane().expect("pane");
    app.agent_working.insert(first);
    app.agent_stopped.insert(second, Stopped::Waiting);
    let items = app.agent_items();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].action, palette::Action::GoTo(second));
    app.workspace.activate(0);
    app.palette = Some(CommandPalette {
        keys: Default::default(),
        query: String::new(),
        selected: 0,
        items,
    });
    let _ = app.run_palette(None);
    assert_eq!(app.workspace.active_pane(), Some(second));
    // One server, or none, is nothing to compare.
    let _ = app.compare_servers();
    assert!(app.notice.is_some());
}

#[test]
fn composed_text_reaches_the_terminal_only_when_input_methods_are_on() {
    use iced::advanced::input_method::Event as Ime;
    let (mut app, _) = App::boot();
    app.paths = None;
    app.welcome = None;
    app.problems.clear();
    let pane = app.workspace.active_pane().expect("pane");
    show(&mut app, pane, (60, 8), "$ ");
    let typed = |app: &App| {
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            Size::new(900.0, 600.0),
            app.view(),
        );
        let _ = ui.simulate([iced::Event::InputMethod(Ime::Commit("漢字".into()))]);
        ui.into_messages()
            .filter(|m| {
                matches!(m, Msg::Term(id, TermMessage::Input(b))
                    if *id == pane && b == "漢字".as_bytes())
            })
            .count()
    };
    assert_eq!(typed(&app), 0);
    app.settings.config.terminal.input_method = true;
    assert_eq!(typed(&app), 1);
}

/// Drives the real widgets with mouse events, as a user dragging would.
#[test]
fn dragging_a_tab_through_the_widgets_reorders_it() {
    use iced::{Event, mouse};
    let (mut app, _) = App::boot();
    for _ in 0..2 {
        app.workspace.open_tab("shell");
    }
    let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    let size = Size::new(1000.0, 600.0);
    let step = |app: &mut App, at: Point, events: Vec<Event>| -> Vec<String> {
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        ui.point_at(at);
        let mut all = vec![Event::Mouse(mouse::Event::CursorMoved { position: at })];
        all.extend(events);
        let _ = ui.simulate(all);
        let msgs: Vec<Msg> = ui.into_messages().collect();
        let names = msgs
            .iter()
            .map(|m| format!("{m:?}").chars().take(30).collect())
            .collect();
        for m in msgs {
            let _ = app.update(m);
        }
        names
    };
    let on_first = Point::new(strip_lead() + 100.0, 19.0);
    let pressed = step(
        &mut app,
        on_first,
        vec![Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))],
    );
    assert!(
        pressed.iter().any(|m| m.starts_with("TabPress")),
        "{pressed:?}"
    );
    assert_eq!(app.tab_drag, Some(0));
    let over_third = Point::new(strip_lead() + TAB_WIDTH * 2.5, 19.0);
    let moved = step(&mut app, over_third, vec![]);
    assert!(
        moved.iter().any(|m| m.starts_with("PointerMoved")),
        "moves reach the app: {moved:?}"
    );
    let after: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    assert_eq!(after, vec![ids[1], ids[2], ids[0]]);
}

/// A connection that only ever says one thing, for pictures.
struct Script(std::sync::Mutex<std::collections::VecDeque<u8>>);

impl term_api::Transport for Script {
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let mut q = self.0.lock().map_err(|_| std::io::Error::other("lock"))?;
            if !q.is_empty() {
                let n = buf.len().min(q.len());
                for (dst, src) in buf.iter_mut().zip(q.drain(..n)) {
                    *dst = src;
                }
                return Ok(n);
            }
            drop(q);
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    fn write_all(&self, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn resize(&self, _: u16, _: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn close(&self) {}
}

/// Puts a screen that shows `script` into `pane`, sized for the rectangle it will fill.
pub(in crate::app) fn show(app: &mut App, pane: PaneId, size: (u16, u16), script: &str) {
    let scheme = app.settings.scheme_for("shell").clone();
    let config = SessionConfig {
        cols: size.0,
        rows: size.1,
        scrollback: 100,
        palette: palette_of(&scheme, 1.0),
        ..SessionConfig::default()
    };
    let transport = Arc::new(Script(std::sync::Mutex::new(
        script.replace('\n', "\r\n").into_bytes().into(),
    )));
    let session = Session::with_transport(transport, &config).expect("session");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let snapshot = session.snapshot().expect("snapshot");
    app.panes.insert(
        pane,
        Pane {
            wanted: None,
            reflow: Duration::ZERO,
            session: Arc::new(session),
            seen: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            snapshot,
            selection: None,
            selection_done: false,
            suggestion: None,
            profile: "shell".into(),
            kind: "local".into(),
            label: None,
            ended: false,
            answered: false,
            answered_at: None,
        },
    );
}

#[test]
fn a_paste_goes_to_the_pane_it_was_asked_for_and_escape_closes_the_passphrase_box() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let first = app.workspace.active_pane().expect("pane");
    app.pending_paste = Some(PendingPaste {
        pane: first,
        text: "ls\nls".into(),
        warnings: vec![Warning::MultipleLines],
    });
    let _ = app.update(Msg::Escape);
    assert!(app.pending_paste.is_none());
    app.unlock = Some(Unlock {
        pass: Zeroizing::new(String::new()),
        error: None,
        then: None,
    });
    let _ = app.update(Msg::Escape);
    assert!(app.unlock.is_none());
}

#[test]
fn closing_a_tab_drops_what_was_kept_for_its_pane_and_its_open_boxes() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.workspace.open_tab("shell");
    let gone = app.workspace.active_pane().expect("pane");
    let index = app.workspace.active_index();
    app.sftp.insert(gone, sftp_panel::Panel::connecting());
    app.ports.insert(gone, ports_panel::Panel::default());
    app.alerts.insert(gone);
    app.tab_menu = Some(index);
    app.rename = Some(Rename {
        index,
        text: "x".into(),
    });
    let _ = app.close_tabs_now(&[index]);
    assert!(app.sftp.is_empty() && app.ports.is_empty());
    assert!(app.alerts.is_empty());
    assert!(app.tab_menu.is_none() && app.rename.is_none());
}

#[test]
fn only_hosts_of_the_ssh_config_are_listed_as_imported_from_it() {
    let (mut app, _) = App::boot();
    app.settings
        .ssh_hosts
        .insert("web".into(), term_config::Profile::default());
    assert_eq!(app.found_under("web"), Some(FROM_SSH_CONFIG));
    assert_eq!(app.found_under("agent:claude"), Some(AI_AGENTS));
    assert_eq!(app.found_under("zsh"), Some(ON_THIS_COMPUTER));
    app.settings
        .config
        .profiles
        .insert("mine".into(), term_config::Profile::default());
    assert_eq!(app.found_under("mine"), None);
}

#[test]
fn the_light_and_dark_buttons_repaint_the_window_and_open_panes() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, _) = App::boot();
    app.paths = Some(term_config::Paths::at(dir.path()));
    app.settings = term_config::Settings::default();
    let pane = app.workspace.active_pane().expect("pane");
    show(&mut app, pane, (20, 4), "x\n");
    let pick = |app: &mut App, mode: &str| {
        let msg = settings_ui::Msg::ThemeMode(mode.into());
        let _ = app.update(Msg::Settings(msg));
        app.refresh(pane);
        (luma(app.look().bg), app.panes[&pane].snapshot.background)
    };
    app.open_settings();
    let light = pick(&mut app, "light");
    assert!(light.0 > 0.5, "the window is light");
    let dark = pick(&mut app, "dark");
    assert!(dark.0 < 0.5, "the window is dark again");
    assert_ne!(light.1, dark.1, "the open pane was repainted");
    app.settings.system_light = true;
    assert!(pick(&mut app, "system").0 > 0.5, "as the computer");
}

#[test]
fn a_program_is_heard_through_the_system_only_while_the_window_is_away() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.settings.config.terminal.notifications = true;
    let pane = app.workspace.active_pane().expect("pane");
    let note = |app: &mut App| {
        let note = term_core::Note {
            title: String::new(),
            body: "build done".into(),
        };
        let _ = app.update(Msg::Session(pane, SessionEvent::Notify(note)));
    };
    note(&mut app);
    assert!(app.said.is_empty(), "it is in front of you");
    let _ = app.update(Msg::Away(true));
    note(&mut app);
    note(&mut app);
    assert_eq!(app.said.len(), 1, "one in five seconds");
    assert_eq!(app.said[0].1, "build done");
    app.told.clear();
    app.settings.config.terminal.notifications = false;
    note(&mut app);
    assert_eq!(app.said.len(), 1, "switched off");
}

#[test]
fn a_question_about_a_command_keeps_the_keys_from_the_terminal() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.welcome = None;
    app.settings_active = false;
    assert!(!app.overlay_open());
    let pane = app.workspace.active_pane().expect("pane");
    app.danger = Some(Danger {
        pane,
        bytes: b"\r".to_vec(),
        server: "db".into(),
        command: "reboot".into(),
        kube: false,
    });
    assert!(app.overlay_open());
}

#[test]
fn an_answer_to_a_cancelled_question_is_not_taken_for_the_next_one() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    app.ask_ai = Some(AskAi {
        ticket: ticket(),
        pane,
        text: "newer".into(),
        busy: true,
        question: true,
        screen: None,
    });
    let _ = app.update(Msg::AskAnswer(0, pane, true, false, Ok("late".into())));
    assert!(app.ai_answer.is_none());
    assert!(app.ask_ai.is_some_and(|a| a.text == "newer"));
}

#[test]
fn a_tab_that_ends_while_the_question_is_open_does_not_move_it_to_another() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.settings.config.features.confirm_close = true;
    let _ = app.update(Msg::NewTab);
    let _ = app.update(Msg::NewTab);
    let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    let first = app.workspace.tabs()[0].active;
    // Asked about the second tab; then the first one's shell ends.
    let _ = app.update(Msg::CloseTab(1));
    app.close_pane(first);
    let _ = app.update(Msg::ConfirmClose);
    let left: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    assert_eq!(left, [ids[2]]);
}

#[test]
fn a_press_beside_a_dialog_does_not_reach_what_is_behind_it() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.pending_close = Some(Closing::Tabs(vec![app.workspace.tabs()[0].id]));
    // The new-tab button of the strip, which the backdrop covers.
    let plus = Point::new(strip_lead() + app.tab_width() + 20.0, TAB_BAR / 2.0);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), app.window, app.view());
    ui.point_at(plus);
    let _ = ui.simulate(iced_test::simulator::click());
    let messages: Vec<Msg> = ui.into_messages().collect();
    assert!(
        !messages
            .iter()
            .any(|m| matches!(m, Msg::NewTab | Msg::DragWindow)),
        "{messages:?}"
    );
}

/// The window as a picture, for the README: tabs, two panes, coloured output. The screens
/// are fed from a script, so no shell runs. `GALLERY_OUT=assets/readme cargo test -p tessarum
/// picture_of_the_window -- --ignored`.
#[test]
#[ignore = "writes files; run by hand"]
fn picture_of_the_window() {
    use std::borrow::Cow;
    let Some(out) = std::env::var_os("GALLERY_OUT") else {
        return;
    };
    let (mut app, _) = App::boot();
    app.window = Size::new(1280.0, 720.0);
    // A picture behind the text, to check that layer: PICTURE_BG=/path/to/file.png.
    if let Ok(path) = std::env::var("PICTURE_BG") {
        app.settings.config.appearance.background_image = path;
    }
    // Boot opens a tab with a real shell; its screen is replaced below.
    let first = app.workspace.active_pane().expect("first pane");
    for name in ["api", "prod (ssh)", "Claude Code", "Codex"] {
        app.workspace.open_tab(name);
    }
    app.workspace.rename_tab(0, Some("shop".into()));
    app.workspace.activate(0);
    let second = app.workspace.split_active(Split::Columns).expect("split");
    let placed = app
        .workspace
        .active_tab()
        .map(|t| t.root.layout(app.area(), 4.0))
        .unwrap_or_default();
    let grid = |id: PaneId, app: &App| {
        placed
            .iter()
            .find(|(p, _)| *p == id)
            .map(|(_, r)| app.metrics.grid_for(r.w, r.h))
            .unwrap_or((80, 24))
    };
    let prompt = "\x1b[1;32mann@tessarum\x1b[0m \x1b[1;34m~/shop\x1b[0m \x1b[35m(main)\x1b[0m $ ";
    let left = [
        prompt,
        "npm test\n\n",
        " \x1b[32m\u{2713}\x1b[0m cart adds an item \x1b[2m(4 ms)\x1b[0m\n",
        " \x1b[32m\u{2713}\x1b[0m cart keeps the total \x1b[2m(2 ms)\x1b[0m\n",
        " \x1b[32m\u{2713}\x1b[0m checkout asks for an address \x1b[2m(11 ms)\x1b[0m\n",
        " \x1b[32m\u{2713}\x1b[0m checkout refuses an empty cart \x1b[2m(3 ms)\x1b[0m\n\n",
        "\x1b[1;32mTests: 4 passed\x1b[0m, 4 total\n\n",
        prompt,
        "npm start\n",
        "\x1b[1;31mError:\x1b[0m listen EADDRINUSE: address already in use :::8080\n",
        "    at Server.setupListenHandle (node:net:1872:16)\n",
        "    at listenInCluster (node:net:1920:12)\n\n",
        prompt,
        "\x1b[7m \x1b[0m",
    ]
    .concat();
    let right = [
        prompt,
        "git log --oneline -5\n",
        "\x1b[33m4f1c2aa\x1b[0m Checkout: ask for the address first\n",
        "\x1b[33m9d07b31\x1b[0m Cart: keep the total in cents\n",
        "\x1b[33m1a6e9c4\x1b[0m Health check for the load balancer\n",
        "\x1b[33mc02d5f8\x1b[0m Read the port from the environment\n",
        "\x1b[33m7be13d0\x1b[0m First page of the shop\n\n",
        prompt,
        "ls\n",
        "\x1b[1;34mnode_modules\x1b[0m  \x1b[1;34msrc\x1b[0m  \x1b[1;34mtest\x1b[0m  package.json  README.md\n\n",
        prompt,
    ]
    .concat();
    let (g1, g2) = (grid(first, &app), grid(second, &app));
    show(&mut app, first, g1, &left);
    show(&mut app, second, g2, &right);
    // The assistants in two other tabs: one asks for an answer, one has finished.
    let tabs: Vec<PaneId> = app
        .workspace
        .tabs()
        .iter()
        .filter_map(|t| t.root.panes().first().copied())
        .collect();
    app.agent_stopped.insert(tabs[3], Stopped::Waiting);
    app.agent_stopped.insert(tabs[4], Stopped::Done);
    // PICTURE_ANSWER=1 shows an answer card.
    if std::env::var_os("PICTURE_ANSWER").is_some()
        && let Some(id) = app.workspace.active_pane()
    {
        app.ai_answer = Some(crate::answer::Card {
            ticket: 0,
            pane: id,
            title: None,
            fix: false,
            body: Some(Ok("# Why it fails\nPort `8080` is already **in use**: another program is listening on it, so your server cannot start.\n\n- See which program holds the port\n- Stop it, or start the shop on another port\n\n```bash\nlsof -i :8080\n```\nTo use another port, run `PORT=8081 npm start`.".into())),
            context: String::new(),
        });
    }
    // PICTURE_DETAIL=1 shows the box for writing more.
    if std::env::var_os("PICTURE_DETAIL").is_some() {
        app.ai_detail = Some(AiDetail {
            pane: first,
            tail: String::new(),
            words: text_editor::Content::with_text(
                "The port was free yesterday. I do not want to stop the other program.",
            ),
        });
    }
    // PICTURE_SELECT=1 selects a few lines, to see the Explain and Fix buttons.
    if std::env::var_os("PICTURE_SELECT").is_some()
        && let Some(id) = app.workspace.active_pane()
        && let Some(p) = app.panes.get_mut(&id)
    {
        p.selection = Some(Selection {
            anchor: (1, 0),
            head: (3, 20),
            mode: term_ui::selection::Mode::Simple,
        });
        p.selection_done = true;
    }
    // Servers that look like someone's, under made-up names.
    app.welcome = None;
    for (name, host, group, production) in [
        ("web", "web.example.com", "Production", true),
        ("database", "db.example.com", "Production", true),
        ("staging", "staging.example.com", "Staging", false),
        ("build box", "build.example.com", "Staging", false),
    ] {
        app.settings.config.profiles.insert(
            name.into(),
            term_config::Profile {
                kind: "ssh".into(),
                host: Some(host.into()),
                group: Some(group.into()),
                production: production.then_some(true),
                ..term_config::Profile::default()
            },
        );
    }
    if std::env::var_os("PICTURE_BLANKS").is_some() {
        app.quick_form = Some(QuickForm {
            pane: first,
            title: "Container logs".into(),
            command: "docker logs --tail {?lines} {?container}".into(),
            enter: true,
            names: vec!["lines".into(), "container".into()],
            values: vec!["50".into(), "shop-api".into()],
        });
    }
    if std::env::var_os("PICTURE_FIND").is_some() {
        app.find_everywhere("cart".into());
    }
    app.paths = None;
    app.hover_tab = Some(1);
    app.sidebar_pinned = true;
    app.anim.aim(AnimKey::Sidebar, 1.0);
    app.anim.aim(AnimKey::Dock, 1.0);
    app.anim.aim(AnimKey::Tab(1), 1.0);
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(10));
        let _ = app.update(Msg::Frame(std::time::Instant::now()));
    }
    let name = app
        .settings
        .config
        .profiles
        .keys()
        .next()
        .cloned()
        .expect("a profile");
    if let Some(id) = app.workspace.active_pane()
        && let Some(p) = app.panes.get_mut(&id)
    {
        p.profile = name.clone();
        p.label = Some(name);
    }
    let font = include_bytes!("../../assets/fonts/SourceSans3-Variable.ttf").as_slice();
    let symbols = include_bytes!("../../assets/fonts/SymbolsNerdFontMono-Regular.ttf").as_slice();
    let settings = iced::Settings {
        fonts: vec![Cow::Borrowed(font), Cow::Borrowed(symbols)],
        default_font: Font::with_name("Source Sans 3"),
        ..iced::Settings::default()
    };
    let mut ui = iced_test::Simulator::with_size(settings, app.window, app.view());
    let shot = ui.snapshot(&app.theme()).expect("draw");
    let path = std::path::Path::new(&out).join(if app.ai_detail.is_some() {
        "ai-detail"
    } else if std::env::var_os("PICTURE_SELECT").is_some() {
        "ai-select"
    } else if app.ai_answer.is_some() {
        "ai-answer"
    } else {
        "window"
    });
    assert!(shot.matches_image(&path).expect("write"));
    let written = path.with_file_name("window-tiny-skia.png");
    let _ = std::fs::rename(written, path.with_extension("png"));
}

/// `cargo test -p tessarum --release view_cost -- --ignored --nocapture`
#[test]
#[ignore = "measurement"]
fn view_cost() {
    let (mut app, _) = App::boot();
    for _ in 0..4 {
        app.workspace.open_tab("shell");
    }
    let size = Size::new(1400.0, 900.0);
    let t = std::time::Instant::now();
    for _ in 0..200 {
        let _ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
    }
    println!(
        "view + layout: {:.2} ms each",
        t.elapsed().as_secs_f64() * 1000.0 / 200.0
    );
    let t = std::time::Instant::now();
    for _ in 0..2000 {
        let _ = app.view();
    }
    println!(
        "view alone: {:.3} ms each",
        t.elapsed().as_secs_f64() * 1000.0 / 2000.0
    );
}

#[test]
fn more_can_be_written_about_a_piece_of_text() {
    let (mut app, _) = App::boot();
    let pane = app.workspace.active_pane().expect("pane");
    let _ = app.update(Msg::AiDetail(pane));
    assert!(app.ai_detail.is_some() && app.overlay_open());
    let _ = app.update(Msg::Escape);
    assert!(app.ai_detail.is_none());
    assert!(detail_instruction(false, "  ").starts_with("Explain"));
    assert!(detail_instruction(false, "why twice?").ends_with("why twice?"));
    assert!(detail_instruction(true, "keep the data").ends_with("keep the data"));
}

#[test]
fn a_tab_tells_what_its_assistant_does() {
    let (mut app, _) = App::boot();
    let first = app.workspace.active_pane().expect("pane");
    app.workspace.open_tab("shell");
    let mark = |app: &App| app.agent_mark(&[first]);
    app.note_agent(first, "◐ Claude Code");
    assert_eq!(mark(&app), Some(AgentMark::Working));
    app.note_agent(first, "\u{2733} Claude Code");
    assert_eq!(mark(&app), Some(AgentMark::Done));
    app.note_agent(first, "◑ Claude Code");
    assert_eq!(mark(&app), Some(AgentMark::Working));
    app.note_agent(first, "bash");
    app.workspace.activate(0);
    app.sync_title();
    assert_eq!(mark(&app), None);
}

#[test]
fn a_held_tab_follows_the_pointer() {
    let (mut app, _) = App::boot();
    for _ in 0..2 {
        app.workspace.open_tab("shell");
    }
    let ids: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), 3);
    let _ = app.update(Msg::TabPress(0));
    assert_eq!(app.tab_drag, Some(0));
    let _ = app.update(Msg::PointerMoved(Point::new(
        strip_lead() + TAB_WIDTH * 2.5,
        12.0,
    )));
    let after: Vec<_> = app.workspace.tabs().iter().map(|t| t.id).collect();
    assert_eq!(
        after,
        vec![ids[1], ids[2], ids[0]],
        "moved to the third place"
    );
    assert_eq!(app.tab_drag, Some(2));
    let _ = app.update(Msg::PointerReleased);
    assert_eq!(app.tab_drag, None);
}

#[test]
fn an_address_becomes_an_ssh_profile_and_other_text_does_not() {
    let p = super::profile_from_address("root@10.0.0.5:2222").expect("address");
    assert_eq!(p.kind, "ssh");
    assert_eq!(p.user.as_deref(), Some("root"));
    assert_eq!(p.host.as_deref(), Some("10.0.0.5"));
    assert_eq!(p.port, Some(2222));
    let q = super::profile_from_address("example.org").expect("host");
    assert_eq!((q.user, q.port), (None, None));
    for bad in [
        "",
        "two words",
        "@host",
        "host:0",
        "host:99999",
        "ho$t",
        "a@",
    ] {
        assert!(super::profile_from_address(bad).is_none(), "{bad}");
    }
}

#[test]
fn the_program_icon_decodes() {
    assert!(super::window_icon().is_some());
}

#[test]
fn failures_stay_on_screen_and_confirmations_go() {
    assert!(notice_is_error("Cannot save settings: disk full"));
    assert!(notice_is_error("Transfer stopped: cancelled"));
    assert!(!notice_is_error("Received /home/a/x.txt"));
}

use super::{notice_is_error, prepare_paste};

#[test]
fn paste_settings_apply() {
    let mut t = term_config::Terminal::default();
    assert_eq!(prepare_paste("  ls -l\n", &t), "ls -l");
    t.trim_paste = false;
    assert_eq!(prepare_paste(" a\n", &t), " a\n");
    t.paste_newlines_as_spaces = true;
    assert_eq!(prepare_paste("a\r\nb\nc", &t), "a b c");
}

#[test]
fn a_press_at_the_prompt_becomes_arrow_keys() {
    use term_core::{Attrs, Cell, Cursor, CursorShape};
    let (mut app, _) = App::boot();
    let pane = app.workspace.active_pane().expect("a pane");
    let mut snap = app.panes[&pane].snapshot.clone();
    app.panes.clear();
    let cell = Cell {
        ch: 'x',
        fg: snap.background,
        bg: snap.background,
        attrs: Attrs::default(),
    };
    (snap.cols, snap.rows, snap.display_offset) = (10, 3, 0);
    snap.cells = vec![cell; 30];
    snap.modes.app_cursor = false;
    snap.cursor = Some(Cursor {
        row: 1,
        col: 6,
        shape: CursorShape::Block,
    });
    assert_eq!(arrows_to(&snap, 1, 4), Some(b"\x1b[D".repeat(2)));
    assert_eq!(arrows_to(&snap, 2, 1), Some(b"\x1b[C".repeat(5)));
    // A wide character is one step over its two cells.
    snap.cells[14].attrs.spacer = true;
    assert_eq!(arrows_to(&snap, 1, 4), Some(b"\x1b[D".to_vec()));
    assert_eq!(arrows_to(&snap, 1, 6), None, "already there");
}

#[test]
fn a_press_says_whose_the_keyboard_is() {
    let (mut app, _) = App::boot();
    app.settings.config.features.runbooks = true;
    let _ = app.update(Msg::ToggleRunbooks);
    assert!(
        !app.runbooks.focused,
        "opening it leaves the terminal typing"
    );
    let _ = app.update(Msg::OverDock(true));
    let _ = app.update(Msg::DockPress);
    assert!(app.runbooks.focused && !app.chat.focused);
    let _ = app.update(Msg::OverDock(false));
    let _ = app.update(Msg::DockPress);
    assert!(!app.runbooks.focused);
    let _ = app.update(Msg::ToggleRunbooks);
    assert!(!app.runbooks.open);
}

#[test]
fn a_recording_opens_in_a_tab_and_is_closed_with_it() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("web-1798027500.cast");
    std::fs::write(
        &file,
        "{\"version\":2,\"width\":80,\"height\":24}\n[0.1,\"o\",\"$ uptime\\r\\n\"]\n[9.0,\"o\",\"up 3 days\\r\\n\"]\n",
    )
    .expect("write");
    let (mut app, _) = App::boot();
    app.settings.config.features.replay = true;
    app.settings.config.player.speed = 4;
    let _ = app.update(Msg::Replay(crate::replay::Msg::Open(file, 0.0)));
    let pane = app.workspace.active_pane().expect("pane");
    let player = app.players.get(&pane).expect("player");
    assert_eq!(player.replay.speed(), 4.0);
    assert!((player.replay.cast().duration() - 2.1).abs() < 1e-9);
    let _ = app.update(Msg::Replay(crate::replay::Msg::Toggle(pane)));
    assert!(!app.players[&pane].replay.playing());
    app.close_pane(pane);
    assert!(app.players.is_empty());
}

#[test]
fn a_tab_with_a_recording_comes_back_as_one() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("web.cast");
    std::fs::write(&file, "{\"version\":2,\"width\":80,\"height\":24}\n").expect("write");
    let (mut app, _) = App::boot();
    app.settings.config.features.replay = true;
    let _ = app.update(Msg::Replay(crate::replay::Msg::Open(file, 0.0)));
    let pane = app.workspace.active_pane().expect("pane");
    let profiles = BTreeMap::from([(pane, app.panes[&pane].profile.clone())]);
    let saved = Saved::capture(&app.workspace, &BTreeMap::new(), &profiles);
    app.panes.clear();
    app.players.clear();
    app.restore(&saved);
    assert!(app.players.contains_key(&pane));
}

#[cfg(target_os = "macos")]
#[test]
fn a_screen_reader_is_told_the_tabs_and_the_question_but_no_passphrase() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let words = app.screen_words();
    assert_eq!(words.tabs.len(), 1);
    assert!(words.tabs[0].1, "the tab in front");
    assert!(words.says.is_none());
    app.pending_paste = Some(PendingPaste {
        pane,
        text: "rm -rf build\nls".into(),
        warnings: vec![Warning::MultipleLines],
    });
    let said = app.screen_words().says.expect("the question");
    assert!(said.contains("rm -rf build"), "{said}");
    app.pending_paste = None;
    app.unlock = Some(Unlock {
        pass: Zeroizing::new("correct horse".into()),
        error: None,
        then: None,
    });
    let words = app.screen_words();
    assert!(!format!("{words:?}").contains("correct horse"));
}

#[test]
fn waiting_to_reconnect_does_not_hold_the_window_up() {
    use std::future::Future as _;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build()
        .expect("runtime");
    let _inside = runtime.enter();
    let mut waiting = std::pin::pin!(super::pause(std::time::Duration::from_secs(30)));
    let started = std::time::Instant::now();
    let mut looking = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(waiting.as_mut().poll(&mut looking).is_pending());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

/// A terminal whose far side only keeps what is written to it.
fn written_to(app: &mut App, pane: PaneId, screen: &str) -> Arc<std::sync::Mutex<Vec<u8>>> {
    struct Keep {
        screen: std::sync::Mutex<std::collections::VecDeque<u8>>,
        written: Arc<std::sync::Mutex<Vec<u8>>>,
    }
    impl term_api::Transport for Keep {
        fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = {
                let mut screen = self.screen.lock().expect("lock");
                let n = buf.len().min(screen.len());
                for (to, byte) in buf.iter_mut().zip(screen.drain(..n)) {
                    *to = byte;
                }
                n
            };
            if n == 0 {
                std::thread::sleep(std::time::Duration::from_secs(30));
            }
            Ok(n)
        }
        fn write_all(&self, bytes: &[u8]) -> std::io::Result<()> {
            self.written.lock().expect("lock").extend_from_slice(bytes);
            Ok(())
        }
        fn resize(&self, _: u16, _: u16) -> std::io::Result<()> {
            Ok(())
        }
        fn close(&self) {}
    }
    let written = Arc::new(std::sync::Mutex::new(Vec::new()));
    let transport = Arc::new(Keep {
        screen: std::sync::Mutex::new(screen.bytes().collect()),
        written: Arc::clone(&written),
    });
    let session = Session::with_transport(transport, &SessionConfig::default()).expect("session");
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.panes.get_mut(&pane).expect("pane").session = Arc::new(session);
    app.refresh(pane);
    written
}

fn sent(written: &std::sync::Mutex<Vec<u8>>) -> String {
    std::thread::sleep(std::time::Duration::from_millis(100));
    String::from_utf8_lossy(&written.lock().expect("lock")).into_owned()
}

#[test]
fn a_command_from_a_model_never_runs_on_its_own() {
    for answer in [
        "ls\n",
        "ls\r",
        "ls\u{1b}[2K\u{3}",
        "touch a\ntouch b",
        "echo\rrm -rf x",
    ] {
        let (mut app, _) = App::boot();
        let id = app.workspace.active_pane().expect("pane");
        let written = written_to(&mut app, id, "$ ");
        let _ = app.update(Msg::AiType(id, answer.into()));
        let out = sent(&written);
        assert!(
            !out.contains(['\n', '\r', '\u{1b}', '\u{3}']),
            "{answer:?} -> {out:?}"
        );
        // Several lines, and no paste to hold them together: nothing until the person says so.
        if answer.trim_end().contains(['\n', '\r']) {
            assert!(out.is_empty() && app.pending_paste.is_some(), "{answer:?}");
        }
    }
}

#[test]
fn several_lines_go_in_as_one_paste_where_the_shell_takes_it() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    let written = written_to(&mut app, id, "\u{1b}[?2004h$ ");
    let _ = app.update(Msg::AiType(id, "touch a\r\ntouch b\n".into()));
    assert_eq!(sent(&written), "\u{1b}[200~touch a\ntouch b\u{1b}[201~");
}

#[test]
fn a_question_is_answered_from_the_keyboard_and_starts_on_the_safe_button() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    let written = written_to(&mut app, id, "$ ");
    let ask = |app: &mut App| {
        let _ = app.update(Msg::AiType(id, "one\ntwo".into()));
        assert!(app.pending_paste.is_some());
    };
    ask(&mut app);
    let _ = app.update(Msg::DialogKey(true));
    assert!(app.pending_paste.is_none());
    assert_eq!(sent(&written), "", "Enter alone stands back");
    ask(&mut app);
    let _ = app.update(Msg::DialogKey(false));
    let _ = app.update(Msg::DialogKey(true));
    assert!(sent(&written).contains("one"), "Tab, Enter goes ahead");
    ask(&mut app);
    assert!(!app.picked);
}

#[test]
fn a_settings_file_written_elsewhere_is_read_again_not_written_over() {
    let dir = tempfile::tempdir().expect("dir");
    let paths = term_config::Paths::at(dir.path());
    let (mut app, _) = App::boot();
    app.paths = Some(paths.clone());
    term_config::write_private(&paths.config(), "[appearance]\nfont_size = 14\n").expect("write");
    app.reload();
    term_config::write_private(&paths.config(), "[appearance]\nfont_size = 20\n").expect("write");
    app.settings.config.appearance.font_size = 11.0;
    app.save_config();
    assert_eq!(app.settings.config.appearance.font_size, 20.0);
    assert!(app.notice.is_some());
}

#[test]
fn a_broken_settings_file_is_never_written_over() {
    let (mut app, _) = App::boot();
    // Tests run without a folder; this one gets its own.
    let folder = tempfile::tempdir().expect("dir");
    let paths = term_config::Paths::at(folder.path());
    app.paths = Some(paths.clone());
    let broken =
        "# mine\n[appearance]\nfont_size = \"big\"\n[profiles.web]\nkind = \"ssh\"\nhost = \"h\"\n";
    term_config::write_private(&paths.config(), broken).expect("write");
    app.reload();
    app.settings.config.appearance.font_size = 15.0;
    app.save_config();
    assert_eq!(
        std::fs::read_to_string(paths.config()).expect("read"),
        broken
    );
    assert!(app.notice.is_some());
}

#[test]
fn the_advice_about_servers_is_given_once() {
    let (mut app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    app.offer_server_tip(id, "local");
    assert!(app.tip.is_none(), "not on this computer");
    app.offer_server_tip(id, "ssh");
    assert_eq!(app.tip, Some(id));
    let _ = app.update(Msg::Tip(tips::Tip::Profile));
    assert!(app.tip.is_none() && app.settings_active);
    app.offer_server_tip(id, "ssh");
    assert!(app.tip.is_none(), "once is enough");
}

#[test]
fn the_chat_takes_the_screen_along_with_secrets_hidden() {
    let (app, _) = App::boot();
    let id = app.workspace.active_pane().expect("pane");
    let session = app.panes[&id].session.clone();
    // The marker is spelled so that only the output of the command reads "marker-42".
    let answer = if cfg!(windows) { "4^2" } else { "$((40+2))" };
    let typed = format!("echo api_key=abcdefgh12345678 marker-{answer}\r");
    session.write(typed.as_bytes()).expect("write");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let seen = app
            .terminal_part(crate::chat::Source::Screen)
            .unwrap_or_default();
        if seen.contains("marker-42") {
            assert!(!seen.contains("abcdefgh12345678"), "{seen}");
            break;
        }
        assert!(std::time::Instant::now() < end, "{seen}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn closing_a_terminal_answers_who_waits_for_its_command() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    app.agent_runs.insert(pane, tx);
    app.failed.insert(pane, 1);
    app.close_pane(pane);
    assert!(rx.try_recv().expect("answered").is_err());
    assert!(app.failed.is_empty());
}

#[test]
fn escape_goes_back_one_step_at_a_time() {
    use term_config::browse::{Item, View};
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let item = Item {
        space: String::new(),
        name: "web".into(),
        detail: String::new(),
        state: "running".into(),
        note: String::new(),
        extra: String::new(),
    };
    app.fake_browser(vec![item], false);
    app.fake_detail(View::Logs, "a line");
    app.danger = Some(Danger {
        pane,
        server: "web-1".into(),
        command: "rm -rf /srv".into(),
        bytes: Vec::new(),
        kube: false,
    });
    let _ = app.update(Msg::Escape);
    assert!(app.danger.is_none() && app.browser.is_some());
    let _ = app.update(Msg::Escape);
    assert!(app.browser.as_ref().is_some_and(|b| b.open.is_none()));
    let _ = app.update(Msg::Escape);
    assert!(app.browser.is_none());
}

#[test]
fn an_installed_update_offers_a_restart_and_asks_when_something_runs() {
    let (mut app, _) = App::boot();
    app.paths = None;
    let pane = app.workspace.active_pane().expect("pane");
    let _ = app.update(Msg::UpdateInstalled(Ok("9.9.9".into())));
    assert!(matches!(
        app.notice_offer(),
        Some(("Restart", Offer::Restart))
    ));
    // The offer goes with its words: another notice does not get the button.
    let said = app.notice.replace("Saved.".into());
    assert!(app.notice_offer().is_none());
    app.notice = said;
    // A command that has not ended: the shell marked its start and no end.
    show(
        &mut app,
        pane,
        (60, 8),
        "\x1b]133;A\x07$ \x1b]133;B\x07sleep 9\r\n\x1b]133;C\x07",
    );
    let _ = app.update(Msg::NoticeDo(Offer::Restart));
    assert!(matches!(app.pending_close, Some(Closing::Restart(_))));
    let _ = app.update(Msg::CancelClose);
    assert!(app.pending_close.is_none());
    assert!(!START_AGAIN.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn the_program_is_started_again_by_the_system_on_a_mac_and_by_itself_elsewhere() {
    let words = |cmd: std::process::Command| -> Vec<String> {
        std::iter::once(cmd.get_program())
            .chain(cmd.get_args())
            .map(|w| w.to_string_lossy().into_owned())
            .collect()
    };
    let plain = std::path::Path::new("/opt/tessarum/tessarum");
    assert_eq!(
        words(again(plain, None)),
        ["/opt/tessarum/tessarum", "--restarted"]
    );
    if cfg!(target_os = "macos") {
        let exe = std::path::Path::new("/Applications/Tessarum Dev.app/Contents/MacOS/t");
        assert_eq!(
            words(again(exe, Some("/tmp/a b".as_ref()))),
            [
                "/usr/bin/open",
                "-n",
                "--env",
                "TESSARUM_HOME=/tmp/a b",
                "/Applications/Tessarum Dev.app",
                "--args",
                "--restarted"
            ]
        );
    }
}

#[test]
fn no_route_to_a_machine_near_by_is_explained_once() {
    let (mut app, _) = App::boot();
    app.paths = None;
    app.notice = None;
    let pane = app.workspace.active_pane().expect("pane");
    let said = "shell failed: ssh connection failed: 'Failed to connect: No route to host'";
    // A machine out in the world: the local network has no part in it.
    show(
        &mut app,
        pane,
        (100, 8),
        "ssh: connect to host 93.184.216.34 port 22: No route to host\r\n$ ",
    );
    app.look_for_no_route(pane);
    assert!(app.notice.is_none());
    // Folded by a narrow pane.
    show(
        &mut app,
        pane,
        (30, 12),
        &format!("\x1b[2J\x1b[H{said}\r\n$ "),
    );
    app.look_for_no_route(pane);
    assert!(app.notice.take().is_some());
    let Some((_, Offer::Why(line))) = app.offer.clone() else {
        panic!("an explanation is offered");
    };
    assert_eq!(
        term_config::diagnose::diagnose(&line).expect("known").what,
        term_config::diagnose::NO_ROUTE
    );
    // The same line, drawn again.
    app.look_for_no_route(pane);
    assert!(app.notice.is_none());
}
