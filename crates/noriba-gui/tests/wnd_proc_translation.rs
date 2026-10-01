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
