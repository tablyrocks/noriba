//! Single-line, IME-aware text input primitive. Draw code lives in a
//! Windows-gated `impl` block later in this file (Task 4). All pure
//! logic is here so unit tests run on every target.

use std::ops::Range;

use crate::primitives::Rect;

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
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
}

impl TextField {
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
        self.delete_selection_if_any();
        self.text.insert_str(self.cursor_pos, s);
        self.cursor_pos += s.len();
    }

    pub fn on_composition_cancel(&mut self) {
        self.ime = None;
    }

    pub fn caret_x_dip(&self, font: &dyn FontMetrics) -> f32 {
        let mut x = self.rect.x;
        for ch in self.text[..self.cursor_pos].chars() {
            x += font.char_advance_dip(ch);
        }
        x
    }

    pub fn cursor_pixel_rect(&self, font: &dyn FontMetrics) -> Rect {
        let x = self.caret_x_dip(font);
        let h = font.line_height_dip();
        Rect::new(x, self.rect.y + (self.rect.height - h) / 2.0, 1.0, h)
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
        assert!((r.x - t.rect.x).abs() < 0.01);
    }

    #[test]
    fn cursor_pixel_rect_after_multibyte() {
        let mut t = tf("aあ");
        t.cursor_pos = 4;
        let r = t.cursor_pixel_rect(&FixedFont);
        assert!((r.x - (t.rect.x + 16.0)).abs() < 0.01);
    }
}
