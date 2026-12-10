//! Single-line, IME-aware text input primitive. Draw code (through
//! `noriba_render::Canvas`) and all pure logic compile on every target,
//! so unit tests run everywhere.

use std::ops::Range;

use crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, TruncateMode};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::{Bounds, Canvas, ClipShape};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// macOS Command (v0.5.0-mac.4). Never set on Windows.
    pub cmd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorDir {
    Left,
    Right,
    Home,
    End,
}

#[derive(Debug, Clone)]
pub struct CompositionSnapshot {
    pub text: String,
    pub attrs: Vec<u8>,
    pub cursor_wchar: usize,
}

pub trait CaretMetrics {
    fn char_advance_dip(&self, ch: char) -> f32;
    fn line_height_dip(&self) -> f32;
}

#[derive(Debug, Clone)]
pub struct TextField {
    pub rect: Rect,
    pub text: String,
    pub cursor_pos: usize,
    pub selection: Option<Range<usize>>,
    pub focused: bool,
    pub placeholder: String,
    pub ime: Option<CompositionSnapshot>,
    pub max_len: Option<usize>,
    /// A password-style field (v0.5.4 passcode): `text` is stored and
    /// edited as typed, but every char is measured and drawn as
    /// `MASK_CHAR`, and `copy` / `cut` hand nothing to the clipboard.
    /// An IME composition is still shown as typed until it commits.
    pub masked: bool,
    /// Set by an owner that shows a masked field in clear on purpose (the
    /// project dialog after Generate): a hash of the text shown. The owner puts
    /// `masked` back as soon as the text no longer hashes to it. The field
    /// itself never reads this.
    pub reveal_hash: Option<u64>,
    /// Horizontal scroll offset (DIP) applied to text/caret/selection
    /// drawing. Persistent across frames — mutating the caret does NOT
    /// automatically re-scroll; call `ensure_caret_visible(font)` from
    /// the caller after mutations to keep the caret in view. This is
    /// how standard single-line text inputs behave (caret can move
    /// freely inside the visible window without shifting the text).
    pub scroll_offset_dip: f32,
    /// The caret's blink phase: `false` hides the caret of a focused field
    /// (its border stays). Owners that blink it (the remote reply field)
    /// flip this per frame; everything else leaves the default `true`.
    pub caret_visible: bool,
}

impl TextField {
    /// Horizontal breathing room between the field's border and its
    /// text/caret content, on both sides.
    pub const INNER_PADDING_DIP: f32 = 12.0;

    /// What a masked field shows for each char of its text (U+2022).
    pub const MASK_CHAR: char = '•';

    /// The text as it is drawn: the raw text, or one `MASK_CHAR` per char
    /// when `masked`.
    pub fn display_text(&self) -> String {
        self.display_slice(0, self.text.len())
    }

    /// `text[lo..hi]` as drawn (see `display_text`); `lo` / `hi` are byte
    /// offsets into the raw text.
    fn display_slice(&self, lo: usize, hi: usize) -> String {
        let slice = &self.text[lo..hi];
        if self.masked {
            slice.chars().map(|_| Self::MASK_CHAR).collect()
        } else {
            slice.to_string()
        }
    }

    fn content_left_x(&self) -> f32 {
        self.rect.x + Self::INNER_PADDING_DIP
    }

    fn content_right_x(&self) -> f32 {
        self.rect.x + self.rect.width - Self::INNER_PADDING_DIP
    }

    pub fn new(rect: Rect, initial: &str) -> Self {
        Self {
            rect,
            text: initial.into(),
            cursor_pos: initial.len(),
            selection: None,
            focused: false,
            placeholder: String::new(),
            ime: None,
            max_len: Some(64),
            masked: false,
            reveal_hash: None,
            scroll_offset_dip: 0.0,
            caret_visible: true,
        }
    }

    pub fn insert_char(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        self.delete_selection_if_any();
        let s = c.to_string();
        if let Some(max) = self.max_len
            && self.text.chars().count() + 1 > max
        {
            return;
        }
        self.text.insert_str(self.cursor_pos, &s);
        self.cursor_pos += s.len();
    }

    pub fn delete_backward(&mut self) {
        if self.delete_selection_if_any() {
            return;
        }
        if self.cursor_pos == 0 {
            return;
        }
        let mut prev = self.cursor_pos - 1;
        while !self.text.is_char_boundary(prev) {
            prev -= 1;
        }
        self.text.replace_range(prev..self.cursor_pos, "");
        self.cursor_pos = prev;
    }

    pub fn delete_forward(&mut self) {
        if self.delete_selection_if_any() {
            return;
        }
        if self.cursor_pos >= self.text.len() {
            return;
        }
        let mut next = self.cursor_pos + 1;
        while next < self.text.len() && !self.text.is_char_boundary(next) {
            next += 1;
        }
        self.text.replace_range(self.cursor_pos..next, "");
    }

    fn delete_selection_if_any(&mut self) -> bool {
        if let Some(range) = self.selection.take() {
            let (lo, hi) = if range.start <= range.end {
                (range.start, range.end)
            } else {
                (range.end, range.start)
            };
            self.text.replace_range(lo..hi, "");
            self.cursor_pos = lo;
            true
        } else {
            false
        }
    }

    pub fn move_cursor(&mut self, dir: CursorDir, mods: KeyMods) {
        let old_pos = self.cursor_pos;
        let new_pos = match dir {
            CursorDir::Home => 0,
            CursorDir::End => self.text.len(),
            CursorDir::Left => {
                if self.cursor_pos == 0 {
                    0
                } else {
                    let mut p = self.cursor_pos - 1;
                    while !self.text.is_char_boundary(p) {
                        p -= 1;
                    }
                    p
                }
            }
            CursorDir::Right => {
                if self.cursor_pos >= self.text.len() {
                    self.text.len()
                } else {
                    let mut p = self.cursor_pos + 1;
                    while p < self.text.len() && !self.text.is_char_boundary(p) {
                        p += 1;
                    }
                    p
                }
            }
        };
        self.cursor_pos = new_pos;

        if mods.shift {
            match &mut self.selection {
                Some(range) => range.end = new_pos,
                None => self.selection = Some(old_pos..new_pos),
            }
        } else {
            self.selection = None;
        }
    }

    pub fn select_all(&mut self) {
        self.selection = Some(0..self.text.len());
    }

    pub fn cut(&mut self) -> Option<String> {
        if self.masked {
            return None;
        }
        let range = self.selection.clone()?;
        let (lo, hi) = if range.start <= range.end {
            (range.start, range.end)
        } else {
            (range.end, range.start)
        };
        let taken = self.text[lo..hi].to_string();
        self.text.replace_range(lo..hi, "");
        self.cursor_pos = lo;
        self.selection = None;
        Some(taken)
    }

    pub fn copy(&self) -> Option<String> {
        if self.masked {
            return None;
        }
        let range = self.selection.clone()?;
        let (lo, hi) = if range.start <= range.end {
            (range.start, range.end)
        } else {
            (range.end, range.start)
        };
        Some(self.text[lo..hi].to_string())
    }

    pub fn paste(&mut self, s: &str) {
        self.delete_selection_if_any();
        let cleaned: String = s
            .chars()
            .filter_map(|c| {
                if c == '\n' || c == '\r' {
                    Some(' ')
                } else if c.is_control() {
                    None
                } else {
                    Some(c)
                }
            })
            .collect();
        for c in cleaned.chars() {
            if let Some(max) = self.max_len
                && self.text.chars().count() >= max
            {
                break;
            }
            let s = c.to_string();
            self.text.insert_str(self.cursor_pos, &s);
            self.cursor_pos += s.len();
        }
    }

    pub fn on_composition_update(&mut self, cs: &CompositionSnapshot) {
        self.ime = Some(cs.clone());
    }

    pub fn on_composition_commit(&mut self, s: &str) {
        self.ime = None;
        if s.is_empty() {
            return;
        }
        self.delete_selection_if_any();
        self.text.insert_str(self.cursor_pos, s);
        self.cursor_pos += s.len();
    }

    pub fn on_composition_cancel(&mut self) {
        self.ime = None;
    }

    /// Unscrolled x-coordinate (DIP) `byte_offset` would occupy if the
    /// field never scrolled — i.e. `content_left_x()` plus the summed
    /// advance of every char before it.
    fn unscrolled_x_at_offset(&self, byte_offset: usize, font: &dyn CaretMetrics) -> f32 {
        let mut x = self.content_left_x();
        for ch in self.display_slice(0, byte_offset).chars() {
            x += font.char_advance_dip(ch);
        }
        x
    }

    /// Keep the caret inside the visible content area (Manual QA
    /// finding B8, standard-input follow-up).
    ///
    /// Behaviour matches native single-line text inputs: the caret may
    /// move freely *inside* the current visible window without shifting
    /// the text. Only when the caret would leave the window does the
    /// scroll advance (in either direction). Callers must invoke this
    /// after any mutation that changes `cursor_pos` or `text` —
    /// `App::apply_modal_key_action` and IME commit paths both do so.
    pub fn ensure_caret_visible(&mut self, font: &dyn CaretMetrics) {
        // Keep the caret CARET_TAIL_DIP inside the right edge so a
        // 1-dip caret painted exactly at content_right_x isn't erased
        // by the PushAxisAlignedClip boundary the draw path uses.
        const CARET_TAIL_DIP: f32 = 4.0;
        let caret_offset =
            self.unscrolled_x_at_offset(self.cursor_pos, font) - self.content_left_x();
        let visible_width = (self.content_right_x() - self.content_left_x()).max(0.0);
        if caret_offset < self.scroll_offset_dip {
            // Caret slipped off the left edge — scroll back so the caret
            // sits flush against the visible left.
            self.scroll_offset_dip = caret_offset.max(0.0);
        } else if caret_offset > self.scroll_offset_dip + visible_width - CARET_TAIL_DIP {
            self.scroll_offset_dip = (caret_offset - visible_width + CARET_TAIL_DIP).max(0.0);
        }
        // When text shrinks, avoid an unnecessary blank tail on the
        // right by clamping scroll to no more than "text end at right".
        let text_end = self.unscrolled_x_at_offset(self.text.len(), font) - self.content_left_x();
        let max_scroll = (text_end - visible_width + CARET_TAIL_DIP).max(0.0);
        if self.scroll_offset_dip > max_scroll {
            self.scroll_offset_dip = max_scroll;
        }
    }

    /// x-coordinate (DIP) the caret would occupy if placed at
    /// `byte_offset` into `self.text`, after applying the field's
    /// current horizontal scroll. Shared by `caret_x_dip` and
    /// `selection_rect_dip` so both agree on the same per-char advance
    /// math and the same scroll.
    fn x_at_offset(&self, byte_offset: usize, font: &dyn CaretMetrics) -> f32 {
        self.unscrolled_x_at_offset(byte_offset, font) - self.scroll_offset_dip
    }

    pub fn caret_x_dip(&self, font: &dyn CaretMetrics) -> f32 {
        self.x_at_offset(self.cursor_pos, font)
    }

    pub fn cursor_pixel_rect(&self, font: &dyn CaretMetrics) -> Rect {
        let x = self.caret_x_dip(font);
        let h = font.line_height_dip();
        Rect::new(x, self.rect.y + (self.rect.height - h) / 2.0, 1.0, h)
    }

    /// Highlight rect for the current selection, or `None` when nothing
    /// is selected. Order-independent — works whether the drag went
    /// left-to-right or right-to-left.
    pub fn selection_rect_dip(&self, font: &dyn CaretMetrics) -> Option<Rect> {
        let range = self.selection.clone()?;
        let (lo, hi) = if range.start <= range.end {
            (range.start, range.end)
        } else {
            (range.end, range.start)
        };
        let x0 = self.x_at_offset(lo, font);
        let x1 = self.x_at_offset(hi, font);
        let h = font.line_height_dip();
        Some(Rect::new(
            x0,
            self.rect.y + (self.rect.height - h) / 2.0,
            x1 - x0,
            h,
        ))
    }
}

/// Visual treatment for a run of composition wchars, resolved from
/// the raw `GCS_COMPATTR` byte. Duplicated (rather than shared with
/// `noriba_gui::composition` or `noriba-render`'s `OverlayStyle`) for
/// the same reason `noriba-render` gives for its own copy: each
/// medium maps attrs to its own drawing primitives, and this crate
/// stays free of a GUI-layer dependency. Keep the attr numbers in
/// sync with those two if IMM32 behavior is ever revisited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompRunStyle {
    /// attr 0 (ATTR_INPUT) and any unrecognized attr value — plain
    /// underline, the default IME preview look.
    Underline,
    /// attr 1 (ATTR_TARGET_CONVERTED) — reverse-video style highlight.
    Highlight,
    /// attr 3 (ATTR_TARGET_NOTCONVERTED / ATOK inline hint) — dimmed.
    Dimmed,
}

impl CompRunStyle {
    fn from_attr(attr: u8) -> Self {
        match attr {
            1 => Self::Highlight,
            3 => Self::Dimmed,
            _ => Self::Underline,
        }
    }
}

fn draw_comp_run(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    style: CompRunStyle,
    text: &str,
    rect: Rect,
) {
    if text.is_empty() {
        return;
    }
    if style == CompRunStyle::Highlight {
        RoundedRect {
            rect,
            radius: Radius::Full,
            fill: Some((palette.secondary_soft, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }
    let color = if style == CompRunStyle::Dimmed {
        palette.on_surface_variant
    } else {
        palette.on_surface
    };
    Text::new(rect, text.to_string(), TextStyle::BodyMd, color).draw(canvas, fonts);
    // Underline for Input/Unknown, matching the OS's default preview
    // look. Skipped for Highlight (the background already carries
    // the emphasis) and Dimmed (de-emphasis reads oddly underlined).
    if style == CompRunStyle::Underline {
        const THICKNESS: f32 = 1.0;
        RoundedRect {
            rect: Rect::new(rect.x, rect.bottom() - THICKNESS, rect.width, THICKNESS),
            radius: Radius::Full,
            fill: Some((palette.on_surface, 1.0)),
            stroke: None,
        }
        .draw(canvas);
    }
}

impl TextField {
    /// Draw the field: background + border, current text (or
    /// placeholder), selection highlight, inline IME composition
    /// overlay, and caret. `font` supplies the pure per-char advance
    /// math (Task 3) used for caret/selection positioning; `fonts` is
    /// the UI font set that actually paints glyphs.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        font: &dyn CaretMetrics,
    ) {
        // 1 + 2: background and border in one pass — RoundedRect
        // carries both a fill and a stroke, so there is no separate
        // "outline" primitive to reach for. Accent stroke when
        // focused, subtle outline otherwise.
        let (stroke_color, stroke_width) = if self.focused {
            (palette.primary, 2.0)
        } else {
            (palette.outline_variant, 1.0)
        };
        RoundedRect {
            rect: self.rect,
            radius: Radius::Sm,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: stroke_color,
                alpha: 1.0,
                width_px: stroke_width,
            }),
        }
        .draw(canvas);

        let line_h = font.line_height_dip();
        let text_y = self.rect.y + (self.rect.height - line_h) / 2.0;

        if self.text.is_empty() && !self.focused && !self.placeholder.is_empty() {
            // 3: placeholder, shown only while empty and unfocused.
            Text::new(
                Rect::new(
                    self.content_left_x(),
                    text_y,
                    (self.content_right_x() - self.content_left_x()).max(0.0),
                    line_h,
                ),
                self.placeholder.clone(),
                TextStyle::BodyMd,
                palette.on_surface_variant,
            )
            .draw(canvas, fonts);
        } else {
            // Selection/text/IME/caret can all sit outside the field
            // once scrolled (see `x_at_offset`) — clip everything
            // from here on to the content area so nothing paints
            // past the field's own border (Manual QA finding B8).
            let content_rect = Bounds {
                left: self.content_left_x(),
                top: self.rect.y,
                right: self.content_right_x(),
                bottom: self.rect.bottom(),
            };
            canvas.push_clip(ClipShape::Rect {
                bounds: content_rect,
                antialiased: true,
            });
            self.draw_content(canvas, fonts, palette, font, text_y, line_h);
            canvas.pop_clip();
        }
    }

    /// Selection highlight, text (split around the cursor so the IME
    /// composition overlay can be inserted between the two halves),
    /// and caret — everything the caller wraps in a clip to the
    /// field's content area.
    fn draw_content(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        font: &dyn CaretMetrics,
        text_y: f32,
        line_h: f32,
    ) {
        // 4: selection highlight, under the glyphs so they stay legible.
        if let Some(rect) = self.selection_rect_dip(font) {
            RoundedRect {
                rect,
                // Degenerate on a text-height-tall rect — same
                // "Radius::Full as a plain-rect substitute" trick
                // the sidebar divider uses; there is no
                // `Radius::None`.
                radius: Radius::Full,
                fill: Some((palette.primary_soft, 0.5)),
                stroke: None,
            }
            .draw(canvas);
        }

        let before = self.display_slice(0, self.cursor_pos);
        let after = self.display_slice(self.cursor_pos, self.text.len());
        if !before.is_empty() {
            // Give the text run the FULL text width — not just what's
            // currently visible — so its own `clip` does not truncate
            // mid-glyph when the field is scrolled. The outer
            // `ClipShape::Rect` push is what actually hides
            // anything painted past the field's inner edge.
            let before_width =
                self.unscrolled_x_at_offset(self.cursor_pos, font) - self.content_left_x();
            Text::new(
                Rect::new(self.x_at_offset(0, font), text_y, before_width, line_h),
                before,
                TextStyle::BodyMd,
                palette.on_surface,
            )
            // Live-edited content scrolls into view rather than
            // eliding to "…" mid-edit — the clip above is what keeps
            // it from bleeding past the field.
            .with_truncate(TruncateMode::None)
            .draw(canvas, fonts);
        }

        // 5: inline IME composition overlay, styled per GCS_COMPATTR run.
        let mut after_x = self.x_at_offset(self.cursor_pos, font);
        if self.ime.is_some() {
            after_x = self.draw_composition(canvas, fonts, palette, font, after_x);
        }

        if !after.is_empty() {
            let after_width = self.unscrolled_x_at_offset(self.text.len(), font)
                - self.unscrolled_x_at_offset(self.cursor_pos, font);
            Text::new(
                Rect::new(after_x, text_y, after_width, line_h),
                after,
                TextStyle::BodyMd,
                palette.on_surface,
            )
            .with_truncate(TruncateMode::None)
            .draw(canvas, fonts);
        }

        // 6: caret — a 1dip bar while focused, unless its owner put it
        // in the "off" blink phase (`caret_visible`); this method never
        // decides the phase on its own.
        if self.focused && self.caret_visible {
            RoundedRect {
                rect: Rect::new(self.caret_x_dip(font), text_y, 1.0, line_h),
                radius: Radius::Full,
                fill: Some((palette.on_surface, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
    }

    /// Draw the active IME composition starting at `start_x`,
    /// grouping consecutive same-attr wchars into runs so each run is
    /// one `Text::draw` call rather than one per char. Returns the x
    /// position immediately after the composition, i.e. where the
    /// remaining (post-cursor) field text resumes.
    fn draw_composition(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        font: &dyn CaretMetrics,
        start_x: f32,
    ) -> f32 {
        let ime = self
            .ime
            .as_ref()
            .expect("draw_composition only called when self.ime is Some");
        let line_h = font.line_height_dip();
        let text_y = self.rect.y + (self.rect.height - line_h) / 2.0;

        let mut x = start_x;
        // GCS_COMPATTR has one byte per UTF-16 code unit, not per
        // char — advance by `len_utf16()` so surrogate-pair scalars
        // (e.g. emoji) consume two attr bytes, matching IMM32.
        let mut wchar_index = 0usize;
        let mut run_style: Option<CompRunStyle> = None;
        let mut run_text = String::new();
        let mut run_x = start_x;
        let mut run_w = 0.0f32;

        for ch in ime.text.chars() {
            let attr = ime.attrs.get(wchar_index).copied().unwrap_or(0);
            let style = CompRunStyle::from_attr(attr);
            let w = font.char_advance_dip(ch);
            match run_style {
                Some(s) if s == style => {
                    run_text.push(ch);
                    run_w += w;
                }
                _ => {
                    if let Some(s) = run_style {
                        draw_comp_run(
                            canvas,
                            fonts,
                            palette,
                            s,
                            &run_text,
                            Rect::new(run_x, text_y, run_w, line_h),
                        );
                    }
                    run_style = Some(style);
                    run_x = x;
                    run_text.clear();
                    run_text.push(ch);
                    run_w = w;
                }
            }
            x += w;
            wchar_index += ch.len_utf16();
        }
        if let Some(s) = run_style {
            draw_comp_run(
                canvas,
                fonts,
                palette,
                s,
                &run_text,
                Rect::new(run_x, text_y, run_w, line_h),
            );
        }

        x
    }
}

/// `CaretMetrics` adapter over `UiFonts`, pinned to `TextStyle::BodyMd`
/// — the only style `TextField::draw` renders with (`draw_content` /
/// `draw_composition` above hardcode it for every `Text::new` call). A
/// newtype rather than `impl CaretMetrics for UiFonts` directly because
/// `UiFonts` itself serves every `TextStyle`, not just this one; wrapping
/// keeps that BodyMd assumption visible at the call site (`noriba-gui`'s
/// modal draw / input code) instead of silently baked into the font stack.
pub struct BodyMdCaretMetrics<'a>(pub &'a UiFonts);

impl CaretMetrics for BodyMdCaretMetrics<'_> {
    fn char_advance_dip(&self, ch: char) -> f32 {
        use crate::text_layout::TextMeasure;
        let mut buf = [0u8; 4];
        self.0.measure(TextStyle::BodyMd, ch.encode_utf8(&mut buf))
    }

    fn line_height_dip(&self) -> f32 {
        TextStyle::BodyMd.line_height_px()
    }
}

#[cfg(test)]
mod tests;
