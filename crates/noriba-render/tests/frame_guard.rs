//! `D2dFrame` must call EndDraw exactly once, including on the path where
//! the caller drops it instead of ending (and presenting) it.
//!
//! This is the only automated proof that an early `?` between BeginDraw
//! and EndDraw cannot brick rendering: without the guard, the next
//! BeginDraw fails with D2DERR_WRONG_STATE and the process never paints
//! again.

#![cfg(target_os = "windows")]

use noriba_render::d2d::D2dBackend;
use noriba_render::{RenderBackend, RenderFrame};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassExW, WINDOW_EX_STYLE, WNDCLASSEXW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR};

/// `windows-rs` exports `DefWindowProcW` as a plain Rust wrapper (not an
/// `extern "system"` fn pointer), so it cannot be assigned directly to
/// `WNDCLASSEXW::lpfnWndProc`. This thin `extern "system"` shim is the
/// same pattern `noriba-gui`'s `wnd_proc` uses.
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A never-shown top-level window. DirectComposition needs a real HWND;
/// a message-only window cannot host a composition target, so this is a
/// WS_POPUP window that is simply never given SW_SHOW.
fn hidden_window() -> HWND {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).expect("GetModuleHandleW").into();
        let class_name = HSTRING::from("NoribaRenderFrameGuardTest");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // A second RegisterClassExW for the same name returns 0; that is
        // fine because the class from the first call is still valid.
        RegisterClassExW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            Some(hinstance),
            None,
        )
        .expect("CreateWindowExW")
    }
}

#[test]
fn a_dropped_frame_leaves_the_context_reusable() {
    let hwnd = hidden_window();
    let mut backend = D2dBackend::new(hwnd, 64, 64, 1.0).expect("D2dBackend::new");

    // Frame 1: dropped without end_frame, simulating an early `?`.
    {
        let _frame = backend.begin_frame(1.0).expect("begin_frame");
    }
    assert_eq!(backend.present_count(), 0, "a dropped frame never presents");

    // Frame 2: must still be able to begin and present. Without the
    // Drop impl this fails with D2DERR_WRONG_STATE.
    let frame = backend.begin_frame(1.0).expect("begin_frame");
    frame
        .end_frame()
        .expect("second frame should present cleanly");
    assert_eq!(backend.present_count(), 1);
}

#[test]
fn consecutive_presented_frames_succeed() {
    let hwnd = hidden_window();
    let mut backend = D2dBackend::new(hwnd, 64, 64, 1.0).expect("D2dBackend::new");

    for i in 1..=3 {
        let frame = backend.begin_frame(1.0).expect("begin_frame");
        frame.end_frame().expect("frame should present cleanly");
        assert_eq!(backend.present_count(), i, "end_frame presents");
    }
}
