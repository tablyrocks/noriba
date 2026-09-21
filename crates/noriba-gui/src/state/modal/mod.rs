//! Modal state machine (spec §3.5): a stack of `Modal`s that gate all
//! foreground input; each carries its own form, animation, and
//! post-close on_complete.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::{CursorDir, KeyMods, ModalButtonKind, Rect, TextField};
use noriba_gallery::widgets::ModalFrame;

use crate::app::App;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::Project;
use crate::widget_id::{NewTerminalShell, WidgetId};
use crate::widget_tree::node::{ButtonView, ModalFormView, TerminalSettingsView, TextFieldView};

pub mod terminal_settings;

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
    },
    RenameProject {
        pid: ProjectId,
        text_field: TextField,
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
    /// Task 8 (v0.3.6): shell selection modal opened by Ctrl+Shift+T.
    /// Initial focus lands on `last_spawned` (or PS7 when None).
    ShellPicker {
        last_spawned: Option<NewTerminalShell>,
    },
    /// Task 4 (v0.4.0): Terminal settings modal dialog.
    TerminalSettings(Box<terminal_settings::TerminalSettingsState>),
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
    pub fn new_project() -> Self {
        let text_field = TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), "");
        Self {
            form: ModalForm::NewProject { text_field },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn rename_project(pid: ProjectId, current_name: &str) -> Self {
        let mut text_field = TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), current_name);
        text_field.selection = Some(0..current_name.len());
        Self {
            form: ModalForm::RenameProject { pid, text_field },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn delete_project(
        pid: ProjectId,
        project_name: String,
        child_terminal_count: usize,
    ) -> Self {
        Self {
            form: ModalForm::DeleteProject {
                pid,
                project_name,
                child_terminal_count,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            // Cancel is index 0, Delete is index 1.
            focused_ordinal: 0,
        }
    }

    pub fn close_terminal(tid: TerminalId, terminal_name: String) -> Self {
        Self {
            form: ModalForm::CloseTerminal { tid, terminal_name },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            focused_ordinal: 0,
        }
    }

    pub fn exit_app(terminal_count: usize) -> Self {
        Self {
            form: ModalForm::ExitApp { terminal_count },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            focused_ordinal: 0,
        }
    }

    /// Focus starts on `last_spawned`'s button (or PS7, index 1, when
    /// `None` — spec §3.8 default).
    pub fn shell_picker(last_spawned: Option<NewTerminalShell>) -> Self {
        let focused_ordinal = match last_spawned {
            Some(NewTerminalShell::Ps5) => 0,
            Some(NewTerminalShell::Ps7) | None => 1,
            Some(NewTerminalShell::Wsl) => 2,
        };
        Self {
            form: ModalForm::ShellPicker { last_spawned },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal,
        }
    }

    /// Task 4 (v0.4.0): Terminal settings modal.
    pub fn terminal_settings(
        current: &noriba_config::settings::TerminalSettings,
        wsl_paths: bool,
        fonts: std::sync::Arc<Vec<String>>,
    ) -> Self {
        Self {
            form: ModalForm::TerminalSettings(Box::new(
                terminal_settings::TerminalSettingsState::new(current, wsl_paths, fonts),
            )),
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn text_field_mut(&mut self) -> Option<&mut TextField> {
        match &mut self.form {
            ModalForm::NewProject { text_field } | ModalForm::RenameProject { text_field, .. } => {
                Some(text_field)
            }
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
        match &self.form {
            ModalForm::NewProject { text_field } | ModalForm::RenameProject { text_field, .. } => {
                Some(text_field)
            }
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
            ModalForm::TerminalSettings(_) => WidgetId::TerminalSettingsFontFilter,
            _ => WidgetId::ModalSecondaryButton,
        }
    }

    pub fn scrim_opacity(&self) -> f32 {
        self.animation.alpha()
    }

    pub fn focusable_count(&self) -> usize {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => 3,
            ModalForm::DeleteProject { .. }
            | ModalForm::CloseTerminal { .. }
            | ModalForm::ExitApp { .. } => 2,
            ModalForm::ShellPicker { .. } => 4, // 3 shells + Cancel
            ModalForm::TerminalSettings(_) => 12,
        }
    }

    pub fn focused_widget_id(&self) -> WidgetId {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                match self.focused_ordinal {
                    0 => WidgetId::ModalTextField,
                    1 => WidgetId::ModalPrimaryButton,
                    2 => WidgetId::ModalSecondaryButton,
                    _ => WidgetId::ModalTextField,
                }
            }
            ModalForm::DeleteProject { .. } => match self.focused_ordinal {
                0 => WidgetId::ModalSecondaryButton,
                1 => WidgetId::ModalDestructiveButton,
                _ => WidgetId::ModalSecondaryButton,
            },
            ModalForm::CloseTerminal { .. } | ModalForm::ExitApp { .. } => {
                match self.focused_ordinal {
                    0 => WidgetId::ModalSecondaryButton,
                    1 => WidgetId::ModalDestructiveButton,
                    _ => WidgetId::ModalSecondaryButton,
                }
            }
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
            }
        }
    }

    pub fn focus_prev(&mut self) {
        match &mut self.form {
            ModalForm::TerminalSettings(state) => state.focus_prev(),
            _ => {
                let n = self.focusable_count();
                self.focused_ordinal = (self.focused_ordinal + n - 1) % n;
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
        let title = self.title().to_string();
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
            ModalForm::NewProject { text_field } => {
                let name = text_field.text.trim();
                (!name.is_empty() && name_conflicts(projects, name, None))
                    .then(|| "A project with that name already exists.".to_string())
            }
            ModalForm::RenameProject { pid, text_field } => {
                let name = text_field.text.trim();
                (!name.is_empty() && name_conflicts(projects, name, Some(*pid)))
                    .then(|| "A project with that name already exists.".to_string())
            }
            _ => None,
        };

        match &mut self.form {
            ModalForm::NewProject { text_field } | ModalForm::RenameProject { text_field, .. } => {
                let body = frame.body_rect();
                let tf_rect = Rect::new(
                    body.x + ModalFrame::BODY_PADDING_DIP,
                    // Sit at the top of the body area so inline-error text
                    // (drawn below the field, QA finding B7) clears the
                    // footer buttons without collision.
                    body.y + ModalFrame::BODY_PADDING_DIP,
                    body.width - ModalFrame::BODY_PADDING_DIP * 2.0,
                    32.0,
                );
                // Keep the underlying TextField's own rect in sync with
                // the geometry just computed — `update_ime_windows_for_text_field`
                // reads `TextField::cursor_pixel_rect` (which is relative
                // to `self.rect`) to position the IMM32 candidate window,
                // and this is the only place that rect is ever assigned.
                text_field.rect = tf_rect;
                let btn_rects = frame.footer_button_rects(2);
                ModalFormView::NameEntry {
                    title,
                    text_field_view: TextFieldView {
                        rect: tf_rect,
                        text: text_field.text.clone(),
                        cursor_pos: text_field.cursor_pos,
                        selection: text_field.selection.clone(),
                        focused: focused_ordinal == 0,
                        placeholder: text_field.placeholder.clone(),
                        ime: text_field.ime.clone(),
                        widget_id: WidgetId::ModalTextField,
                        scroll_offset_dip: text_field.scroll_offset_dip,
                    },
                    error_text: name_conflict_error,
                    buttons: [
                        // Right-most = Primary (Create/Save)
                        ButtonView {
                            rect: btn_rects[1],
                            label: primary_label.into(),
                            kind: ModalButtonKind::Primary,
                            enabled: primary_enabled,
                            focused: focused_ordinal == 1,
                            widget_id: WidgetId::ModalPrimaryButton,
                        },
                        // Left-of = Secondary (Cancel)
                        ButtonView {
                            rect: btn_rects[0],
                            label: "Cancel".into(),
                            kind: ModalButtonKind::Secondary,
                            enabled: true,
                            focused: focused_ordinal == 2,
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
                let cancel_button = ButtonView {
                    rect: Rect::new(cancel_x, cancel_y, cancel_width, cancel_height),
                    label: "Cancel".into(),
                    kind: ModalButtonKind::Secondary,
                    enabled: true,
                    focused: focused_ordinal == 3,
                    widget_id: WidgetId::ShellPickerCancelButton,
                };
                ModalFormView::ShellPicker {
                    title,
                    prompt: "Choose a shell:".into(),
                    shell_buttons: [mk_shell(0, "PS 5"), mk_shell(1, "PS 7"), mk_shell(2, "WSL")],
                    cancel_button,
                }
            }
            ModalForm::TerminalSettings(state) => {
                let rect = frame.rect;
                let x0 = rect.x + ModalFrame::BODY_PADDING_DIP;

                // 1. Font section
                let mut cur_y = rect.y + 46.0;
                let font_badge_rect = Rect::new(x0 + 96.0, cur_y, 140.0, 20.0);

                cur_y += 24.0;
                let filter_rect = Rect::new(x0, cur_y, 300.0, 30.0);
                state.font_filter.rect = filter_rect;
                let size_rect = Rect::new(x0 + 320.0, cur_y, 60.0, 30.0);
                state.font_size_field.rect = size_rect;
                let minus_rect = Rect::new(x0 + 386.0, cur_y, 28.0, 30.0);
                let plus_rect = Rect::new(x0 + 418.0, cur_y, 28.0, 30.0);

                cur_y += 34.0;
                let list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
                let row_h = 21.0;
                let mut candidate_rows = Vec::new();
                for i in 0..4 {
                    let item_idx = state.font_list_scroll_top + i;
                    if item_idx < state.filtered_font_indices.len() {
                        let font_idx = state.filtered_font_indices[item_idx];
                        if let Some(font_name) = state.available_fonts.get(font_idx) {
                            let row_y = list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
                            let row_rect =
                                Rect::new(list_rect.x + 3.0, row_y, list_rect.width - 16.0, row_h);
                            let is_selected = item_idx == state.font_list_selected_row;
                            candidate_rows.push((
                                row_rect,
                                font_name.clone(),
                                is_selected,
                                WidgetId::TerminalSettingsFontItem(item_idx),
                            ));
                        }
                    }
                }

                let track_rect = Rect::new(
                    list_rect.right() - 8.0,
                    list_rect.y + 4.0,
                    4.0,
                    list_rect.height - 8.0,
                );
                state.scroll_track_rect = track_rect;
                let total_candidates = state.filtered_font_indices.len();
                let (thumb_h, thumb_y) = if total_candidates <= 4 {
                    (track_rect.height, track_rect.y)
                } else {
                    let h = (track_rect.height * 4.0 / total_candidates as f32)
                        .clamp(16.0, track_rect.height);
                    let max_scroll = total_candidates - 4;
                    let y = track_rect.y
                        + (track_rect.height - h)
                            * (state.font_list_scroll_top as f32 / max_scroll as f32);
                    (h, y)
                };
                let thumb_rect = Rect::new(track_rect.x, thumb_y, 4.0, thumb_h);

                // 2. Cursor section
                cur_y = rect.y + 208.0;
                cur_y += 20.0;
                let cursor_styles_raw = [
                    ("Block", noriba_config::SerdeCursorStyle::Block),
                    ("Underscore", noriba_config::SerdeCursorStyle::Underscore),
                    ("Bar", noriba_config::SerdeCursorStyle::Bar),
                ];
                let mut cursor_styles = Vec::new();
                for (i, (label, style)) in cursor_styles_raw.into_iter().enumerate() {
                    let btn_rect = Rect::new(x0 + i as f32 * 84.0, cur_y, 80.0, 28.0);
                    let is_active = state.cursor_style == style;
                    let is_focused = state.focused_control
                        == terminal_settings::TerminalSettingsFocus::CursorStyle(i as u8);
                    cursor_styles.push((
                        btn_rect,
                        label,
                        is_active,
                        is_focused,
                        WidgetId::TerminalSettingsCursorStyle(i as u8),
                    ));
                }

                let blink_rect = Rect::new(x0 + 3.0 * 84.0 + 16.0, cur_y, 116.0, 28.0);
                let blink_label = if state.cursor_blinking {
                    "Blinking: ON".to_string()
                } else {
                    "Blinking: OFF".to_string()
                };
                let blink_focused =
                    state.focused_control == terminal_settings::TerminalSettingsFocus::CursorBlink;
                let cursor_blink = (
                    blink_rect,
                    blink_label,
                    state.cursor_blinking,
                    blink_focused,
                    WidgetId::TerminalSettingsCursorBlink,
                );

                // 3. Color scheme section
                cur_y = rect.y + 266.0;
                cur_y += 20.0;
                let schemes = noriba_config::color_scheme::builtin_color_schemes();
                let scheme_list_rect = Rect::new(x0, cur_y, 300.0, 92.0);
                let row_h = 21.0;
                let mut scheme_rows = Vec::new();
                for i in 0..4 {
                    let item_idx = state.scheme_list_scroll_top + i;
                    if item_idx < schemes.len() {
                        let s = &schemes[item_idx];
                        let row_y = scheme_list_rect.y + 3.0 + i as f32 * (row_h + 1.0);
                        let row_rect = Rect::new(
                            scheme_list_rect.x + 3.0,
                            row_y,
                            scheme_list_rect.width - 16.0,
                            row_h,
                        );
                        let is_selected = item_idx == state.scheme_list_selected_row;
                        let dots = [
                            noriba_gallery::tokens::Rgb::new(
                                s.preview_dots[0].0,
                                s.preview_dots[0].1,
                                s.preview_dots[0].2,
                            ),
                            noriba_gallery::tokens::Rgb::new(
                                s.preview_dots[1].0,
                                s.preview_dots[1].1,
                                s.preview_dots[1].2,
                            ),
                            noriba_gallery::tokens::Rgb::new(
                                s.preview_dots[2].0,
                                s.preview_dots[2].1,
                                s.preview_dots[2].2,
                            ),
                        ];
                        scheme_rows.push((
                            row_rect,
                            s.display_name,
                            dots,
                            is_selected,
                            WidgetId::TerminalSettingsColorSchemeItem(item_idx),
                        ));
                    }
                }

                let scheme_track_rect = Rect::new(
                    scheme_list_rect.right() - 8.0,
                    scheme_list_rect.y + 4.0,
                    4.0,
                    scheme_list_rect.height - 8.0,
                );
                state.scheme_scroll_track_rect = scheme_track_rect;
                let total_schemes = schemes.len();
                let (scheme_thumb_h, scheme_thumb_y) = if total_schemes <= 4 {
                    (scheme_track_rect.height, scheme_track_rect.y)
                } else {
                    let h = (scheme_track_rect.height * 4.0 / total_schemes as f32)
                        .clamp(16.0, scheme_track_rect.height);
                    let max_scroll = total_schemes - 4;
                    let y = scheme_track_rect.y
                        + (scheme_track_rect.height - h)
                            * (state.scheme_list_scroll_top as f32 / max_scroll as f32);
                    (h, y)
                };
                let scheme_thumb_rect =
                    Rect::new(scheme_track_rect.x, scheme_thumb_y, 4.0, scheme_thumb_h);

                let scheme_preview_box_rect = Rect::new(x0 + 320.0, cur_y, 180.0, 92.0);
                let active_scheme =
                    noriba_config::color_scheme::find_color_scheme(&state.selected_scheme_id)
                        .unwrap_or(&schemes[0]);
                let mut scheme_preview_palette = [noriba_gallery::tokens::Rgb::new(0, 0, 0); 16];
                for (idx, p) in active_scheme.palette.iter().enumerate() {
                    scheme_preview_palette[idx] = noriba_gallery::tokens::Rgb::new(p.0, p.1, p.2);
                }
                let scheme_preview_bg = noriba_gallery::tokens::Rgb::new(
                    active_scheme.default_bg.0,
                    active_scheme.default_bg.1,
                    active_scheme.default_bg.2,
                );
                let scheme_preview_fg = noriba_gallery::tokens::Rgb::new(
                    active_scheme.default_fg.0,
                    active_scheme.default_fg.1,
                    active_scheme.default_fg.2,
                );
                let scheme_list_focused = state.focused_control
                    == terminal_settings::TerminalSettingsFocus::ColorSchemeList;

                // 4. Drag & Drop and Bell Notification sections (2-column layout)
                cur_y = rect.y + 386.0;
                cur_y += 20.0;
                let wsl_rect = Rect::new(x0, cur_y, 230.0, 28.0);
                let wsl_label = if state.wsl_translate_paths {
                    "WSL Path Translation: Enabled".to_string()
                } else {
                    "WSL Path Translation: Disabled".to_string()
                };
                let wsl_focused = state.focused_control
                    == terminal_settings::TerminalSettingsFocus::WslTranslatePaths;
                let wsl_dnd = (
                    wsl_rect,
                    wsl_label,
                    state.wsl_translate_paths,
                    wsl_focused,
                    WidgetId::TerminalSettingsWslDrop,
                );

                let bell_rect = Rect::new(x0 + 250.0, cur_y, 230.0, 28.0);
                let bell_mode_str = match state.bell_mode {
                    noriba_config::BellStyle::All => "All",
                    noriba_config::BellStyle::Audible => "Audible",
                    noriba_config::BellStyle::Visual => "Visual",
                    noriba_config::BellStyle::Off => "Off",
                };
                let bell_label = format!("Bell Notification: {bell_mode_str}");
                let bell_active = state.bell_mode != noriba_config::BellStyle::Off;
                let bell_focused =
                    state.focused_control == terminal_settings::TerminalSettingsFocus::BellMode;
                let bell_mode = (
                    bell_rect,
                    bell_label,
                    bell_active,
                    bell_focused,
                    WidgetId::TerminalSettingsBellMode,
                );

                // 5. Footer buttons
                let footer_y = rect.y + rect.height - ModalFrame::FOOTER_HEIGHT_DIP
                    + (ModalFrame::FOOTER_HEIGHT_DIP - 32.0) / 2.0;
                let save_rect = Rect::new(rect.x + rect.width - 20.0 - 96.0, footer_y, 96.0, 32.0);
                let cancel_rect = Rect::new(save_rect.x - 8.0 - 96.0, footer_y, 96.0, 32.0);
                let cancel_button = ButtonView {
                    rect: cancel_rect,
                    label: "Cancel".into(),
                    kind: ModalButtonKind::Secondary,
                    enabled: true,
                    focused: state.focused_control
                        == terminal_settings::TerminalSettingsFocus::Cancel,
                    widget_id: WidgetId::TerminalSettingsCancel,
                };
                let save_button = ButtonView {
                    rect: save_rect,
                    label: "Save".into(),
                    kind: ModalButtonKind::Primary,
                    enabled: true,
                    focused: state.focused_control
                        == terminal_settings::TerminalSettingsFocus::Save,
                    widget_id: WidgetId::TerminalSettingsSave,
                };

                ModalFormView::TerminalSettings(Box::new(TerminalSettingsView {
                    title,
                    selected_font: state.selected_font.clone(),
                    font_badge_rect,
                    font_filter: TextFieldView {
                        rect: filter_rect,
                        text: state.font_filter.text.clone(),
                        cursor_pos: state.font_filter.cursor_pos,
                        selection: state.font_filter.selection.clone(),
                        focused: state.focused_control
                            == terminal_settings::TerminalSettingsFocus::FontFilter,
                        placeholder: state.font_filter.placeholder.clone(),
                        ime: state.font_filter.ime.clone(),
                        widget_id: WidgetId::TerminalSettingsFontFilter,
                        scroll_offset_dip: state.font_filter.scroll_offset_dip,
                    },
                    font_size: TextFieldView {
                        rect: size_rect,
                        text: state.font_size_field.text.clone(),
                        cursor_pos: state.font_size_field.cursor_pos,
                        selection: state.font_size_field.selection.clone(),
                        focused: state.focused_control
                            == terminal_settings::TerminalSettingsFocus::FontSizeField,
                        placeholder: state.font_size_field.placeholder.clone(),
                        ime: state.font_size_field.ime.clone(),
                        widget_id: WidgetId::TerminalSettingsFontSizeField,
                        scroll_offset_dip: state.font_size_field.scroll_offset_dip,
                    },
                    size_minus_rect: minus_rect,
                    size_minus_focused: state.focused_control
                        == terminal_settings::TerminalSettingsFocus::FontSizeMinus,
                    size_plus_rect: plus_rect,
                    size_plus_focused: state.focused_control
                        == terminal_settings::TerminalSettingsFocus::FontSizePlus,
                    candidate_list_rect: list_rect,
                    candidate_rows,
                    scroll_track_rect: track_rect,
                    scroll_thumb_rect: thumb_rect,
                    cursor_styles,
                    cursor_blink,
                    scheme_list_rect,
                    scheme_rows,
                    scheme_scroll_track_rect: scheme_track_rect,
                    scheme_scroll_thumb_rect: scheme_thumb_rect,
                    scheme_list_focused,
                    scheme_preview_box_rect,
                    scheme_preview_palette,
                    scheme_preview_bg,
                    scheme_preview_fg,
                    wsl_dnd,
                    bell_mode,
                    cancel_button,
                    save_button,
                }))
            }
            _ => {
                let btn_rects = frame.footer_button_rects(2);
                ModalFormView::Confirm {
                    title,
                    body_lines,
                    buttons: [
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
                }
            }
        }
    }

    fn desired_size(&self) -> (f32, f32) {
        match &self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                (ModalFrame::DEFAULT_WIDTH_DIP, 180.0)
            }
            ModalForm::DeleteProject { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 220.0),
            ModalForm::CloseTerminal { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::ExitApp { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::ShellPicker { .. } => (ModalFrame::DEFAULT_WIDTH_DIP, 200.0),
            ModalForm::TerminalSettings(_) => (540.0, 520.0),
        }
    }

    fn title(&self) -> &'static str {
        match &self.form {
            ModalForm::NewProject { .. } => "New project",
            ModalForm::RenameProject { .. } => "Rename project",
            ModalForm::DeleteProject { .. } => "Delete project?",
            ModalForm::CloseTerminal { .. } => "Close terminal?",
            ModalForm::ExitApp { .. } => "Quit noriba?",
            ModalForm::ShellPicker { .. } => "New terminal",
            ModalForm::TerminalSettings(_) => "Terminal Settings",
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
            ModalForm::ShellPicker { .. } => "",
            _ => "OK",
        }
    }

    pub(crate) fn primary_enabled(&self, projects: &[Project]) -> bool {
        // Name-entry primary is enabled only when validation passes.
        match &self.form {
            ModalForm::NewProject { text_field } => {
                let name = text_field.text.trim();
                !name.is_empty() && !name_conflicts(projects, name, None)
            }
            ModalForm::RenameProject { pid, text_field } => {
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
            _ => vec![],
        }
    }
}

fn name_conflicts(projects: &[Project], name: &str, exclude: Option<ProjectId>) -> bool {
    projects
        .iter()
        .any(|p| Some(p.id) != exclude && p.name.eq_ignore_ascii_case(name))
}

/// What a keypress should do to the topmost modal (spec §3.5 / §5.2).
/// `App::route_key_to_modal` applies the variant; `handle_modal_key`
/// below is the pure decision function so the mapping is unit-testable
/// without an `App`.
#[derive(Debug)]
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
/// testable without an `App`.
pub fn handle_modal_key(
    modal: &mut Modal,
    vk: u32,
    mods: KeyMods,
    ch: Option<char>,
) -> ModalKeyAction {
    if let ModalForm::TerminalSettings(state) = &mut modal.form {
        return state.handle_key(vk, mods, ch);
    }

    // ShellPicker handling is standalone — no text field, no cursor.
    if let ModalForm::ShellPicker { .. } = modal.form {
        return handle_shell_picker_key(modal, vk, mods);
    }

    let focused_is_text_field = matches!(
        modal.form,
        ModalForm::NewProject { .. } | ModalForm::RenameProject { .. }
    ) && modal.focused_ordinal == 0;

    match vk {
        VK_ESCAPE => ModalKeyAction::Cancel,
        VK_RETURN => ModalKeyAction::Confirm,
        VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
        VK_TAB => ModalKeyAction::FocusNext,
        VK_LEFT if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Left, mods),
        VK_RIGHT if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Right, mods),
        VK_HOME if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::Home, mods),
        VK_END if focused_is_text_field => ModalKeyAction::TextCursor(CursorDir::End, mods),
        VK_BACK if focused_is_text_field => ModalKeyAction::TextDeleteBack,
        VK_DELETE if focused_is_text_field => ModalKeyAction::TextDeleteFwd,
        VK_A if focused_is_text_field && mods.ctrl => ModalKeyAction::TextSelectAll,
        VK_C if focused_is_text_field && mods.ctrl => ModalKeyAction::TextCopy,
        VK_V if focused_is_text_field && mods.ctrl => ModalKeyAction::TextPaste,
        VK_X if focused_is_text_field && mods.ctrl => ModalKeyAction::TextCut,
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

/// Decide what a keypress should do to a `ShellPicker` modal. `1`/`2`/`3`
/// confirm immediately regardless of current focus (spec §3.8 keyboard UX
/// — numeric shortcuts bypass Tab-focus entirely); Enter confirms whichever
/// button is currently focused (Cancel at ordinal 3 maps to `Cancel`, not
/// a confirm).
fn handle_shell_picker_key(modal: &Modal, vk: u32, mods: KeyMods) -> ModalKeyAction {
    const VK_1: u32 = 0x31;
    const VK_2: u32 = 0x32;
    const VK_3: u32 = 0x33;

    match vk {
        VK_ESCAPE => ModalKeyAction::Cancel,
        VK_1 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps5),
        VK_2 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7),
        VK_3 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Wsl),
        VK_TAB if mods.shift => ModalKeyAction::FocusPrev,
        VK_TAB => ModalKeyAction::FocusNext,
        VK_RETURN => match modal.focused_ordinal {
            0 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps5),
            1 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7),
            2 => ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Wsl),
            3 => ModalKeyAction::Cancel,
            _ => ModalKeyAction::Ignore,
        },
        _ => ModalKeyAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_gallery::primitives::CompositionSnapshot;

    #[test]
    fn on_composition_update_mutates_focused_text_field_ime() {
        let mut modal = Modal::new_project();
        let snapshot = CompositionSnapshot {
            text: "かんじ".into(),
            attrs: vec![0, 0, 0],
            cursor_wchar: 3,
        };

        let tf = modal.text_field_mut().expect("NewProject has a text field");
        assert!(tf.ime.is_none());
        tf.on_composition_update(&snapshot);

        let ime = modal
            .text_field_mut()
            .expect("NewProject has a text field")
            .ime
            .as_ref()
            .expect("composition update should populate ime");
        assert_eq!(ime.text, "かんじ");
        assert_eq!(ime.cursor_wchar, 3);
    }
}

#[cfg(test)]
mod shell_picker_tests {
    use super::*;
    use crate::widget_id::{NewTerminalShell, WidgetId};

    #[test]
    fn shell_picker_initial_focus_defaults_to_ps7_when_last_none() {
        let modal = Modal::shell_picker(None);
        assert_eq!(modal.focused_ordinal, 1, "PS7 = index 1 is the default");
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(1));
    }

    #[test]
    fn shell_picker_initial_focus_follows_last_spawned_ps5() {
        let modal = Modal::shell_picker(Some(NewTerminalShell::Ps5));
        assert_eq!(modal.focused_ordinal, 0);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(0));
    }

    #[test]
    fn shell_picker_initial_focus_follows_last_spawned_wsl() {
        let modal = Modal::shell_picker(Some(NewTerminalShell::Wsl));
        assert_eq!(modal.focused_ordinal, 2);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerButton(2));
    }

    #[test]
    fn shell_picker_focus_next_wraps_over_4_positions() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps5)); // start 0
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 1);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 2);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 3);
        assert_eq!(modal.focused_widget_id(), WidgetId::ShellPickerCancelButton);
        modal.focus_next();
        assert_eq!(modal.focused_ordinal, 0, "wrap 3→0");
    }

    #[test]
    fn shell_picker_focus_prev_wraps() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps5));
        modal.focus_prev();
        assert_eq!(modal.focused_ordinal, 3);
    }

    #[test]
    fn shell_picker_scrim_close_is_allowed() {
        // ShellPicker is a non-destructive picker — scrim click should
        // cancel (spec §3.8 UX).
        let modal = Modal::shell_picker(None);
        assert!(modal.scrim_close_ok);
    }

    #[test]
    fn shell_picker_key_1_fires_confirm_ps5_ignoring_focus() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Wsl)); // focus on WSL
        let action = handle_modal_key(
            &mut modal,
            0x31, // VK_1
            KeyMods::default(),
            Some('1'),
        );
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps5)
        ));
        // Focus untouched by the pure fn — Runner applies the action.
        let _ = &mut modal;
    }

    #[test]
    fn shell_picker_key_2_fires_confirm_ps7() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x32, KeyMods::default(), Some('2'));
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7)
        ));
    }

    #[test]
    fn shell_picker_key_3_fires_confirm_wsl() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x33, KeyMods::default(), Some('3'));
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Wsl)
        ));
    }

    #[test]
    fn shell_picker_key_tab_moves_focus_next() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x09, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::FocusNext));
    }

    #[test]
    fn shell_picker_key_shift_tab_moves_focus_prev() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(
            &mut modal,
            0x09,
            KeyMods {
                shift: true,
                ctrl: false,
                alt: false,
            },
            None,
        );
        assert!(matches!(action, ModalKeyAction::FocusPrev));
    }

    #[test]
    fn shell_picker_key_enter_on_ps7_button_confirms_ps7() {
        let mut modal = Modal::shell_picker(Some(NewTerminalShell::Ps7)); // focus PS7
        let action = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(
            action,
            ModalKeyAction::ShellPickerConfirm(NewTerminalShell::Ps7)
        ));
    }

    #[test]
    fn shell_picker_key_enter_on_cancel_cancels() {
        let mut modal = Modal::shell_picker(None);
        modal.focused_ordinal = 3; // Cancel
        let action = handle_modal_key(&mut modal, 0x0D, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::Cancel));
    }

    #[test]
    fn shell_picker_key_esc_cancels() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(&mut modal, 0x1B, KeyMods::default(), None);
        assert!(matches!(action, ModalKeyAction::Cancel));
    }

    #[test]
    fn shell_picker_text_typing_a_is_ignored() {
        let mut modal = Modal::shell_picker(None);
        let action = handle_modal_key(
            &mut modal,
            0x41, // VK_A
            KeyMods::default(),
            Some('a'),
        );
        assert!(matches!(action, ModalKeyAction::Ignore));
    }

    #[test]
    fn build_form_view_produces_shell_picker_variant_with_4_hit_targets() {
        use crate::state::project::Project;
        use noriba_gallery::primitives::Rect;

        let mut modal = Modal::shell_picker(None);
        let projects: Vec<Project> = vec![];
        let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let view = modal.build_form_view(&projects, viewport);

        match view {
            ModalFormView::ShellPicker {
                shell_buttons,
                cancel_button,
                ..
            } => {
                assert_eq!(shell_buttons[0].widget_id, WidgetId::ShellPickerButton(0));
                assert_eq!(shell_buttons[1].widget_id, WidgetId::ShellPickerButton(1));
                assert_eq!(shell_buttons[2].widget_id, WidgetId::ShellPickerButton(2));
                assert_eq!(cancel_button.widget_id, WidgetId::ShellPickerCancelButton);
                assert!(shell_buttons[1].focused, "PS7 focused by default");

                for btn in &shell_buttons {
                    assert!(btn.rect.width > 0.0 && btn.rect.height > 0.0);
                }
                assert!(cancel_button.rect.width > 0.0 && cancel_button.rect.height > 0.0);
                for i in 0..2 {
                    assert!(
                        shell_buttons[i + 1].rect.x
                            >= shell_buttons[i].rect.x + shell_buttons[i].rect.width,
                        "shell buttons must not overlap"
                    );
                }
                assert!(
                    cancel_button.rect.y >= shell_buttons[0].rect.y + shell_buttons[0].rect.height,
                    "cancel button must sit below the shell button row"
                );
            }
            _ => panic!("expected ShellPicker view"),
        }
    }
}
