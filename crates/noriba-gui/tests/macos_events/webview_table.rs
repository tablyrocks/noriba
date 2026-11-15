//! The WKWebView chapters' rows of the `TESTS` table (viewer, viewer_code,
//! viewer_image, viewer_nav, viewer_pdf), kept apart so `main.rs` stays under
//! 1,000 lines (#77). `main.rs` splices them in at their original place.

use noriba_gui::test_runner::{self, MainThreadTest};

use super::{
    browser, browser_data, browser_focus, browser_guards, browser_loads, viewer, viewer_code,
    viewer_image, viewer_nav, viewer_pdf,
};

pub const WEBVIEW_TESTS: &[MainThreadTest] = &[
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
    // #169: the browser pages (a local HTTP server; loads wait up to 20 s).
    web(
        "browser::a_page_opens_navigates_and_reports_url_title_and_history",
        browser::a_page_opens_navigates_and_reports_url_title_and_history,
    ),
    web(
        "browser::the_app_hears_created_first_and_events_carry_the_generation",
        browser::the_app_hears_created_first_and_events_carry_the_generation,
    ),
    web(
        "browser::a_load_on_its_way_is_not_reported_as_the_page",
        browser::a_load_on_its_way_is_not_reported_as_the_page,
    ),
    web(
        "browser::opening_a_fragment_of_the_page_shown_does_not_leave_it_on_its_way",
        browser::opening_a_fragment_of_the_page_shown_does_not_leave_it_on_its_way,
    ),
    web(
        "browser::a_failed_creation_reports_unavailable_and_makes_no_page",
        browser::a_failed_creation_reports_unavailable_and_makes_no_page,
    ),
    web(
        "browser_guards::target_blank_and_window_open_open_in_the_same_webview",
        browser_guards::target_blank_and_window_open_open_in_the_same_webview,
    ),
    web(
        "browser_guards::a_window_opens_only_for_a_press_and_never_for_a_frame_of_another_origin",
        browser_guards::a_window_opens_only_for_a_press_and_never_for_a_frame_of_another_origin,
    ),
    web(
        "browser_guards::file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe",
        browser_guards::file_and_custom_schemes_are_cancelled_at_top_level_redirect_and_iframe,
    ),
    web(
        "browser_guards::external_app_schemes_never_launch",
        browser_guards::external_app_schemes_never_launch,
    ),
    web(
        "browser_guards::the_page_has_no_message_handlers",
        browser_guards::the_page_has_no_message_handlers,
    ),
    web(
        "browser_guards::viewer_scheme_is_not_reachable",
        browser_guards::viewer_scheme_is_not_reachable,
    ),
    web(
        "browser_guards::media_permission_and_basic_auth_are_refused",
        browser_guards::media_permission_and_basic_auth_are_refused,
    ),
    web(
        "browser_guards::hidden_page_dialogs_are_answered_and_visible_ones_become_sheets",
        browser_guards::hidden_page_dialogs_are_answered_and_visible_ones_become_sheets,
    ),
    web(
        "browser_guards::a_held_dialog_is_answered_once_when_its_page_crashes_closes_or_the_app_quits",
        browser_guards::a_held_dialog_is_answered_once_when_its_page_crashes_closes_or_the_app_quits,
    ),
    web(
        "browser_guards::the_context_menu_has_only_the_allowed_items",
        browser_guards::the_context_menu_has_only_the_allowed_items,
    ),
    web(
        "browser_guards::release_and_debug_store_ids_differ_and_tests_use_their_own",
        browser_guards::release_and_debug_store_ids_differ_and_tests_use_their_own,
    ),
    web(
        "browser_guards::the_user_agent_carries_the_safari_suffix",
        browser_guards::the_user_agent_carries_the_safari_suffix,
    ),
    web(
        "browser_guards::a_file_dropped_on_the_page_is_not_delivered",
        browser_guards::a_file_dropped_on_the_page_is_not_delivered,
    ),
    web(
        "browser_focus::open_url_and_page_focus_calls_do_not_take_first_responder",
        browser_focus::open_url_and_page_focus_calls_do_not_take_first_responder,
    ),
    web(
        "browser_focus::a_press_in_the_page_gives_it_the_keyboard_once_and_closing_hands_it_back",
        browser_focus::a_press_in_the_page_gives_it_the_keyboard_once_and_closing_hands_it_back,
    ),
    web(
        "browser_focus::the_declared_focus_moves_the_first_responder_both_ways",
        browser_focus::the_declared_focus_moves_the_first_responder_both_ways,
    ),
    web(
        "browser_focus::a_page_that_is_not_shown_never_keeps_the_keyboard",
        browser_focus::a_page_that_is_not_shown_never_keeps_the_keyboard,
    ),
    web(
        "browser_focus::cmd_release_in_the_page_commits_the_project_cycle_once",
        browser_focus::cmd_release_in_the_page_commits_the_project_cycle_once,
    ),
    web(
        "browser_focus::copy_and_paste_menu_items_reach_the_focused_page",
        browser_focus::copy_and_paste_menu_items_reach_the_focused_page,
    ),
    web(
        "browser_focus::cut_select_all_undo_and_redo_chords_reach_the_focused_page",
        browser_focus::cut_select_all_undo_and_redo_chords_reach_the_focused_page,
    ),
    web(
        "browser_focus::a_page_that_uses_an_edit_chord_keeps_it",
        browser_focus::a_page_that_uses_an_edit_chord_keeps_it,
    ),
    web(
        "browser_focus::exactly_one_of_the_viewer_page_and_the_browser_page_is_shown",
        browser_focus::exactly_one_of_the_viewer_page_and_the_browser_page_is_shown,
    ),
    web(
        "browser_data::a_download_is_saved_quarantined_under_a_sanitized_name_and_never_opened",
        browser_data::a_download_is_saved_quarantined_under_a_sanitized_name_and_never_opened,
    ),
    web(
        "browser_data::an_executable_download_asks_and_discard_leaves_nothing",
        browser_data::an_executable_download_asks_and_discard_leaves_nothing,
    ),
    web(
        "browser_data::a_held_download_is_discarded_once_when_its_page_crashes_closes_or_the_app_quits",
        browser_data::a_held_download_is_discarded_once_when_its_page_crashes_closes_or_the_app_quits,
    ),
    web(
        "browser_data::repeated_download_navigations_hit_the_gate_and_only_a_page_load_resets_it",
        browser_data::repeated_download_navigations_hit_the_gate_and_only_a_page_load_resets_it,
    ),
    web(
        "browser_data::clear_data_removes_cookies",
        browser_data::clear_data_removes_cookies,
    ),
    web(
        "browser_data::clear_data_reloads_the_open_page",
        browser_data::clear_data_reloads_the_open_page,
    ),
    web(
        "browser_loads::a_page_on_its_way_goes_there_again_after_a_clear",
        browser_loads::a_page_on_its_way_goes_there_again_after_a_clear,
    ),
    web(
        "browser_loads::a_clear_reloads_the_page_shown_not_where_a_link_was_going",
        browser_loads::a_clear_reloads_the_page_shown_not_where_a_link_was_going,
    ),
    web(
        "browser_data::a_page_cannot_flood_the_download_folder",
        browser_data::a_page_cannot_flood_the_download_folder,
    ),
    web(
        "browser_loads::a_page_that_reloads_itself_gets_one_download",
        browser_loads::a_page_that_reloads_itself_gets_one_download,
    ),
    web(
        "browser_loads::urls_noriba_opens_are_asked_for",
        browser_loads::urls_noriba_opens_are_asked_for,
    ),
    web(
        "browser_loads::the_reload_after_a_crash_gives_the_page_no_new_download",
        browser_loads::the_reload_after_a_crash_gives_the_page_no_new_download,
    ),
    web(
        "browser_loads::a_file_noriba_opens_is_saved_whatever_the_page_shown_does",
        browser_loads::a_file_noriba_opens_is_saved_whatever_the_page_shown_does,
    ),
    web(
        "browser_loads::a_redirected_file_noriba_opens_is_saved",
        browser_loads::a_redirected_file_noriba_opens_is_saved,
    ),
    web(
        "browser_loads::a_crash_while_noriba_loads_leaves_the_reload_no_credit",
        browser_loads::a_crash_while_noriba_loads_leaves_the_reload_no_credit,
    ),
    web(
        "browser_data::the_quarantine_origin_is_read_when_the_download_starts",
        browser_data::the_quarantine_origin_is_read_when_the_download_starts,
    ),
    web(
        "browser_data::content_without_a_web_address_is_quarantined_as_the_document_shown",
        browser_data::content_without_a_web_address_is_quarantined_as_the_document_shown,
    ),
    web(
        "browser_data::the_download_confirmation_names_the_file_as_it_will_be_saved",
        browser_data::the_download_confirmation_names_the_file_as_it_will_be_saved,
    ),
    web(
        "browser_data::clear_data_works_with_no_page_open",
        browser_data::clear_data_works_with_no_page_open,
    ),
    web(
        "browser_data::a_new_page_holds_its_first_load_until_the_clear_completes",
        browser_data::a_new_page_holds_its_first_load_until_the_clear_completes,
    ),
    web(
        "browser_data::closing_the_web_pane_releases_the_webview",
        browser_data::closing_the_web_pane_releases_the_webview,
    ),
    web(
        "browser_data::closing_the_terminal_releases_the_webview",
        browser_data::closing_the_terminal_releases_the_webview,
    ),
    web(
        "browser_data::closing_one_terminal_leaves_another_terminals_webview_intact",
        browser_data::closing_one_terminal_leaves_another_terminals_webview_intact,
    ),
    web(
        "browser_data::shutdown_releases_every_page_and_a_queued_turn_recreates_none",
        browser_data::shutdown_releases_every_page_and_a_queued_turn_recreates_none,
    ),
    web(
        "browser_data::a_crashed_page_reloads_once_then_hides_behind_the_body_text",
        browser_data::a_crashed_page_reloads_once_then_hides_behind_the_body_text,
    ),
    web(
        "browser_data::a_minimized_window_hides_the_page",
        browser_data::a_minimized_window_hides_the_page,
    ),
    web(
        "browser_guards::a_real_context_menu_keeps_only_the_allowed_items",
        browser_guards::a_real_context_menu_keeps_only_the_allowed_items,
    ),
    web(
        "browser_data::the_save_guard_restarts_when_the_download_sheet_is_shown",
        browser_data::the_save_guard_restarts_when_the_download_sheet_is_shown,
    ),
    web(
        "browser_data::a_download_link_to_page_made_content_is_saved_and_never_shown",
        browser_data::a_download_link_to_page_made_content_is_saved_and_never_shown,
    ),
    web(
        "browser_focus::only_the_declared_terminals_page_is_shown",
        browser_focus::only_the_declared_terminals_page_is_shown,
    ),
    web(
        "browser_data::a_download_link_to_an_executable_type_asks_and_counts_toward_the_gate",
        browser_data::a_download_link_to_an_executable_type_asks_and_counts_toward_the_gate,
    ),
    web(
        "browser_focus::a_right_press_in_the_page_gives_it_the_keyboard",
        browser_focus::a_right_press_in_the_page_gives_it_the_keyboard,
    ),
    web(
        "browser_focus::edit_actions_do_not_reach_a_page_behind_a_sheet",
        browser_focus::edit_actions_do_not_reach_a_page_behind_a_sheet,
    ),
];

/// A browser test row: its pages load over HTTP, so it gets 120 s.
const fn web(name: &'static str, run: fn()) -> MainThreadTest {
    MainThreadTest {
        timeout: std::time::Duration::from_secs(120),
        ..test_runner::test(name, run)
    }
}
