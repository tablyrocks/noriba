//! Letting WebView2 creations finish before `main` returns, shared by the
//! viewer and the browser hosts.

use windows::Win32::Foundation::HWND;

/// Pump this thread's messages until `creating()` is false or `limit`
/// passed, applying the creation's callbacks as they arrive (`flush`, once
/// per window in `windows()`). Runs after the event loop returned, and the
/// App must not run again: posted messages for noriba's own windows are
/// dropped, WebView2's are dispatched. The caller has suspended the handler.
pub(in crate::platform::windows) fn settle_until(
    limit: std::time::Duration,
    creating: impl Fn() -> bool,
    windows: impl Fn() -> Vec<isize>,
    flush: impl Fn(isize),
) {
    use windows::Win32::Graphics::Gdi::ValidateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
        TranslateMessage, WM_PAINT,
    };
    let deadline = std::time::Instant::now() + limit;
    while creating() && std::time::Instant::now() < deadline {
        let hosts = windows();
        let own = |w: HWND| {
            hosts.iter().any(|k| {
                crate::platform::windows::modal::is_own_window(
                    HWND(*k as *mut core::ffi::c_void),
                    w,
                )
            })
        };
        // Bounded: a message source that never runs dry cannot hold the exit.
        for _ in 0..256 {
            let mut msg = MSG::default();
            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            if own(msg.hwnd) {
                if msg.message == WM_PAINT {
                    // Otherwise it is generated again at once.
                    let _ = unsafe { ValidateRect(Some(msg.hwnd), None) };
                }
                continue;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for k in &hosts {
            flush(*k);
        }
        unsafe {
            MsgWaitForMultipleObjects(None, false, 10, QS_ALLINPUT);
        }
    }
}
