//! Issue #3: Ctrl (Windows) / Cmd (macOS) + click and hover on terminal links.
//!
//! The router calls `try_take_click` before a terminal-body press is routed,
//! and `update_hover` / `modifiers_changed` to keep the hovered link (drawn
//! as an underline) and the hand cursor in step with the pointer and the
//! primary modifier. While a mouse-tracking app runs, a path counts as a link
//! only once a probe thread confirmed it exists (spec §6 item 4): the result
//! is cached per resolved path for `STALE_AFTER`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use noriba_terminal::{LinkHit, LinkTarget, MouseTrackingMode};
use noriba_viewer::link::Probe;

use super::super::App;
use super::router::{CursorShape, key_mods_from_bits};
use crate::shortcut::ShortcutScheme;
use crate::state::ids::TerminalId;
use crate::widget_id::WidgetId;

/// A cached existence answer older than this is probed again.
const STALE_AFTER: Duration = Duration::from_secs(3);

/// Hover state and the tracking-mode existence cache (one per `App`).
#[derive(Default)]
pub(in crate::app) struct LinkHoverState {
    /// The hovered link and the terminal it belongs to.
    hover: Option<(TerminalId, LinkHit)>,
    /// Last pointer position the router reported (physical px); `None`
    /// once the pointer left the view.
    pointer: Option<(i32, i32)>,
    /// Whether the primary modifier was held (and no gesture in flight) at
    /// the last router report.
    held: bool,
    /// A hover change Phase A made, for the router to show as a cursor
    /// (`true` = hand) after the frame.
    cursor_change: Option<bool>,
    /// The terminal the cache below belongs to.
    cache_tid: Option<TerminalId>,
    /// Resolved path -> (exists, checked at).
    exists: HashMap<PathBuf, (bool, Instant)>,
    /// Probes in flight, by resolved path.
    pending: HashMap<PathBuf, Receiver<Probe>>,
}

/// Left press on the terminal body: when the scheme's primary modifier is
/// held over a link, open it (`App::activate_link`) and report the press as
/// taken, so neither it nor its release reach the selection or the PTY.
pub(super) fn try_take_click(
    app: &mut App,
    scheme: ShortcutScheme,
    x: i32,
    y: i32,
    mods: u32,
) -> bool {
    if !scheme.primary_held(key_mods_from_bits(mods)) || !app.modal_stack().is_empty() {
        return false;
    }
    let Some(tid) = app.state.active_terminal else {
        return false;
    };
    let Some(hit) = app.link_under_pointer(x, y) else {
        return false;
    };
    app.activate_link(tid, hit.target);
    app.invalidate();
    true
}

/// Pointer moved to `(x, y)` with `mods`: refresh the hover. Returns whether
/// a link is hovered (the router then shows the hand).
pub(super) fn update_hover(
    app: &mut App,
    scheme: ShortcutScheme,
    x: i32,
    y: i32,
    mods: u32,
) -> bool {
    let held = scheme.primary_held(key_mods_from_bits(mods));
    app.link_hover_state.pointer = Some((x, y));
    app.link_hover_state.held = held;
    if app.refresh_link_hover() {
        app.window().invalidate();
    }
    app.link_hover_state.hover.is_some()
}

/// The modifiers changed without a move: refresh the hover at the last
/// pointer position. `Some(hand)` when the hover appeared or went away.
pub(super) fn modifiers_changed(app: &mut App, scheme: ShortcutScheme, mods: u32) -> Option<bool> {
    app.link_hover_state.pointer?;
    let before = app.link_hover_state.hover.is_some();
    app.link_hover_state.held = scheme.primary_held(key_mods_from_bits(mods));
    if app.refresh_link_hover() {
        app.window().invalidate();
    }
    let now = app.link_hover_state.hover.is_some();
    (now != before).then_some(now)
}

/// The cursor for a hover change (`true` = a link is hovered).
pub(super) fn cursor(hand: bool) -> CursorShape {
    if hand {
        CursorShape::Hand
    } else {
        CursorShape::Arrow
    }
}

/// The pointer left the view (or went over the viewer page): no hover.
pub(super) fn clear_hover(app: &mut App) {
    app.link_hover_state.pointer = None;
    if app.link_hover_state.hover.take().is_some() {
        app.window().invalidate();
    }
}

impl App {
    /// The link under the pointer (physical px). `None` when the active
    /// terminal is remote or has no session, or the point is off its grid.
    /// While a mouse-tracking app runs, a path counts only once the
    /// existence cache says it exists (spec §6 item 4); a missing or stale
    /// entry starts a probe. URLs and OSC 8 links always count.
    pub(in crate::app) fn link_under_pointer(&mut self, x: i32, y: i32) -> Option<LinkHit> {
        if self.active_is_remote() {
            return None;
        }
        let tid = self.state.active_terminal?;
        if self.link_hover_state.cache_tid != Some(tid) {
            let cache = &mut self.link_hover_state;
            cache.cache_tid = Some(tid);
            cache.exists.clear();
            cache.pending.clear();
        }
        let (col, row) = self.grid_cell_at(x, y)?;
        let terminal = self.sessions.get(&tid)?.terminal();
        let hit = terminal.link_at(row, col)?;
        if terminal.mouse_tracking() == MouseTrackingMode::Off
            || terminal
                .visible_row(row)
                .and_then(|r| r.cells.get(usize::from(col)))
                .is_some_and(|c| c.link.is_some())
        {
            return Some(hit);
        }
        let LinkTarget::Path { text, .. } = &hit.target else {
            return Some(hit);
        };
        let path = self.resolve_link_target_path(tid, text)?;
        let cached = self.link_hover_state.exists.get(&path).copied();
        let fresh = cached.is_some_and(|(_, at)| at.elapsed() < STALE_AFTER);
        if !fresh && !self.link_hover_state.pending.contains_key(&path) {
            let rx = self.spawn_link_probe(path.clone());
            self.link_hover_state.pending.insert(path, rx);
        }
        // A stale answer stands until its re-probe lands (no flicker).
        cached.is_some_and(|(exists, _)| exists).then_some(hit)
    }

    /// The hovered link the grid painter underlines, for the active terminal.
    pub(in crate::app) fn link_hover(&self) -> Option<&LinkHit> {
        match &self.link_hover_state.hover {
            Some((tid, hit)) if self.state.active_terminal == Some(*tid) => Some(hit),
            _ => None,
        }
    }

    /// Test-only: the hovered link's spans.
    #[doc(hidden)]
    pub fn test_link_hover_spans(&self) -> Option<Vec<(u16, u16, u16)>> {
        self.link_hover().map(|h| h.spans.clone())
    }

    /// Recompute the hover from the last pointer report. Only the terminal
    /// body counts, never under a modal. Returns whether it changed.
    fn refresh_link_hover(&mut self) -> bool {
        let next = match self.link_hover_state.pointer {
            Some((x, y)) if self.link_hover_state.held && self.modal_stack().is_empty() => {
                let s = self.input_scale();
                let over_body = matches!(
                    self.hit_test_at(x as f32 / s, y as f32 / s),
                    Some(WidgetId::MainTerminal)
                );
                let tid = self.state.active_terminal;
                match tid {
                    Some(tid) if over_body => self.link_under_pointer(x, y).map(|h| (tid, h)),
                    _ => None,
                }
            }
            _ => None,
        };
        if next == self.link_hover_state.hover {
            return false;
        }
        self.link_hover_state.hover = next;
        true
    }

    /// Phase A (from `sync_link_probes`): store finished hover probes, then
    /// recompute a held hover, since a probe result, new output or another
    /// active terminal can change it without a move. The frame being drawn
    /// shows the change; the cursor follows through `take_link_cursor_change`.
    pub(in crate::app) fn sync_link_hover(&mut self) {
        let cache = &mut self.link_hover_state;
        if !cache.pending.is_empty() {
            let now = Instant::now();
            let mut done = Vec::new();
            for (path, rx) in &cache.pending {
                match rx.try_recv() {
                    Ok(found) => done.push((path.clone(), Some(found))),
                    Err(TryRecvError::Disconnected) => done.push((path.clone(), None)),
                    Err(TryRecvError::Empty) => {}
                }
            }
            for (path, found) in done {
                cache.pending.remove(&path);
                if let Some(found) = found {
                    cache
                        .exists
                        .insert(path, (!matches!(found, Probe::Missing), now));
                }
            }
        }
        if self.link_hover_state.pointer.is_none() || !self.link_hover_state.held {
            return;
        }
        let before = self.link_hover_state.hover.is_some();
        if self.refresh_link_hover() {
            let now = self.link_hover_state.hover.is_some();
            if now != before {
                self.link_hover_state.cursor_change = Some(now);
            }
        }
    }

    /// A hover change Phase A made (`true` = show the hand), once.
    pub(in crate::app) fn take_link_cursor_change(&mut self) -> Option<bool> {
        self.link_hover_state.cursor_change.take()
    }

    /// Whether hover probes are still in flight (`test_wait_link_probes`).
    pub(in crate::app) fn link_hover_probes_pending(&self) -> bool {
        !self.link_hover_state.pending.is_empty()
    }

    /// The grid cell `(col, screen_row)` under client pixel `(x, y)`, or
    /// `None` off the active session's grid (unlike `pixel_to_cell`, which
    /// clamps).
    fn grid_cell_at(&self, x: i32, y: i32) -> Option<(u16, u16)> {
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (ox, oy) = self.main_terminal_grid_origin_dip()?;
        let session = self.active_session()?;
        let fx = (x as f32 - ox * z) / (cw * z);
        let fy = (y as f32 - oy * z) / (ch * z);
        if !(fx >= 0.0 && fy >= 0.0) {
            return None;
        }
        let (col, row) = (fx as u32, fy as u32);
        (col < u32::from(session.cols()) && row < u32::from(session.rows()))
            .then_some((col as u16, row as u16))
    }
}
