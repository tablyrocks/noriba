//! Modal lifecycle: opening/closing animation, key routing while a
//! modal is on top of the stack, and the top-level `WidgetAction`
//! dispatcher (most of whose arms are modal actions — the mouse/PTY
//! arms delegate into `input::mouse` and `terminal_ops`).

use std::sync::Arc;
use std::time::Instant;

use noriba_config::FontConfig;
use noriba_config::crash_report::ActionKind;
use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{BodyMdCaretMetrics, CompositionSnapshot, KeyMods};
use noriba_render::RenderBackend;

use crate::composition::CompositionState;
use crate::dispatch::{self, WidgetAction};
use crate::shortcut::ShortcutScheme;
use crate::state::app_state::ToastItem;
use crate::state::modal::terminal_settings::BottomLeftPanel;
use crate::state::modal::{
    Modal, ModalAnimation, ModalForm, ModalKeyAction, handle_modal_key_with,
};
use crate::state::shell_choice::{
    NewTerminalPlan, PickerShellEntry, available_picker_shells, new_terminal_plan,
    new_terminal_plan_with_profiles,
};
use crate::widget_id::{NewTerminalShell, ToastKind, WidgetId};

use super::{App, ClickRoute, dispatch_button_to_gui, mode_for_click_count};

/// Bridges the wnd_proc-facing `CompositionState` (IMM32 wchar/attr
/// layout, `noriba-gui`-local) into the widget-facing `CompositionSnapshot`
/// (`noriba-gallery`'s `TextField::on_composition_update` input) so a
/// single IMM32 read feeds either destination.
impl From<&CompositionState> for CompositionSnapshot {
    fn from(cs: &CompositionState) -> Self {
        Self {
            text: cs.text.clone(),
            attrs: cs.attrs.clone(),
            cursor_wchar: cs.cursor_wchar,
        }
    }
}

impl App {
    /// Entry point for both `WM_KEYDOWN` (`vk` set, `ch: None`) and
    /// `WM_CHAR` (`vk: 0`, `ch` the decoded scalar) when a modal is on
    /// top of `AppState::modal_stack` — the modal gates all foreground
    /// input, so the Runner calls this *before* falling back to
    /// `vk_to_key_event` / `char_to_key_event` / `handle_key`. Returns
    /// `false` (and does nothing) when no modal is open, so the Runner
    /// knows to run its normal terminal-routing path instead.
    pub fn dispatch_key_maybe_modal(&mut self, vk: u32, mods: KeyMods, ch: Option<char>) -> bool {
        self.dispatch_key_maybe_modal_outcome(vk, mods, ch)
            .is_some()
    }

    /// Same as `dispatch_key_maybe_modal`, but reports which
    /// `ModalKeyAction` the top modal resolved the key to (`None` = no
    /// modal open, nothing done). `InputRouter::route_key` needs the
    /// `Ignore` case: a letter keydown (`ch: None`) is ignored by the
    /// modal and its character must still go through the caller's
    /// character path (macOS `interpretKeyEvents:`, spec §2.7). Resolves
    /// text-field A/C/V/X chords with `ShortcutScheme::current()`; see
    /// `dispatch_key_maybe_modal_outcome_with` for the scheme-aware caller
    /// (`InputRouter` threads its own per-instance scheme through it so
    /// the Mac scheme is testable on any host, mac.4 ruling 1).
    pub fn dispatch_key_maybe_modal_outcome(
        &mut self,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
    ) -> Option<ModalKeyAction> {
        self.dispatch_key_maybe_modal_outcome_with(vk, mods, ch, ShortcutScheme::current())
    }

    /// `dispatch_key_maybe_modal_outcome` with an explicit `ShortcutScheme`
    /// for the modal's text-field editing chords (Windows Ctrl, Mac Cmd).
    pub fn dispatch_key_maybe_modal_outcome_with(
        &mut self,
        vk: u32,
        mods: KeyMods,
        ch: Option<char>,
        scheme: ShortcutScheme,
    ) -> Option<ModalKeyAction> {
        let top_modal = self.state.modal_stack.last_mut()?;
        let action = handle_modal_key_with(top_modal, vk, mods, ch, scheme);
        self.route_key_to_modal(action.clone());
        Some(action)
    }

    /// Apply a `ModalKeyAction` decided by `handle_modal_key` to the
    /// current top modal. `Cancel` / `Confirm` are stubs for now — Task
    /// 10's animation driver wires the real close semantics (including
    /// invoking `Modal`'s `on_complete`); here they just pop the stack.
    fn route_key_to_modal(&mut self, action: ModalKeyAction) {
        match action {
            ModalKeyAction::Cancel => {
                self.close_top_modal_cancel();
                return;
            }
            ModalKeyAction::Confirm => {
                self.confirm_top_modal();
                return;
            }
            ModalKeyAction::ShellPickerConfirm(shell) => {
                self.confirm_shell_picker(shell);
                return;
            }
            ModalKeyAction::ProfilePickerConfirm(profile) => {
                self.confirm_profile_picker(profile);
                return;
            }
            ModalKeyAction::RedetectProfiles => {
                self.trigger_profile_detection(true);
                return;
            }
            ModalKeyAction::TerminalSettingsConfirm(settings, wsl) => {
                self.confirm_terminal_settings(settings, wsl);
                return;
            }
            _ => {}
        }
        let font_metrics = BodyMdCaretMetrics(&self.fonts);
        let win = self.window();
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        match action {
            ModalKeyAction::FocusPrev => modal.focus_prev(),
            ModalKeyAction::FocusNext => modal.focus_next(),
            ModalKeyAction::TextInsertChar(c) => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.insert_char(c);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextDeleteBack => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.delete_backward();
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextDeleteFwd => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.delete_forward();
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextCursor(dir, mods) => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.move_cursor(dir, mods);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextSelectAll => {
                if let Some(tf) = modal.text_field_mut() {
                    tf.select_all();
                    // select_all leaves cursor at end; keep it in view.
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::TextCut => {
                if let Some(text) = modal.text_field_mut().and_then(|tf| tf.cut()) {
                    let _ = win.write_clipboard_text(&text);
                    if let Some(tf) = modal.text_field_mut() {
                        tf.ensure_caret_visible(&font_metrics);
                    }
                }
            }
            ModalKeyAction::TextCopy => {
                if let Some(text) = modal.text_field_mut().and_then(|tf| tf.copy()) {
                    let _ = win.write_clipboard_text(&text);
                }
            }
            ModalKeyAction::TextPaste => {
                if let Some(text) = win.read_clipboard_text()
                    && let Some(tf) = modal.text_field_mut()
                {
                    tf.paste(&text);
                    tf.ensure_caret_visible(&font_metrics);
                }
            }
            ModalKeyAction::Ignore => {}
            ModalKeyAction::Cancel
            | ModalKeyAction::Confirm
            | ModalKeyAction::ShellPickerConfirm(_)
            | ModalKeyAction::ProfilePickerConfirm(_)
            | ModalKeyAction::RedetectProfiles
            | ModalKeyAction::TerminalSettingsConfirm(_, _) => unreachable!("handled above"),
        }
        // Every arm above except `Ignore` (and the two handled earlier)
        // either moves the caret or edits the text, so the IME candidate
        // window must follow to the new position (B5).
        if !matches!(action, ModalKeyAction::Ignore) {
            self.refresh_ime_windows();
        }
    }

    /// Handle a `WM_CLOSE` request (Task 21). If a modal is already open,
    /// this `WM_CLOSE` (e.g. a repeated Alt+F4) is ignored until the user
    /// resolves it — checked first so it can't race past whatever the
    /// open modal is asking about, regardless of live terminal count.
    /// Otherwise: with no live terminals there is nothing to confirm, so
    /// flush the workspace synchronously and quit immediately; with any
    /// live terminal, push the `ExitApp` confirmation modal instead.
    pub fn on_close_request(&mut self) {
        // A modal is already open — ignore this WM_CLOSE (e.g. a
        // repeated Alt+F4) regardless of live terminal count, so it
        // can't bypass whatever the open modal is asking the user to
        // resolve.
        if !self.state.modal_stack.is_empty() {
            return;
        }
        let count = self.state.live_terminal_count();
        if count == 0 {
            if let Some(save) = &self.save {
                save.flush_sync();
            }
            if let Some(save) = self.settings_save.as_ref() {
                save.flush_sync();
            }
            self.window().post_quit();
            return;
        }
        self.push_modal(Modal::exit_app(count));
    }

    /// Push `modal` onto `AppState::modal_stack`: save the currently
    /// focused widget so it can be restored on close, focus the modal's
    /// own initial control, and make sure the anim-tick thread is awake
    /// to drive its `Opening` fade (spec §9.2). Later tasks (16-21) call
    /// this from the button handlers that open each modal form.
    /// Task 11 (v0.3.6): open the ShellPicker modal, preselecting
    /// `last_spawned_shell` so a new-terminal request after a WSL spawn
    /// opens with WSL already focused. Since v0.5.0-mac.4 only
    /// `request_new_terminal_from` calls this (when the platform offers
    /// more than one shell).
    pub fn push_shell_picker_modal(&mut self) {
        let last = self.state.last_spawned_shell;
        let profiles = self.picker_profiles();
        let detecting = self.state.detecting_profiles;
        self.push_modal(Modal::shell_picker_with_profiles(last, profiles, detecting));
    }

    /// The configured profiles this OS can launch, in `settings.toml`
    /// order. A `settings.toml` shared with the other OS also lists its
    /// shells (PowerShell / WSL on a Mac, the login shell on Windows);
    /// those are not offered rather than silently opening the platform
    /// default shell under the profile's name.
    pub(crate) fn picker_profiles(&self) -> Vec<noriba_config::Profile> {
        self.settings
            .profiles
            .iter()
            .filter(|p| crate::state::persist::persisted_shell_is_available(&p.shell))
            .cloned()
            .collect()
    }

    /// v0.5.0-mac.4 (spec §4-3): the single entry for every "new
    /// terminal" request — Cmd+T / Ctrl+Shift+T (`dispatch_shortcut`), the
    /// ProjectHeaderBar "+" button (`WidgetAction::OpenShellPicker`) and
    /// the Shell ▸ New Terminal menu item (`dispatch_menu`). v0.5.22: with
    /// profiles the plan is `new_terminal_plan_with_profiles` on every OS;
    /// without, Windows offers three shells and opens the picker while
    /// macOS spawns its login shell straight away. Returns the plan acted
    /// on, or `None` when a direct spawn was refused because a modal is open.
    pub fn request_new_terminal(&mut self) -> Option<NewTerminalPlan> {
        let plan = new_terminal_plan_with_profiles(
            available_picker_shells(),
            &self.picker_profiles(),
            self.state.detecting_profiles,
        );
        self.act_on_new_terminal_plan(plan)
    }

    /// `request_new_terminal` with the candidate list injected, so tests
    /// can drive both plans on either OS. Returns the plan acted on, or
    /// `None` when a direct spawn was refused because a modal is open.
    /// The picker path keeps its pre-mac.4 behavior unchanged (its callers
    /// are already gated by the router's modal check and the modal scrim).
    #[doc(hidden)]
    pub fn request_new_terminal_from(
        &mut self,
        shells: &[PickerShellEntry],
    ) -> Option<NewTerminalPlan> {
        self.act_on_new_terminal_plan(new_terminal_plan(shells))
    }

    fn act_on_new_terminal_plan(&mut self, plan: NewTerminalPlan) -> Option<NewTerminalPlan> {
        match &plan {
            NewTerminalPlan::OpenPicker => self.push_shell_picker_modal(),
            NewTerminalPlan::SpawnNow(shell) => {
                // A spawn must never slip in underneath an open modal
                // (e.g. a menu click racing a modal open).
                if !self.state.modal_stack.is_empty() {
                    return None;
                }
                if let Err(err) = self.spawn_terminal(*shell) {
                    tracing::warn!(error = %err, ?shell, "new terminal spawn failed");
                }
            }
            NewTerminalPlan::SpawnProfile(profile) => {
                if !self.state.modal_stack.is_empty() {
                    return None;
                }
                let pid = self
                    .state
                    .active_project
                    .or_else(|| self.state.projects.first().map(|p| p.id))?;
                if let Err(err) = self.spawn_terminal_with_profile(pid, profile) {
                    tracing::warn!(error = %err, profile = %profile.name, "profile spawn failed");
                }
            }
        }
        Some(plan)
    }

    /// Task 5 (v0.4.0): open the Terminal Settings modal, initializing
    /// system fonts from DirectWrite (cached across opens) and pushing
    /// the modal onto `modal_stack`. No-ops if a modal is already open.
    pub fn open_terminal_settings_modal(&mut self) {
        if !self.state.modal_stack.is_empty() {
            return;
        }
        if self.cached_system_fonts.is_none() {
            let fonts = match self.backend.font_loader().system_families() {
                Ok(fonts) => fonts,
                Err(err) => {
                    tracing::warn!(
                        ?err,
                        "failed to enumerate system fonts; falling back to defaults"
                    );
                    vec!["Cascadia Mono".into(), "Consolas".into()]
                }
            };
            self.cached_system_fonts = Some(Arc::new(fonts));
        }
        let modal = Modal::terminal_settings_for(
            &self.settings.terminal,
            self.settings.drag_drop.wsl_translate_paths,
            self.settings.keyboard.option_as_meta,
            BottomLeftPanel::current(),
            Arc::clone(self.cached_system_fonts.as_ref().unwrap()),
        )
        .with_clipboard(self.settings.clipboard)
        .with_os_notify(
            &self.settings.notification,
            crate::os_notify::hint_for(self.window().os_notify_availability()),
        )
        .with_appearance(self.settings.appearance.app_theme());
        self.push_modal(modal);
    }

    /// Task 11 (v0.3.6): commit the shell choice — close the modal and
    /// spawn the terminal. `spawn_terminal` (Task 10) records
    /// `last_spawned_shell` and marks the workspace dirty. Not
    /// unit-tested at App level (same convention as `commit_cycle_mru`);
    /// Task 19's integration test verifies the end-to-end flow.
    pub fn confirm_shell_picker(&mut self, shell: NewTerminalShell) {
        // Defer the spawn into the modal's on_complete closure so:
        //   1. Auto-repeat re-entry (held 1/2/3 or Enter) just overwrites
        //      the pending closure — no duplicate spawn, no stalled
        //      animation (see `close_top_modal_confirm_with`).
        //   2. `spawn_terminal` runs AFTER the modal is popped, so the
        //      next Ctrl+Shift+T (or any code inspecting `modal_stack`
        //      after the spawn) sees an empty stack.
        // Matches NewProject/RenameProject's ModalPrimary →
        // `commit_primary_action` convention exactly.
        self.close_top_modal_confirm_with(move |app| {
            let _ = app.spawn_terminal(shell);
        });
    }

    /// A picker row was clicked: resolve `row` against what the open
    /// ShellPicker shows. With profiles, row N is `profiles[N]`; without
    /// (the legacy fallback view), row N is the platform shell list's Nth
    /// entry. Out-of-range rows and a non-picker top modal are ignored.
    pub fn confirm_shell_picker_row(&mut self, row: usize) {
        let Some(ModalForm::ShellPicker { profiles, .. }) =
            self.state.modal_stack.last().map(|m| &m.form)
        else {
            return;
        };
        if profiles.is_empty() {
            if let Some(entry) = crate::state::shell_choice::available_picker_shells().get(row) {
                self.confirm_shell_picker(entry.shell);
            }
        } else if let Some(profile) = profiles.get(row).cloned() {
            self.confirm_profile_picker(profile);
        }
    }

    /// Confirms selection of a profile from the profile picker modal dialog.
    /// Closes the modal and spawns a terminal session using the selected profile.
    pub fn confirm_profile_picker(&mut self, profile: noriba_config::Profile) {
        self.close_top_modal_confirm_with(move |app| {
            if let Some(active_project) = app.state.active_project {
                let _ = app.spawn_terminal_with_profile(active_project, &profile);
            } else if let Some(pid) = app.state.projects.first().map(|p| p.id) {
                let _ = app.spawn_terminal_with_profile(pid, &profile);
            }
        });
    }

    /// Commit Terminal Settings: update settings, live appearance, cursor,
    /// persistence to settings.toml, and close the modal dialog with animation.
    pub fn confirm_terminal_settings(&mut self, new_settings: TerminalSettings, wsl_paths: bool) {
        // mac.4 §1-5: the Option-as-Meta selector lives in the modal
        // itself (it has no slot in `ModalKeyAction::TerminalSettingsConfirm`),
        // so read it before the modal closes. `None` on the Windows panel.
        if let Some(value) = self.state.modal_stack.last().and_then(|m| match &m.form {
            ModalForm::TerminalSettings(state) => state.option_as_meta_to_commit(),
            _ => None,
        }) {
            self.settings.keyboard.option_as_meta = value;
        }
        // v0.4.15 (spec §3.2): the Clipboard toggles live in the modal too
        // (no slot in `ModalKeyAction::TerminalSettingsConfirm`), so read
        // them before the modal closes.
        if let Some(clipboard) = self.state.modal_stack.last().and_then(|m| match &m.form {
            ModalForm::TerminalSettings(state) => Some(state.clipboard_to_commit()),
            _ => None,
        }) {
            self.set_clipboard_settings(clipboard);
        }
        // v0.5.3: so does the app theme (Appearance tab).
        let app_theme = self.state.modal_stack.last().and_then(|m| match &m.form {
            ModalForm::TerminalSettings(state) => Some(state.app_theme_to_commit()),
            _ => None,
        });
        // v0.5.2: the OS notification buttons live in the modal too.
        if let Some((os, hide)) = self.state.modal_stack.last().and_then(|m| match &m.form {
            ModalForm::TerminalSettings(state) => Some(state.os_notify_to_commit()),
            _ => None,
        }) {
            let was_on = self.settings.notification.os_notifications;
            self.settings.notification.os_notifications = os;
            self.settings.notification.os_notifications_hide_body = hide;
            if was_on && !os {
                self.os_notify_disable();
            }
        }
        #[cfg(target_os = "windows")]
        let font_changed = self.settings.terminal.font != new_settings.font;
        self.settings.terminal = new_settings.clone();
        self.settings.drag_drop.wsl_translate_paths = wsl_paths;
        self.cursor_style = new_settings.cursor.style.into();
        self.cursor_blinking = new_settings.cursor.blinking;
        self.refresh_blink_tick_awake(); // NEW (v0.4.7) — blink setting toggled
        self.terminal_defaults.cursor_style = self.cursor_style;
        self.terminal_defaults.cursor_blinking = self.cursor_blinking;
        // Propagate the new cursor state into every already-open session;
        // TerminalDefaults only feeds new terminals, so without this each
        // existing tab keeps its cursor shape/blink baked in at spawn time
        // (bug reported during v0.4.0 manual QA).
        for session in self.sessions.values_mut() {
            session.set_cursor_style(self.cursor_style);
            session.set_cursor_blinking(self.cursor_blinking);
        }

        let theme = noriba_config::color_scheme::find_color_scheme(&new_settings.color_scheme)
            .map(|s| s.to_theme_config())
            .unwrap_or_default();
        let font_cfg = FontConfig {
            family: new_settings.font.family,
            size: new_settings.font.size,
        };
        if let Err(err) =
            self.painter
                .update_appearance(&*self.backend.font_loader(), &font_cfg, &theme)
        {
            tracing::error!(?err, "failed to update terminal appearance");
        }
        self.bump_render_epoch();
        // Glyph bitmaps of the old font would only age out of the cache;
        // drop them at once (colour / DPI changes are part of the key).
        #[cfg(target_os = "windows")]
        if font_changed {
            self.backend.clear_glyph_cache();
        }
        self.commit_app_theme(app_theme);

        self.mark_settings_dirty();
        self.close_top_modal_cancel();
        self.invalidate();
    }

    pub fn push_modal(&mut self, modal: Modal) {
        self.action_history.push(ActionKind::ModalOpen {
            modal_kind: modal.form.kind_name().to_string(),
        });
        self.state
            .focus_before_modal
            .push(self.state.focused_widget.clone());
        let initial_focus = modal.initial_focus();
        self.state.modal_stack.push(modal);
        self.push_modal_surface();
        self.refresh_blink_tick_awake(); // NEW (v0.4.7)
        self.set_focused_widget(initial_focus);
        // Rename modals arrive with `cursor_pos` at the end of a
        // pre-filled name; scroll so the caret is visible from the
        // start (otherwise a 100-char name would open with the caret
        // painted outside the field).
        let font_metrics = BodyMdCaretMetrics(&self.fonts);
        if let Some(top) = self.state.modal_stack.last_mut()
            && let Some(tf) = top.text_field_mut()
        {
            tf.ensure_caret_visible(&font_metrics);
        }
        self.invalidate();
        self.refresh_anim_tick_awake();
    }

    /// Pop the top modal off `AppState::modal_stack`, refreshing the
    /// blink-tick park state (v0.4.7) since a modal closing can flip
    /// `should_blink_tick` back to true. Returns the popped modal, or
    /// `None` if the stack was already empty.
    pub fn pop_modal(&mut self) -> Option<Modal> {
        let popped = self.state.modal_stack.pop();
        self.pop_modal_surface();
        if popped.is_some() {
            self.action_history.push(ActionKind::ModalClose);
            self.refresh_blink_tick_awake(); // NEW (v0.4.7)
        }
        popped
    }

    /// Dismiss the top modal as a cancellation (Escape, scrim click, the
    /// secondary/Cancel button) — starts the `Closing` fade with a no-op
    /// `on_complete`; `drive_modal_animation` finishes the pop once it's
    /// done.
    pub fn close_top_modal_cancel(&mut self) {
        self.close_top_modal_confirm_with(|_app| {});
    }

    /// Start the top modal's closing animation with `on_complete` to run
    /// once it finishes (`drive_modal_animation` pops the stack, restores
    /// focus, then invokes it). Used both for plain cancellation
    /// (`close_top_modal_cancel`'s no-op closure) and for confirmed
    /// actions that need to mutate `App` only after the modal is
    /// visually gone (Tasks 16-21).
    pub fn close_top_modal_confirm_with<F>(&mut self, on_complete: F)
    where
        F: FnOnce(&mut App) + Send + 'static,
    {
        let Some(modal) = self.state.modal_stack.last_mut() else {
            return;
        };
        modal.animation = ModalAnimation::Closing {
            started_at: Instant::now(),
            on_complete: Box::new(on_complete),
        };
        self.refresh_anim_tick_awake();
        self.invalidate();
    }

    /// Confirm the top modal (Enter, or the primary/destructive button).
    /// Semantics differ by form: a name-entry form (`NewProject` /
    /// `RenameProject`) always fires its primary action on Enter, but
    /// only when validation passes; a confirm form (`DeleteProject` /
    /// `CloseTerminal` / `ExitApp`) fires whichever button
    /// `focused_ordinal` currently sits on — the destructive action at
    /// ordinal 1, otherwise a plain cancel.
    pub fn confirm_top_modal(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                if modal.primary_enabled(&self.state.projects) {
                    self.commit_primary_action();
                }
            }
            ModalForm::DeleteProject { .. }
            | ModalForm::CloseTerminal { .. }
            | ModalForm::ExitApp { .. }
            | ModalForm::OpenExternal { .. } => {
                if modal.focused_ordinal == 1 {
                    self.commit_destructive_action();
                } else {
                    self.close_top_modal_cancel();
                }
            }
            ModalForm::About { .. } => self.close_top_modal_cancel(),
            // ShellPicker's confirm paths (Enter → ModalKeyAction::ShellPickerConfirm
            // handled in route_key_to_modal, click → WidgetAction::ShellPickerButton
            // handled in App::dispatch) bypass this generic confirm_top_modal entirely
            // (Tasks 9 & 11). This arm exists only for exhaustive-match satisfaction;
            // reaching it means a routing bug in one of those paths, so panic loudly
            // rather than silently no-op.
            ModalForm::ShellPicker { .. } => {
                unreachable!(
                    "ShellPicker confirms via ShellPickerConfirm (Tasks 9/11), not confirm_top_modal"
                );
            }
            ModalForm::TerminalSettings(state) => {
                let (settings, wsl) = state.to_settings();
                self.confirm_terminal_settings(settings, wsl);
            }
        }
    }

    /// Commit the top modal's name-entry primary action: `NewProject`
    /// creates and activates the project once the closing animation
    /// finishes; `RenameProject` renames it, or cancels if the trimmed
    /// name is unchanged. Re-validates (empty name / conflict) rather
    /// than trusting `confirm_top_modal`'s
    /// `primary_enabled` gate alone — defensive because this also runs
    /// as the mouse-click path for `WidgetAction::ModalPrimary`, not just
    /// the Enter key.
    fn commit_primary_action(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            } => {
                let name = text_field.text.trim().to_string();
                if name.is_empty() || self.state.project_name_conflict(&name, None) {
                    return;
                }
                let passcode = (!passcode_field.text.trim().is_empty())
                    .then(|| passcode_field.text.trim().to_string());
                self.close_top_modal_confirm_with(move |app| {
                    let pid = app.state.add_project(name);
                    if let Some(p) = app.state.projects.iter_mut().find(|p| p.id == pid) {
                        p.passcode = passcode;
                    }
                    app.state.set_active_project(pid);
                    app.action_history.push(ActionKind::ProjectSwitch {
                        pid: format!("{pid:?}"),
                    });
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::RenameProject {
                pid,
                text_field,
                passcode_field,
            } => {
                let pid = *pid;
                let name = text_field.text.trim().to_string();
                if name.is_empty() || self.state.project_name_conflict(&name, Some(pid)) {
                    return;
                }
                let passcode = (!passcode_field.text.trim().is_empty())
                    .then(|| passcode_field.text.trim().to_string());
                let unchanged = self
                    .state
                    .projects
                    .iter()
                    .find(|p| p.id == pid)
                    .is_some_and(|p| p.name == name && p.passcode == passcode);
                if unchanged {
                    self.close_top_modal_cancel();
                    return;
                }
                self.close_top_modal_confirm_with(move |app| {
                    let _ = app.state.rename_project(pid, name);
                    if let Some(p) = app.state.projects.iter_mut().find(|p| p.id == pid) {
                        p.passcode = passcode;
                    }
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::TerminalSettings(state) => {
                let (settings, wsl) = state.to_settings();
                self.confirm_terminal_settings(settings, wsl);
            }
            ModalForm::About { .. } => self.close_top_modal_cancel(),
            _ => {}
        }
    }

    /// Commit the top modal's destructive confirm action. `DeleteProject`
    /// cascades through `AppState::delete_project_cascade` and drops each
    /// child terminal's `Session` (killing its PTY) once the closing
    /// animation finishes; `CloseTerminal` reuses `App::close_terminal`
    /// (the same single point of truth as the PreviewCard ✕ button);
    /// `ExitApp` flushes the workspace synchronously, drops every
    /// session (killing its PTY), and posts `WM_QUIT`.
    fn commit_destructive_action(&mut self) {
        let Some(modal) = self.state.modal_stack.last() else {
            return;
        };
        match &modal.form {
            ModalForm::DeleteProject { pid, .. } => {
                let pid = *pid;
                self.close_top_modal_confirm_with(move |app| {
                    let prev_active = app.state.active_terminal;
                    let watched = app.viewer_watched_generations();
                    let terminal_ids = app.state.delete_project_cascade(pid);
                    app.viewer_unwatch_gone(&watched);
                    for tid in terminal_ids {
                        app.sessions.remove(&tid);
                        app.wsl_distros.remove(&tid);
                    }
                    app.start_gradient_transition(prev_active, app.state.active_terminal);
                    app.mark_dirty();
                    app.invalidate();
                });
            }
            ModalForm::CloseTerminal { tid, .. } => {
                let tid = *tid;
                self.close_top_modal_confirm_with(move |app| {
                    app.close_terminal(tid);
                });
            }
            ModalForm::OpenExternal { kind, target } => {
                let (kind, target) = (*kind, target.clone());
                self.close_top_modal_confirm_with(move |app| {
                    if kind == noriba_viewer::link::ExternalKind::Url {
                        app.window().open_url(&target);
                    } else {
                        let is_dir = kind == noriba_viewer::link::ExternalKind::Folder;
                        app.window()
                            .open_path(std::path::Path::new(&target), is_dir);
                    }
                });
            }
            ModalForm::ExitApp { .. } => {
                self.close_top_modal_confirm_with(|app| {
                    if let Some(save) = &app.save {
                        save.flush_sync();
                    }
                    if let Some(save) = app.settings_save.as_ref() {
                        save.flush_sync();
                    }
                    let tids: Vec<_> = app.sessions.keys().copied().collect();
                    for tid in tids {
                        app.sessions.remove(&tid);
                    }
                    app.window().post_quit();
                });
            }
            _ => {}
        }
    }

    /// Advance the top modal's open/close animation. Called at the top
    /// of every `App::render`, before the widget tree (and therefore the
    /// alpha/scale it reads from `Modal::animation`) is built:
    /// `Opening` flips to `Idle` once its 140ms have elapsed;
    /// `Closing` — once its 100ms have elapsed — pops the modal,
    /// restores the focus `push_modal` saved, and finally runs the
    /// closing `on_complete` (Tasks 16-21 mutate `App` there, e.g.
    /// deleting the project the confirm modal was about).
    ///
    /// Only requests a repaint (`invalidate`) when it was called with an
    /// animation still in flight — an `Idle` modal just sitting on
    /// screen must not keep re-invalidating every frame, which would
    /// spin the message loop even while nothing changes. Repaint cadence
    /// during an actual `Opening`/`Closing` run comes from the anim-tick
    /// thread (`refresh_anim_tick_awake` keeps it awake for exactly that
    /// window).
    pub fn drive_modal_animation(&mut self) {
        // A native modal window (v0.4.19) disappears at once, so its
        // closing fade would only delay `on_complete`.
        let instant_close = self.modal_is_native();
        let Some(top) = self.state.modal_stack.last_mut() else {
            return;
        };
        let was_animating = !matches!(top.animation, ModalAnimation::Idle);
        match &mut top.animation {
            ModalAnimation::Opening { .. } => {
                if top.animation.is_done() {
                    top.animation = ModalAnimation::Idle;
                }
            }
            ModalAnimation::Idle => {}
            ModalAnimation::Closing { .. } => {
                if instant_close || top.animation.is_done() {
                    let closed = self.pop_modal().expect("checked non-empty above");
                    let restored_focus = self
                        .state
                        .focus_before_modal
                        .pop()
                        .unwrap_or(WidgetId::MainTerminal);
                    self.set_focused_widget(restored_focus);
                    if let ModalAnimation::Closing { on_complete, .. } = closed.animation {
                        on_complete(self);
                    }
                }
            }
        }
        if was_animating {
            self.invalidate();
        }
    }

    /// Whether the top-of-stack modal has an `Opening`/`Closing`
    /// animation in flight. `false` when idle or when there is no modal
    /// at all. `Runner::on_anim_tick` (`platform/windows/runner.rs`) reads this alongside
    /// `AnimationState::is_active` to decide whether the anim-tick
    /// thread should keep posting `WM_NORIBA_ANIM_TICK`.
    pub fn is_modal_animating(&self) -> bool {
        self.state
            .modal_stack
            .last()
            .map(|m| !matches!(m.animation, ModalAnimation::Idle))
            .unwrap_or(false)
    }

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
                let name = project.name.clone();
                let passcode = project.passcode.as_deref();
                self.push_modal(Modal::rename_project(pid, &name, passcode));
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
            WidgetAction::ModalFocusTextField => {
                if self.state.modal_stack.last_mut().is_some() {
                    self.set_focused_widget(WidgetId::ModalTextField);
                    if let Some(modal) = self.state.modal_stack.last_mut() {
                        modal.focused_ordinal = 0;
                    }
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
                    self.invalidate();
                }
                None
            }
            WidgetAction::ShellPickerButton(idx) => {
                self.confirm_shell_picker_row(idx as usize);
                None
            }
            WidgetAction::OpenTerminalSettings => {
                self.open_terminal_settings_modal();
                None
            }
            WidgetAction::ToggleSidebar => {
                self.toggle_sidebar();
                None
            }
            WidgetAction::TerminalSettingsClick(widget) => {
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
            WidgetAction::ToastReconnect(tid) => {
                self.state.dismiss_toast(tid);
                if let Err(err) = self.reconnect_terminal(tid) {
                    tracing::warn!(?err, ?tid, "failed to reconnect terminal");
                }
                None
            }
            WidgetAction::ToastDelete(tid) => {
                self.state.dismiss_toast(tid);
                self.close_terminal(tid);
                None
            }
            WidgetAction::ToastDismiss { tid, kind } => {
                match kind {
                    ToastKind::Crash => self.state.dismiss_toast(tid),
                    ToastKind::Completion => {
                        self.state.completion_toasts.retain(|t| t.tid != tid);
                    }
                }
                self.mark_dirty();
                None
            }
            WidgetAction::ToastCardClick { tid, kind } => {
                // 2026-09-23 UX revision: clicking the toast body both
                // activates the referenced terminal AND dismisses just
                // that toast — the user has already attended to the
                // notification by clicking through. Other activation
                // paths (sidebar row, preview card, `Alt+N`) still leave
                // toasts in place so the crash card's Reconnect/Delete
                // affordances remain reachable.
                self.set_active_terminal(tid);
                match kind {
                    ToastKind::Crash => self.state.dismiss_toast(tid),
                    ToastKind::Completion => {
                        self.state.completion_toasts.retain(|t| t.tid != tid);
                    }
                }
                self.mark_dirty();
                None
            }
            WidgetAction::StartupCrashToastOpenFolder { report_filename } => {
                // `widget_id_to_action` is a pure function with no
                // `AppState` access, so it hands back only the
                // `report_filename` identity — resolve the matching
                // toast's `reports_dir` here before opening it.
                if let Some(reports_dir) = self.state.toasts.iter().find_map(|t| match t {
                    ToastItem::StartupCrash {
                        report_filename: rf,
                        reports_dir,
                        ..
                    } if rf == &report_filename => Some(reports_dir.clone()),
                    _ => None,
                }) {
                    self.window().open_reports_folder(&reports_dir);
                }
                self.state.toasts.retain(|t| {
                    !matches!(t, ToastItem::StartupCrash { report_filename: rf, .. } if rf == &report_filename)
                });
                self.mark_dirty();
                None
            }
            WidgetAction::NoticeToastDismiss { id } => {
                self.state.dismiss_notice(id);
                self.mark_dirty();
                None
            }
            WidgetAction::StartupCrashToastDismiss { report_filename } => {
                self.state.toasts.retain(|t| {
                    !matches!(t, ToastItem::StartupCrash { report_filename: rf, .. } if rf == &report_filename)
                });
                self.mark_dirty();
                None
            }
        }
    }
}

#[cfg(test)]
mod v0_4_6_toast_dismiss_tests {
    use super::*;
    use crate::state::app_state::ToastItem;
    use crate::state::ids::TerminalId;
    use crate::state::session_status::{CommandRecord, CompletionToast};
    use std::time::{Duration, Instant, SystemTime};

    fn push_crash_toast(app: &mut App, tid: TerminalId) {
        app.state_mut().toasts.push(ToastItem::SessionCrash {
            terminal_id: tid,
            terminal_name: "test".to_string(),
            exit_code: Some(139),
            signal: None,
        });
    }

    fn push_completion_toast(app: &mut App, tid: TerminalId) {
        app.state_mut().completion_toasts.push(CompletionToast {
            tid,
            record: CommandRecord {
                command: Some("cargo build".to_string()),
                start: Instant::now(),
                duration: Duration::from_secs(12),
                exit_code: Some(0),
                finished_at: SystemTime::now(),
            },
        });
    }

    #[test]
    fn toast_dismiss_crash_only_removes_from_crash_stack() {
        let mut app = App::new_test_app().expect("new_test_app");
        let tid = TerminalId::new();
        push_crash_toast(&mut app, tid);
        push_completion_toast(&mut app, tid);

        app.dispatch(WidgetAction::ToastDismiss {
            tid,
            kind: ToastKind::Crash,
        });

        assert_eq!(app.state().toasts.len(), 0);
        assert_eq!(app.state().completion_toasts.len(), 1);
    }

    #[test]
    fn toast_dismiss_completion_only_removes_from_completion_stack() {
        let mut app = App::new_test_app().expect("new_test_app");
        let tid = TerminalId::new();
        push_crash_toast(&mut app, tid);
        push_completion_toast(&mut app, tid);

        app.dispatch(WidgetAction::ToastDismiss {
            tid,
            kind: ToastKind::Completion,
        });

        assert_eq!(app.state().toasts.len(), 1);
        assert_eq!(app.state().completion_toasts.len(), 0);
    }

    // --- 2026-09-23 revision: ToastCardClick activates + dismisses ---

    fn make_app_with_terminal(tid: TerminalId) -> App {
        // A test App with a single seeded terminal we can activate. The
        // AppState-level test does not need a real Session — it only
        // exercises the state mutation path in dispatch.
        let mut app = App::new_test_app().expect("new_test_app");
        if let Some(project) = app.state_mut().projects.first_mut() {
            let mut spec = crate::state::project::TerminalSpec::plant(
                crate::state::shell_choice::ShellChoice::PowerShell5,
                None,
            );
            spec.id = tid;
            project.terminals.push(spec);
        }
        app
    }

    #[test]
    fn toast_card_click_completion_activates_terminal_and_dismisses_completion_toast() {
        let tid = TerminalId::new();
        let mut app = make_app_with_terminal(tid);
        push_crash_toast(&mut app, tid);
        push_completion_toast(&mut app, tid);

        app.dispatch(WidgetAction::ToastCardClick {
            tid,
            kind: ToastKind::Completion,
        });

        // Terminal was activated.
        assert_eq!(app.state().active_terminal, Some(tid));
        // Only the completion toast was removed; crash stack untouched
        // so [Reconnect]/[Delete] affordances stay reachable.
        assert_eq!(app.state().toasts.len(), 1);
        assert_eq!(app.state().completion_toasts.len(), 0);
    }

    #[test]
    fn toast_card_click_crash_activates_terminal_and_dismisses_crash_toast() {
        let tid = TerminalId::new();
        let mut app = make_app_with_terminal(tid);
        push_crash_toast(&mut app, tid);
        push_completion_toast(&mut app, tid);

        app.dispatch(WidgetAction::ToastCardClick {
            tid,
            kind: ToastKind::Crash,
        });

        assert_eq!(app.state().active_terminal, Some(tid));
        assert_eq!(app.state().toasts.len(), 0);
        // Completion toast independent — not removed by a crash-kind click.
        assert_eq!(app.state().completion_toasts.len(), 1);
    }
}

#[cfg(test)]
mod v0_4_8_startup_crash_toast_dispatch_tests {
    use super::*;
    use crate::state::app_state::ToastItem;

    fn push_startup_crash_toast(app: &mut App, report_filename: &str, reports_dir: &str) {
        app.state_mut().toasts.push(ToastItem::StartupCrash {
            report_filename: report_filename.to_string(),
            summary: "panic in worker thread".to_string(),
            reports_dir: std::path::PathBuf::from(reports_dir),
        });
    }

    #[test]
    fn startup_crash_dismiss_removes_only_matching_toast() {
        let mut app = App::new_test_app().expect("new_test_app");
        push_startup_crash_toast(&mut app, "crash-a.json", r"C:\reports");
        push_startup_crash_toast(&mut app, "crash-b.json", r"C:\reports");

        app.dispatch(WidgetAction::StartupCrashToastDismiss {
            report_filename: "crash-a.json".to_string(),
        });

        assert_eq!(app.state().toasts.len(), 1);
        assert!(matches!(
            &app.state().toasts[0],
            ToastItem::StartupCrash { report_filename, .. } if report_filename == "crash-b.json"
        ));
    }

    #[test]
    fn startup_crash_open_folder_removes_matching_toast_and_leaves_others() {
        let mut app = App::new_test_app().expect("new_test_app");
        // Test windows record the request instead of opening Explorer (v0.4.17).
        push_startup_crash_toast(
            &mut app,
            "crash-a.json",
            r"C:\definitely-does-not-exist-noriba-test\reports",
        );
        push_startup_crash_toast(&mut app, "crash-b.json", r"C:\reports");

        app.dispatch(WidgetAction::StartupCrashToastOpenFolder {
            report_filename: "crash-a.json".to_string(),
        });

        assert_eq!(app.state().toasts.len(), 1);
        assert!(matches!(
            &app.state().toasts[0],
            ToastItem::StartupCrash { report_filename, .. } if report_filename == "crash-b.json"
        ));
    }

    #[test]
    fn startup_crash_open_folder_with_no_matching_toast_is_a_no_op() {
        let mut app = App::new_test_app().expect("new_test_app");
        push_startup_crash_toast(&mut app, "crash-a.json", r"C:\reports");

        app.dispatch(WidgetAction::StartupCrashToastOpenFolder {
            report_filename: "no-such-report.json".to_string(),
        });

        // No match found — nothing removed, nothing opened.
        assert_eq!(app.state().toasts.len(), 1);
    }
}
