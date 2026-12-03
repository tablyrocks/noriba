#![cfg(target_os = "windows")]
//! v0.4.17 layer (a): OS messages sent through the real `wnd_proc` to a
//! `RecordingHandler`, checking the translation into `WindowHandler` calls
//! and the real Win32 side effects (spec §3.4 / §3.6).

use noriba_gui::window::test_synth::{
    HandlerHarness, KeyState, RecordedOp, RecordingHandler, install_handler_for_test,
};
use noriba_gui::window::{MOD_ALT, MOD_CTRL, MOD_SHIFT, Window};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsWindow, SC_CLOSE, WM_CLOSE, WM_KEYDOWN, WM_SYSCHAR, WM_SYSCOMMAND,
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
            mods: MOD_CTRL | MOD_SHIFT,
            repeat: 1,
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
        vec![RecordedOp::KeyDown {
            vk: VK_A,
            mods: 0,
            repeat: 1,
        }]
    );
}

#[test]
fn key_down_and_char_carry_the_lparam_repeat_count() {
    let mut h = harness();
    let _keys = KeyState::set(0);
    h.key_down_repeat(VK_A, 5);
    h.char_repeat(0x61, 5);
    // Bits 16+ (scan code, flags) are not part of the count.
    h.send(WM_KEYDOWN, VK_A as usize, 0x001E_0003);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::KeyDown {
                vk: VK_A,
                mods: 0,
                repeat: 5,
            },
            RecordedOp::Char(0x61, 5),
            RecordedOp::KeyDown {
                vk: VK_A,
                mods: 0,
                repeat: 3,
            },
        ]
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
            RecordedOp::Char(0x61, 1),
            RecordedOp::Char(0xD83D, 1),
            RecordedOp::Char(0xDE00, 1),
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
            mods: MOD_ALT,
            repeat: 1,
        }]
    );
}

// ---- START-010: single-instance activation request (v0.4.21) ---------------

#[test]
fn a_posted_single_instance_activation_request_reaches_wnd_proc_and_is_recorded() {
    let mut h = harness();
    // The same post a second noriba makes; the test window records the
    // request instead of taking the foreground.
    h.window().test_request_activation();
    h.pump();
    assert_eq!(h.window().test_activation_requests(), 1);
    assert!(
        h.handler_mut().take().is_empty(),
        "handled in wnd_proc, not by the App"
    );
}

#[test]
fn sys_char_is_forwarded_and_consumed() {
    let mut h = harness();
    h.sys_char(u16::from(b'b'));
    h.pump();
    // Forwarded as-is; consuming it keeps DefWindowProc from raising a
    // menu-mnemonic SC_KEYMENU (which would reach no handler op either).
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::SysChar(u16::from(b'b'), 1)]
    );
}

#[test]
fn sys_char_carries_the_lparam_repeat_count() {
    let mut h = harness();
    h.send(WM_SYSCHAR, usize::from(b'b'), 5 | (1 << 29));
    h.pump();
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::SysChar(u16::from(b'b'), 5)]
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
            mods: MOD_ALT,
            repeat: 1,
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

// ---- WEV-006 / WEV-007: IME ---------------------------------------------------

use noriba_gui::window::override_ime_reader_for_test;
use noriba_gui::window::test_synth::FakeImeReader;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::Ime::{
    GCS_COMPSTR, GCS_RESULTSTR, IMECHARPOSITION, IMR_DOCUMENTFEED, IMR_QUERYCHARPOSITION,
    RECONVERTSTRING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_REQUEST, WM_IME_STARTCOMPOSITION,
};

fn fake_ime(reader: FakeImeReader) -> noriba_gui::window::ImeReaderGuard {
    override_ime_reader_for_test(Box::new(reader))
}

#[test]
fn composition_string_attrs_clauses_and_cursor_reach_the_handler() {
    let mut h = harness();
    let _ime = fake_ime(FakeImeReader {
        comp: Some("にほんご".into()),
        attrs: vec![1, 1, 0, 0],
        clauses: vec![0, 2, 4],
        cursor: 2,
        ..Default::default()
    });
    h.send(WM_IME_COMPOSITION, 0, GCS_COMPSTR.0 as isize);
    assert_eq!(
        h.handler_mut().take_without_queries(),
        vec![RecordedOp::ImeComposition {
            text: "にほんご".into(),
            attrs: vec![1, 1, 0, 0],
            clauses: vec![0, 2, 4],
            cursor_wchar: 2,
        }]
    );
}

#[test]
fn result_string_reaches_the_handler() {
    let mut h = harness();
    let _ime = fake_ime(FakeImeReader {
        result: Some("日本語".into()),
        ..Default::default()
    });
    h.send(WM_IME_COMPOSITION, 0, GCS_RESULTSTR.0 as isize);
    assert_eq!(
        h.handler_mut().take_without_queries(),
        vec![RecordedOp::ImeResult("日本語".into())]
    );
}

#[test]
fn result_and_composition_in_one_message_arrive_result_first() {
    let mut h = harness();
    let _ime = fake_ime(FakeImeReader {
        result: Some("確定".into()),
        comp: Some("み".into()),
        ..Default::default()
    });
    h.send(
        WM_IME_COMPOSITION,
        0,
        (GCS_RESULTSTR.0 | GCS_COMPSTR.0) as isize,
    );
    let ops = h.handler_mut().take_without_queries();
    assert_eq!(ops.len(), 2, "{ops:?}");
    assert_eq!(ops[0], RecordedOp::ImeResult("確定".into()));
    assert!(matches!(&ops[1], RecordedOp::ImeComposition { text, .. } if text == "み"));
}

#[test]
fn an_empty_result_is_not_forwarded() {
    let mut h = harness();
    let _ime = fake_ime(FakeImeReader::default());
    h.send(WM_IME_COMPOSITION, 0, GCS_RESULTSTR.0 as isize);
    assert_eq!(h.handler_mut().take_without_queries(), vec![]);
}

#[test]
fn start_and_end_composition_are_forwarded() {
    let mut h = harness();
    h.handler_mut().ime_pos = Some((5, 6));
    h.send(WM_IME_STARTCOMPOSITION, 0, 0);
    h.send(WM_IME_ENDCOMPOSITION, 0, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::ImeStart,
            RecordedOp::ImeQueryPos,
            RecordedOp::ImeEnd
        ],
        "start also re-anchors the composition window"
    );
}

#[test]
fn query_char_position_returns_screen_coordinates_and_line_height() {
    let mut h = harness();
    h.handler_mut().char_pos = Some((10, 20, 8, 16));
    let mut icp = IMECHARPOSITION {
        dwSize: std::mem::size_of::<IMECHARPOSITION>() as u32,
        dwCharPos: 2,
        ..Default::default()
    };
    let r = h.send(
        WM_IME_REQUEST,
        IMR_QUERYCHARPOSITION as usize,
        &mut icp as *mut _ as isize,
    );
    assert_eq!(r, 1);
    let mut expected = POINT { x: 10, y: 20 };
    let _ = unsafe { ClientToScreen(h.hwnd(), &mut expected) };
    assert_eq!((icp.pt.x, icp.pt.y), (expected.x, expected.y));
    assert_eq!(icp.cLineHeight, 16);
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::ImeQueryCharPos(2)]);
}

#[test]
fn query_char_position_without_an_answer_falls_back_to_def_window_proc() {
    let mut h = harness();
    let mut icp = IMECHARPOSITION {
        dwSize: std::mem::size_of::<IMECHARPOSITION>() as u32,
        ..Default::default()
    };
    let r = h.send(
        WM_IME_REQUEST,
        IMR_QUERYCHARPOSITION as usize,
        &mut icp as *mut _ as isize,
    );
    assert_eq!(
        r, 0,
        "DefWindowProcW answers 0 for an unhandled IME request"
    );
    assert_eq!((icp.pt.x, icp.pt.y, icp.cLineHeight), (0, 0, 0));
}

#[test]
fn document_feed_answers_the_size_query_and_fills_the_buffer() {
    let mut h = harness();
    h.handler_mut().doc_feed = Some("ls -la".into());
    let header = std::mem::size_of::<RECONVERTSTRING>();
    let total = h.send(WM_IME_REQUEST, IMR_DOCUMENTFEED as usize, 0);
    assert_eq!(total as usize, header + 6 * 2);
    // u64 storage keeps the RECONVERTSTRING header aligned.
    let mut buf = vec![0u64; (total as usize).div_ceil(8)];
    let r = h.send(
        WM_IME_REQUEST,
        IMR_DOCUMENTFEED as usize,
        buf.as_mut_ptr() as isize,
    );
    assert_eq!(r, total);
    let rc = unsafe { &*(buf.as_ptr() as *const RECONVERTSTRING) };
    assert_eq!(rc.dwStrLen, 6);
    assert_eq!(rc.dwStrOffset as usize, header);
    let text = unsafe {
        std::slice::from_raw_parts((buf.as_ptr() as *const u8).add(header) as *const u16, 6)
    };
    assert_eq!(String::from_utf16(text).unwrap(), "ls -la");
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::ImeDocumentFeed, RecordedOp::ImeDocumentFeed]
    );
}

// ---- WEV-003: mouse buttons, motion and the shared capture -------------------

use noriba_gui::window::{MB_LEFT, MB_RIGHT, MouseButton};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_LBUTTON, MK_RBUTTON, MK_SHIFT};
use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

const LBTN: u32 = MK_LBUTTON.0;
const RBTN: u32 = MK_RBUTTON.0;

fn captured(h: &HandlerHarness<RecordingHandler>) -> bool {
    (unsafe { GetCapture() }) == h.hwnd()
}

#[test]
fn mouse_buttons_carry_signed_client_coordinates_and_modifiers() {
    let mut h = harness();
    let _keys = KeyState::set(MOD_SHIFT);
    h.mouse(WM_LBUTTONDOWN, -5, 12, LBTN);
    h.mouse(WM_LBUTTONUP, 30, -2, 0);
    h.mouse(WM_RBUTTONDOWN, 7, 8, RBTN);
    h.mouse(WM_RBUTTONUP, 7, 8, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::MouseDown {
                button: MouseButton::Left,
                x: -5,
                y: 12,
                mods: MOD_SHIFT
            },
            RecordedOp::MouseUp {
                button: MouseButton::Left,
                x: 30,
                y: -2
            },
            RecordedOp::MouseDown {
                button: MouseButton::Right,
                x: 7,
                y: 8,
                mods: MOD_SHIFT
            },
            RecordedOp::MouseUp {
                button: MouseButton::Right,
                x: 7,
                y: 8
            },
        ]
    );
}

#[test]
fn mouse_move_maps_mk_bits_to_buttons_and_mods() {
    let mut h = harness();
    h.mouse(
        WM_MOUSEMOVE,
        40,
        50,
        LBTN | RBTN | MK_SHIFT.0 | MK_CONTROL.0,
    );
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::MouseMove {
            x: 40,
            y: 50,
            buttons: MB_LEFT | MB_RIGHT,
            mods: MOD_SHIFT | MOD_CTRL,
        }]
    );
}

#[test]
fn left_then_right_capture_is_released_only_after_the_last_button() {
    let mut h = harness();
    h.mouse(WM_LBUTTONDOWN, 10, 10, LBTN);
    assert!(captured(&h), "a left press captures the mouse");
    h.mouse(WM_RBUTTONDOWN, 10, 10, LBTN | RBTN);
    h.mouse(WM_LBUTTONUP, 10, 10, RBTN);
    assert!(captured(&h), "right is still held: keep the capture");
    h.mouse(WM_RBUTTONUP, 10, 10, 0);
    assert!(!captured(&h), "the last release frees the capture");
}

#[test]
fn right_then_left_capture_is_released_only_after_the_last_button() {
    let mut h = harness();
    h.mouse(WM_LBUTTONDOWN, 10, 10, LBTN);
    h.mouse(WM_RBUTTONDOWN, 10, 10, LBTN | RBTN);
    h.mouse(WM_RBUTTONUP, 10, 10, LBTN);
    assert!(captured(&h), "left is still held: keep the capture");
    h.mouse(WM_LBUTTONUP, 10, 10, 0);
    assert!(!captured(&h), "the last release frees the capture");
}

// ---- WEV-004: wheel -----------------------------------------------------------

#[test]
fn wheel_converts_screen_to_client_and_keeps_small_deltas() {
    let mut h = harness();
    h.wheel(15, 100, 60, MK_CONTROL.0);
    h.wheel(-120, 3, 4, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::Wheel {
                delta_raw: 15,
                x: 100,
                y: 60,
                mods: MOD_CTRL
            },
            RecordedOp::Wheel {
                delta_raw: -120,
                x: 3,
                y: 4,
                mods: 0
            },
        ]
    );
}

#[test]
fn zero_wheel_delta_sends_nothing() {
    let mut h = harness();
    h.wheel(0, 1, 1, 0);
    assert_eq!(h.handler_mut().take(), vec![]);
}

#[test]
fn hwheel_converts_screen_to_client_and_keeps_small_deltas() {
    let mut h = harness();
    h.hwheel(15, 100, 60);
    h.hwheel(-120, 3, 4);
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::HWheel {
                delta_raw: 15,
                x: 100,
                y: 60,
            },
            RecordedOp::HWheel {
                delta_raw: -120,
                x: 3,
                y: 4,
            },
        ]
    );
}

#[test]
fn zero_hwheel_delta_sends_nothing() {
    let mut h = harness();
    h.hwheel(0, 1, 1);
    assert_eq!(h.handler_mut().take(), vec![]);
}

// ---- WEV-005: file drop -------------------------------------------------------

#[test]
fn dropped_files_arrive_with_their_paths_and_point() {
    let mut h = harness();
    h.drop_files(&[r"C:\作業\my file.txt", r"D:\b.txt"], (33, 44));
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::DropFiles {
            paths: vec![r"C:\作業\my file.txt".into(), r"D:\b.txt".into()],
            x: 33,
            y: 44,
        }]
    );
}

#[test]
fn an_empty_drop_sends_nothing() {
    let mut h = harness();
    h.drop_files(&[], (1, 1));
    assert_eq!(h.handler_mut().take(), vec![]);
}

#[test]
fn key_state_guard_resets_the_thread_keyboard_state() {
    let mut h = harness();
    {
        let _keys = KeyState::set(MOD_CTRL | MOD_ALT | MOD_SHIFT);
    }
    h.mouse(WM_LBUTTONDOWN, 1, 1, LBTN);
    h.mouse(WM_LBUTTONUP, 1, 1, 0);
    assert!(matches!(
        h.handler_mut().take()[0],
        RecordedOp::MouseDown { mods: 0, .. }
    ));
}

// ---- WEV-008: window state ------------------------------------------------------

use noriba_gui::window::test_synth::make_lparam;
use noriba_gui::window::{
    WM_NORIBA_ANIM_TICK, WM_NORIBA_BLINK, WM_NORIBA_SYNC_TIMER_ID, WM_NORIBA_WAKE,
    test_status_item_recolor_requests,
};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{GetUpdateRect, InvalidateRect};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, PBT_APMPOWERSTATUSCHANGE, PBT_APMSUSPEND, SC_KEYMENU, SIZE_MAXIMIZED,
    SIZE_MINIMIZED, SIZE_RESTORED, WA_CLICKACTIVE, WA_INACTIVE, WM_ACTIVATE, WM_DPICHANGED,
    WM_MOVE, WM_PAINT, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER,
};

fn has_update_region(h: &HandlerHarness<RecordingHandler>) -> bool {
    unsafe { GetUpdateRect(h.hwnd(), None, false) }.as_bool()
}

#[test]
fn size_minimized_reports_minimize_then_resize() {
    let mut h = harness();
    h.send(WM_SIZE, SIZE_MINIMIZED as usize, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::Minimize, RecordedOp::Resize { w: 0, h: 0 }]
    );
}

#[test]
fn size_restored_and_maximized_report_restore_then_resize() {
    let mut h = harness();
    h.send(WM_SIZE, SIZE_RESTORED as usize, make_lparam(640, 480));
    h.send(WM_SIZE, SIZE_MAXIMIZED as usize, make_lparam(1920, 1000));
    assert_eq!(
        h.handler_mut().take(),
        vec![
            RecordedOp::Restore,
            RecordedOp::Resize { w: 640, h: 480 },
            RecordedOp::Restore,
            RecordedOp::Resize { w: 1920, h: 1000 },
        ]
    );
}

#[test]
fn activate_click_active_counts_as_active() {
    let mut h = harness();
    h.send(WM_ACTIVATE, WA_CLICKACTIVE as usize, 0);
    h.send(WM_ACTIVATE, WA_INACTIVE as usize, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::Activate(true), RecordedOp::Activate(false)]
    );
}

#[test]
fn move_carries_signed_coordinates() {
    let mut h = harness();
    h.send(WM_MOVE, 0, make_lparam(-1920, 40));
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::Move { x: -1920, y: 40 }]
    );
}

#[test]
fn sc_keymenu_answers_zero_without_reaching_the_handler() {
    let mut h = harness();
    assert_eq!(h.send(WM_SYSCOMMAND, SC_KEYMENU as usize, 0), 0);
    h.pump();
    assert_eq!(h.handler_mut().take(), vec![]);
}

// ---- WEV-009: DPI, settings, power, timer ----------------------------------------

#[test]
fn dpi_changed_applies_the_suggested_rect() {
    let mut h = harness();
    let rect = RECT {
        left: 10,
        top: 20,
        right: 810,
        bottom: 620,
    };
    h.send(
        WM_DPICHANGED,
        144 | (144 << 16),
        &rect as *const RECT as isize,
    );
    let mut now = RECT::default();
    unsafe { GetWindowRect(h.hwnd(), &mut now) }.expect("GetWindowRect");
    assert_eq!(
        (now.left, now.top, now.right, now.bottom),
        (10, 20, 810, 620)
    );
    let ops = h.handler_mut().take();
    assert_eq!(
        ops.last(),
        Some(&RecordedOp::DpiChanged {
            scale: 1.5,
            rect: (10, 20, 810, 620)
        }),
        "{ops:?}"
    );
}

#[test]
fn setting_change_reacts_only_to_wheel_scroll_lines() {
    let mut h = harness();
    const SPI_SETWHEELSCROLLLINES: usize = 0x0069;
    const SPI_SETDESKWALLPAPER: usize = 0x0014;
    h.send(WM_SETTINGCHANGE, SPI_SETDESKWALLPAPER, 0);
    h.send(WM_SETTINGCHANGE, SPI_SETWHEELSCROLLLINES, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::SettingsWheelChanged]
    );
}

#[test]
fn setting_change_reports_the_os_appearance_only_for_immersive_color_set() {
    let mut h = harness();
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let colors = wide("ImmersiveColorSet");
    let policy = wide("Policy");
    h.send(WM_SETTINGCHANGE, 0, policy.as_ptr() as isize);
    h.send(WM_SETTINGCHANGE, 0, 0);
    let recolors = test_status_item_recolor_requests();
    h.send(WM_SETTINGCHANGE, 0, colors.as_ptr() as isize);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::OsAppearanceChanged]
    );
    assert_eq!(test_status_item_recolor_requests(), recolors + 1);
}

#[test]
fn an_appearance_change_recolors_the_tray_even_while_the_handler_is_suspended() {
    let mut h = harness();
    let colors: Vec<u16> = "ImmersiveColorSet".encode_utf16().chain([0]).collect();
    let recolors = test_status_item_recolor_requests();
    h.send_with_handler_suspended(WM_SETTINGCHANGE, 0, colors.as_ptr() as isize);
    assert!(
        h.handler_mut().take().is_empty(),
        "the handler is not called"
    );
    assert_eq!(test_status_item_recolor_requests(), recolors + 1);
}

#[test]
fn power_broadcast_reports_status_change_and_returns_true() {
    let mut h = harness();
    assert_eq!(h.send(WM_POWERBROADCAST, PBT_APMSUSPEND as usize, 0), 1);
    assert_eq!(
        h.send(WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE as usize, 0),
        1
    );
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::PowerChange]);
}

#[test]
fn sync_timer_invalidates_the_window() {
    let mut h = shown_harness();
    h.send(WM_PAINT, 0, 0); // validate whatever ShowWindow left
    h.handler_mut().take();
    assert!(!has_update_region(&h));
    h.send(WM_TIMER, WM_NORIBA_SYNC_TIMER_ID, 0);
    assert!(
        has_update_region(&h),
        "the sync watchdog asks for a repaint"
    );
}

// ---- WEV-010: noriba messages and paint ------------------------------------------

#[test]
fn wake_on_an_iconic_window_paints_synchronously() {
    let mut h = harness();
    h.minimize_no_activate();
    assert!(unsafe { IsIconic(h.hwnd()) }.as_bool());
    h.handler_mut().take();
    h.send(WM_NORIBA_WAKE, 0, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::Paint],
        "a 0x0 iconic client area never gets WM_PAINT, so wake paints directly (v0.4.7 QA-6)"
    );
}

#[test]
fn wake_on_a_normal_window_invalidates_instead_of_painting() {
    let mut h = shown_harness();
    h.send(WM_PAINT, 0, 0);
    h.handler_mut().take();
    h.send(WM_NORIBA_WAKE, 0, 0);
    assert_eq!(h.handler_mut().take(), vec![], "no synchronous paint");
    assert!(
        has_update_region(&h),
        "the paint is scheduled through the update region"
    );
}

#[test]
fn blink_and_anim_ticks_are_forwarded() {
    let mut h = harness();
    h.send(WM_NORIBA_BLINK, 0, 0);
    h.send(WM_NORIBA_ANIM_TICK, 0, 0);
    assert_eq!(
        h.handler_mut().take(),
        vec![RecordedOp::BlinkTick, RecordedOp::AnimTick]
    );
}

#[test]
fn paint_validates_the_update_region() {
    let mut h = shown_harness();
    unsafe {
        let _ = InvalidateRect(Some(h.hwnd()), None, false);
    }
    assert!(has_update_region(&h));
    h.send(WM_PAINT, 0, 0);
    assert_eq!(h.handler_mut().take(), vec![RecordedOp::Paint]);
    assert!(!has_update_region(&h), "ValidateRect stops a WM_PAINT spin");
}

#[test]
fn minimize_and_restore_do_not_take_the_foreground() {
    let before = unsafe { GetForegroundWindow() };
    let mut h = harness();
    h.minimize_no_activate();
    h.restore_no_activate();
    assert_eq!(unsafe { GetForegroundWindow() }, before);
    let ops = h.handler_mut().take();
    assert!(
        ops.contains(&RecordedOp::Minimize) && ops.contains(&RecordedOp::Restore),
        "{ops:?}"
    );
}
