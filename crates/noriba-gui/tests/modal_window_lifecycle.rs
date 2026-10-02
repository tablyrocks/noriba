#[cfg(target_os = "windows")]
mod tests {
    use noriba_gui::platform::windows::modal::{ModalDisableGuard, ModalWindow};
    use noriba_gui::window::Window;
    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};

    #[test]
    fn test_modal_disable_guard_restores_window() {
        let window = Window::create_test().expect("test window");
        let hwnd = window.hwnd();
        unsafe {
            let _ = EnableWindow(hwnd, true);
        }
        {
            let _guard = ModalDisableGuard::new(hwnd);
            assert!(!unsafe { IsWindowEnabled(hwnd).as_bool() });
        }
        assert!(unsafe { IsWindowEnabled(hwnd).as_bool() });
    }

    #[test]
    fn test_modal_window_lifecycle() {
        let parent = Window::create_test().expect("parent window");
        let parent_hwnd = parent.hwnd();
        unsafe {
            let _ = EnableWindow(parent_hwnd, true);
        }
        assert!(unsafe { IsWindowEnabled(parent_hwnd).as_bool() });

        let modal = ModalWindow::create(parent_hwnd, "Test Modal", 400.0, 300.0, 1.0)
            .expect("modal window creation failed");
        let modal_hwnd = modal.hwnd();

        // Parent must be disabled while modal is alive
        assert!(!unsafe { IsWindowEnabled(parent_hwnd).as_bool() });

        // Modal window must be a valid window
        assert!(unsafe {
            windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(modal_hwnd)).as_bool()
        });

        drop(modal);

        // Parent must be re-enabled after modal is dropped
        assert!(unsafe { IsWindowEnabled(parent_hwnd).as_bool() });
    }

    #[test]
    fn test_modal_window_matches_parent_frame_style() {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_DLGMODALFRAME,
        };

        let parent = Window::create_test().expect("parent window");
        let modal = ModalWindow::create(parent.hwnd(), "Frame Test Modal", 400.0, 300.0, 1.0)
            .expect("modal window creation failed");

        let ex_style = unsafe { GetWindowLongPtrW(modal.hwnd(), GWL_EXSTYLE) as u32 };
        assert_eq!(
            ex_style & WS_EX_DLGMODALFRAME.0,
            0,
            "modal window must not have WS_EX_DLGMODALFRAME so it matches main window border"
        );
    }
}
