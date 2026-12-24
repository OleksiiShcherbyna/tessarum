//! Recordings and their player.

use super::*;

impl App {
    /// Puts a recording in a pane: it is drawn by the terminal like any session.
    pub(super) fn open_replay(
        &mut self,
        pane: PaneId,
        profile: &str,
        file: &str,
    ) -> Result<(), String> {
        if !self.settings.config.features.replay {
            return Err(crate::i18n::tr("The session player is switched off.").to_string());
        }
        let file = std::path::Path::new(file);
        let options = &self.settings.config.player;
        let cast = term_core::Cast::read(file, f64::from(options.longest_pause))
            .map_err(|e| e.to_string())?;
        let replay = Arc::new(term_core::Replay::new(Arc::new(cast), 0.0));
        replay.set_speed(f64::from(options.speed));
        let cfg = term_config::Profile {
            kind: "replay".into(),
            ..term_config::Profile::default()
        };
        let size = self.grid_hint();
        self.attach(pane, profile, &cfg, replay.clone(), size)?;
        if let Some(p) = self.panes.get_mut(&pane) {
            p.label = Some(
                file.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
        self.players
            .insert(pane, crate::replay::Player::new(replay));
        Ok(())
    }

    /// Where recordings are written and played from.
    pub(super) fn recordings_folder(&self) -> Option<PathBuf> {
        self.folder_of(self.settings.config.player.dir.as_deref(), "recordings")
    }

    pub(super) fn open_recordings(&mut self) -> Task<Msg> {
        if !self.settings.config.features.replay {
            return Task::none();
        }
        let files = self
            .recordings_folder()
            .map(|f| crate::replay::list(&f))
            .unwrap_or_default();
        self.library = Some(crate::replay::Library {
            files,
            ..Default::default()
        });
        iced::widget::operation::focus(crate::replay::search_id())
    }

    /// Plays a recording in a new tab, from a second of it.
    pub(super) fn play(&mut self, file: &std::path::Path, from: f64) {
        self.library = None;
        let profile = format!("{}{}", crate::replay::PROFILE, file.display());
        let (tab, pane) = self.workspace.open_tab(&profile);
        if let Some(i) = self.workspace.tabs().iter().position(|t| t.id == tab) {
            let name = file.file_stem().map(|s| s.to_string_lossy().into_owned());
            self.workspace.rename_tab(i, name);
        }
        if let Err(e) = self.spawn_pane(pane, &profile, None) {
            self.notice = Some(e);
            self.workspace.close_pane(pane);
        } else if from > 0.0
            && let Some(player) = self.players.get(&pane)
        {
            player.replay.toggle();
            player.replay.seek(from);
        }
        self.search = None;
        self.settings_active = false;
    }

    pub(super) fn on_replay(&mut self, msg: crate::replay::Msg) -> Task<Msg> {
        use crate::replay::Msg as R;
        match msg {
            R::Close => self.library = None,
            R::Query(query) => {
                let Some(library) = &mut self.library else {
                    return Task::none();
                };
                library.query.clone_from(&query);
                library.ticket += 1;
                library.searching = !query.trim().is_empty();
                library.hits.clear();
                let (ticket, files) = (library.ticket, library.files.clone());
                let pause = f64::from(self.settings.config.player.longest_pause);
                return Task::perform(
                    async move {
                        // Typing goes on: only the last words are worth reading the files for.
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        tokio::task::spawn_blocking(move || {
                            crate::replay::search(&files, &query, pause)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    move |hits| Msg::Replay(R::Found(ticket, hits)),
                );
            }
            R::Found(ticket, hits) => {
                if let Some(library) = self.library.as_mut().filter(|l| l.ticket == ticket) {
                    (library.hits, library.searching) = (hits, false);
                }
            }
            R::Open(file, from) => self.play(&file, from),
            R::Folder => {
                if let Some(folder) = self.recordings_folder() {
                    let _ = std::fs::create_dir_all(&folder);
                    reveal_in_file_manager(&folder);
                }
            }
            R::List => return self.open_recordings(),
            R::Toggle(pane) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.toggle();
                }
            }
            R::Seek(pane, to) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.seek(to);
                }
            }
            R::Speed(pane) => {
                if let Some(p) = self.players.get(&pane) {
                    p.replay.set_speed(crate::replay::faster(p.replay.speed()));
                }
            }
            R::PaneQuery(pane, query) => {
                self.in_player = true;
                if let Some(p) = self.players.get_mut(&pane) {
                    (p.query, p.missing) = (query, false);
                }
            }
            R::FindNext(pane) => {
                if let Some(p) = self.players.get_mut(&pane) {
                    p.find();
                }
            }
            R::Summary(pane) => {
                if let Some(told) = self.players.get(&pane).map(crate::replay::Player::told) {
                    let question = crate::replay::SUMMARY_QUESTION.to_string();
                    return self.ask_about(pane, question, true, told);
                }
            }
        }
        Task::none()
    }
}
