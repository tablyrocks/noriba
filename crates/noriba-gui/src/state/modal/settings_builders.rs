//! Builders that seed the Settings modal from stored values (moved out of
//! `mod.rs` behaviour-neutrally to keep that file under the size guideline).

use super::{Modal, ModalForm};

impl Modal {
    /// Start the Terminal Settings Clipboard toggles from the stored
    /// `[clipboard]` values (v0.4.15). No-op for other forms.
    pub fn with_clipboard(mut self, clipboard: noriba_config::settings::ClipboardSettings) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.copy_on_select = clipboard.copy_on_select;
            state.right_click_paste = clipboard.right_click_paste;
        }
        self
    }

    /// Start the Web Browser tab's "Open links in" switch from the stored
    /// `[browser] open_links_in` (#169). No-op for other forms.
    pub fn with_open_links_in(mut self, open_links_in: noriba_config::OpenLinksIn) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.open_links_in = open_links_in;
        }
        self
    }

    /// Start the Terminal Settings OS notification buttons from the stored
    /// `[notification]` values and the platform's state (v0.5.2).
    pub fn with_os_notify(
        mut self,
        settings: &noriba_config::settings::NotificationSettings,
        hint: Option<&'static str>,
    ) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.os_notifications = settings.os_notifications;
            state.hide_message = settings.os_notifications_hide_body;
            state.os_notify_hint = hint;
        }
        self
    }

    /// Start the Appearance tab from the applied app theme (v0.5.3).
    pub fn with_appearance(mut self, theme: noriba_config::AppTheme) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.app_theme = theme;
        }
        self
    }

    /// Supply the OS dark mode state to the Terminal Settings modal (v0.5.37).
    pub fn with_os_apps_use_dark(mut self, os_apps_use_dark: bool) -> Self {
        if let ModalForm::TerminalSettings(state) = &mut self.form {
            state.os_apps_use_dark = os_apps_use_dark;
        }
        self
    }
}
