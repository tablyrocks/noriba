#[cfg(target_os = "windows")]
mod tests {
    use noriba_gui::app::App;
    use noriba_gui::state::modal::{Modal, ModalAnimation};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_PAINT,
    };

    #[test]
    fn test_push_modal_spawns_native_modal_window() {
        let mut app = App::new_test_app().expect("new_test_app");
        assert!(app.modal_window_hwnd().is_none());

        app.push_modal(Modal::new_project());
        let hwnd = app.modal_window_hwnd();
        assert!(
            hwnd.is_some(),
            "push_modal should create native ModalWindow"
        );

        app.pop_modal();
        assert!(
            app.modal_window_hwnd().is_none(),
            "pop_modal should destroy ModalWindow"
        );
    }

    #[test]
    fn test_stacked_modals_lifecycle() {
        let mut app = App::new_test_app().expect("new_test_app");
        app.push_modal(Modal::new_project());
        let hwnd1 = app.modal_window_hwnd().expect("modal 1 hwnd");

        app.push_modal(Modal::shell_picker(None));
        let hwnd2 = app.modal_window_hwnd().expect("modal 2 hwnd");
        assert_ne!(hwnd1, hwnd2, "stacked modals must have distinct HWNDs");

        app.pop_modal();
        assert_eq!(
            app.modal_window_hwnd(),
            Some(hwnd1),
            "popping top modal restores previous modal HWND"
        );

        app.pop_modal();
        assert!(
            app.modal_window_hwnd().is_none(),
            "popping all modals leaves modal_window_hwnd as None"
        );
    }

    #[test]
    fn test_modal_window_routes_close_via_handler() {
        let mut app = App::new_test_app().expect("new_test_app");
        app.push_modal(Modal::new_project());
        let hwnd = app.modal_window_hwnd().expect("modal hwnd");

        unsafe {
            SendMessageW(hwnd, WM_CLOSE, Some(WPARAM(0)), Some(LPARAM(0)));
        }

        let modal = app.modal().expect("modal must still be in Closing state");
        assert!(
            matches!(modal.animation, ModalAnimation::Closing { .. }),
            "WM_CLOSE should trigger close_top_modal_cancel"
        );
    }

    #[test]
    fn test_modal_window_routes_key_and_char_via_handler() {
        let mut app = App::new_test_app().expect("new_test_app");
        app.push_modal(Modal::new_project());
        let hwnd = app.modal_window_hwnd().expect("modal hwnd");

        // Send character input 'A'
        unsafe {
            SendMessageW(hwnd, WM_CHAR, Some(WPARAM('A' as usize)), Some(LPARAM(0)));
        }
        let tf = app.modal().unwrap().text_field().unwrap();
        assert_eq!(tf.text, "A");

        // Send ESCAPE keydown
        unsafe {
            SendMessageW(
                hwnd,
                WM_KEYDOWN,
                Some(WPARAM(0x1B)), // VK_ESCAPE
                Some(LPARAM(0)),
            );
        }
        let modal = app.modal().expect("modal must still be in Closing state");
        assert!(
            matches!(modal.animation, ModalAnimation::Closing { .. }),
            "VK_ESCAPE should trigger close_top_modal_cancel"
        );
    }

    #[test]
    fn test_modal_paint_via_handler() {
        let mut app = App::new_test_app().expect("new_test_app");
        app.push_modal(Modal::new_project());
        let hwnd = app.modal_window_hwnd().expect("modal hwnd");

        unsafe {
            SendMessageW(hwnd, WM_PAINT, Some(WPARAM(0)), Some(LPARAM(0)));
        }
    }

    #[test]
    fn test_modal_close_drives_instantly_on_windows() {
        let mut app = App::new_test_app().expect("new_test_app");
        let (seed_pid, _) = {
            let p = app.state().projects.first().expect("project");
            (p.id, p.name.clone())
        };
        app.push_modal(Modal::rename_project(seed_pid, "OldName"));
        assert!(app.modal().is_some());

        let confirmed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let confirmed_clone = confirmed.clone();
        app.close_top_modal_confirm_with(move |_app| {
            confirmed_clone.store(true, std::sync::atomic::Ordering::SeqCst);
        });

        // Driving animation on Windows immediately pops the modal and runs on_complete
        app.drive_modal_animation();
        assert!(
            confirmed.load(std::sync::atomic::Ordering::SeqCst),
            "on_complete should run immediately on Windows"
        );
        assert!(
            app.modal().is_none(),
            "modal should be popped immediately on Windows"
        );
        assert!(
            app.modal_window_hwnd().is_none(),
            "modal window should be destroyed"
        );
    }
}
