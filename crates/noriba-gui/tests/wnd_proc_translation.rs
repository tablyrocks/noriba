#![cfg(target_os = "windows")]
//! v0.4.17 layer (a): OS messages sent through the real `wnd_proc` to a
//! `RecordingHandler`, checking the translation into `WindowHandler` calls
//! and the real Win32 side effects (spec §3.4 / §3.6).

use noriba_gui::window::test_synth::{
    HandlerHarness, KeyState, RecordedOp, RecordingHandler, install_handler_for_test,
};
use noriba_gui::window::{MOD_ALT, MOD_CTRL, MOD_SHIFT, Window};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsWindow, SC_CLOSE, WM_CLOSE, WM_KEYDOWN, WM_SYSCOMMAND,
};

const VK_A: u32 = 0x41;
const VK_F5: u32 = 0x74;
const VK_T: u32 = 0x54;

fn harness() -> HandlerHarness<RecordingHandler> {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut h = install_handler_for_test(window, RecordingHandler::default());
    h.handler_mut().take();
    h
}

fn shown_harness() -> HandlerHarness<RecordingHandler> {
    let window = Window::create_test_with_real_proc_shown().expect("shown test window");
    let mut h = install_handler_for_test(window, RecordingHandler::default());
    h.handler_mut().take();
    h
}

// ---- WEV-001: keys ----------------------------------------------------------

#[test]
fn key_down_carries_the_thread_keyboard_state_modifiers() {
    let mut h = harness();
    let _keys = KeyState::set(MOD_CTRL | MOD_SHIFT);
    h.key_down(VK_T);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::KeyDown {
            vk: VK_T,
            mods: MOD_CTRL | MOD_SHIFT
        }]
    );
}

#[test]
fn key_down_without_modifiers_reports_none() {
    let mut h = harness();
    let _keys = KeyState::set(0);
    h.key_down(VK_A);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::KeyDown { vk: VK_A, mods: 0 }]
    );
}

#[test]
fn char_messages_arrive_one_utf16_unit_at_a_time() {
    let mut h = harness();
    // U+1F600 is a surrogate pair; WM_CHAR delivers each unit separately.
    h.text("a\u{1F600}");
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::Char(0x61),
            RecordedOp::Char(0xD83D),
            RecordedOp::Char(0xDE00),
        ]
    );
}

#[test]
fn key_up_is_forwarded() {
    let mut h = harness();
    h.key_up(VK_A);
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::KeyUp(VK_A)]);
}

// ---- WEV-002: Alt / system keys ---------------------------------------------

#[test]
fn sys_key_down_sets_alt_from_the_context_bit() {
    let mut h = harness();
    let _keys = KeyState::set(0); // GetKeyState says no Alt; bit 29 must win
    h.sys_key_down(VK_A, true);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::SysKeyDown {
            vk: VK_A,
            mods: MOD_ALT
        }]
    );
}

#[test]
fn sys_command_close_reaches_close_request_through_def_window_proc() {
    let mut h = harness();
    // The title-bar X / system-menu Close: our WM_SYSCOMMAND arm forwards
    // SC_CLOSE to DefWindowProcW, which sends WM_CLOSE synchronously.
    h.send(WM_SYSCOMMAND, SC_CLOSE as usize, 0);
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::CloseRequest]);
    assert!(
        unsafe { IsWindow(Some(h.hwnd())) }.as_bool(),
        "the handler decides; the window stays"
    );
}

#[test]
fn other_sys_keys_do_not_close() {
    let mut h = harness();
    h.sys_key_down(VK_F5, true);
    h.pump();
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::SysKeyDown {
            vk: VK_F5,
            mods: MOD_ALT
        }]
    );
}

#[test]
fn close_only_requests_close() {
    let mut h = harness();
    assert_eq!(h.send(WM_CLOSE, 0, 0), 0);
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::CloseRequest]);
    assert!(unsafe { IsWindow(Some(h.hwnd())) }.as_bool());
}

// ---- harness hygiene (Review Focus 1 / 2) -----------------------------------

#[test]
fn harness_drop_unregisters_and_a_second_harness_works_on_the_same_thread() {
    let first = harness();
    let first_hwnd = first.hwnd();
    drop(first);
    assert!(
        !unsafe { IsWindow(Some(first_hwnd)) }.as_bool(),
        "the window is destroyed"
    );
    let mut second = harness();
    second.key_down(VK_A);
    assert_eq!(second.handler_mut().take().len(), 1);
}

#[test]
fn a_message_sent_with_no_harness_reaches_no_handler() {
    let window = Window::create_test_with_real_proc().expect("window");
    // No handler installed: wnd_proc must still answer (call_handler -> None).
    let r = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            window.hwnd(),
            WM_KEYDOWN,
            Some(windows::Win32::Foundation::WPARAM(VK_A as usize)),
            Some(windows::Win32::Foundation::LPARAM(1)),
        )
    };
    assert_eq!(r.0, 0);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(window.hwnd());
    }
}

#[test]
fn shown_test_window_does_not_take_the_foreground() {
    let before = unsafe { GetForegroundWindow() };
    let h = shown_harness();
    assert_eq!(unsafe { GetForegroundWindow() }, before);
    assert_ne!(unsafe { GetForegroundWindow() }, h.hwnd());
}
