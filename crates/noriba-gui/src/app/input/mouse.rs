//! Mouse routing (selection vs. PTY SGR forwarding), wheel scrolling,
//! text selection, and the splitter / scrollbar drag state machines
//! that share the same "pointer moved while a button/thumb is held"
//! shape as mouse-drag.

use noriba_config::crash_report::ActionKind;
use noriba_input::{
    MouseAction as InputMouseAction, MouseButton as InputMouseButton, MouseModifiers,
    encode_mouse_event, encode_wheel,
};
use noriba_messaging::mirror::InputKey;
use noriba_terminal::{MouseTrackingMode, SelectionMode};

use crate::animation::SplitterDrag;
use crate::state::app_state::AppState;
use crate::state::modal::ModalForm;
use crate::widget_id::WidgetId;
use crate::widget_tree::WidgetNode;
use crate::window::{MOD_ALT, MOD_CTRL, MOD_SHIFT, MouseButton as GuiMouseButton};

use super::super::{
    App, ClickRoute, WheelOutcome, drag_button, drag_should_route_to_pty, route_mouse_pure,
};
use super::mouse_clipboard::{RightPressAction, right_press_action};

/// The sidebar width implied by the splitter pointer being at `x`,
/// given the drag's starting snapshot — `drag_start_width` shifted by
/// however far the pointer has moved from `drag_start_x`, clamped to
/// spec §4.4's 200..=500 range. Extracted as a free function (mirrors
/// `pixel_to_cell_math`) so the clamp/delta arithmetic is testable
/// without a live `App`.
pub(in crate::app) fn splitter_width_at(drag: SplitterDrag, x: f32) -> f32 {
    (drag.drag_start_width + (x - drag.drag_start_x))
        .clamp(AppState::SIDEBAR_MIN_PX, AppState::SIDEBAR_MAX_PX)
}

/// Translate our GUI-side modifier bitfield into `noriba-input`'s
/// `MouseModifiers` struct. Keeps the encoding call sites terse and
/// makes it obvious which bits map where.
fn mods_to_input(mods: u32) -> MouseModifiers {
    MouseModifiers {
        shift: mods & MOD_SHIFT != 0,
        alt: mods & MOD_ALT != 0,
        ctrl: mods & MOD_CTRL != 0,
    }
}

/// Translate GUI-side `MouseButton` (Left/Middle/Right only for click)
/// into `noriba-input`'s enum. Wheel gets its own callers.
fn gui_button_to_input(b: GuiMouseButton) -> InputMouseButton {
    match b {
        GuiMouseButton::Left => InputMouseButton::Left,
        GuiMouseButton::Middle => InputMouseButton::Middle,
        GuiMouseButton::Right => InputMouseButton::Right,
    }
}

impl App {
    /// Begin dragging the Sidebar/RightSide splitter: snapshot the
    /// pointer's starting x and the sidebar width at that moment (spec
    /// §4.4). Called from `dispatch(StartSplitterDrag)`.
    pub fn start_splitter_drag(&mut self, at_x: f32) {
        self.animations.splitter_drag = Some(SplitterDrag {
            drag_start_x: at_x,
            drag_start_width: self.state.sidebar_width,
        });
    }

    /// Recompute `sidebar_width` from the pointer's current x during an
    /// active splitter drag, clamped to `AppState::SIDEBAR_MIN_PX..=
    /// SIDEBAR_MAX_PX`. A no-op when no drag is in progress.
    pub fn drag_splitter_to(&mut self, x: f32) {
        if let Some(drag) = self.animations.splitter_drag {
            self.state.sidebar_width = splitter_width_at(drag, x);
            self.mark_dirty();
        }
    }

    /// Clear the splitter drag state. Called on mouse-up.
    pub fn end_splitter_drag(&mut self) {
        self.animations.splitter_drag = None;
    }

    /// Whether the Sidebar/RightSide splitter is currently being
    /// dragged. `Runner` consults this to route `on_mouse_move` /
    /// `on_mouse_up` to the splitter instead of selection UI.
    pub fn is_splitter_dragging(&self) -> bool {
        self.animations.splitter_drag.is_some()
    }

    /// The terminal | splitter | viewer split from the last frame.
    pub(crate) fn viewer_split(&self) -> Option<crate::viewer::layout::ViewerSplit> {
        let tree = self.last_tree.as_ref()?;
        let (mut terminal, mut splitter, mut viewer) = (None, None, None);
        for node in &tree.nodes {
            match node {
                WidgetNode::MainTerminalContainer { rect, .. } => terminal = Some(*rect),
                WidgetNode::ViewerSplitter { rect } => splitter = Some(*rect),
                WidgetNode::ViewerContainer { rect, .. }
                | WidgetNode::BrowserContainer { rect, .. } => viewer = Some(*rect),
                _ => {}
            }
        }
        Some(crate::viewer::layout::ViewerSplit {
            terminal: terminal?,
            splitter: splitter?,
            viewer: viewer?,
        })
    }

    /// Test-only: the viewer split of the last laid-out frame.
    #[doc(hidden)]
    pub fn test_viewer_split(&self) -> Option<crate::viewer::layout::ViewerSplit> {
        self.viewer_split()
    }

    /// Begin dragging the terminal/viewer splitter (v0.5.0).
    pub fn start_viewer_splitter_drag(&mut self, _at_x: f32) {
        // The area is the terminal + splitter + viewer span at drag start.
        if let Some(split) = self.viewer_split() {
            let area = noriba_gallery::primitives::Rect::new(
                split.terminal.x,
                split.terminal.y,
                split.viewer.x + split.viewer.width - split.terminal.x,
                split.terminal.height,
            );
            self.animations.viewer_splitter_drag =
                Some(crate::animation::ViewerSplitterDrag { area });
        }
    }

    /// Update the viewer width ratio from the pointer's x (client DIPs).
    pub fn drag_viewer_splitter_to(&mut self, x: f32) {
        if let Some(drag) = self.animations.viewer_splitter_drag {
            self.state.viewer.width_ratio = crate::viewer::layout::ratio_for_drag(drag.area, x);
            self.mark_dirty();
        }
    }

    /// End the drag and persist the ratio to settings.
    pub fn end_viewer_splitter_drag(&mut self) {
        if self.animations.viewer_splitter_drag.take().is_some() {
            self.settings.viewer.width_ratio = self.state.viewer.width_ratio;
            self.mark_settings_dirty();
        }
    }

    pub fn is_viewer_splitter_dragging(&self) -> bool {
        self.animations.viewer_splitter_drag.is_some()
    }

    /// Whether the Terminal Settings modal's font list scrollbar is currently
    /// being dragged.
    pub fn is_font_scrollbar_dragging(&self) -> bool {
        if let Some(modal) = self.state.modal_stack.last()
            && let ModalForm::TerminalSettings(state) = &modal.form
        {
            state.is_scrollbar_dragging()
        } else {
            false
        }
    }

    /// Update font list scroll position while the scrollbar thumb is dragged.
    pub fn drag_font_scrollbar_to(&mut self, at_y: f32) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.drag_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Clear the font list scrollbar drag state.
    pub fn end_font_scrollbar_drag(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.end_scrollbar_drag();
            self.invalidate();
        }
    }

    /// Whether the Terminal Settings modal's color scheme list scrollbar is currently
    /// being dragged.
    pub fn is_scheme_scrollbar_dragging(&self) -> bool {
        if let Some(modal) = self.state.modal_stack.last()
            && let ModalForm::TerminalSettings(state) = &modal.form
        {
            state.is_scheme_scrollbar_dragging()
        } else {
            false
        }
    }

    /// Update color scheme list scroll position while the scrollbar thumb is dragged.
    pub fn drag_scheme_scrollbar_to(&mut self, at_y: f32) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.drag_scheme_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Whether any modal list scrollbar (the Settings font, color scheme and Network peers lists, or the Edit
    /// project list) is being dragged.
    pub fn is_settings_scrollbar_dragging(&self) -> bool {
        self.is_font_scrollbar_dragging()
            || self.is_scheme_scrollbar_dragging()
            || self.is_network_scrollbar_dragging()
            || self.is_project_peers_scrollbar_dragging()
    }

    /// Whether the Edit project list's scrollbar thumb is being dragged (#375).
    pub fn is_project_peers_scrollbar_dragging(&self) -> bool {
        self.state
            .modal_stack
            .last()
            .and_then(|m| m.project_peers())
            .is_some_and(|p| p.is_scrollbar_dragging())
    }

    /// Moves the list whose scrollbar thumb is being dragged (only one drag is ever in flight).
    pub fn drag_settings_scrollbar_to(&mut self, at_y: f32) {
        if self.is_font_scrollbar_dragging() {
            self.drag_font_scrollbar_to(at_y);
        } else if self.is_scheme_scrollbar_dragging() {
            self.drag_scheme_scrollbar_to(at_y);
        } else if self.is_network_scrollbar_dragging() {
            self.drag_network_scrollbar_to(at_y);
        } else if let Some(peers) = self
            .state
            .modal_stack
            .last_mut()
            .and_then(|m| m.project_peers_mut())
        {
            peers.drag_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Ends whichever list scrollbar drag is in flight.
    pub fn end_settings_scrollbar_drag(&mut self) {
        if self.is_font_scrollbar_dragging() {
            self.end_font_scrollbar_drag();
        } else if self.is_scheme_scrollbar_dragging() {
            self.end_scheme_scrollbar_drag();
        } else if self.is_network_scrollbar_dragging() {
            self.end_network_scrollbar_drag();
        } else if let Some(peers) = self
            .state
            .modal_stack
            .last_mut()
            .and_then(|m| m.project_peers_mut())
        {
            peers.end_scrollbar_drag();
            self.invalidate();
        }
    }

    /// Whether the Settings modal's Network tab peer list scrollbar is being dragged (#375).
    pub fn is_network_scrollbar_dragging(&self) -> bool {
        if let Some(modal) = self.state.modal_stack.last()
            && let ModalForm::TerminalSettings(state) = &modal.form
        {
            state.network.is_scrollbar_dragging()
        } else {
            false
        }
    }

    /// Update the peer list scroll position while its scrollbar thumb is dragged (#375).
    pub fn drag_network_scrollbar_to(&mut self, at_y: f32) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.network.drag_scrollbar_to(at_y);
            self.invalidate();
        }
    }

    /// Clear the peer list scrollbar drag state (#375).
    pub fn end_network_scrollbar_drag(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.network.end_scrollbar_drag();
            self.invalidate();
        }
    }

    /// Clear the color scheme list scrollbar drag state.
    pub fn end_scheme_scrollbar_drag(&mut self) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            state.end_scheme_scrollbar_drag();
            self.invalidate();
        }
    }

    /// Begin a mouse selection at the client-area pixel `(x, y)` using
    /// `mode`. Called on WM_LBUTTONDOWN by `Runner`.
    pub fn begin_selection(&mut self, x: i32, y: i32, mode: SelectionMode) {
        if self.active_is_remote() {
            return;
        }
        let (col, row) = self.pixel_to_cell(x, y);
        if let Some(session) = self.active_session_mut() {
            session.begin_selection(row, col, mode);
        }
    }

    /// Extend the active selection to client-area pixel `(x, y)`. Called
    /// on WM_MOUSEMOVE with the left button held.
    pub fn update_selection(&mut self, x: i32, y: i32) {
        let (col, row) = self.pixel_to_cell(x, y);
        if let Some(session) = self.active_session_mut() {
            session.update_selection(row, col);
        }
    }

    /// Discard any active selection.
    #[allow(dead_code)] // callers land as Feature 6 grows (Escape to cancel etc.)
    pub fn clear_selection(&mut self) {
        if let Some(session) = self.active_session_mut() {
            session.clear_selection();
        }
    }

    /// Selection text ready for the clipboard, if any. `Runner` writes
    /// this out via `clipboard::write_text` on Ctrl+Shift+C.
    pub fn selected_text(&self) -> Option<String> {
        self.active_session().and_then(|s| s.selected_text())
    }

    /// The `[clipboard]` settings (v0.4.15): copy on select and right-click
    /// paste.
    pub fn clipboard_settings(&self) -> noriba_config::settings::ClipboardSettings {
        self.settings.clipboard
    }

    /// Replace the `[clipboard]` settings. The Terminal Settings Save path
    /// persists them with `mark_settings_dirty`; tests use this to opt in.
    pub fn set_clipboard_settings(&mut self, value: noriba_config::settings::ClipboardSettings) {
        self.settings.clipboard = value;
    }

    /// Write the non-empty selection to the system clipboard (the
    /// router's copy chord and the Edit ▸ Copy menu item). No selection
    /// leaves the clipboard untouched.
    pub fn copy_selection_to_clipboard(&self) {
        if let Some(text) = self.selected_text()
            && !text.is_empty()
            && !self.window().write_clipboard_text(&text)
        {
            // Copy on select is easy to miss, so leave a trace.
            tracing::debug!(len = text.len(), "clipboard write failed");
        }
    }

    /// Decide whether an incoming mouse event should drive local
    /// selection UI or be forwarded to the PTY as an SGR mouse sequence.
    /// Shift always forces `Selection`, even when the child app has
    /// requested mouse tracking — the xterm/WT/WezTerm escape hatch.
    pub fn route_mouse(&self, mods: u32) -> ClickRoute {
        // A remote screen has nothing to forward to: the local-selection
        // route, whose handlers find no session and start nothing.
        if self.active_is_remote() {
            return ClickRoute::Selection;
        }
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        route_mouse_pure(tracking, mods)
    }

    /// Handle a mouse button press. Returns whether the event was
    /// consumed by the selection UI (Runner should keep driving its
    /// click-count / drag state) or forwarded to the PTY.
    pub fn handle_mouse_click(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
    ) -> ClickRoute {
        // v0.4.8: this path never resolves a `WidgetId` (it's the
        // terminal-body selection/PTY-forwarding fallback, not a widget
        // click), so record button + position instead. Widget clicks
        // that go through `App::dispatch` get their own `Dispatch` entry.
        self.action_history.push(ActionKind::Click {
            widget_id: format!("mouse:{button:?}@({x},{y})"),
        });
        if button == GuiMouseButton::Left {
            self.state.pins.app_drag = None;
        }
        match self.route_mouse(mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Press,
                    col + 1, // 0-based → 1-based
                    row + 1,
                    mods_to_input(mods),
                );
                if let Some(session) = self.active_session_mut() {
                    // A click handed to a mouse-tracking app (vim
                    // `mouse=a`, htop) makes it redraw, so a Shift+drag
                    // selection would linger on unrelated cells.
                    session.clear_selection();
                    let _ = session.send(&bytes);
                }
                if let Some(tid) = self.state.active_terminal {
                    self.note_user_input(tid);
                }
                if button == GuiMouseButton::Left {
                    self.app_drag_begin((col, row));
                }
                ClickRoute::Pty
            }
        }
    }

    /// A right-button press in the terminal body (v0.4.15, spec §3.3.3):
    /// forward it to a mouse-tracking app as SGR button 2, paste the
    /// clipboard, or do nothing. Returns the route the router pins for the
    /// matching release (`Pty` only when forwarded).
    pub fn handle_right_press(&mut self, x: i32, y: i32, mods: u32) -> ClickRoute {
        let route = self.route_mouse(mods);
        match right_press_action(route, self.settings.clipboard.right_click_paste) {
            RightPressAction::Forward => self.handle_mouse_click(GuiMouseButton::Right, x, y, mods),
            RightPressAction::Paste => {
                self.paste_clipboard();
                ClickRoute::Selection
            }
            RightPressAction::Ignore => ClickRoute::Selection,
        }
    }

    /// Handle a mouse move while a button is held. Drag events only
    /// reach the PTY when the child has requested ButtonEvent tracking
    /// (?1002) — Normal tracking (?1000) reports press/release but not
    /// drag.
    pub fn handle_mouse_drag(&mut self, x: i32, y: i32, buttons: u32, mods: u32) -> ClickRoute {
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        match drag_should_route_to_pty(tracking, buttons, mods) {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(drag_button(buttons)),
                    InputMouseAction::Move,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                if let Some(session) = self.active_session_mut() {
                    let _ = session.send(&bytes);
                }
                ClickRoute::Pty
            }
        }
    }

    /// Handle a mouse button release. `forced_route` is the route
    /// `handle_mouse_click` already decided for this button's *press* —
    /// reused here instead of re-derived from live modifier state so a
    /// press/release pair can never split across Selection/Pty when the
    /// user toggles Shift mid-click (which would otherwise send an
    /// orphaned SGR release with no matching press, or leave a press
    /// with no matching release; see final-review finding I2).
    pub fn handle_mouse_release(
        &mut self,
        button: GuiMouseButton,
        x: i32,
        y: i32,
        mods: u32,
        forced_route: ClickRoute,
    ) -> ClickRoute {
        match forced_route {
            ClickRoute::Selection => ClickRoute::Selection,
            ClickRoute::Pty => {
                let (col, row) = self.pixel_to_cell(x, y);
                let bytes = encode_mouse_event(
                    gui_button_to_input(button),
                    InputMouseAction::Release,
                    col + 1,
                    row + 1,
                    mods_to_input(mods),
                );
                if button == GuiMouseButton::Left {
                    self.app_drag_end((col, row));
                }
                if let Some(session) = self.active_session_mut() {
                    let _ = session.send(&bytes);
                }
                ClickRoute::Pty
            }
        }
    }

    /// Feed a raw `WM_MOUSEWHEEL` delta through the accumulator and
    /// either scroll locally (mouse-tracking off, or Shift bypass) or
    /// forward one wheel event per full notch to the PTY (mouse-tracking
    /// on). Shift is the xterm-compat escape hatch for local scrollback
    /// even inside a TUI (spec §7.2). Returns a `WheelOutcome` so the
    /// Runner can invalidate the client area only when the visible
    /// viewport actually moved.
    pub fn handle_wheel(&mut self, delta_raw: i32, x: i32, y: i32, mods: u32) -> WheelOutcome {
        let modal_open = !self.state.modal_stack.is_empty();
        let notches = crate::wheel::accumulate_wheel(&mut self.wheel_accumulator, delta_raw);
        if notches == 0 {
            return WheelOutcome::NoOp;
        }
        if !modal_open {
            let s = self.input_scale();
            if let Some(outcome) = self.wheel_over_sidebar(notches, x as f32 / s, y as f32 / s) {
                return outcome;
            }
        }
        if self.active_is_remote() && !modal_open {
            let key = if notches > 0 {
                InputKey::ScrollUp
            } else {
                InputKey::ScrollDown
            };
            return if self.send_remote_active_key(key) {
                WheelOutcome::LocalScrolled
            } else {
                WheelOutcome::NoOp
            };
        }
        if !self.state.modal_stack.is_empty() {
            let s = self.input_scale();
            let dip_x = x as f32 / s;
            let dip_y = y as f32 / s;
            let hit = self.hit_test_at(dip_x, dip_y);
            if let Some(hit) = &hit
                && matches!(
                    hit,
                    WidgetId::ModalProjectPeerList
                        | WidgetId::ModalProjectPeerRow(_)
                        | WidgetId::ModalProjectPeerScrollbar
                )
                && let Some(peers) = self
                    .state
                    .modal_stack
                    .last_mut()
                    .and_then(|m| m.project_peers_mut())
            {
                peers.scroll_by(-notches);
                return WheelOutcome::LocalScrolled;
            }
            if let Some(modal) = self.state.modal_stack.last_mut()
                && let ModalForm::TerminalSettings(state) = &mut modal.form
                && let Some(hit) = hit
            {
                if matches!(
                    hit,
                    WidgetId::TerminalSettingsFontList
                        | WidgetId::TerminalSettingsFontItem(_)
                        | WidgetId::TerminalSettingsFontScrollbar
                ) {
                    state.scroll_font_list(-notches);
                    return WheelOutcome::LocalScrolled;
                }
                if matches!(
                    hit,
                    WidgetId::TerminalSettingsColorSchemeList
                        | WidgetId::TerminalSettingsColorSchemeItem(_)
                        | WidgetId::TerminalSettingsColorSchemeScrollbar
                ) {
                    state.scroll_scheme_list(-notches);
                    return WheelOutcome::LocalScrolled;
                }
                if matches!(
                    hit,
                    WidgetId::ModalNetworkPeerList
                        | WidgetId::ModalNetworkPeerRow(_)
                        | WidgetId::ModalNetworkPeerRemove(_)
                        | WidgetId::ModalNetworkScrollbar
                ) {
                    state.network.scroll_by(-notches);
                    return WheelOutcome::LocalScrolled;
                }
            }
            return WheelOutcome::NoOp;
        }
        let shift = mods & MOD_SHIFT != 0;
        let tracking = self
            .active_session()
            .map(|s| s.terminal().mouse_tracking())
            .unwrap_or(MouseTrackingMode::Off);
        if shift || tracking == MouseTrackingMode::Off {
            let moved = self.scroll_by(notches * self.cached_scroll_lines as i32);
            return if moved {
                WheelOutcome::LocalScrolled
            } else {
                WheelOutcome::NoOp
            };
        }
        let (col, row) = self.pixel_to_cell(x, y);
        // Each notch fires one wheel event, matching xterm behaviour and
        // Ink's per-notch line-count expectation.
        let button = if notches > 0 {
            InputMouseButton::WheelUp
        } else {
            InputMouseButton::WheelDown
        };
        self.state.pins.app_drag = None;
        if let Some(session) = self.active_session_mut() {
            // The app scrolls its own content, moving it out from under
            // any selection.
            session.clear_selection();
            for _ in 0..notches.unsigned_abs() as usize {
                let bytes = encode_wheel(button, col + 1, row + 1, mods_to_input(mods));
                let _ = session.send(&bytes);
            }
        }
        WheelOutcome::PtyForwarded
    }
}
