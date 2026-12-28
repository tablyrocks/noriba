//! Pure Rust keyboard shortcut resolution (v0.3.6, revised for v0.4.10,
//! per-platform schemes for v0.5.0-mac.4).
//!
//! Symmetric to `dispatch.rs`:
//!   - dispatch.rs : mouse click → WidgetAction
//!   - shortcut.rs : (vk, KeyMods, ShortcutScheme) → ShortcutAction
//!
//! One action set, two tables (spec §1-2, Q3): `ShortcutScheme::Windows`
//! binds `Ctrl+Shift+X` plus `Ctrl+,`; `ShortcutScheme::Mac` mirrors it 1:1
//! as `Cmd+X` plus `Cmd+,` and leaves `Ctrl+Shift+X` to the PTY. Only
//! `ShortcutScheme::current()` depends on the build target, so both tables
//! (and the reverse lookup the macOS menu uses) are tested on every OS.
//!
//! Cycle actions (CycleProjectPrev / Next) are recognised here but the
//! cycling state (snapshot + current index + MRU commit on release of the
//! scheme's primary modifier) lives on `InputRouter`. `App::dispatch_shortcut`
//! treats those two variants as unreachable.
//!
//! `Cmd+Q` is deliberately not an action: the router leaves it unconsumed
//! so AppKit's Quit menu item handles it (spec §2-3).

use noriba_gallery::primitives::KeyMods;

// Win32 virtual-key values. Inlined for the same reason as in
// `state/modal/mod.rs` — no shared VK module exists in the workspace.
const VK_CONTROL: u32 = 0x11;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_0: u32 = 0x30;
const VK_1: u32 = 0x31;
const VK_9: u32 = 0x39;
const VK_B: u32 = 0x42;
const VK_C: u32 = 0x43;
const VK_D: u32 = 0x44;
const VK_E: u32 = 0x45;
const VK_J: u32 = 0x4A;
const VK_N: u32 = 0x4E;
const VK_P: u32 = 0x50;
const VK_R: u32 = 0x52;
const VK_S: u32 = 0x53;
const VK_T: u32 = 0x54;
const VK_V: u32 = 0x56;
const VK_W: u32 = 0x57;
/// Left Windows key. The macOS adapter reports a Command release as this
/// VK (`flagsChanged:`), the closest Win32 counterpart of ⌘.
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_OEM_COMMA: u32 = 0xBC;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    // Terminal (Windows: Ctrl+Shift, Mac: Cmd)
    SelectTerminalByIndex(u8), // 1..=9
    FocusPrevTerminal,
    FocusNextTerminal,
    JumpToNextWaiting, // v0.4.23
    ToggleViewerFocus, // v0.5.0: move focus between the terminal and the viewer page
    OpenShellPicker,
    CloseActiveTerminal,

    // Project (Windows: Ctrl+Shift, Mac: Cmd)
    CycleProjectPrev,
    CycleProjectNext,
    OpenNewProject,
    RenameActiveProject,
    DeleteActiveProject,

    // View (Windows: Ctrl+Shift, Mac: Cmd; v0.5.1)
    ToggleSidebar,
    // #139: hide / show the preview carousel of the active project.
    TogglePreviews,

    /// #446 prototype: pin the selected text.
    PinSelection,

    // Settings (Windows: Ctrl, Mac: Cmd; v0.4.0)
    OpenTerminalSettings,
}

/// Every `ShortcutAction` the tables can produce, in menu order. Iterated by
/// the round-trip test and available to the macOS menu builder.
pub const SHORTCUT_ACTIONS: [ShortcutAction; 24] = [
    ShortcutAction::SelectTerminalByIndex(1),
    ShortcutAction::SelectTerminalByIndex(2),
    ShortcutAction::SelectTerminalByIndex(3),
    ShortcutAction::SelectTerminalByIndex(4),
    ShortcutAction::SelectTerminalByIndex(5),
    ShortcutAction::SelectTerminalByIndex(6),
    ShortcutAction::SelectTerminalByIndex(7),
    ShortcutAction::SelectTerminalByIndex(8),
    ShortcutAction::SelectTerminalByIndex(9),
    ShortcutAction::FocusPrevTerminal,
    ShortcutAction::FocusNextTerminal,
    ShortcutAction::JumpToNextWaiting,
    ShortcutAction::ToggleViewerFocus,
    ShortcutAction::OpenShellPicker,
    ShortcutAction::CloseActiveTerminal,
    ShortcutAction::CycleProjectPrev,
    ShortcutAction::CycleProjectNext,
    ShortcutAction::OpenNewProject,
    ShortcutAction::RenameActiveProject,
    ShortcutAction::DeleteActiveProject,
    ShortcutAction::ToggleSidebar,
    ShortcutAction::TogglePreviews,
    ShortcutAction::PinSelection,
    ShortcutAction::OpenTerminalSettings,
];

/// Which platform's shortcut table applies (spec §1-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutScheme {
    Windows,
    Mac,
}

impl ShortcutScheme {
    /// The scheme of the running build: the only target-dependent piece of
    /// the shortcut tables.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Windows
        }
    }

    /// Whether the scheme's primary modifier (Windows Ctrl, Mac Cmd) is held.
    /// Used for the modal text-field A/C/V/X editing chords.
    pub fn primary_held(self, mods: KeyMods) -> bool {
        match self {
            Self::Windows => mods.ctrl,
            Self::Mac => mods.cmd,
        }
    }

    /// The VK a platform adapter reports when the primary modifier is
    /// released: Windows `VK_CONTROL`, Mac `VK_LWIN` (Command sentinel).
    pub fn primary_release_vk(self) -> u32 {
        match self {
            Self::Windows => VK_CONTROL,
            Self::Mac => VK_LWIN,
        }
    }

    /// Whether a key-up `vk` releases the primary modifier (commits a
    /// project cycle). Windows also accepts the side-specific VKs its
    /// `WM_KEYUP` can carry.
    pub fn is_primary_release(self, vk: u32) -> bool {
        match self {
            Self::Windows => matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL),
            Self::Mac => matches!(vk, VK_LWIN | VK_RWIN),
        }
    }
}

/// A key + modifier combination that triggers an action (menu display).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEquivalent {
    pub vk: u32,
    pub mods: KeyMods,
}

pub fn key_to_shortcut(vk: u32, mods: KeyMods, scheme: ShortcutScheme) -> Option<ShortcutAction> {
    match scheme {
        ShortcutScheme::Windows => {
            // Ctrl+Shift (Alt NOT held). `cmd` is never set on Windows and
            // is deliberately not inspected, so this table is exactly the
            // v0.4.10 one.
            if mods.ctrl && mods.shift && !mods.alt {
                return group_action(vk);
            }
            // Ctrl-only (Ctrl+X where Alt and Shift are NOT held).
            if mods.ctrl && !mods.alt && !mods.shift {
                return solo_action(vk);
            }
            None
        }
        ShortcutScheme::Mac => {
            // Cmd alone: Ctrl+Shift+X belongs to the PTY on the Mac (Q3).
            if mods.cmd && !mods.ctrl && !mods.alt && !mods.shift {
                return group_action(vk).or_else(|| solo_action(vk));
            }
            None
        }
    }
}

/// The Ctrl+Shift (Windows) / Cmd (Mac) group.
fn group_action(vk: u32) -> Option<ShortcutAction> {
    match vk {
        VK_1..=VK_9 => Some(ShortcutAction::SelectTerminalByIndex((vk - VK_0) as u8)),
        VK_UP => Some(ShortcutAction::CycleProjectPrev),
        VK_DOWN => Some(ShortcutAction::CycleProjectNext),
        VK_LEFT => Some(ShortcutAction::FocusPrevTerminal),
        VK_RIGHT => Some(ShortcutAction::FocusNextTerminal),
        VK_J => Some(ShortcutAction::JumpToNextWaiting),
        VK_E => Some(ShortcutAction::ToggleViewerFocus),
        VK_B => Some(ShortcutAction::ToggleSidebar),
        VK_P => Some(ShortcutAction::TogglePreviews),
        VK_S => Some(ShortcutAction::PinSelection),
        VK_T => Some(ShortcutAction::OpenShellPicker),
        VK_W => Some(ShortcutAction::CloseActiveTerminal),
        VK_N => Some(ShortcutAction::OpenNewProject),
        VK_R => Some(ShortcutAction::RenameActiveProject),
        VK_D => Some(ShortcutAction::DeleteActiveProject),
        _ => None,
    }
}

/// The Ctrl (Windows) / Cmd (Mac) single-modifier chords.
fn solo_action(vk: u32) -> Option<ShortcutAction> {
    match vk {
        VK_OEM_COMMA => Some(ShortcutAction::OpenTerminalSettings),
        _ => None,
    }
}

/// Reverse lookup of `key_to_shortcut` (spec §2-2): the chord that
/// triggers `action` under `scheme`. `None` only for an out-of-range
/// `SelectTerminalByIndex`.
pub fn key_equivalent_for(action: ShortcutAction, scheme: ShortcutScheme) -> Option<KeyEquivalent> {
    let vk = match action {
        ShortcutAction::SelectTerminalByIndex(n @ 1..=9) => VK_0 + u32::from(n),
        ShortcutAction::SelectTerminalByIndex(_) => return None,
        ShortcutAction::FocusPrevTerminal => VK_LEFT,
        ShortcutAction::FocusNextTerminal => VK_RIGHT,
        ShortcutAction::JumpToNextWaiting => VK_J,
        ShortcutAction::ToggleViewerFocus => VK_E,
        ShortcutAction::ToggleSidebar => VK_B,
        ShortcutAction::TogglePreviews => VK_P,
        ShortcutAction::PinSelection => VK_S,
        ShortcutAction::OpenShellPicker => VK_T,
        ShortcutAction::CloseActiveTerminal => VK_W,
        ShortcutAction::CycleProjectPrev => VK_UP,
        ShortcutAction::CycleProjectNext => VK_DOWN,
        ShortcutAction::OpenNewProject => VK_N,
        ShortcutAction::RenameActiveProject => VK_R,
        ShortcutAction::DeleteActiveProject => VK_D,
        ShortcutAction::OpenTerminalSettings => VK_OEM_COMMA,
    };
    let mods = match (scheme, action) {
        (ShortcutScheme::Windows, ShortcutAction::OpenTerminalSettings) => KeyMods {
            ctrl: true,
            ..KeyMods::default()
        },
        (ShortcutScheme::Windows, _) => KeyMods {
            ctrl: true,
            shift: true,
            ..KeyMods::default()
        },
        (ShortcutScheme::Mac, _) => KeyMods {
            cmd: true,
            ..KeyMods::default()
        },
    };
    Some(KeyEquivalent { vk, mods })
}

/// Modifiers of the terminal copy / paste chords: Windows `Ctrl+Shift`
/// without Alt (AltGr arrives as Ctrl+Alt and types a character, #11),
/// Mac `Cmd` alone.
fn clipboard_mods_match(mods: KeyMods, scheme: ShortcutScheme) -> bool {
    match scheme {
        ShortcutScheme::Windows => mods.ctrl && mods.shift && !mods.alt,
        ShortcutScheme::Mac => mods.cmd && !mods.ctrl && !mods.alt && !mods.shift,
    }
}

/// Copy the selection (Windows `Ctrl+Shift+C`, Mac `Cmd+C`). Bare Ctrl+C
/// stays with the shell as SIGINT on both OSes.
pub fn is_copy_chord(vk: u32, mods: KeyMods, scheme: ShortcutScheme) -> bool {
    vk == VK_C && clipboard_mods_match(mods, scheme)
}

/// Paste the clipboard (Windows `Ctrl+Shift+V`, Mac `Cmd+V`). Bare Ctrl+V
/// stays with the shell (PSReadLine / readline quoted-insert).
pub fn is_paste_chord(vk: u32, mods: KeyMods, scheme: ShortcutScheme) -> bool {
    vk == VK_V && clipboard_mods_match(mods, scheme)
}

fn clipboard_key_mods(scheme: ShortcutScheme) -> KeyMods {
    match scheme {
        ShortcutScheme::Windows => KeyMods {
            ctrl: true,
            shift: true,
            ..KeyMods::default()
        },
        ShortcutScheme::Mac => KeyMods {
            cmd: true,
            ..KeyMods::default()
        },
    }
}

/// The copy chord as a `KeyEquivalent` (Task 5's Edit ▸ Copy).
pub fn copy_key_equivalent(scheme: ShortcutScheme) -> KeyEquivalent {
    KeyEquivalent {
        vk: VK_C,
        mods: clipboard_key_mods(scheme),
    }
}

/// The paste chord as a `KeyEquivalent` (Task 5's Edit ▸ Paste).
pub fn paste_key_equivalent(scheme: ShortcutScheme) -> KeyEquivalent {
    KeyEquivalent {
        vk: VK_V,
        mods: clipboard_key_mods(scheme),
    }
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
            cmd: false,
        }
    }
    fn ctrl_shift() -> KeyMods {
        KeyMods {
            shift: true,
            ctrl: true,
            alt: false,
            cmd: false,
        }
    }

    #[test]
    fn ctrl_shift_letters_map_to_project_ops() {
        assert_eq!(
            key_to_shortcut(VK_T, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::OpenShellPicker)
        );
        assert_eq!(
            key_to_shortcut(VK_W, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::CloseActiveTerminal)
        );
        assert_eq!(
            key_to_shortcut(VK_N, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::OpenNewProject)
        );
        assert_eq!(
            key_to_shortcut(VK_R, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::RenameActiveProject)
        );
        // VK_D moved to its own `ctrl_shift_d_maps_to_delete_project` test
        // (Task 1). VK_DELETE was retired in favor of Ctrl+Shift+D under
        // the letter-normalization principle (spec §2.3).
    }

    #[test]
    fn ctrl_shift_1_maps_to_select_terminal_1() {
        assert_eq!(
            key_to_shortcut(VK_1, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::SelectTerminalByIndex(1))
        );
    }

    #[test]
    fn ctrl_shift_9_maps_to_select_terminal_9() {
        assert_eq!(
            key_to_shortcut(VK_9, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::SelectTerminalByIndex(9))
        );
    }

    #[test]
    fn ctrl_shift_0_returns_none() {
        // Review Focus: VK_0 is NOT a terminal binding. `Alt+1..9` mapped
        // digits 1–9 only; the new `Ctrl+Shift+1..9` must preserve that
        // invariant so `SelectTerminalByIndex(0)` never fires (0 is out of
        // range for the 1-indexed `App::select_terminal_by_index`).
        assert_eq!(
            key_to_shortcut(VK_0, ctrl_shift(), ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn ctrl_shift_up_maps_to_cycle_project_prev() {
        // Review Focus: direction must be Prev = ↑ (a swap with Next would
        // be silent — only manual QA would catch it, so pin it here).
        assert_eq!(
            key_to_shortcut(VK_UP, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::CycleProjectPrev)
        );
    }

    #[test]
    fn ctrl_shift_down_maps_to_cycle_project_next() {
        assert_eq!(
            key_to_shortcut(VK_DOWN, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::CycleProjectNext)
        );
    }

    #[test]
    fn ctrl_shift_d_maps_to_delete_project() {
        assert_eq!(
            key_to_shortcut(VK_D, ctrl_shift(), ShortcutScheme::Windows),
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
            cmd: false,
        };
        assert_eq!(
            key_to_shortcut(VK_1, alt_only, ShortcutScheme::Windows),
            None
        );
        let ctrl_alt = KeyMods {
            shift: false,
            ctrl: true,
            alt: true,
            cmd: false,
        };
        assert_eq!(
            key_to_shortcut(VK_1, ctrl_alt, ShortcutScheme::Windows),
            None
        );
        let shift_alt = KeyMods {
            shift: true,
            ctrl: false,
            alt: true,
            cmd: false,
        };
        assert_eq!(
            key_to_shortcut(VK_1, shift_alt, ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn ctrl_only_arrow_returns_none_so_shell_word_navigation_is_preserved() {
        let ctrl_only = KeyMods {
            shift: false,
            ctrl: true,
            alt: false,
            cmd: false,
        };
        assert_eq!(
            key_to_shortcut(VK_LEFT, ctrl_only, ShortcutScheme::Windows),
            None
        );
        assert_eq!(
            key_to_shortcut(VK_RIGHT, ctrl_only, ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn plain_letter_a_returns_none() {
        assert_eq!(
            key_to_shortcut(VK_A, KeyMods::default(), ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn alt_a_returns_none() {
        // Alt was released to the PTY in v0.4.10 (spec §2.5). This test
        // was originally a guard for the Alt-only case block excluding
        // unmapped letters; it now serves as a broader regression guard
        // that no letter (nor any key) is bound under Alt.
        assert_eq!(key_to_shortcut(VK_A, alt(), ShortcutScheme::Windows), None);
    }

    #[test]
    fn ctrl_comma_maps_to_open_terminal_settings() {
        const VK_OEM_COMMA: u32 = 0xBC;
        let ctrl_only = KeyMods {
            shift: false,
            ctrl: true,
            alt: false,
            cmd: false,
        };
        assert_eq!(
            key_to_shortcut(VK_OEM_COMMA, ctrl_only, ShortcutScheme::Windows),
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
                key_to_shortcut(vk, alt(), ShortcutScheme::Windows),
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
        assert_eq!(
            key_to_shortcut(VK_LEFT, alt(), ShortcutScheme::Windows),
            None
        );
        assert_eq!(
            key_to_shortcut(VK_RIGHT, alt(), ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn alt_readline_letters_return_none_for_pty_passthrough() {
        // Review Focus: `bash`/`zsh`/`PSReadLine` bind Alt+B (backward-word),
        // Alt+F (forward-word), and Alt+D (kill-word) among others. v0.4.10
        // MUST NOT intercept these — they belong to the PTY. This test
        // guards against a future refactor accidentally re-mapping Alt+B
        // or Alt+F or Alt+D on the noriba side.
        assert_eq!(key_to_shortcut(VK_B, alt(), ShortcutScheme::Windows), None);
        assert_eq!(key_to_shortcut(VK_F, alt(), ShortcutScheme::Windows), None);
        assert_eq!(key_to_shortcut(VK_D, alt(), ShortcutScheme::Windows), None);
    }

    #[test]
    fn ctrl_shift_delete_returns_none_after_normalization_to_d() {
        // v0.4.10 moved DeleteActiveProject from Ctrl+Shift+Delete to
        // Ctrl+Shift+D (letter three-way symmetry with N/R/D, spec §2.3).
        assert_eq!(
            key_to_shortcut(VK_DELETE, ctrl_shift(), ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn ctrl_shift_left_maps_to_focus_prev_terminal() {
        // Spatial mnemonic: horizontal (←/→) = terminal (spec §2.3).
        assert_eq!(
            key_to_shortcut(VK_LEFT, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::FocusPrevTerminal)
        );
    }

    #[test]
    fn ctrl_shift_j_and_cmd_j_jump_to_the_next_waiting_terminal() {
        let win = KeyMods {
            ctrl: true,
            shift: true,
            ..KeyMods::default()
        };
        let mac = KeyMods {
            cmd: true,
            ..KeyMods::default()
        };
        assert_eq!(
            key_to_shortcut(0x4A, win, ShortcutScheme::Windows),
            Some(ShortcutAction::JumpToNextWaiting)
        );
        assert_eq!(
            key_to_shortcut(0x4A, mac, ShortcutScheme::Mac),
            Some(ShortcutAction::JumpToNextWaiting)
        );
        assert_eq!(key_to_shortcut(0x4A, mac, ShortcutScheme::Windows), None);
        assert_eq!(
            key_equivalent_for(ShortcutAction::JumpToNextWaiting, ShortcutScheme::Mac),
            Some(KeyEquivalent {
                vk: 0x4A,
                mods: mac
            })
        );
    }

    #[test]
    fn ctrl_shift_right_maps_to_focus_next_terminal() {
        assert_eq!(
            key_to_shortcut(VK_RIGHT, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::FocusNextTerminal)
        );
    }
}

#[cfg(test)]
mod scheme_tests {
    use super::*;

    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_1: u32 = 0x31;
    const VK_9: u32 = 0x39;
    const VK_C: u32 = 0x43;
    const VK_D: u32 = 0x44;
    const VK_H: u32 = 0x48;
    const VK_N: u32 = 0x4E;
    const VK_Q: u32 = 0x51;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_V: u32 = 0x56;
    const VK_W: u32 = 0x57;
    const VK_OEM_COMMA: u32 = 0xBC;

    fn cmd() -> KeyMods {
        KeyMods {
            cmd: true,
            ..KeyMods::default()
        }
    }
    fn ctrl() -> KeyMods {
        KeyMods {
            ctrl: true,
            ..KeyMods::default()
        }
    }
    fn ctrl_shift() -> KeyMods {
        KeyMods {
            ctrl: true,
            shift: true,
            ..KeyMods::default()
        }
    }

    #[test]
    fn current_scheme_follows_the_build_target() {
        let expected = if cfg!(target_os = "macos") {
            ShortcutScheme::Mac
        } else {
            ShortcutScheme::Windows
        };
        assert_eq!(ShortcutScheme::current(), expected);
    }

    #[test]
    fn mac_table_mirrors_the_windows_table_on_cmd() {
        let pairs = [
            (VK_T, ShortcutAction::OpenShellPicker),
            (VK_W, ShortcutAction::CloseActiveTerminal),
            (VK_N, ShortcutAction::OpenNewProject),
            (VK_R, ShortcutAction::RenameActiveProject),
            (VK_D, ShortcutAction::DeleteActiveProject),
            (VK_LEFT, ShortcutAction::FocusPrevTerminal),
            (VK_RIGHT, ShortcutAction::FocusNextTerminal),
            (VK_UP, ShortcutAction::CycleProjectPrev),
            (VK_DOWN, ShortcutAction::CycleProjectNext),
            (VK_1, ShortcutAction::SelectTerminalByIndex(1)),
            (VK_9, ShortcutAction::SelectTerminalByIndex(9)),
            (VK_OEM_COMMA, ShortcutAction::OpenTerminalSettings),
        ];
        for (vk, action) in pairs {
            assert_eq!(
                key_to_shortcut(vk, cmd(), ShortcutScheme::Mac),
                Some(action),
                "Cmd+{vk:#x}"
            );
        }
    }

    #[test]
    fn mac_table_requires_cmd_alone() {
        // Q3: Ctrl+Shift+X goes to the PTY on the Mac.
        assert_eq!(
            key_to_shortcut(VK_T, ctrl_shift(), ShortcutScheme::Mac),
            None
        );
        assert_eq!(
            key_to_shortcut(VK_OEM_COMMA, ctrl(), ShortcutScheme::Mac),
            None
        );
        for extra in [
            KeyMods {
                shift: true,
                ..cmd()
            },
            KeyMods {
                ctrl: true,
                ..cmd()
            },
            KeyMods { alt: true, ..cmd() },
        ] {
            assert_eq!(key_to_shortcut(VK_T, extra, ShortcutScheme::Mac), None);
        }
    }

    #[test]
    fn cmd_q_and_cmd_h_are_left_to_appkit() {
        assert_eq!(key_to_shortcut(VK_Q, cmd(), ShortcutScheme::Mac), None);
        assert_eq!(key_to_shortcut(VK_H, cmd(), ShortcutScheme::Mac), None);
    }

    #[test]
    fn windows_table_ignores_the_cmd_bit() {
        // MOD_CMD is never set on Windows; the Windows table reads exactly
        // the fields it read before mac.4.
        assert_eq!(key_to_shortcut(VK_T, cmd(), ShortcutScheme::Windows), None);
        assert_eq!(
            key_to_shortcut(VK_T, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::OpenShellPicker)
        );
    }

    #[test]
    fn every_key_equivalent_round_trips_through_its_table() {
        for scheme in [ShortcutScheme::Windows, ShortcutScheme::Mac] {
            for action in SHORTCUT_ACTIONS {
                let eq = key_equivalent_for(action, scheme)
                    .unwrap_or_else(|| panic!("{action:?} has no key on {scheme:?}"));
                assert_eq!(
                    key_to_shortcut(eq.vk, eq.mods, scheme),
                    Some(action),
                    "{action:?} on {scheme:?}"
                );
            }
        }
    }

    #[test]
    fn out_of_range_terminal_index_has_no_key_equivalent() {
        for scheme in [ShortcutScheme::Windows, ShortcutScheme::Mac] {
            assert_eq!(
                key_equivalent_for(ShortcutAction::SelectTerminalByIndex(0), scheme),
                None
            );
            assert_eq!(
                key_equivalent_for(ShortcutAction::SelectTerminalByIndex(10), scheme),
                None
            );
        }
    }

    #[test]
    fn mac_key_equivalents_are_plain_cmd() {
        assert_eq!(
            key_equivalent_for(ShortcutAction::OpenShellPicker, ShortcutScheme::Mac),
            Some(KeyEquivalent {
                vk: VK_T,
                mods: cmd()
            })
        );
        assert_eq!(
            key_equivalent_for(
                ShortcutAction::OpenTerminalSettings,
                ShortcutScheme::Windows
            ),
            Some(KeyEquivalent {
                vk: VK_OEM_COMMA,
                mods: ctrl()
            })
        );
    }

    #[test]
    fn clipboard_chords_follow_the_scheme() {
        // Windows: Ctrl+Shift+C/V; with Alt (AltGr) they are not chords (#11).
        assert!(is_copy_chord(VK_C, ctrl_shift(), ShortcutScheme::Windows));
        assert!(is_paste_chord(VK_V, ctrl_shift(), ShortcutScheme::Windows));
        assert!(!is_paste_chord(
            VK_V,
            KeyMods {
                alt: true,
                ..ctrl_shift()
            },
            ShortcutScheme::Windows
        ));
        assert!(!is_copy_chord(
            VK_C,
            KeyMods {
                alt: true,
                ..ctrl_shift()
            },
            ShortcutScheme::Windows
        ));
        assert!(!is_copy_chord(VK_C, ctrl(), ShortcutScheme::Windows));
        assert!(!is_paste_chord(VK_V, cmd(), ShortcutScheme::Windows));
        // Mac: Cmd+C/V alone.
        assert!(is_copy_chord(VK_C, cmd(), ShortcutScheme::Mac));
        assert!(is_paste_chord(VK_V, cmd(), ShortcutScheme::Mac));
        assert!(!is_copy_chord(VK_C, ctrl_shift(), ShortcutScheme::Mac));
        assert!(!is_paste_chord(
            VK_V,
            KeyMods {
                shift: true,
                ..cmd()
            },
            ShortcutScheme::Mac
        ));
        assert!(!is_copy_chord(VK_V, cmd(), ShortcutScheme::Mac));
    }

    #[test]
    fn clipboard_key_equivalents_match_the_chords() {
        for scheme in [ShortcutScheme::Windows, ShortcutScheme::Mac] {
            let c = copy_key_equivalent(scheme);
            assert!(is_copy_chord(c.vk, c.mods, scheme));
            let v = paste_key_equivalent(scheme);
            assert!(is_paste_chord(v.vk, v.mods, scheme));
        }
    }

    #[test]
    fn primary_modifier_is_ctrl_on_windows_and_cmd_on_mac() {
        assert!(ShortcutScheme::Windows.primary_held(ctrl()));
        assert!(!ShortcutScheme::Windows.primary_held(cmd()));
        assert!(ShortcutScheme::Mac.primary_held(cmd()));
        assert!(!ShortcutScheme::Mac.primary_held(ctrl()));
        assert_eq!(ShortcutScheme::Windows.primary_release_vk(), 0x11);
        assert_eq!(ShortcutScheme::Mac.primary_release_vk(), 0x5B);
        for vk in [0x11, 0xA2, 0xA3] {
            assert!(ShortcutScheme::Windows.is_primary_release(vk));
            assert!(!ShortcutScheme::Mac.is_primary_release(vk));
        }
        assert!(ShortcutScheme::Mac.is_primary_release(0x5B));
        assert!(!ShortcutScheme::Windows.is_primary_release(0x5B));
    }

    #[test]
    fn toggle_viewer_focus_is_ctrl_shift_e_and_cmd_e() {
        const VK_E: u32 = 0x45;
        assert_eq!(
            key_to_shortcut(VK_E, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::ToggleViewerFocus)
        );
        assert_eq!(
            key_to_shortcut(VK_E, cmd(), ShortcutScheme::Mac),
            Some(ShortcutAction::ToggleViewerFocus)
        );
    }

    #[test]
    fn toggle_sidebar_is_ctrl_shift_b_and_cmd_b() {
        const VK_B: u32 = 0x42;
        assert_eq!(
            key_to_shortcut(VK_B, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::ToggleSidebar)
        );
        assert_eq!(
            key_to_shortcut(VK_B, cmd(), ShortcutScheme::Mac),
            Some(ShortcutAction::ToggleSidebar)
        );
        // Ctrl+Shift+B belongs to the PTY on the Mac; bare Ctrl+B to the shell.
        assert_eq!(
            key_to_shortcut(VK_B, ctrl_shift(), ShortcutScheme::Mac),
            None
        );
        assert_eq!(key_to_shortcut(VK_B, ctrl(), ShortcutScheme::Windows), None);
        assert!(SHORTCUT_ACTIONS.contains(&ShortcutAction::ToggleSidebar));
    }

    #[test]
    fn toggle_previews_is_ctrl_shift_p_and_cmd_p() {
        const VK_P: u32 = 0x50;
        assert_eq!(
            key_to_shortcut(VK_P, ctrl_shift(), ShortcutScheme::Windows),
            Some(ShortcutAction::TogglePreviews)
        );
        assert_eq!(
            key_to_shortcut(VK_P, cmd(), ShortcutScheme::Mac),
            Some(ShortcutAction::TogglePreviews)
        );
        assert_eq!(
            key_to_shortcut(VK_P, ctrl_shift(), ShortcutScheme::Mac),
            None
        );
        assert_eq!(key_to_shortcut(VK_P, ctrl(), ShortcutScheme::Windows), None);
        for scheme in [ShortcutScheme::Windows, ShortcutScheme::Mac] {
            let eq = key_equivalent_for(ShortcutAction::TogglePreviews, scheme).unwrap();
            assert_eq!(eq.vk, VK_P);
            assert_eq!(
                key_to_shortcut(eq.vk, eq.mods, scheme),
                Some(ShortcutAction::TogglePreviews)
            );
        }
        assert!(SHORTCUT_ACTIONS.contains(&ShortcutAction::TogglePreviews));
    }
}
