use crate::grid::Row;
use std::collections::VecDeque;

/// Bounded history of rows that have scrolled off the top of the live grid.
/// Stores full [`Row`] values (not raw cell vectors) so the `wrapped` flag
/// survives the trip out of the live grid — `Terminal::resize`'s reflow
/// algorithm needs it to know which scrollback rows are continuations of a
/// logical line that started earlier in the buffer.
pub struct Scrollback {
    rows: VecDeque<Row>,
    capacity: usize,
}

impl Scrollback {
    pub fn new(capacity: usize) -> Self {
        Self {
            rows: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Push a row onto the newest end of the buffer. If the buffer is at
    /// capacity the oldest row is evicted first, so recent history always
    /// wins over ancient history.
    pub fn push(&mut self, row: Row) {
        if self.rows.len() == self.capacity {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Return the row `index_from_bottom` steps up from the newest row.
    /// `0` is the most recently pushed row, `len() - 1` is the oldest still
    /// in the buffer.
    pub fn get(&self, index_from_bottom: usize) -> Option<&Row> {
        let n = self.rows.len();
        if index_from_bottom >= n {
            return None;
        }
        self.rows.get(n - 1 - index_from_bottom)
    }

    /// Iterate from oldest to newest — the order `Terminal::resize` needs
    /// when collecting logical lines that may span scrollback and live grid.
    pub fn iter_oldest_first(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cell;

    fn row_of(ch: char, n: usize) -> Row {
        Row {
            cells: (0..n).map(|_| Cell::new(ch)).collect(),
            wrapped: false,
        }
    }

    fn wrapped_row_of(ch: char, n: usize) -> Row {
        Row {
            cells: (0..n).map(|_| Cell::new(ch)).collect(),
            wrapped: true,
        }
    }

    #[test]
    fn push_stores_rows_up_to_capacity() {
        let mut s = Scrollback::new(3);
        s.push(row_of('a', 2));
        s.push(row_of('b', 2));
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn push_beyond_capacity_evicts_oldest() {
        let mut s = Scrollback::new(2);
        s.push(row_of('a', 1));
        s.push(row_of('b', 1));
        s.push(row_of('c', 1));
        assert_eq!(s.len(), 2);
        assert_eq!(s.get(0).unwrap().cells[0].ch, 'c');
        assert_eq!(s.get(1).unwrap().cells[0].ch, 'b');
    }

    #[test]
    fn get_returns_none_when_out_of_range() {
        let mut s = Scrollback::new(3);
        s.push(row_of('a', 1));
        assert!(s.get(1).is_none());
    }

    #[test]
    fn push_preserves_wrapped_flag() {
        let mut s = Scrollback::new(3);
        s.push(wrapped_row_of('x', 2));
        s.push(row_of('y', 2));
        // Newest (index 0) is the unwrapped 'y' row; index 1 is the
        // wrapped 'x' row — the flag must survive the round-trip.
        assert!(!s.get(0).unwrap().wrapped);
        assert!(s.get(1).unwrap().wrapped);
    }

    #[test]
    fn iter_oldest_first_yields_in_push_order() {
        let mut s = Scrollback::new(4);
        s.push(row_of('a', 1));
        s.push(row_of('b', 1));
        s.push(row_of('c', 1));
        let chars: Vec<char> = s.iter_oldest_first().map(|r| r.cells[0].ch).collect();
        assert_eq!(chars, vec!['a', 'b', 'c']);
    }
}
