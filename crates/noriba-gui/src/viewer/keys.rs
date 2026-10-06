//! Keys the page owns while it has focus (spec §4.4). Side-effect free:
//! WebKit re-sends the keys it did not use, so this may be asked twice.

use crate::shortcut::ShortcutScheme;
use noriba_gallery::primitives::KeyMods;

const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;
const VK_Z: u32 = 0x5A;

/// Whether the page (not noriba) handles `vk` + `mods` while it has focus:
/// the edit chords of the platform (macOS Cmd+C/V/A/X/Z, Windows
/// Ctrl+C/A/X/Z). Keys with no modifier are not noriba shortcuts and are
/// left to the page by the platform layer; noriba's own chords (Windows
/// Ctrl+Shift+...) stay with noriba.
pub fn page_owns_key(vk: u32, mods: KeyMods, scheme: ShortcutScheme) -> bool {
    let edit = matches!(vk, VK_A | VK_C | VK_V | VK_X | VK_Z);
    let only = |ctrl: bool, cmd: bool| KeyMods {
        ctrl,
        cmd,
        ..KeyMods::default()
    };
    match scheme {
        ShortcutScheme::Mac => edit && mods == only(false, true),
        ShortcutScheme::Windows => edit && mods == only(true, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_E: u32 = 0x45;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;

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
    fn mac_edit_chords_belong_to_the_page() {
        for vk in [VK_C, VK_V, VK_A, VK_X, VK_Z] {
            assert!(page_owns_key(vk, cmd(), ShortcutScheme::Mac), "{vk:#x}");
        }
        assert!(!page_owns_key(VK_T, cmd(), ShortcutScheme::Mac));
        assert!(!page_owns_key(VK_E, cmd(), ShortcutScheme::Mac));
    }

    #[test]
    fn windows_noriba_chords_stay_with_noriba() {
        assert!(page_owns_key(VK_C, ctrl(), ShortcutScheme::Windows));
        assert!(!page_owns_key(VK_C, ctrl_shift(), ShortcutScheme::Windows));
        assert!(!page_owns_key(VK_W, ctrl_shift(), ShortcutScheme::Windows));
    }
}
