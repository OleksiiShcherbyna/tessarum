//! A text selection over the terminal grid, in coordinates that stay put while the view scrolls.

/// A point: `line` 0 is the top of the live screen, history is negative.
pub type Point = (i32, usize);

/// What a drag selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Characters.
    Simple,
    /// Whole words (double click).
    Word,
    /// Whole lines (triple click).
    Line,
}

/// A selection from `anchor` to `head`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// Where the drag started.
    pub anchor: Point,
    /// Where the pointer is now.
    pub head: Point,
    /// Granularity.
    pub mode: Mode,
}

impl Selection {
    /// Start and end in reading order.
    pub fn ordered(&self) -> (Point, Point) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// True if the cell is inside the selection.
    pub fn contains(&self, line: i32, col: usize) -> bool {
        let (s, e) = self.ordered();
        (line, col) >= s && (line, col) <= e
    }

    /// True if nothing but a single cell is selected (a plain click).
    pub fn is_empty(&self) -> bool {
        self.mode == Mode::Simple && self.anchor == self.head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(a: Point, h: Point) -> Selection {
        Selection {
            anchor: a,
            head: h,
            mode: Mode::Simple,
        }
    }

    #[test]
    fn order_and_contains() {
        let s = sel((2, 5), (1, 3));
        assert_eq!(s.ordered(), ((1, 3), (2, 5)));
        assert!(s.contains(1, 3) && s.contains(2, 0) && s.contains(2, 5));
        assert!(!s.contains(1, 2) && !s.contains(2, 6) && !s.contains(0, 9));
    }

    #[test]
    fn click_is_empty() {
        assert!(sel((0, 0), (0, 0)).is_empty());
        assert!(!sel((0, 0), (0, 1)).is_empty());
    }
}
