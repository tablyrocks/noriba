//! Per-frame hit-test map (spec §4.1 / P3 Task 6). Rebuilt from scratch
//! at the end of every `App::render` call by threading a `&mut
//! HitTestMap` through `widget_tree::draw::walk_and_draw` — each
//! `draw_<node>` helper pushes the hit-testable rects it just painted.
//!
//! `query` walks entries in reverse push order so a child widget pushed
//! after its parent (the convention every draw helper follows) wins over
//! the parent when their rects overlap.

use noriba_gallery::primitives::{Rect, hit_test_rounded_rect};

use crate::widget_id::WidgetId;

// v0.4.8: dropped `Copy` — it carries a `WidgetId`, which is no longer
// `Copy` (see `WidgetId`'s doc comment).
#[derive(Debug, Clone)]
pub struct HitEntry {
    pub rect: Rect,
    pub radius_px: f32,
    pub widget: WidgetId,
}

#[derive(Debug, Clone, Default)]
pub struct HitTestMap {
    entries: Vec<HitEntry>,
}

impl HitTestMap {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn push(&mut self, rect: Rect, radius_px: f32, widget: WidgetId) {
        self.entries.push(HitEntry {
            rect,
            radius_px,
            widget,
        });
    }

    /// Reverse Z-order: the last-pushed (topmost / most specific) entry
    /// covering `(x, y)` wins.
    pub fn query(&self, x: f32, y: f32) -> Option<WidgetId> {
        self.entries
            .iter()
            .rev()
            .find(|entry| hit_test_rounded_rect(&entry.rect, entry.radius_px, (x, y)))
            .map(|entry| entry.widget.clone())
    }

    /// The rect of the topmost entry registered for `id`. Another widget may
    /// cover it, so this is not necessarily the rect a `query` would hit.
    pub fn rect_of(&self, id: &WidgetId) -> Option<Rect> {
        self.entries
            .iter()
            .rev()
            .find(|e| &e.widget == id)
            .map(|e| e.rect)
    }

    /// The rects of the entries pushed at or after index `start` (a `len()`
    /// taken before a pass), in push order. An iterator, so a caller that
    /// does not need them (Windows' overlay) allocates nothing.
    pub fn rects_from(&self, start: usize) -> impl Iterator<Item = Rect> + '_ {
        self.entries
            .get(start..)
            .unwrap_or_default()
            .iter()
            .map(|e| e.rect)
    }

    /// Push a copy of every entry of `other`, in its order.
    pub fn append(&mut self, other: &HitTestMap) {
        self.entries.extend(other.entries.iter().cloned());
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_map_is_empty() {
        let m = HitTestMap::new();
        assert_eq!(m.len(), 0);
        assert!(m.is_empty());
        assert_eq!(m.query(0.0, 0.0), None);
    }

    #[test]
    fn push_grows_len() {
        let mut m = HitTestMap::new();
        m.push(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0, WidgetId::Sidebar);
        assert_eq!(m.len(), 1);
        assert!(!m.is_empty());
    }

    #[test]
    fn rects_from_returns_the_entries_pushed_since_start() {
        let mut m = HitTestMap::new();
        m.push(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0, WidgetId::Sidebar);
        let start = m.len();
        m.push(Rect::new(5.0, 6.0, 7.0, 8.0), 0.0, WidgetId::MainTerminal);
        assert_eq!(
            m.rects_from(start).collect::<Vec<_>>(),
            vec![Rect::new(5.0, 6.0, 7.0, 8.0)]
        );
        assert_eq!(m.rects_from(m.len()).count(), 0);
        assert_eq!(m.rects_from(m.len() + 3).count(), 0);
    }
}
