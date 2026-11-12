//! Identifiers for widgets that participate in IME / focus / hit-test
//! routing. Phase 0 defined only `MainTerminal` since the UI had a
//! single interactive surface; Phase 3 expands this to the full
//! sidebar / carousel / project-list widget set introduced by the
//! mockup-based UI reset.

use crate::state::ids::{ProjectId, TerminalId};
use crate::state::modal::terminal_settings::SettingsTab;

/// Which concrete shell a `NewTerminalButton` widget spawns. Kept
/// separate from `state::shell_choice::ShellChoice` because the WSL
/// variant there carries a `String` distro name, which would make every
/// `NewTerminalButton` hit-test entry pay for a heap allocation on every
/// hover/click even though a `WidgetId` never needs the distro name.
// Variants constructed by later P3 tasks (sidebar new-terminal buttons).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NewTerminalShell {
    Ps5,
    Ps7,
    Wsl,
    LoginShell,
}

/// A widget within noriba's UI that can receive input events and
/// keyboard focus. Values are stable across the app's lifetime so
/// event streams can be tagged (`DispatchOp::WidgetImeComposition`
/// carries one). Compared for equality only — no ordering meaning.
// Most variants are constructed by later P3 tasks (widget-tree build,
// hit-test, dispatch); only `MainTerminal` is in use today.
//
// v0.4.8: `StartupCrashToast{Folder,Dismiss}Button` carry a `String`
// identity (`report_filename`), which is not `Copy` — `WidgetId` dropped
// its blanket `Copy` derive for this reason. Every other variant's
// payload is still `Copy`; callers that relied on implicit copies now
// need an explicit `.clone()`.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WidgetId {
    Sidebar,
    SidebarSettingsButton,
    /// v0.5.1: the `«` button at the bottom of the expanded sidebar's rail.
    SidebarCollapseButton,
    /// v0.5.1: the `»` button at the bottom of the collapsed rail.
    SidebarExpandButton,
    NewProjectButton,
    SidebarProject(ProjectId),
    TerminalListItem(TerminalId),
    Splitter,
    /// v0.5.0: the viewer splitter.
    ViewerSplitter,
    /// v0.5.0: the viewer page area (the WebView covers it).
    ViewerBody(TerminalId),
    /// v0.5.0: `Preview | Raw` segment (0 = Preview, 1 = Raw).
    ViewerModeSegment(TerminalId, u8),
    /// v0.5.0: `Quote | Plain` segment (0 = Quote, 1 = Plain).
    ViewerCopySegment(TerminalId, u8),
    ViewerClose(TerminalId),
    ProjectHeader,
    EditProjectButton(ProjectId),
    DeleteProjectButton(ProjectId),
    NewTerminalButton,
    PreviewCarousel,
    CarouselPrev,
    CarouselNext,
    PreviewCard(TerminalId),
    CloseTerminalButton(TerminalId),
    /// The main terminal canvas — the only IME-consuming widget
    /// carried over unchanged from Phase 0.
    MainTerminal,
    MainTerminalClose,
    /// #139: the header button that hides or shows the preview carousel.
    MainTerminalPreviews,
    /// #213: the `Reconnect` pill in a dead terminal's header.
    HeaderReconnectButton(TerminalId),
    /// #213: the `Close` pill in a dead terminal's header.
    HeaderCloseTerminalButton(TerminalId),
    /// v0.5.17: the `⌨ Type` button in a shared remote terminal's header.
    RemoteInputButton(TerminalId),
    /// v0.5.17: the reply panel's background (absorbs clicks between parts).
    RemoteInputPanel,
    /// v0.5.17: the remote reply panel's text field.
    RemoteInputField,
    /// v0.5.17: one of the reply panel's key buttons.
    RemoteInputKey(noriba_messaging::mirror::InputKey),
    /// v0.5.17: the reply panel's send button.
    RemoteInputSend,
    /// v0.5.17: the reply panel's close button.
    RemoteInputClose,
    /// Modal foundation (v0.3.3): the scrim behind an open modal, its
    /// text field, and its (at most two) action buttons. Only
    /// hit-testable while a modal is on top of `AppState::modal_stack`
    /// (Task 6) — see `widget_tree::draw::walk_and_draw`'s
    /// `modal_active` gating.
    ModalScrim,
    /// The modal panel background itself (v0.4.1 UX fix): a hit target
    /// pushed between the scrim and the modal's interactive children so
    /// clicks that land inside the panel but miss every control are
    /// absorbed instead of falling through to the scrim (which would
    /// otherwise close the modal for `scrim_close_ok` forms).
    ModalFrame,
    ModalTextField,
    ModalPasscodeField,
    ModalPrimaryButton,
    ModalSecondaryButton,
    ModalDestructiveButton,
    /// Task 7 (v0.3.6): one of the three shell-picker buttons in
    /// `ShellPickerModal`. 0=PS5, 1=PS7, 2=WSL. Kept as `u8` (not
    /// `NewTerminalShell`) to avoid a needless extra type — nothing here
    /// otherwise resolves the shell kind before dispatch does.
    ShellPickerButton(u8),
    /// Task 7 (v0.3.6): the Cancel button in `ShellPickerModal`. Maps to
    /// `WidgetAction::ModalCancel`, same as the existing modal cancel path.
    ShellPickerCancelButton,
    /// Settings modal (v0.5.3): one heading of the tab strip.
    TerminalSettingsTab(SettingsTab),
    /// Appearance tab (v0.5.3): the Light / Dark button for a mode.
    TerminalSettingsThemeMode(noriba_config::ThemeMode),
    /// Appearance tab (v0.5.3): the tile of a theme concept.
    TerminalSettingsThemeTile(noriba_config::ThemeConcept),
    /// Terminal Settings modal (v0.4.0): font search filter field.
    TerminalSettingsFontFilter,
    /// Terminal Settings modal (v0.4.0): font candidate list container.
    TerminalSettingsFontList,
    /// Terminal Settings modal (v0.4.0): font candidate list item at row index.
    TerminalSettingsFontItem(usize),
    /// Terminal Settings modal (v0.4.0): font candidate list scrollbar.
    TerminalSettingsFontScrollbar,
    /// Terminal Settings modal (v0.4.0): font size text input field.
    TerminalSettingsFontSizeField,
    /// Terminal Settings modal (v0.4.0): font size decrement stepper button.
    TerminalSettingsFontSizeMinus,
    /// Terminal Settings modal (v0.4.0): font size increment stepper button.
    TerminalSettingsFontSizePlus,
    /// Terminal Settings modal (v0.4.0): cursor style button (0: Block, 1: Underscore, 2: Bar).
    TerminalSettingsCursorStyle(u8),
    /// Terminal Settings modal (v0.4.0): cursor blink toggle button.
    TerminalSettingsCursorBlink,
    /// Terminal Settings modal (v0.4.0): color scheme candidate list container.
    TerminalSettingsColorSchemeList,
    /// Terminal Settings modal (v0.4.0): color scheme candidate list item at row index.
    TerminalSettingsColorSchemeItem(usize),
    /// Terminal Settings modal (v0.4.0): color scheme candidate list scrollbar.
    TerminalSettingsColorSchemeScrollbar,
    /// Terminal Settings modal (v0.4.0): WSL path translation toggle button.
    TerminalSettingsWslDrop,
    /// Terminal Settings modal (v0.4.4): Bell notification mode selector button.
    TerminalSettingsBellMode,
    /// Terminal Settings modal (v0.4.15): `[clipboard] copy_on_select` toggle.
    TerminalSettingsCopyOnSelect,
    /// Terminal Settings modal (v0.4.15): `[clipboard] right_click_paste` toggle.
    TerminalSettingsRightClickPaste,
    /// Terminal Settings modal (v0.5.2): [notification] os_notifications toggle.
    TerminalSettingsOsNotifications,
    /// Terminal Settings modal (v0.5.2): os_notifications_hide_body toggle.
    TerminalSettingsHideMessage,
    /// Terminal Settings modal (v0.5.0-mac.4): Option-as-Meta selector
    /// button (macOS bottom-left panel).
    TerminalSettingsOptionAsMeta,
    /// Terminal Settings modal (v0.4.0): cancel button.
    TerminalSettingsCancel,
    /// Terminal Settings modal (v0.4.0): save button.
    TerminalSettingsSave,
    /// Toast card notification (v0.4.2): clicking the card body selects the terminal.
    /// Carries `ToastKind` (v0.4.6) so dispatch/hit-test can tell which
    /// `AppState` stack (`toasts` vs `completion_toasts`) the entry lives in.
    ToastCard(TerminalId, ToastKind),
    /// Toast action button (v0.4.2): Reconnect, Delete, or Dismiss.
    /// Carries `ToastKind` (v0.4.6) — Reconnect/Delete are only legal for
    /// `ToastKind::Crash`; `widget_id_to_action` guards the rest.
    ToastAction(TerminalId, ToastKind, ToastActionKind),
    /// StartupCrash toast (v0.4.8): "Open reports folder" button.
    /// Identified by `report_filename` since a startup-crash toast has
    /// no `TerminalId` (the crash happened before any session existed).
    StartupCrashToastFolderButton {
        report_filename: String,
    },
    /// StartupCrash toast (v0.4.8): dismiss button.
    StartupCrashToastDismissButton {
        report_filename: String,
    },
    /// v0.5.19: dismiss button of a one-line notice toast (`ToastItem::Notice`).
    NoticeToastDismissButton {
        id: u64,
    },
}

/// Action kinds for toast notifications (v0.4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToastActionKind {
    Reconnect,
    Delete,
    Dismiss,
}

/// v0.4.6: which kind of toast a `ToastCard` / `ToastAction` refers to.
/// Determines which stack in `AppState` (`toasts` vs `completion_toasts`)
/// the entry lives in and which actions are legal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToastKind {
    Crash,
    Completion,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_terminal_equals_itself() {
        assert_eq!(WidgetId::MainTerminal, WidgetId::MainTerminal);
    }

    #[test]
    fn widget_id_is_clone() {
        // v0.4.8: `WidgetId` dropped `Copy` when `StartupCrashToast*Button`
        // added a `String` payload — regression-guards that it is still
        // at least `Clone` (usable via an explicit `.clone()`).
        let a = WidgetId::MainTerminal;
        let b = a.clone();
        let c = a.clone();
        assert_eq!(b, c);
    }

    #[test]
    fn payload_carrying_variant_is_clone() {
        // Regression guard: a `Copy` payload variant (e.g. `ProjectId`)
        // must also stay clonable via `WidgetId`'s (now `Clone`-only)
        // derive after the v0.4.8 `Copy` removal.
        let a = WidgetId::SidebarProject(ProjectId::new());
        let b = a.clone();
        let c = a.clone();
        assert_eq!(b, c);
    }

    #[test]
    fn string_payload_variant_is_clone() {
        // v0.4.8: the new `String`-carrying variants are the reason
        // `WidgetId` is no longer `Copy` — verify they're still `Clone`.
        let a = WidgetId::StartupCrashToastFolderButton {
            report_filename: "crash-x.json".into(),
        };
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn distinct_variants_are_not_equal() {
        assert_ne!(WidgetId::Sidebar, WidgetId::MainTerminal);
        assert_ne!(WidgetId::NewTerminalButton, WidgetId::Sidebar);
    }
}
