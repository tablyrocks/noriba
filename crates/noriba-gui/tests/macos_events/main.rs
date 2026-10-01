//! Main-thread AppKit tests (v0.4.18 spec §3.4 / §3.5). `harness = false`:
//! `noriba_gui::test_runner` gives libtest-compatible output, so
//! `cargo test` and `cargo xtask qa` treat this binary like any other.
//! On every OS but macOS the table is empty.

#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod mouse;
#[cfg(target_os = "macos")]
mod smoke;

use noriba_gui::test_runner::{self, MainThreadTest};

#[cfg(target_os = "macos")]
const TESTS: &[MainThreadTest] = &[
    test_runner::test(
        "smoke::runner_runs_on_the_main_thread",
        smoke::runner_runs_on_the_main_thread,
    ),
    test_runner::test(
        "smoke::harness_builds_the_real_window_stack",
        smoke::harness_builds_the_real_window_stack,
    ),
    test_runner::test(
        "smoke::harness_window_does_not_take_the_foreground",
        smoke::harness_window_does_not_take_the_foreground,
    ),
    test_runner::test(
        "smoke::harness_window_stays_off_screen",
        smoke::harness_window_stays_off_screen,
    ),
    test_runner::test(
        "smoke::harness_drop_restores_process_state",
        smoke::harness_drop_restores_process_state,
    ),
    test_runner::test(
        "smoke::harness_records_os_side_effects_instead_of_performing_them",
        smoke::harness_records_os_side_effects_instead_of_performing_them,
    ),
    test_runner::test(
        "smoke::record_mode_clipboard_never_touches_the_general_pasteboard",
        smoke::record_mode_clipboard_never_touches_the_general_pasteboard,
    ),
    test_runner::test(
        "smoke::test_boot_never_spawns_a_native_pty",
        smoke::test_boot_never_spawns_a_native_pty,
    ),
    test_runner::test(
        "smoke::dispatch_recording_captures_inputs_and_key_routes",
        smoke::dispatch_recording_captures_inputs_and_key_routes,
    ),
    test_runner::test(
        "smoke::scroll_reaches_the_view_at_the_requested_point",
        smoke::scroll_reaches_the_view_at_the_requested_point,
    ),
    test_runner::test(
        "keys::mev001_special_keys_are_routed_and_consumed",
        keys::mev001_special_keys_are_routed_and_consumed,
    ),
    test_runner::test(
        "keys::mev001_plain_letters_reach_interpret_key_events",
        keys::mev001_plain_letters_reach_interpret_key_events,
    ),
    test_runner::test(
        "keys::insert_text_reaches_the_pty_verbatim",
        keys::insert_text_reaches_the_pty_verbatim,
    ),
    test_runner::test(
        "keys::mev002_cmd_release_commits_the_project_cycle",
        keys::mev002_cmd_release_commits_the_project_cycle,
    ),
    test_runner::test(
        "keys::mev003_bound_chords_are_consumed_and_unbound_are_returned",
        keys::mev003_bound_chords_are_consumed_and_unbound_are_returned,
    ),
    test_runner::test(
        "keys::mev008_ime_marked_text_unmark_and_candidate_rect",
        keys::mev008_ime_marked_text_unmark_and_candidate_rect,
    ),
    test_runner::test(
        "keys::key004_unbound_cmd_chords_insert_nothing",
        keys::key004_unbound_cmd_chords_insert_nothing,
    ),
    test_runner::test(
        "keys::key007_right_option_is_not_meta",
        keys::key007_right_option_is_not_meta,
    ),
    test_runner::test(
        "keys::key009_jis_yen_with_option_is_never_meta",
        keys::key009_jis_yen_with_option_is_never_meta,
    ),
    test_runner::test(
        "keys::key011_modal_open_left_option_goes_to_appkit_and_meta_returns_after_close",
        keys::key011_modal_open_left_option_goes_to_appkit_and_meta_returns_after_close,
    ),
    test_runner::test(
        "keys::key008_option_arrows_are_word_motion_through_the_view",
        keys::key008_option_arrows_are_word_motion_through_the_view,
    ),
    test_runner::test(
        "keys::menu005_bound_chords_run_exactly_once",
        keys::menu005_bound_chords_run_exactly_once,
    ),
    test_runner::test(
        "mouse::mev004_left_click_takes_first_responder_and_reports_physical_px",
        mouse::mev004_left_click_takes_first_responder_and_reports_physical_px,
    ),
    test_runner::test(
        "mouse::mev004_drag_reports_the_pressed_buttons",
        mouse::mev004_drag_reports_the_pressed_buttons,
    ),
    test_runner::test(
        "mouse::mev005_right_click_on_the_body_pastes",
        mouse::mev005_right_click_on_the_body_pastes,
    ),
    test_runner::test(
        "mouse::mev006_mouse_exited_clears_the_hover",
        mouse::mev006_mouse_exited_clears_the_hover,
    ),
    test_runner::test(
        "mouse::mev007_scroll_wheel_moves_the_scrollback",
        mouse::mev007_scroll_wheel_moves_the_scrollback,
    ),
    test_runner::test(
        "mouse::mev009_drag_and_drop_accepts_the_body_and_refuses_the_sidebar",
        mouse::mev009_drag_and_drop_accepts_the_body_and_refuses_the_sidebar,
    ),
    test_runner::test(
        "mouse::clip031_ctrl_click_in_a_mouse_app_is_a_left_click",
        mouse::clip031_ctrl_click_in_a_mouse_app_is_a_left_click,
    ),
    test_runner::test(
        "mouse::clip032_right_click_on_a_non_key_window_pastes",
        mouse::clip032_right_click_on_a_non_key_window_pastes,
    ),
    test_runner::test(
        "mouse::win008_click_focuses_without_typing",
        mouse::win008_click_focuses_without_typing,
    ),
    test_runner::test(
        "mouse::win008_resize_refits_the_grid",
        mouse::win008_resize_refits_the_grid,
    ),
];

#[cfg(not(target_os = "macos"))]
const TESTS: &[MainThreadTest] = &[];

#[cfg(target_os = "macos")]
fn main() {
    // Each test in its own autorelease pool: the previous harness's
    // AppKit objects are released before the next one is built.
    // After a test returns normally, check it left noriba in the
    // background (focus theft fails the test that caused it).
    test_runner::run_wrapped(TESTS, |f| {
        objc2::rc::autoreleasepool(|_| f());
        noriba_gui::platform::macos::test_synth::assert_still_in_background(
            std::time::Duration::from_millis(100),
        );
    });
}

#[cfg(not(target_os = "macos"))]
fn main() {
    test_runner::run(TESTS);
}
