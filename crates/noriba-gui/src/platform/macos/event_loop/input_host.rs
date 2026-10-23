//! `MacInputHost`: the AppKit services `InputRouter` asks for.

use std::time::Duration;

use objc2_app_kit::NSCursor;

use crate::app::{CursorShape, InputHost};
use crate::platform::macos::input::ns_modifiers_to_mods;
use crate::platform::macos::os_state;
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::timer::{arm_sync_watchdog, cancel_sync_watchdog};

/// Double-click drift tolerance in DIP. AppKit exposes no system metric
/// for it; 4 DIP matches the Windows default (`SM_CXDOUBLECLK` = 4 px at
/// 96 DPI).
const DOUBLE_CLICK_SLOP_DIP: f64 = 4.0;

/// Fallback when `NSEvent.doubleClickInterval` reports a non-positive or
/// non-finite value (Windows' default `GetDoubleClickTime`).
const FALLBACK_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// AppKit implementation of the OS services `InputRouter` needs.
pub struct MacInputHost {
    redraw: RedrawScheduler,
    /// Current backing scale factor, for the DIP → physical slop.
    pub(super) scale: f64,
}

impl MacInputHost {
    pub fn new(redraw: RedrawScheduler, scale: f64) -> Self {
        Self { redraw, scale }
    }
}

impl InputHost for MacInputHost {
    fn set_cursor(&mut self, shape: CursorShape) {
        let cursor = match shape {
            CursorShape::Arrow => NSCursor::arrowCursor(),
            // The replacement (`columnResizeCursorInDirections:`) is
            // macOS 15+ only; this one works on every supported release.
            #[allow(deprecated)]
            CursorShape::ResizeLeftRight => NSCursor::resizeLeftRightCursor(),
            // The WKWebView takes the pointer itself on macOS, so the
            // router never asks for the page's cursor here.
            CursorShape::Page => NSCursor::arrowCursor(),
            CursorShape::Hand => NSCursor::pointingHandCursor(),
        };
        cursor.set();
    }

    fn double_click_interval(&self) -> Duration {
        let secs = os_state::double_click_interval();
        if secs.is_finite() && secs > 0.0 {
            Duration::from_secs_f64(secs)
        } else {
            FALLBACK_DOUBLE_CLICK_INTERVAL
        }
    }

    fn double_click_slop(&self) -> (i32, i32) {
        let px = ((DOUBLE_CLICK_SLOP_DIP * self.scale).round() as i32).max(1);
        (px, px)
    }

    fn live_modifiers(&self) -> u32 {
        ns_modifiers_to_mods(os_state::modifier_flags())
    }

    fn arm_sync_watchdog(&mut self) {
        arm_sync_watchdog(&self.redraw);
    }

    fn cancel_sync_watchdog(&mut self) {
        cancel_sync_watchdog();
    }
}
