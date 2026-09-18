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
    const VK_LEFT: u32 = 0x25;
    const VK_RIGHT: u32 = 0x27;
    const VK_DELETE: u32 = 0x2E;
    const VK_0: u32 = 0x30;
    const VK_1: u32 = 0x31;
    const VK_9: u32 = 0x39;
    const VK_N: u32 = 0x4E;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;
    const VK_OEM_COMMA: u32 = 0xBC;

    // Alt-only (Alt+X where Ctrl and Shift are NOT held).
    if mods.alt && !mods.ctrl && !mods.shift {
        return match vk {
            VK_1..=VK_9 => Some(ShortcutAction::SelectTerminalByIndex((vk - VK_0) as u8)),
            VK_LEFT => Some(ShortcutAction::FocusPrevTerminal),
            VK_RIGHT => Some(ShortcutAction::FocusNextTerminal),
            _ => None,
        };
    }
    // Ctrl+Shift (Alt NOT held).
    if mods.ctrl && mods.shift && !mods.alt {
        return match vk {
            VK_LEFT => Some(ShortcutAction::CycleProjectPrev),
            VK_RIGHT => Some(ShortcutAction::CycleProjectNext),
            VK_T => Some(ShortcutAction::OpenShellPicker),
            VK_W => Some(ShortcutAction::CloseActiveTerminal),
            VK_N => Some(ShortcutAction::OpenNewProject),
            VK_R => Some(ShortcutAction::RenameActiveProject),
            VK_DELETE => Some(ShortcutAction::DeleteActiveProject),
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
    const VK_DELETE: u32 = 0x2E;
    const VK_1: u32 = 0x31;
    const VK_9: u32 = 0x39;
    const VK_N: u32 = 0x4E;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;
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
    fn alt_1_maps_to_select_terminal_1() {
        assert_eq!(
            key_to_shortcut(VK_1, alt()),
            Some(ShortcutAction::SelectTerminalByIndex(1))
        );
    }

    #[test]
    fn alt_9_maps_to_select_terminal_9() {
        assert_eq!(
            key_to_shortcut(VK_9, alt()),
            Some(ShortcutAction::SelectTerminalByIndex(9))
        );
    }

    #[test]
    fn alt_left_and_right_map_to_focus_prev_next_terminal() {
        assert_eq!(
            key_to_shortcut(VK_LEFT, alt()),
            Some(ShortcutAction::FocusPrevTerminal)
        );
        assert_eq!(
            key_to_shortcut(VK_RIGHT, alt()),
            Some(ShortcutAction::FocusNextTerminal)
        );
    }

    #[test]
    fn ctrl_shift_arrows_map_to_cycle_project() {
        assert_eq!(
            key_to_shortcut(VK_LEFT, ctrl_shift()),
            Some(ShortcutAction::CycleProjectPrev)
        );
        assert_eq!(
            key_to_shortcut(VK_RIGHT, ctrl_shift()),
            Some(ShortcutAction::CycleProjectNext)
        );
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
        assert_eq!(
            key_to_shortcut(VK_DELETE, ctrl_shift()),
            Some(ShortcutAction::DeleteActiveProject)
        );
    }

    #[test]
    fn alt_with_ctrl_or_shift_does_not_match_alt_shortcuts() {
        // Ctrl+Alt+1 must NOT hit SelectTerminalByIndex — that combo could
        // clash with future user configs, and the Alt-modified table is
        // Alt-only by spec.
        let mods = KeyMods {
            shift: false,
            ctrl: true,
            alt: true,
        };
        assert_eq!(key_to_shortcut(VK_1, mods), None);
        let mods = KeyMods {
            shift: true,
            ctrl: false,
            alt: true,
        };
        assert_eq!(key_to_shortcut(VK_1, mods), None);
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
}
