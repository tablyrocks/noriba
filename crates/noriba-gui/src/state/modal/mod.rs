//! Modal state machine (spec §3.5): a stack of `Modal`s that gate all
//! foreground input; each carries its own form, animation, and
//! post-close on_complete.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::{CursorDir, KeyMods, ModalButtonKind, Rect, TextField};
use noriba_gallery::tokens::TextStyle;
use noriba_gallery::widgets::ModalFrame;

use crate::app::App;
use crate::shortcut::ShortcutScheme;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::{Project, ProjectPasscode};
use crate::widget_id::{NewTerminalShell, WidgetId};
use crate::widget_tree::node::{ButtonView, ModalFormView, TextFieldView};

mod about;
pub use about::{ABOUT_UNKNOWN, AboutInfo};
mod browser;
pub use browser::{BrowserSlot, DialogRequest, SAVE_GUARD};
mod confirm;
mod notice;
pub use notice::{NOTICE_LINE_CELLS, NOTICE_MAX_LINES};
mod open_external;
use noriba_gallery::target_wrap::OPEN_TARGET_FIRST_LINE;
mod project_crud;
mod settings_builders;
mod shell_picker;
pub mod terminal_settings;
mod view_build;

use project_crud::name_conflicts;
use shell_picker::handle_shell_picker_key;
use view_build::terminal_settings_view;

/// Closure run once a `ModalAnimation::Closing` finishes
/// (`App::drive_modal_animation`, Task 10). Task 6 originally routed this
/// through a `ModalHost` marker trait because `App` (then bin-only, in
/// `main.rs`'s `mod app;`) was unreachable from this library-target
/// module — Task 10 (R6 path B) hoisted `app` (and its bin-only
/// siblings `window`, `wheel`, `clipboard`, `cli`, `input`) into
/// `lib.rs` as `pub mod`s, so `App` is a normal same-crate type here now
/// and the bridge trait is gone.
pub type ModalOnComplete = Box<dyn FnOnce(&mut App) + Send>;

pub struct Modal {
    pub form: ModalForm,
    pub animation: ModalAnimation,
    pub scrim_close_ok: bool,
    pub focused_ordinal: usize,
}

pub enum ModalForm {
    NewProject {
        text_field: TextField,
        passcode_field: TextField,
    },
    RenameProject {
        pid: ProjectId,
        text_field: TextField,
        passcode_field: TextField,
    },
    DeleteProject {
        pid: ProjectId,
        project_name: String,
        child_terminal_count: usize,
    },
    CloseTerminal {
        tid: TerminalId,
        terminal_name: String,
    },
    ExitApp {
        terminal_count: usize,
    },
    /// Issue #3: confirm before a link / file leaves the viewer. Cancel is
    /// the initial focus; `Open` is a Primary (not destructive) button.
    OpenExternal {
        kind: noriba_viewer::link::ExternalKind,
        target: String,
    },
    /// #169: confirm opening a link in noriba's own browser pane of `tid`.
    OpenInBrowser {
        tid: TerminalId,
        url: String,
    },
    /// #169: a page's alert / confirm / prompt / beforeunload, shown for the
    /// visible front page only. `generation` and `request` say which page
    /// and which dialog the answer is for. `input` is the prompt's text.
    BrowserDialog {
        tid: TerminalId,
        generation: u64,
        request: u64,
        kind: crate::browser::event::DialogKind,
        domain: String,
        message: String,
        /// The prompt answer (an editable field; unused by the other kinds).
        input: TextField,
        /// The burst limiter offers to stop this page's dialogs.
        offer_mute: bool,
        /// The "Stop dialogs from this page" box is checked.
        stop_checked: bool,
        /// The prompt's field takes part in Tab / Shift+Tab. False for a prompt
        /// that opened while the page did not hold the keyboard: the field is
        /// reachable by a click only, so keys meant for a terminal (Shift+Tab,
        /// Tab Tab) can never move into it.
        field_in_tab: bool,
        /// The host of the page the dialog was raised on (the top frame), for
        /// a frame with no usable origin.
        top_domain: String,
        /// The document that raised it: "Stop dialogs" mutes this one, and a
        /// newer committed document answers the dialog for the user.
        document_seq: u64,
        /// When it opened: OK / Leave / the prompt answer ignore the user for
        /// `SAVE_GUARD` after (keys typed for the terminal must not answer).
        opened_at: Instant,
    },
    /// #169: an executable download: save or discard.
    BrowserDownload {
        tid: TerminalId,
        generation: u64,
        request: u64,
        file_name: String,
        /// When it opened: Save ignores the user for `SAVE_GUARD` after.
        opened_at: Instant,
    },
    /// #169: "Clear browser data?" (the settings button).
    ClearBrowserData,
    /// v0.4.24: About noriba (spec §4). One OK button.
    About {
        info: AboutInfo,
    },
    /// #359: a message with one OK button (a terminal that could not be started).
    Notice {
        title: String,
        lines: Vec<String>,
    },
    /// Task 8 (v0.3.6): shell selection modal opened by Ctrl+Shift+T.
    /// Initial focus lands on `last_spawned` (or PS7 when None).
    ShellPicker {
        last_spawned: Option<NewTerminalShell>,
    },
    /// Task 4 (v0.4.0): Terminal settings modal dialog.
    TerminalSettings(Box<terminal_settings::TerminalSettingsState>),
}

impl ModalForm {
    /// Stable per-variant label for crash-diagnostics action history
    /// (v0.4.8). `ModalForm` can't derive `Debug` (`TerminalSettingsState`
    /// and some `on_complete` closures aren't `Debug`), so this is the
    /// manual equivalent of a `Debug` dump truncated before its `{`.
    pub fn kind_name(&self) -> &'static str {
        match self {
            ModalForm::NewProject { .. } => "NewProject",
            ModalForm::RenameProject { .. } => "RenameProject",
            ModalForm::DeleteProject { .. } => "DeleteProject",
            ModalForm::CloseTerminal { .. } => "CloseTerminal",
            ModalForm::ExitApp { .. } => "ExitApp",
            ModalForm::OpenExternal { .. } => "OpenExternal",
            ModalForm::OpenInBrowser { .. } => "OpenInBrowser",
            ModalForm::BrowserDialog { .. } => "BrowserDialog",
            ModalForm::BrowserDownload { .. } => "BrowserDownload",
            ModalForm::ClearBrowserData => "ClearBrowserData",
            ModalForm::About { .. } => "About",
            ModalForm::Notice { .. } => "Notice",
            ModalForm::ShellPicker { .. } => "ShellPicker",
            ModalForm::TerminalSettings(_) => "TerminalSettings",
        }
    }
}

/// Where `AppState::modal_stack` is shown (v0.4.19, macOS since v0.4.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModalPresentation {
    /// Over the main window, behind a scrim (the fallback on both OSes when
    /// a native surface cannot be created, and tests that force it).
    #[default]
    Inline,
    /// Each modal in its own native surface: an owned window on Windows,
    /// a sheet on macOS.
    NativeWindow,
}

pub enum ModalAnimation {
    Opening {
        started_at: Instant,
    },
    Idle,
    Closing {
        started_at: Instant,
        on_complete: ModalOnComplete,
    },
}

impl ModalAnimation {
    pub const OPEN_MS: u64 = 140;
    pub const CLOSE_MS: u64 = 100;

    pub fn alpha(&self) -> f32 {
        match self {
            ModalAnimation::Opening { started_at } => {
                let t = started_at.elapsed().as_millis() as f32 / Self::OPEN_MS as f32;
                ease_out_cubic(t.clamp(0.0, 1.0))
            }
            ModalAnimation::Idle => 1.0,
            ModalAnimation::Closing { started_at, .. } => {
                let t = started_at.elapsed().as_millis() as f32 / Self::CLOSE_MS as f32;
                1.0 - ease_out_cubic(t.clamp(0.0, 1.0))
            }
        }
    }

    pub fn scale(&self) -> f32 {
        0.96 + 0.04 * self.alpha()
    }

    pub fn is_done(&self) -> bool {
        match self {
            ModalAnimation::Opening { started_at } => {
                started_at.elapsed() >= Duration::from_millis(Self::OPEN_MS)
            }
            ModalAnimation::Idle => true,
            ModalAnimation::Closing { started_at, .. } => {
                started_at.elapsed() >= Duration::from_millis(Self::CLOSE_MS)
            }
        }
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

impl Modal {
    /// Gap between the last form field and its inline error line.
    pub const FIELD_ERROR_GAP_DIP: f32 = 6.0;

    /// Width of the Settings frame; the Web Browser tab derives its text
    /// width from it.
    pub const SETTINGS_FRAME_W_DIP: f32 = 540.0;

    /// Task 4 (v0.4.0): Terminal settings modal with the WSL translation
    /// toggle in the bottom-left slot (the Windows layout).
    pub fn terminal_settings(
        current: &noriba_config::settings::TerminalSettings,
        wsl_paths: bool,
        fonts: std::sync::Arc<Vec<String>>,
    ) -> Self {
        Self::terminal_settings_for(
            current,
            wsl_paths,
            noriba_config::OptionAsMeta::default(),
            terminal_settings::BottomLeftPanel::WslTranslatePaths,
            fonts,
        )
    }

    /// Terminal settings modal with an explicit bottom-left panel
    /// (v0.5.0-mac.4: the Option-as-Meta selector on macOS).
    pub fn terminal_settings_for(
        current: &noriba_config::settings::TerminalSettings,
        wsl_paths: bool,
        option_as_meta: noriba_config::OptionAsMeta,
        panel: terminal_settings::BottomLeftPanel,
        fonts: std::sync::Arc<Vec<String>>,
    ) -> Self {
        let mut state = terminal_settings::TerminalSettingsState::new(current, wsl_paths, fonts);
        if panel == terminal_settings::BottomLeftPanel::OptionAsMeta {
            state = state.with_option_as_meta_panel(option_as_meta);
        }
        Self {
            form: ModalForm::TerminalSettings(Box::new(state)),
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    /// The control of a browser modal the focus is on.
    pub fn browser_slot(&self) -> Option<BrowserSlot> {
        browser::slot_at(&self.form, self.focused_ordinal)
    }

    pub fn text_field_mut(&mut self) -> Option<&mut TextField> {
        let ordinal = self.focused_ordinal;
        match &mut self.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            }
            | ModalForm::RenameProject {
                text_field,
                passcode_field,
                ..
            } => {
                if ordinal == 1 {
                    Some(passcode_field)
                } else {
                    Some(text_field)
                }
            }
            ModalForm::BrowserDialog {
                input,
                kind: crate::browser::event::DialogKind::Prompt,
                ..
            } if ordinal == 0 => Some(input),
            ModalForm::TerminalSettings(state) => match state.focused_control {
                terminal_settings::TerminalSettingsFocus::FontFilter => {
                    Some(&mut state.font_filter)
                }
                terminal_settings::TerminalSettingsFocus::FontSizeField => {
                    Some(&mut state.font_size_field)
                }
                _ => None,
            },
            _ => None,
        }
    }

    pub fn text_field(&self) -> Option<&TextField> {
        let ordinal = self.focused_ordinal;
        match &self.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            }
            | ModalForm::RenameProject {
                text_field,
                passcode_field,
                ..
            } => {
                if ordinal == 1 {
                    Some(passcode_field)
                } else {
                    Some(text_field)
                }
            }
            ModalForm::BrowserDialog {
                input,
                kind: crate::browser::event::DialogKind::Prompt,
                ..
            } if ordinal == 0 => Some(input),
            ModalForm::TerminalSettings(state) => match state.focused_control {
                terminal_settings::TerminalSettingsFocus::FontFilter => Some(&state.font_filter),
                terminal_settings::TerminalSettingsFocus::FontSizeField => {
                    Some(&state.font_size_field)
                }
                _ => None,
            },
            _ => None,
        }
    }

    pub fn initial_focus(&self) -> WidgetId {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                WidgetId::ModalTextField
            }
            ModalForm::ShellPicker { .. } => self.focused_widget_id(),
            ModalForm::About { .. } | ModalForm::Notice { .. } => WidgetId::ModalPrimaryButton,
            ModalForm::BrowserDialog {
                kind: crate::browser::event::DialogKind::Prompt,
                ..
            } => {
                // A prompt opened while the keyboard was not on the page
                // starts on Cancel, with its field unfocused.
                if self.focused_ordinal == 0 {
                    WidgetId::ModalTextField
                } else {
                    WidgetId::ModalSecondaryButton
                }
            }
            form if browser::is_alert(form) => WidgetId::ModalPrimaryButton,
            ModalForm::TerminalSettings(_) => WidgetId::TerminalSettingsFontFilter,
            _ => WidgetId::ModalSecondaryButton,
        }
    }

    pub fn scrim_opacity(&self) -> f32 {
        self.animation.alpha()
    }

    pub fn focusable_count(&self) -> usize {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => 4,
            form @ ModalForm::BrowserDialog { .. } => browser::slots(form).len(),
            ModalForm::DeleteProject { .. }
            | ModalForm::CloseTerminal { .. }
            | ModalForm::ExitApp { .. }
            | ModalForm::OpenExternal { .. }
            | ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData => 2,
            ModalForm::ShellPicker { .. } => 4, // 3 shells + Cancel
            ModalForm::About { .. } | ModalForm::Notice { .. } => 1,
            ModalForm::TerminalSettings(_) => 14,
        }
    }

    pub fn focused_widget_id(&self) -> WidgetId {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                match self.focused_ordinal {
                    0 => WidgetId::ModalTextField,
                    1 => WidgetId::ModalPasscodeField,
                    2 => WidgetId::ModalPrimaryButton,
                    3 => WidgetId::ModalSecondaryButton,
                    _ => WidgetId::ModalTextField,
                }
            }
            ModalForm::DeleteProject { .. } => match self.focused_ordinal {
                0 => WidgetId::ModalSecondaryButton,
                1 => WidgetId::ModalDestructiveButton,
                _ => WidgetId::ModalSecondaryButton,
            },
            form @ ModalForm::BrowserDialog { .. } => browser::slot_at(form, self.focused_ordinal)
                .map_or(WidgetId::ModalSecondaryButton, |slot| {
                    browser::slot_widget(form, slot)
                }),
            ModalForm::CloseTerminal { .. }
            | ModalForm::ExitApp { .. }
            | ModalForm::OpenExternal { .. }
            | ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData => match self.focused_ordinal {
                0 => WidgetId::ModalSecondaryButton,
                1 => WidgetId::ModalDestructiveButton,
                _ => WidgetId::ModalSecondaryButton,
            },
            ModalForm::About { .. } | ModalForm::Notice { .. } => WidgetId::ModalPrimaryButton,
            ModalForm::ShellPicker { .. } => match self.focused_ordinal {
                0 => WidgetId::ShellPickerButton(0),
                1 => WidgetId::ShellPickerButton(1),
                2 => WidgetId::ShellPickerButton(2),
                3 => WidgetId::ShellPickerCancelButton,
                _ => WidgetId::ShellPickerButton(1), // fallback = PS7
            },
            ModalForm::TerminalSettings(state) => state.focused_widget_id(),
        }
    }

    pub fn focus_next(&mut self) {
        match &mut self.form {
            ModalForm::TerminalSettings(state) => state.focus_next(),
            _ => {
                let n = self.focusable_count();
                self.focused_ordinal = (self.focused_ordinal + 1) % n;
                if self.field_skipped_in_tab() {
                    self.focused_ordinal = (self.focused_ordinal + 1) % n;
                }
            }
        }
    }

    pub fn focus_prev(&mut self) {
        match &mut self.form {
            ModalForm::TerminalSettings(state) => state.focus_prev(),
            _ => {
                let n = self.focusable_count();
                self.focused_ordinal = (self.focused_ordinal + n - 1) % n;
                if self.field_skipped_in_tab() {
                    self.focused_ordinal = (self.focused_ordinal + n - 1) % n;
                }
            }
        }
    }

    /// This modal's centred frame rect for `viewport` (spec §9.2). Shared
    /// by `build_form_view` (button/text-field rects are relative to it)
    /// and `widget_tree::build::build_widget_tree` (the `WidgetNode::Modal`
    /// node's own `rect`), so the two never drift apart.
    pub fn frame_rect(&self, viewport: Rect) -> Rect {
        ModalFrame::center_in_viewport(viewport, self.desired_size())
    }

    /// Builds this modal's render-time snapshot: a name-entry prompt
    /// (new/rename project) or a yes/no confirmation (delete project,
    /// close terminal, exit app) — spec §9.2. Shared entry point for both
    /// the draw walker and the hit-test walker so their child geometry
    /// never disagrees.
    pub fn build_form_view(&mut self, projects: &[Project], viewport: Rect) -> ModalFormView {
        let title = self.title().into_owned();
        let focused_ordinal = self.focused_ordinal;
        let primary_enabled = self.primary_enabled(projects);
        let primary_label = self.primary_label();
        let destructive_label = self.destructive_label();
        let body_lines = self.body_lines();
        let frame = ModalFrame {
            rect: self.frame_rect(viewport),
            title: title.clone(),
        };

        let name_conflict_error = match &self.form {
            ModalForm::NewProject { text_field, .. } => {
                let name = text_field.text.trim();
                (!name.is_empty() && name_conflicts(projects, name, None))
                    .then(|| "A project with that name already exists.".to_string())
            }
            ModalForm::RenameProject {
                pid, text_field, ..
            } => {
                let name = text_field.text.trim();
                (!name.is_empty() && name_conflicts(projects, name, Some(*pid)))
                    .then(|| "A project with that name already exists.".to_string())
            }
            _ => None,
        };

        match &mut self.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            }
            | ModalForm::RenameProject {
                text_field,
                passcode_field,
                ..
            } => {
                let body = frame.body_rect();
                let tf_rect = Rect::new(
                    body.x + ModalFrame::BODY_PADDING_DIP,
                    body.y + ModalFrame::BODY_PADDING_DIP,
                    body.width - ModalFrame::BODY_PADDING_DIP * 2.0,
                    32.0,
                );
                text_field.rect = tf_rect;

                let passcode_rect = Rect::new(
                    body.x + ModalFrame::BODY_PADDING_DIP,
                    body.y + ModalFrame::BODY_PADDING_DIP + 40.0,
                    body.width - ModalFrame::BODY_PADDING_DIP * 2.0,
                    32.0,
                );
                passcode_field.rect = passcode_rect;

                // The name-conflict line goes under the last field; the
                // body (220 − title − footer = 120 DIP) leaves exactly one
                // BodyMd line plus the 6 DIP gap below the passcode field.
                let error_rect = Rect::new(
                    passcode_rect.x,
                    passcode_rect.bottom() + Self::FIELD_ERROR_GAP_DIP,
                    passcode_rect.width,
                    TextStyle::BodyMd.line_height_px(),
                );

                let btn_rects = frame.footer_button_rects(2);
                ModalFormView::NameEntry {
                    title,
                    text_field_view: Box::new(TextFieldView {
                        rect: tf_rect,
                        text: text_field.text.clone(),
                        cursor_pos: text_field.cursor_pos,
                        selection: text_field.selection.clone(),
                        focused: focused_ordinal == 0,
                        placeholder: text_field.placeholder.clone(),
                        ime: text_field.ime.clone(),
                        widget_id: WidgetId::ModalTextField,
                        masked: text_field.masked,
                        scroll_offset_dip: text_field.scroll_offset_dip,
                    }),
                    passcode_field_view: Box::new(TextFieldView {
                        rect: passcode_rect,
                        text: passcode_field.text.clone(),
                        cursor_pos: passcode_field.cursor_pos,
                        selection: passcode_field.selection.clone(),
                        focused: focused_ordinal == 1,
                        placeholder: passcode_field.placeholder.clone(),
                        ime: passcode_field.ime.clone(),
                        widget_id: WidgetId::ModalPasscodeField,
                        masked: passcode_field.masked,
                        scroll_offset_dip: passcode_field.scroll_offset_dip,
                    }),
                    error_text: name_conflict_error,
                    error_rect,
                    buttons: [
                        // Right-most = Primary (Create/Save)
                        ButtonView {
                            rect: btn_rects[1],
                            label: primary_label.into(),
                            kind: ModalButtonKind::Primary,
                            enabled: primary_enabled,
                            focused: focused_ordinal == 2,
                            widget_id: WidgetId::ModalPrimaryButton,
                        },
                        // Left-of = Secondary (Cancel)
                        ButtonView {
                            rect: btn_rects[0],
                            label: "Cancel".into(),
                            kind: ModalButtonKind::Secondary,
                            enabled: true,
                            focused: focused_ordinal == 3,
                            widget_id: WidgetId::ModalSecondaryButton,
                        },
                    ],
                }
            }
            ModalForm::ShellPicker { .. } => {
                let body = frame.body_rect();
                let pad = ModalFrame::BODY_PADDING_DIP;
                let button_width = 100.0;
                let button_height = 40.0;
                let gap = 12.0;
                let row_width = 3.0 * button_width + 2.0 * gap;
                let row_x = body.x + (body.width - row_width) / 2.0;
                let row_y = body.y + pad + 24.0; // 24 = prompt line height
                let cancel_width = 96.0;
                let cancel_height = 32.0;
                let cancel_x = body.x + (body.width - cancel_width) / 2.0;
                let cancel_y = row_y + button_height + 20.0;

                let mk_shell = |idx: u8, label: &str| ButtonView {
                    rect: Rect::new(
                        row_x + (idx as f32) * (button_width + gap),
                        row_y,
                        button_width,
                        button_height,
                    ),
                    label: format!("{}. {}", idx + 1, label),
                    kind: ModalButtonKind::Primary,
                    enabled: true,
                    focused: focused_ordinal == idx as usize,
                    widget_id: WidgetId::ShellPickerButton(idx),
                };
                let shells = crate::state::shell_choice::available_picker_shells();
                let cancel_button = ButtonView {
                    rect: Rect::new(cancel_x, cancel_y, cancel_width, cancel_height),
                    label: "Cancel".into(),
                    kind: ModalButtonKind::Secondary,
                    enabled: true,
                    focused: focused_ordinal == shells.len(),
                    widget_id: WidgetId::ShellPickerCancelButton,
                };
                let shell_buttons: Vec<ButtonView> = shells
                    .iter()
                    .enumerate()
                    .map(|(idx, entry)| mk_shell(idx as u8, entry.label))
                    .collect();
                ModalFormView::ShellPicker {
                    title,
                    prompt: "Choose a shell:".into(),
                    shell_buttons,
                    cancel_button,
                }
            }
            ModalForm::TerminalSettings(state) => terminal_settings_view(state, frame.rect, title),
            ModalForm::OpenExternal { .. } => {
                let btn_rects = frame.footer_button_rects(2);
                ModalFormView::confirm(
                    title,
                    body_lines,
                    Some(OPEN_TARGET_FIRST_LINE),
                    vec![
                        ButtonView {
                            rect: btn_rects[0],
                            label: "Cancel".into(),
                            kind: ModalButtonKind::Secondary,
                            enabled: true,
                            focused: focused_ordinal == 0,
                            widget_id: WidgetId::ModalSecondaryButton,
                        },
                        ButtonView {
                            rect: btn_rects[1],
                            label: destructive_label.into(),
                            kind: ModalButtonKind::Primary,
                            enabled: true,
                            focused: focused_ordinal == 1,
                            widget_id: WidgetId::ModalDestructiveButton,
                        },
                    ],
                )
            }
            form @ (ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDialog { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData) => {
                browser::form_view(form, focused_ordinal, &frame, title, body_lines)
            }
            ModalForm::About { .. } | ModalForm::Notice { .. } => {
                let btn_rects = frame.footer_button_rects(1);
                // A notice carries paths and OS error text: monospace, so the
                // cell budget of `NOTICE_LINE_CELLS` is exact.
                let mono_from = matches!(self.form, ModalForm::Notice { .. }).then_some(0);
                ModalFormView::confirm(
                    title,
                    body_lines,
                    mono_from,
                    vec![ButtonView {
                        rect: btn_rects[0],
                        label: "OK".into(),
                        kind: ModalButtonKind::Primary,
                        enabled: true,
                        focused: true,
                        widget_id: WidgetId::ModalPrimaryButton,
                    }],
                )
            }
            _ => {
                let btn_rects = frame.footer_button_rects(2);
                ModalFormView::confirm(
                    title,
                    body_lines,
                    None,
                    vec![
                        ButtonView {
                            rect: btn_rects[0],
                            label: "Cancel".into(),
                            kind: ModalButtonKind::Secondary,
                            enabled: true,
                            focused: focused_ordinal == 0,
                            widget_id: WidgetId::ModalSecondaryButton,
                        },
                        ButtonView {
                            rect: btn_rects[1],
                            label: destructive_label.into(),
                            kind: ModalButtonKind::Destructive,
                            enabled: true,
                            focused: focused_ordinal == 1,
                            widget_id: WidgetId::ModalDestructiveButton,
                        },
                    ],
                )
            }
        }
    }

    pub fn desired_size(&self) -> (f32, f32) {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                (ModalFrame::DEFAULT_WIDTH_DIP, 220.0)
            }
            ModalForm::DeleteProject { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 220.0),
            ModalForm::CloseTerminal { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::ExitApp { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::ShellPicker { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::OpenExternal { kind, target } => (
                ModalFrame::DEFAULT_WIDTH_DIP,
                open_external::desired_height(*kind, target),
            ),
            form @ (ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDialog { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData) => (
                ModalFrame::DEFAULT_WIDTH_DIP,
                browser::desired_height(form, cfg!(target_os = "macos")),
            ),
            ModalForm::About { .. } => {
                // Title, top padding, four body lines (BodyMd + 4 DIP gap, as
                // `draw_modal_body_lines` lays them out), bottom padding, footer.
                let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();
                (
                    ModalFrame::DEFAULT_WIDTH_DIP,
                    ModalFrame::TITLE_HEIGHT_DIP
                        + ModalFrame::BODY_PADDING_DIP * 2.0
                        + 4.0 * (line_h + 4.0)
                        + ModalFrame::FOOTER_HEIGHT_DIP,
                )
            }
            ModalForm::Notice { lines, .. } => (
                ModalFrame::DEFAULT_WIDTH_DIP,
                noriba_gallery::target_wrap::confirm_height(lines.len()),
            ),
            ModalForm::TerminalSettings(_) => (Self::SETTINGS_FRAME_W_DIP, 600.0),
        }
    }

    pub(crate) fn title(&self) -> std::borrow::Cow<'static, str> {
        match &self.form {
            ModalForm::NewProject { .. } => "New project".into(),
            ModalForm::RenameProject { .. } => "Rename project".into(),
            ModalForm::DeleteProject { .. } => "Delete project?".into(),
            ModalForm::CloseTerminal { .. } => "Close terminal?".into(),
            ModalForm::ExitApp { .. } => "Quit noriba?".into(),
            ModalForm::About { .. } => "About noriba".into(),
            ModalForm::Notice { title, .. } => title.clone().into(),
            ModalForm::OpenExternal { kind, .. } => open_external::title(*kind).into(),
            form @ (ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDialog { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData) => browser::title(form),
            ModalForm::ShellPicker { .. } => "New terminal".into(),
            ModalForm::TerminalSettings(_) => "Settings".into(),
        }
    }

    fn primary_label(&self) -> &'static str {
        match &self.form {
            ModalForm::NewProject { .. } => "Create",
            ModalForm::RenameProject { .. } => "Save",
            ModalForm::ShellPicker { .. } => "",
            _ => "OK",
        }
    }

    fn destructive_label(&self) -> &'static str {
        match &self.form {
            ModalForm::DeleteProject { .. } => "Delete",
            ModalForm::CloseTerminal { .. } => "Close",
            ModalForm::ExitApp { .. } => "Quit",
            ModalForm::OpenExternal { .. } => "Open",
            ModalForm::ShellPicker { .. } => "",
            _ => "OK",
        }
    }

    pub(crate) fn primary_enabled(&self, projects: &[Project]) -> bool {
        // Name-entry primary is enabled only when validation passes.
        match &self.form {
            ModalForm::NewProject { text_field, .. } => {
                let name = text_field.text.trim();
                !name.is_empty() && !name_conflicts(projects, name, None)
            }
            ModalForm::RenameProject {
                pid, text_field, ..
            } => {
                let name = text_field.text.trim();
                !name.is_empty() && !name_conflicts(projects, name, Some(*pid))
            }
            _ => true,
        }
    }

    fn body_lines(&self) -> Vec<String> {
        match &self.form {
            ModalForm::DeleteProject {
                project_name,
                child_terminal_count,
                ..
            } => {
                let count_line = match *child_terminal_count {
                    0 => format!("\"{}\" has no terminals.", project_name),
                    1 => format!(
                        "\"{}\" will be removed along with 1 running terminal.",
                        project_name
                    ),
                    n => format!(
                        "\"{}\" will be removed along with {} running terminals.",
                        project_name, n
                    ),
                };
                vec![count_line, "This cannot be undone.".into()]
            }
            ModalForm::CloseTerminal { terminal_name, .. } => {
                vec![
                    format!("Close \"{}\"?", terminal_name),
                    "The running shell will be terminated.".into(),
                ]
            }
            ModalForm::ExitApp { terminal_count } => {
                vec![
                    format!("{} running terminal(s) will be closed.", terminal_count),
                    "Quit anyway?".into(),
                ]
            }
            ModalForm::OpenExternal { kind, target } => open_external::body_lines(*kind, target),
            form @ (ModalForm::OpenInBrowser { .. }
            | ModalForm::BrowserDialog { .. }
            | ModalForm::BrowserDownload { .. }
            | ModalForm::ClearBrowserData) => browser::body_lines(form, cfg!(target_os = "macos")),
            ModalForm::About { info } => info.body_lines(),
            ModalForm::Notice { lines, .. } => lines.clone(),
            _ => vec![],
        }
    }
}

/// What a keypress should do to the topmost modal (spec §3.5 / §5.2).
/// `App::route_key_to_modal` applies the variant; `handle_modal_key`
/// below is the pure decision function so the mapping is unit-testable
/// without an `App`.
#[derive(Debug, Clone)]
pub enum ModalKeyAction {
    Cancel,
    Confirm,
    FocusPrev,
    FocusNext,
    TextCursor(CursorDir, KeyMods),
    TextDeleteBack,
    TextDeleteFwd,
    TextSelectAll,
    TextCut,
    TextCopy,
    TextPaste,
    TextInsertChar(char),
    /// Task 9 (v0.3.6): a shell was picked via `1`/`2`/`3` or the currently-focused
    /// ShellPicker button was activated with Enter. Runner routes this
    /// through `App::confirm_shell_picker(shell)` (Task 11).
    ShellPickerConfirm(NewTerminalShell),
    /// Task 4 (v0.4.0): Terminal Settings confirmed with updated settings and WSL translation flag.
    TerminalSettingsConfirm(noriba_config::settings::TerminalSettings, bool),
    /// #169: the Terminal tab's Browser button asks to clear browser data.
    ClearBrowserData,
    Ignore,
}

// No canonical VK_* constant module exists in noriba-gui today —
// `crates/noriba-gui/src/input.rs` and `main.rs`'s paste/copy shortcut
// consts both inline the raw hex literals instead. Follow that
// precedent here rather than inventing a shared module for this one
// caller.
const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

/// Decide what a keypress should do to `modal`, given the raw virtual-key
/// code (`0` when the event originated as a `WM_CHAR` rather than a
/// `WM_KEYDOWN` — see `App::dispatch_key_maybe_modal`), the shift/ctrl
/// modifiers captured at `WM_KEYDOWN` time, and the decoded character (if
/// any) captured at `WM_CHAR` time. Pure and side-effect free so it is
/// testable without an `App`. Resolves text-field A/C/V/X chords with
/// `ShortcutScheme::current()`; see `handle_modal_key_with` for the
/// scheme-aware entry point.
pub fn handle_modal_key(
    modal: &mut Modal,
    vk: u32,
    mods: KeyMods,
    ch: Option<char>,
) -> ModalKeyAction {
    handle_modal_key_with(modal, vk, mods, ch, ShortcutScheme::current())
}

/// `handle_modal_key` with an explicit `ShortcutScheme`: text-field
/// A/C/V/X editing chords use the scheme's primary modifier (Windows Ctrl,
/// Mac Cmd; spec §1-2). Pure, so both schemes are testable on any host.
pub fn handle_modal_key_with(
    modal: &mut Modal,
    vk: u32,
    mods: KeyMods,
    ch: Option<char>,
    scheme: ShortcutScheme,
) -> ModalKeyAction {
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        return state.handle_key_with(vk, mods, ch, scheme);
    }

    // ShellPicker handling is standalone — no text field, no cursor.
    if let ModalForm::ShellPicker { .. } = modal.form {
        return handle_shell_picker_key(modal, vk, mods);
    }

    let focused_is_text_field = (matches!(
        modal.form,
        ModalForm::NewProject { .. } | ModalForm::RenameProject { .. }
    ) && (modal.focused_ordinal == 0 || modal.focused_ordinal == 1))
        || (matches!(
            modal.form,
            ModalForm::BrowserDialog {
                kind: crate::browser::event::DialogKind::Prompt,
                ..
            }
        ) && modal.focused_ordinal == 0);
    let primary = scheme.primary_held(mods);

    match vk {
        VK_ESCAPE => ModalKeyAction::Cancel,
        VK_RETURN => ModalKeyAction::Confirm,
        // Space toggles the Stop box (Confirm acts on the focused control).
        VK_SPACE if modal.browser_slot() == Some(BrowserSlot::Stop) => ModalKeyAction::Confirm,
        VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
        VK_TAB => ModalKeyAction::FocusNext,
        VK_LEFT if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Left, mods),
        VK_RIGHT if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Right, mods),
        VK_HOME if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Home, mods),
        VK_END if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::End, mods),
        VK_BACK if focused_is_text_field => ModalKeyAction::TextDeleteBack,
        VK_DELETE if focused_is_text_field => ModalKeyAction::TextDeleteFwd,
        VK_A if focused_is_text_field && primary => ModalKeyAction::TextSelectAll,
        VK_C if focused_is_text_field && primary => ModalKeyAction::TextCopy,
        VK_V if focused_is_text_field && primary => ModalKeyAction::TextPaste,
        VK_X if focused_is_text_field && primary => ModalKeyAction::TextCut,
        _ => {
            if focused_is_text_field
                && let Some(c) = ch
                && !c.is_control()
            {
                return ModalKeyAction::TextInsertChar(c);
            }
            ModalKeyAction::Ignore
        }
    }
}

#[cfg(test)]
mod tests;
