//! What a screen reader is told about the window. The toolkit draws everything itself and says
//! nothing to the system, so the window is described here: its tabs, the lines of the terminal
//! with the cursor, and the question or notice on top of it.

use accesskit::{
    Live, Node, NodeId, Role, TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{activations, focused, show, watched};

/// What is on screen now, in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    /// The window's title.
    pub title: String,
    /// The tabs: name, and whether it is the one in front.
    pub tabs: Vec<(String, bool)>,
    /// The lines of the terminal in front.
    pub lines: Vec<String>,
    /// The cursor: line, and character in it.
    pub cursor: Option<(usize, usize)>,
    /// A question or a notice over the terminal, to be read out.
    pub says: Option<String>,
    /// The words on the rest of the window: buttons, settings, panels, answers.
    pub page: Vec<String>,
}

const WINDOW: NodeId = NodeId(0);
const TABS: NodeId = NodeId(1);
const TERMINAL: NodeId = NodeId(2);
const SAYS: NodeId = NodeId(3);
const PAGE: NodeId = NodeId(4);
const FIRST_WORDS: u64 = 1_000;
/// As many pieces of the window as are told; the runs of the terminal are numbered after them.
const MOST_WORDS: usize = 600;
const FIRST_TAB: u64 = 100;
const FIRST_RUN: u64 = 10_000;
/// The starts of words are counted in a byte, so a longer line is told in pieces.
const RUN: usize = 255;

/// The whole tree for `screen`.
pub fn tree(screen: &Screen) -> TreeUpdate {
    let mut nodes = Vec::new();
    let mut window = Node::new(Role::Window);
    window.set_label(screen.title.as_str());
    let mut children = vec![TABS, TERMINAL];

    let mut tabs = Node::new(Role::TabList);
    let mut tab_ids = Vec::new();
    for (i, (name, front)) in screen.tabs.iter().enumerate() {
        let id = NodeId(FIRST_TAB + i as u64);
        let mut tab = Node::new(Role::Tab);
        tab.set_label(name.as_str());
        tab.set_selected(*front);
        tab_ids.push(id);
        nodes.push((id, tab));
    }
    tabs.set_children(tab_ids);
    nodes.push((TABS, tabs));

    let mut runs = Vec::new();
    let mut caret = None;
    for (i, line) in screen.lines.iter().enumerate() {
        let chars: Vec<char> = line.chars().chain(['\n']).collect();
        let pieces = chars.len().div_ceil(RUN);
        for (p, piece) in chars.chunks(RUN).enumerate() {
            let id = NodeId(FIRST_RUN + runs.len() as u64);
            let mut run = Node::new(Role::TextRun);
            run.set_value(piece.iter().collect::<String>());
            run.set_character_lengths(piece.iter().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
            run.set_word_starts(word_starts(piece));
            if p > 0 {
                run.set_previous_on_line(NodeId(id.0 - 1));
            }
            if p + 1 < pieces {
                run.set_next_on_line(NodeId(id.0 + 1));
            }
            if let Some((row, col)) = screen.cursor
                && row == i
            {
                let col = col.min(chars.len() - 1);
                if col / RUN == p {
                    caret = Some(TextPosition {
                        node: id,
                        character_index: col % RUN,
                    });
                }
            }
            runs.push(id);
            nodes.push((id, run));
        }
    }
    let mut terminal = Node::new(Role::Terminal);
    terminal.set_label("Terminal");
    terminal.set_children(runs);
    if let Some(at) = caret {
        terminal.set_text_selection(TextSelection {
            anchor: at,
            focus: at,
        });
    }
    nodes.push((TERMINAL, terminal));

    if let Some(words) = &screen.says {
        let mut says = Node::new(Role::Label);
        says.set_value(words.as_str());
        says.set_live(Live::Assertive);
        nodes.push((SAYS, says));
        children.push(SAYS);
    }
    if !screen.page.is_empty() {
        let mut page = Node::new(Role::Group);
        page.set_label("Window");
        let mut ids = Vec::new();
        for (i, words) in screen.page.iter().take(MOST_WORDS).enumerate() {
            let id = NodeId(FIRST_WORDS + i as u64);
            let mut node = Node::new(Role::Label);
            node.set_value(words.as_str());
            ids.push(id);
            nodes.push((id, node));
        }
        page.set_children(ids);
        nodes.push((PAGE, page));
        children.push(PAGE);
    }
    window.set_children(children);
    nodes.push((WINDOW, window));

    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: TERMINAL,
    }
}

fn word_starts(piece: &[char]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut inside = false;
    for (i, c) in piece.iter().enumerate() {
        let word = !c.is_whitespace();
        if word && !inside {
            starts.push(i as u8);
        }
        inside = word;
    }
    starts
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    fn node(update: &TreeUpdate, id: NodeId) -> &Node {
        &update.nodes.iter().find(|(n, _)| *n == id).expect("node").1
    }

    #[test]
    fn the_lines_the_tabs_and_the_cursor_are_told() {
        let update = tree(&Screen {
            title: "Tessarum".into(),
            tabs: vec![("shell".into(), false), ("web-01".into(), true)],
            lines: vec!["$ ls  -la".into(), "ü".repeat(300)],
            cursor: Some((1, 260)),
            says: None,
            page: vec!["Settings".into(), "Theme".into()],
        });
        assert_eq!(node(&update, TABS).children().len(), 2);
        assert_eq!(node(&update, TERMINAL).children().len(), 3);
        let first = node(&update, NodeId(FIRST_RUN));
        assert_eq!(first.value(), Some("$ ls  -la\n"));
        assert_eq!(first.word_starts(), [0, 2, 6]);
        assert_eq!(
            node(&update, NodeId(FIRST_RUN + 1)).character_lengths()[0],
            2
        );
        let at = node(&update, TERMINAL)
            .text_selection()
            .expect("caret")
            .focus;
        assert_eq!(at.node, NodeId(FIRST_RUN + 2));
        assert_eq!(at.character_index, 5);
        assert!(update.nodes.iter().all(|(id, _)| *id != SAYS));
        assert_eq!(node(&update, PAGE).children().len(), 2);
        assert_eq!(
            node(&update, NodeId(FIRST_WORDS + 1)).value(),
            Some("Theme")
        );
    }
}
