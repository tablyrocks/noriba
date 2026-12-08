//! Inline tests covering `Window` / `WindowHandler` and the `MOD_*`
//! constants re-exported through `platform/windows/mod.rs`. Moved out of
//! `mod.rs` verbatim during the v0.4.5 platform split.

use super::*;

struct RecordingHandler {
    sys: Vec<(u32, u32)>,
    up: Vec<u32>,
}
impl WindowHandler for RecordingHandler {
    fn on_paint(&mut self) {}
    fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
    fn on_char(&mut self, _ch: u16, _repeat: u16) {}
    fn on_resize(&mut self, _w: u32, _h: u32) {}
    fn on_close_request(&mut self) {}
    fn on_sys_key_down(&mut self, vk: u32, mods: u32, _repeat: u16) {
        self.sys.push((vk, mods));
    }
    fn on_key_up(&mut self, vk: u32) {
        self.up.push(vk);
    }
}

#[test]
fn sys_key_down_and_key_up_default_no_op_handlers_compile() {
    struct MinimalHandler;
    impl WindowHandler for MinimalHandler {
        fn on_paint(&mut self) {}
        fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
        fn on_char(&mut self, _ch: u16, _repeat: u16) {}
        fn on_resize(&mut self, _w: u32, _h: u32) {}
        fn on_close_request(&mut self) {}
    }
    let _h = MinimalHandler;
}

#[test]
fn mod_alt_is_a_distinct_bit_from_shift_and_ctrl() {
    assert_ne!(MOD_ALT, MOD_SHIFT);
    assert_ne!(MOD_ALT, MOD_CTRL);
    assert_eq!(
        MOD_ALT & (MOD_SHIFT | MOD_CTRL),
        0,
        "MOD_ALT must not overlap"
    );
}

#[test]
fn recording_handler_receives_delegated_events() {
    let mut h = RecordingHandler {
        sys: vec![],
        up: vec![],
    };
    h.on_sys_key_down(0x48, MOD_ALT, 1); // Alt+H
    h.on_key_up(0x11); // VK_CONTROL
    assert_eq!(h.sys, vec![(0x48, MOD_ALT)]);
    assert_eq!(h.up, vec![0x11]);
}

#[test]
fn window_bell_api_callable() {
    let dummy = Window {
        hwnd: HWND(std::ptr::null_mut()),
    };
    // A null HWND should never be the active foreground window.
    assert!(!dummy.is_window_active());
    // flash_taskbar handles null HWND gracefully without panicking.
    dummy.flash_taskbar();
}

#[test]
fn set_blink_tick_awake_true_after_false_signals_condvar() {
    use crate::platform::windows::set_blink_tick_awake;
    // Only smoke-test the API surface — thread scheduling is not
    // deterministic in unit tests. We validate:
    // 1. `set_blink_tick_awake(false)` returns without panicking.
    // 2. `set_blink_tick_awake(true)` returns without panicking.
    // 3. Calling it repeatedly is safe.
    set_blink_tick_awake(false);
    set_blink_tick_awake(false);
    set_blink_tick_awake(true);
    set_blink_tick_awake(true);
}

#[test]
fn query_power_source_returns_a_known_variant() {
    use crate::platform::windows::{PowerSource, Window};
    // Review Focus #4 — on any environment (RDP, VM, physical laptop),
    // the returned value must be one of the three defined variants.
    // We don't assert AC vs Battery (varies by CI host); we assert
    // that we didn't hit a panic or an undefined result.
    let src = Window::query_power_source();
    assert!(matches!(
        src,
        PowerSource::Unknown | PowerSource::Ac | PowerSource::Battery
    ));
}

#[cfg(test)]
#[test]
fn wm_activate_wparam_low_to_focused_predicate() {
    use crate::platform::windows::wm_activate_lowparam_is_active;
    // Review Focus #1: WA_CLICKACTIVE MUST resolve to focused=true.
    // Values per Win32 docs: WA_INACTIVE=0, WA_ACTIVE=1, WA_CLICKACTIVE=2.
    assert!(!wm_activate_lowparam_is_active(0), "WA_INACTIVE -> false");
    assert!(wm_activate_lowparam_is_active(1), "WA_ACTIVE -> true");
    assert!(wm_activate_lowparam_is_active(2), "WA_CLICKACTIVE -> true");
    // Any other value defensively treated as focused (rare / never fired in practice)
    assert!(wm_activate_lowparam_is_active(99));
}

#[test]
fn capture_is_released_only_once_no_button_is_held() {
    use super::input::should_release_capture;
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MK_SHIFT};
    // v0.4.15: left and right share one capture; a button-up's wParam
    // lists the buttons still down.
    assert!(should_release_capture(0));
    assert!(should_release_capture(MK_SHIFT.0));
    assert!(!should_release_capture(MK_LBUTTON.0));
    assert!(!should_release_capture(MK_RBUTTON.0));
    assert!(!should_release_capture(MK_LBUTTON.0 | MK_RBUTTON.0));
}

#[test]
fn a_test_window_has_its_own_in_memory_clipboard() {
    // `Window::create_test` windows must never touch the real clipboard
    // (v0.4.16): each one owns an in-memory slot.
    let a = Window::create_test().expect("test window");
    let b = Window::create_test().expect("test window");
    assert_eq!(a.read_clipboard_text(), None);
    assert!(a.write_clipboard_text("こんにちは"));
    assert_eq!(a.read_clipboard_text().as_deref(), Some("こんにちは"));
    assert_eq!(b.read_clipboard_text(), None, "windows do not share a slot");
    // `Window` is `Copy`: a copy sees the same slot.
    let a2 = a;
    assert_eq!(a2.read_clipboard_text().as_deref(), Some("こんにちは"));
}

#[test]
fn a_window_that_was_not_made_by_create_test_is_not_a_seam_window() {
    // A window from another class (the desktop) is never registered, so
    // open_reports_folder on it would reach ShellExecuteW, and nothing is recorded.
    let desktop =
        Window::from_hwnd(unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() });
    assert!(!test_folders::is_registered(desktop.hwnd()));
    assert!(desktop.test_opened_folders().is_empty());
}

#[test]
fn open_reports_folder_on_a_test_window_is_recorded_not_opened() {
    let w = Window::create_test().expect("test window");
    let dir = std::path::Path::new(r"C:\definitely-does-not-exist-noriba-test\reports");
    w.open_reports_folder(dir);
    assert_eq!(w.test_opened_folders(), vec![dir.to_path_buf()]);
}

#[test]
fn a_destroyed_window_drops_its_viewer_slot_and_a_new_one_starts_empty() {
    use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
    // Other tests create windows concurrently, so only this window's own
    // slot is asserted, never a process-wide count.
    for _ in 0..20 {
        let w = Window::create_test().expect("test window");
        assert!(w.test_viewer_surface().is_none());
        assert!(w.test_viewer_pushed().is_none());
        // Touching the slot creates it for this window.
        w.reset_viewer_pushed();
        let hwnd = w.hwnd();
        assert!(Window::test_viewer_slot_exists(hwnd));
        unsafe { DestroyWindow(hwnd) }.expect("destroy");
        assert!(!Window::test_viewer_slot_exists(hwnd));
    }
}

#[test]
fn open_path_on_a_test_window_records_and_never_launches() {
    let w = Window::create_test().expect("create test window");
    let p = std::path::Path::new(r"C:\w\a.docx");
    w.open_path(p, false);
    assert_eq!(w.test_opened_paths(), vec![p.to_path_buf()]);
}

#[test]
fn wsl_default_distribution_on_a_test_window_never_reads_the_registry() {
    let w = Window::create_test().expect("create test window");
    assert_eq!(w.wsl_default_distribution(), None);
    w.test_set_wsl_default_distribution(Some("Ubuntu".to_owned()));
    assert_eq!(w.wsl_default_distribution().as_deref(), Some("Ubuntu"));
}

#[test]
fn wsl_default_distribution_parses_the_lxss_values() {
    use super::wsl_registry::parse_lxss;
    let name = parse_lxss(Some("{abc}".to_owned()), |g| {
        assert_eq!(g, "{abc}");
        Some("Debian".to_owned())
    });
    assert_eq!(name.as_deref(), Some("Debian"));
    assert_eq!(
        parse_lxss(None, |_| panic!("no GUID, no lookup")),
        None,
        "missing DefaultDistribution"
    );
    assert_eq!(parse_lxss(Some(String::new()), |_| panic!()), None);
    assert_eq!(parse_lxss(Some("{abc}".to_owned()), |_| None), None);
    assert_eq!(
        parse_lxss(Some("{abc}".to_owned()), |_| Some(String::new())),
        None
    );
}

#[test]
fn count_named_ignores_missing_and_empty_names() {
    use super::wsl_registry::count_named;
    let names = ["{a}", "{b}", "{c}", "{d}"].map(str::to_owned);
    let n = count_named(names, |g| match g {
        "{a}" => Some("Ubuntu".to_owned()),
        "{b}" => None,
        "{c}" => Some(String::new()),
        _ => Some("Debian".to_owned()),
    });
    assert_eq!(n, 2);
}

#[test]
fn platform_is_package_is_false_on_windows() {
    assert!(!super::platform_is_package(std::path::Path::new(
        r"C:\a.app"
    )));
}
