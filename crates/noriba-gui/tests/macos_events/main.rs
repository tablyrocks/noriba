//! Main-thread AppKit tests (v0.4.18 spec §3.4 / §3.5). `harness = false`:
//! `noriba_gui::test_runner` gives libtest-compatible output, so
//! `cargo test` and `cargo xtask qa` treat this binary like any other.
//! On every OS but macOS the table is empty.

#[cfg(target_os = "macos")]
mod appearance;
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
mod window;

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
    // WebKit loads its frameworks on the first WKWebView: 30 s each.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(30),
        ..test_runner::test(
            "viewer::viewer_page_is_created_in_the_container_above_the_terminal",
            viewer::viewer_page_is_created_in_the_container_above_the_terminal,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(30),
        ..test_runner::test(
            "viewer::closing_the_viewer_hides_the_page_without_destroying_it",
            viewer::closing_the_viewer_hides_the_page_without_destroying_it,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(30),
        ..test_runner::test(
            "viewer::without_the_viewer_enabled_no_page_is_created",
            viewer::without_the_viewer_enabled_no_page_is_created,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(30),
        ..test_runner::test(
            "viewer::a_turn_queued_before_shutdown_does_not_recreate_the_page",
            viewer::a_turn_queued_before_shutdown_does_not_recreate_the_page,
        )
    },
    // The page's DOM: loads and evaluations wait up to 20 s each.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view024_markdown_reaches_the_page_dom_with_sourcepos",
            viewer::view024_markdown_reaches_the_page_dom_with_sourcepos,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer::view024_a_saved_change_updates_the_page_without_reloading_it",
            viewer::view024_a_saved_change_updates_the_page_without_reloading_it,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view024_images_load_from_the_document_folder_and_escapes_do_not",
            viewer::view024_images_load_from_the_document_folder_and_escapes_do_not,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view024_the_page_cannot_navigate_away_from_the_shell",
            viewer::view024_the_page_cannot_navigate_away_from_the_shell,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view024_reloading_while_an_image_is_loading_does_not_crash",
            viewer::view024_reloading_while_an_image_is_loading_does_not_crash,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer::view024_an_anchor_link_keeps_the_page_fed",
            viewer::view024_an_anchor_link_keeps_the_page_fed,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view026_a_page_copy_reaches_the_clipboard_as_a_quote",
            viewer::view026_a_page_copy_reaches_the_clipboard_as_a_quote,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view026_a_link_opens_through_the_side_effect_and_a_scroll_is_remembered",
            viewer::view026_a_link_opens_through_the_side_effect_and_a_scroll_is_remembered,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view035_a_scroll_right_after_a_document_arrives_is_kept",
            viewer::view035_a_scroll_right_after_a_document_arrives_is_kept,
        )
    },
    // Page focus, key equivalents and hover (v0.5.0 plan 3 Task 5).
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev028_a_noriba_chord_in_the_page_runs_once",
            viewer::mev028_a_noriba_chord_in_the_page_runs_once,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev028_page_edit_chords_are_left_to_the_page",
            viewer::mev028_page_edit_chords_are_left_to_the_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev021_cmd_v_in_a_sheet_over_a_focused_page_pastes_once",
            viewer::mev021_cmd_v_in_a_sheet_over_a_focused_page_pastes_once,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev029_moving_over_the_page_sends_one_leave",
            viewer::mev029_moving_over_the_page_sends_one_leave,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev029_a_terminal_selection_continues_over_the_page",
            viewer::mev029_a_terminal_selection_continues_over_the_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev030_page_focus_follows_the_first_responder_both_ways",
            viewer::mev030_page_focus_follows_the_first_responder_both_ways,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev030_declared_focus_moves_the_first_responder",
            viewer::mev030_declared_focus_moves_the_first_responder,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev030_hiding_the_focused_page_hands_focus_to_the_terminal",
            viewer::mev030_hiding_the_focused_page_hands_focus_to_the_terminal,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev031_cmd_release_in_the_page_commits_the_project_cycle",
            viewer::mev031_cmd_release_in_the_page_commits_the_project_cycle,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev032_toasts_draw_on_the_overlay_above_the_page_and_take_clicks",
            viewer::mev032_toasts_draw_on_the_overlay_above_the_page_and_take_clicks,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev032_the_overlay_presents_only_when_its_toasts_change",
            viewer::mev032_the_overlay_presents_only_when_its_toasts_change,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view024_an_unserialisable_eval_result_is_an_error",
            viewer::view024_an_unserialisable_eval_result_is_an_error,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view032_a_failed_page_is_reported_in_the_body",
            viewer::view032_a_failed_page_is_reported_in_the_body,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view032_a_terminated_page_is_reloaded_once_then_reported",
            viewer::view032_a_terminated_page_is_reloaded_once_then_reported,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view032_giving_up_on_a_focused_page_hands_focus_to_the_terminal",
            viewer::view032_giving_up_on_a_focused_page_hands_focus_to_the_terminal,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev033_a_killed_web_content_process_reloads_once_then_is_reported",
            viewer::mev033_a_killed_web_content_process_reloads_once_then_is_reported,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view027_an_inline_modal_hides_the_page",
            viewer::view027_an_inline_modal_hides_the_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view027_minimizing_hides_the_page_and_restoring_shows_it",
            viewer::view027_minimizing_hides_the_page_and_restoring_shows_it,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev030_switching_terminal_returns_focus_to_the_terminal",
            viewer::mev030_switching_terminal_returns_focus_to_the_terminal,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev030_a_reported_focus_then_a_switch_in_one_turn_returns_focus",
            viewer::mev030_a_reported_focus_then_a_switch_in_one_turn_returns_focus,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev032_right_clicks_and_drags_on_a_toast_card_reach_the_terminal_view",
            viewer::mev032_right_clicks_and_drags_on_a_toast_card_reach_the_terminal_view,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::mev035_will_terminate_releases_a_focused_page",
            viewer::mev035_will_terminate_releases_a_focused_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer::view032_a_termination_before_the_first_commit_loads_the_shell",
            viewer::view032_a_termination_before_the_first_commit_loads_the_shell,
        )
    },
    // v0.5.13: source files in the real WKWebView.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_code::view052_a_source_file_renders_numbered_highlighted_lines",
            viewer_code::view052_a_source_file_renders_numbered_highlighted_lines,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_code::view052_a_block_comment_keeps_its_colour_on_every_line",
            viewer_code::view052_a_block_comment_keeps_its_colour_on_every_line,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_code::view052_a_code_selection_copies_a_line_quote",
            viewer_code::view052_a_code_selection_copies_a_line_quote,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_code::view052_saving_a_source_file_keeps_the_scroll",
            viewer_code::view052_saving_a_source_file_keeps_the_scroll,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_code::view052_a_binary_file_shows_the_status_text",
            viewer_code::view052_a_binary_file_shows_the_status_text,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_code::view052_switching_from_code_to_markdown_restores_the_raw_toggle",
            viewer_code::view052_switching_from_code_to_markdown_restores_the_raw_toggle,
        )
    },
    // v0.5.26: images in the real WKWebView.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_a_png_opens_fitted_and_reports_its_size",
            viewer_image::view066_a_png_opens_fitted_and_reports_its_size,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_zooming_past_fit_widens_the_image",
            viewer_image::view066_zooming_past_fit_widens_the_image,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_image::view066_zooming_a_narrow_image_past_the_pane_makes_the_body_scroll",
            viewer_image::view066_zooming_a_narrow_image_past_the_pane_makes_the_body_scroll,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_image::view066_saving_the_image_keeps_the_zoom",
            viewer_image::view066_saving_the_image_keeps_the_zoom,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_switching_between_image_terminals_restores_each_view",
            viewer_image::view066_switching_between_image_terminals_restores_each_view,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_an_svg_with_a_script_is_shown_inert",
            viewer_image::view066_an_svg_with_a_script_is_shown_inert,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_a_file_that_is_not_an_image_shows_the_decode_notice",
            viewer_image::view066_a_file_that_is_not_an_image_shows_the_decode_notice,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_image::view066_switching_from_an_image_to_markdown_restores_the_raw_toggle",
            viewer_image::view066_switching_from_an_image_to_markdown_restores_the_raw_toggle,
        )
    },
    // v0.5.14: jumps, finds and the outline in the real WKWebView.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_goto_a_markdown_line_centres_and_selects_it_without_focus",
            viewer_nav::view062_goto_a_markdown_line_centres_and_selects_it_without_focus,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_goto_a_range_stops_before_the_next_block",
            viewer_nav::view062_goto_a_range_stops_before_the_next_block,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_goto_a_soft_broken_line_selects_only_that_line",
            viewer_nav::view062_goto_a_soft_broken_line_selects_only_that_line,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_find_selects_only_the_matched_text",
            viewer_nav::view062_find_selects_only_the_matched_text,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_goto_after_a_code_span_crossing_lines_selects_the_right_line",
            viewer_nav::view062_goto_after_a_code_span_crossing_lines_selects_the_right_line,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_goto_in_a_code_file_selects_the_lines_without_the_gutter",
            viewer_nav::view062_goto_in_a_code_file_selects_the_lines_without_the_gutter,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_a_heading_link_scrolls_to_the_heading",
            viewer_nav::view062_a_heading_link_scrolls_to_the_heading,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view062_the_first_scroll_report_carries_the_lines_on_screen",
            viewer_nav::view062_the_first_scroll_report_carries_the_lines_on_screen,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view063_goto_a_pdf_page_reports_that_page",
            viewer_nav::view063_goto_a_pdf_page_reports_that_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_nav::view063_find_in_a_pdf_selects_the_match_on_a_far_page",
            viewer_nav::view063_find_in_a_pdf_selects_the_match_on_a_far_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_nav::view063_outline_lists_the_bookmarks",
            viewer_nav::view063_outline_lists_the_bookmarks,
        )
    },
    // v0.5.8: the PDF path in the real WKWebView.
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_pdf_renders_pages_with_a_text_layer_and_reports_its_position",
            viewer_pdf::view044_a_pdf_renders_pages_with_a_text_layer_and_reports_its_position,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_quote_from_a_pdf_names_the_page",
            viewer_pdf::view044_a_quote_from_a_pdf_names_the_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_the_annotation_layer_draws_the_annotated_pdfs_annotations",
            viewer_pdf::view044_the_annotation_layer_draws_the_annotated_pdfs_annotations,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_pdf::view044_a_saved_change_reloads_the_pdf_at_the_same_page",
            viewer_pdf::view044_a_saved_change_reloads_the_pdf_at_the_same_page,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(
            "viewer_pdf::view044_a_broken_reload_keeps_the_old_pages_and_reports_an_error",
            viewer_pdf::view044_a_broken_reload_keeps_the_old_pages_and_reports_an_error,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_the_same_version_pushed_twice_loads_once",
            viewer_pdf::view044_the_same_version_pushed_twice_loads_once,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_stale_pdf_version_is_refused",
            viewer_pdf::view044_a_stale_pdf_version_is_refused,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_switching_to_markdown_tears_the_pdf_view_down",
            viewer_pdf::view044_switching_to_markdown_tears_the_pdf_view_down,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_japanese_pdf_with_a_non_embedded_font_has_japanese_in_its_text_layer",
            viewer_pdf::view044_a_japanese_pdf_with_a_non_embedded_font_has_japanese_in_its_text_layer,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_jpeg2000_image_renders",
            viewer_pdf::view044_a_jpeg2000_image_renders,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_switching_between_pdf_terminals_never_shows_the_previous_terminals_pages",
            viewer_pdf::view044_switching_between_pdf_terminals_never_shows_the_previous_terminals_pages,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_switching_to_a_terminal_whose_pdf_cannot_open_shows_its_error_and_no_other_pages",
            viewer_pdf::view044_switching_to_a_terminal_whose_pdf_cannot_open_shows_its_error_and_no_other_pages,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_each_terminal_opens_its_pdf_at_its_own_page_and_zoom",
            viewer_pdf::view044_each_terminal_opens_its_pdf_at_its_own_page_and_zoom,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_the_loading_placeholder_shows_until_a_pdf_opens",
            viewer_pdf::view044_the_loading_placeholder_shows_until_a_pdf_opens,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_closing_the_viewer_releases_the_pdf",
            viewer_pdf::view044_closing_the_viewer_releases_the_pdf,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_edge_popups_stay_inside_the_visible_viewer_area_at_fit_width",
            viewer_pdf::view044_edge_popups_stay_inside_the_visible_viewer_area_at_fit_width,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_edge_popups_stay_inside_the_visible_viewer_area_when_zoomed_in",
            viewer_pdf::view044_edge_popups_stay_inside_the_visible_viewer_area_when_zoomed_in,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_popup_open_on_load_stays_inside_the_visible_viewer_area",
            viewer_pdf::view044_a_popup_open_on_load_stays_inside_the_visible_viewer_area,
        )
    },
    MainThreadTest {
        timeout: std::time::Duration::from_secs(60),
        ..test_runner::test(
            "viewer_pdf::view044_a_popup_with_no_room_beside_its_note_never_covers_it",
            viewer_pdf::view044_a_popup_with_no_room_beside_its_note_never_covers_it,
        )
    },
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
    test_runner::run_wrapped(
        TESTS,
        |f| {
            objc2::rc::autoreleasepool(|_| f());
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
