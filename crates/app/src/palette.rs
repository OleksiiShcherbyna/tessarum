//! The command palette: one list of everything you can do, narrowed by typing.

use term_ui::Command;

/// What choosing an item does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Builtin(Command),
    Profile(String),
    /// Paste the selection into this agent pane.
    ToAgent(u64),
    /// Start this agent (by id) in the active SSH pane.
    AgentHere(String),
    /// An agent in its own copy of the project: the agent's id.
    AgentCopy(String),
    /// The agent that does a task on the server, one command at a time.
    ServerAgent,
    AskAi,
    AskAiQuestion,
    Welcome,
    /// From the light look to the dark one, or back.
    ToggleLook,
    ServerCheck,
    /// Run the saved command with this number in the pane in front.
    Quick(usize),
    /// Look for words in every tab.
    FindEverywhere,
    ReadAloud,
    StopReading,
    AiExplain,
    /// Show this pane.
    GoTo(term_ui::workspace::PaneId),
    /// Put this earlier command on the line, without running it.
    Recall(String),
    AiFix,
    Plugin {
        plugin: usize,
        command: String,
    },
}

/// One line in the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub hint: String,
    pub action: Action,
}

/// How well `query` matches `text`: `None` when its letters do not appear in order. Higher is
/// better: runs of consecutive letters and matches at the start of a word score more, and shorter
/// texts win ties. Case is ignored.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0;
    let mut at = 0;
    let mut previous: Option<usize> = None;
    for qc in q {
        let found = (at..t.len()).find(|&i| t[i] == qc)?;
        score += 10;
        if previous.is_some_and(|p| p + 1 == found) {
            score += 15;
        }
        if found == 0 || !t[found - 1].is_alphanumeric() {
            score += 12;
        }
        previous = Some(found);
        at = found + 1;
    }
    Some(score * 10 - t.len() as i32)
}

/// Indexes of the items that match, best first (original order for equal scores).
pub fn filter(items: &[Item], query: &str) -> Vec<usize> {
    let mut scored: Vec<(i32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let by_title = fuzzy(query, &it.title);
            let by_hint = fuzzy(query, &it.hint).map(|s| s - 50);
            by_title.max(by_hint).map(|s| (s, i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, hint: &str) -> Item {
        Item {
            title: title.into(),
            hint: hint.into(),
            action: Action::Builtin(Command::NewTab),
        }
    }

    #[test]
    fn letters_must_appear_in_order() {
        assert!(fuzzy("nt", "New tab").is_some());
        assert!(fuzzy("tn", "New tab").is_none());
        assert!(fuzzy("", "anything").is_some());
        assert!(fuzzy("xyz", "New tab").is_none());
        assert!(fuzzy("NEW", "new tab").is_some());
    }

    #[test]
    fn word_starts_and_runs_rank_higher() {
        let a = fuzzy("ct", "Close tab").expect("match");
        let b = fuzzy("ct", "Reconnect").expect("match");
        assert!(a > b, "{a} {b}");
        assert!(
            fuzzy("tab", "New tab").expect("m")
                > fuzzy("tab", "Settings tabs and more").expect("m") - 1000
        );
    }

    #[test]
    fn filtering_orders_by_relevance_and_searches_hints_too() {
        let items = vec![
            item("Open settings", "settings"),
            item("New tab", "tab.new"),
            item("Reopen closed tab", "tab.reopen"),
            item("Clear screen", "clear"),
        ];
        let r = filter(&items, "tab");
        assert_eq!(items[r[0]].title, "New tab");
        assert!(r.contains(&2) && !r.contains(&3));
        assert_eq!(filter(&items, "").len(), 4);
        assert_eq!(filter(&items, "tab.reo"), vec![2]);
        assert!(filter(&items, "qqq").is_empty());
    }
}
