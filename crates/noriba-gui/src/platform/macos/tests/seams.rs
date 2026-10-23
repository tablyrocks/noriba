//! Seam tests (v0.4.18 spec §3.2 C3 / C4). They run on libtest worker
//! threads, so they only touch thread-local state and never AppKit.

use objc2_app_kit::{NSEventModifierFlags, NSRequestUserAttentionType};

use crate::platform::macos::os_state::{self, Overrides};
use crate::platform::macos::side_effects::{self, SideEffect};
use crate::platform::macos::window::Window;
use crate::state::window_state::PowerSource;

#[test]
fn overrides_replace_the_live_reads_until_cleared() {
    os_state::set_overrides_for_test(Overrides {
        pressed_mouse_buttons: Some(0b1),
        modifier_flags: Some(NSEventModifierFlags::Control),
        double_click_interval: Some(0.25),
        power_source: Some(PowerSource::Battery),
        low_power_mode: Some(true),
        ..Overrides::default()
    });
    assert_eq!(os_state::pressed_mouse_buttons(), 0b1);
    assert_eq!(os_state::modifier_flags(), NSEventModifierFlags::Control);
    assert_eq!(os_state::double_click_interval(), 0.25);
    assert_eq!(os_state::power_source(), PowerSource::Battery);
    assert!(os_state::low_power_mode());
    assert!(os_state::overrides_active());
    os_state::clear_overrides_for_test();
    assert!(!os_state::overrides_active());
}

#[test]
fn record_mode_collects_effects_and_tells_the_caller_not_to_act() {
    side_effects::record_for_test(true);
    assert!(side_effects::note(SideEffect::Beep));
    assert!(side_effects::note(SideEffect::RequestAttention(
        NSRequestUserAttentionType::InformationalRequest
    )));
    assert_eq!(
        side_effects::take_for_test(),
        vec![
            SideEffect::Beep,
            SideEffect::RequestAttention(NSRequestUserAttentionType::InformationalRequest)
        ]
    );
    side_effects::record_for_test(false);
    assert!(
        !side_effects::note(SideEffect::Beep),
        "off: the caller acts for real"
    );
    assert!(side_effects::take_for_test().is_empty());
}

#[test]
fn record_mode_clipboard_is_in_memory() {
    side_effects::record_for_test(true);
    side_effects::memory_clipboard_write("hello");
    assert_eq!(
        side_effects::memory_clipboard_read().as_deref(),
        Some("hello")
    );
    side_effects::record_for_test(false);
    assert_eq!(
        side_effects::memory_clipboard_read(),
        None,
        "turning record mode off resets it"
    );
}

#[test]
fn macos_open_path_records_a_side_effect() {
    let w = Window::headless();
    side_effects::record_for_test(true);
    let p = std::path::Path::new("/w/a.docx");
    w.open_path(p, false);
    w.open_path(std::path::Path::new("/w/dir"), true);
    assert_eq!(
        w.test_opened_paths(),
        vec![p.to_path_buf(), std::path::PathBuf::from("/w/dir")]
    );
    assert_eq!(w.wsl_default_distribution(), None);
    side_effects::record_for_test(false);
}
