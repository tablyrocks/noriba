//! Pure data types and decision functions for `App`: click routing,
//! error types, wheel outcomes, and the bell-dispatch matrix. Nothing
//! here touches a live `App`, `Session`, or Win32 handle — every
//! function is a pure transformation over its inputs, which is what
//! keeps `app/tests/*` able to exercise them without constructing an
//! `App`.

use std::time::Instant;

use noriba_terminal::{MouseTrackingMode, SelectionMode};

use crate::dispatch;
use crate::state::ids::TerminalId;
use crate::window::{MB_LEFT, MB_MIDDLE, MB_RIGHT, MOD_SHIFT, MouseButton as GuiMouseButton};

use super::BellStyle;

/// What `App::handle_mouse_*` decided to do with an incoming event.
/// The Runner uses this to know whether it should still drive its
/// selection-UI state machine (click count, drag flag) — `Pty` events
/// bypass the selection entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickRoute {
    Selection,
    Pty,
}

/// Pure decision function for click routing. Extracted so `mouse_route_tests`
/// can exercise the matrix without an `App` / `Terminal` / `Session`.
pub(crate) fn route_mouse_pure(tracking: MouseTrackingMode, mods: u32) -> ClickRoute {
    let shift = mods & MOD_SHIFT != 0;
    if tracking == MouseTrackingMode::Off || shift {
        ClickRoute::Selection
    } else {
        ClickRoute::Pty
    }
}

/// Pure decision function for `App::handle_mouse_drag`. Layers a
/// bare-hover filter on top of `route_mouse_pure`: xterm's ?1002
/// (ButtonEvent) tracking only reports motion *while a button is held* —
/// hover-only motion belongs to ?1003, a documented non-goal (spec §2) —
/// so any `WM_MOUSEMOVE` with no tracked button in `buttons` stays local
/// regardless of tracking mode or Shift.
pub(crate) fn drag_should_route_to_pty(
    tracking: MouseTrackingMode,
    buttons: u32,
    mods: u32,
) -> ClickRoute {
    if buttons & (MB_LEFT | MB_MIDDLE | MB_RIGHT) == 0 {
        return ClickRoute::Selection;
    }
    if tracking != MouseTrackingMode::ButtonEvent {
        return ClickRoute::Selection;
    }
    route_mouse_pure(tracking, mods)
}

/// The button a ?1002 motion report names (v0.4.15): the lowest held one,
/// left before middle before right, as xterm does. Callers only report
/// motion while a button is held; `Left` is the fallback for an empty mask.
pub(crate) fn drag_button(buttons: u32) -> GuiMouseButton {
    if buttons & MB_LEFT != 0 {
        GuiMouseButton::Left
    } else if buttons & MB_MIDDLE != 0 {
        GuiMouseButton::Middle
    } else if buttons & MB_RIGHT != 0 {
        GuiMouseButton::Right
    } else {
        GuiMouseButton::Left
    }
}

/// Keep only the held buttons whose press was forwarded to the PTY
/// (v0.4.15, spec §3.3.3): a mouse-tracking app must never see motion for
/// a button it never saw pressed. `pressed` is indexed like
/// `InputRouter::pressed_route` (0 = left, 1 = middle, 2 = right).
pub(crate) fn pty_pressed_buttons(buttons: u32, pressed: &[Option<ClickRoute>; 3]) -> u32 {
    [MB_LEFT, MB_MIDDLE, MB_RIGHT]
        .into_iter()
        .zip(pressed)
        .filter(|(_, route)| **route == Some(ClickRoute::Pty))
        .fold(0, |mask, (bit, _)| mask | (buttons & bit))
}

/// Turn a click count into the selection mode a user expects: single =
/// character, double = word, triple (or more) = line. Used by
/// `App::dispatch`'s `MainTerminalBody` arm; moved here from `main.rs`
/// in P3 Task 14 when the selection state machine folded into `dispatch`.
pub fn mode_for_click_count(count: u32) -> SelectionMode {
    match count {
        1 => SelectionMode::Character,
        2 => SelectionMode::Word,
        _ => SelectionMode::Line,
    }
}

/// Translate `dispatch`'s copy of `MouseButton` (lib-side, free of
/// `windows-rs`) into the window layer's (bin-side, Win32-facing) —
/// the inverse of `gui_to_dispatch_button` in `main.rs`. `App::dispatch`'s
/// `MainTerminalBody` arm needs this to reuse `handle_mouse_click`.
pub(super) fn dispatch_button_to_gui(b: dispatch::MouseButton) -> GuiMouseButton {
    match b {
        dispatch::MouseButton::Left => GuiMouseButton::Left,
        dispatch::MouseButton::Middle => GuiMouseButton::Middle,
        dispatch::MouseButton::Right => GuiMouseButton::Right,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("render: {0}")]
    Render(#[from] noriba_render::RenderError),
    #[error("pty: {0}")]
    Pty(#[from] noriba_pty::PtyError),
    #[error("font: {0}")]
    Font(#[from] noriba_render::FontError),
    /// Signals that the current frame was intentionally skipped because
    /// the child is inside a `?2026` synchronized update block. Not a
    /// true error — the caller (Runner) treats it as "arm the watchdog
    /// timer and try again shortly".
    #[error("sync output active, paint deferred")]
    SyncPending,
}

/// What `App::handle_wheel` decided to do with an incoming wheel event.
/// A three-state outcome so the Runner can invalidate the client area
/// only for `LocalScrolled` (where the visible viewport changed) and
/// skip repaint for `NoOp` (accumulator not yet at a full notch — a
/// common Precision Touchpad path — or a notch that could not move the
/// viewport) and `PtyForwarded` (the child will
/// drive the next repaint via `WM_NORIBA_WAKE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelOutcome {
    NoOp,
    LocalScrolled,
    PtyForwarded,
}

/// Active visual bell flash animation state (v0.4.4+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellFlashAnim {
    pub start_time: Instant,
    pub duration_ms: u32,
}

impl BellFlashAnim {
    /// Calculate current screen flash alpha at `now`.
    /// Starts at 0.25 at elapsed = 0ms and linearly fades to 0.0 at 120ms.
    /// Returns `None` if elapsed >= duration_ms (120ms).
    pub fn alpha_at(&self, now: Instant) -> Option<f32> {
        let duration = self.duration_ms as f32;
        if duration <= 0.0 {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.start_time).as_millis() as f32;
        if elapsed >= duration {
            None
        } else {
            Some(0.25 * (1.0 - elapsed / duration))
        }
    }
}

/// Actions decided by the 2x2 bell dispatch matrix (v0.4.4+).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BellDispatchActions {
    pub play_sound: bool,
    pub flash_screen: bool,
    pub flash_taskbar: bool,
    pub unread_terminals: Vec<TerminalId>,
}

/// Pure evaluation of the 2x2 bell dispatch matrix (Window State x Terminal State)
/// across active/inactive sessions.
pub fn evaluate_bell_dispatch(
    bell_style: BellStyle,
    is_window_active: bool,
    active_tid: Option<TerminalId>,
    session_bells: &[(TerminalId, u64)],
) -> BellDispatchActions {
    if bell_style == BellStyle::Off {
        return BellDispatchActions::default();
    }

    let mut any_bell = false;
    let mut active_bell = false;
    let mut unread_terminals = Vec::new();

    for &(tid, count) in session_bells {
        if count > 0 {
            any_bell = true;
            if Some(tid) == active_tid {
                active_bell = true;
            } else if (bell_style == BellStyle::All || bell_style == BellStyle::Visual)
                && !unread_terminals.contains(&tid)
            {
                unread_terminals.push(tid);
            }
        }
    }

    if !any_bell {
        return BellDispatchActions::default();
    }

    let play_sound = bell_style == BellStyle::All || bell_style == BellStyle::Audible;
    let flash_screen =
        active_bell && (bell_style == BellStyle::All || bell_style == BellStyle::Visual);
    let flash_taskbar =
        !is_window_active && (bell_style == BellStyle::All || bell_style == BellStyle::Visual);

    BellDispatchActions {
        play_sound,
        flash_screen,
        flash_taskbar,
        unread_terminals,
    }
}
