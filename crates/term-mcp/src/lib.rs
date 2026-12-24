//! Lets an AI agent work with the terminals of a running window over MCP (newline-delimited
//! JSON-RPC, the "stdio" framing).
//!
//! The window listens on the loopback address and asks every client for a secret token before
//! it says anything. An agent starts `tessarum mcp`, which reads the port and token from a
//! private file and pipes its own standard input and output to that socket ([`bridge`]).
//!
//! Three tools exist: list the terminals, read what one shows, and type into one. Typing is
//! never done on the agent's word alone: the window asks the person first (that is the window's
//! side of [`Request`]).

#![cfg_attr(test, allow(clippy::expect_used))]

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

/// What an agent asks for.
#[derive(Debug)]
pub enum Call {
    /// The terminals that are open.
    List,
    /// What a terminal shows now.
    Read {
        /// The terminal.
        id: u64,
    },
    /// Type into a terminal; the window asks the person before doing it.
    Send {
        /// The terminal.
        id: u64,
        /// The text to type.
        text: String,
    },
    /// The last command that ended in a terminal: what it was, how it ended, what it printed.
    LastCommand {
        /// The terminal.
        id: u64,
    },
    /// Run one command and answer when it ends; the window asks the person first.
    Run {
        /// The terminal.
        id: u64,
        /// The command: one line.
        command: String,
    },
}

/// A call with the place to put the answer: the text for the agent, or why it did not work.
#[derive(Debug)]
pub struct Request {
    /// What is asked.
    pub call: Call,
    /// Where the answer goes.
    pub reply: oneshot::Sender<Result<String, String>>,
}

/// Where a window listens, as written to its private file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// The loopback port.
    pub port: u16,
    /// The secret every client must send first.
    pub token: String,
}

impl Info {
    /// The text of the file.
    pub fn to_json(&self) -> String {
        json!({ "port": self.port, "token": self.token }).to_string()
    }

    /// Reads the text of the file.
    pub fn from_json(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        Some(Self {
            port: u16::try_from(v.get("port")?.as_u64()?).ok()?,
            token: v.get("token")?.as_str()?.to_string(),
        })
    }
}

const TOOLS: &str = r#"[
 {"name":"list_terminals","description":"List the terminals open in the Tessarum window: id, title and profile.","inputSchema":{"type":"object","properties":{}}},
 {"name":"read_terminal","description":"Read the text a terminal shows now.","inputSchema":{"type":"object","properties":{"id":{"type":"integer","description":"Terminal id from list_terminals"}},"required":["id"]}},
 {"name":"send_to_terminal","description":"Type text into a terminal. The person is asked to approve every call. Include a trailing newline to press Enter.","inputSchema":{"type":"object","properties":{"id":{"type":"integer"},"text":{"type":"string"}},"required":["id","text"]}},
 {"name":"last_command","description":"The last command that ended in a terminal: the command, its exit code and its output. Needs a shell that marks its commands (zsh does by default).","inputSchema":{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}},
 {"name":"run_command","description":"Run one command line in a terminal that waits at its prompt, wait for it to end, and return its exit code and output. The person is asked to approve every call. Prefer this to send_to_terminal for commands.","inputSchema":{"type":"object","properties":{"id":{"type":"integer"},"command":{"type":"string"}},"required":["id","command"]}}
]"#;

fn ok(id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn fail(id: &Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// The answer to one line from the client, or `None` when none is due (a notification).
pub async fn handle_line(line: &str, calls: &mpsc::UnboundedSender<Request>) -> Option<String> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(fail(&Value::Null, -32700, "not JSON")),
    };
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => ok(
            &id,
            json!({
                "protocolVersion": params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("2024-11-05"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "tessarum", "version": env!("CARGO_PKG_VERSION") },
            }),
        ),
        "ping" => ok(&id, json!({})),
        "tools/list" => ok(
            &id,
            json!({ "tools": serde_json::from_str::<Value>(TOOLS).unwrap_or(Value::Null) }),
        ),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(Value::Null);
            let num = args.get("id").and_then(Value::as_u64);
            let call = match (name, num) {
                ("list_terminals", _) => Some(Call::List),
                ("read_terminal", Some(id)) => Some(Call::Read { id }),
                ("last_command", Some(id)) => Some(Call::LastCommand { id }),
                ("run_command", Some(id)) => {
                    args.get("command")
                        .and_then(Value::as_str)
                        .map(|c| Call::Run {
                            id,
                            command: c.to_string(),
                        })
                }
                ("send_to_terminal", Some(id)) => {
                    args.get("text")
                        .and_then(Value::as_str)
                        .map(|t| Call::Send {
                            id,
                            text: t.to_string(),
                        })
                }
                _ => None,
            };
            let Some(call) = call else {
                return Some(fail(&id, -32602, "unknown tool or missing arguments"));
            };
            let (tx, rx) = oneshot::channel();
            if calls.send(Request { call, reply: tx }).is_err() {
                return Some(ok(&id, text_result("the window is closing", true)));
            }
            match rx.await {
                Ok(Ok(text)) => ok(&id, text_result(&text, false)),
                Ok(Err(why)) => ok(&id, text_result(&why, true)),
                Err(_) => ok(&id, text_result("no answer", true)),
            }
        }
        _ => fail(&id, -32601, "method not found"),
    })
}

/// Accepts clients on `listener` until it fails. Each must send `token` as its first line.
pub async fn serve(listener: TcpListener, token: String, calls: mpsc::UnboundedSender<Request>) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            return;
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let (token, calls) = (token.clone(), calls.clone());
        tokio::spawn(async move {
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);
            // Before the token is seen nothing is owed to the caller: no more is read than
            // the token takes, so that a stranger cannot fill the memory with one line.
            let mut first = Vec::new();
            let limit = token.len() as u64 + 2;
            let read = (&mut reader)
                .take(limit)
                .read_until(b'\n', &mut first)
                .await;
            if read.is_err() || !equal(first.trim_ascii(), token.as_bytes()) {
                return;
            }
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.trim().is_empty() {
                    continue;
                }
                if let Some(answer) = handle_line(&line, &calls).await
                    && (w.write_all(answer.as_bytes()).await.is_err()
                        || w.write_all(b"\n").await.is_err())
                {
                    return;
                }
            }
        });
    }
}

/// Compares two secrets without stopping at the first difference.
fn equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Connects standard input and output to a window: what an agent runs as `tessarum mcp`.
pub fn bridge(info: &Info) -> io::Result<()> {
    let mut sock = std::net::TcpStream::connect(("127.0.0.1", info.port))?;
    writeln!(sock, "{}", info.token)?;
    let mut back = sock.try_clone()?;
    let out = std::thread::spawn(move || -> io::Result<()> {
        let mut stdout = io::stdout();
        let mut buf = [0u8; 8192];
        loop {
            let n = io::Read::read(&mut back, &mut buf)?;
            if n == 0 {
                return Ok(());
            }
            stdout.write_all(&buf[..n])?;
            stdout.flush()?;
        }
    });
    for line in io::stdin().lock().lines() {
        writeln!(sock, "{}", line?)?;
    }
    let _ = sock.shutdown(std::net::Shutdown::Write);
    out.join().map_err(|_| io::Error::other("reader failed"))?
}

#[cfg(test)]
mod tests;
