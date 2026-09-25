//! Pure Rust keyboard shortcut resolution (v0.3.6).
//!
//! Symmetric to `dispatch.rs`:
//!   - dispatch.rs : mouse click → WidgetAction
//!   - shortcut.rs : (vk, KeyMods)  → ShortcutAction
//!
//! Cycle actions (CycleProjectPrev / Next) are recognised here but the
//! actual cycling state (snapshot + current index + MRU commit on Ctrl
//! release) lives on the `Runner`. `App::dispatch_shortcut` treats those
//! two variants as unreachable — Runner intercepts them earlier in
//! `route_key`.

use noriba_gallery::primitives::KeyMods;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    // Terminal (Alt-modified)
    SelectTerminalByIndex(u8), // 1..=9
    FocusPrevTerminal,
    FocusNextTerminal,
    OpenShellPicker,
    CloseActiveTerminal,

    // Project (Ctrl+Shift-modified)
    CycleProjectPrev,
    CycleProjectNext,
    OpenNewProject,
    RenameActiveProject,
    DeleteActiveProject,

    // Settings (Ctrl-modified, v0.4.0)
    OpenTerminalSettings,
}

pub fn key_to_shortcut(vk: u32, mods: KeyMods) -> Option<ShortcutAction> {
    // Win32 virtual-key values. Inlined for the same reason as in
    // `state/modal.rs` — no shared VK module exists in the workspace.
    const VK_UP: u32 = 0x26;
    const VK_DOWN: u32 = 0x28;
    const VK_LEFT: u32 = 0x25;
    const VK_RIGHT: u32 = 0x27;
    const VK_0: u32 = 0x30;
    const VK_1: u32 = 0x31;
    const VK_9: u32 = 0x39;
    const VK_N: u32 = 0x4E;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;
    const VK_D: u32 = 0x44;
    const VK_OEM_COMMA: u32 = 0xBC;

    // Ctrl+Shift (Alt NOT held).
    if mods.ctrl && mods.shift && !mods.alt {
        return match vk {
            VK_1..=VK_9 => Some(ShortcutAction::SelectTerminalByIndex((vk - VK_0) as u8)),
            VK_UP => Some(ShortcutAction::CycleProjectPrev),
            VK_DOWN => Some(ShortcutAction::CycleProjectNext),
            VK_LEFT => Some(ShortcutAction::FocusPrevTerminal),
            VK_RIGHT => Some(ShortcutAction::FocusNextTerminal),
            VK_T => Some(ShortcutAction::OpenShellPicker),
            VK_W => Some(ShortcutAction::CloseActiveTerminal),
            VK_N => Some(ShortcutAction::OpenNewProject),
            VK_R => Some(ShortcutAction::RenameActiveProject),
            VK_D => Some(ShortcutAction::DeleteActiveProject),
            _ => None,
        };
    }
    // Ctrl-only (Ctrl+X where Alt and Shift are NOT held).
    if mods.ctrl && !mods.alt && !mods.shift {
        return match vk {
            VK_OEM_COMMA => Some(ShortcutAction::OpenTerminalSettings),
            _ => None,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Win32 virtual-key values used by the shortcut table. `noriba-gui/src/input.rs`
    // and `state/modal.rs` both inline these instead of pulling them from
    // the `windows` crate; follow that precedent so this module stays
    // `#[cfg]`-gate free.
    const VK_LEFT: u32 = 0x25;
    const VK_RIGHT: u32 = 0x27;
    const VK_UP: u32 = 0x26;
    const VK_DOWN: u32 = 0x28;
    const VK_DELETE: u32 = 0x2E;
    const VK_0: u32 = 0x30;
    const VK_1: u32 = 0x31;
    const VK_9: u32 = 0x39;
    const VK_N: u32 = 0x4E;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;
    const VK_D: u32 = 0x44;
    const VK_B: u32 = 0x42;
    const VK_F: u32 = 0x46;
    const VK_A: u32 = 0x41;

    fn alt() -> KeyMods {
        KeyMods {
            shift: false,
            ctrl: false,
            alt: true,
        }
    }
    fn ctrl_shift() -> KeyMods {
        KeyMods {
            shift: true,
            ctrl: true,
            alt: false,
        }
    }

    #[test]
    fn ctrl_shift_letters_map_to_project_ops() {
        assert_eq!(
            key_to_shortcut(VK_T, ctrl_shift()),
            Some(ShortcutAction::OpenShellPicker)
        );
        assert_eq!(
            key_to_shortcut(VK_W, ctrl_shift()),
            Some(ShortcutAction::CloseActiveTerminal)
        );
        assert_eq!(
            key_to_shortcut(VK_N, ctrl_shift()),
            Some(ShortcutAction::OpenNewProject)
        );
        assert_eq!(
            key_to_shortcut(VK_R, ctrl_shift()),
            Some(ShortcutAction::RenameActiveProject)
        );
        // VK_D moved to its own `ctrl_shift_d_maps_to_delete_project` test
        // (Task 1). VK_DELETE was retired in favor of Ctrl+Shift+D under
        // the letter-normalization principle (spec §2.3).
    }

    #[test]
    fn ctrl_shift_1_maps_to_select_terminal_1() {
        assert_eq!(
            key_to_shortcut(VK_1, ctrl_shift()),
            Some(ShortcutAction::SelectTerminalByIndex(1))
        );
    }

    #[test]
    fn ctrl_shift_9_maps_to_select_terminal_9() {
        assert_eq!(
            key_to_shortcut(VK_9, ctrl_shift()),
            Some(ShortcutAction::SelectTerminalByIndex(9))
        );
    }

    #[test]
    fn ctrl_shift_0_returns_none() {
        // Review Focus: VK_0 is NOT a terminal binding. `Alt+1..9` mapped
        // digits 1–9 only; the new `Ctrl+Shift+1..9` must preserve that
        // invariant so `SelectTerminalByIndex(0)` never fires (0 is out of
        // range for the 1-indexed `App::select_terminal_by_index`).
        assert_eq!(key_to_shortcut(VK_0, ctrl_shift()), None);
    }

    #[test]
    fn ctrl_shift_up_maps_to_cycle_project_prev() {
        // Review Focus: direction must be Prev = ↑ (a swap with Next would
        // be silent — only manual QA would catch it, so pin it here).
        assert_eq!(
            key_to_shortcut(VK_UP, ctrl_shift()),
            Some(ShortcutAction::CycleProjectPrev)
        );
    }

    #[test]
    fn ctrl_shift_down_maps_to_cycle_project_next() {
        assert_eq!(
            key_to_shortcut(VK_DOWN, ctrl_shift()),
            Some(ShortcutAction::CycleProjectNext)
        );
    }

    #[test]
    fn ctrl_shift_d_maps_to_delete_project() {
        assert_eq!(
            key_to_shortcut(VK_D, ctrl_shift()),
            Some(ShortcutAction::DeleteActiveProject)
        );
    }

    #[test]
    fn alt_combos_return_none_after_alt_group_removal() {
        // v0.4.10: the entire Alt-only case block was removed to release
        // Alt back to the PTY (shell Alt+B/F/D/. become usable). This test
        // guards against a future refactor accidentally reintroducing any
        // Alt handling (Alt-only, Ctrl+Alt, or Shift+Alt).
        let alt_only = KeyMods {
            shift: false,
            ctrl: false,
            alt: true,
        };
        assert_eq!(key_to_shortcut(VK_1, alt_only), None);
        let ctrl_alt = KeyMods {
            shift: false,
            ctrl: true,
            alt: true,
        };
        assert_eq!(key_to_shortcut(VK_1, ctrl_alt), None);
        let shift_alt = KeyMods {
            shift: true,
            ctrl: false,
            alt: true,
        };
        assert_eq!(key_to_shortcut(VK_1, shift_alt), None);
    }

    #[test]
    fn ctrl_only_arrow_returns_none_so_shell_word_navigation_is_preserved() {
        let ctrl_only = KeyMods {
            shift: false,
            ctrl: true,
            alt: false,
        };
        assert_eq!(key_to_shortcut(VK_LEFT, ctrl_only), None);
        assert_eq!(key_to_shortcut(VK_RIGHT, ctrl_only), None);
    }

    #[test]
    fn plain_letter_a_returns_none() {
        assert_eq!(key_to_shortcut(VK_A, KeyMods::default()), None);
    }

    #[test]
    fn alt_a_returns_none() {
        // Alt was released to the PTY in v0.4.10 (spec §2.5). This test
        // was originally a guard for the Alt-only case block excluding
        // unmapped letters; it now serves as a broader regression guard
        // that no letter (nor any key) is bound under Alt.
        assert_eq!(key_to_shortcut(VK_A, alt()), None);
    }

    #[test]
    fn ctrl_comma_maps_to_open_terminal_settings() {
        const VK_OEM_COMMA: u32 = 0xBC;
        let ctrl_only = KeyMods {
            shift: false,
            ctrl: true,
            alt: false,
        };
        assert_eq!(
            key_to_shortcut(VK_OEM_COMMA, ctrl_only),
            Some(ShortcutAction::OpenTerminalSettings)
        );
    }

    #[test]
    fn alt_digits_return_none_after_migration_to_ctrl_shift() {
        // Review Focus: Alt+1..9 was `SelectTerminalByIndex(1..9)` in
        // v0.3.6-v0.4.9. v0.4.10 moved these to Ctrl+Shift+1..9 and
        // released Alt to the PTY. This test locks in the release.
        for vk in VK_1..=VK_9 {
            assert_eq!(
                key_to_shortcut(vk, alt()),
                None,
                "Alt+{:?} must return None",
                vk
            );
        }
    }

    #[test]
    fn alt_arrows_return_none_after_migration_to_ctrl_shift() {
        // Review Focus: Alt+←/→ was FocusPrev/NextTerminal in
        // v0.3.6-v0.4.9. v0.4.10 moved these to Ctrl+Shift+←/→.
        assert_eq!(key_to_shortcut(VK_LEFT, alt()), None);
        assert_eq!(key_to_shortcut(VK_RIGHT, alt()), None);
    }

    #[test]
    fn alt_readline_letters_return_none_for_pty_passthrough() {
        // Review Focus: `bash`/`zsh`/`PSReadLine` bind Alt+B (backward-word),
        // Alt+F (forward-word), and Alt+D (kill-word) among others. v0.4.10
        // MUST NOT intercept these — they belong to the PTY. This test
        // guards against a future refactor accidentally re-mapping Alt+B
        // or Alt+F or Alt+D on the noriba side.
        assert_eq!(key_to_shortcut(VK_B, alt()), None);
        assert_eq!(key_to_shortcut(VK_F, alt()), None);
        assert_eq!(key_to_shortcut(VK_D, alt()), None);
    }

    #[test]
    fn ctrl_shift_arrows_no_longer_cycle_project() {
        // Task 2 removes the CycleProject binding from Ctrl+Shift+←/→.
        // Task 3 adds FocusPrev/NextTerminal to the same keys. This test
        // exercises the intermediate state (bindings removed but new
        // terminal bindings not yet added) and will be superseded by
        // Task 3's `ctrl_shift_left_right_map_to_focus_prev_next_terminal`
        // which asserts the new behavior. Keep both tests for clarity.
        //
        // After Task 3 lands, these assertions become
        // `Some(FocusPrevTerminal)` / `Some(FocusNextTerminal)`.
        let result_left = key_to_shortcut(VK_LEFT, ctrl_shift());
        let result_right = key_to_shortcut(VK_RIGHT, ctrl_shift());
        assert_ne!(
            result_left,
            Some(ShortcutAction::CycleProjectPrev),
            "Ctrl+Shift+← must no longer cycle project (moved to ↑)"
        );
        assert_ne!(
            result_right,
            Some(ShortcutAction::CycleProjectNext),
            "Ctrl+Shift+→ must no longer cycle project (moved to ↓)"
        );
    }

    #[test]
    fn ctrl_shift_delete_returns_none_after_normalization_to_d() {
        // v0.4.10 moved DeleteActiveProject from Ctrl+Shift+Delete to
        // Ctrl+Shift+D (letter three-way symmetry with N/R/D, spec §2.3).
        assert_eq!(key_to_shortcut(VK_DELETE, ctrl_shift()), None);
    }

    #[test]
    fn ctrl_shift_left_maps_to_focus_prev_terminal() {
        // Spatial mnemonic: horizontal (←/→) = terminal (spec §2.3).
        assert_eq!(
            key_to_shortcut(VK_LEFT, ctrl_shift()),
            Some(ShortcutAction::FocusPrevTerminal)
        );
    }

    #[test]
    fn ctrl_shift_right_maps_to_focus_next_terminal() {
        assert_eq!(
            key_to_shortcut(VK_RIGHT, ctrl_shift()),
            Some(ShortcutAction::FocusNextTerminal)
        );
    }
}
