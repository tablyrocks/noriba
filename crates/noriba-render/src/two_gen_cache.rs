//! An OS-neutral two-generation cache: lookups hit `current`, then `previous`
//! (promoting a hit); when `current` fills up or its weight would exceed the
//! per-generation budget, `previous` is dropped and `current` becomes the new
//! `previous`. Both generations together can hold up to twice the budget.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

pub(crate) struct TwoGenCache<K, V> {
    current: HashMap<K, (V, u64)>,
    previous: HashMap<K, (V, u64)>,
    current_weight: u64,
    per_gen_capacity: usize,
    weight_budget: u64,
}

impl<K: Eq + Hash + Clone, V> TwoGenCache<K, V> {
    pub(crate) fn new(per_gen_capacity: usize, weight_budget: u64) -> Self {
        Self {
            current: HashMap::new(),
            previous: HashMap::new(),
            current_weight: 0,
            per_gen_capacity,
            weight_budget,
        }
    }

    /// Looks in current, then previous (promoting a previous hit into current).
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if self.current.contains_key(key) {
            return self.current.get(key).map(|(v, _)| v);
        }
        let (k, (v, w)) = self.previous.remove_entry(key)?;
        self.insert(k, v, w);
        self.current.get(key).map(|(v, _)| v)
    }

    /// Inserts into current; rotates generations (drops previous) when current is full
    /// or its weight would exceed the per-generation budget.
    pub(crate) fn insert(&mut self, key: K, value: V, weight: u64) {
        if let Some((_, old)) = self.current.remove(&key) {
            self.current_weight -= old;
        }
        // A stale copy in `previous` would otherwise be counted twice by `len`.
        self.previous.remove(&key);
        let full = self.current.len() >= self.per_gen_capacity;
        let over = self.current_weight.saturating_add(weight) > self.weight_budget;
        if !self.current.is_empty() && (full || over) {
            self.previous = std::mem::take(&mut self.current);
            self.current_weight = 0;
        }
        self.current_weight = self.current_weight.saturating_add(weight);
        self.current.insert(key, (value, weight));
    }

    pub(crate) fn clear(&mut self) {
        self.current.clear();
        self.previous.clear();
        self.current_weight = 0;
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.current.len() + self.previous.len()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_after_insert() {
        let mut c = TwoGenCache::new(2, 100);
        c.insert("a", 1, 1);
        assert_eq!(c.get("a"), Some(&1));
        assert_eq!(c.get("b"), None);
    }

    #[test]
    fn previous_generation_hit_is_promoted() {
        let mut c = TwoGenCache::new(2, 100);
        c.insert("a", 1, 1);
        c.insert("b", 2, 1);
        c.insert("c", 3, 1); // rotates: previous = {a, b}, current = {c}
        assert_eq!(c.get("a"), Some(&1)); // promoted into current
        c.insert("d", 4, 1); // current full ({c, a}) -> rotate again
        assert_eq!(c.get("a"), Some(&1));
        assert_eq!(c.get("b"), None);
    }

    #[test]
    fn rotation_drops_the_oldest_generation() {
        let mut c = TwoGenCache::new(2, 100);
        for (i, k) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
            c.insert(k, i, 1);
        }
        assert_eq!(c.get("a"), None);
        assert_eq!(c.get("b"), None);
        assert_eq!(c.get("c"), Some(&2));
        assert_eq!(c.get("e"), Some(&4));
    }

    #[test]
    fn weight_budget_forces_a_rotation() {
        let mut c = TwoGenCache::new(100, 10);
        c.insert("a", 1, 6);
        c.insert("b", 2, 6); // 12 > 10 -> first rotation
        c.insert("c", 3, 6); // second rotation drops "a"
        assert_eq!(c.get("a"), None);
        assert_eq!(c.get("b"), Some(&2));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn reinserting_a_previous_key_replaces_it() {
        let mut c = TwoGenCache::new(2, 100);
        c.insert("a", 1, 1);
        c.insert("b", 2, 1);
        c.insert("c", 3, 1); // rotates: previous = {a, b}, current = {c}
        c.insert("a", 4, 1); // no rotation; the old "a" must not linger
        assert_eq!(c.len(), 3);
        assert_eq!(c.get("a"), Some(&4));
        assert!(!c.is_empty());
    }

    #[test]
    fn clear_empties_both_generations() {
        let mut c = TwoGenCache::new(1, 100);
        c.insert("a", 1, 1);
        c.insert("b", 2, 1);
        assert_eq!(c.len(), 2);
        c.clear();
        assert_eq!(c.len(), 0);
        assert_eq!(c.get("a"), None);
        assert_eq!(c.get("b"), None);
    }
}
