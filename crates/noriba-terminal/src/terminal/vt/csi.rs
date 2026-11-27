use super::super::{Terminal, parse_extended_color};
use crate::screen::{ActiveScreen, SavedCursor};
use crate::{Attributes, Color, CursorStyle, MouseEncoding, MouseTrackingMode};
use std::time::Instant;

impl Terminal {
    #[inline(never)]
    pub(in crate::terminal) fn handle_csi(
        &mut self,
        params: &[u16],
        intermediates: &[u8],
        final_byte: u8,
    ) {
        // Private-mode CSIs (`ESC[?...h/l`) drive DEC/xterm modes.
        if intermediates == *b"?" {
            self.handle_private_mode(params, final_byte);
            return;
        }
        // DECSCUSR (`ESC[<n> SP q`) selects cursor shape + blink.
        if intermediates == *b" " && final_byte == b'q' {
            self.handle_decscusr(params);
            return;
        }
        // XTVERSION (`ESC[>0q`) queries terminal name and version so the
        // caller (Ink, tmux, etc.) can pick capability profiles without
        // waiting for a timeout. Respond with a DCS string identifying
        // this build; Ink treats a response as "capability-known".
        if intermediates == *b">" && final_byte == b'q' {
            self.write_xtversion();
            return;
        }
        // Cursor motion, erase, and edit finals end a pending wrap (the
        // cursor either moves or the row changes under it). SGR, DSR and
        // mode changes keep it, as in xterm.
        if matches!(
            final_byte,
            b'A'..=b'H'
                | b'`'
                | b'f'
                | b'd'
                | b'J'
                | b'K'
                | b'X'
                | b'r'
                | b'S'
                | b'T'
                | b'L'
                | b'M'
                | b'@'
                | b'P'
        ) {
            self.active_screen_mut().pending_wrap = false;
        }
        let cols = self.cols;
        let viewport_rows = self.viewport_rows;
        let live_top = self.live_top();
        let live_bottom = live_top + viewport_rows as usize - 1;
        let (region_top, region_bottom) = self.region_abs();
        // CUU / CPL stop at the top margin when the cursor starts at or
        // below it, at the screen top otherwise; CUD / CNL mirror that at
        // the bottom (xterm).
        let cursor_row = self.active_screen().cursor_row;
        let up_limit = if cursor_row >= region_top {
            region_top
        } else {
            live_top
        };
        let down_limit = if cursor_row <= region_bottom {
            region_bottom
        } else {
            live_bottom
        };
        // Row base / limit for absolute row addressing (CUP / VPA).
        let (row_base, row_limit) = if self.origin_mode {
            (region_top, region_bottom)
        } else {
            (live_top, live_bottom)
        };
        let plain = intermediates.is_empty();
        match final_byte {
            b'A' => {
                // CUU: cursor up N, bounded by the top margin / screen top.
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.active_screen_mut().cursor_row = cursor_row.saturating_sub(n).max(up_limit);
            }
            b'B' => {
                // CUD: cursor down N, bounded by the bottom margin / screen bottom.
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.active_screen_mut().cursor_row = (cursor_row + n).min(down_limit);
            }
            b'C' => {
                let n = Self::param_or_default(params, 0, 1);
                let target = self.active_screen().cursor_col.saturating_add(n);
                self.active_screen_mut().cursor_col = target.min(cols - 1);
            }
            b'D' => {
                let n = Self::param_or_default(params, 0, 1);
                let target = self.active_screen().cursor_col.saturating_sub(n);
                self.active_screen_mut().cursor_col = target;
            }
            b'G' | b'`' => {
                // CHA (`G`) / HPA (`` ` ``): cursor to 1-based absolute
                // column, row unchanged. VT220 has these as distinct opcodes
                // but they share behaviour.
                let col_1b = Self::param_or_default(params, 0, 1);
                self.active_screen_mut().cursor_col = (col_1b.saturating_sub(1)).min(cols - 1);
            }
            b'H' | b'f' => {
                // CUP: 1-based, relative to the screen (or the region under DECOM).
                let row_1b = Self::param_or_default(params, 0, 1) as usize;
                let col_1b = Self::param_or_default(params, 1, 1);
                let row_off = row_1b.saturating_sub(1);
                let screen = self.active_screen_mut();
                screen.cursor_row = (row_base + row_off).min(row_limit);
                screen.cursor_col = (col_1b.saturating_sub(1)).min(cols - 1);
            }
            b'd' => {
                // VPA: cursor to 1-based row (screen- or region-relative), col unchanged.
                let row_1b = Self::param_or_default(params, 0, 1) as usize;
                let row_off = row_1b.saturating_sub(1);
                self.active_screen_mut().cursor_row = (row_base + row_off).min(row_limit);
            }
            b'E' => {
                // CNL: cursor down N lines, col to 0, bounded like CUD.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let screen = self.active_screen_mut();
                screen.cursor_row = (cursor_row + n).min(down_limit);
                screen.cursor_col = 0;
            }
            b'F' => {
                // CPL: cursor up N lines, col to 0, bounded like CUU.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let screen = self.active_screen_mut();
                screen.cursor_row = cursor_row.saturating_sub(n).max(up_limit);
                screen.cursor_col = 0;
            }
            b'J' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_display(mode);
            }
            b'K' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_line(mode);
            }
            b'X' => {
                // ECH — Erase Character: overwrite Ps cells at the cursor
                // (rightward) with blanks. Cursor does not move. Ink uses
                // this as its main clear-before-write primitive on the
                // `/diff` redraw path; missing it manifests as stale glyphs
                // overlaid under the newly written text.
                let n = Self::param_or_default(params, 0, 1).max(1);
                self.erase_characters(n);
            }
            b'm' => self.apply_sgr(params),
            // DA1 (`CSI c` / `CSI 0 c`): VT220 level with ANSI colour. The
            // bundled ConPTY host asks at startup (v0.5.23, #124); DA2
            // (`CSI > c`) stays unsupported.
            b'c' if plain && Self::param_or_default(params, 0, 0) == 0 => {
                self.push_response(b"\x1b[?62;22c");
            }
            b'n' => {
                // DSR — Device Status Report. Public (no intermediates)
                // variants we answer today:
                //   [5n → device status; reply "OK" = \E[0n
                //   [6n → CPR (cursor position report)
                // Private variants (`\E[?6n` DECXCPR, `\E[?15n`,
                // `\E[?25n`, `\E[?26n`) are Feature 4 scope-out and hit
                // the private-mode branch above, so this arm doesn't
                // need to gate them again.
                let sel = Self::param_or_default(params, 0, 0);
                match sel {
                    5 => self.push_response(b"\x1b[0n"),
                    6 => self.write_cpr(),
                    _ => {
                        tracing::debug!(sel, "unsupported DSR selector");
                    }
                }
            }
            b'r' if plain => self.set_scroll_region(params),
            // SCOSC: always a save, since DECSLRM (which shares `CSI s`)
            // is not implemented.
            b's' if plain => self.save_cursor(),
            // SCORC only without params; `CSI > 1 u` etc. (kitty keyboard)
            // carry intermediates and never get here as `plain`.
            b'u' if plain && params.is_empty() => self.restore_cursor(),
            b'S' if plain => {
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.scroll_up(n);
            }
            b'T' if plain => {
                if params.len() > 1 {
                    tracing::debug!(
                        ?params,
                        "CSI T with several params (mouse tracking) ignored"
                    );
                } else {
                    let n = Self::param_or_default(params, 0, 1) as usize;
                    self.scroll_down(n);
                }
            }
            b'L' if plain => {
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.insert_lines(n);
            }
            b'M' if plain => {
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.delete_lines(n);
            }
            b'@' if plain => {
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.insert_chars(n);
            }
            b'P' if plain => {
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.delete_chars(n);
            }
            b'b' if plain => {
                let cap = self.cols as usize * self.viewport_rows as usize;
                let n = (Self::param_or_default(params, 0, 1) as usize).min(cap);
                self.repeat_last_printed(n);
            }
            _ => {
                tracing::warn!(
                    ?params,
                    intermediates = ?intermediates.iter().map(|b| *b as char).collect::<String>(),
                    final_byte_hex = format_args!("{:#x}", final_byte),
                    "unsupported CSI final byte {:?}, silently dropped",
                    final_byte as char
                );
            }
        }
    }

    /// Queue response bytes for the host. Delegates to [`Terminal::push_out`].
    fn push_response(&mut self, bytes: &[u8]) {
        self.push_out(bytes);
    }

    /// Emit the CPR reply for the *current* active-screen cursor. Row/col
    /// are converted from 0-based (internal) to 1-based (VT100 spec).
    /// Uses `write!` into a small stack buffer via `format!` — the reply
    /// is bounded to ~10 bytes so allocation cost is negligible and the
    /// resulting string never needs escaping.
    fn write_cpr(&mut self) {
        let screen = self.active_screen();
        let base = if self.origin_mode {
            self.region_abs().0
        } else {
            self.live_top()
        };
        let row_1based = screen.cursor_row.saturating_sub(base).saturating_add(1);
        let col_1based = (screen.cursor_col as usize).saturating_add(1);
        let bytes = format!("\x1b[{};{}R", row_1based, col_1based).into_bytes();
        self.push_response(&bytes);
    }

    /// Emit the XTVERSION reply. Format: `\EP>|noriba <version>\E\\`
    /// (DCS `>|` payload terminated by ST). The version is the one the
    /// application passed in `TerminalDefaults::app_version`; without one
    /// the reply carries the name only. This crate's own version is never
    /// used: it does not follow the noriba release (#7).
    fn write_xtversion(&mut self) {
        let reply = match self.app_version {
            Some(version) => format!("\x1bP>|noriba {version}\x1b\\"),
            None => "\x1bP>|noriba\x1b\\".to_string(),
        };
        self.push_response(reply.as_bytes());
    }

    /// DECSCUSR mapping. `0`/`1` -> Blinking Block, `2` -> Steady Block,
    /// `3`/`4` -> Underscore (blinking / steady), `5`/`6` -> Bar. Unknown
    /// params leave the state alone.
    fn handle_decscusr(&mut self, params: &[u16]) {
        let n = params.first().copied().unwrap_or(0);
        let (style, blinking) = match n {
            0 | 1 => (CursorStyle::Block, true),
            2 => (CursorStyle::Block, false),
            3 => (CursorStyle::Underscore, true),
            4 => (CursorStyle::Underscore, false),
            5 => (CursorStyle::Bar, true),
            6 => (CursorStyle::Bar, false),
            _ => return,
        };
        self.cursor_style = style;
        self.cursor_blinking = blinking;
    }

    /// DEC/xterm private modes. Bracketed paste (`?2004`), focus reporting
    /// (`?1004`) and DECTCEM cursor visibility (`?25`) are acted on;
    /// everything else is quietly acknowledged.
    fn handle_private_mode(&mut self, params: &[u16], final_byte: u8) {
        let enable = match final_byte {
            b'h' => true,
            b'l' => false,
            _ => return,
        };
        for &p in params {
            match p {
                1 => self.cursor_key_app_mode = enable,
                6 => {
                    self.origin_mode = enable;
                    self.cursor_home();
                }
                7 => self.autowrap = enable,
                25 => self.cursor_visible = enable,
                2004 => self.bracketed_paste = enable,
                1004 => self.focus_reporting = enable,
                1049 => self.set_alternate_screen(enable),
                1000 => self.set_mouse_tracking(MouseTrackingMode::Normal, enable),
                1002 => self.set_mouse_tracking(MouseTrackingMode::ButtonEvent, enable),
                1006 => {
                    self.mouse_encoding = if enable {
                        MouseEncoding::Sgr
                    } else {
                        MouseEncoding::Default
                    };
                }
                2026 => {
                    if enable {
                        if self.sync_output.start.is_none() {
                            self.sync_output.start = Some(Instant::now());
                        }
                    } else {
                        self.sync_output.start = None;
                    }
                }
                _ => {
                    tracing::warn!(
                        mode = p,
                        enable,
                        "unsupported DEC private mode, silently dropped"
                    );
                }
            }
        }
    }

    /// Apply a mouse tracking transition. On `h` (enable == true) the given
    /// `mode` becomes the active mode. On `l` (enable == false) tracking
    /// drops to `Off` only when the currently-active mode matches; turning
    /// off a non-active mode is a no-op — this matches xterm behaviour and
    /// keeps the transitions in `dec_1002_supersedes_1000_when_both_set`
    /// working.
    fn set_mouse_tracking(&mut self, mode: MouseTrackingMode, enable: bool) {
        if enable {
            self.mouse_tracking = mode;
        } else if self.mouse_tracking == mode {
            self.mouse_tracking = MouseTrackingMode::Off;
        }
    }

    /// Enter (`enable == true`) or leave (`enable == false`) the alternate
    /// screen. On enter: save primary cursor + SGR into the alternate's
    /// saved-cursor slot, switch active, clear alternate buffer, drop any
    /// active selection. On leave: switch active back to primary, restore
    /// SGR + cursor from the alternate's saved-cursor slot.
    fn set_alternate_screen(&mut self, enable: bool) {
        if enable {
            if self.active == ActiveScreen::Alternate {
                // Already on alternate — idempotent no-op (xterm behavior).
                return;
            }
            let saved = SavedCursor {
                row: self.primary.cursor_row,
                col: self.primary.cursor_col,
                attrs: self.current_attrs,
                fg: self.current_fg,
                bg: self.current_bg,
                charsets: self.charsets,
                gl: self.gl,
                origin_mode: self.origin_mode,
                pending_wrap: self.primary.pending_wrap,
            };
            self.alternate.saved_cursor = Some(saved);
            self.alternate.clear(self.viewport_rows);
            self.active = ActiveScreen::Alternate;
            // The selection holds the other screen's buffer coords; drop
            // it so stale spans do not linger across the switch.
            self.selection = None;
        } else {
            if self.active == ActiveScreen::Primary {
                return;
            }
            if let Some(saved) = self.alternate.saved_cursor.take() {
                // The snapshot predates any resize done while on the
                // alternate screen, so clamp it into the current live screen.
                let live_top = self
                    .primary
                    .buffer
                    .len()
                    .saturating_sub(self.viewport_rows as usize);
                let live_bottom = live_top + self.viewport_rows as usize - 1;
                self.primary.cursor_row = saved.row.clamp(live_top, live_bottom);
                self.primary.cursor_col = saved.col.min(self.cols - 1);
                self.current_attrs = saved.attrs;
                self.current_fg = saved.fg;
                self.current_bg = saved.bg;
            }
            self.primary.pending_wrap = false;
            self.active = ActiveScreen::Primary;
            // A selection made on the alternate screen holds alternate
            // buffer coords, which point at unrelated primary rows.
            self.selection = None;
        }
    }

    fn apply_sgr(&mut self, params: &[u16]) {
        let params: Vec<u16> = if params.is_empty() {
            vec![0]
        } else {
            params.to_vec()
        };
        let mut i = 0;
        while i < params.len() {
            let p = params[i];
            match p {
                0 => {
                    self.current_attrs = Attributes::default();
                    self.current_fg = Color::Default;
                    self.current_bg = Color::Default;
                }
                1 => self.current_attrs.bold = true,
                3 => self.current_attrs.italic = true,
                4 => self.current_attrs.underline = true,
                7 => self.current_attrs.reverse = true,
                22 => self.current_attrs.bold = false,
                23 => self.current_attrs.italic = false,
                24 => self.current_attrs.underline = false,
                27 => self.current_attrs.reverse = false,
                30..=37 => self.current_fg = Color::Indexed((p - 30) as u8),
                38 => {
                    if let Some(consumed) = parse_extended_color(&params, i + 1) {
                        let (color, extra) = consumed;
                        self.current_fg = color;
                        i += 1 + extra;
                        continue;
                    }
                }
                39 => self.current_fg = Color::Default,
                40..=47 => self.current_bg = Color::Indexed((p - 40) as u8),
                48 => {
                    if let Some(consumed) = parse_extended_color(&params, i + 1) {
                        let (color, extra) = consumed;
                        self.current_bg = color;
                        i += 1 + extra;
                        continue;
                    }
                }
                49 => self.current_bg = Color::Default,
                90..=97 => self.current_fg = Color::Indexed((p - 90 + 8) as u8),
                100..=107 => self.current_bg = Color::Indexed((p - 100 + 8) as u8),
                _ => {}
            }
            i += 1;
        }
    }

    fn erase_in_line(&mut self, mode: u16) {
        let cols = self.cols;
        let cursor_col = self.active_screen().cursor_col;
        let cursor_row = self.active_screen().cursor_row;
        let (start, end) = match mode {
            0 => {
                if cursor_col == 0 {
                    self.active_screen_mut().unlink_row(cursor_row);
                } else {
                    self.active_screen_mut().unlink_right(cursor_row);
                }
                (cursor_col, cols)
            }
            1 => {
                if cursor_col >= cols - 1 {
                    self.active_screen_mut().unlink_row(cursor_row);
                } else {
                    self.active_screen_mut().unlink_left(cursor_row);
                }
                (0, cursor_col.saturating_add(1).min(cols))
            }
            2 => {
                self.active_screen_mut().unlink_row(cursor_row);
                (0, cols)
            }
            _ => return,
        };
        let blank = self.erase_cell();
        let screen = self.active_screen_mut();
        let row = &mut screen.buffer[screen.cursor_row];
        row.clear_fill_hint();
        for c in start..end {
            row.cells[c as usize] = blank.clone();
        }
    }

    /// ECH — Erase Character. Blank out `n` cells starting at the cursor,
    /// rightward. Cursor position is unchanged. `n` is clamped to
    /// end-of-line so a caller like `\E[999X` at col 10 in an 80-col grid
    /// erases exactly cols 10..80 rather than panicking or wrapping.
    /// Cells are filled with `erase_cell()` (BCE): default fg / attrs and
    /// the current SGR background, like EL / ED.
    fn erase_characters(&mut self, n: u16) {
        let cols = self.cols;
        let cursor_col = self.active_screen().cursor_col;
        let cursor_row = self.active_screen().cursor_row;
        let end = cursor_col.saturating_add(n).min(cols);
        let blank = self.erase_cell();
        let screen = self.active_screen_mut();
        // Erasing an edge cell breaks the soft-wrap link on that side.
        if cursor_col == 0 && end == cols {
            screen.unlink_row(cursor_row);
        } else if cursor_col == 0 {
            screen.unlink_left(cursor_row);
        } else if end == cols {
            screen.unlink_right(cursor_row);
        }
        let row = &mut screen.buffer[screen.cursor_row];
        row.clear_fill_hint();
        for c in cursor_col..end {
            row.cells[c as usize] = blank.clone();
        }
    }

    fn erase_in_display(&mut self, mode: u16) {
        let cols = self.cols;
        let live_top = self.live_top();
        let live_bottom = live_top + self.viewport_rows as usize - 1;
        match mode {
            0 => {
                self.erase_in_line(0);
                let cursor_row = self.active_screen().cursor_row;
                if cursor_row < live_bottom {
                    self.active_screen_mut()
                        .unlink_range(cursor_row + 1, live_bottom);
                }
                let blank = self.erase_cell();
                let screen = self.active_screen_mut();
                for r in (cursor_row + 1)..=live_bottom {
                    if r >= screen.buffer.len() {
                        break;
                    }
                    screen.buffer[r].clear_fill_hint();
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = blank.clone();
                    }
                }
            }
            1 => {
                let cursor_row = self.active_screen().cursor_row;
                let cursor_col = self.active_screen().cursor_col;
                for r in live_top..cursor_row {
                    self.active_screen_mut().buffer[r].wrapped = false;
                }
                if cursor_col >= cols - 1 {
                    self.active_screen_mut().unlink_row(cursor_row);
                } else {
                    self.active_screen_mut().unlink_left(cursor_row);
                }
                let blank = self.erase_cell();
                let screen = self.active_screen_mut();
                for r in live_top..cursor_row {
                    screen.buffer[r].clear_fill_hint();
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = blank.clone();
                    }
                }
                let row = &mut screen.buffer[cursor_row];
                row.clear_fill_hint();
                for c in 0..=cursor_col {
                    row.cells[c as usize] = blank.clone();
                }
            }
            2 | 3 => {
                // The live screen is blanked, so a selection touching it
                // no longer covers the text the user picked. One that
                // lives wholly in scrollback is left alone.
                if let Some(sel) = self.selection {
                    let top = sel.anchor.row.min(sel.active.row);
                    let bottom = sel.anchor.row.max(sel.active.row);
                    if bottom >= live_top && top <= live_bottom {
                        self.selection = None;
                    }
                }
                self.active_screen_mut().unlink_range(live_top, live_bottom);
                let blank = self.erase_cell();
                let screen = self.active_screen_mut();
                for r in live_top..=live_bottom {
                    if r >= screen.buffer.len() {
                        break;
                    }
                    screen.buffer[r].clear_fill_hint();
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = blank.clone();
                    }
                }
            }
            _ => {}
        }
    }

    /// DECSTBM (`CSI t;b r`). Omitted / zero params select the whole
    /// screen. A bottom past the screen is clamped to the last row; a pair
    /// whose top is then not above its bottom is ignored. A valid pair
    /// homes the cursor.
    fn set_scroll_region(&mut self, params: &[u16]) {
        let rows = self.viewport_rows;
        let top = Self::param_or_default(params, 0, 1);
        // A bottom margin past the screen is clamped (xterm / VTE /
        // alacritty); a region that is still empty after that is ignored.
        let bottom = Self::param_or_default(params, 1, rows).min(rows);
        if top >= bottom {
            return;
        }
        let screen = self.active_screen_mut();
        screen.scroll_top = top - 1;
        screen.scroll_bottom = bottom - 1;
        self.cursor_home();
    }

    fn param_or_default(params: &[u16], idx: usize, default: u16) -> u16 {
        params
            .get(idx)
            .copied()
            .filter(|&v| v != 0)
            .unwrap_or(default)
    }
}
