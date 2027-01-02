//! `App::dispatch`: the semantic `WidgetAction` -> behaviour switch. Moved
//! out of `modal_ops.rs` unchanged to keep that file under the 1,000-line
//! guideline (#169).

use noriba_config::crash_report::ActionKind;

use crate::dispatch::{self, WidgetAction};
use crate::state::modal::{Modal, ModalForm};
use crate::widget_id::WidgetId;

use super::{App, ClickRoute, dispatch_button_to_gui, mode_for_click_count};

impl App {
    /// Dispatcher for `WidgetAction` (P3 Task 7; fleshed out through
    /// Task 14). Returns `Some(ClickRoute)` only for `MainTerminalBody` —
    /// the one action whose caller (`Runner::on_mouse_down`) still needs
    /// to know the routing decision to keep its own drag/release
    /// bookkeeping (`pressed_route`, `dragging`) in sync. Every other
    /// arm is fully self-contained and returns `None`.
    pub fn dispatch(&mut self, action: WidgetAction) -> Option<ClickRoute> {
        self.action_history.push(ActionKind::Dispatch {
            action_variant: format!("{action:?}")
                .split('{')
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
        });
        match action {
            WidgetAction::NewProject => {
                self.push_modal(Modal::new_project());
                None
            }
            WidgetAction::SelectProject(pid) => {
                let prev_active = self.state.active_terminal;
                self.state.set_active_project(pid);
                self.action_history.push(ActionKind::ProjectSwitch {
                    pid: format!("{pid:?}"),
                });
                self.start_gradient_transition(prev_active, self.state.active_terminal);
                self.mark_dirty();
                self.note_user_selected();
                None
            }
            WidgetAction::EditProject(pid) => {
                // `EditProjectButton` is only ever drawn for non-default
                // projects (S1); this guard is defensive against a stray
                // dispatch for one that isn't.
                let project = self.state.projects.iter().find(|p| p.id == pid)?;
                if project.is_default {
                    return None;
                }
                // Built from borrows; the borrow ends before `push_modal`.
                let modal = Modal::rename_project(pid, &project.name, &project.passcode);
                self.push_modal(modal);
                None
            }
            WidgetAction::DeleteProject(pid) => {
                // `DeleteProjectButton` is only ever drawn for non-default
                // projects (Task 17); this guard is defensive against a
                // stray dispatch for one that isn't.
                let project = self.state.projects.iter().find(|p| p.id == pid)?;
                if project.is_default {
                    return None;
                }
                let name = project.name.clone();
                let count = project.terminals.len();
                self.push_modal(Modal::delete_project(pid, name, count));
                None
            }
            WidgetAction::OpenShellPicker => {
                self.request_new_terminal();
                None
            }
            WidgetAction::SelectTerminal(tid) => {
                self.set_active_terminal(tid);
                self.note_user_selected();
                None
            }
            WidgetAction::ListOpenRow { rev, index, shift } => {
                self.open_list_row(rev, index, shift);
                None
            }
            WidgetAction::ListInsertRow { rev, index } => {
                self.insert_list_row(rev, index);
                None
            }
            WidgetAction::ListClose { rev } => {
                self.close_list(rev);
                None
            }
            WidgetAction::CloseTerminal(tid) => {
                self.request_close_terminal(tid);
                None
            }
            WidgetAction::CarouselPrev => {
                self.state.carousel_prev();
                None
            }
            WidgetAction::CarouselNext => {
                // The cards are `terminal_rows` (local, then remote), not the
                // local terminals alone.
                let card_count = self
                    .state
                    .active_project
                    .map(|pid| self.state.terminal_rows(pid).len())
                    .unwrap_or(0);
                self.state.carousel_next(card_count);
                None
            }
            WidgetAction::StartSplitterDrag { at_x } => {
                self.start_splitter_drag(at_x);
                None
            }
            WidgetAction::StartViewerSplitterDrag { at_x } => {
                self.start_viewer_splitter_drag(at_x);
                None
            }
            WidgetAction::ViewerSetMode(tid, mode) => {
                self.viewer_set_mode(tid, mode);
                None
            }
            WidgetAction::ViewerSetCopyFormat(format) => {
                self.viewer_set_copy_format(format);
                None
            }
            WidgetAction::ViewerClose(tid) => {
                self.close_viewer(tid);
                None
            }
            WidgetAction::BrowserBack(tid) => {
                self.browser_back(tid);
                None
            }
            WidgetAction::BrowserForward(tid) => {
                self.browser_forward(tid);
                None
            }
            WidgetAction::BrowserReloadStop(tid) => {
                self.browser_reload_or_stop(tid);
                None
            }
            WidgetAction::BrowserReload(tid) => {
                self.browser_reload_crashed(tid);
                None
            }
            WidgetAction::BrowserCopyUrl(tid) => {
                self.browser_copy_url(tid);
                None
            }
            WidgetAction::BrowserOpenExternal(tid) => {
                self.browser_open_external(tid);
                None
            }
            WidgetAction::BrowserClose(tid) => {
                self.browser_close_button(tid);
                None
            }
            WidgetAction::BrowserFocusBody => {
                self.browser_focus_body();
                None
            }
            WidgetAction::BrowserNoticeAction(tid) => {
                self.browser_notice_action(tid);
                None
            }
            WidgetAction::BrowserNoticeClose(tid) => {
                self.browser_dismiss_notice(tid);
                None
            }
            WidgetAction::PaneSwitch(tid, front) => {
                self.browser_switch_pane(tid, front);
                None
            }
            WidgetAction::ViewerFocusBody => {
                self.viewer_focus_body();
                None
            }
            WidgetAction::MainTerminalBody {
                x_in_body,
                y_in_body,
                button,
                click_count,
                mods,
            } => {
                // No session to select in or forward mouse bytes to.
                self.state.active_terminal?;
                // A primary press on the terminal takes keyboard focus back
                // from the viewer page (cursor solid again, chords and close
                // target the terminal). The click itself is routed as usual.
                if matches!(button, dispatch::MouseButton::Left) {
                    self.set_viewer_focused(false);
                    self.set_browser_focused(false);
                }
                // `x_in_body`/`y_in_body` are in DIP, relative to the
                // body rect's origin (see `dispatch::widget_id_to_action`).
                // Adding the origin back recovers the hit point in DIP;
                // multiplying by `present_scale()` recovers the physical
                // client-pixel coordinate `handle_mouse_click` /
                // `begin_selection` expect (both feed `pixel_to_cell_math`,
                // which divides by `present_scale()` internally).
                let body = self.main_terminal_body_rect()?;
                let scale = self.present_scale();
                let x = ((x_in_body + body.x) * scale) as i32;
                let y = ((y_in_body + body.y) * scale) as i32;
                let gui_button = dispatch_button_to_gui(button);
                // v0.4.15: the right button pastes / forwards / does nothing
                // (spec §3.3.3); it never starts a selection.
                if matches!(button, dispatch::MouseButton::Right) {
                    return Some(self.handle_right_press(x, y, mods));
                }
                let route = self.handle_mouse_click(gui_button, x, y, mods);
                if route == ClickRoute::Selection && matches!(button, dispatch::MouseButton::Left) {
                    self.begin_selection(x, y, mode_for_click_count(click_count));
                }
                Some(route)
            }
            WidgetAction::RemoteInput(action) => {
                self.dispatch_remote_input(action);
                None
            }
            WidgetAction::MainTerminalClose => {
                if let Some(tid) = self.state.active_terminal {
                    self.request_close_terminal(tid);
                }
                None
            }
            WidgetAction::ModalScrimClick => {
                if let Some(modal) = self.state.modal_stack.last()
                    && modal.scrim_close_ok
                {
                    self.close_top_modal_cancel();
                }
                None
            }
            WidgetAction::ModalFrameClick => {
                // Absorb the click; the modal panel itself is not an
                // interactive control, but we must not fall through to
                // the scrim (which would close a `scrim_close_ok`
                // modal for a click that visibly landed on the panel).
                None
            }
            WidgetAction::ModalConfirm => {
                self.confirm_top_modal();
                None
            }
            WidgetAction::ModalPrimary => {
                self.commit_primary_action();
                None
            }
            WidgetAction::ModalDestructive => {
                self.commit_destructive_action();
                None
            }
            WidgetAction::ModalCancel => {
                self.close_top_modal_cancel();
                None
            }
            WidgetAction::ModalStop => {
                self.toggle_stop_checked();
                None
            }
            WidgetAction::ModalFocusTextField => {
                // A click aimed at the terminal that lands on the prompt's
                // field just as the dialog appears must not pick the field
                // (typing would then reach the page).
                let guarded = self
                    .state
                    .modal_stack
                    .last()
                    .is_some_and(|m| m.answer_guard_active(std::time::Instant::now()));
                if !guarded && self.state.modal_stack.last_mut().is_some() {
                    self.set_focused_widget(WidgetId::ModalTextField);
                    if let Some(modal) = self.state.modal_stack.last_mut() {
                        modal.focused_ordinal = 0;
                        // A click is the user's own choice of the field.
                        modal.unlock_prompt_field();
                    }
                    // #354: the ordinal is set only now, so sync again.
                    self.sync_ime_off();
                    self.invalidate();
                }
                None
            }
            WidgetAction::ModalFocusPasscodeField => {
                if self.state.modal_stack.last_mut().is_some() {
                    self.set_focused_widget(WidgetId::ModalPasscodeField);
                    if let Some(modal) = self.state.modal_stack.last_mut() {
                        modal.focused_ordinal = 1;
                    }
                    // #354: the ordinal is set only now, so sync again.
                    self.sync_ime_off();
                    self.invalidate();
                }
                None
            }
            WidgetAction::ModalGeneratePasscode => {
                // #357: the click lands the focus on the filled field, as typing there would.
                let filled = self
                    .state
                    .modal_stack
                    .last_mut()
                    .is_some_and(|m| m.generate_passcode_into_field());
                if filled {
                    // The same move as a click on the field, so the #354 IME sync stays in one arm.
                    self.dispatch(WidgetAction::ModalFocusPasscodeField);
                }
                None
            }
            WidgetAction::ShellPickerConfirm(shell) => {
                self.confirm_shell_picker(shell);
                None
            }
            WidgetAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                None
            }
            WidgetAction::TogglePreviews => {
                self.toggle_previews();
                None
            }
            // #438: a stale click (nothing held any more) does nothing.
            WidgetAction::DeliverHeld(tid) => {
                if self.deliver_held_now(tid) {
                    self.invalidate();
                }
                None
            }
            WidgetAction::ToggleSidebar => {
                self.toggle_sidebar();
                None
            }
            WidgetAction::TerminalSettingsClick(widget) => {
                // #169: the Web Browser tab's button asks, over the settings.
                let asks_to_clear = widget == WidgetId::TerminalSettingsClearBrowserData;
                let new_focus = if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.handle_click(widget);
                    Some(state.focused_widget_id())
                } else {
                    None
                };
                if let Some(focus) = new_focus {
                    self.set_focused_widget(focus);
                    self.invalidate();
                    if asks_to_clear {
                        self.ask_to_clear_browser_data();
                    }
                }
                None
            }
            WidgetAction::TerminalSettingsScrollbarDown { at_y } => {
                if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.start_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::TerminalSettingsSchemeScrollbarDown { at_y } => {
                if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.start_scheme_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::TerminalSettingsNetworkScrollbarDown { at_y } => {
                if let Some(modal) = self.state.modal_stack.last_mut()
                    && let ModalForm::TerminalSettings(state) = &mut modal.form
                {
                    state.network.start_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::ProjectPeersClick(widget) => {
                if let Some(modal) = self.state.modal_stack.last_mut() {
                    modal.click_project_peers(widget);
                    let focus = modal.focused_widget_id();
                    self.set_focused_widget(focus);
                    self.invalidate();
                }
                None
            }
            WidgetAction::ProjectPeersScrollbarDown { at_y } => {
                if let Some(peers) = self
                    .state
                    .modal_stack
                    .last_mut()
                    .and_then(|m| m.project_peers_mut())
                {
                    peers.start_scrollbar_drag(at_y);
                    self.invalidate();
                }
                None
            }
            WidgetAction::TerminalReconnect(tid) if self.terminal_is_dead(tid) => {
                if let Err(err) = self.reconnect_terminal(tid) {
                    tracing::warn!(?err, ?tid, "failed to reconnect terminal");
                }
                self.mark_dirty();
                None
            }
            WidgetAction::TerminalClose(tid) if self.terminal_is_dead(tid) => {
                self.close_terminal(tid);
                None
            }
            // #213: a stale hit (clicked again before the next paint) on a
            // terminal that is no longer dead does nothing.
            WidgetAction::TerminalReconnect(_) | WidgetAction::TerminalClose(_) => None,
        }
    }
}
