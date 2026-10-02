use noriba_gallery::primitives::{CursorDir, KeyMods};
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::modal::{Modal, ModalKeyAction, handle_modal_key, handle_modal_key_with};
use noriba_gui::widget_id::WidgetId;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

#[test]
fn escape_maps_to_cancel() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_ESCAPE, KeyMods::default(), None),
        ModalKeyAction::Cancel
    ));
}

#[test]
fn enter_maps_to_confirm() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_RETURN, KeyMods::default(), None),
        ModalKeyAction::Confirm
    ));
}

#[test]
fn tab_maps_to_focus_next() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_TAB, KeyMods::default(), None),
        ModalKeyAction::FocusNext
    ));
}

#[test]
fn shift_tab_maps_to_focus_prev() {
    let mut m = Modal::new_project();
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key(&mut m, VK_TAB, mods, None),
        ModalKeyAction::FocusPrev
    ));
}

#[test]
fn text_field_focused_char_maps_to_insert() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, 0, KeyMods::default(), Some('a')),
        ModalKeyAction::TextInsertChar('a')
    ));
}

#[test]
fn button_focused_char_is_ignored() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 1; // PrimaryButton
    assert!(matches!(
        handle_modal_key(&mut m, 0, KeyMods::default(), Some('a')),
        ModalKeyAction::Ignore
    ));
}

#[test]
fn confirm_modal_initial_focus_prevents_destructive_default() {
    let m = Modal::delete_project(noriba_gui::state::ids::ProjectId::new(), "x".into(), 1);
    // Focus is on Cancel (ordinal 0), so Enter fires Cancel semantically.
    // handle_modal_key returns Confirm; App routing then differentiates
    // by focused_ordinal — Cancel-focused Confirm == cancel.
    assert_eq!(m.focused_ordinal, 0);
    assert_eq!(m.initial_focus(), WidgetId::ModalSecondaryButton);
}

#[test]
fn shift_left_on_text_field_maps_to_text_cursor_with_shift() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_LEFT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Left, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Left, shift), got {other:?}"),
    }
}

#[test]
fn shift_right_on_text_field_maps_to_text_cursor_with_shift() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_RIGHT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Right, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Right, shift), got {other:?}"),
    }
}

#[test]
fn shift_ctrl_right_on_text_field_still_maps_to_text_cursor_with_shift() {
    // Word-boundary jump is not implemented (out of scope) — Ctrl is
    // simply ignored, but Shift must still be forwarded so the
    // selection grows by one char rather than not growing at all.
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: true,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_RIGHT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Right, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Right, shift), got {other:?}"),
    }
}

#[test]
fn text_field_ctrl_a_selects_all() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextSelectAll
    ));
}

#[test]
fn text_field_ctrl_c_copies() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_C, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextCopy
    ));
}

#[test]
fn text_field_ctrl_v_pastes() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_V, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextPaste
    ));
}

#[test]
fn text_field_ctrl_x_cuts() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_X, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextCut
    ));
}

#[test]
fn text_field_left_arrow_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_LEFT, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Left);
    } else {
        panic!("Expected TextCursor(Left, _)");
    }
}

#[test]
fn text_field_right_arrow_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_RIGHT, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Right);
    } else {
        panic!("Expected TextCursor(Right, _)");
    }
}

#[test]
fn text_field_home_key_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_HOME, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Home);
    } else {
        panic!("Expected TextCursor(Home, _)");
    }
}

#[test]
fn text_field_end_key_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_END, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::End);
    } else {
        panic!("Expected TextCursor(End, _)");
    }
}

#[test]
fn text_field_backspace_deletes_back() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, VK_BACK, KeyMods::default(), None),
        ModalKeyAction::TextDeleteBack
    ));
}

#[test]
fn text_field_delete_deletes_forward() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, VK_DELETE, KeyMods::default(), None),
        ModalKeyAction::TextDeleteFwd
    ));
}

fn cmd_mods() -> KeyMods {
    KeyMods {
        cmd: true,
        ..KeyMods::default()
    }
}

#[test]
fn text_field_cmd_chords_edit_on_the_mac_scheme() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0;
    let s = ShortcutScheme::Mac;
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, cmd_mods(), None, s),
        ModalKeyAction::TextSelectAll
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_C, cmd_mods(), None, s),
        ModalKeyAction::TextCopy
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_V, cmd_mods(), None, s),
        ModalKeyAction::TextPaste
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_X, cmd_mods(), None, s),
        ModalKeyAction::TextCut
    ));
}

#[test]
fn text_field_ctrl_a_is_not_select_all_on_the_mac_scheme() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0;
    let ctrl = KeyMods {
        ctrl: true,
        ..KeyMods::default()
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, ctrl, None, ShortcutScheme::Mac),
        ModalKeyAction::Ignore
    ));
    // And Cmd does nothing on the Windows scheme.
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, cmd_mods(), None, ShortcutScheme::Windows),
        ModalKeyAction::Ignore
    ));
}

#[cfg(target_os = "windows")]
mod win32_routing {
    use noriba_gui::platform::windows::modal::{ModalHandler, ModalWindow};
    use noriba_gui::window::Window;
    use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_PAINT,
    };

    struct TestHandler {
        paint_called: bool,
        close_requested: bool,
        last_vk: Option<u32>,
        last_char: Option<u16>,
        mouse_down: Option<(i32, i32)>,
        mouse_move: Option<(i32, i32)>,
        mouse_up: Option<(i32, i32)>,
        wheel: Option<(i32, i32, i32)>,
    }

    impl ModalHandler for TestHandler {
        fn on_paint(&mut self) {
            self.paint_called = true;
        }
        fn on_close_request(&mut self) {
            self.close_requested = true;
        }
        fn on_key_down(&mut self, vk: u32, _mods: u32) {
            self.last_vk = Some(vk);
        }
        fn on_char(&mut self, ch: u16) {
            self.last_char = Some(ch);
        }
        fn on_mouse_down(&mut self, x: i32, y: i32) {
            self.mouse_down = Some((x, y));
        }
        fn on_mouse_move(&mut self, x: i32, y: i32) {
            self.mouse_move = Some((x, y));
        }
        fn on_mouse_up(&mut self, x: i32, y: i32) {
            self.mouse_up = Some((x, y));
        }
        fn on_wheel(&mut self, delta: i32, x: i32, y: i32) {
            self.wheel = Some((delta, x, y));
        }
    }

    #[test]
    fn test_modal_routes_close_and_key_messages() {
        let parent = Window::create_test().expect("test parent window");
        let mut handler = TestHandler {
            paint_called: false,
            close_requested: false,
            last_vk: None,
            last_char: None,
            mouse_down: None,
            mouse_move: None,
            mouse_up: None,
            wheel: None,
        };
        let modal = ModalWindow::create_with_handler(
            parent.hwnd(),
            "Test Modal",
            400.0,
            300.0,
            1.0,
            &mut handler as *mut dyn ModalHandler,
        )
        .unwrap();

        unsafe {
            SendMessageW(modal.hwnd(), WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0)));
            SendMessageW(
                modal.hwnd(),
                WM_KEYDOWN,
                Some(WPARAM(27)), // VK_ESCAPE = 27
                Some(LPARAM(0)),
            );
        }

        assert!(handler.close_requested);
        assert_eq!(handler.last_vk, Some(27));
    }

    #[test]
    fn test_modal_routes_all_input_messages() {
        let parent = Window::create_test().expect("test parent window");
        let mut handler = TestHandler {
            paint_called: false,
            close_requested: false,
            last_vk: None,
            last_char: None,
            mouse_down: None,
            mouse_move: None,
            mouse_up: None,
            wheel: None,
        };
        let modal = ModalWindow::create_with_handler(
            parent.hwnd(),
            "Test Modal All Inputs",
            400.0,
            300.0,
            1.0,
            &mut handler as *mut dyn ModalHandler,
        )
        .unwrap();

        let lparam_coords = LPARAM(((100 & 0xffff) | ((50 & 0xffff) << 16)) as isize);

        let mut screen_pt = POINT { x: 100, y: 50 };
        unsafe {
            let _ = ClientToScreen(modal.hwnd(), &mut screen_pt);
        }
        let wheel_lparam =
            LPARAM(((screen_pt.x & 0xffff) | ((screen_pt.y & 0xffff) << 16)) as isize);
        let wheel_wparam = WPARAM((120 << 16) as usize);

        unsafe {
            SendMessageW(modal.hwnd(), WM_PAINT, Some(WPARAM(0)), Some(LPARAM(0)));
            SendMessageW(
                modal.hwnd(),
                WM_CHAR,
                Some(WPARAM('A' as usize)),
                Some(LPARAM(0)),
            );
            SendMessageW(
                modal.hwnd(),
                WM_LBUTTONDOWN,
                Some(WPARAM(0)),
                Some(lparam_coords),
            );
            SendMessageW(
                modal.hwnd(),
                WM_MOUSEMOVE,
                Some(WPARAM(0)),
                Some(lparam_coords),
            );
            SendMessageW(
                modal.hwnd(),
                WM_LBUTTONUP,
                Some(WPARAM(0)),
                Some(lparam_coords),
            );
            SendMessageW(
                modal.hwnd(),
                WM_MOUSEWHEEL,
                Some(wheel_wparam),
                Some(wheel_lparam),
            );
        }

        assert!(handler.paint_called);
        assert_eq!(handler.last_char, Some('A' as u16));
        assert_eq!(handler.mouse_down, Some((100, 50)));
        assert_eq!(handler.mouse_move, Some((100, 50)));
        assert_eq!(handler.mouse_up, Some((100, 50)));
        assert_eq!(handler.wheel, Some((120, 100, 50)));
    }
}
