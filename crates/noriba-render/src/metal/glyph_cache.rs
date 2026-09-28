//! Rasterized-text texture cache for `MetalCanvas::draw_text`.
//!
//! The terminal grid draws one glyph per call, so a frame of CJK or
//! 256-colour output can touch thousands of distinct keys. The cache is a
//! two-generation approximation of LRU: new and recently hit entries live
//! in `hot`; when `hot` reaches `capacity` it becomes `cold` (dropping the
//! previous `cold`), and a hit in `cold` promotes the entry back to `hot`.
//! The `capacity` most recently used keys are therefore always resident,
//! at most `2 × capacity` entries are held, and no overflow ever empties
//! the cache.
//!
//! Lookups borrow the text (`&str`) instead of building an owned key, so
//! a hit allocates nothing; the owned `Box<str>` is only created on insert.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use crate::text_api::{FontHandle, HAlign, VAlign};

/// Default per-generation entry budget.
pub const GLYPH_CACHE_CAPACITY: usize = 2048;

/// Everything besides the text that changes a rasterization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphParams {
    pub font: FontHandle,
    /// RGBA8 packed as `r | g << 8 | b << 16 | a << 24`.
    pub color: u32,
    pub width_px: u32,
    pub height_px: u32,
    /// `f32::to_bits` of the DPI scale the text was rasterized at.
    pub dpi_bits: u32,
    pub h_align: HAlign,
    pub v_align: VAlign,
}

/// Owned cache key.
#[derive(Clone, Debug)]
pub struct GlyphKey {
    pub text: Box<str>,
    pub params: GlyphParams,
}

/// Borrowed view shared by `GlyphKey` and the lookup-side `(&str, params)`
/// pair, so `HashMap::get` can be called without allocating a key.
trait KeyView {
    fn text(&self) -> &str;
    fn params(&self) -> &GlyphParams;
}

impl KeyView for GlyphKey {
    fn text(&self) -> &str {
        &self.text
    }
    fn params(&self) -> &GlyphParams {
        &self.params
    }
}

struct KeyRef<'a> {
    text: &'a str,
    params: &'a GlyphParams,
}

impl KeyView for KeyRef<'_> {
    fn text(&self) -> &str {
        self.text
    }
    fn params(&self) -> &GlyphParams {
        self.params
    }
}

impl Hash for dyn KeyView + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text().hash(state);
        self.params().hash(state);
    }
}

impl PartialEq for dyn KeyView + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text() && self.params() == other.params()
    }
}

impl Eq for dyn KeyView + '_ {}

// `Hash` / `Eq` of the owned key must agree with the borrowed view for
// `Borrow` lookups to be sound, so both delegate to it.
impl Hash for GlyphKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self as &dyn KeyView).hash(state);
    }
}

impl PartialEq for GlyphKey {
    fn eq(&self, other: &Self) -> bool {
        (self as &dyn KeyView) == (other as &dyn KeyView)
    }
}

impl Eq for GlyphKey {}

impl<'a> Borrow<dyn KeyView + 'a> for GlyphKey {
    fn borrow(&self) -> &(dyn KeyView + 'a) {
        self
    }
}

/// Two-generation cache from `(text, GlyphParams)` to `V`.
pub struct GenerationalCache<V> {
    hot: HashMap<GlyphKey, V>,
    cold: HashMap<GlyphKey, V>,
    capacity: usize,
}

impl<V> Default for GenerationalCache<V> {
    fn default() -> Self {
        Self::with_capacity(GLYPH_CACHE_CAPACITY)
    }
}

impl<V> GenerationalCache<V> {
    /// `capacity` entries per generation (clamped to at least 1).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            hot: HashMap::new(),
            cold: HashMap::new(),
            capacity: capacity.max(1),
        }
    }

    /// Resident entries across both generations.
    pub fn len(&self) -> usize {
        self.hot.len() + self.cold.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<V: Clone> GenerationalCache<V> {
    /// Looks up without allocating; a `cold` hit is promoted to `hot`.
    pub fn get(&mut self, text: &str, params: &GlyphParams) -> Option<V> {
        let query = KeyRef { text, params };
        let query: &dyn KeyView = &query;
        if let Some(v) = self.hot.get(query) {
            return Some(v.clone());
        }
        let (key, value) = self.cold.remove_entry(query)?;
        self.insert_owned(key, value.clone());
        Some(value)
    }

    pub fn insert(&mut self, text: &str, params: GlyphParams, value: V) {
        self.insert_owned(
            GlyphKey {
                text: text.into(),
                params,
            },
            value,
        );
    }

    fn insert_owned(&mut self, key: GlyphKey, value: V) {
        if self.hot.len() >= self.capacity && !self.hot.contains_key(&key) {
            self.cold = std::mem::take(&mut self.hot);
        }
        self.hot.insert(key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(dpi: f32) -> GlyphParams {
        GlyphParams {
            font: FontHandle(0),
            color: 0xffff_ffff,
            width_px: 10,
            height_px: 20,
            dpi_bits: dpi.to_bits(),
            h_align: HAlign::Leading,
            v_align: VAlign::Top,
        }
    }

    #[test]
    fn overflow_keeps_the_most_recent_capacity_entries() {
        let mut cache = GenerationalCache::with_capacity(4);
        for i in 0..10u32 {
            cache.insert(&i.to_string(), params(1.0), i);
        }
        for i in 6..10u32 {
            assert_eq!(cache.get(&i.to_string(), &params(1.0)), Some(i), "key {i}");
        }
        assert!(cache.len() >= 4 && cache.len() <= 8, "len {}", cache.len());
    }

    #[test]
    fn default_capacity_survives_more_than_2048_distinct_keys() {
        let mut cache = GenerationalCache::default();
        for i in 0..3000u32 {
            cache.insert(&i.to_string(), params(1.0), i);
        }
        assert!(cache.len() >= GLYPH_CACHE_CAPACITY);
        for i in (3000 - GLYPH_CACHE_CAPACITY as u32)..3000 {
            assert_eq!(cache.get(&i.to_string(), &params(1.0)), Some(i));
        }
    }

    #[test]
    fn cold_hit_is_promoted_and_survives_the_next_rotation() {
        let mut cache = GenerationalCache::with_capacity(2);
        cache.insert("a", params(1.0), 1);
        cache.insert("b", params(1.0), 2);
        // Rotation: {a, b} become cold.
        cache.insert("c", params(1.0), 3);
        assert_eq!(cache.get("a", &params(1.0)), Some(1));
        // Rotation: {c, a} become cold, b is dropped.
        cache.insert("d", params(1.0), 4);
        assert_eq!(cache.get("a", &params(1.0)), Some(1));
        assert_eq!(cache.get("b", &params(1.0)), None);
    }

    #[test]
    fn dpi_scale_is_part_of_the_key() {
        let mut cache = GenerationalCache::default();
        cache.insert("A", params(1.0), 1);
        assert_eq!(cache.get("A", &params(2.0)), None);
        cache.insert("A", params(2.0), 2);
        assert_eq!(cache.get("A", &params(1.0)), Some(1));
        assert_eq!(cache.get("A", &params(2.0)), Some(2));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn reinserting_a_hot_key_does_not_rotate() {
        let mut cache = GenerationalCache::with_capacity(2);
        cache.insert("a", params(1.0), 1);
        cache.insert("b", params(1.0), 2);
        cache.insert("b", params(1.0), 3);
        assert_eq!(cache.get("a", &params(1.0)), Some(1));
        assert_eq!(cache.get("b", &params(1.0)), Some(3));
        assert_eq!(cache.len(), 2);
    }
}
