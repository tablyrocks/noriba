//! OS-neutral font / text types and the `FontLoader` trait (spec §4.3).
//! Pure data plus one trait; compiled on every target.

use crate::{Bounds, Color};

/// Where a font's bytes come from: a bundled TTF (compiled in via
/// `include_bytes!`, looked up in the backend's in-memory collection) or
/// a system-installed family looked up by name.
#[derive(Debug, Clone, PartialEq)]
pub enum FontSource {
    Bundled(&'static str),
    System(String),
}

/// A font request: source + weight + size. Two descriptors that compare
/// equal resolve to the same `FontHandle` via `FontLoader::font` (D-T1).
#[derive(Debug, Clone, PartialEq)]
pub struct FontDescriptor {
    pub source: FontSource,
    pub weight: u16,
    pub size_dip: f32,
}

/// Opaque handle to a font resolved by a `FontLoader`. Issued by the
/// backend; `metrics()` reports the font actually resolved, which can
/// differ from the request if the backend fell back (D-T1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontHandle(pub u32);

/// Metrics of a resolved font, in DIPs (D-T6: `cell_width` / `cell_height`
/// / `baseline` come from measuring "M"; `ascent` / `descent` / `line_gap`
/// come from the resolved `IDWriteFont`'s design-unit metrics).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub baseline: f32,
    pub cell_width: f32,
    pub cell_height: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("font not found: {0}")]
    Missing(String),
    #[error("font backend error: {0}")]
    Backend(String),
    #[error("system font collection unsupported by this factory")]
    UnsupportedFactory,
    #[error("bundled fonts already registered")]
    AlreadyRegistered,
    #[error("unknown font handle: {0:?}")]
    UnknownHandle(FontHandle),
}

/// Loads and resolves fonts for a `Canvas` backend (spec §4.3).
pub trait FontLoader {
    /// Registers the bundled TTF bytes into a backend-owned in-memory
    /// collection (D-T7). Valid once per loader lifetime; a second call
    /// returns `FontError::AlreadyRegistered`.
    fn register_bundled(&self, ttf: &[&'static [u8]]) -> Result<(), FontError>;
    /// Resolves (and caches) a font for `desc`. Repeated calls with an
    /// equal descriptor return the same `FontHandle`.
    fn font(&self, desc: &FontDescriptor) -> Result<FontHandle, FontError>;
    /// Resolves a terminal (monospace) font by family name, falling back
    /// to the backend's default when `family` is not installed (D-T5).
    fn terminal_font(&self, family: &str, size_dip: f32) -> Result<FontHandle, FontError>;
    /// Metrics of the font actually resolved for `font`.
    fn metrics(&self, font: FontHandle) -> FontMetrics;
    /// Width of `text` in DIPs, including trailing whitespace.
    fn measure(&self, font: FontHandle, text: &str) -> Result<f32, FontError>;
    /// Names of all system-installed font families.
    fn system_families(&self) -> Result<Vec<String>, FontError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HAlign {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VAlign {
    Top,
    Center,
}

/// A single run of text to draw. Each flag maps 1:1 to a D2D `DrawText`
/// option (D-T4): `wrap` is `SetWordWrapping`, `clip` is
/// `D2D1_DRAW_TEXT_OPTIONS_CLIP`, `color_glyphs` is
/// `D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun<'a> {
    pub text: &'a str,
    pub font: FontHandle,
    pub bounds: Bounds,
    pub color: Color,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub wrap: bool,
    pub clip: bool,
    pub color_glyphs: bool,
}
