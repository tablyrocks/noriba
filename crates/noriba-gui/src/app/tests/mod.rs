//! App unit tests (moved from inline `mod tests` blocks in app/mod.rs).
mod ambient_frames;
mod browser_dialog_guards;
mod browser_events;
mod browser_focus;
mod browser_ipc;
mod browser_links;
mod browser_mirror;
mod browser_modals;
mod browser_mouse;
mod browser_pane;
mod browser_redaction;
mod cursor_hide_frames;
mod dead_label;
mod delivery_gate;
mod delivery_hold;
mod delivery_hold_ui;
mod device_recovery;
mod exit_label;
mod handle_mouse_drag;
mod header_notice;
mod key_frames;
mod links;
mod links_hover;
mod list_ipc;
mod list_ops;
mod list_pane_input;
mod messaging_epoch;
mod messaging_hosts;
mod messaging_inject;
mod messaging_list;
mod messaging_same_noriba;
mod messaging_status;
mod mirror_publish;
mod mirror_publish_lists;
mod mouse_route;
mod name_collision;
mod named_input;
mod named_wake;
mod open_external;
mod passcode_dialog;
mod passcode_ime;
mod passcode_store;
mod pixel_to_cell;
mod preview_refresh;
mod previews_remote;
mod project_order;
mod project_peers_modal;
mod rail_drag;
mod remote_fit;
mod remote_fit_owner;
mod remote_fit_viewer;
mod remote_input;
mod remote_input_apply;
mod remote_input_edit_keys;
mod remote_input_panel;
mod remote_list_pane;
mod remote_lists;
mod remote_seen;
mod remote_seen_viewer;
mod remote_select;
mod remote_sync;
mod remote_tree;
mod running_label;
mod sidebar_attention;
mod sidebar_elsewhere;
mod sidebar_motion;
mod sidebar_scroll;
mod splitter_drag;
mod status_item;
mod stored_passcode_policy;
mod sync_gate;
mod terminal_defaults;
mod terminal_peek;
#[allow(clippy::module_inception)]
mod tests;
mod tooltip;
mod viewer_badge;
mod viewer_documents;
mod viewer_focus;
mod viewer_header;
mod viewer_messages;
mod viewer_mouse;
mod viewer_nav;
mod viewer_pdf;
mod viewer_requests;
mod viewer_splitter;
mod viewer_surface;
mod wait_label;
mod wheel_noop;

/// Serializes the headless viewer tests (`viewer_surface`, `viewer_mouse`,
/// `viewer_pdf`) so their `Window::headless` / render backends never run
/// concurrently on different test threads (#156).
pub(crate) static VIEWER_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Acquires [`VIEWER_TEST_LOCK`] for the whole test; a poisoned lock (a
/// previous test panicked while holding it) is recovered so one failure does
/// not cascade into every other viewer test.
pub(crate) fn viewer_test_guard() -> std::sync::MutexGuard<'static, ()> {
    VIEWER_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
