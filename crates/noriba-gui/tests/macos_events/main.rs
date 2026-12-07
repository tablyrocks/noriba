//! Main-thread AppKit tests (v0.4.18 spec §3.4 / §3.5). `harness = false`:
//! `noriba_gui::test_runner` gives libtest-compatible output, so
//! `cargo test` and `cargo xtask qa` treat this binary like any other.
//! On every OS but macOS the table is empty.

#[cfg(target_os = "macos")]
mod appearance;
#[cfg(target_os = "macos")]
mod browser;
#[cfg(target_os = "macos")]
mod browser_data;
#[cfg(target_os = "macos")]
mod browser_focus;
#[cfg(target_os = "macos")]
mod browser_guards;
#[cfg(target_os = "macos")]
mod browser_loads;
#[cfg(target_os = "macos")]
mod crash;
#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod links;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod modal;
#[cfg(target_os = "macos")]
mod modal_passcode;
#[cfg(target_os = "macos")]
mod modal_stale;
#[cfg(target_os = "macos")]
mod mouse;
#[cfg(target_os = "macos")]
mod os_notify;
#[cfg(target_os = "macos")]
mod remote_input;
#[cfg(target_os = "macos")]
mod smoke;
#[cfg(target_os = "macos")]
mod status_item;
#[cfg(target_os = "macos")]
mod viewer;
#[cfg(target_os = "macos")]
mod viewer_code;
#[cfg(target_os = "macos")]
mod viewer_image;
#[cfg(target_os = "macos")]
mod viewer_nav;
#[cfg(target_os = "macos")]
mod viewer_pdf;
#[cfg(target_os = "macos")]
mod webview_table;
#[cfg(target_os = "macos")]
mod window;

use noriba_gui::test_runner::{self, MainThreadTest};

/// The rows before the WKWebView chapters (`webview_table::WEBVIEW_TESTS`).
#[cfg(target_os = "macos")]
const TESTS_BEFORE_WEBVIEW: &[MainThreadTest] = &[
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
        "smoke::harness_window_is_behind_every_other_app_window",
        smoke::harness_window_is_behind_every_other_app_window,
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
        "keys::mev001_plain_letters_are_not_consumed_by_the_router",
        keys::mev001_plain_letters_are_not_consumed_by_the_router,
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
        "keys::mev046_losing_key_status_commits_the_project_cycle",
        keys::mev046_losing_key_status_commits_the_project_cycle,
    ),
    test_runner::test(
        "links::mev045_cmd_press_alone_reports_modifiers_changed",
        links::mev045_cmd_press_alone_reports_modifiers_changed,
    ),
    test_runner::test(
        "keys::mev003_the_container_consumes_bound_chords_and_returns_unbound_ones",
        keys::mev003_the_container_consumes_bound_chords_and_returns_unbound_ones,
    ),
    test_runner::test(
        "keys::mev027_the_terminal_view_never_asks_the_router",
        keys::mev027_the_terminal_view_never_asks_the_router,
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
        "keys::mev040_cmd_b_toggles_the_sidebar_exactly_once",
        keys::mev040_cmd_b_toggles_the_sidebar_exactly_once,
    ),
    test_runner::test(
        "remote_input::mev044_remote_input_field_takes_marked_text",
        remote_input::mev044_remote_input_field_takes_marked_text,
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
        "mouse::mev004_shift_press_reports_the_shift_modifier",
        mouse::mev004_shift_press_reports_the_shift_modifier,
    ),
    test_runner::test(
        "mouse::mev005_right_click_on_the_body_pastes",
        mouse::mev005_right_click_on_the_body_pastes,
    ),
    test_runner::test(
        "mouse::mev005_right_drag_in_a_mouse_app_reports_sgr_motion_button_2",
        mouse::mev005_right_drag_in_a_mouse_app_reports_sgr_motion_button_2,
    ),
    test_runner::test(
        "mouse::mev006_mouse_exited_clears_the_hover",
        mouse::mev006_mouse_exited_clears_the_hover,
    ),
    test_runner::test(
        "mouse::mev006_tracking_area_reports_moves_and_exits_over_the_visible_rect",
        mouse::mev006_tracking_area_reports_moves_and_exits_over_the_visible_rect,
    ),
    test_runner::test(
        "mouse::mev007_scroll_wheel_moves_the_scrollback",
        mouse::mev007_scroll_wheel_moves_the_scrollback,
    ),
    test_runner::test(
        "mouse::mev007_line_scroll_moves_the_scrollback",
        mouse::mev007_line_scroll_moves_the_scrollback,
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
    test_runner::test(
        "window::mev010_resize_and_move_resnapshot_geometry",
        window::mev010_resize_and_move_resnapshot_geometry,
    ),
    test_runner::test(
        "window::mev011_key_miniaturize_and_occlusion_delegates",
        window::mev011_key_miniaturize_and_occlusion_delegates,
    ),
    test_runner::test(
        "window::mev012_backing_and_screen_changes_apply_the_scale",
        window::mev012_backing_and_screen_changes_apply_the_scale,
    ),
    test_runner::test(
        "window::mev013_window_should_close_requests_close",
        window::mev013_window_should_close_requests_close,
    ),
    test_runner::test(
        "window::mev014_terminate_and_screen_parameters",
        window::mev014_terminate_and_screen_parameters,
    ),
    test_runner::test(
        "window::mev015_power_observers_apply_the_reprobed_values",
        window::mev015_power_observers_apply_the_reprobed_values,
    ),
    test_runner::test(
        "window::mev016_full_screen_delegates_freeze_and_release_the_tracker",
        window::mev016_full_screen_delegates_freeze_and_release_the_tracker,
    ),
    test_runner::test(
        "window::mev016_should_zoom_records_the_pre_zoom_frame",
        window::mev016_should_zoom_records_the_pre_zoom_frame,
    ),
    test_runner::test(
        "window::win001_frame_round_trips_through_settings_toml",
        window::win001_frame_round_trips_through_settings_toml,
    ),
    test_runner::test(
        "window::win001_unreachable_saved_frames_fall_back_to_the_centred_default",
        window::win001_unreachable_saved_frames_fall_back_to_the_centred_default,
    ),
    test_runner::test(
        "window::win002_zoomed_window_reopens_zoomed_and_unzooms_to_the_pre_zoom_frame",
        window::win002_zoomed_window_reopens_zoomed_and_unzooms_to_the_pre_zoom_frame,
    ),
    test_runner::test(
        "window::win003_full_screen_freezes_and_saves_the_pre_full_screen_frame",
        window::win003_full_screen_freezes_and_saves_the_pre_full_screen_frame,
    ),
    test_runner::test(
        "window::win004_untouched_first_launch_saves_the_centred_default",
        window::win004_untouched_first_launch_saves_the_centred_default,
    ),
    test_runner::test(
        "window::start005_terminate_cancels_shows_exit_app_and_brings_noriba_forward_once",
        window::start005_terminate_cancels_shows_exit_app_and_brings_noriba_forward_once,
    ),
    test_runner::test(
        "window::render004_returning_from_occlusion_draws_a_full_frame_with_the_latest_output",
        window::render004_returning_from_occlusion_draws_a_full_frame_with_the_latest_output,
    ),
    test_runner::test(
        "window::notif008_background_bell_and_long_command_bounce_the_dock_once_each",
        window::notif008_background_bell_and_long_command_bounce_the_dock_once_each,
    ),
    test_runner::test(
        "window::mev026_single_instance_activation_request_brings_noriba_forward",
        window::mev026_single_instance_activation_request_brings_noriba_forward,
    ),
    test_runner::test(
        "menu::menu001_menu_bar_matches_the_spec",
        menu::menu001_menu_bar_matches_the_spec,
    ),
    test_runner::test(
        "menu::menu004_standard_items_are_wired_to_appkit_actions",
        menu::menu004_standard_items_are_wired_to_appkit_actions,
    ),
    test_runner::test(
        "menu::key004_appkit_chords_resolve_to_their_menu_actions",
        menu::key004_appkit_chords_resolve_to_their_menu_actions,
    ),
    test_runner::test(
        "menu::mev039_select_all_is_a_silent_no_op_on_the_terminal_and_sheet_views",
        menu::mev039_select_all_is_a_silent_no_op_on_the_terminal_and_sheet_views,
    ),
    test_runner::test(
        "crash::crash009_seh_test_only_warns_and_the_window_still_builds",
        crash::crash009_seh_test_only_warns_and_the_window_still_builds,
    ),
    test_runner::test(
        "crash::crash013_system_env_lists_every_screen_with_the_backing_scale_dpi",
        crash::crash013_system_env_lists_every_screen_with_the_backing_scale_dpi,
    ),
    test_runner::test(
        "modal::mev017_cmd_n_attaches_a_sheet_and_the_main_tree_has_no_modal",
        modal::mev017_cmd_n_attaches_a_sheet_and_the_main_tree_has_no_modal,
    ),
    test_runner::test(
        "modal::open_external_enter_is_cancel_and_opens_nothing",
        modal::open_external_enter_is_cancel_and_opens_nothing,
    ),
    test_runner::test(
        "modal::open_external_open_button_opens_the_url",
        modal::open_external_open_button_opens_the_url,
    ),
    test_runner::test(
        "modal::mev017_popping_the_modal_detaches_the_sheet",
        modal::mev017_popping_the_modal_detaches_the_sheet,
    ),
    test_runner::test(
        "modal::mev017_the_sheet_paints_and_feeds_the_hit_map",
        modal::mev017_the_sheet_paints_and_feeds_the_hit_map,
    ),
    test_runner::test(
        "modal::modal011_a_failed_sheet_falls_back_to_inline",
        modal::modal011_a_failed_sheet_falls_back_to_inline,
    ),
    test_runner::test(
        "modal::modal010_a_stacked_modal_is_a_sheet_on_the_sheet_below",
        modal::modal010_a_stacked_modal_is_a_sheet_on_the_sheet_below,
    ),
    test_runner::test(
        "modal::modal013_dropping_the_app_ends_the_sheet",
        modal::modal013_dropping_the_app_ends_the_sheet,
    ),
    test_runner::test(
        "modal::modal_sheets_repaint_when_the_main_window_is_restored",
        modal::modal_sheets_repaint_when_the_main_window_is_restored,
    ),
    test_runner::test(
        "modal::mev018_typing_in_the_sheet_fills_the_field_and_reaches_no_shell",
        modal::mev018_typing_in_the_sheet_fills_the_field_and_reaches_no_shell,
    ),
    test_runner::test(
        "modal::typing_before_the_sheet_attaches_fills_the_text_field",
        modal::typing_before_the_sheet_attaches_fills_the_text_field,
    ),
    test_runner::test(
        "modal::a_pre_sheet_composition_is_dropped_when_the_sheet_takes_the_keys",
        modal::a_pre_sheet_composition_is_dropped_when_the_sheet_takes_the_keys,
    ),
    test_runner::test(
        "modal::mev018_escape_in_the_sheet_closes_it",
        modal::mev018_escape_in_the_sheet_closes_it,
    ),
    test_runner::test(
        "modal::double_escape_closes_one_modal_and_sends_nothing",
        modal::double_escape_closes_one_modal_and_sends_nothing,
    ),
    test_runner::test(
        "modal::mev019_clicking_create_in_the_sheet_creates_the_project",
        modal::mev019_clicking_create_in_the_sheet_creates_the_project,
    ),
    test_runner::test(
        "modal::mev020_ime_preedit_commit_and_candidate_rect_in_the_sheet",
        modal::mev020_ime_preedit_commit_and_candidate_rect_in_the_sheet,
    ),
    test_runner::test(
        "modal::ime_callbacks_repaint_the_sheet",
        modal::ime_callbacks_repaint_the_sheet,
    ),
    test_runner::test(
        "modal::escape_with_marked_text_ends_composition_then_closes",
        modal::escape_with_marked_text_ends_composition_then_closes,
    ),
    test_runner::test(
        "modal::mev021_cmd_v_pastes_into_the_sheet_field",
        modal::mev021_cmd_v_pastes_into_the_sheet_field,
    ),
    test_runner::test(
        "modal::mev021_an_unbound_chord_reaches_the_router_once",
        modal::mev021_an_unbound_chord_reaches_the_router_once,
    ),
    test_runner::test(
        "modal::mev022_terminal_settings_wheel_and_right_click_in_the_sheet",
        modal::mev022_terminal_settings_wheel_and_right_click_in_the_sheet,
    ),
    test_runner::test(
        "modal::mev019_dragging_the_font_scrollbar_in_the_sheet_scrolls_the_list",
        modal::mev019_dragging_the_font_scrollbar_in_the_sheet_scrolls_the_list,
    ),
    test_runner::test(
        "modal::mev019_hover_in_the_sheet_follows_moves_and_exits",
        modal::mev019_hover_in_the_sheet_follows_moves_and_exits,
    ),
    test_runner::test(
        "modal::mev019_the_sheet_view_has_a_hover_tracking_area",
        modal::mev019_the_sheet_view_has_a_hover_tracking_area,
    ),
    test_runner::test(
        "modal::mev023_focus_survives_the_sheet_taking_key",
        modal::mev023_focus_survives_the_sheet_taking_key,
    ),
    test_runner::test(
        "modal::mev023_a_sheet_resigning_to_our_own_window_keeps_focus",
        modal::mev023_a_sheet_resigning_to_our_own_window_keeps_focus,
    ),
    test_runner::test(
        "modal::mev024_a_backing_change_updates_the_sheet_scale",
        modal::mev024_a_backing_change_updates_the_sheet_scale,
    ),
    test_runner::test(
        "modal::mev023_main_resigning_while_a_sheet_is_only_declared_keeps_focus",
        modal::mev023_main_resigning_while_a_sheet_is_only_declared_keeps_focus,
    ),
    test_runner::test(
        "modal::mev023_the_attached_sheet_read_goes_through_os_state",
        modal::mev023_the_attached_sheet_read_goes_through_os_state,
    ),
    test_runner::test(
        "modal::mev025_window_should_close_opens_exit_app_as_a_sheet",
        modal::mev025_window_should_close_opens_exit_app_as_a_sheet,
    ),
    test_runner::test(
        "modal::mev025_terminate_while_a_sheet_is_up_is_ignored",
        modal::mev025_terminate_while_a_sheet_is_up_is_ignored,
    ),
    test_runner::test(
        "modal::exit_app_sheet_confirm_quits_once",
        modal::exit_app_sheet_confirm_quits_once,
    ),
    test_runner::test(
        "modal::dock_quit_while_minimized_brings_forward_then_attaches_the_sheet",
        modal::dock_quit_while_minimized_brings_forward_then_attaches_the_sheet,
    ),
    test_runner::test(
        "modal_passcode::mev047_the_passcode_sheet_allows_only_roman_input_sources",
        modal_passcode::mev047_the_passcode_sheet_allows_only_roman_input_sources,
    ),
    test_runner::test(
        "modal_stale::stale_sheet_after_the_modal_is_popped_drops_all_input",
        modal_stale::stale_sheet_after_the_modal_is_popped_drops_all_input,
    ),
    test_runner::test(
        "modal_stale::stale_upper_sheet_does_not_feed_the_modal_below",
        modal_stale::stale_upper_sheet_does_not_feed_the_modal_below,
    ),
    test_runner::test(
        "modal_stale::closed_sheets_are_released",
        modal_stale::closed_sheets_are_released,
    ),
];

/// The rows after the WKWebView chapters.
#[cfg(target_os = "macos")]
const TESTS_AFTER_WEBVIEW: &[MainThreadTest] = &[
    test_runner::test(
        "os_notify::mev041_an_unbundled_window_is_not_bundled_and_drops_every_command",
        os_notify::mev041_an_unbundled_window_is_not_bundled_and_drops_every_command,
    ),
    test_runner::test(
        "os_notify::mev042_did_become_active_keeps_an_unbundled_window_not_bundled",
        os_notify::mev042_did_become_active_keeps_an_unbundled_window_not_bundled,
    ),
    test_runner::test(
        "appearance::mev043_set_dark_chrome_applies_on_the_next_main_queue_turn",
        appearance::mev043_set_dark_chrome_applies_on_the_next_main_queue_turn,
    ),
    test_runner::test(
        "status_item::status_item_title_shows_the_count",
        status_item::status_item_title_shows_the_count,
    ),
    test_runner::test(
        "status_item::popup_input_reaches_app_through_pending_input",
        status_item::popup_input_reaches_app_through_pending_input,
    ),
    test_runner::test(
        "status_item::item_click_target_toggles_the_popup",
        status_item::item_click_target_toggles_the_popup,
    ),
    test_runner::test(
        "status_item::popup_panel_draws_through_app",
        status_item::popup_panel_draws_through_app,
    ),
    test_runner::ignored_test(
        "modal::sheet_open_time_measurement",
        modal::sheet_open_time_measurement,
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
    // The first `NSApplication::sharedApplication` connects to the window
    // server and costs ~4 s on an idle machine (more than the 10 s per-test
    // watchdog under heavy CPU load, which aborted the first test): the
    // runner pays it once, before the first test's watchdog is armed, and
    // never for `--list` or a run that selects nothing.
    // The three slices in their original table order.
    let tests = [
        TESTS_BEFORE_WEBVIEW,
        webview_table::WEBVIEW_TESTS,
        TESTS_AFTER_WEBVIEW,
    ]
    .concat();
    test_runner::run_wrapped(
        &tests,
        |f| {
            objc2::rc::autoreleasepool(|_| f());
            // #169: a test's own WebKit data store goes with it.
            let kept = noriba_gui::platform::macos::test_synth::remove_used_data_stores();
            assert!(
                kept.is_empty(),
                "browser data stores left on disk: {kept:?}"
            );
            noriba_gui::platform::macos::test_synth::assert_still_in_background(
                std::time::Duration::from_millis(100),
            );
        },
        noriba_gui::platform::macos::test_synth::warm_up_appkit,
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {
    test_runner::run(TESTS);
}
