//! An answer of the chat as it is written: the pieces of a provider's event stream or of the
//! JSON lines Claude Code prints.

/// The text a line of a stream adds, if it adds any. `data: ` lines are an API's events, the
/// rest are Claude Code's lines.
pub fn delta(line: &str) -> Option<String> {
    let line = line.strip_prefix("data:").unwrap_or(line).trim();
    let json: serde_json::Value = serde_json::from_str(line).ok()?;
    let event = if json["type"] == "stream_event" {
        &json["event"]
    } else {
        &json
    };
    let text = if event["type"] == "content_block_delta" {
        event["delta"]["text"].as_str()
    } else {
        event["choices"][0]["delta"]["content"].as_str()
    };
    text.filter(|t| !t.is_empty()).map(str::to_string)
}

/// Why a line says there is no answer, or no more of it: Claude Code's last line, or an
/// error event of an API.
pub fn failure(line: &str) -> Option<String> {
    let line = line.strip_prefix("data:").unwrap_or(line).trim();
    let json: serde_json::Value = serde_json::from_str(line).ok()?;
    if json["type"] == "result" && json["is_error"] == true {
        return Some(json["result"].as_str().unwrap_or_default().to_string());
    }
    // Claude Code's other lines may carry a passing error of their own: not these.
    if !(json["type"].is_null() || json["type"] == "error") {
        return None;
    }
    let error = json.get("error").filter(|e| !e.is_null())?;
    let why = error["message"].as_str().or_else(|| error.as_str());
    Some(format!(
        "the provider reports: {}",
        why.unwrap_or("an error")
    ))
}

/// Whether this line of an API's stream says that the answer is complete.
pub fn ended(line: &str) -> bool {
    let line = line.strip_prefix("data:").unwrap_or(line).trim();
    if line == "[DONE]" {
        return true;
    }
    serde_json::from_str::<serde_json::Value>(line).is_ok_and(|json| {
        json["type"] == "message_stop" || json["choices"][0]["finish_reason"].is_string()
    })
}

/// The bytes of an HTTP response as they come: the head once, then the body without the chunk
/// sizes, as whole lines.
#[derive(Default)]
pub struct Lines {
    raw: Vec<u8>,
    /// The status, once the head is here.
    pub status: Option<u16>,
    chunked: bool,
    /// Bytes left of the chunk being read.
    left: usize,
    body: Vec<u8>,
}

impl Lines {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.raw.extend_from_slice(bytes);
        if self.status.is_none() {
            let Some(end) = self.raw.windows(4).position(|w| w == b"\r\n\r\n") else {
                return Vec::new();
            };
            let head = String::from_utf8_lossy(&self.raw[..end]).to_ascii_lowercase();
            self.status = Some(
                head.split(' ')
                    .nth(1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0),
            );
            self.chunked = head.contains("transfer-encoding: chunked");
            self.raw.drain(..end + 4);
        }
        self.unchunk();
        let mut lines = Vec::new();
        while let Some(end) = self.body.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.body.drain(..=end).collect();
            lines.push(String::from_utf8_lossy(&line).trim_end().to_string());
        }
        lines
    }

    fn unchunk(&mut self) {
        if !self.chunked {
            self.body.append(&mut self.raw);
            return;
        }
        loop {
            if self.left > 0 {
                let take = self.left.min(self.raw.len());
                self.body.extend(self.raw.drain(..take));
                self.left -= take;
                if self.left > 0 {
                    return;
                }
            }
            // The line break after a chunk, then the size of the next one.
            while self.raw.starts_with(b"\r\n") {
                self.raw.drain(..2);
            }
            let Some(end) = self.raw.windows(2).position(|w| w == b"\r\n") else {
                return;
            };
            let size = std::str::from_utf8(&self.raw[..end])
                .ok()
                .and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok());
            self.raw.drain(..end + 2);
            match size {
                Some(n) if n > 0 => self.left = n,
                _ => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_stream_gives_its_text() {
        let anthropic =
            r#"data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"a"}}"#;
        let openai = r#"data: {"choices":[{"delta":{"content":"b"}}]}"#;
        let claude = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"c"}}}"#;
        assert_eq!(delta(anthropic).as_deref(), Some("a"));
        assert_eq!(delta(openai).as_deref(), Some("b"));
        assert_eq!(delta(claude).as_deref(), Some("c"));
        assert_eq!(delta("data: [DONE]"), None);
        assert_eq!(
            failure(r#"{"type":"result","is_error":true,"result":"no credits"}"#).as_deref(),
            Some("no credits")
        );
    }

    #[test]
    fn a_chunked_response_cut_anywhere_gives_whole_lines() {
        let response = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\none\n\r\n7\r\ntwo\nthr\r\n3\r\nee\n\r\n0\r\n\r\n";
        for step in [1, 3, 17, response.len()] {
            let mut lines = Lines::default();
            let got: Vec<String> = response.chunks(step).flat_map(|c| lines.push(c)).collect();
            assert_eq!(got, ["one", "two", "three"], "cut every {step}");
            assert_eq!(lines.status, Some(200));
        }
    }
}
