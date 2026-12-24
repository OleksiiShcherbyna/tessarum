//! Defines the Row type which makes up lines in the grid.

use std::cmp::{max, min};
use std::ops::{Index, IndexMut, Range, RangeFrom, RangeFull, RangeTo, RangeToInclusive};
use std::{ptr, slice};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::grid::{GridCell, Packed, Text};
use crate::index::Column;
use crate::term::cell::ResetDiscriminant;

/// A row in the grid.
#[derive(Default, Clone, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Row<T> {
    inner: Vec<T>,

    /// A line of the history is kept packed when it can be: a byte or two a cell instead of 24;
    /// `inner` is empty then. Reading a cell gives a shared one from a table; writing, or asking
    /// for a slice of cells, turns the row back into ordinary cells first.
    text: Option<Box<Packed>>,

    /// Maximum number of occupied entries.
    ///
    /// This is the upper bound on the number of elements in the row, which have been modified
    /// since the last reset. All cells after this point are guaranteed to be equal.
    pub(crate) occ: usize,
}

impl<T: PartialEq> PartialEq for Row<T> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner && self.text == other.text
    }
}

impl<T: GridCell> Row<T> {
    /// Create a new terminal row.
    ///
    /// Ideally the `template` should be `Copy` in all performance sensitive scenarios.
    pub fn new(columns: usize) -> Row<T> {
        debug_assert!(columns >= 1);

        let mut inner: Vec<T> = Vec::with_capacity(columns);

        // This is a slightly optimized version of `std::vec::Vec::resize`.
        unsafe {
            let mut ptr = inner.as_mut_ptr();

            for _ in 1..columns {
                ptr::write(ptr, T::default());
                ptr = ptr.offset(1);
            }
            ptr::write(ptr, T::default());

            inner.set_len(columns);
        }

        Row {
            inner,
            text: None,
            occ: 0,
        }
    }

    /// Increase the number of columns in the row.
    #[inline]
    pub fn grow(&mut self, columns: usize)
    where
        T: GridCell,
    {
        self.materialize();
        if self.inner.len() >= columns {
            return;
        }

        // The new cells are untouched ones; the old ones, whatever they hold, now count as used,
        // so "every cell after `occ` is equal" stays true.
        self.occ = self.occ.max(self.inner.len());
        self.inner.resize_with(columns, T::default);
    }

    /// Reduce the number of columns in the row.
    ///
    /// This will return all non-empty cells that were removed.
    pub fn shrink(&mut self, columns: usize) -> Option<Vec<T>>
    where
        T: GridCell,
    {
        self.materialize();
        if self.inner.len() <= columns {
            return None;
        }

        // Split off cells for a new row.
        let mut new_row = self.inner.split_off(columns);
        let index = new_row
            .iter()
            .rposition(|c| !c.is_empty())
            .map_or(0, |i| i + 1);
        new_row.truncate(index);

        self.occ = min(self.occ, columns);

        if new_row.is_empty() {
            None
        } else {
            Some(new_row)
        }
    }

    /// Reset all cells in the row to the `template` cell.
    #[inline]
    pub fn reset<D>(&mut self, template: &T)
    where
        T: ResetDiscriminant<D> + GridCell,
        D: PartialEq,
    {
        self.materialize();
        debug_assert!(!self.inner.is_empty());

        // Mark all cells as dirty if template cell changed.
        let len = self.inner.len();
        if self.inner[len - 1].discriminant() != template.discriminant() {
            self.occ = len;
        }

        // Reset every dirty cell in the row.
        for item in &mut self.inner[0..self.occ] {
            item.reset(template);
        }

        self.occ = 0;
    }
}

impl<T: GridCell + Clone + Default> Row<T> {
    /// A short line must not keep the buffer of the long line that was there before: memory
    /// would not be saved, and every new line would be written into a big cold block.
    #[inline]
    fn trim_capacity(v: &mut Vec<T>) {
        if v.capacity() > v.len() * 2 + 32 {
            v.shrink_to(v.len() + 8);
        }
    }

    /// `top` is a blank row that has just left the screen for the history and `bottom` has
    /// opened at the bottom: `bottom` gets the blank full buffer, `top` becomes the line that
    /// `fill` puts into the buffer that `bottom` had.
    #[inline]
    pub fn hand_over_and_fill(
        top: &mut Row<T>,
        bottom: &mut Row<T>,
        columns: usize,
        fill: impl FnOnce(&mut Vec<T>),
    ) {
        if top.inner.len() != columns {
            top.grow(columns);
        }
        std::mem::swap(&mut top.inner, &mut bottom.inner);
        bottom.text = None;
        bottom.occ = 0;
        top.text = None;
        top.inner.clear();
        fill(&mut top.inner);
        top.occ = top.inner.len();
        Self::trim_capacity(&mut top.inner);
    }

    /// Like [`hand_over_and_fill`](Self::hand_over_and_fill), for a line given as its text.
    #[inline]
    pub(crate) fn hand_over_text(
        top: &mut Row<T>,
        bottom: &mut Row<T>,
        columns: usize,
        text: Text<'_>,
        runs: &[(u16, u16)],
    ) {
        if top.inner.len() != columns {
            top.grow(columns);
        }
        std::mem::swap(&mut top.inner, &mut bottom.inner);
        // With a full history `bottom` is the oldest line: its buffers take the new one.
        let mut line = bottom.text.take().unwrap_or_default();
        line.fill(text, runs);
        bottom.occ = 0;
        // What `bottom` had (a small buffer, or nothing) is not needed any more.
        top.inner = Vec::new();
        top.occ = line.len();
        top.text = Some(line);
    }

    /// The cells packed into the buffers of `spare`, which stays if they cannot be.
    fn pack(cells: &[T], spare: &mut Option<Box<Packed>>) -> Option<Box<Packed>> {
        let mut line = spare.take().unwrap_or_default();
        if T::pack_into(cells, &mut line) {
            Some(line)
        } else {
            *spare = Some(line);
            None
        }
    }

    #[cfg(test)]
    pub fn reset_for_test(&mut self) {
        for c in &mut self.inner {
            *c = T::default();
        }
        self.occ = 0;
    }

    /// `top` has just left the screen for the history and `bottom` has opened at the bottom.
    /// `top` gives its cells to `bottom` and keeps a copy of the part that holds something, if it
    /// has no more than a part. A row with a full line is left alone, and `bottom` gets full
    /// size either way.
    #[inline]
    pub fn swap_in_compact(top: &mut Row<T>, bottom: &mut Row<T>, columns: usize) {
        let mut spare = bottom.text.take();
        let len = top.inner.len();
        // Every cell after `occ` equals the last one; the last one must be untouched.
        let hi = top.occ.min(len);
        // A line that is full, or filled to its end with a background colour, is worth moving only
        // when it packs: then all of it is kept.
        let full = len == columns && (hi == len || !top.inner[len - 1].is_blank());
        let packed = if full {
            Self::pack(&top.inner, &mut spare)
        } else {
            None
        };
        if let Some(line) = packed {
            std::mem::swap(&mut top.inner, &mut bottom.inner);
            std::mem::swap(&mut top.occ, &mut bottom.occ);
            top.inner = Vec::new();
            top.occ = line.len();
            top.text = Some(line);
            return;
        }
        if len != columns || (hi < len && !top.inner[len - 1].is_blank()) || hi == len {
            // Nothing to save (or not sure): both rows stay as they are, bottom at full size.
            if bottom.inner.len() < columns {
                bottom.grow(columns);
            }
            return;
        }
        let used = top.inner[..hi]
            .iter()
            .rposition(|c| !c.is_blank())
            .map_or(0, |i| i + 1);
        std::mem::swap(&mut top.inner, &mut bottom.inner);
        std::mem::swap(&mut top.occ, &mut bottom.occ);
        // `bottom` now has the full buffer with the old cells; `top` has the small old buffer.
        // A line that packs is kept that way only.
        if let Some(line) = Self::pack(&bottom.inner[..used], &mut spare) {
            top.inner = Vec::new();
            top.occ = used;
            top.text = Some(line);
            return;
        }
        top.inner.clear();
        T::extend_copy(&mut top.inner, &bottom.inner[..used]);
        top.occ = used;
        Self::trim_capacity(&mut top.inner);
    }
}

#[allow(clippy::len_without_is_empty)]
impl<T: GridCell> Row<T> {
    /// The length of a line kept packed in the default style, up to its last character.
    #[inline]
    pub(crate) fn plain_length(&self) -> Option<usize> {
        self.text.as_ref()?.plain_length()
    }

    /// Whether the line is kept packed, so that its cells cannot be taken as a slice.
    #[inline]
    pub fn is_packed(&self) -> bool {
        self.text.is_some()
    }

    /// Turns a line kept as plain text back into ordinary cells.
    #[cold]
    pub fn materialize(&mut self) {
        if let Some(text) = self.text.take() {
            self.inner = (0..text.len())
                .map(|i| T::packed_at(&text, i).clone())
                .collect();
            self.occ = self.inner.len();
        }
    }

    #[inline]
    pub fn from_vec(vec: Vec<T>, occ: usize) -> Row<T> {
        Row {
            inner: vec,
            text: None,
            occ,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        match &self.text {
            Some(t) => t.len(),
            None => self.inner.len(),
        }
    }

    /// Cells the row has room for without growing.
    pub fn capacity(&self) -> usize {
        match &self.text {
            // Two bytes a cell, counted in cells of the usual size.
            Some(t) => t.len() / 12,
            None => self.inner.capacity(),
        }
    }

    #[inline]
    pub fn last(&self) -> Option<&T> {
        match &self.text {
            Some(t) if !t.is_empty() => Some(T::packed_at(t, t.len() - 1)),
            Some(_) => None,
            None => self.inner.last(),
        }
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.materialize();
        self.occ = self.inner.len();
        self.inner.last_mut()
    }

    #[inline]
    pub fn append(&mut self, vec: &mut Vec<T>) {
        self.materialize();
        self.occ += vec.len();
        self.inner.append(vec);
    }

    #[inline]
    pub fn append_front(&mut self, mut vec: Vec<T>) {
        self.materialize();
        self.occ += vec.len();

        vec.append(&mut self.inner);
        self.inner = vec;
    }

    /// Check if all cells in the row are empty.
    #[inline]
    pub fn is_clear(&self) -> bool {
        if let Some(t) = &self.text {
            return (0..t.len()).all(|i| T::packed_at(t, i).is_empty());
        }
        self.inner.iter().all(GridCell::is_empty)
    }

    #[inline]
    pub fn front_split_off(&mut self, at: usize) -> Vec<T> {
        self.materialize();
        self.occ = self.occ.saturating_sub(at);

        let mut split = self.inner.split_off(at);
        std::mem::swap(&mut split, &mut self.inner);
        split
    }
}

impl<'a, T: GridCell> IntoIterator for &'a Row<T> {
    type IntoIter = slice::Iter<'a, T>;
    type Item = &'a T;

    #[inline]
    fn into_iter(self) -> slice::Iter<'a, T> {
        debug_assert!(
            self.text.is_none(),
            "cells of a text line cannot be iterated"
        );
        self.inner.iter()
    }
}

impl<'a, T: GridCell> IntoIterator for &'a mut Row<T> {
    type IntoIter = slice::IterMut<'a, T>;
    type Item = &'a mut T;

    #[inline]
    fn into_iter(self) -> slice::IterMut<'a, T> {
        self.materialize();
        self.occ = self.len();
        self.inner.iter_mut()
    }
}

impl<T: GridCell> Index<Column> for Row<T> {
    type Output = T;

    #[inline]
    fn index(&self, index: Column) -> &T {
        // A row of the history stores only its cells up to the last one with something in it.
        if let Some(text) = &self.text {
            return if index.0 < text.len() {
                T::packed_at(text, index.0)
            } else {
                T::blank()
            };
        }
        match self.inner.get(index.0) {
            Some(cell) => cell,
            None => T::blank(),
        }
    }
}

impl<T: GridCell> IndexMut<Column> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Column) -> &mut T {
        if self.text.is_some() {
            self.materialize();
        }
        self.occ = max(self.occ, *index + 1);
        if index.0 >= self.inner.len() {
            // A line of the history that stores fewer cells: the cell is made real.
            self.inner.resize_with(index.0 + 1, T::default);
        }
        &mut self.inner[index.0]
    }
}

impl<T: GridCell> Index<Range<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: Range<Column>) -> &[T] {
        debug_assert!(self.text.is_none(), "cells of a text line cannot be sliced");
        &self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T: GridCell> IndexMut<Range<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Range<Column>) -> &mut [T] {
        self.materialize();
        self.occ = max(self.occ, *index.end);
        &mut self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T: GridCell> Index<RangeTo<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeTo<Column>) -> &[T] {
        debug_assert!(self.text.is_none(), "cells of a text line cannot be sliced");
        &self.inner[..(index.end.0)]
    }
}

impl<T: GridCell> IndexMut<RangeTo<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeTo<Column>) -> &mut [T] {
        self.materialize();
        self.occ = max(self.occ, *index.end);
        &mut self.inner[..(index.end.0)]
    }
}

impl<T: GridCell> Index<RangeFrom<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeFrom<Column>) -> &[T] {
        debug_assert!(self.text.is_none(), "cells of a text line cannot be sliced");
        &self.inner[(index.start.0)..]
    }
}

impl<T: GridCell> IndexMut<RangeFrom<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeFrom<Column>) -> &mut [T] {
        self.materialize();
        self.occ = self.len();
        &mut self.inner[(index.start.0)..]
    }
}

impl<T: GridCell> Index<RangeFull> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, _: RangeFull) -> &[T] {
        debug_assert!(self.text.is_none(), "cells of a text line cannot be sliced");
        &self.inner[..]
    }
}

impl<T: GridCell> IndexMut<RangeFull> for Row<T> {
    #[inline]
    fn index_mut(&mut self, _: RangeFull) -> &mut [T] {
        self.materialize();
        self.occ = self.len();
        &mut self.inner[..]
    }
}

impl<T: GridCell> Index<RangeToInclusive<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeToInclusive<Column>) -> &[T] {
        debug_assert!(self.text.is_none(), "cells of a text line cannot be sliced");
        &self.inner[..=(index.end.0)]
    }
}

impl<T: GridCell> IndexMut<RangeToInclusive<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeToInclusive<Column>) -> &mut [T] {
        self.materialize();
        self.occ = max(self.occ, *index.end + 1);
        &mut self.inner[..=(index.end.0)]
    }
}
