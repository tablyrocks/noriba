//! v0.5.3: the app theme (spec §5-§6).

use super::App;
use crate::state::modal::ModalForm;
use crate::state::modal::terminal_settings::TerminalSettingsState;

impl App {
    /// Test-only: apply `f` to the top modal's Settings state (no-op when
    /// the top modal is not Settings) and repaint.
    #[doc(hidden)]
    pub fn test_with_top_settings_state(&mut self, f: impl FnOnce(&mut TerminalSettingsState)) {
        if let Some(modal) = self.state.modal_stack.last_mut()
            && let ModalForm::TerminalSettings(state) = &mut modal.form
        {
            f(state);
        }
        self.invalidate();
    }
}
