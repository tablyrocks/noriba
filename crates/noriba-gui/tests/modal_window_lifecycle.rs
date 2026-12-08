//! v0.4.19 native modal windows at the `Window` level: what
//! `set_modal_surfaces` creates, how owners are disabled and re-enabled,
//! stacking, and the inline fallback. Every window here is a hidden test
//! window, so nothing is shown or activated.
#![cfg(target_os = "windows")]

use noriba_gui::platform::windows::modal::ModalDisableGuard;
use noriba_gui::window::{ModalSurfaceSpec, Window};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowTextW, IsWindow, IsWindowVisible, WS_CAPTION, WS_EX_DLGMODALFRAME,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_SYSMENU, WS_THICKFRAME,
};

fn spec(id: u64, width_dip: f32, height_dip: f32) -> ModalSurfaceSpec {
    ModalSurfaceSpec {
        id,
        width_dip,
        height_dip,
        background_rgb: (255, 255, 255),
    }
}

fn enabled(hwnd: HWND) -> bool {
    unsafe { IsWindowEnabled(hwnd).as_bool() }
}

fn has_ime_context(hwnd: HWND) -> bool {
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return false;
        }
        let _ = ImmReleaseContext(hwnd, himc);
        true
    }
}

fn alive(hwnd: HWND) -> bool {
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

fn owner_of(hwnd: HWND) -> HWND {
    unsafe { GetWindow(hwnd, GW_OWNER) }.unwrap_or_default()
}

#[test]
fn a_live_surface_whose_declared_size_changes_is_resized_in_place() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 200.0)], None);
    let modal = main.modal_surface_hwnd(0).expect("modal window");
    let scale = main.modal_surface_scale().expect("scale");

    main.set_modal_surfaces(vec![spec(1, 400.0, 248.0)], None);

    assert_eq!(main.modal_surface_count(), 1);
    assert_eq!(
        main.modal_surface_hwnd(0),
        Some(modal),
        "the same window, not a new one"
    );
    assert_eq!(main.test_modal_surface_size_dip(0), Some((400.0, 248.0)));
    let mut client = RECT::default();
    unsafe { GetClientRect(modal, &mut client) }.expect("client rect");
    assert_eq!(
        (client.right, client.bottom),
        (
            (400.0 * scale).round() as i32,
            (248.0 * scale).round() as i32
        ),
        "the client area follows the new declared size"
    );
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn the_disable_guard_re_enables_its_window() {
    let window = Window::create_test().expect("test window");
    let hwnd = window.hwnd();
    {
        let _guard = ModalDisableGuard::new(hwnd);
        assert!(!enabled(hwnd));
    }
    assert!(enabled(hwnd));
}

#[test]
fn a_requested_surface_is_an_owned_window_that_disables_its_owner() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);

    assert!(main.modal_surface_is_native());
    assert_eq!(main.modal_surface_count(), 1);
    let modal = main.modal_surface_hwnd(0).expect("modal window");
    assert!(alive(modal));
    assert_eq!(owner_of(modal), main.hwnd());
    assert!(
        !enabled(main.hwnd()),
        "the owner is disabled while it lives"
    );

    let scale = main.modal_surface_scale().expect("scale");
    let mut client = RECT::default();
    unsafe { GetClientRect(modal, &mut client) }.expect("client rect");
    assert_eq!(
        (client.right, client.bottom),
        (
            (400.0 * scale).round() as i32,
            (300.0 * scale).round() as i32
        ),
        "the client area is the modal's size in DIPs at its DPI"
    );

    main.set_modal_surfaces(Vec::new(), None);
    assert_eq!(main.modal_surface_count(), 0);
    assert!(!alive(modal), "the window is destroyed");
    assert!(enabled(main.hwnd()), "and the owner re-enabled");
    assert!(!main.modal_surface_is_native());
}

#[test]
fn a_modal_of_a_test_window_never_shows_or_takes_the_foreground() {
    let main = Window::create_test().expect("test window");
    let foreground = unsafe { GetForegroundWindow() };
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    let modal = main.modal_surface_hwnd(0).expect("modal window");

    let ex_style = unsafe { GetWindowLongPtrW(modal, GWL_EXSTYLE) } as u32;
    assert_ne!(ex_style & WS_EX_NOACTIVATE.0, 0);
    assert_ne!(ex_style & WS_EX_TOOLWINDOW.0, 0, "no taskbar button");
    assert!(!unsafe { IsWindowVisible(modal).as_bool() });
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn the_modal_frame_has_a_caption_and_close_box_but_no_sizing_border() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    let modal = main.modal_surface_hwnd(0).expect("modal window");

    let style = unsafe { GetWindowLongPtrW(modal, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongPtrW(modal, GWL_EXSTYLE) } as u32;
    assert_eq!(style & WS_CAPTION.0, WS_CAPTION.0);
    assert_ne!(style & WS_SYSMENU.0, 0);
    assert_eq!(style & WS_THICKFRAME.0, 0);
    assert_eq!(
        ex_style & WS_EX_DLGMODALFRAME.0,
        0,
        "a plain border, like the main window"
    );

    let mut title = [0u16; 64];
    let len = unsafe { GetWindowTextW(modal, &mut title) } as usize;
    assert_eq!(
        String::from_utf16_lossy(&title[..len]),
        format!("noriba v{}", env!("CARGO_PKG_VERSION"))
    );
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn a_stacked_modal_is_owned_by_the_one_below_which_it_disables() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0), spec(2, 300.0, 200.0)], None);
    let lower = main.modal_surface_hwnd(0).expect("lower");
    let upper = main.modal_surface_hwnd(1).expect("upper");
    assert_eq!(owner_of(upper), lower);
    assert!(!enabled(main.hwnd()));
    assert!(!enabled(lower), "only the top modal takes input");
    assert!(enabled(upper));

    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    assert!(!alive(upper));
    assert_eq!(
        main.modal_surface_hwnd(0),
        Some(lower),
        "the lower one stays"
    );
    assert!(enabled(lower));
    assert!(!enabled(main.hwnd()));
    main.set_modal_surfaces(Vec::new(), None);
    assert!(enabled(main.hwnd()));
}

#[test]
fn a_different_modal_at_the_same_depth_gets_a_new_window() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    let first = main.modal_surface_hwnd(0).expect("first");
    main.set_modal_surfaces(vec![spec(2, 400.0, 300.0)], None);
    let second = main.modal_surface_hwnd(0).expect("second");
    assert_ne!(first, second);
    assert!(!alive(first));
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn a_failed_creation_falls_back_to_inline_until_the_stack_empties() {
    let main = Window::create_test().expect("test window");
    Window::test_fail_next_modal_surface();
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    assert!(!main.modal_surface_is_native(), "drawn inline instead");
    assert_eq!(main.modal_surface_count(), 0);
    assert!(
        enabled(main.hwnd()),
        "the inline modal needs the main window"
    );

    // A modal stacked on an inline one stays inline too.
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0), spec(2, 300.0, 200.0)], None);
    assert_eq!(main.modal_surface_count(), 0);

    main.set_modal_surfaces(Vec::new(), None);
    main.set_modal_surfaces(vec![spec(3, 400.0, 300.0)], None);
    assert!(
        main.modal_surface_is_native(),
        "the next modal is native again"
    );
    assert_eq!(main.modal_surface_count(), 1);
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn a_failure_above_a_native_modal_tears_the_whole_stack_down() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    let lower = main.modal_surface_hwnd(0).expect("lower");
    Window::test_fail_next_modal_surface();
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0), spec(2, 300.0, 200.0)], None);
    assert!(!alive(lower));
    assert_eq!(main.modal_surface_count(), 0);
    assert!(enabled(main.hwnd()));
    assert!(!main.modal_surface_is_native());
    main.set_modal_surfaces(Vec::new(), None);
}

#[test]
fn the_ime_is_off_on_the_modal_window_until_allowed_again() {
    let main = Window::create_test().expect("test window");
    main.set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None);
    let modal = main.modal_surface_hwnd(0).expect("modal window");
    assert!(has_ime_context(modal));

    main.set_ime_allowed(false);
    assert!(!has_ime_context(modal));

    main.set_ime_allowed(true);
    assert!(has_ime_context(modal));

    main.set_modal_surfaces(Vec::new(), None);
}
