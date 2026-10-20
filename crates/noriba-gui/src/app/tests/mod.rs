//! App unit tests (moved from inline `mod tests` blocks in app/mod.rs).
mod cursor_hide_frames;
mod handle_mouse_drag;
mod key_frames;
mod messaging_hosts;
mod messaging_inject;
mod mirror_publish;
mod mouse_route;
mod pixel_to_cell;
mod preview_refresh;
mod remote_select;
mod remote_sync;
mod splitter_drag;
mod sync_gate;
#[allow(clippy::module_inception)]
mod tests;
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
mod wheel_noop;
