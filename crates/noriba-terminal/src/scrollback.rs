use crate::Cell;
use std::collections::VecDeque;

pub struct Scrollback {
    rows: VecDeque<Vec<Cell>>,
    capacity: usize,
}

impl Scrollback {
    pub fn new(capacity: usize) -> Self {
        Self {
            rows: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn push(&mut self, row: Vec<Cell>) {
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

    pub fn get(&self, index_from_bottom: usize) -> Option<&[Cell]> {
        let n = self.rows.len();
        if index_from_bottom >= n {
            return None;
        }
        self.rows
            .get(n - 1 - index_from_bottom)
            .map(|v| v.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cell;

    fn row_of(ch: char, n: usize) -> Vec<Cell> {
        (0..n).map(|_| Cell::new(ch)).collect()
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
        assert_eq!(s.get(0).unwrap()[0].ch, 'c');
        assert_eq!(s.get(1).unwrap()[0].ch, 'b');
    }

    #[test]
    fn get_returns_none_when_out_of_range() {
        let mut s = Scrollback::new(3);
        s.push(row_of('a', 1));
        assert!(s.get(1).is_none());
    }
}
