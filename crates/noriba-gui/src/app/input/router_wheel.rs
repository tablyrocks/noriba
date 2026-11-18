//! Wheel input of the shared `InputRouter`: the vertical wheel (pages,
//! sidebar, scrollback, TUI) and, from #230, the horizontal wheel (pages
//! only). Split out of `router.rs` to keep it under ~1,000 lines (#77).

use crate::viewer::mouse::ViewerMouseKind;

use super::super::{App, WheelOutcome};
use super::router::{InputHost, InputRouter};

impl InputRouter {
    pub fn on_wheel(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        delta_raw: i32,
        x: i32,
        y: i32,
        mods: u32,
    ) {
        app.dismiss_tooltip();
        if Self::over_page(app, host, x, y) {
            Self::forward_page_mouse(host, ViewerMouseKind::Wheel(delta_raw), x, y);
            return;
        }
        match app.handle_wheel(delta_raw, x, y, mods) {
            WheelOutcome::NoOp => {
                // Nothing changed on-screen: the accumulator is not yet at
                // a full notch (Precision Touchpad), or the notch could not
                // move the viewport (already at the live edge / oldest row).
            }
            WheelOutcome::LocalScrolled => {
                // Visible viewport changed; repaint via the normal path.
                app.invalidate();
            }
            WheelOutcome::PtyForwarded => {
                // Child will drive the next repaint via its wake, so no
                // invalidate here (avoids a redundant paint sandwich).
            }
        }
    }

    /// #230: a horizontal wheel (`WM_MOUSEHWHEEL`) scrolls only a page; the
    /// terminal and the sidebar have no horizontal scroll, so it is dropped
    /// there without a repaint.
    pub fn on_hwheel(
        &mut self,
        app: &mut App,
        host: &mut impl InputHost,
        delta_raw: i32,
        x: i32,
        y: i32,
    ) {
        if Self::over_page(app, host, x, y) {
            Self::forward_page_mouse(host, ViewerMouseKind::HWheel(delta_raw), x, y);
        }
    }
}
