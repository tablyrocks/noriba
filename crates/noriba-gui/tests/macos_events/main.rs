//! Main-thread AppKit tests (v0.4.18 spec §3.4 / §3.5). `harness = false`:
//! `noriba_gui::test_runner` gives libtest-compatible output, so
//! `cargo test` and `cargo xtask qa` treat this binary like any other.
//! On every OS but macOS the table is empty.

#[cfg(target_os = "macos")]
mod keys;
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
