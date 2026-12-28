//! What the window listens to.

use super::*;

pub(super) struct Watch {
    pub(super) pane: PaneId,
    pub(super) session: Arc<Session>,
    /// Whether the pane can be seen.
    pub(super) seen: Arc<std::sync::atomic::AtomicBool>,
}

/// How often a pane that cannot be seen says that it has new output. Each time the window is
/// put together again, for nothing that shows.
const UNSEEN: Duration = Duration::from_millis(250);

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.pane.hash(state);
        (Arc::as_ptr(&self.session) as usize).hash(state);
    }
}

/// Forwards one pane's session events from a blocking thread into the iced runtime.
pub(super) fn watch(w: &Watch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let session = Arc::clone(&w.session);
    let seen = Arc::clone(&w.seen);
    let pane = w.pane;
    iced::stream::channel(32, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("tessarum-events".into())
            .spawn(move || {
                // New output of an unseen pane, held until then. Everything else goes at once.
                let mut held: Option<Instant> = None;
                loop {
                    let wait = held.map_or(Duration::from_secs(1), |at| {
                        at.saturating_duration_since(Instant::now())
                    });
                    let event = session.wait_event(wait);
                    if held.is_some_and(|at| at <= Instant::now()) {
                        held = None;
                        if tx.unbounded_send(SessionEvent::Wakeup).is_err() {
                            break;
                        }
                    }
                    if let Some(e) = event {
                        if e == SessionEvent::Wakeup
                            && !seen.load(std::sync::atomic::Ordering::Relaxed)
                        {
                            held.get_or_insert_with(|| Instant::now() + UNSEEN);
                            continue;
                        }
                        // The last words of a program are drawn before its end is told.
                        if matches!(e, SessionEvent::Exited(_)) && held.take().is_some() {
                            let _ = tx.unbounded_send(SessionEvent::Wakeup);
                        }
                        let done = matches!(e, SessionEvent::Exited(_));
                        if tx.unbounded_send(e).is_err() || done {
                            break;
                        }
                    } else if tx.is_closed() {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            return;
        }
        while let Some(first) = rx.next().await {
            // Of several calls to draw that wait here, the last one is enough.
            let mut waiting = vec![first];
            while let Some(Some(e)) = iced::futures::FutureExt::now_or_never(rx.next()) {
                waiting.push(e);
            }
            let last = waiting.iter().rposition(|e| *e == SessionEvent::Wakeup);
            for (i, e) in waiting.into_iter().enumerate() {
                if e == SessionEvent::Wakeup && Some(i) != last {
                    continue;
                }
                if out.send(Msg::Session(pane, e)).await.is_err() {
                    return;
                }
            }
        }
    })
}

pub(super) struct ConfigWatch(Paths);

impl Hash for ConfigWatch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.root().hash(state);
    }
}

/// Reports changes of the config file and scheme files.
pub(super) fn config_events(w: &ConfigWatch) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let paths = w.0.clone();
    iced::stream::channel(4, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let _watch = match watch_config(&paths, move || {
            let _ = tx.unbounded_send(());
        }) {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(%e, "settings will not reload automatically");
                return;
            }
        };
        while rx.next().await.is_some() {
            if out.send(Msg::ConfigChanged).await.is_err() {
                break;
            }
        }
    })
}

/// The presses of the global shortcut, by its number.
fn quake_presses() -> impl iced::futures::Stream<Item = Msg> {
    iced::stream::channel(4, async move |mut out| {
        let (tx, mut rx) = mpsc::unbounded();
        let spawned = std::thread::Builder::new()
            .name("tessarum-shortcut".into())
            .spawn(move || {
                while !tx.is_closed() {
                    if let Some(id) = crate::quake::wait(Duration::from_millis(500))
                        && tx.unbounded_send(id).is_err()
                    {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            return;
        }
        while let Some(id) = rx.next().await {
            if out.send(Msg::QuakePressed(id)).await.is_err() {
                break;
            }
        }
    })
}

impl App {
    pub(super) fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            iced::system::theme_changes().map(Msg::SystemTheme),
            window::resize_events().map(|(_, size)| Msg::Resized(size)),
            window::close_requests().map(|_| Msg::CloseRequested),
            iced::time::every(Duration::from_secs(5)).map(|_| Msg::Autosave),
            // Only keys no field and no terminal took: the Enter that brought a question up
            // must not answer it.
            iced::event::listen_with(|event, status, _| {
                let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(key),
                    repeat: false,
                    modifiers,
                    ..
                }) = event
                else {
                    return None;
                };
                match key {
                    _ if status != iced::event::Status::Ignored => None,
                    keyboard::key::Named::Enter => Some(Msg::DialogKey(true)),
                    keyboard::key::Named::Tab => Some(Msg::Walk(modifiers.shift())),
                    _ => None,
                }
            }),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Msg::Escape),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::F11),
                    ..
                }) => Some(Msg::Fullscreen),
                _ => None,
            }),
        ];
        // A press of the global shortcut comes by itself: nothing runs while it is not pressed.
        if !self.secondary
            && self
                .settings
                .config
                .window
                .quake_hotkey
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty())
        {
            subs.push(Subscription::run(quake_presses));
        }
        // Frames tick only while some pane has output waiting to be drawn; an idle window
        // does no work at all.
        if !self.dirty.is_empty() || self.anim.active() || self.switch_kick {
            subs.push(window::frames().map(Msg::Frame));
        }
        #[cfg(target_os = "macos")]
        subs.push(Subscription::run(access::access_events));
        subs.push(iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(window::Event::FileDropped(p)) => Some(Msg::Dropped(p)),
            iced::Event::Window(window::Event::Focused) => Some(Msg::Away(false)),
            iced::Event::Window(window::Event::Unfocused) => Some(Msg::Away(true)),
            _ => None,
        }));
        if let Some(paths) = &self.paths {
            subs.push(Subscription::run_with(
                ConfigWatch(paths.clone()),
                config_events,
            ));
        }
        if self.sizes_waiting() {
            subs.push(iced::time::every(sizes::SIZE_TICK).map(|_| Msg::ApplySizes));
        }
        // A `cd` or a `git switch` sends no word of its own: look now and then.
        if self.settings.config.window.status_bar {
            subs.push(iced::time::every(Duration::from_secs(3)).map(|_| Msg::ContextTick));
        }
        // A running file transfer moves its bar and speed by itself.
        if !self.transfers.is_empty() || self.sftp.values().any(|p| p.transfer.is_some()) {
            subs.push(iced::time::every(Duration::from_millis(400)).map(|_| Msg::Tick));
        }
        if self.settings.config.features.mcp
            && !self.secondary
            && let Some(paths) = &self.paths
        {
            subs.push(Subscription::run_with(McpKey(paths.mcp()), mcp_events));
        }
        if !self.tmux.is_empty() {
            subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Msg::TmuxPoll));
        }
        if self.settings.config.features.agent_info
            && self
                .panes
                .values()
                .any(|p| self.agent_of(&p.profile).is_some())
        {
            // Listing the processes is not free, on Windows least of all.
            let every = Duration::from_secs(if cfg!(windows) { 10 } else { 4 });
            subs.push(iced::time::every(every).map(|_| Msg::PollAgents));
        }
        // A list of containers left open keeps up by itself.
        if self.browser_watching() {
            subs.push(
                iced::time::every(Duration::from_secs(10))
                    .map(|_| Msg::Browser(containers_panel::Msg3::Tick)),
            );
        }
        if self.settings.config.features.server_load {
            subs.push(iced::time::every(Duration::from_secs(5)).map(|_| Msg::PollLoad));
        }
        if self.settings.config.terminal.cursor_blink && !self.away {
            subs.push(iced::time::every(Duration::from_millis(530)).map(|_| Msg::Blink));
        }
        if self
            .settings_page
            .as_ref()
            .is_some_and(|p| p.capturing.is_some())
        {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                }) => {
                    let key = term_ui::input::shortcut_key(&key, physical_key, modifiers);
                    Some(Msg::HotkeyKey(key, modifiers))
                }
                _ => None,
            }));
        }
        if self.sidebar_hover && !self.sidebar_pinned {
            // While the sidebar is open only because the pointer is on it, watch the pointer
            // itself: leaving the window or moving off the sidebar closes it.
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Msg::SidebarPointer(position))
                }
                iced::Event::Mouse(mouse::Event::CursorLeft) => Some(Msg::SidebarHover(false)),
                _ => None,
            }));
        }
        if self.profile_menu {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Msg::PickerMove(1)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Msg::PickerMove(-1)),
                _ => None,
            }));
        }
        if self.sidebar_keys {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Msg::SidebarMove(1)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Msg::SidebarMove(-1)),
                _ => None,
            }));
        }
        if self.palette.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Msg::PaletteMove(1)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Msg::PaletteMove(-1)),
                _ => None,
            }));
        }
        if self.changes.open && self.settings.config.features.changes && !self.away {
            // Over a connection it costs a channel each time.
            let every = Duration::from_secs(if self.changes.remote { 6 } else { 3 });
            subs.push(iced::time::every(every).map(|_| Msg::PollChanges));
        }
        if self.players.values().any(|p| p.replay.playing()) {
            subs.push(iced::time::every(Duration::from_millis(200)).map(|_| Msg::Tick));
        }
        if self.chat_dock() > 0.0 || !self.players.is_empty() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    Some(Msg::DockPress)
                }
                _ => None,
            }));
        }
        if self.divider_drag.is_some() || self.tab_drag.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Msg::PointerMoved(position))
                }
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Msg::PointerReleased)
                }
                _ => None,
            }));
        }
        for (id, pane) in &self.panes {
            subs.push(Subscription::run_with(
                Watch {
                    pane: *id,
                    session: Arc::clone(&pane.session),
                    seen: Arc::clone(&pane.seen),
                },
                watch,
            ));
        }
        Subscription::batch(subs)
    }
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    /// How often a pane with a talkative program asks to be drawn, and whether its end is told.
    fn drawn(seen: bool) -> (usize, bool) {
        let session = Session::spawn(term_core::SessionConfig {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "i=0; while [ $i -lt 150 ]; do echo $i; sleep 0.01; i=$((i+1)); done".into(),
            ],
            ..Default::default()
        })
        .expect("sh");
        let events = watch(&Watch {
            pane: 1,
            session: Arc::new(session),
            seen: Arc::new(std::sync::atomic::AtomicBool::new(seen)),
        });
        iced::futures::executor::block_on(async move {
            let mut events = Box::pin(events);
            let (mut drawn, mut last) = (0, false);
            while let Some(e) = events.next().await {
                match e {
                    Msg::Session(_, SessionEvent::Wakeup) => (drawn, last) = (drawn + 1, true),
                    Msg::Session(_, SessionEvent::Exited(_)) => return (drawn, last),
                    _ => {}
                }
            }
            (drawn, false)
        })
    }

    #[test]
    fn a_pane_nobody_sees_asks_to_be_drawn_a_few_times_a_second() {
        let (seen, _) = drawn(true);
        let (unseen, told) = drawn(false);
        println!("seen {seen}, unseen {unseen}");
        assert!(told, "its last words come before its end");
        assert!(unseen * 4 < seen, "{unseen} against {seen}");
    }
}
