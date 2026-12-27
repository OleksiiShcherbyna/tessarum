//! What programs ask through MCP, and the person's yes or no.

use super::*;

/// Identifies the MCP subscription: where the connection file goes.
#[derive(Hash)]
pub(super) struct McpKey(pub(super) PathBuf);

/// Listens for agents on the loopback address, writes the connection file (private) and passes
/// every request to the window. The file is removed when the listener stops.
pub(super) fn mcp_events(key: &McpKey) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let file = key.0.clone();
    iced::stream::channel(8, async move |mut out| {
        let Ok(token) = term_aigate::new_token() else {
            return;
        };
        let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await else {
            return;
        };
        let Ok(addr) = listener.local_addr() else {
            return;
        };
        let info = term_mcp::Info {
            port: addr.port(),
            token: token.clone(),
        };
        if term_config::write_private(&file, &info.to_json()).is_err() {
            return;
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        // Dropped with the subscription: the listener stops and the file goes.
        let _stop = McpStop(tokio::spawn(term_mcp::serve(listener, token, tx)), file);
        while let Some(request) = rx.recv().await {
            let slot = McpSlot(Arc::new(Mutex::new(Some(request))));
            if out.send(Msg::McpCall(slot)).await.is_err() {
                break;
            }
        }
    })
}

/// Stops the MCP listener and removes the connection file when dropped.
pub(super) struct McpStop(tokio::task::JoinHandle<()>, PathBuf);

impl Drop for McpStop {
    fn drop(&mut self) {
        self.0.abort();
        let _ = std::fs::remove_file(&self.1);
    }
}

impl App {
    /// Answers what an agent asked over MCP. Listing and reading are answered at once; typing
    /// waits for the person.
    pub(super) fn on_mcp(&mut self, request: term_mcp::Request) {
        use term_mcp::Call;
        let term_mcp::Request { call, reply } = request;
        let answer: Result<String, String> = match call {
            Call::List => {
                let mut out = String::new();
                for tab in self.workspace.tabs() {
                    for id in tab.root.panes() {
                        let profile = self.panes.get(&id).map_or("", |p| p.profile.as_str());
                        out.push_str(&format!("{id}: {} [{profile}]\n", tab.title));
                    }
                }
                Ok(out)
            }
            Call::Read { id } => match self.panes.get(&id) {
                Some(p) => Ok(for_agent(&p.snapshot.text())),
                None => Err("no such terminal".to_string()),
            },
            Call::LastCommand { id } => self.last_command(id),
            Call::Send { id, text } => match self.ask_person(id, text, false, reply) {
                Ok(()) => return,
                Err((why, back)) => {
                    let _ = back.send(Err(why));
                    return;
                }
            },
            Call::Run { id, command } => {
                let checked = if command.trim().is_empty() || command.chars().any(char::is_control)
                {
                    Err("a command is one line, without control characters".to_string())
                } else {
                    self.at_empty_prompt(id)
                };
                match checked {
                    Err(why) => Err(why),
                    Ok(()) => match self.ask_person(id, command, true, reply) {
                        Ok(()) => return,
                        Err((why, back)) => {
                            let _ = back.send(Err(why));
                            return;
                        }
                    },
                }
            }
        };
        let _ = reply.send(answer);
    }

    /// Keeps a request until the person answers, or gives it back with why it cannot wait.
    pub(super) fn ask_person(
        &mut self,
        pane: PaneId,
        text: String,
        run: bool,
        reply: tokio::sync::oneshot::Sender<Result<String, String>>,
    ) -> Result<(), (String, tokio::sync::oneshot::Sender<Result<String, String>>)> {
        let Some(p) = self.panes.get(&pane) else {
            return Err(("no such terminal".to_string(), reply));
        };
        if self.pending_mcp.is_some() {
            return Err((
                "another request is waiting for the person".to_string(),
                reply,
            ));
        }
        let title = self
            .workspace
            .tabs()
            .iter()
            .find(|t| t.root.panes().contains(&pane))
            .map_or_else(String::new, |t| t.title.clone());
        let place = match &p.label {
            Some(label) => format!("{title} · {label}"),
            None => title,
        };
        let production = self.is_production(pane);
        self.pending_mcp = Some(McpSend {
            production,
            pane,
            text,
            run,
            place,
            reply,
            chat: false,
        });
        Ok(())
    }

    /// Whether a command typed now would be run as it is: the shell waits and its line is empty.
    pub(super) fn at_empty_prompt(&self, pane: PaneId) -> Result<(), String> {
        let p = self
            .panes
            .get(&pane)
            .ok_or_else(|| "no such terminal".to_string())?;
        if self.agent_runs.contains_key(&pane) {
            return Err("a command of an agent is still running there".to_string());
        }
        match p.session.typed_line() {
            Ok(Some(line)) if line.is_empty() && !p.snapshot.modes.alt_screen => Ok(()),
            Ok(Some(_)) => Err("the person has something typed at the prompt".to_string()),
            _ => Err("the shell there is busy or does not mark its commands".to_string()),
        }
    }

    /// The last command that ended in `pane`, as text for an agent.
    pub(super) fn last_command(&self, pane: PaneId) -> Result<String, String> {
        let p = self
            .panes
            .get(&pane)
            .ok_or_else(|| "no such terminal".to_string())?;
        let blocks = p.session.command_blocks().map_err(|e| e.to_string())?;
        let i = blocks
            .iter()
            .rposition(|b| b.output.is_some() && !b.running)
            .ok_or_else(|| "no command that ended is marked there".to_string())?;
        let command = p.session.command_text(i).ok().flatten().unwrap_or_default();
        let output = p.session.output_text(i).ok().flatten().unwrap_or_default();
        let exit = blocks[i]
            .exit
            .map_or_else(|| "unknown".to_string(), |c| c.to_string());
        Ok(for_agent(&format!(
            "command: {command}\nexit code: {exit}\noutput:\n{output}"
        )))
    }
}
