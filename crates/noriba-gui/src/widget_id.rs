//! Identifiers for widgets that participate in IME / focus / hit-test
//! routing. Phase 0 defined only `MainTerminal` since the UI had a
//! single interactive surface; Phase 3 expands this to the full
//! sidebar / carousel / project-list widget set introduced by the
//! mockup-based UI reset.

use crate::state::ids::{ProjectId, TerminalId};

/// Which concrete shell a `NewTerminalButton` widget spawns. Kept
/// separate from `state::shell_choice::ShellChoice` because the WSL
/// variant there carries a `String` distro name and so isn't `Copy` —
/// `WidgetId` needs every payload to be `Copy` to stay `Copy` itself.
// Variants constructed by later P3 tasks (sidebar new-terminal buttons).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NewTerminalShell {
    Ps5,
    Ps7,
    Wsl,
}

/// A widget within noriba's UI that can receive input events and
/// keyboard focus. Values are stable across the app's lifetime so
/// event streams can be tagged (`DispatchOp::WidgetImeComposition`
/// carries one). Compared for equality only — no ordering meaning.
// Most variants are constructed by later P3 tasks (widget-tree build,
// hit-test, dispatch); only `MainTerminal` is in use today.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    Sidebar,
    SidebarHeader,
    SidebarSettingsButton,
    NewProjectButton,
    SidebarProject(ProjectId),
    SidebarProjectChevron(ProjectId),
    TerminalListItem(TerminalId),
    Splitter,
    ProjectHeader,
    EditProjectButton(ProjectId),
    DeleteProjectButton(ProjectId),
    NewTerminalButton(NewTerminalShell),
    PreviewCarousel,
    CarouselPrev,
    CarouselNext,
    PreviewCard(TerminalId),
    CloseTerminalButton(TerminalId),
    /// The main terminal canvas — the only IME-consuming widget
    /// carried over unchanged from Phase 0.
    MainTerminal,
    MainTerminalClose,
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
    ModalPrimaryButton,
    ModalSecondaryButton,
    ModalDestructiveButton,
    /// Task 7 (v0.3.6): one of the three shell-picker buttons in
    /// `ShellPickerModal`. 0=PS5, 1=PS7, 2=WSL. Kept as `u8` (not
    /// `NewTerminalShell`) so `WidgetId` stays `Copy` — Visitor pattern
    /// in `hit_test.rs` and `widget_tree` depends on that.
    ShellPickerButton(u8),
    /// Task 7 (v0.3.6): the Cancel button in `ShellPickerModal`. Maps to
    /// `WidgetAction::ModalCancel`, same as the existing modal cancel path.
    ShellPickerCancelButton,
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
    fn widget_id_is_copy() {
        // Compile-time check via mem::swap on a Copy value — this
        // regression-guards against accidentally making WidgetId non-Copy.
        let a = WidgetId::MainTerminal;
        let _b = a;
        let _c = a; // Still usable after being copied
    }

    #[test]
    fn payload_carrying_variant_is_copy() {
        // Regression guard: a payload-carrying variant must also stay
        // Copy, which in turn requires every payload newtype (ProjectId,
        // TerminalId) to be Copy.
        let a = WidgetId::SidebarProject(ProjectId::new());
        let _b = a;
        let _c = a; // Still usable after being copied
    }

    #[test]
    fn distinct_variants_are_not_equal() {
        assert_ne!(WidgetId::Sidebar, WidgetId::MainTerminal);
        assert_ne!(
            WidgetId::NewTerminalButton(NewTerminalShell::Ps5),
            WidgetId::NewTerminalButton(NewTerminalShell::Wsl)
        );
    }
}
