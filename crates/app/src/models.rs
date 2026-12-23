//! The models each one that answers in the chat offers, with their versions.
//!
//! A provider with an API key and Codex say themselves what they have, so those lists are
//! asked for and never go out of date. Claude Code has no way to ask, so its list is here.

use crate::chat::Backend;

/// One model: what is sent, and what the lists show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// Empty: whoever answers chooses.
    pub id: String,
    name: String,
}

impl Model {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }

    /// The choice left to the program or provider.
    pub fn default_choice() -> Self {
        Self::new("", "")
    }
}

impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.id.is_empty() {
            f.write_str(crate::i18n::tr("default"))
        } else {
            f.write_str(&self.name)
        }
    }
}

/// Named without "Claude": the list beside it already says who answers, and the name has to fit.
const CLAUDE: [(&str, &str); 4] = [
    ("claude-fable-5-2", "Fable 5.2"),
    ("claude-opus-5-6", "Opus 5.6"),
    ("claude-sonnet-5-6", "Sonnet 5.6"),
    ("claude-haiku-5-5", "Haiku 5.5"),
];

/// What is known without asking anybody over the network.
pub fn known(backend: Backend) -> Vec<Model> {
    match backend {
        Backend::Claude | Backend::Anthropic => CLAUDE
            .iter()
            .map(|(id, name)| Model::new(*id, *name))
            .collect(),
        Backend::Codex => codex_home()
            .and_then(|home| std::fs::read_to_string(home.join("models_cache.json")).ok())
            .map(|text| from_codex(&text))
            .unwrap_or_default(),
        Backend::OpenAi | Backend::OpenRouter => Vec::new(),
    }
}

/// Where Codex keeps its settings and the list of models it last fetched.
fn codex_home() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("CODEX_HOME") {
        return Some(dir.into());
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(std::path::PathBuf::from(home).join(".codex"))
}

/// The models Codex shows in its own list, in its order.
fn from_codex(text: &str) -> Vec<Model> {
    let json: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let mut listed: Vec<(i64, Model)> = json["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let id = m["slug"].as_str()?;
            let name = m["display_name"].as_str().unwrap_or(id);
            Some((m["priority"].as_i64().unwrap_or(0), Model::new(id, name)))
        })
        .collect();
    listed.sort_by_key(|(priority, _)| *priority);
    listed.into_iter().map(|(_, m)| m).collect()
}

/// A provider's answer to "which models do you have", as the lists show it.
pub fn from_provider(backend: Backend, json: &serde_json::Value) -> Vec<Model> {
    let mut all: Vec<(i64, Model)> = json["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            if backend == Backend::OpenAi && !talks(id) {
                return None;
            }
            let name = m["display_name"]
                .as_str()
                .or_else(|| m["name"].as_str())
                .unwrap_or(id);
            let name = name.strip_prefix("Claude ").unwrap_or(name);
            Some((m["created"].as_i64().unwrap_or(0), Model::new(id, name)))
        })
        .collect();
    match backend {
        // The newest first.
        Backend::OpenAi => all.sort_by_key(|(created, _)| std::cmp::Reverse(*created)),
        // Hundreds of them: by name, so one can be found.
        Backend::OpenRouter => all.sort_by(|a, b| a.1.name.cmp(&b.1.name)),
        // Anthropic sends the newest first already.
        _ => {}
    }
    all.into_iter().map(|(_, m)| m).collect()
}

/// Whether an OpenAI model is one for conversation: their list has voices, pictures and more.
fn talks(id: &str) -> bool {
    let family = id.starts_with("gpt-")
        || id
            .strip_prefix('o')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    family
        && ![
            "audio",
            "realtime",
            "transcribe",
            "tts",
            "image",
            "embedding",
            "moderation",
            "search",
            "instruct",
        ]
        .iter()
        .any(|other| id.contains(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_lists_what_it_shows_itself_in_its_order() {
        let cache = r#"{"models":[
            {"slug":"b","display_name":"B-2","visibility":"list","priority":4},
            {"slug":"hidden","visibility":"hide","priority":1},
            {"slug":"a","display_name":"A-1","visibility":"list","priority":2}]}"#;
        assert_eq!(
            from_codex(cache),
            [Model::new("a", "A-1"), Model::new("b", "B-2")]
        );
        assert!(from_codex("not json").is_empty());
    }

    #[test]
    fn only_openai_models_that_talk_are_offered_the_newest_first() {
        let json = serde_json::json!({"data": [
            {"id": "gpt-old", "created": 1},
            {"id": "gpt-new-audio", "created": 9},
            {"id": "text-embedding-3", "created": 8},
            {"id": "o3", "created": 5},
        ]});
        let ids: Vec<String> = from_provider(Backend::OpenAi, &json)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["o3", "gpt-old"]);
    }

    #[test]
    fn every_claude_model_is_named_with_its_version() {
        for model in known(Backend::Claude) {
            assert!(
                model.to_string().contains(|c: char| c.is_ascii_digit()),
                "{model}"
            );
        }
    }
}
