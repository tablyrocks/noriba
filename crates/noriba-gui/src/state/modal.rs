//! Modal state machine (spec §3.5): a stack of `Modal`s that gate all
//! foreground input; each carries its own form, animation, and
//! post-close on_complete.

use std::time::{Duration, Instant};

use noriba_gallery::primitives::{Rect, TextField};

use crate::state::ids::{ProjectId, TerminalId};
use crate::widget_id::WidgetId;

/// What a `ModalAnimation::Closing`'s `on_complete` closure runs against.
///
/// The natural type here would be the application root `App`, but `App`
/// lives in `crates/noriba-gui/src/app.rs`, which is only compiled into
/// the `noriba` *binary* target (pulled in via `main.rs`'s `mod app;`,
/// alongside bin-only siblings `window.rs` / `wheel.rs` that `app.rs`
/// itself depends on) — it is not part of the `noriba_gui` *library*
/// target that this module belongs to. Routing through a trait here
/// avoids dragging that whole bin-only module tree into the library.
/// Task 10's animation driver has `App` implement this trait and invoke
/// `on_complete(&mut self)` once the closing animation finishes.
pub trait ModalHost {}

/// Closure run once a `ModalAnimation::Closing` finishes (Task 10's driver).
pub type ModalOnComplete = Box<dyn FnOnce(&mut dyn ModalHost) + Send>;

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
        Self {
            form: ModalForm::NewProject {
                text_field: TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), ""),
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn rename_project(pid: ProjectId, current_name: &str) -> Self {
        Self {
            form: ModalForm::RenameProject {
                pid,
                text_field: TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), current_name),
            },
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

    pub fn text_field_mut(&mut self) -> Option<&mut TextField> {
        match &mut self.form {
            ModalForm::NewProject { text_field } | ModalForm::RenameProject { text_field, .. } => {
                Some(text_field)
            }
            _ => None,
        }
    }

    pub fn initial_focus(&self) -> WidgetId {
        match self.form {
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. } => {
                WidgetId::ModalTextField
            }
            _ => WidgetId::ModalSecondaryButton,
        }
    }

    pub fn scrim_opacity(&self) -> f32 {
        self.animation.alpha()
    }
}
