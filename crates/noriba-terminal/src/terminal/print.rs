//! Glyph writing: UTF-8 / grapheme-cluster assembly of printable bytes,
//! and placing a scalar or cluster at the cursor (wide cells, right-edge
//! wrap).

use super::width::is_regional_indicator;
use super::{LastLeader, Terminal, char_cell_width, cluster_cell_width};
use crate::Cell;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// The graphic character REP (`CSI n b`) repeats. `Char` keeps the ASCII /
/// single-scalar hot path allocation-free.
#[derive(Debug, Clone)]
pub(super) enum Printed {
    Char(char),
    Cluster(Arc<str>),
}

impl Terminal {
    /// Feed one printable byte into the character-assembly pipeline.
    ///
    /// ASCII bytes short-circuit into `print(char)` for latency — the
    /// common case for ordinary text should not pay for grapheme
    /// segmentation. Everything else accumulates in `utf8_buf` until we
    /// hold a complete UTF-8 sequence *and* the final grapheme cluster
    /// isn't obviously incomplete (see `is_cluster_potentially_incomplete`).
    /// Complete clusters are dispatched via `print_cluster`; the last
    /// cluster is held back if it could still grow, so ZWJ / regional-
    /// indicator sequences that arrive one byte at a time reassemble
    /// correctly.
    ///
    /// The buffer cap is 32 bytes — enough for a family emoji with skin
    /// tones (~20 bytes) plus headroom, but bounded so a malformed stream
    /// can't accumulate indefinitely.
    #[inline]
    pub(super) fn handle_print_byte(&mut self, b: u8) {
        // ASCII fast path — bypass UTF-8 buffer and cluster iteration.
        // The GL charset only ever remaps ASCII, so it rides this path.
        if b < 0x80 && self.utf8_buf.is_empty() {
            self.print(self.charsets[self.gl].map(b));
            return;
        }
        self.handle_utf8_byte(b);
    }

    /// The non-ASCII half of `handle_print_byte`, kept out of line so the
    /// ASCII fast path stays small.
    #[inline(never)]
    fn handle_utf8_byte(&mut self, b: u8) {
        self.utf8_buf.push(b);
        match std::str::from_utf8(&self.utf8_buf) {
            Ok(s) => {
                // Own a copy so `graphemes`/`last` don't keep borrowing
                // `self.utf8_buf` — `print_cluster` below needs `&mut self`.
                let mut s = s.to_owned();
                // A decoded buffer that *starts* with a lone ZWJ, VS16,
                // VS15, or skin-tone modifier means the base character it
                // should glue to was already flushed by a *previous* call
                // (see `last_leader`'s doc comment). Recover the lost
                // context by pulling that cluster back in as a prefix and
                // rewinding the cursor to its cell — provided the cursor
                // still sits exactly where that cluster left it, proving
                // nothing else interposed.
                let starts_with_continuation = s.chars().next().is_some_and(|c| {
                    c == '\u{200D}'
                        || c == '\u{FE0F}'
                        || unicode_properties::emoji::is_text_presentation_selector(c)
                        || is_skin_tone_modifier(c)
                });
                if starts_with_continuation {
                    let cols = self.cols;
                    let adjacent = self.last_leader.as_ref().is_some_and(|prev| {
                        let screen = self.active_screen();
                        let end = prev.col.saturating_add(prev.width);
                        // A leader that filled the last column leaves the
                        // cursor parked on it with a pending wrap rather
                        // than at `end`.
                        screen.cursor_row == prev.row
                            && (screen.cursor_col == end || (screen.pending_wrap && end >= cols))
                    });
                    if adjacent {
                        let prev = self.last_leader.take().unwrap();
                        s = format!("{}{}", prev.text, s);
                        let screen = self.active_screen_mut();
                        screen.cursor_row = prev.row;
                        screen.cursor_col = prev.col;
                        screen.pending_wrap = false;
                    }
                }
                let graphemes: Vec<&str> = s.graphemes(true).collect();
                if graphemes.is_empty() {
                    self.utf8_buf.clear();
                    return;
                }
                // All clusters except the last one are unambiguously
                // complete (a following char would have started a new
                // cluster already).
                for g in &graphemes[..graphemes.len() - 1] {
                    self.print_cluster(g);
                }
                let last = graphemes[graphemes.len() - 1];
                if is_cluster_potentially_incomplete(last) {
                    // Retain only the trailing cluster; drop everything
                    // that's already been printed. Rebuilt from `s` rather
                    // than drained from the old `utf8_buf`, since `s` may
                    // have grown via the reconstitution above.
                    let consumed = s.len() - last.len();
                    self.utf8_buf.clear();
                    self.utf8_buf.extend_from_slice(&s.as_bytes()[consumed..]);
                } else {
                    self.print_cluster(last);
                    self.utf8_buf.clear();
                }
            }
            Err(e) => {
                if e.error_len().is_some() || self.utf8_buf.len() >= 32 {
                    // Malformed-input guard: if bytes keep piling up but
                    // never form valid UTF-8, drop them at 32 bytes to
                    // prevent unbounded growth. This does NOT bound cluster
                    // length — a valid-UTF-8 emoji sequence 40+ bytes long
                    // stays buffered until it's flushed, since
                    // `str::from_utf8` succeeds on each intermediate valid
                    // prefix (see the `Ok(s)` arm above) and we drain into
                    // `graphemes(true)` there instead of hitting this cap.
                    self.utf8_buf.clear();
                }
            }
        }
    }

    /// Write a printable scalar at the cursor. Handles right-edge wrap by
    /// marking the destination row as a `wrapped` continuation so reflow
    /// can rebuild the logical line later.
    pub(super) fn print(&mut self, ch: char) {
        let cols = self.cols;
        let width = char_cell_width(ch).min(cols);
        // Hot path: no pending wrap and the glyph fits, so there is nothing
        // for `prepare_glyph` to resolve. Keeping that check inline (and
        // `prepare_glyph` out of line) keeps plain ASCII output fast.
        let screen = self.active_screen();
        let fits = !screen.pending_wrap && screen.cursor_col + width <= cols;
        if !fits && !self.prepare_glyph(width) {
            return;
        }
        let fg = self.current_fg;
        let bg = self.current_bg;
        let attrs = self.current_attrs;
        let link = self.current_link.clone();
        let screen = self.active_screen_mut();
        let col = screen.cursor_col;
        let row_idx = screen.cursor_row;
        let row = &mut screen.buffer[row_idx];
        row.clear_fill_hint();
        row.cells[col as usize] = Cell {
            ch,
            text: None,
            fg,
            bg,
            attrs,
            link: link.clone(),
        };
        if width == 2 && col + 1 < cols {
            // Continuation cell inherits leader's bg/fg/attrs so SGR
            // background highlight covers both halves of a wide character.
            // ch stays as space and text stays None — the renderer paints
            // the leader's glyph across both cells, and this cell only
            // contributes background/attribute fill.
            row.cells[(col + 1) as usize] = Cell {
                ch: ' ',
                text: None,
                fg,
                bg,
                attrs,
                link: link.clone(),
            };
        }
        // Deliberately does NOT set `last_leader` — only genuine cluster
        // leaders from `print_cluster` are valid splice targets. Setting it
        // here would let a following VS16/ZWJ/skin-tone byte splice onto
        // plain ASCII (e.g. "A" + "\u{FE0F}"), widening an ordinary letter
        // to 2 cells.
        self.last_printed = Some(Printed::Char(ch));
        self.finish_glyph(col, width);
    }

    /// Resolve a pending wrap and right-edge overflow before a glyph
    /// `width` cells wide is written at the cursor. Returns `false` when
    /// the glyph must be dropped: with DECAWM off, a glyph that does not
    /// fit in the rest of the row is discarded, as in xterm.
    #[cold]
    #[inline(never)]
    fn prepare_glyph(&mut self, width: u16) -> bool {
        let cols = self.cols;
        if self.active_screen().pending_wrap {
            if self.autowrap {
                self.active_screen_mut().cursor_col = 0;
                self.advance_line(true);
            } else {
                self.active_screen_mut().pending_wrap = false;
            }
        }
        if self.active_screen().cursor_col + width > cols {
            if !self.autowrap {
                return false;
            }
            self.active_screen_mut().cursor_col = 0;
            self.advance_line(true);
        }
        true
    }

    /// Move the cursor past a glyph written at `col`. Reaching the right
    /// edge parks the cursor on the last column with a pending wrap
    /// instead of moving it off the grid, so `cursor_col < cols` holds.
    #[inline(always)]
    fn finish_glyph(&mut self, col: u16, width: u16) {
        let cols = self.cols;
        let screen = self.active_screen_mut();
        let end = col + width;
        if end >= cols {
            screen.cursor_col = cols - 1;
            screen.pending_wrap = true;
        } else {
            screen.cursor_col = end;
        }
    }

    /// Print a full grapheme cluster into one leader cell. When the
    /// cluster is a single scalar (ASCII / CJK / a bare emoji code point)
    /// we skip the `Arc<str>` allocation and store only `ch` — matching
    /// what `print(char)` would do — so the common path stays cheap. For
    /// multi-scalar clusters (VS16/VS15, ZWJ sequences, skin-tone
    /// modifiers, regional-indicator pairs) the full cluster text is
    /// materialised into an `Arc<str>` on the leader cell, and the
    /// continuation cell (if width==2) is blanked so a later renderer
    /// doesn't stamp stale glyphs.
    ///
    /// Wrap semantics mirror `print(char)` (both go through `prepare_glyph` /
    /// `finish_glyph`): a cluster that would overflow
    /// the right edge advances the line first (with `wrapped=true`) so
    /// reflow later rebuilds the logical line correctly.
    pub(super) fn print_cluster(&mut self, cluster: &str) {
        if cluster.is_empty() {
            return; // defensive; handle_print_byte should never send empty
        }
        let cols = self.cols;
        // Clamp width to cols per spec §10.2.1 — a pathological cols=1
        // grid with a width=2 cluster would otherwise let cursor_col
        // sit at 2 (out of range) between calls, and every subsequent
        // print would waste a row wrapping. Clip lets the cluster
        // occupy the whole degenerate row instead.
        let width = cluster_cell_width(cluster).min(cols).max(1);
        if !self.prepare_glyph(width) {
            return;
        }
        let fg = self.current_fg;
        let bg = self.current_bg;
        let attrs = self.current_attrs;
        let link = self.current_link.clone();
        let first_char = cluster.chars().next().unwrap_or(' ');
        let mut chars = cluster.chars();
        chars.next();
        let is_multiscalar = chars.next().is_some();
        let text = if is_multiscalar {
            Some(Arc::<str>::from(cluster))
        } else {
            None
        };
        // Reuse the same allocation for `last_leader.text` rather than
        // allocating a second time — the leader is either the Cell's own
        // `Arc<str>` (multi-scalar) or freshly built from the single-scalar
        // cluster (Cell.text stays None for that fast path).
        let leader_text: Arc<str> = match &text {
            Some(t) => Arc::clone(t),
            None => Arc::<str>::from(cluster),
        };
        let screen = self.active_screen_mut();
        let col = screen.cursor_col;
        let row_idx = screen.cursor_row;
        let row = &mut screen.buffer[row_idx];
        row.clear_fill_hint();
        row.cells[col as usize] = Cell {
            ch: first_char,
            text,
            fg,
            bg,
            attrs,
            link: link.clone(),
        };
        if width == 2 && col + 1 < cols {
            row.cells[(col + 1) as usize] = Cell {
                ch: ' ',
                text: None,
                fg,
                bg,
                attrs,
                link: link.clone(),
            };
        }
        self.last_leader = Some(LastLeader {
            row: row_idx,
            col,
            width,
            text: leader_text,
        });
        self.last_printed = Some(if is_multiscalar {
            Printed::Cluster(Arc::clone(&self.last_leader.as_ref().unwrap().text))
        } else {
            Printed::Char(first_char)
        });
        self.finish_glyph(col, width);
    }

    /// REP: write the last graphic character `n` more times through the
    /// ordinary print path (so wrap, DECAWM and scrolling apply).
    pub(in crate::terminal) fn repeat_last_printed(&mut self, n: usize) {
        let Some(printed) = self.last_printed.clone() else {
            return;
        };
        for _ in 0..n {
            match &printed {
                Printed::Char(ch) => self.print(*ch),
                Printed::Cluster(cluster) => self.print_cluster(cluster),
            }
        }
    }
}

/// Whether `c` is a Fitzpatrick skin-tone modifier (U+1F3FB..=U+1F3FF),
/// applied after a modifier-base emoji (e.g. 👋 + 🏽 = 👋🏽).
fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Whether `cluster` might grow when the *next* byte arrives from the
/// PTY. Kept intentionally pragmatic (rather than a full Unicode
/// break-analysis) because a false negative merely means we split a
/// cluster early — recoverable, visible as symptom (c) — while a
/// false positive holds bytes hostage indefinitely if the shell
/// never sends a continuation. Only two cases stall the flush:
///
///   1. Cluster ends in a Zero-Width Joiner (U+200D). A ZWJ is only
///      meaningful as glue between emoji, so seeing one at the tail
///      strongly implies "more emoji coming".
///   2. Cluster is a lone regional indicator (single scalar in
///      U+1F1E6..=U+1F1FF). Flags are two RIs; one alone is either
///      the first half of a flag or (rarely) a leftover — we assume
///      the former.
///
/// Anything else — VS-precedable base emoji without VS, skin-tone-
/// eligible base emoji without a modifier, etc. — flushes immediately.
/// Those cases are theoretically extensible but in practice shells
/// emit them as a single chunk; waiting on them would freeze normal
/// text output.
pub(super) fn is_cluster_potentially_incomplete(cluster: &str) -> bool {
    let Some(last_char) = cluster.chars().last() else {
        return false;
    };
    if last_char == '\u{200D}' {
        return true;
    }
    if is_regional_indicator(last_char) && cluster.chars().count() == 1 {
        return true;
    }
    false
}
