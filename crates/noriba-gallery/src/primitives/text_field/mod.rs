//! Single-line, IME-aware text input primitive. Draw code lives in a
//! Windows-gated `impl` block later in this file (Task 4). All pure
//! logic is here so unit tests run on every target.

use std::ops::Range;

use crate::primitives::Rect;

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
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

pub trait FontMetrics {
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
    /// Horizontal scroll offset (DIP) applied to text/caret/selection
    /// drawing. Persistent across frames — mutating the caret does NOT
    /// automatically re-scroll; call `ensure_caret_visible(font)` from
    /// the caller after mutations to keep the caret in view. This is
    /// how standard single-line text inputs behave (caret can move
    /// freely inside the visible window without shifting the text).
    pub scroll_offset_dip: f32,
}

impl TextField {
    /// Horizontal breathing room between the field's border and its
    /// text/caret content, on both sides.
    pub const INNER_PADDING_DIP: f32 = 12.0;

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
            scroll_offset_dip: 0.0,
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
    fn unscrolled_x_at_offset(&self, byte_offset: usize, font: &dyn FontMetrics) -> f32 {
        let mut x = self.content_left_x();
        for ch in self.text[..byte_offset].chars() {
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
    pub fn ensure_caret_visible(&mut self, font: &dyn FontMetrics) {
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
    fn x_at_offset(&self, byte_offset: usize, font: &dyn FontMetrics) -> f32 {
        self.unscrolled_x_at_offset(byte_offset, font) - self.scroll_offset_dip
    }

    pub fn caret_x_dip(&self, font: &dyn FontMetrics) -> f32 {
        self.x_at_offset(self.cursor_pos, font)
    }

    pub fn cursor_pixel_rect(&self, font: &dyn FontMetrics) -> Rect {
        let x = self.caret_x_dip(font);
        let h = font.line_height_dip();
        Rect::new(x, self.rect.y + (self.rect.height - h) / 2.0, 1.0, h)
    }

    /// Highlight rect for the current selection, or `None` when nothing
    /// is selected. Order-independent — works whether the drag went
    /// left-to-right or right-to-left.
    pub fn selection_rect_dip(&self, font: &dyn FontMetrics) -> Option<Rect> {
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

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, RoundedRect, StrokeSpec, Text, TruncateMode};
    use crate::tokens::{Palette, Radius, TextStyle};
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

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
        ctx: &ID2D1DeviceContext,
        fonts: &FontLoader,
        palette: &Palette,
        style: CompRunStyle,
        text: &str,
        rect: Rect,
    ) -> Result<(), DrawError> {
        if text.is_empty() {
            return Ok(());
        }
        if style == CompRunStyle::Highlight {
            RoundedRect {
                rect,
                radius: Radius::Full,
                fill: Some((palette.secondary_sky_soft, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;
        }
        let color = if style == CompRunStyle::Dimmed {
            palette.on_surface_variant
        } else {
            palette.on_surface
        };
        Text::new(rect, text.to_string(), TextStyle::BodyMd, color).draw(ctx, fonts)?;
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
            .draw(ctx)?;
        }
        Ok(())
    }

    impl TextField {
        /// Draw the field: background + border, current text (or
        /// placeholder), selection highlight, inline IME composition
        /// overlay, and caret. `font` supplies the pure per-char advance
        /// math (Task 3) used for caret/selection positioning; `fonts` is
        /// the DirectWrite backend that actually paints glyphs.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            font: &dyn FontMetrics,
        ) -> Result<(), DrawError> {
            // 1 + 2: background and border in one pass — RoundedRect
            // carries both a fill and a stroke, so there is no separate
            // "outline" primitive to reach for. Accent stroke when
            // focused, subtle outline otherwise.
            let (stroke_color, stroke_width) = if self.focused {
                (palette.primary_teal, 2.0)
            } else {
                (palette.outline_variant, 1.0)
            };
            RoundedRect {
                rect: self.rect,
                radius: Radius::Sm,
                fill: Some((palette.surface_card, 1.0)),
                stroke: Some(StrokeSpec {
                    color: stroke_color,
                    alpha: 1.0,
                    width_px: stroke_width,
                }),
            }
            .draw(ctx)?;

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
                .draw(ctx, fonts)?;
            } else {
                // Selection/text/IME/caret can all sit outside the field
                // once scrolled (see `x_at_offset`) — clip everything
                // from here on to the content area so nothing paints
                // past the field's own border (Manual QA finding B8).
                let content_rect = D2D_RECT_F {
                    left: self.content_left_x(),
                    top: self.rect.y,
                    right: self.content_right_x(),
                    bottom: self.rect.bottom(),
                };
                unsafe {
                    ctx.PushAxisAlignedClip(&content_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
                };
                let result = self.draw_content(ctx, fonts, palette, font, text_y, line_h);
                unsafe { ctx.PopAxisAlignedClip() };
                result?;
            }

            Ok(())
        }

        /// Selection highlight, text (split around the cursor so the IME
        /// composition overlay can be inserted between the two halves),
        /// and caret — everything the caller wraps in a clip to the
        /// field's content area. Split out from `draw` only so that clip
        /// push/pop can wrap a single fallible call with `?`.
        fn draw_content(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            font: &dyn FontMetrics,
            text_y: f32,
            line_h: f32,
        ) -> Result<(), DrawError> {
            // 4: selection highlight, under the glyphs so they stay legible.
            if let Some(rect) = self.selection_rect_dip(font) {
                RoundedRect {
                    rect,
                    // Degenerate on a text-height-tall rect — same
                    // "Radius::Full as a plain-rect substitute" trick
                    // `sidebar_header`'s hairline uses; there is no
                    // `Radius::None`.
                    radius: Radius::Full,
                    fill: Some((palette.primary_teal_soft, 0.5)),
                    stroke: None,
                }
                .draw(ctx)?;
            }

            let before = &self.text[..self.cursor_pos];
            let after = &self.text[self.cursor_pos..];
            if !before.is_empty() {
                // Give DrawText the FULL text width — not just what's
                // currently visible — so `D2D1_DRAW_TEXT_OPTIONS_CLIP`
                // does not truncate mid-glyph when the field is scrolled.
                // The outer `PushAxisAlignedClip` is what actually hides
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
                .draw(ctx, fonts)?;
            }

            // 5: inline IME composition overlay, styled per GCS_COMPATTR run.
            let mut after_x = self.x_at_offset(self.cursor_pos, font);
            if self.ime.is_some() {
                after_x = self.draw_composition(ctx, fonts, palette, font, after_x)?;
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
                .draw(ctx, fonts)?;
            }

            // 6: caret — unconditional 1dip bar while focused. Blinking
            // is App::render's job (it toggles a phase and skips this
            // call on the "off" half); this method never decides
            // visibility on its own.
            if self.focused {
                RoundedRect {
                    rect: Rect::new(self.caret_x_dip(font), text_y, 1.0, line_h),
                    radius: Radius::Full,
                    fill: Some((palette.on_surface, 1.0)),
                    stroke: None,
                }
                .draw(ctx)?;
            }

            Ok(())
        }

        /// Draw the active IME composition starting at `start_x`,
        /// grouping consecutive same-attr wchars into runs so each run is
        /// one `Text::draw` call rather than one per char. Returns the x
        /// position immediately after the composition, i.e. where the
        /// remaining (post-cursor) field text resumes.
        fn draw_composition(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            font: &dyn FontMetrics,
            start_x: f32,
        ) -> Result<f32, DrawError> {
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
                                ctx,
                                fonts,
                                palette,
                                s,
                                &run_text,
                                Rect::new(run_x, text_y, run_w, line_h),
                            )?;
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
                    ctx,
                    fonts,
                    palette,
                    s,
                    &run_text,
                    Rect::new(run_x, text_y, run_w, line_h),
                )?;
            }

            Ok(x)
        }
    }
}

/// `FontMetrics` adapter over `FontLoader`, pinned to `TextStyle::BodyMd`
/// — the only style `TextField::draw` renders with (`windows_impl`
/// above hardcodes it for every `Text::new` call). A newtype rather than
/// `impl FontMetrics for FontLoader` directly because `FontLoader` itself
/// serves every `TextStyle`, not just this one; wrapping keeps that
/// BodyMd assumption visible at the call site (`noriba-gui`'s modal
/// draw code) instead of silently baked into the font stack.
#[cfg(target_os = "windows")]
pub struct BodyMdFontMetrics<'a>(pub &'a crate::fonts::FontLoader);

#[cfg(target_os = "windows")]
impl FontMetrics for BodyMdFontMetrics<'_> {
    fn char_advance_dip(&self, ch: char) -> f32 {
        use crate::text_layout::TextMeasure;
        let mut buf = [0u8; 4];
        self.0
            .measure(crate::tokens::TextStyle::BodyMd, ch.encode_utf8(&mut buf))
    }

    fn line_height_dip(&self) -> f32 {
        crate::tokens::TextStyle::BodyMd.line_height_px()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tf(text: &str) -> TextField {
        let mut t = TextField::new(Rect::new(0.0, 0.0, 200.0, 32.0), text);
        t.focused = true;
        t
    }

    #[test]
    fn insert_ascii_advances_cursor() {
        let mut t = tf("");
        t.insert_char('a');
        t.insert_char('b');
        assert_eq!(t.text, "ab");
        assert_eq!(t.cursor_pos, 2);
    }

    #[test]
    fn insert_multibyte_utf8_advances_by_byte_len() {
        let mut t = tf("");
        t.insert_char('あ');
        assert_eq!(t.text, "あ");
        assert_eq!(t.cursor_pos, 3);
    }

    #[test]
    fn backspace_at_start_is_noop() {
        let mut t = tf("abc");
        t.cursor_pos = 0;
        t.delete_backward();
        assert_eq!(t.text, "abc");
        assert_eq!(t.cursor_pos, 0);
    }

    #[test]
    fn backspace_deletes_prev_char_boundary() {
        let mut t = tf("aあb");
        t.cursor_pos = 4;
        t.delete_backward();
        assert_eq!(t.text, "ab");
        assert_eq!(t.cursor_pos, 1);
    }

    #[test]
    fn cursor_home_end() {
        let mut t = tf("hello");
        t.move_cursor(CursorDir::Home, KeyMods::default());
        assert_eq!(t.cursor_pos, 0);
        t.move_cursor(CursorDir::End, KeyMods::default());
        assert_eq!(t.cursor_pos, 5);
    }

    #[test]
    fn cursor_left_right_respects_utf8_boundary() {
        let mut t = tf("aあb");
        t.cursor_pos = 0;
        t.move_cursor(CursorDir::Right, KeyMods::default());
        assert_eq!(t.cursor_pos, 1);
        t.move_cursor(CursorDir::Right, KeyMods::default());
        assert_eq!(t.cursor_pos, 4);
        t.move_cursor(CursorDir::Left, KeyMods::default());
        assert_eq!(t.cursor_pos, 1);
    }

    #[test]
    fn shift_arrow_grows_selection() {
        let mut t = tf("hello");
        t.cursor_pos = 0;
        t.move_cursor(
            CursorDir::Right,
            KeyMods {
                shift: true,
                ..Default::default()
            },
        );
        t.move_cursor(
            CursorDir::Right,
            KeyMods {
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(t.cursor_pos, 2);
        assert_eq!(t.selection, Some(0..2));
    }

    #[test]
    fn typing_over_selection_replaces_it() {
        let mut t = tf("hello");
        t.selection = Some(1..4);
        t.cursor_pos = 4;
        t.insert_char('X');
        assert_eq!(t.text, "hXo");
        assert_eq!(t.cursor_pos, 2);
        assert!(t.selection.is_none());
    }

    #[test]
    fn ctrl_a_selects_all() {
        let mut t = tf("hello");
        t.select_all();
        assert_eq!(t.selection, Some(0..5));
    }

    #[test]
    fn cut_returns_selection_and_deletes() {
        let mut t = tf("hello");
        t.selection = Some(1..4);
        t.cursor_pos = 4;
        let out = t.cut();
        assert_eq!(out.as_deref(), Some("ell"));
        assert_eq!(t.text, "ho");
        assert_eq!(t.cursor_pos, 1);
    }

    #[test]
    fn copy_returns_selection_without_deleting() {
        let mut t = tf("hello");
        t.selection = Some(1..4);
        let out = t.copy();
        assert_eq!(out.as_deref(), Some("ell"));
        assert_eq!(t.text, "hello");
    }

    #[test]
    fn paste_strips_newlines_and_control_chars() {
        let mut t = tf("");
        t.paste("a\nb\tc\0d");
        assert_eq!(t.text, "a bcd");
    }

    #[test]
    fn max_len_clamps_insert() {
        let mut t = tf("");
        t.max_len = Some(3);
        for c in ['a', 'b', 'c', 'd'] {
            t.insert_char(c);
        }
        assert_eq!(t.text, "abc");
    }

    #[test]
    fn max_len_clamps_paste() {
        let mut t = tf("");
        t.max_len = Some(3);
        t.paste("abcdef");
        assert_eq!(t.text.chars().count(), 3);
    }

    #[test]
    fn on_composition_update_stores_ime_without_touching_text() {
        let mut t = tf("hello");
        t.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        assert_eq!(t.text, "hello");
        assert!(t.ime.is_some());
    }

    #[test]
    fn on_composition_commit_appends_to_text() {
        let mut t = tf("");
        t.ime = Some(CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        t.on_composition_commit("あ");
        assert_eq!(t.text, "あ");
        assert!(t.ime.is_none());
    }

    #[test]
    fn on_composition_commit_empty_preserves_selection() {
        let mut t = tf("hello");
        t.selection = Some(1..4);
        t.on_composition_commit("");
        assert_eq!(t.text, "hello");
        assert_eq!(t.selection, Some(1..4));
        assert!(t.ime.is_none());
    }

    #[test]
    fn on_composition_cancel_discards_ime() {
        let mut t = tf("hi");
        t.ime = Some(CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        t.on_composition_cancel();
        assert_eq!(t.text, "hi");
        assert!(t.ime.is_none());
    }

    struct FixedFont;
    impl FontMetrics for FixedFont {
        fn char_advance_dip(&self, _ch: char) -> f32 {
            8.0
        }
        fn line_height_dip(&self) -> f32 {
            16.0
        }
    }

    #[test]
    fn cursor_pixel_rect_at_empty() {
        let t = tf("");
        let r = t.cursor_pixel_rect(&FixedFont);
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP)).abs() < 0.01);
    }

    #[test]
    fn cursor_pixel_rect_after_multibyte() {
        let mut t = tf("aあ");
        t.cursor_pos = 4;
        let r = t.cursor_pixel_rect(&FixedFont);
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 16.0)).abs() < 0.01);
    }

    #[test]
    fn selection_rect_dip_none_without_selection() {
        let t = tf("hello");
        assert!(t.selection_rect_dip(&FixedFont).is_none());
    }

    #[test]
    fn selection_rect_dip_spans_selected_range() {
        let mut t = tf("hello");
        t.selection = Some(1..4);
        let r = t.selection_rect_dip(&FixedFont).unwrap();
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 8.0)).abs() < 0.01);
        assert!((r.width - 24.0).abs() < 0.01);
    }

    #[test]
    fn scroll_stays_at_zero_when_text_fits() {
        // 200-wide field, 24dip padding both sides → 176dip visible; a
        // 5-char string at 8dip/char (40dip) fits comfortably.
        let mut t = tf("hello");
        t.cursor_pos = t.text.len();
        let r = t.cursor_pixel_rect(&FixedFont);
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 40.0)).abs() < 0.01);
    }

    #[test]
    fn caret_pins_to_right_edge_once_text_overflows() {
        // 30 chars * 8dip = 240dip, wider than the 176dip visible area —
        // once `ensure_caret_visible` runs, the field scrolls so the
        // caret at the end stays visible (Manual QA finding B8). The
        // caret is pinned CARET_TAIL_DIP (4dip) inside the right edge
        // so a 1-dip bar isn't erased by the PushAxisAlignedClip boundary.
        let text: String = "x".repeat(30);
        let mut t = tf(&text);
        t.cursor_pos = t.text.len();
        t.ensure_caret_visible(&FixedFont);
        let r = t.cursor_pixel_rect(&FixedFont);
        let content_right = t.rect.x + t.rect.width - TextField::INNER_PADDING_DIP;
        assert!((r.x - (content_right - 4.0)).abs() < 0.01);
    }

    #[test]
    fn caret_scrolls_back_into_view_on_home() {
        let text: String = "x".repeat(30);
        let mut t = tf(&text);
        t.cursor_pos = t.text.len();
        t.ensure_caret_visible(&FixedFont);
        t.move_cursor(CursorDir::Home, KeyMods::default());
        t.ensure_caret_visible(&FixedFont);
        let r = t.cursor_pixel_rect(&FixedFont);
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP)).abs() < 0.01);
    }

    #[test]
    fn stateful_scroll_left_arrow_moves_caret_without_shifting_text() {
        // Standard single-line input behaviour (洋一郎さん Manual QA follow-up):
        // once the caret is at the right edge with text overflowing,
        // pressing Left should move the caret leftward inside the visible
        // window WITHOUT shifting the visible text — until the caret
        // reaches the visible left edge, only then does scroll advance.
        let text: String = "x".repeat(30);
        let mut t = tf(&text);
        t.cursor_pos = t.text.len();
        t.ensure_caret_visible(&FixedFont);
        let scroll_at_end = t.scroll_offset_dip;
        assert!(scroll_at_end > 0.0);
        // Move Left once — scroll must NOT change; only caret_x moves.
        t.move_cursor(CursorDir::Left, KeyMods::default());
        t.ensure_caret_visible(&FixedFont);
        assert!(
            (t.scroll_offset_dip - scroll_at_end).abs() < 0.01,
            "scroll advanced instead of caret moving: {} → {}",
            scroll_at_end,
            t.scroll_offset_dip
        );
    }

    #[test]
    fn selection_rect_dip_handles_reversed_range() {
        let mut t = tf("hello");
        // Built from variables rather than a `4..1` literal so clippy's
        // reversed_empty_ranges lint (which only fires on literal
        // bounds) doesn't flag a range this type legitimately produces
        // at runtime — e.g. dragging a selection anchor leftward.
        let (anchor, cursor) = (4, 1);
        t.selection = Some(anchor..cursor);
        let r = t.selection_rect_dip(&FixedFont).unwrap();
        assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 8.0)).abs() < 0.01);
        assert!((r.width - 24.0).abs() < 0.01);
    }

    #[test]
    fn alt_defaults_to_false() {
        let mods = KeyMods::default();
        assert!(!mods.alt, "KeyMods::default() must not have Alt set");
        assert!(!mods.ctrl);
        assert!(!mods.shift);
    }

    #[test]
    fn alt_is_independent_of_ctrl_and_shift() {
        let mods = KeyMods {
            shift: false,
            ctrl: false,
            alt: true,
        };
        assert!(mods.alt);
        assert!(!mods.ctrl);
        assert!(!mods.shift);
    }
}
