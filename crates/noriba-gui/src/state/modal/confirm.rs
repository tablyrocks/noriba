//! Confirm-modal constructors (CloseTerminal / ExitApp), split out of
//! `modal/mod.rs`.

use super::*;

impl Modal {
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
}
