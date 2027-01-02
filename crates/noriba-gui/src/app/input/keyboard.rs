//! Keyboard shortcut dispatch and IME composition routing. `handle_key`
//! / `handle_char` feed raw key input to the active terminal;
//! `dispatch_shortcut` resolves the shortcut table's actions (most of
//! which delegate into `modal_ops`/`terminal_ops`); the `on_widget_ime_*`
//! family and their IMM32 window-positioning helpers route a live
//! composition to whichever widget currently has focus.

use std::time::Instant;

use noriba_config::crash_report::ActionKind;
use noriba_gallery::primitives::{KeyMods, Rect, TextField};
use noriba_input::{KeyEvent, encode};

use crate::composition::CompositionState;
use crate::dispatch::WidgetAction;
use crate::shortcut::ShortcutAction;
use crate::state::app_state::TerminalCycleDir;
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;
use crate::widget_id::WidgetId;

use super::super::{App, DeadlineKind, ECHO_FALLBACK};

/// What `App::handle_key` did with a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeySent {
    /// Bytes were written to the active terminal's PTY.
    pub sent: bool,
    /// noriba's own view changed (viewport snapped to live, selection
    /// dropped), so the key needs a frame now, not after the echo.
    pub local_change: bool,
}

/// The most keys one Win32 message's repeat count sends (v0.5.10).
pub const MAX_KEY_REPEAT: u16 = 64;

/// Who a key sent to a terminal counts as, for the delivery hold (#438).
#[derive(Clone, Copy)]
enum KeyInput {
    /// A person at this PC.
    Local,
    /// The remote viewer with this subscriber id.
    Viewer(u64),
    /// Only moves the program's view: not recorded as input.
    ViewOnly,
}

impl App {
    /// Record a raw VK code into the crash-diagnostics action history
    /// ring (v0.4.8). Called once per `WM_KEYDOWN`/`WM_SYSKEYDOWN` from
    /// `Runner::route_key`, before any modal/shortcut/PTY branching, so
    /// the history captures every keydown regardless of how it's later
    /// routed. Never records the decoded Unicode scalar (privacy) —
    /// `ActionKind::KeyDown` only carries the VK code.
    pub fn record_key_down(&self, vk: u32) {
        self.action_history.push(ActionKind::KeyDown { vk });
    }

    /// The Option-as-Meta setting (v0.5.0-mac.4), read by the macOS
    /// `keyDown:` adapter for every Option-modified key.
    pub fn option_as_meta(&self) -> noriba_config::OptionAsMeta {
        self.settings.keyboard.option_as_meta
    }

    /// Pure shortcut resolution and dispatch for `(vk, mods)` under the
    /// running build's `ShortcutScheme`. Returns `false` if a modal is
    /// active or no shortcut resolved, `true` if handled.
    pub fn handle_key_shortcut(&mut self, vk: u32, mods: KeyMods) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        if let Some(action) =
            crate::shortcut::key_to_shortcut(vk, mods, crate::shortcut::ShortcutScheme::current())
        {
            return self.dispatch_shortcut(action);
        }
        false
    }

    /// Change which widget has input focus, dropping any in-flight IME
    /// composition tied to the widget losing it — a modal opening or
    /// closing must not leave a stale preedit overlay targeting a widget
    /// that no longer has focus. When the widget losing focus was an
    /// actual IME target (`ModalTextField`, `ModalPasscodeField` (a click
    /// there can be followed by Tab back to the name field) or
    /// `MainTerminal`), also tell IMM32 itself to cancel — otherwise the
    /// IME can carry a live composition across the focus change and
    /// resurrect it against whatever now has focus.
    pub(in crate::app) fn set_focused_widget(&mut self, wid: WidgetId) {
        let old = self.state.focused_widget.clone();
        if old == wid {
            // #354: the ordinal can change while the widget does not.
            self.sync_ime_off();
            return;
        }
        if matches!(
            old,
            WidgetId::ModalTextField
                | WidgetId::ModalPasscodeField
                | WidgetId::MainTerminal
                | WidgetId::RemoteInputField
        ) {
            if matches!(old, WidgetId::ModalTextField | WidgetId::ModalPasscodeField)
                && let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_cancel();
            }
            self.cancel_imm32_composition();
        }
        if old == WidgetId::RemoteInputField
            && let Some(panel) = self.state.remote_input.as_mut()
        {
            panel.field.on_composition_cancel();
            panel.field.focused = false;
        }
        self.composition = None;
        self.state.focused_widget = wid;
        // #354: keep the window's IME state in step with the new focus.
        self.sync_ime_off();
    }

    /// Cancel any in-flight IMM32 composition at the OS level
    /// (`NI_COMPOSITIONSTR` / `CPS_CANCEL`). Shared by `set_focused_widget`
    /// (focus leaving an IME target) and the `on_widget_ime_*` fallthrough
    /// arms (a composition event arrives while a modal is open but not
    /// focused on its `TextField`) — both cases must stop the IME from
    /// carrying a live composition into a context that isn't expecting
    /// one.
    pub(in crate::app) fn cancel_imm32_composition(&self) {
        self.window().cancel_ime_composition();
    }

    /// Encode `ev` for the active terminal and send it. `sent` is false
    /// when nothing was written (no live terminal, or the key encodes to
    /// nothing); `local_change` is true when typing changed noriba's own
    /// view (the viewport snapped back to live, a selection was dropped).
    pub fn handle_key(&mut self, ev: KeyEvent) -> KeySent {
        let Some(tid) = self.state.active_terminal else {
            return KeySent::default();
        };
        self.send_key_to(tid, ev)
    }

    /// `handle_key` for any terminal (the v0.5.17 remote input targets one
    /// that is not in front). The cursor blink restarts only when `tid` is the
    /// active terminal: a key for a background one must not touch the caret
    /// the user is looking at.
    pub(in crate::app) fn send_key_to(&mut self, tid: TerminalId, ev: KeyEvent) -> KeySent {
        self.send_key_with(tid, ev, KeyInput::Local)
    }

    /// `send_key_to` for a key of the remote viewer `viewer`, remembered so
    /// that it does not hold that viewer's own reply (#438).
    pub(in crate::app) fn send_viewer_key_to(
        &mut self,
        tid: TerminalId,
        ev: KeyEvent,
        viewer: u64,
    ) -> KeySent {
        self.send_key_with(tid, ev, KeyInput::Viewer(viewer))
    }

    /// `send_key_to` for a key that only moves the program's view (a viewer's
    /// page keys): it is not recorded as input, so it holds no delivery (#438).
    pub(in crate::app) fn send_page_key_to(&mut self, tid: TerminalId, ev: KeyEvent) -> KeySent {
        self.send_key_with(tid, ev, KeyInput::ViewOnly)
    }

    fn send_key_with(&mut self, tid: TerminalId, ev: KeyEvent, input: KeyInput) -> KeySent {
        if self.state.is_remote(tid) {
            return KeySent::default();
        }
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return KeySent::default();
        }
        let Some(session) = self.sessions.get(&tid) else {
            return KeySent::default();
        };
        let app_mode = session.terminal().cursor_key_app_mode();
        let bytes = encode(&ev, app_mode);
        if bytes.is_empty() {
            return KeySent::default();
        }
        // #479: the program gets the new size before the key.
        if matches!(input, KeyInput::Local) {
            self.take_back_size(tid);
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return KeySent::default();
        };
        // Any keypress that will be sent to the shell also snaps the
        // viewport back to the live tail (browsing history must never
        // eat what the user is trying to type) and drops the selection.
        let local_change = session.prepare_for_typing();
        let _ = match input {
            KeyInput::Local => session.send_input(&bytes, Instant::now()),
            KeyInput::Viewer(viewer) => session.send_viewer_input(&bytes, Instant::now(), viewer),
            KeyInput::ViewOnly => session.send(&bytes),
        };
        self.note_user_input(tid);
        if self.state.active_terminal == Some(tid) {
            self.restart_blink(Instant::now());
        }
        KeySent {
            sent: true,
            local_change,
        }
    }

    /// A key that goes to the shell, repeated `repeat` times (the Win32
    /// repeat count, clamped to `1..=MAX_KEY_REPEAT`), followed by one
    /// `schedule_frame_after_key` for all of them.
    pub fn send_key_repeated(&mut self, ev: KeyEvent, repeat: u16) {
        // A remote screen takes no input and a dropped key asks for no frame.
        if self.active_is_remote() {
            return;
        }
        let mut all = KeySent::default();
        for _ in 0..repeat.clamp(1, MAX_KEY_REPEAT) {
            let one = self.handle_key(ev);
            all.sent |= one.sent;
            all.local_change |= one.local_change;
        }
        self.schedule_frame_after_key(all);
    }

    /// Whether the active terminal is another machine's (#87): nothing typed,
    /// pasted or clicked may reach anywhere while it is.
    pub(in crate::app) fn active_is_remote(&self) -> bool {
        self.state
            .active_terminal
            .is_some_and(|tid| self.state.is_remote(tid))
    }

    /// Whether `ch` was sent to the active terminal.
    pub fn handle_char(&mut self, ch: char) -> bool {
        if self.active_is_remote() {
            return false;
        }
        crate::input::char_to_key_event(ch, 0).is_some_and(|ev| self.handle_key(ev).sent)
    }

    /// After a key that went to the PTY (v0.5.10 spec §4 C): paint now if
    /// noriba's own view changed or nothing was sent, otherwise wait for
    /// the echo's wake with an `ECHO_FALLBACK` deadline, so the frame the
    /// key would have asked for is not drawn before the shell answers.
    pub fn schedule_frame_after_key(&mut self, sent: KeySent) {
        if sent.sent && !sent.local_change {
            self.arm_frame_deadline(DeadlineKind::EchoFallback, Instant::now() + ECHO_FALLBACK);
        } else {
            self.invalidate();
        }
    }

    /// Runner calls this after modal + cycle handling but before the PTY
    /// fallback (spec §3.1). Returns `true` when the shortcut was
    /// recognised — even for no-op cases like an out-of-range index — so
    /// the Runner does NOT forward the key to the PTY. `CycleProjectPrev`
    /// / `CycleProjectNext` are consumed by the Runner earlier via
    /// `project_cycle_order` / `cycle_step` / `commit_cycle_mru` and are
    /// unreachable here.
    //
    // Not unit-tested at App level (matches `commit_cycle_mru`'s
    // convention): `SelectTerminalByIndex`'s logic lives on
    // `AppState::select_terminal_by_index` and is covered there. Task 19's
    // integration test exercises this wrapper end-to-end through the
    // Runner path. The OpenNewProject / RenameActiveProject /
    // DeleteActiveProject / CloseActiveTerminal arms are not unit-tested at
    // App level (matches existing App-mutator convention; Task 19's
    // integration test verifies the end-to-end modal-opening flow).
    pub fn dispatch_shortcut(&mut self, action: ShortcutAction) -> bool {
        match action {
            ShortcutAction::SelectTerminalByIndex(i) => {
                let prev_active = self.state.active_terminal;
                self.state.select_terminal_by_index(i as usize);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                    self.note_user_selected();
                }
                true
            }
            ShortcutAction::CycleProjectPrev | ShortcutAction::CycleProjectNext => {
                unreachable!("cycle actions are handled by Runner state (see route_key step 2)")
            }
            ShortcutAction::FocusPrevTerminal => {
                let prev_active = self.state.active_terminal;
                self.state
                    .focus_terminal_in_active_project(TerminalCycleDir::Prev);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                    self.note_user_selected();
                }
                true
            }
            ShortcutAction::FocusNextTerminal => {
                let prev_active = self.state.active_terminal;
                self.state
                    .focus_terminal_in_active_project(TerminalCycleDir::Next);
                if prev_active != self.state.active_terminal {
                    self.start_gradient_transition(prev_active, self.state.active_terminal);
                    self.mark_dirty();
                    self.note_user_selected();
                }
                true
            }
            ShortcutAction::JumpToNextWaiting => {
                self.jump_to_next_waiting();
                true
            }
            ShortcutAction::OpenNewProject => {
                self.dispatch(WidgetAction::NewProject);
                true
            }
            ShortcutAction::RenameActiveProject => {
                if let Some(pid) = self.state.active_project {
                    self.dispatch(WidgetAction::EditProject(pid));
                }
                true
            }
            ShortcutAction::DeleteActiveProject => {
                if let Some(pid) = self.state.active_project {
                    self.dispatch(WidgetAction::DeleteProject(pid));
                }
                true
            }
            ShortcutAction::ToggleSidebar => {
                self.toggle_sidebar();
                true
            }
            ShortcutAction::TogglePreviews => {
                self.toggle_previews();
                true
            }
            ShortcutAction::ToggleViewerFocus => {
                self.toggle_viewer_focus();
                true
            }
            ShortcutAction::CloseActiveTerminal => {
                if let Some(tid) = self.state.active_terminal {
                    // "Close the focused thing": a focused viewer closes
                    // itself, without the terminal's confirmation.
                    if self.state.viewer.focused && self.state.viewer.get(tid).is_some() {
                        self.close_viewer(tid);
                    } else if self.browser_has_focus() {
                        self.close_browser(tid);
                    } else {
                        self.dispatch(WidgetAction::CloseTerminal(tid));
                    }
                }
                true
            }
            ShortcutAction::OpenShellPicker => {
                self.request_new_terminal();
                true
            }
            ShortcutAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                true
            }
        }
    }

    /// Begin a new IME composition session. Called from the Runner's
    /// `on_ime_start` on WM_IME_STARTCOMPOSITION and from the macOS
    /// adapter's first `setMarkedText:`. Resets state so the first
    /// `update_composition` starts from a clean slate.
    pub fn begin_composition(&mut self) {
        // The reply field keeps its own preedit (`TextField::ime`); it has the
        // focus only over a remote terminal, which the gate below refuses.
        if self.remote_input_has_focus() {
            return;
        }
        if self.active_is_remote() {
            return;
        }
        // No active terminal to preedit into — leave composition unset so
        // the overlay never anchors at the (0, 0) fallback `cursor_pixel_pos`
        // would otherwise hand it.
        if self.state.active_terminal.is_none() {
            return;
        }
        // While a modal is up the preedit belongs to its `TextField` (or
        // is cancelled when focus is elsewhere in the modal); the
        // `on_widget_ime_*` modal arms never touch `App.composition`, so a
        // terminal composition started here would be a phantom until the
        // focus change on close cleared it (spec §4.3).
        if !self.state.modal_stack.is_empty() {
            return;
        }
        self.composition = Some(CompositionState::new(String::new(), Vec::new(), 0));
    }

    /// Replace the current composition with a fresh snapshot from the
    /// IME. Called on every WM_IME_COMPOSITION that carries GCS_COMPSTR.
    /// The IME always sends the full preedit string (not a delta) so we
    /// simply overwrite.
    pub fn update_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.update_composition_with_clauses(text, attrs, &[], cursor_wchar);
    }

    /// `update_composition` plus an IME clause table (`GCS_COMPCLAUSE` /
    /// `NSMarkedClauseSegment`), validated by `normalize_clauses` — a
    /// malformed table renders exactly like no table.
    pub fn update_composition_with_clauses(
        &mut self,
        text: String,
        attrs: Vec<u8>,
        clauses: &[u32],
        cursor_wchar: usize,
    ) {
        // #354: the IME is off on the passcode field; nothing composed may land or show there.
        if self.ime_should_be_off() {
            self.cancel_imm32_composition();
            return;
        }
        if self.remote_input_has_focus() {
            self.text_field_ime_update(text, attrs, cursor_wchar);
            return;
        }
        if self.state.active_terminal.is_none() || self.active_is_remote() {
            return;
        }
        self.composition =
            Some(CompositionState::new(text, attrs, cursor_wchar).with_clauses(clauses));
    }

    /// Commit the composition string as if the user had typed it — the
    /// UTF-8 bytes go through the same `session.send_input` path that a
    /// WM_CHAR would use. Also clears composition state so the renderer
    /// stops drawing the overlay.
    pub fn commit_composition(&mut self, text: String) {
        // #354: the IME is off on the passcode field; nothing composed may land or show there.
        if self.ime_should_be_off() {
            self.cancel_imm32_composition();
            return;
        }
        self.composition = None;
        if self.remote_input_has_focus() {
            self.edit_focused_text_field(|tf| tf.on_composition_commit(&text));
            return;
        }
        if text.is_empty() || self.active_is_remote() {
            return;
        }
        self.take_back_active_size();
        let Some(session) = self.active_session_mut() else {
            return;
        };
        session.prepare_for_typing();
        let _ = session.send_input(text.as_bytes(), Instant::now());
        if let Some(tid) = self.state.active_terminal {
            self.note_user_input(tid);
        }
    }

    /// Clear composition state defensively — called on
    /// WM_IME_ENDCOMPOSITION. Usually a no-op because
    /// `commit_composition` already cleared, but handles the "IME
    /// cancelled without committing" path (Esc during composition).
    pub fn end_composition(&mut self) {
        self.composition = None;
        if self.remote_input_has_focus() {
            self.edit_focused_text_field(TextField::on_composition_cancel);
        }
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_COMPSTR`) routing (spec
    /// §3.5 / §4.5). `focused_widget` decides the destination: the focused
    /// text field (a modal's or the v0.5.17 reply field), otherwise the terminal's
    /// existing inline-preedit overlay. Carries no clause table; see
    /// `on_widget_ime_composition_with_clauses`.
    pub fn on_widget_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        self.on_widget_ime_composition_with_clauses(text, attrs, Vec::new(), cursor_wchar);
    }

    /// `on_widget_ime_composition` plus the IME's clause table (v0.5.0-mac.4
    /// F1). Only the terminal overlay draws clauses; a modal `TextField`
    /// keeps its existing single-run preedit look.
    pub fn on_widget_ime_composition_with_clauses(
        &mut self,
        text: String,
        attrs: Vec<u8>,
        clauses: Vec<u32>,
        cursor_wchar: usize,
    ) {
        // #354: the IME is off on the passcode field; nothing composed may land or show there.
        if self.ime_should_be_off() {
            self.cancel_imm32_composition();
            return;
        }
        if self.focused_text_field().is_some() {
            self.text_field_ime_update(text, attrs, cursor_wchar);
            return;
        }
        if !self.state.modal_stack.is_empty() {
            // A modal is open but focus isn't on its TextField (e.g. a
            // Confirm modal's Cancel/Delete button) — there is no IME
            // target to preedit into. Cancel at the IMM32 level too, so
            // a stray keystroke can't resurrect a phantom composition
            // once the modal closes and focus returns to the terminal.
            self.cancel_imm32_composition();
            return;
        }
        self.update_composition_with_clauses(text, attrs, &clauses, cursor_wchar);
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_RESULTSTR`) commit,
    /// mirroring `on_widget_ime_composition`'s routing. A focused
    /// `TextField` gets the committed text inserted in place of its
    /// preedit; otherwise it falls back to `commit_composition`, which
    /// sends the bytes to the active terminal session.
    pub fn on_widget_ime_result(&mut self, text: String) {
        // #354: the IME is off on the passcode field; nothing composed may land or show there.
        if self.ime_should_be_off() {
            self.cancel_imm32_composition();
            return;
        }
        if self.edit_focused_text_field(|tf| tf.on_composition_commit(&text)) {
            return;
        }
        if !self.state.modal_stack.is_empty() {
            self.cancel_imm32_composition();
            return;
        }
        self.commit_composition(text);
    }

    /// Widget-generic `WM_IME_ENDCOMPOSITION`, mirroring
    /// `on_widget_ime_composition`'s routing. Handles the IME's
    /// "cancelled without committing" path (Esc during composition) for
    /// whichever widget is focused.
    pub fn on_widget_ime_end(&mut self) {
        // #354: the IME is off on the passcode field; drop only its preedit.
        if self.ime_should_be_off() {
            self.drop_modal_field_preedit();
            return;
        }
        if self.edit_focused_text_field(TextField::on_composition_cancel) {
            return;
        }
        if !self.state.modal_stack.is_empty() {
            self.cancel_imm32_composition();
            return;
        }
        self.end_composition();
    }

    /// Reposition the IMM32 composition/candidate windows at the focused
    /// `TextField`'s caret (`focused_text_field_rect_px`: a native modal
    /// window's client coordinates at its DPI (v0.4.19), the reply field's
    /// in the main window).
    pub fn update_ime_windows_for_text_field(&self) {
        let Some(caret) = self.focused_text_field_rect_px() else {
            return;
        };
        let (left, top, right, bottom) = px_edges(caret);
        self.window()
            .position_ime_window((left, bottom), (left, top, right, bottom));
    }

    /// Where the IMM32 composition window anchors when a composition
    /// starts or updates (`WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION`):
    /// just below the focused `TextField`'s caret, else the terminal
    /// cursor cell. Physical pixels in the client area of the window being
    /// typed into (a native modal window's own, v0.4.19).
    pub fn ime_anchor_px(&self) -> (i32, i32) {
        if let Some(caret) = self.focused_text_field_rect_px() {
            let (left, _, _, bottom) = px_edges(caret);
            return (left, bottom);
        }
        self.cursor_pixel_pos()
    }

    /// Refresh IME composition/candidate window positions if a
    /// `TextField` (a modal's or the reply field) is currently focused.
    pub fn refresh_ime_windows(&self) {
        self.update_ime_windows_for_text_field();
    }

    /// Physical client-area pixel position + cell metrics of the
    /// character at `char_pos` (wchar units) within the current
    /// composition. Used by `IMR_QUERYCHARPOSITION` so the IME's
    /// candidate popup can anchor to the right column. Returns `None`
    /// when no composition is active or `char_pos` is past the string
    /// end.
    pub fn composition_char_pixel_pos(&self, char_pos: u32) -> Option<(i32, i32, i32, i32)> {
        let state = self.composition.as_ref()?;
        if (char_pos as usize) > state.utf16_len() {
            return None;
        }
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (cursor_x, cursor_y) = self.cursor_pixel_pos();
        let cell_w = (cw * z) as i32;
        let cell_h = (ch * z) as i32;
        Some((
            cursor_x + cell_w * char_pos as i32,
            cursor_y,
            cell_w,
            cell_h,
        ))
    }

    /// Read-only view of the active composition. Used by the renderer,
    /// manual QA hooks, and the macOS `NSTextInputClient` adapter
    /// (`hasMarkedText` / `markedRange` / `firstRectForCharacterRange:`).
    /// `None` when no composition is active.
    pub fn composition(&self) -> Option<&CompositionState> {
        self.composition.as_ref()
    }

    /// UTF-16 length of the preedit the IME is composing into the focused
    /// widget, or `None` when nothing is marked (macOS `hasMarkedText` /
    /// `markedRange`, spec §4.3). A focused modal `TextField` reports its
    /// own `tf.ime` (so does the v0.5.17 reply field); anything else reports
    /// `App.composition`. An empty preedit (IME started, nothing typed yet)
    /// counts as unmarked.
    pub fn ime_marked_utf16_len(&self) -> Option<usize> {
        let len = if let Some(tf) = self.focused_text_field() {
            tf.ime.as_ref()?.text.encode_utf16().count()
        } else {
            self.composition.as_ref()?.utf16_len()
        };
        (len > 0).then_some(len)
    }

    /// Where the IME candidate window should anchor, as `(x, y, w, h)`
    /// physical px from the client top-left (macOS
    /// `firstRectForCharacterRange:`, spec §4.3): the focused
    /// `TextField`'s caret, else the start of the terminal preedit (the
    /// cursor cell when nothing is composing).
    pub fn ime_caret_rect_px(&self) -> (i32, i32, i32, i32) {
        if let Some(caret) = self.focused_text_field_rect_px() {
            let (left, top, right, bottom) = px_edges(caret);
            return (left, top, (right - left).max(1), (bottom - top).max(1));
        }
        if let Some(rect) = self.composition_char_pixel_pos(0) {
            return rect;
        }
        let (cw, ch) = self.painter.cell_size();
        let z = self.present_scale();
        let (x, y) = self.cursor_pixel_pos();
        (x, y, (cw * z) as i32, (ch * z) as i32)
    }

    /// Provide the current line context around the cursor for the IME's
    /// `IMR_DOCUMENTFEED` (typically ATOK 推測変換). Extracts 24 cells
    /// left + 24 cells right of the caret from the terminal grid — a
    /// balance between "enough context for prediction" and "not the
    /// whole scrollback".
    pub fn document_feed_context(&self) -> Option<String> {
        let session = self.active_session()?;
        Some(session.terminal().extract_line_around_caret(24, 24))
    }
}

/// A physical-pixel rect's `(left, top, right, bottom)` rounded to whole
/// pixels, the way `dip_to_px` rounds.
fn px_edges(r: Rect) -> (i32, i32, i32, i32) {
    (
        r.x.round() as i32,
        r.y.round() as i32,
        (r.x + r.width).round() as i32,
        (r.y + r.height).round() as i32,
    )
}
