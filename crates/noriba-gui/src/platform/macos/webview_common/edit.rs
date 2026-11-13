//! The edit commands of a web page that has the keyboard (spec §5.5, spike
//! finding 1). noriba's Edit menu items are its own commands with their own
//! key equivalents, so AppKit never sends `copy:` / `paste:` to the
//! WKWebView by itself, and there are no menu items at all for cut, select
//! all, undo and redo. While a browser page is first responder, the menu
//! (`menu.rs`) and the key path (`container_view.rs`) send the matching
//! action down the responder chain instead.

use objc2::runtime::Sel;
use objc2::{MainThreadMarker, Message, sel};
use objc2_app_kit::{NSApplication, NSResponder};
use objc2_foundation::NSObjectProtocol;

use crate::app::MenuCommand;
use noriba_gallery::primitives::KeyMods;

const VK_A: u32 = 0x41;
const VK_X: u32 = 0x58;
const VK_Z: u32 = 0x5A;

/// The responder action a menu command means for a focused web page.
pub(crate) fn edit_selector(cmd: MenuCommand) -> Option<Sel> {
    match cmd {
        MenuCommand::Copy => Some(sel!(copy:)),
        MenuCommand::Paste => Some(sel!(paste:)),
        _ => None,
    }
}

/// The responder action of an edit chord that has no menu item: Cmd+X,
/// Cmd+A, Cmd+Z and Shift+Cmd+Z. Side-effect free.
pub(crate) fn key_edit_selector(vk: u32, mods: KeyMods) -> Option<Sel> {
    let cmd_only = KeyMods {
        cmd: true,
        ..KeyMods::default()
    };
    let cmd_shift = KeyMods {
        shift: true,
        ..cmd_only
    };
    match vk {
        VK_X if mods == cmd_only => Some(sel!(cut:)),
        VK_A if mods == cmd_only => Some(sel!(selectAll:)),
        VK_Z if mods == cmd_only => Some(sel!(undo:)),
        VK_Z if mods == cmd_shift => Some(sel!(redo:)),
        _ => None,
    }
}

/// Send `sel` to the first responder in the chain starting at `first` that
/// answers it (the web view for the pasteboard actions, the window for
/// undo / redo). `false`: nobody took it.
pub(crate) fn send_edit_action(first: &NSResponder, sel: Sel) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let mut current = Some(first.retain());
    while let Some(responder) = current {
        if responder.respondsToSelector(sel) {
            // SAFETY: main thread; `responder` answers `sel`, an action
            // selector taking the sender.
            return unsafe {
                NSApplication::sharedApplication(mtm).sendAction_to_from(
                    sel,
                    Some(&responder),
                    None,
                )
            };
        }
        // SAFETY: the chain belongs to a live window on the main thread; each
        // responder is retained before any other call.
        current = unsafe { responder.nextResponder() };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcut::ShortcutAction;

    #[test]
    fn only_copy_and_paste_are_menu_edit_actions() {
        assert_eq!(edit_selector(MenuCommand::Copy), Some(sel!(copy:)));
        assert_eq!(edit_selector(MenuCommand::Paste), Some(sel!(paste:)));
        assert_eq!(edit_selector(MenuCommand::About), None);
        assert_eq!(edit_selector(MenuCommand::Exit), None);
        assert_eq!(
            edit_selector(MenuCommand::Shortcut(ShortcutAction::ToggleSidebar)),
            None
        );
    }

    /// `invariants.md` §8: these chords are taken from the router while a
    /// page has focus, so none of them may ever be a noriba shortcut.
    #[test]
    fn no_key_edit_chord_is_a_noriba_shortcut() {
        use crate::shortcut::{ShortcutScheme, key_to_shortcut};
        let cmd = KeyMods {
            cmd: true,
            ..KeyMods::default()
        };
        let cmd_shift = KeyMods { shift: true, ..cmd };
        let mut chords = 0;
        for vk in 0x08..=0xFFu32 {
            for mods in [cmd, cmd_shift] {
                if key_edit_selector(vk, mods).is_some() {
                    chords += 1;
                    assert_eq!(
                        key_to_shortcut(vk, mods, ShortcutScheme::Mac),
                        None,
                        "vk {vk:#x} {mods:?} is both an edit chord and a shortcut"
                    );
                }
            }
        }
        assert_eq!(chords, 4, "Cmd+X, Cmd+A, Cmd+Z and Shift+Cmd+Z");
    }

    #[test]
    fn cut_select_all_undo_and_redo_are_the_key_edit_actions() {
        let cmd = KeyMods {
            cmd: true,
            ..KeyMods::default()
        };
        let cmd_shift = KeyMods { shift: true, ..cmd };
        assert_eq!(key_edit_selector(VK_X, cmd), Some(sel!(cut:)));
        assert_eq!(key_edit_selector(VK_A, cmd), Some(sel!(selectAll:)));
        assert_eq!(key_edit_selector(VK_Z, cmd), Some(sel!(undo:)));
        assert_eq!(key_edit_selector(VK_Z, cmd_shift), Some(sel!(redo:)));
        // Copy / paste go through the menu; noriba's own chords are not edits.
        assert_eq!(key_edit_selector(0x43, cmd), None);
        assert_eq!(key_edit_selector(0x56, cmd), None);
        assert_eq!(key_edit_selector(VK_X, cmd_shift), None);
        assert_eq!(key_edit_selector(VK_A, KeyMods::default()), None);
        let ctrl = KeyMods {
            ctrl: true,
            ..KeyMods::default()
        };
        assert_eq!(key_edit_selector(VK_Z, ctrl), None);
    }
}
