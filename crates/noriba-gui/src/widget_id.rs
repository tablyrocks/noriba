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
// `WidgetId` is `Clone` only (not `Copy`): callers copy it with an
// explicit `.clone()`.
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
    /// #375: the warning mark after the panel heading of the project; a click opens its Edit project modal.
    SidebarHeadingAttention(ProjectId),
    TerminalListItem(TerminalId),
    /// #298: the body of row `index` of the list pane, for list revision `rev`.
    SidebarListRow(u64, u16),
    /// #298: the insert button of that row.
    SidebarListInsert(u64, u16),
    /// #298: the list pane's close button.
    SidebarListClose(u64),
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
    /// #169: the browser header's back / forward / reload-or-stop buttons.
    BrowserBack(TerminalId),
    BrowserForward(TerminalId),
    BrowserReloadStop(TerminalId),
    /// #169: the URL field (a click copies the URL).
    BrowserUrl(TerminalId),
    /// #169: `↗`, open the page in the OS browser (after a confirmation).
    BrowserOpenExternal(TerminalId),
    BrowserClose(TerminalId),
    /// #169: the page area (the web view covers it).
    BrowserBody(TerminalId),
    /// #169: the notice strip's action (`Show in folder`) and its close.
    BrowserNoticeAction(TerminalId),
    BrowserNoticeClose(TerminalId),
    /// #169: the `Reload` button under `Page crashed` in the body.
    BrowserBodyAction(TerminalId),
    /// #169: one segment of the `[file | web]` switch.
    PaneSwitch(TerminalId, crate::browser::pane::PaneFront),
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
    /// #438: the header's `Deliver` pill while deliveries are held.
    HeaderDeliverButton(TerminalId),
    /// #438: the hourglass beside it (tooltip only, no action).
    HeaderHeldIcon(TerminalId),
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
    /// The project dialog's "Generate" button beside the passcode field (#357).
    ModalGeneratePasscode,
    ModalPrimaryButton,
    ModalSecondaryButton,
    ModalDestructiveButton,
    /// #169: "Stop dialogs" on a page dialog, an addition to its buttons.
    ModalStopButton,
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
    /// Web Browser tab (#169): one choice of the "Open links in" switch.
    TerminalSettingsOpenLinksIn(noriba_config::OpenLinksIn),
    /// Web Browser tab (#169): the "Clear browser data" button.
    TerminalSettingsClearBrowserData,
    /// Terminal Settings modal (v0.5.2): [notification] os_notifications toggle.
    TerminalSettingsOsNotifications,
    /// Terminal Settings modal (v0.5.2): os_notifications_hide_body toggle.
    TerminalSettingsHideMessage,
    /// Terminal Settings modal (v0.5.0-mac.4): Option-as-Meta selector
    /// button (macOS bottom-left panel).
    TerminalSettingsOptionAsMeta,
    /// Network tab (#375): the peer list frame.
    ModalNetworkPeerList,
    /// Network tab (#375): the body of the peer row at this absolute index (a click selects it).
    ModalNetworkPeerRow(u8),
    /// Network tab (#375): the remove (✕) button of the peer row at this index.
    ModalNetworkPeerRemove(u8),
    /// Network tab (#375): the host name / IPv4 field.
    ModalNetworkPeerField,
    /// Network tab (#375): the Add button.
    ModalNetworkPeerAdd,
    /// Network tab (#375): the lookup port field.
    ModalNetworkLookupPort,
    /// Network tab (#375): the peer list's scrollbar track and thumb (shown when the list scrolls).
    ModalNetworkScrollbar,
    /// Edit project modal (#375): the "Other PCs" list frame.
    ModalProjectPeerList,
    /// Edit project modal (#375): the body of the list row at this absolute index (a click selects it).
    ModalProjectPeerRow(u8),
    /// Edit project modal (#375): the list's scrollbar track and thumb (shown when the list scrolls).
    ModalProjectPeerScrollbar,
    /// Terminal Settings modal (v0.4.0): cancel button.
    TerminalSettingsCancel,
    /// Terminal Settings modal (v0.4.0): save button.
    TerminalSettingsSave,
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
        // Regression guard: `WidgetId` is `Clone` (usable via an explicit
        // `.clone()`).
        let a = WidgetId::MainTerminal;
        let b = a.clone();
        let c = a.clone();
        assert_eq!(b, c);
    }

    #[test]
    fn payload_carrying_variant_is_clone() {
        // Regression guard: a `Copy` payload variant (e.g. `ProjectId`)
        // must also stay clonable via `WidgetId`'s `Clone` derive.
        let a = WidgetId::SidebarProject(ProjectId::new());
        let b = a.clone();
        let c = a.clone();
        assert_eq!(b, c);
    }

    #[test]
    fn distinct_variants_are_not_equal() {
        assert_ne!(WidgetId::Sidebar, WidgetId::MainTerminal);
        assert_ne!(WidgetId::NewTerminalButton, WidgetId::Sidebar);
    }
}
