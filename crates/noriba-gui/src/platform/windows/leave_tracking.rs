//! `WM_MOUSELEAVE` for the main window (#3). A move arms `TME_LEAVE` once
//! per enter, so `InputRouter::on_mouse_leave` runs when the pointer leaves
//! the client area (the link hover must not stay at the last position).
//!
//! While noriba holds the mouse capture (a drag), Win32 posts a leave as soon
//! as `SetCapture` runs with tracking armed; that leave is dropped and the
//! tracking is re-armed when the capture is released, so a release outside
//! the window still yields one. Test windows record the arm without calling
//! `TrackMouseEvent`: Windows would post a leave whenever the real cursor is
//! elsewhere, making tests depend on it.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow};

thread_local! {
    /// The window whose leave tracking is armed (raw `HWND`, 0 = none).
    static ARMED: Cell<isize> = const { Cell::new(0) };
}

/// A move over `hwnd`: arm the leave tracking unless it already is, a
/// capture is held, or `hwnd` is an owned (modal) window.
pub(super) fn on_move(hwnd: HWND) {
    if is_armed(hwnd) || holds_capture(hwnd) || is_owned(hwnd) {
        return;
    }
    if super::is_test_window(hwnd) {
        ARMED.set(hwnd.0 as isize);
        return;
    }
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: `tme` is a valid, initialised TRACKMOUSEEVENT for this call.
    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
        ARMED.set(hwnd.0 as isize);
    }
}

/// The capture was released: arm again (posts a leave at once when the
/// pointer is already outside).
pub(super) fn on_capture_released(hwnd: HWND) {
    ARMED.set(0);
    on_move(hwnd);
}

/// `WM_MOUSELEAVE` for `hwnd`: tracking has ended. Whether the leave is a
/// real one to deliver (not the one `SetCapture` causes during a drag).
pub(super) fn on_leave(hwnd: HWND) -> bool {
    if is_armed(hwnd) {
        ARMED.set(0);
    }
    !holds_capture(hwnd)
}

/// Whether `hwnd`'s leave tracking is armed.
pub(super) fn is_armed(hwnd: HWND) -> bool {
    ARMED.get() == hwnd.0 as isize
}

fn holds_capture(hwnd: HWND) -> bool {
    // SAFETY: GetCapture has no preconditions.
    unsafe { GetCapture() == hwnd }
}

/// A modal window (owned by the main one); its leaves are not forwarded.
fn is_owned(hwnd: HWND) -> bool {
    // SAFETY: GetWindow on a window of this thread.
    unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|o| !o.0.is_null())
}
