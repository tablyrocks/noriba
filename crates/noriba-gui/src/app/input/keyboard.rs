//! Keyboard shortcut dispatch and IME composition routing. `handle_key`
//! / `handle_char` feed raw key input to the active terminal;
//! `dispatch_shortcut` resolves the shortcut table's actions (most of
//! which delegate into `modal_ops`/`terminal_ops`); the `on_widget_ime_*`
//! family and their IMM32 window-positioning helpers route a live
//! composition to whichever widget currently has focus.

use noriba_gallery::primitives::{BodyMdFontMetrics, CompositionSnapshot, KeyMods};
use noriba_input::{KeyEvent, encode};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, ImmGetContext,
    ImmNotifyIME, ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow,
    NI_COMPOSITIONSTR,
};

use crate::composition::CompositionState;
use crate::dispatch::WidgetAction;
use crate::shortcut::ShortcutAction;
use crate::state::app_state::TerminalCycleDir;
use crate::state::project::TerminalStatus;
use crate::widget_id::WidgetId;
use crate::window::dip_to_px;

use super::super::App;

impl App {
    /// Pure shortcut resolution and dispatch for `(vk, mods)`.
    /// Returns `false` if a modal is active or no shortcut resolved, `true` if handled.
    pub fn handle_key_shortcut(&mut self, vk: u32, mods: KeyMods) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        if let Some(action) = crate::shortcut::key_to_shortcut(vk, mods) {
            return self.dispatch_shortcut(action);
        }
        false
    }

    /// Change which widget has input focus, dropping any in-flight IME
    /// composition tied to the widget losing it — a modal opening or
    /// closing must not leave a stale preedit overlay targeting a widget
    /// that no longer has focus. When the widget losing focus was an
    /// actual IME target (`ModalTextField` or `MainTerminal`), also tell
    /// IMM32 itself to cancel — otherwise the IME can carry a live
    /// composition across the focus change and resurrect it against
    /// whatever now has focus.
    pub(in crate::app) fn set_focused_widget(&mut self, wid: WidgetId) {
        let old = self.state.focused_widget;
        if old == wid {
            return;
        }
        if matches!(old, WidgetId::ModalTextField | WidgetId::MainTerminal) {
            if old == WidgetId::ModalTextField
                && let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_cancel();
            }
            self.cancel_imm32_composition();
        }
        self.composition = None;
        self.state.focused_widget = wid;
    }

    /// Cancel any in-flight IMM32 composition at the OS level
    /// (`NI_COMPOSITIONSTR` / `CPS_CANCEL`). Shared by `set_focused_widget`
    /// (focus leaving an IME target) and the `on_widget_ime_*` fallthrough
    /// arms (a composition event arrives while a modal is open but not
    /// focused on its `TextField`) — both cases must stop the IME from
    /// carrying a live composition into a context that isn't expecting
    /// one.
    pub(in crate::app) fn cancel_imm32_composition(&self) {
        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut _);
            let himc = ImmGetContext(hwnd);
            if !himc.is_invalid() {
                let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                let _ = ImmReleaseContext(hwnd, himc);
            }
        }
    }

    pub fn handle_key(&mut self, ev: KeyEvent) -> bool {
        let Some(tid) = self.state.active_terminal else {
            return false;
        };
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return false;
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return false;
        };
        let app_mode = session.terminal().cursor_key_app_mode();
        let bytes = encode(&ev, app_mode);
        if !bytes.is_empty() {
            // Any keypress that will be sent to the shell also snaps the
            // viewport back to the live tail: browsing history must never
            // eat what the user is trying to type.
            session.scroll_to_live();
            let _ = session.send(&bytes);
            true
        } else {
            false
        }
    }

    pub fn handle_char(&mut self, ch: char) -> bool {
        if let Some(ev) = crate::input::char_to_key_event(ch, 0) {
            self.handle_key(ev)
        } else {
            false
        }
    }

    /// Runner calls this after modal + cycle handling but before the PTY
    /// fallback (spec §3.1). Returns `true` when the shortcut was
    /// recognised — even for no-op cases like an out-of-range index — so
    /// the Runner does NOT forward the key to the PTY. `CycleProjectPrev`
    /// / `CycleProjectNext` are consumed by the Runner earlier via
    /// `snapshot_project_ids` / `cycle_step` / `commit_cycle_mru` and are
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
                }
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
            ShortcutAction::CloseActiveTerminal => {
                if let Some(tid) = self.state.active_terminal {
                    self.dispatch(WidgetAction::CloseTerminal(tid));
                }
                true
            }
            ShortcutAction::OpenShellPicker => {
                self.push_shell_picker_modal();
                true
            }
            ShortcutAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                true
            }
        }
    }

    /// Begin a new IME composition session. Called from the Runner's
    /// `on_ime_start` on WM_IME_STARTCOMPOSITION. Resets state so the
    /// first `update_composition` starts from a clean slate.
    pub fn begin_composition(&mut self) {
        // No active terminal to preedit into — leave composition unset so
        // the overlay never anchors at the (0, 0) fallback `cursor_pixel_pos`
        // would otherwise hand it.
        if self.state.active_terminal.is_none() {
            return;
        }
        self.composition = Some(CompositionState::new(String::new(), Vec::new(), 0));
    }

    /// Replace the current composition with a fresh snapshot from the
    /// IME. Called on every WM_IME_COMPOSITION that carries GCS_COMPSTR.
    /// The IME always sends the full preedit string (not a delta) so we
    /// simply overwrite.
    pub fn update_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        if self.state.active_terminal.is_none() {
            return;
        }
        self.composition = Some(CompositionState::new(text, attrs, cursor_wchar));
    }

    /// Commit the composition string as if the user had typed it — the
    /// UTF-8 bytes go through the same `session.send` path that a
    /// WM_CHAR would use. Also clears composition state so the renderer
    /// stops drawing the overlay.
    pub fn commit_composition(&mut self, text: String) {
        self.composition = None;
        if text.is_empty() {
            return;
        }
        let Some(session) = self.active_session_mut() else {
            return;
        };
        session.scroll_to_live();
        let _ = session.send(text.as_bytes());
    }

    /// Clear composition state defensively — called on
    /// WM_IME_ENDCOMPOSITION. Usually a no-op because
    /// `commit_composition` already cleared, but handles the "IME
    /// cancelled without committing" path (Esc during composition).
    pub fn end_composition(&mut self) {
        self.composition = None;
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_COMPSTR`) routing (spec
    /// §3.5 / §4.5). `focused_widget` decides the destination: a modal's
    /// `TextField` when it is `ModalTextField`, otherwise the terminal's
    /// existing inline-preedit overlay.
    pub fn on_widget_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        if self.state.focused_widget == WidgetId::ModalTextField {
            let cs = CompositionState::new(text, attrs, cursor_wchar);
            let snapshot: CompositionSnapshot = (&cs).into();
            let font_metrics = BodyMdFontMetrics(&self.fonts);
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_update(&snapshot);
                tf.ensure_caret_visible(&font_metrics);
            }
            self.update_ime_windows_for_text_field();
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
        self.update_composition(text, attrs, cursor_wchar);
    }

    /// Widget-generic `WM_IME_COMPOSITION` (`GCS_RESULTSTR`) commit,
    /// mirroring `on_widget_ime_composition`'s routing. A focused modal
    /// `TextField` gets the committed text inserted in place of its
    /// preedit; otherwise it falls back to `commit_composition`, which
    /// sends the bytes to the active terminal session.
    pub fn on_widget_ime_result(&mut self, text: String) {
        if self.state.focused_widget == WidgetId::ModalTextField {
            let font_metrics = BodyMdFontMetrics(&self.fonts);
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_commit(&text);
                tf.ensure_caret_visible(&font_metrics);
            }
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
        if self.state.focused_widget == WidgetId::ModalTextField {
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let Some(tf) = modal.text_field_mut()
            {
                tf.on_composition_cancel();
            }
            return;
        }
        if !self.state.modal_stack.is_empty() {
            self.cancel_imm32_composition();
            return;
        }
        self.end_composition();
    }

    /// Reposition the IMM32 composition/candidate windows at the
    /// focused modal `TextField`'s caret. Stubbed in Task 11 (no-op);
    /// Task 12 implements the `ImmSetCompositionWindow` /
    /// `ImmSetCandidateWindow` calls.
    pub fn update_ime_windows_for_text_field(&self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        let Some(text_field) = modal.text_field() else {
            return;
        };
        let font_metrics = BodyMdFontMetrics(&self.fonts);
        let caret_rect = text_field.cursor_pixel_rect(&font_metrics);
        let scale = self.dpi_scale;

        let point = POINT {
            x: dip_to_px(caret_rect.x, scale),
            y: dip_to_px(caret_rect.y + caret_rect.height, scale),
        };
        let excl = RECT {
            left: dip_to_px(caret_rect.x, scale),
            top: dip_to_px(caret_rect.y, scale),
            right: dip_to_px(caret_rect.x + caret_rect.width, scale),
            bottom: dip_to_px(caret_rect.y + caret_rect.height, scale),
        };

        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut _);
            let himc = ImmGetContext(hwnd);
            if himc.is_invalid() {
                return;
            }
            let cf = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: point,
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &cf);
            let candf = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: point,
                rcArea: excl,
            };
            let _ = ImmSetCandidateWindow(himc, &candf);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }

    /// Refresh IME composition/candidate window positions if a modal
    /// `TextField` is currently focused.
    pub fn refresh_ime_windows(&self) {
        if matches!(self.state.focused_widget, WidgetId::ModalTextField) {
            self.update_ime_windows_for_text_field();
        }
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

    /// Read-only view of the active composition (renderer / manual QA
    /// hooks). `None` when no composition is active.
    #[allow(dead_code)] // renderer/QA hook API; not consumed on the main path today
    pub fn composition(&self) -> Option<&CompositionState> {
        self.composition.as_ref()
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
