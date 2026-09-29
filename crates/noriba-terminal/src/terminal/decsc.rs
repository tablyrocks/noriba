//! DECSC / DECRC (`ESC 7` / `ESC 8`, and the SCO aliases `CSI s` /
//! `CSI u`): save and restore the cursor position, SGR, charsets, DECOM
//! and the pending wrap, per screen.

use super::Terminal;
use super::types::Charset;
use crate::screen::SavedCursor;
use crate::{Attributes, Color};

impl Terminal {
    /// DECSC: snapshot into the active screen's slot. The row is stored
    /// relative to the live viewport.
    pub(in crate::terminal) fn save_cursor(&mut self) {
        let live_top = self.live_top();
        let screen = self.active_screen();
        let saved = SavedCursor {
            row: screen.cursor_row - live_top,
            col: screen.cursor_col,
            attrs: self.current_attrs,
            fg: self.current_fg,
            bg: self.current_bg,
            charsets: self.charsets,
            gl: self.gl,
            origin_mode: self.origin_mode,
            pending_wrap: screen.pending_wrap,
        };
        self.active_screen_mut().decsc = Some(saved);
    }

    /// DECRC: restore the active screen's slot, clamping the position into
    /// the current screen size. Without a saved slot, home the cursor and
    /// reset SGR, charsets and DECOM (xterm).
    pub(in crate::terminal) fn restore_cursor(&mut self) {
        let Some(saved) = self.active_screen().decsc else {
            self.current_attrs = Attributes::default();
            self.current_fg = Color::Default;
            self.current_bg = Color::Default;
            self.charsets = [Charset::Ascii; 2];
            self.gl = 0;
            self.origin_mode = false;
            self.cursor_home();
            return;
        };
        self.current_attrs = saved.attrs;
        self.current_fg = saved.fg;
        self.current_bg = saved.bg;
        self.charsets = saved.charsets;
        self.gl = saved.gl;
        self.origin_mode = saved.origin_mode;
        let live_top = self.live_top();
        let max_row = self.viewport_rows as usize - 1;
        let max_col = self.cols - 1;
        let clamped = saved.row > max_row || saved.col > max_col;
        let screen = self.active_screen_mut();
        screen.cursor_row = live_top + saved.row.min(max_row);
        screen.cursor_col = saved.col.min(max_col);
        screen.pending_wrap = saved.pending_wrap && !clamped;
    }
}
