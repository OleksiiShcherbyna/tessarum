//! "Ask AI for a command": you describe what you want, a model answers with one shell command,
//! and the command is typed at your prompt for you to read and run (it is never run for you).
//!
//! The request goes through the same gate that serves remote agents: it adds the key you stored
//! in the vault and talks to the provider over TLS, so the key is handled in one place only.
//! What leaves the computer is your description and the name of the operating system, nothing
//! from the terminal.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Providers that can answer, in the order they are tried.
pub const PROVIDERS: [&str; 3] = ["anthropic", "openai", "openrouter"];

/// The model used when the settings name none.
pub fn default_model(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "claude-haiku-5-5",
        "openrouter" => "meta-llama/llama-3.3-70b-instruct:free",
        _ => "gpt-4o-mini",
    }
}

const QUESTION: &str = "Answer the question briefly and exactly, in the language it is asked in. \
Plain text, no markdown headings; short lines. If a command helps, show it on its own line.";

const SYSTEM: &str = "You turn a request into exactly one shell command for the given system. \
Reply with the command only: no explanation, no markdown, no code fence. If it cannot be done \
with one command, join steps with && . Prefer safe, non-destructive forms.";

/// Path, extra headers and JSON body of a request.
type Request = (&'static str, Vec<(&'static str, &'static str)>, String);

/// What the model is asked, as JSON, and the path and extra header the provider wants.
fn request(provider: &str, model: &str, question: bool, prompt: &str) -> Option<Request> {
    let system = if question { QUESTION } else { SYSTEM };
    let max = if question { 700 } else { 300 };
    let user = format!("System: {}\nRequest: {prompt}", std::env::consts::OS);
    match provider {
        "anthropic" => Some((
            "/v1/messages",
            vec![("anthropic-version", "2023-06-01")],
            serde_json::json!({
                "model": model,
                "max_tokens": max,
                "system": system,
                "messages": [{"role": "user", "content": user}],
            })
            .to_string(),
        )),
        "openai" | "openrouter" => Some((
            if provider == "openai" {
                "/v1/chat/completions"
            } else {
                "/api/v1/chat/completions"
            },
            vec![],
            serde_json::json!({
                "model": model,
                "max_tokens": max,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user},
                ],
            })
            .to_string(),
        )),
        _ => None,
    }
}

/// Asks through the `claude` program (Claude Code) that is already signed in with a subscription,
/// so no API key is needed. It runs without tools and keeps no session, so the screen text it
/// receives can only be answered, never acted on.
pub async fn ask_cli(
    program: std::path::PathBuf,
    question: bool,
    prompt: String,
) -> Result<String, String> {
    let system = if question { QUESTION } else { SYSTEM };
    let input = format!(
        "{system}\n\nSystem: {}\nRequest: {prompt}",
        std::env::consts::OS
    );
    tokio::task::spawn_blocking(move || {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new(program)
            .args(["-p", "--tools", "", "--no-session-persistence"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !text.is_empty() {
            finish(&text, question)
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let err = err.trim();
            Err(if err.is_empty() {
                "the claude program gave no answer (is it signed in?)".to_string()
            } else {
                err.chars().take(300).collect()
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Asks `provider` (one of [`PROVIDERS`]) for a command. `key` is the stored API key.
pub async fn ask(
    provider: &str,
    model: String,
    question: bool,
    key: String,
    prompt: String,
) -> Result<String, String> {
    let model = if model.trim().is_empty() {
        default_model(provider).to_string()
    } else {
        model.trim().to_string()
    };
    let info = term_config::provider(provider).ok_or("unknown provider")?;
    let (path, extra, body) =
        request(provider, &model, question, &prompt).ok_or("unknown provider")?;
    let token = term_aigate::new_token().map_err(|_| "no randomness".to_string())?;
    let header = match info.header {
        term_config::KeyHeader::XApiKey => term_aigate::KeyHeader::XApiKey,
        term_config::KeyHeader::Bearer => term_aigate::KeyHeader::Bearer,
        term_config::KeyHeader::XGoogApiKey => term_aigate::KeyHeader::XGoogApiKey,
    };
    let gate = term_aigate::Gate::new(
        token.clone(),
        key,
        header,
        term_aigate::Upstream::Tls {
            host: info.upstream_host.to_string(),
            port: 443,
        },
    );
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move { gate.serve(server).await });
    let key_line = match info.header {
        term_config::KeyHeader::Bearer => format!("authorization: Bearer {token}"),
        _ => format!("x-api-key: {token}"),
    };
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nhost: {}\r\n{key_line}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n",
        info.upstream_host,
        body.len()
    );
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let work = async {
        client.write_all(head.as_bytes()).await?;
        client.write_all(body.as_bytes()).await?;
        let mut out = Vec::new();
        client.read_to_end(&mut out).await?;
        Ok::<_, std::io::Error>(out)
    };
    let raw = tokio::time::timeout(Duration::from_secs(60), work)
        .await
        .map_err(|_| "the provider did not answer in time".to_string())?
        .map_err(|e| e.to_string())?;
    let json = parse_response(&raw)?;
    let text = match provider {
        "anthropic" => json["content"][0]["text"].as_str(),
        _ => json["choices"][0]["message"]["content"].as_str(),
    }
    .ok_or("the answer had no text")?;
    finish(text, question)
}

/// The answer as shown: the whole text for a question, else the command alone.
fn finish(text: &str, question: bool) -> Result<String, String> {
    if question {
        let t = text.trim();
        return if t.is_empty() {
            Err("the answer was empty".to_string())
        } else {
            Ok(t.to_string())
        };
    }
    clean(text).ok_or_else(|| "the answer was empty".to_string())
}

/// The JSON body of an HTTP response (plain or chunked), or why there is none.
fn parse_response(raw: &[u8]) -> Result<serde_json::Value, String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("no answer from the provider")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = &raw[split + 4..];
    let status: u16 = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let chunked = head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let body = if chunked {
        dechunk(body)
    } else {
        body.to_vec()
    };
    if status != 200 {
        return Err(match status {
            401 | 403 => "the provider refused the key".to_string(),
            429 => "the provider says: too many requests".to_string(),
            0 => "no answer from the provider".to_string(),
            n => format!("the provider answered {n}"),
        });
    }
    serde_json::from_slice(&body).map_err(|_| "the answer was not understood".to_string())
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(line_end) = data.windows(2).position(|w| w == b"\r\n") {
        let size = String::from_utf8_lossy(&data[..line_end]);
        let Ok(n) = usize::from_str_radix(size.split(';').next().unwrap_or("").trim(), 16) else {
            break;
        };
        let start = line_end + 2;
        if n == 0 || data.len() < start + n {
            break;
        }
        out.extend_from_slice(&data[start..start + n]);
        data = data.get(start + n + 2..).unwrap_or(&[]);
    }
    out
}

/// The first line of the answer without fences or quotes around it.
fn clean(answer: &str) -> Option<String> {
    answer
        .lines()
        .map(|l| l.trim().trim_matches('`').trim())
        .find(|l| {
            !l.is_empty()
                && !l.starts_with("```")
                && !l.eq_ignore_ascii_case("bash")
                && !l.eq_ignore_ascii_case("sh")
        })
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_cleaned_to_one_command() {
        assert_eq!(clean("```bash\nls -la\n```").as_deref(), Some("ls -la"));
        assert_eq!(clean("`df -h`").as_deref(), Some("df -h"));
        assert_eq!(clean("   \n").as_deref(), None);
    }

    #[test]
    fn plain_and_chunked_bodies_are_read() {
        let plain = b"HTTP/1.1 200 OK\r\ncontent-length: 8\r\n\r\n{\"a\": 1}";
        assert_eq!(parse_response(plain).map(|j| j["a"].clone()), Ok(1.into()));
        let chunked =
            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n4\r\n: 2}\r\n0\r\n\r\n";
        assert_eq!(
            parse_response(chunked).map(|j| j["a"].clone()),
            Ok(2.into())
        );
        let denied = b"HTTP/1.1 401 Unauthorized\r\n\r\n{}";
        assert!(parse_response(denied).is_err());
    }

    /// Needs the `claude` program signed in; run by hand.
    #[tokio::test]
    #[ignore = "uses the network and a signed-in claude"]
    async fn the_signed_in_claude_program_answers() {
        let Some(program) =
            term_config::find_program("claude", std::env::var_os("PATH").as_deref())
        else {
            return;
        };
        let cmd = ask_cli(program, false, "list files by size".into()).await;
        assert!(
            cmd.as_deref()
                .is_ok_and(|c| c.contains("ls") || c.contains("du")),
            "{cmd:?}"
        );
    }
}
