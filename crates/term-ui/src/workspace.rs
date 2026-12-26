//! Tabs and split panes as plain data: no windows, no sessions, so every rule can be tested.
//!
//! A [`Workspace`] holds tabs; each [`Tab`] holds a tree of panes ([`Node`]). The application
//! maps pane ids to running sessions.

use serde::{Deserialize, Serialize};

/// Identifies a pane for the life of the workspace.
pub type PaneId = u64;
/// Identifies a tab for the life of the workspace.
pub type TabId = u64;

/// A rectangle in any unit (pixels or cells).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Builds a rectangle.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// How a split divides its space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Split {
    /// Panes side by side (a vertical divider).
    Columns,
    /// Panes stacked (a horizontal divider).
    Rows,
}

/// A direction for moving focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Towards the top.
    Up,
    /// Towards the bottom.
    Down,
    /// Towards the left.
    Left,
    /// Towards the right.
    Right,
}

/// The pane tree of one tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Node {
    /// One terminal.
    Pane(PaneId),
    /// Two children sharing the space; `ratio` is the first child's share.
    Split {
        /// Columns or rows.
        split: Split,
        /// First child's share of the space, kept within 0.1..=0.9.
        ratio: f32,
        /// Left or top child.
        first: Box<Node>,
        /// Right or bottom child.
        second: Box<Node>,
    },
}

/// A divider between two children, with the path to its split so it can be dragged.
#[derive(Debug, Clone, PartialEq)]
pub struct Divider {
    /// Child choices from the root (`false` = first, `true` = second) leading to the split.
    pub path: Vec<bool>,
    /// Orientation of the split this divider belongs to.
    pub split: Split,
    /// The line itself, `gap` thick.
    pub rect: Rect,
    /// The area the split occupies: dragging maps the pointer to a ratio within it.
    pub area: Rect,
}

const MIN_RATIO: f32 = 0.1;
const MAX_RATIO: f32 = 0.9;

impl Node {
    /// Pane ids in reading order.
    pub fn panes(&self) -> Vec<PaneId> {
        match self {
            Node::Pane(id) => vec![*id],
            Node::Split { first, second, .. } => {
                let mut v = first.panes();
                v.extend(second.panes());
                v
            }
        }
    }

    /// True if `id` is somewhere in the tree.
    pub fn contains(&self, id: PaneId) -> bool {
        self.panes().contains(&id)
    }

    /// Replaces pane `target` by a split holding it and `new`. Returns false if it is not here.
    pub fn split_pane(&mut self, target: PaneId, split: Split, new: PaneId) -> bool {
        match self {
            Node::Pane(id) if *id == target => {
                *self = Node::Split {
                    split,
                    ratio: 0.5,
                    first: Box::new(Node::Pane(target)),
                    second: Box::new(Node::Pane(new)),
                };
                true
            }
            Node::Pane(_) => false,
            Node::Split { first, second, .. } => {
                first.split_pane(target, split, new) || second.split_pane(target, split, new)
            }
        }
    }

    /// Removes pane `target`; its sibling takes the space. `None` means the tree is now empty.
    pub fn remove(self, target: PaneId) -> Option<Node> {
        match self {
            Node::Pane(id) if id == target => None,
            Node::Pane(_) => Some(self),
            Node::Split {
                split,
                ratio,
                first,
                second,
            } => match (first.remove(target), second.remove(target)) {
                (Some(a), Some(b)) => Some(Node::Split {
                    split,
                    ratio,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (a, b) => a.or(b),
            },
        }
    }

    /// Places every pane inside `area`, leaving `gap` between neighbours.
    pub fn layout(&self, area: Rect, gap: f32) -> Vec<(PaneId, Rect)> {
        match self {
            Node::Pane(id) => vec![(*id, area)],
            Node::Split {
                split,
                ratio,
                first,
                second,
            } => {
                let (a, _, b) = divide(area, *split, *ratio, gap);
                let mut v = first.layout(a, gap);
                v.extend(second.layout(b, gap));
                v
            }
        }
    }

    /// All dividers inside `area`.
    pub fn dividers(&self, area: Rect, gap: f32) -> Vec<Divider> {
        let mut out = Vec::new();
        self.collect_dividers(area, gap, &mut Vec::new(), &mut out);
        out
    }

    fn collect_dividers(&self, area: Rect, gap: f32, path: &mut Vec<bool>, out: &mut Vec<Divider>) {
        if let Node::Split {
            split,
            ratio,
            first,
            second,
        } = self
        {
            let (a, line, b) = divide(area, *split, *ratio, gap);
            out.push(Divider {
                path: path.clone(),
                split: *split,
                rect: line,
                area,
            });
            path.push(false);
            first.collect_dividers(a, gap, path, out);
            path.pop();
            path.push(true);
            second.collect_dividers(b, gap, path, out);
            path.pop();
        }
    }

    /// Moves the divider nearest to `pane` that can move in direction `dir` by `step` of its
    /// split. False when no split above the pane lies that way.
    pub fn nudge(&mut self, pane: PaneId, dir: Direction, step: f32) -> bool {
        let Node::Split {
            split,
            ratio,
            first,
            second,
        } = self
        else {
            return false;
        };
        let child = if first.contains(pane) {
            first
        } else if second.contains(pane) {
            second
        } else {
            return false;
        };
        // The innermost split that fits wins.
        if child.nudge(pane, dir, step) {
            return true;
        }
        let change = match (*split, dir) {
            (Split::Columns, Direction::Left) | (Split::Rows, Direction::Up) => -step,
            (Split::Columns, Direction::Right) | (Split::Rows, Direction::Down) => step,
            _ => return false,
        };
        *ratio = (*ratio + change).clamp(MIN_RATIO, MAX_RATIO);
        true
    }

    /// Sets the ratio of the split at `path`, clamped to a usable range.
    pub fn set_ratio(&mut self, path: &[bool], new_ratio: f32) -> bool {
        match (self, path.split_first()) {
            (Node::Split { ratio, .. }, None) => {
                *ratio = new_ratio.clamp(MIN_RATIO, MAX_RATIO);
                true
            }
            (Node::Split { first, second, .. }, Some((&second_child, rest))) => {
                if second_child {
                    second.set_ratio(rest, new_ratio)
                } else {
                    first.set_ratio(rest, new_ratio)
                }
            }
            (Node::Pane(_), _) => false,
        }
    }

    /// The pane next to `from` in `dir`, judged by where the panes sit inside `area`.
    pub fn neighbor(&self, from: PaneId, dir: Direction, area: Rect, gap: f32) -> Option<PaneId> {
        let rects = self.layout(area, gap);
        let me = rects.iter().find(|(id, _)| *id == from)?.1;
        let overlap = |a0: f32, a1: f32, b0: f32, b1: f32| (a1.min(b1) - a0.max(b0)).max(0.0);
        rects
            .iter()
            .filter(|(id, _)| *id != from)
            .filter_map(|(id, r)| {
                let (distance, shared) = match dir {
                    Direction::Left => (
                        me.x - r.right(),
                        overlap(me.y, me.bottom(), r.y, r.bottom()),
                    ),
                    Direction::Right => (
                        r.x - me.right(),
                        overlap(me.y, me.bottom(), r.y, r.bottom()),
                    ),
                    Direction::Up => (me.y - r.bottom(), overlap(me.x, me.right(), r.x, r.right())),
                    Direction::Down => {
                        (r.y - me.bottom(), overlap(me.x, me.right(), r.x, r.right()))
                    }
                };
                (distance >= -0.01 && shared > 0.0).then_some((*id, distance, shared))
            })
            .min_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
            })
            .map(|(id, _, _)| id)
    }
}

/// Splits `area` into first part, divider line and second part.
fn divide(area: Rect, split: Split, ratio: f32, gap: f32) -> (Rect, Rect, Rect) {
    let ratio = ratio.clamp(MIN_RATIO, MAX_RATIO);
    match split {
        Split::Columns => {
            let usable = (area.w - gap).max(0.0);
            let w1 = (usable * ratio).floor();
            let w2 = usable - w1;
            (
                Rect::new(area.x, area.y, w1, area.h),
                Rect::new(area.x + w1, area.y, gap, area.h),
                Rect::new(area.x + w1 + gap, area.y, w2, area.h),
            )
        }
        Split::Rows => {
            let usable = (area.h - gap).max(0.0);
            let h1 = (usable * ratio).floor();
            let h2 = usable - h1;
            (
                Rect::new(area.x, area.y, area.w, h1),
                Rect::new(area.x, area.y + h1, area.w, gap),
                Rect::new(area.x, area.y + h1 + gap, area.w, h2),
            )
        }
    }
}

/// One tab: a title and its panes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// Tab id.
    pub id: TabId,
    /// Shown title (a program may change it).
    pub title: String,
    /// The panes.
    pub root: Node,
    /// The pane that has focus.
    pub active: PaneId,
    /// A name the user gave; programs no longer change the title.
    #[serde(default)]
    pub custom_title: Option<String>,
    /// Pinned tabs have no close button and stay at the left.
    #[serde(default)]
    pub pinned: bool,
    /// Accent colour as `#rrggbb`, drawn as a bar under the tab.
    #[serde(default)]
    pub color: Option<String>,
}

impl Tab {
    /// The title to show: the user's name, else the program's.
    pub fn shown_title(&self) -> &str {
        self.custom_title.as_deref().unwrap_or(&self.title)
    }
}

/// What closing a pane did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// The pane went away; the tab goes on.
    Pane,
    /// It was the last pane: the tab closed too.
    Tab,
    /// That was the last tab: nothing is left.
    Workspace,
    /// No such pane.
    Unknown,
}

/// All tabs of a window.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
}

impl Workspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    fn fresh(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The tabs in order.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Index of the active tab.
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// The active tab, if any.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// The active tab, to change its pane tree (resizing a divider).
    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// The pane with focus in the active tab.
    pub fn active_pane(&self) -> Option<PaneId> {
        self.active_tab().map(|t| t.active)
    }

    /// Every pane in every tab.
    pub fn all_panes(&self) -> Vec<PaneId> {
        self.tabs.iter().flat_map(|t| t.root.panes()).collect()
    }

    /// Opens a new tab after the active one and makes it active.
    pub fn open_tab(&mut self, title: impl Into<String>) -> (TabId, PaneId) {
        let (tab, pane) = (self.fresh(), self.fresh());
        let at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(
            at,
            Tab {
                id: tab,
                title: title.into(),
                root: Node::Pane(pane),
                active: pane,
                pinned: false,
                color: None,
                custom_title: None,
            },
        );
        self.active = at;
        (tab, pane)
    }

    /// Splits the focused pane; the new pane gets focus.
    pub fn split_active(&mut self, split: Split) -> Option<PaneId> {
        let new = self.next_id + 1;
        let tab = self.tabs.get_mut(self.active)?;
        if tab.root.split_pane(tab.active, split, new) {
            self.next_id = new;
            tab.active = new;
            Some(new)
        } else {
            None
        }
    }

    /// Closes a pane anywhere; focus moves to a neighbour or the nearest tab.
    pub fn close_pane(&mut self, pane: PaneId) -> Closed {
        let Some(index) = self.tabs.iter().position(|t| t.root.contains(pane)) else {
            return Closed::Unknown;
        };
        let tab = self.tabs.remove(index);
        let order = tab.root.panes();
        match tab.root.clone().remove(pane) {
            Some(root) => {
                let remaining = root.panes();
                let was = order.iter().position(|p| *p == pane).unwrap_or(0);
                let active = if tab.active == pane {
                    remaining[was.saturating_sub(1).min(remaining.len() - 1)]
                } else {
                    tab.active
                };
                self.tabs.insert(
                    index,
                    Tab {
                        root,
                        active,
                        ..tab
                    },
                );
                Closed::Pane
            }
            None => {
                if self.tabs.is_empty() {
                    self.active = 0;
                    Closed::Workspace
                } else {
                    if index < self.active || self.active >= self.tabs.len() {
                        self.active = self.active.saturating_sub(1);
                    }
                    Closed::Tab
                }
            }
        }
    }

    /// Closes a tab and returns the panes that were in it.
    pub fn close_tab(&mut self, index: usize) -> Vec<PaneId> {
        if index >= self.tabs.len() {
            return Vec::new();
        }
        let tab = self.tabs.remove(index);
        if index < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        tab.root.panes()
    }

    /// Makes tab `index` active.
    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    /// Next tab, wrapping around.
    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    /// Previous tab, wrapping around.
    pub fn prev_tab(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    /// Pins or unpins tab `index`. Pinned tabs gather at the left.
    pub fn toggle_pin(&mut self, index: usize) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        tab.pinned = !tab.pinned;
        let id = tab.id;
        let was_active = self.tabs.get(self.active).map(|t| t.id);
        // Stable partition: pinned first, everything else keeps its order.
        self.tabs.sort_by_key(|t| !t.pinned);
        if let Some(a) = was_active.and_then(|a| self.tabs.iter().position(|t| t.id == a)) {
            self.active = a;
        }
        let _ = id;
    }

    /// Sets (or clears) the accent colour of tab `index`.
    pub fn set_tab_color(&mut self, index: usize, color: Option<String>) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.color = color;
        }
    }

    /// Moves a tab (drag and drop); the moved tab stays active if it was.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(id) = active_id {
            self.active = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        }
    }

    /// Focuses a pane, switching tab if needed.
    pub fn focus_pane(&mut self, pane: PaneId) {
        if let Some(i) = self.tabs.iter().position(|t| t.root.contains(pane)) {
            self.active = i;
            self.tabs[i].active = pane;
        }
    }

    /// Moves focus to the neighbouring pane within the active tab.
    pub fn focus_direction(&mut self, dir: Direction, area: Rect, gap: f32) -> bool {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return false;
        };
        match tab.root.neighbor(tab.active, dir, area, gap) {
            Some(p) => {
                tab.active = p;
                true
            }
            None => false,
        }
    }

    /// Cycles focus through the panes of the active tab.
    pub fn focus_next_pane(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let panes = tab.root.panes();
            if let Some(i) = panes.iter().position(|p| *p == tab.active) {
                tab.active = panes[(i + 1) % panes.len()];
            }
        }
    }

    /// Renames the tab holding `pane` when that pane is its focused one.
    pub fn set_title(&mut self, pane: PaneId, title: impl Into<String>) {
        if let Some(t) = self
            .tabs
            .iter_mut()
            .find(|t| t.active == pane && t.root.contains(pane))
        {
            t.title = title.into();
        }
    }

    /// Gives tab `index` a name of the user's choosing; empty text or `None` removes it.
    pub fn rename_tab(&mut self, index: usize, name: Option<String>) {
        if let Some(t) = self.tabs.get_mut(index) {
            t.custom_title = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        }
    }

    /// Writes the layout as TOML, for restoring after a restart.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Reads a layout saved by [`Workspace::to_toml`], rejecting anything inconsistent.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let ws: Workspace = toml::from_str(text).map_err(|e| e.to_string())?;
        ws.validate()?;
        Ok(ws)
    }

    fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for tab in &self.tabs {
            let panes = tab.root.panes();
            if !panes.contains(&tab.active) {
                return Err(format!("tab {} focuses a pane it does not have", tab.id));
            }
            for p in panes {
                if !seen.insert(p) {
                    return Err(format!("pane {p} appears twice"));
                }
                if p > self.next_id {
                    return Err(format!("pane {p} is newer than the workspace counter"));
                }
            }
        }
        if !self.tabs.is_empty() && self.active >= self.tabs.len() {
            return Err("active tab is out of range".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

    fn two_by_two() -> (Workspace, [PaneId; 4]) {
        let mut ws = Workspace::new();
        let (_, a) = ws.open_tab("t");
        let b = ws.split_active(Split::Columns).unwrap_or(0);
        ws.focus_pane(a);
        let c = ws.split_active(Split::Rows).unwrap_or(0);
        ws.focus_pane(b);
        let d = ws.split_active(Split::Rows).unwrap_or(0);
        (ws, [a, b, c, d])
    }

    #[test]
    fn the_keyboard_moves_the_nearest_divider_that_way() {
        let mut node = Node::Pane(1);
        node.split_pane(1, Split::Columns, 2);
        node.split_pane(2, Split::Rows, 3);
        // Pane 3 has no columns of its own: the outer divider moves.
        assert!(node.nudge(3, Direction::Left, 0.1));
        assert!(matches!(&node, Node::Split { ratio, .. } if (*ratio - 0.4).abs() < 1e-6));
        assert!(node.nudge(3, Direction::Down, 0.1));
        assert!(!node.nudge(1, Direction::Up, 0.1));
        assert!(!node.nudge(9, Direction::Left, 0.1));
    }

    #[test]
    fn split_and_layout_fill_the_area() {
        let (ws, [a, b, c, d]) = two_by_two();
        let tab = ws.active_tab().expect("tab");
        let rects = tab.root.layout(AREA, 4.0);
        assert_eq!(rects.len(), 4);
        let at = |id| rects.iter().find(|(p, _)| *p == id).expect("pane").1;
        assert!(at(a).x < at(b).x && at(a).y < at(c).y);
        assert!(at(c).x == at(a).x && at(d).x == at(b).x);
        for (_, r) in &rects {
            assert!(r.w > 0.0 && r.h > 0.0 && r.right() <= 1000.01 && r.bottom() <= 600.01);
        }
    }

    #[test]
    fn focus_moves_to_the_neighbour_in_each_direction() {
        let (mut ws, [a, b, c, d]) = two_by_two();
        ws.focus_pane(a);
        assert!(ws.focus_direction(Direction::Right, AREA, 4.0));
        assert_eq!(ws.active_pane(), Some(b));
        assert!(ws.focus_direction(Direction::Down, AREA, 4.0));
        assert_eq!(ws.active_pane(), Some(d));
        assert!(ws.focus_direction(Direction::Left, AREA, 4.0));
        assert_eq!(ws.active_pane(), Some(c));
        assert!(ws.focus_direction(Direction::Up, AREA, 4.0));
        assert_eq!(ws.active_pane(), Some(a));
        assert!(!ws.focus_direction(Direction::Up, AREA, 4.0));
        assert!(!ws.focus_direction(Direction::Left, AREA, 4.0));
    }

    #[test]
    fn closing_panes_collapses_splits_and_moves_focus() {
        let (mut ws, [a, b, c, d]) = two_by_two();
        ws.focus_pane(d);
        assert_eq!(ws.close_pane(d), Closed::Pane);
        assert_eq!(ws.active_pane(), Some(b));
        assert_eq!(ws.close_pane(b), Closed::Pane);
        assert_eq!(ws.active_tab().expect("tab").root.panes(), vec![a, c]);
        assert_eq!(ws.close_pane(a), Closed::Pane);
        assert_eq!(ws.close_pane(c), Closed::Workspace);
        assert_eq!(ws.close_pane(c), Closed::Unknown);
        assert!(ws.tabs().is_empty());
    }

    #[test]
    fn tabs_open_after_active_and_navigate() {
        let mut ws = Workspace::new();
        ws.open_tab("one");
        ws.open_tab("two");
        ws.activate(0);
        ws.open_tab("mid");
        let titles: Vec<_> = ws.tabs().iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["one", "mid", "two"]);
        assert_eq!(ws.active_index(), 1);
        ws.next_tab();
        ws.next_tab();
        assert_eq!(ws.active_index(), 0);
        ws.prev_tab();
        assert_eq!(ws.active_index(), 2);
    }

    #[test]
    fn closing_a_tab_keeps_a_sensible_active_tab() {
        let mut ws = Workspace::new();
        for t in ["a", "b", "c"] {
            ws.open_tab(t);
        }
        assert_eq!(ws.active_index(), 2);
        assert_eq!(ws.close_tab(2).len(), 1);
        assert_eq!(ws.active_index(), 1);
        ws.activate(1);
        ws.close_tab(0);
        assert_eq!(ws.active_tab().expect("tab").title, "b");
        assert!(ws.close_tab(9).is_empty());
    }

    #[test]
    fn dragging_a_tab_keeps_the_active_one_active() {
        let mut ws = Workspace::new();
        for t in ["a", "b", "c"] {
            ws.open_tab(t);
        }
        ws.activate(0);
        ws.move_tab(0, 2);
        let titles: Vec<_> = ws.tabs().iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["b", "c", "a"]);
        assert_eq!(ws.active_tab().expect("tab").title, "a");
        ws.move_tab(5, 0);
        assert_eq!(ws.tabs().len(), 3);
    }

    #[test]
    fn dividers_resize_and_clamp() {
        let (mut ws, _) = two_by_two();
        let tab = ws.active_tab().expect("tab").clone();
        let dividers = tab.root.dividers(AREA, 4.0);
        assert_eq!(dividers.len(), 3);
        let root = &dividers[0];
        assert!(root.path.is_empty() && root.split == Split::Columns);
        let mut node = tab.root.clone();
        assert!(node.set_ratio(&[], 0.25));
        let w = node.layout(AREA, 4.0)[0].1.w;
        assert!((w - 249.0).abs() < 2.0, "{w}");
        assert!(node.set_ratio(&[], 5.0));
        assert!(matches!(&node, Node::Split { ratio, .. } if (*ratio - 0.9).abs() < 1e-6));
        assert!(!node.set_ratio(&[true, true, true], 0.5));
        let _ = &mut ws;
    }

    #[test]
    fn layout_survives_a_save_and_load() {
        let (ws, _) = two_by_two();
        let text = ws.to_toml().expect("serialize");
        assert_eq!(Workspace::from_toml(&text).expect("load"), ws);
    }

    #[test]
    fn a_damaged_layout_is_rejected() {
        let (ws, _) = two_by_two();
        let text = ws.to_toml().expect("serialize");
        assert!(Workspace::from_toml("not toml {{").is_err());
        // The window's active tab out of range.
        let bad = text.replacen("active = ", "active = 9", 1);
        assert!(
            Workspace::from_toml(&bad).is_err(),
            "bad tab index accepted"
        );
        // A tab focusing a pane it does not have (second `active` line is the tab's).
        let bad = text.replacen("\nactive = ", "\nactive = 9", 2);
        assert!(
            Workspace::from_toml(&bad).is_err(),
            "bad pane focus accepted"
        );
        // Panes newer than the counter.
        let bad = text.replace("next_id = ", "next_id = 0 #");
        assert!(
            Workspace::from_toml(&bad).is_err(),
            "stale counter accepted"
        );
    }

    #[test]
    fn titles_follow_the_focused_pane_only() {
        let mut ws = Workspace::new();
        let (_, a) = ws.open_tab("x");
        let b = ws.split_active(Split::Columns).expect("split");
        ws.set_title(a, "ignored");
        assert_eq!(ws.active_tab().expect("tab").title, "x");
        ws.set_title(b, "vim");
        assert_eq!(ws.active_tab().expect("tab").title, "vim");
    }

    #[test]
    fn pinning_gathers_pinned_tabs_at_the_left_and_keeps_the_active_one() {
        let mut ws = Workspace::new();
        ws.open_tab("a");
        ws.open_tab("b");
        ws.open_tab("c");
        ws.activate(2);
        ws.toggle_pin(2);
        let titles: Vec<_> = ws.tabs().iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["c", "a", "b"]);
        assert_eq!(ws.active_index(), 0);
        ws.toggle_pin(0);
        assert!(ws.tabs().iter().all(|t| !t.pinned));
        ws.set_tab_color(1, Some("#44aa44".into()));
        assert_eq!(ws.tabs()[1].color.as_deref(), Some("#44aa44"));
        let back = Workspace::from_toml(&ws.to_toml().expect("toml")).expect("round trip");
        assert_eq!(back, ws);
    }

    #[test]
    fn a_name_given_by_the_user_wins_over_the_program_title() {
        let mut ws = Workspace::new();
        let (_, pane) = ws.open_tab("shell");
        ws.set_title(pane, "vim");
        assert_eq!(ws.tabs()[0].shown_title(), "vim");
        ws.rename_tab(0, Some("  build box ".into()));
        ws.set_title(pane, "htop");
        assert_eq!(ws.tabs()[0].shown_title(), "build box");
        ws.rename_tab(0, Some("   ".into()));
        assert_eq!(ws.tabs()[0].shown_title(), "htop");
        ws.rename_tab(0, Some("x".into()));
        let back = Workspace::from_toml(&ws.to_toml().expect("toml")).expect("round trip");
        assert_eq!(back.tabs()[0].shown_title(), "x");
    }
}
