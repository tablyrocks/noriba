//! #169: the browser's `Window` API. The window records the declaration, the
//! queued commands and the data folder (`BrowserSlot`); the host (`host.rs`)
//! reads them on every flush. `Window` is a bare `HWND`, so the slot lives
//! here, keyed by it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::HWND;

use super::{BrowserHostConfig, flush_outside_handler};
use crate::browser::event::BrowserCommand;
use crate::browser::surface::{BrowserSlot, BrowserSurfaceSpec};
use crate::platform::windows::Window;
use crate::state::ids::TerminalId;

static SLOTS: Mutex<Option<HashMap<isize, Arc<BrowserSlot>>>> = Mutex::new(None);

/// Give a new window an empty slot (the OS reuses HWND values).
pub(in crate::platform::windows) fn reset(hwnd: HWND) {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(hwnd.0 as isize, Arc::default());
}

/// Drop a destroyed window's slot.
pub(in crate::platform::windows) fn remove(hwnd: HWND) {
    if let Some(m) = SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        m.remove(&(hwnd.0 as isize));
    }
}

pub(super) fn of(hwnd: HWND) -> Arc<BrowserSlot> {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(hwnd.0 as isize)
        .or_default()
        .clone()
}

impl Window {
    /// Enable the browser WebViews for this window: created lazily on the
    /// first visible declaration, with the profile in `cfg.data_dir` (never
    /// the viewer's).
    pub fn configure_browser(&self, cfg: BrowserHostConfig) {
        of(self.hwnd).set_data_dir(cfg.data_dir.clone());
        super::configure(self.hwnd, cfg);
    }

    /// Declare the browser page for this frame (`None`: no page in front).
    /// The host applies it outside any `App` borrow (`flush_all`).
    pub fn set_browser_surface(&self, spec: Option<BrowserSurfaceSpec>) {
        of(self.hwnd).set(spec);
        super::note_declaration(self.hwnd);
        flush_outside_handler(self.hwnd);
    }

    /// Queue a command for `tid`'s web view. Applied by the host outside any
    /// `App` borrow.
    pub fn browser_command(&self, tid: TerminalId, cmd: BrowserCommand) {
        of(self.hwnd).push_command(tid, cmd);
        flush_outside_handler(self.hwnd);
    }

    /// "Clear browser data" was confirmed: the host clears the shared profile
    /// through a ready view or a throwaway controller, and deletes the folder
    /// only when no environment exists (no terminal or page needed).
    pub fn request_clear_browser_data(&self) {
        of(self.hwnd).request_clear_data();
        flush_outside_handler(self.hwnd);
    }

    /// Test-only: downloads of this window go to `dir` instead of the
    /// user's Downloads folder.
    #[doc(hidden)]
    pub fn test_set_download_dir(&self, dir: &std::path::Path) {
        super::downloads::set_download_dir(self.hwnd, dir.to_path_buf());
    }

    /// Test-only: the executable downloads held for the user's answer.
    #[doc(hidden)]
    pub fn test_browser_pending_downloads(&self) -> Vec<u64> {
        super::downloads::pending_requests(self.hwnd)
    }

    /// Test-only: how many executable downloads were held so far, answered
    /// or not (counted per thread, so compare with an earlier value).
    #[doc(hidden)]
    pub fn test_browser_downloads_held_so_far(&self) -> u64 {
        super::downloads::requests_made()
    }

    /// Test-only: the script dialogs held for an answer.
    #[doc(hidden)]
    pub fn test_browser_pending_dialogs(&self) -> Vec<u64> {
        super::dialogs::pending_requests(self.hwnd)
    }

    /// Test-only: record (and suppress) every context menu from now on.
    #[doc(hidden)]
    pub fn test_browser_record_menus(&self) {
        super::context_menu::record_menus();
    }

    /// Test-only: the context menus recorded as (names before, names kept).
    #[doc(hidden)]
    pub fn test_browser_recorded_menus(&self) -> Vec<(Vec<String>, Vec<String>)> {
        super::context_menu::recorded_menus()
    }

    /// Test-only: ask `tid`'s page for its "Save as" UI.
    #[doc(hidden)]
    pub fn test_browser_show_save_as(&self, tid: TerminalId) {
        super::test_seams::show_save_as(self.hwnd, tid);
    }

    /// Test-only: whether `tid`'s page lets files be dropped on it.
    #[doc(hidden)]
    pub fn test_browser_allow_external_drop(&self, tid: TerminalId) -> Option<bool> {
        super::test_seams::allow_external_drop(self.hwnd, tid)
    }

    /// The reason a confirmed clear could not be done, once (the App tells
    /// the user).
    pub fn take_browser_clear_failure(&self) -> Option<String> {
        of(self.hwnd).take_clear_failure()
    }

    /// Test-only: the host reports that clearing failed.
    #[doc(hidden)]
    pub fn test_browser_report_clear_failure(&self, reason: &str) {
        super::report_clear_failure(self.hwnd, reason.to_owned());
    }

    /// Test-only: a confirmed clear is still waiting to be done.
    #[doc(hidden)]
    pub fn test_browser_clear_pending(&self) -> bool {
        super::test_seams::clear_pending(self.hwnd)
    }

    /// Test-only: clear completions the hold seam keeps right now.
    #[doc(hidden)]
    pub fn test_browser_held_clears(&self) -> usize {
        super::test_seams::held_clears(self.hwnd)
    }

    /// Test-only: parked pages keep running (not stopped, not blanked), so
    /// only the guards hold them.
    #[doc(hidden)]
    pub fn test_browser_keep_parked_live(&self) {
        super::test_seams::keep_parked_live(self.hwnd);
    }

    /// Test-only: the address each parked controller shows now.
    #[doc(hidden)]
    pub fn test_browser_parked_sources(&self) -> Vec<String> {
        super::test_seams::parked_sources(self.hwnd)
    }

    /// Test-only: closed views whose controllers wait for their clears.
    #[doc(hidden)]
    pub fn test_browser_parked_views(&self) -> usize {
        super::test_seams::parked_views(self.hwnd)
    }

    /// Test-only: profile clears started and not completed yet.
    #[doc(hidden)]
    pub fn test_browser_clears_in_flight(&self) -> usize {
        super::test_seams::clears_in_flight(self.hwnd)
    }

    /// Test-only: hold the host's flushes back (as a running handler does)
    /// until `test_browser_release_flushes`.
    #[doc(hidden)]
    pub fn test_browser_hold_flushes(&self) {
        super::test_seams::hold_flushes(self.hwnd);
    }

    /// Test-only: run the held flush: everything declared and queued since
    /// reaches one `apply`.
    #[doc(hidden)]
    pub fn test_browser_release_flushes(&self) {
        super::test_seams::release_flushes(self.hwnd);
    }

    /// Test-only: hold every clear completion back until released.
    #[doc(hidden)]
    pub fn test_browser_hold_clear_completions(&self) {
        super::test_seams::hold_clear(self.hwnd);
    }

    /// Test-only: let the held clear completions through.
    #[doc(hidden)]
    pub fn test_browser_release_clear_completions(&self) {
        super::test_seams::release_clear(self.hwnd);
    }

    /// Test-only: let the held clear completions through, the ones of held
    /// first pages before the others.
    #[doc(hidden)]
    pub fn test_browser_release_clear_completions_first_loads_first(&self) {
        super::test_seams::release_clear_first_loads_first(self.hwnd);
    }

    /// Test-only: make the next clear attempt fail.
    #[doc(hidden)]
    pub fn test_browser_fail_next_clear(&self) {
        super::test_seams::fail_next_clear(self.hwnd);
    }

    /// Test-only: the clear-data requests not yet taken by the host.
    #[doc(hidden)]
    pub fn test_browser_clear_data_requests(&self) -> u32 {
        of(self.hwnd).clear_data_requests()
    }

    /// Test-only: the last declared browser surface.
    #[doc(hidden)]
    pub fn test_browser_surface(&self) -> Option<BrowserSurfaceSpec> {
        of(self.hwnd).last()
    }

    /// Test-only: every command queued so far.
    #[doc(hidden)]
    pub fn test_browser_commands(&self) -> Vec<(TerminalId, BrowserCommand)> {
        of(self.hwnd).commands()
    }

    /// Test-only: where `tid`'s web view is (`"idle"` / `"creating"` /
    /// `"ready"` / `"failed"`).
    #[doc(hidden)]
    pub fn test_browser_phase(&self, tid: TerminalId) -> &'static str {
        super::test_seams::phase(self.hwnd, tid)
    }

    /// Test-only: `Some((locked_down, guards))` while the throwaway clear
    /// controller is alive.
    #[doc(hidden)]
    pub fn test_browser_throwaway_probe(&self) -> Option<(bool, usize)> {
        super::test_seams::throwaway_probe(self.hwnd)
    }

    /// Test-only: how many web views this window holds (creating or ready).
    #[doc(hidden)]
    pub fn test_browser_view_count(&self) -> usize {
        super::test_seams::view_count(self.hwnd)
    }

    /// Test-only: `Some(visible)` once `tid`'s web view is ready.
    #[doc(hidden)]
    pub fn test_browser_visible(&self, tid: TerminalId) -> Option<bool> {
        super::test_seams::visible(self.hwnd, tid)
    }

    /// Test-only: the `DefaultBackgroundColor` the WebView2 controller of
    /// `tid` really holds (RGB), once its web view is ready.
    #[doc(hidden)]
    pub fn test_browser_default_background(&self, tid: TerminalId) -> Option<(u8, u8, u8)> {
        super::test_seams::default_background(self.hwnd, tid)
    }

    /// Test-only: run `js` in `tid`'s page; the result is read with
    /// `test_browser_eval_result`. `0` when there is no ready view.
    #[doc(hidden)]
    pub fn test_browser_eval(&self, tid: TerminalId, js: &str) -> u64 {
        super::test_seams::eval_start(self.hwnd, tid, js).unwrap_or(0)
    }

    /// Test-only: the JSON result of `test_browser_eval(id)`, once it arrived.
    #[doc(hidden)]
    pub fn test_browser_eval_result(&self, id: u64) -> Option<String> {
        super::test_seams::eval_result(self.hwnd, id)
    }

    /// Test-only: make the interface named `name` (an entry of `REQUIRED`)
    /// look missing when the next web view is checked.
    #[doc(hidden)]
    pub fn test_browser_fail_interface(&self, name: &'static str) {
        super::test_seams::fail_interface(self.hwnd, name);
    }

    /// Test-only: make the next web view attach fail right after its visual
    /// was added to the window's tree.
    #[doc(hidden)]
    pub fn test_fail_next_browser_attach(&self) {
        super::test_seams::inject_attach_failure(self.hwnd);
    }

    /// Test-only: move real focus into `tid`'s page the way a page script
    /// would, without the App asking: its `GotFocus` carries no user action.
    #[doc(hidden)]
    pub fn test_browser_move_focus_unannounced(&self, tid: TerminalId) {
        super::test_seams::move_focus_unannounced(self.hwnd, tid);
    }

    /// Test-only: note a mouse press on `tid`'s page, as the router's
    /// forwarded press does.
    #[doc(hidden)]
    pub fn test_browser_note_user_action(&self, tid: TerminalId) {
        super::test_seams::note_user_action(self.hwnd, tid);
    }

    /// Test-only: a mouse-press mark on `tid`'s page still waits for a focus.
    #[doc(hidden)]
    pub fn test_browser_user_action_pending(&self, tid: TerminalId) -> bool {
        super::test_seams::user_action_pending(self.hwnd, tid)
    }

    /// Test-only: how many times the host handed focus back to the window.
    #[doc(hidden)]
    pub fn test_browser_focus_handbacks(&self) -> u32 {
        super::test_seams::focus_handbacks(self.hwnd)
    }

    /// Test-only: how many `GotFocus` events the host saw for `tid`'s page.
    #[doc(hidden)]
    pub fn test_browser_got_focus_count(&self, tid: TerminalId) -> u32 {
        super::test_seams::got_focus_count(self.hwnd, tid)
    }

    /// Test-only: whether the host thinks `tid`'s page holds real focus.
    #[doc(hidden)]
    pub fn test_browser_page_has_focus(&self, tid: TerminalId) -> bool {
        super::test_seams::page_has_focus(self.hwnd, tid)
    }

    /// Test-only: report a render or browser process failure of `tid`'s page
    /// as the WebView2 callback would.
    #[doc(hidden)]
    pub fn test_browser_process_failed(&self, tid: TerminalId, browser_process: bool) {
        super::test_seams::process_failed(self.hwnd, tid, browser_process);
    }

    /// Test-only: the data folder the browser was configured with.
    #[doc(hidden)]
    pub fn test_browser_data_dir(&self) -> Option<PathBuf> {
        of(self.hwnd).data_dir()
    }
}
