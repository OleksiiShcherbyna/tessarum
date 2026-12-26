//! Files on the server: the panel, the queue of transfers and editing in place.

use super::*;

impl App {
    pub(super) fn sftp_client(&self, pane: PaneId) -> Option<Arc<term_sftp::SftpClient>> {
        self.sftp.get(&pane)?.client.clone()
    }

    /// What the model is told about the computer the pane is on: this one, or for SSH the
    /// server's system, asked from the server itself.
    pub(super) fn machine_of(&self, pane: PaneId) -> impl Future<Output = String> + Send + 'static {
        let ssh = self.ssh_transport(pane);
        let remote = self
            .panes
            .get(&pane)
            .is_some_and(|p| matches!(p.kind.as_str(), "ssh" | "mosh" | "telnet" | "serial"));
        async move {
            let unknown = "a remote machine of unknown system";
            let Some(t) = ssh else {
                return if remote {
                    unknown.to_string()
                } else {
                    std::env::consts::OS.to_string()
                };
            };
            let answer = blocking(move || {
                t.as_any()
                    .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                    .ok_or_else(String::new)?
                    .exec(SERVER_SYSTEM)
            })
            .await;
            match answer.ok().map(|a| server_system(&a)) {
                Some(Some(system)) => format!("{system} (a server over SSH)"),
                _ => unknown.to_string(),
            }
        }
    }

    pub(super) fn ssh_transport(&self, pane: PaneId) -> Option<Arc<dyn term_api::Transport>> {
        let t = self.panes.get(&pane)?.session.transport();
        t.as_any()?.downcast_ref::<term_ssh::SshTransport>()?;
        Some(t)
    }

    pub(super) fn sftp_toggle(&mut self, pane: PaneId) -> Task<Msg> {
        if self.sftp.remove(&pane).is_some() {
            return Task::none();
        }
        let Some(p) = self.panes.get(&pane) else {
            return Task::none();
        };
        let transport = p.session.transport();
        let mut panel = sftp_panel::Panel::connecting();
        if let Some(home) = dirs::download_dir().or_else(dirs::home_dir) {
            panel.local = sftp_panel::Local::read(home);
        }
        self.sftp.insert(pane, panel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || -> Result<_, String> {
                    let ssh = transport
                        .as_any()
                        .and_then(|a| a.downcast_ref::<term_ssh::SshTransport>())
                        .ok_or("this connection has no file service")?;
                    let stream = ssh.sftp_stream()?;
                    let client = term_sftp::SftpClient::start(stream).map_err(|e| e.to_string())?;
                    let path = client.resolve(".").map_err(|e| e.to_string())?;
                    let entries = client.list(&path).map_err(|e| e.to_string())?;
                    Ok((SftpHandle(Arc::new(client)), path, entries))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpReady(pane, r),
        )
    }

    pub(super) fn sftp_list(&self, pane: PaneId, path: String) -> Task<Msg> {
        let Some(client) = self.sftp_client(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let target = client.resolve(&path).map_err(|e| e.to_string())?;
                    let entries = client.list(&target).map_err(|e| e.to_string())?;
                    Ok::<_, String>((target, entries))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| match r {
                Ok((path, entries)) => Msg::SftpListed(pane, path, Ok(entries)),
                Err(e) => Msg::SftpListed(pane, String::new(), Err(e)),
            },
        )
    }

    /// Runs a transfer on a worker thread; while another one runs it waits its turn.
    pub(super) fn sftp_job<F>(&mut self, pane: PaneId, label: String, job: F) -> Task<Msg>
    where
        F: FnOnce(Arc<term_sftp::SftpClient>, Arc<term_sftp::Progress>) -> Result<String, String>
            + Send
            + 'static,
    {
        if let Some(panel) = self.sftp.get_mut(&pane) {
            panel.queue.push_back((label, Box::new(job)));
        }
        self.sftp_next(pane)
    }

    /// Starts the first waiting transfer, unless one is running.
    pub(super) fn sftp_next(&mut self, pane: PaneId) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(client) = panel.client.clone() else {
            return Task::none();
        };
        if panel.transfer.is_some() {
            return Task::none();
        }
        let Some((label, job)) = panel.queue.pop_front() else {
            return Task::none();
        };
        let progress = term_sftp::Progress::new();
        panel.transfer = Some(sftp_panel::Transfer {
            label,
            progress: Arc::clone(&progress),
            meter: Default::default(),
        });
        panel.message = None;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job(client, progress))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpDone(pane, r),
        )
    }

    /// A quick change on the server (delete, rename, new folder): it does not wait for the
    /// transfers.
    pub(super) fn sftp_change_job<F>(&mut self, pane: PaneId, label: String, job: F) -> Task<Msg>
    where
        F: FnOnce(Arc<term_sftp::SftpClient>) -> Result<String, String> + Send + 'static,
    {
        let Some(client) = self.sftp_client(pane) else {
            return Task::none();
        };
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job(client))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpChanged(pane, label.clone(), r),
        )
    }

    /// Sends files and folders to the folder shown, asking first when a name is taken.
    pub(super) fn sftp_send(&mut self, pane: PaneId, paths: Vec<PathBuf>) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let taken: Vec<String> = paths
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
            .filter(|n| panel.entries.iter().any(|e| e.name == *n))
            .map(str::to_string)
            .collect();
        if taken.is_empty() {
            return self.sftp_send_as(pane, paths, sftp_panel::Resolution::Replace);
        }
        panel.conflict = Some(sftp_panel::Conflict { paths, taken });
        Task::none()
    }

    pub(super) fn sftp_send_as(
        &mut self,
        pane: PaneId,
        paths: Vec<PathBuf>,
        how: sftp_panel::Resolution,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get(&pane) else {
            return Task::none();
        };
        let there: Vec<String> = panel.entries.iter().map(|e| e.name.clone()).collect();
        let items = sftp_panel::resolved(&paths, &there, how);
        if items.is_empty() {
            return Task::none();
        }
        let remote = panel.path.clone();
        let label = match items.as_slice() {
            [(_, name)] => crate::i18n::trf("Uploading {}", &[name]),
            many => crate::i18n::trf("Uploading {} items", &[&many.len().to_string()]),
        };
        self.sftp_job(pane, label, move |client, progress| {
            client
                .upload_named(&items, &remote, &progress)
                .map(|n| {
                    let what = match items.as_slice() {
                        [(_, name)] => name.clone(),
                        many => crate::i18n::trf("{} items", &[&many.len().to_string()]),
                    };
                    crate::i18n::trf("Uploaded {} ({})", &[&what, &term_sftp::human_size(n)])
                })
                .map_err(|e| e.to_string())
        })
    }

    /// A file or folder dropped on the window goes to the panel of the focused pane.
    pub(super) fn sftp_upload(&mut self, local: PathBuf) -> Task<Msg> {
        let Some(pane) = self.workspace.active_pane() else {
            return Task::none();
        };
        if !local.is_dir() && !local.is_file() {
            if let Some(p) = self.sftp.get_mut(&pane) {
                p.message = Some(crate::i18n::trf(
                    "`{}` is neither a file nor a folder",
                    &[&local.display().to_string()],
                ));
            }
            return Task::none();
        }
        // Several may be dropped at once, one message each: one question for all of them.
        if let Some(conflict) = self.sftp.get_mut(&pane).and_then(|p| p.conflict.as_mut()) {
            conflict.paths.push(local.clone());
            if let Some(panel) = self.sftp.get_mut(&pane)
                && let Some(name) = local.file_name().and_then(|n| n.to_str())
                && panel.entries.iter().any(|e| e.name == name)
                && let Some(conflict) = panel.conflict.as_mut()
            {
                conflict.taken.push(name.to_string());
            }
            return Task::none();
        }
        self.sftp_send(pane, vec![local])
    }

    pub(super) fn on_sftp(&mut self, pane: PaneId, m: sftp_panel::Msg) -> Task<Msg> {
        use sftp_panel::Msg as P;
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        match m {
            P::Close => {
                self.sftp.remove(&pane);
            }
            P::Open(name) => {
                let path = panel.remote(&name);
                return self.sftp_list(pane, path);
            }
            P::Go(path) => return self.sftp_list(pane, path),
            P::Up => {
                let path = term_sftp::parent(&panel.path);
                return self.sftp_list(pane, path);
            }
            P::Refresh => {
                let path = panel.path.clone();
                return self.sftp_list(pane, path);
            }
            P::AskDelete(name) => panel.confirm_delete = Some(name),
            P::CancelDelete => panel.confirm_delete = None,
            P::ConfirmDelete(name) => {
                panel.confirm_delete = None;
                let is_dir = panel.entries.iter().any(|e| e.name == name && e.is_dir);
                let remote = panel.remote(&name);
                return self.sftp_change_job(
                    pane,
                    crate::i18n::trf("Deleting {}", &[&name]),
                    move |client| {
                        client
                            .remove(&remote, is_dir)
                            .map(|()| crate::i18n::trf("Deleted {}", &[&name]))
                            .map_err(|e| e.to_string())
                    },
                );
            }
            P::Edit(name) => return self.sftp_edit_start(pane, name),
            P::Change(name, field) => {
                let value = match field {
                    sftp_panel::Field::Name => name.clone(),
                    sftp_panel::Field::Mode => panel
                        .entries
                        .iter()
                        .find(|e| e.name == name)
                        .and_then(|e| e.mode)
                        .map(|m| format!("{:o}", m & 0o7777))
                        .unwrap_or_default(),
                };
                panel.change = Some(sftp_panel::Change { name, field, value });
                return iced::widget::operation::focus(sftp_panel::CHANGE_INPUT);
            }
            P::ChangeInput(value) => {
                if let Some(change) = panel.change.as_mut() {
                    change.value = value;
                }
            }
            P::ChangeCancel => panel.change = None,
            P::ChangeSubmit => return self.sftp_change(pane),
            P::DropQueue => panel.queue.clear(),
            P::LocalToggle => panel.show_local = !panel.show_local,
            P::LocalOpen(name) => {
                let path = panel.local.path.join(name);
                panel.local = sftp_panel::Local::read(path);
            }
            P::LocalUp => {
                if let Some(up) = panel.local.path.parent() {
                    panel.local = sftp_panel::Local::read(up.to_path_buf());
                }
            }
            P::LocalGo(path) => panel.local = sftp_panel::Local::read(PathBuf::from(path)),
            P::Send(name) => {
                let path = panel.local.path.join(name);
                return self.sftp_send(pane, vec![path]);
            }
            P::Resolve(how) => {
                if let Some(conflict) = panel.conflict.take()
                    && how != sftp_panel::Resolution::Cancel
                {
                    return self.sftp_send_as(pane, conflict.paths, how);
                }
            }
            P::NewFolderInput(t) => panel.new_folder = t,
            P::NewFolderToggle => panel.new_folder_open = !panel.new_folder_open,
            P::FilterToggle => {
                panel.filter_open = !panel.filter_open;
                if !panel.filter_open {
                    panel.filter.clear();
                }
            }
            P::FilterInput(t) => panel.filter = t,
            P::NewFolder => {
                let name = std::mem::take(&mut panel.new_folder);
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                if term_sftp::safe_name(&name).is_err() {
                    panel.message = Some(crate::i18n::trf(
                        "`{}` is not a valid folder name",
                        &[&name],
                    ));
                    return Task::none();
                }
                let remote = panel.remote(&name);
                return self.sftp_change_job(
                    pane,
                    crate::i18n::trf("Creating {}", &[&name]),
                    move |client| {
                        client
                            .mkdir(&remote)
                            .map(|()| crate::i18n::trf("Created {}", &[&name]))
                            .map_err(|e| e.to_string())
                    },
                );
            }
            P::Save(name) => {
                let dir = dirs::download_dir().or_else(dirs::home_dir);
                let shown = name.clone();
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new().set_file_name(shown);
                        if let Some(d) = dir {
                            dialog = dialog.set_directory(d);
                        }
                        dialog.save_file().await.map(|f| f.path().to_path_buf())
                    },
                    move |dest| Msg::SftpSavePicked(pane, name.clone(), dest),
                );
            }
            P::PickFiles => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_files()
                            .await
                            .map(|v| v.into_iter().map(|f| f.path().to_path_buf()).collect())
                            .unwrap_or_default()
                    },
                    move |paths| Msg::SftpUploadPicked(pane, paths),
                );
            }
            P::PickFolder => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|f| vec![f.path().to_path_buf()])
                            .unwrap_or_default()
                    },
                    move |paths| Msg::SftpUploadPicked(pane, paths),
                );
            }
            P::Download(name) => {
                // Into the folder shown beside, when there is one; else into Downloads.
                let beside = Some(panel.local.path.clone())
                    .filter(|p| panel.show_local && p.is_dir());
                let Some(dir) = beside
                    .or_else(dirs::download_dir)
                    .or_else(dirs::home_dir)
                else {
                    panel.message = Some(crate::i18n::tr("No Downloads folder found").into());
                    return Task::none();
                };
                if let Err(e) = term_sftp::safe_name(&name) {
                    panel.message = Some(e.to_string());
                    return Task::none();
                }
                let remote = panel.remote(&name);
                let dest = sftp_panel::unique_path(&dir, &name);
                if panel.entries.iter().any(|e| e.name == name && e.is_dir) {
                    return self.sftp_job(
                        pane,
                        crate::i18n::trf("Downloading {}", &[&name]),
                        move |client, progress| {
                            client
                                .download_tree(&remote, &dest, &progress)
                                .map(|n| {
                                    crate::i18n::trf(
                                        "Saved {} ({})",
                                        &[&dest.display().to_string(), &term_sftp::human_size(n)],
                                    )
                                })
                                .map_err(|e| e.to_string())
                        },
                    );
                }
                return self.sftp_job(
                    pane,
                    crate::i18n::trf("Downloading {}", &[&name]),
                    move |client, progress| {
                        client
                            .download(&remote, &dest, &progress)
                            .map(|n| {
                                crate::i18n::trf(
                                    "Saved {} ({})",
                                    &[&dest.display().to_string(), &term_sftp::human_size(n)],
                                )
                            })
                            .map_err(|e| e.to_string())
                    },
                );
            }
        }
        Task::none()
    }

    /// Says how a transfer or a change ended and lists the folder again.
    pub(super) fn sftp_ended(
        &mut self,
        pane: PaneId,
        label: String,
        result: Result<String, String>,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let ok = result.is_ok();
        let text = result.unwrap_or_else(|why| why);
        // A download may have landed in the folder shown beside.
        if !panel.local.path.as_os_str().is_empty() {
            panel.local = sftp_panel::Local::read(panel.local.path.clone());
        }
        panel.message = Some(text.clone());
        panel.outcome = Some(sftp_panel::Outcome {
            label,
            ok,
            text,
            at: std::time::Instant::now(),
        });
        let mut tasks = Vec::new();
        if ok {
            let path = panel.path.clone();
            tasks.push(self.sftp_list(pane, path));
        }
        // The card goes away by itself: wake the window once it has expired.
        let wait = sftp_panel::outcome_lifetime(ok) + std::time::Duration::from_millis(100);
        tasks.push(Task::perform(
            async move { tokio::time::sleep(wait).await },
            |()| Msg::Tick,
        ));
        Task::batch(tasks)
    }

    /// Renames an item or gives it other permissions, as the box under it says.
    pub(super) fn sftp_change(&mut self, pane: PaneId) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(change) = panel.change.take() else {
            return Task::none();
        };
        let old = change.name;
        let value = change.value.trim().to_string();
        let remote = panel.remote(&old);
        match change.field {
            sftp_panel::Field::Name => {
                if value == old {
                    return Task::none();
                }
                if term_sftp::safe_name(&value).is_err() {
                    panel.message = Some(crate::i18n::trf("`{}` is not a valid name", &[&value]));
                    return Task::none();
                }
                let to = panel.remote(&value);
                let label = crate::i18n::trf("Renaming {}", &[&old]);
                self.sftp_change_job(pane, label, move |client| {
                    client
                        .rename(&remote, &to)
                        .map(|()| crate::i18n::trf("Renamed to {}", &[&value]))
                        .map_err(|e| e.to_string())
                })
            }
            sftp_panel::Field::Mode => {
                let Some(mode) = crate::sftp_edit::parse_mode(&value) else {
                    panel.message = Some(crate::i18n::trf(
                        "`{}` is not permissions: write three or four digits, like 644",
                        &[&value],
                    ));
                    return Task::none();
                };
                let label = crate::i18n::trf("Changing permissions of {}", &[&old]);
                self.sftp_change_job(pane, label, move |client| {
                    client
                        .chmod(&remote, mode)
                        .map(|()| crate::i18n::trf("Permissions of {} are now {}", &[&old, &value]))
                        .map_err(|e| e.to_string())
                })
            }
        }
    }

    /// Fetches a copy of a file to edit on this computer.
    pub(super) fn sftp_edit_start(&mut self, pane: PaneId, name: String) -> Task<Msg> {
        let root = self.paths.as_ref().map(|p| p.root().to_path_buf());
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let remote = panel.remote(&name);
        // Already open: show the editor again, do not replace what was typed.
        if let Some(open) = panel.editing.iter().find(|f| f.remote == remote) {
            let editor = self.settings.config.sftp_editor.as_deref();
            if let Err(why) = crate::sftp_edit::open(&open.local, editor) {
                panel.message = Some(why);
            }
            return Task::none();
        }
        let too_big = panel
            .entries
            .iter()
            .any(|e| e.name == name && e.size > crate::sftp_edit::MAX_BYTES);
        if too_big {
            panel.message = Some(crate::i18n::tr("Too large to edit: download it instead").into());
            return Task::none();
        }
        let (Some(client), Some(root)) = (panel.client.clone(), root) else {
            return Task::none();
        };
        if let Err(e) = term_sftp::safe_name(&name) {
            panel.message = Some(e.to_string());
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || -> Result<EditCopy, String> {
                    let local = crate::sftp_edit::private_folder(&root)
                        .map_err(|e| e.to_string())?
                        .join(&name);
                    let stamp = client.stamp(&remote).map_err(|e| e.to_string())?;
                    let progress = term_sftp::Progress::new();
                    client
                        .download(&remote, &local, &progress)
                        .map_err(|e| e.to_string())?;
                    Ok((remote, local, stamp))
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |r| Msg::SftpEditReady(pane, r),
        )
    }

    pub(super) fn sftp_edit_ready(
        &mut self,
        pane: PaneId,
        result: Result<EditCopy, String>,
    ) -> Task<Msg> {
        let editor = self.settings.config.sftp_editor.clone();
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let (remote, local, stamp) = match result {
            Ok(copy) => copy,
            Err(why) => {
                panel.message = Some(why);
                return Task::none();
            }
        };
        let Some(sent) = crate::sftp_edit::changed(&local) else {
            return Task::none();
        };
        if let Err(why) = crate::sftp_edit::open(&local, editor.as_deref()) {
            panel.message = Some(why);
            return Task::none();
        }
        panel.message = Some(crate::i18n::trf(
            "Editing {}: each save is sent while this panel is open",
            &[&remote],
        ));
        let alive = Arc::new(());
        let watch = sftp_edit_watch(pane, remote.clone(), local.clone(), sent, &alive);
        panel.editing.push(crate::sftp_edit::Edited {
            remote,
            local,
            on_server: stamp,
            sent,
            alive,
        });
        watch
    }

    /// Sends a saved copy back, unless the file on the server changed since it was read.
    pub(super) fn sftp_edit_send(
        &mut self,
        pane: PaneId,
        remote: String,
        at: std::time::SystemTime,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let Some(client) = panel.client.clone() else {
            return Task::none();
        };
        let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) else {
            return Task::none();
        };
        file.sent = at;
        let (local, expected) = (file.local.clone(), file.on_server);
        let watch = sftp_edit_watch(pane, remote.clone(), local.clone(), at, &file.alive);
        let guard = crate::executor::must_finish();
        let send = Task::perform(
            {
                let remote = remote.clone();
                async move {
                    tokio::task::spawn_blocking(move || {
                        let _guard = guard;
                        let found = client.stamp(&remote).map_err(|e| e.to_string())?;
                        if found != expected {
                            return Err(crate::i18n::tr(
                                "not sent: the file on the server was changed by someone else. Your copy stays on this computer",
                            )
                            .to_string());
                        }
                        client
                            .overwrite(&local, &remote)
                            .map_err(|e| e.to_string())?;
                        client.stamp(&remote).map_err(|e| e.to_string())
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                }
            },
            move |r| Msg::SftpEditSent(pane, remote.clone(), r),
        );
        Task::batch([send, watch])
    }

    pub(super) fn sftp_edit_sent(
        &mut self,
        pane: PaneId,
        remote: String,
        result: Result<crate::sftp_edit::Stamp, String>,
    ) -> Task<Msg> {
        let Some(panel) = self.sftp.get_mut(&pane) else {
            return Task::none();
        };
        let ok = result.is_ok();
        let text = match result {
            Ok(stamp) => {
                if let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) {
                    file.on_server = stamp;
                }
                crate::i18n::trf("Saved {} on the server", &[&remote])
            }
            Err(why) => {
                // Unsent: the copy must survive the panel.
                if let Some(file) = panel.editing.iter_mut().find(|f| f.remote == remote) {
                    file.sent = std::time::SystemTime::UNIX_EPOCH;
                }
                format!("{remote}: {why}")
            }
        };
        panel.message = Some(text.clone());
        panel.outcome = Some(sftp_panel::Outcome {
            label: crate::i18n::trf("Editing {}", &[&remote]),
            ok,
            text,
            at: std::time::Instant::now(),
        });
        let path = panel.path.clone();
        let wait = sftp_panel::outcome_lifetime(ok) + std::time::Duration::from_millis(100);
        Task::batch([
            self.sftp_list(pane, path),
            Task::perform(tokio::time::sleep(wait), |()| Msg::Tick),
        ])
    }
}
