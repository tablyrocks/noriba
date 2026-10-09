//! MEV-043 (v0.5.3): a dark theme sets the main window's appearance on its
//! own main-queue turn, through side_effects.

use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::platform::macos::test_synth::MacHarness;

pub fn mev043_set_dark_chrome_applies_on_the_next_main_queue_turn() {
    let h = MacHarness::new();
    let window = h.main_window_services();
    side_effects::take_for_test();
    window.set_dark_chrome(true);
    assert!(
        side_effects::take_for_test().is_empty(),
        "nothing happens inside the caller's turn"
    );
    h.pump();
    assert_eq!(
        side_effects::take_for_test(),
        vec![SideEffect::Appearance { dark: true }]
    );
}
