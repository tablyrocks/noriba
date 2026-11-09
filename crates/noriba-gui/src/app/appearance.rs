//! v0.5.3: the app theme (spec §5-§6).

use noriba_config::settings::TerminalSettings;
use noriba_config::{AppTheme, ConcreteThemeMode, ThemeMode};
use noriba_gallery::tokens::Palette;

use super::App;
use crate::state::modal::ModalForm;
use crate::state::modal::terminal_settings::TerminalSettingsState;

impl App {
    /// Whether OS applications currently use dark mode.
    pub fn os_apps_use_dark(&self) -> bool {
        self.os_apps_use_dark
    }

    /// The only way the app theme changes (spec §6.1): swap the palette,
    /// re-bake the shadows it tints, match the title bar and repaint
    /// everything, including the toast overlay's kept frame.
    pub(crate) fn apply_theme(&mut self, theme: AppTheme) {
        let concrete = theme.mode.resolve(self.os_apps_use_dark);
        self.palette = Palette::for_concrete_theme(theme.concept, concrete);
        self.rebake_shadows();
        self.bump_render_epoch();
        self.overlay_drawn = None;
        self.window()
            .set_dark_chrome(concrete == ConcreteThemeMode::Dark);
        self.invalidate();
    }

    /// OS light / dark appearance changed (spec §2.3).
    pub fn on_os_theme_changed(&mut self, is_dark: bool) {
        if self.os_apps_use_dark == is_dark {
            return;
        }
        self.os_apps_use_dark = is_dark;
        for modal in &mut self.state.modal_stack {
            if let ModalForm::TerminalSettings(state) = &mut modal.form {
                state.os_apps_use_dark = is_dark;
            }
        }
        if self.settings.appearance.mode == ThemeMode::System {
            self.apply_theme(self.settings.appearance.app_theme());
        } else if !self.state.modal_stack.is_empty() {
            self.invalidate();
        }
    }

    /// Save (spec §6.2): store and apply the theme edited in Settings when
    /// it differs from the current one; `None` when there was no Settings
    /// modal to read it from.
    pub(crate) fn commit_app_theme(&mut self, theme: Option<AppTheme>) {
        if let Some(theme) = theme
            && theme != self.settings.appearance.app_theme()
        {
            self.settings.appearance.theme = theme.concept;
            self.settings.appearance.mode = theme.mode;
            self.apply_theme(theme);
        }
    }

    /// Bake the elevation shadows with the current palette (DPI change,
    /// theme change; boot bakes in `from_parts`).
    pub(crate) fn rebake_shadows(&mut self) {
        match crate::shadows::bake_all(&mut self.backend, &self.palette) {
            Ok(shadows) => {
                self.shadows = shadows;
                self.shadow_bakes += 1;
            }
            Err(e) => tracing::warn!(error = %e, "shadow rebake failed; keeping prior bake"),
        }
    }

    #[doc(hidden)]
    pub fn test_palette(&self) -> Palette {
        self.palette
    }

    /// Test-only: shadow re-bakes since construction (the boot bake is
    /// not counted).
    #[doc(hidden)]
    pub fn test_shadow_bakes(&self) -> u32 {
        self.shadow_bakes
    }

    #[doc(hidden)]
    pub fn apply_theme_for_test(&mut self, theme: AppTheme) {
        self.apply_theme(theme);
    }

    /// Test-only: what Save would commit from the top Settings modal.
    /// Panics when the top modal is not Settings.
    #[doc(hidden)]
    pub fn test_top_settings_to_settings(&self) -> (TerminalSettings, bool) {
        match self.state.modal_stack.last().map(|m| &m.form) {
            Some(ModalForm::TerminalSettings(state)) => state.to_settings(),
            _ => panic!("the top modal is not Settings"),
        }
    }

    /// Test-only: create the toast overlay as the viewer would; `false`
    /// when the platform cannot make one.
    #[doc(hidden)]
    pub fn test_attach_overlay(&mut self) -> bool {
        let overlay = self.create_overlay();
        let attached = overlay.is_some();
        self.set_overlay(overlay);
        attached
    }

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
