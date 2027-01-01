//! OS-neutral half of the main menu (v0.5.0-mac.4 spec §2-2; Windows menu bar since v0.4.24).
//!
//! A noriba menu item carries a [`MenuCommand`] in its `tag`; the AppKit
//! builder (`platform/macos/menu.rs`) only translates. A click goes
//! through [`App::dispatch_menu`] into the same `dispatch_shortcut` path
//! the keyboard uses, and `validateMenuItem:` asks
//! [`App::menu_item_enabled`]. Key equivalents are derived from the
//! shortcut table (`shortcut::key_equivalent_for`), never typed in twice.

use crate::shortcut::{
    KeyEquivalent, ShortcutAction, ShortcutScheme, copy_key_equivalent, key_equivalent_for,
    paste_key_equivalent,
};
use crate::state::project::TerminalStatus;

use super::{App, ClipboardChord};

/// What a noriba (non-AppKit-standard) menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    /// Same action the keyboard shortcut runs.
    Shortcut(ShortcutAction),
    /// Copy the selection (the router's copy chord).
    Copy,
    /// Paste the clipboard (the router's paste chord).
    Paste,
    /// Open the About dialog (v0.4.24). No shortcut.
    About,
    /// Quit through the same path as the window's close button (v0.4.24,
    /// Windows File menu). No shortcut of noriba's; Alt+F4 is the OS's.
    Exit,
    /// Move the active project one place up in the rail (#239, View menu).
    /// Menu-only: no shortcut.
    MoveProjectUp,
    /// Move the active project one place down in the rail (#239, View
    /// menu). Menu-only: no shortcut.
    MoveProjectDown,
    /// Move the active terminal one place left among its project's terminals
    /// (#476, View menu). Menu-only: no shortcut.
    MoveTerminalLeft,
    /// Move the active terminal one place right (#476, View menu).
    /// Menu-only: no shortcut.
    MoveTerminalRight,
}

/// Every noriba item in the main menu, in menu order (spec §2-1).
/// `Cmd+1..9` (`SelectTerminalByIndex`) is deliberately not in the menu.
pub const MENU_COMMANDS: [MenuCommand; 19] = [
    MenuCommand::Shortcut(ShortcutAction::OpenTerminalSettings),
    MenuCommand::Shortcut(ShortcutAction::OpenShellPicker),
    MenuCommand::Shortcut(ShortcutAction::CloseActiveTerminal),
    MenuCommand::Shortcut(ShortcutAction::OpenNewProject),
    MenuCommand::Shortcut(ShortcutAction::RenameActiveProject),
    MenuCommand::Shortcut(ShortcutAction::DeleteActiveProject),
    MenuCommand::Copy,
    MenuCommand::Paste,
    MenuCommand::Shortcut(ShortcutAction::FocusPrevTerminal),
    MenuCommand::Shortcut(ShortcutAction::FocusNextTerminal),
    MenuCommand::MoveTerminalLeft,
    MenuCommand::MoveTerminalRight,
    MenuCommand::Shortcut(ShortcutAction::JumpToNextWaiting),
    MenuCommand::Shortcut(ShortcutAction::CycleProjectPrev),
    MenuCommand::Shortcut(ShortcutAction::CycleProjectNext),
    MenuCommand::MoveProjectUp,
    MenuCommand::MoveProjectDown,
    MenuCommand::Shortcut(ShortcutAction::ToggleSidebar),
    MenuCommand::Shortcut(ShortcutAction::TogglePreviews),
];

impl MenuCommand {
    /// `NSMenuItem.tag` for this command. Never 0 (AppKit's default for
    /// untagged items); `SelectTerminalByIndex(i)` uses `100 + i`.
    pub fn tag(self) -> isize {
        match self {
            MenuCommand::Shortcut(action) => match action {
                ShortcutAction::FocusPrevTerminal => 1,
                ShortcutAction::FocusNextTerminal => 2,
                ShortcutAction::OpenShellPicker => 3,
                ShortcutAction::CloseActiveTerminal => 4,
                ShortcutAction::CycleProjectPrev => 5,
                ShortcutAction::CycleProjectNext => 6,
                ShortcutAction::OpenNewProject => 7,
                ShortcutAction::RenameActiveProject => 8,
                ShortcutAction::DeleteActiveProject => 9,
                ShortcutAction::OpenTerminalSettings => 10,
                ShortcutAction::JumpToNextWaiting => 11,
                ShortcutAction::ToggleViewerFocus => 12,
                ShortcutAction::ToggleSidebar => 13,
                ShortcutAction::TogglePreviews => 14,
                ShortcutAction::SelectTerminalByIndex(i) => 100 + isize::from(i),
            },
            MenuCommand::Copy => 20,
            MenuCommand::Paste => 21,
            MenuCommand::About => 30,
            MenuCommand::Exit => 31,
            MenuCommand::MoveProjectUp => 15,
            MenuCommand::MoveProjectDown => 16,
            MenuCommand::MoveTerminalLeft => 17,
            MenuCommand::MoveTerminalRight => 18,
        }
    }

    /// Inverse of [`MenuCommand::tag`]; `None` for any other tag.
    pub fn from_tag(tag: isize) -> Option<Self> {
        let action = match tag {
            1 => ShortcutAction::FocusPrevTerminal,
            2 => ShortcutAction::FocusNextTerminal,
            3 => ShortcutAction::OpenShellPicker,
            4 => ShortcutAction::CloseActiveTerminal,
            5 => ShortcutAction::CycleProjectPrev,
            6 => ShortcutAction::CycleProjectNext,
            7 => ShortcutAction::OpenNewProject,
            8 => ShortcutAction::RenameActiveProject,
            9 => ShortcutAction::DeleteActiveProject,
            10 => ShortcutAction::OpenTerminalSettings,
            11 => ShortcutAction::JumpToNextWaiting,
            12 => ShortcutAction::ToggleViewerFocus,
            13 => ShortcutAction::ToggleSidebar,
            14 => ShortcutAction::TogglePreviews,
            20 => return Some(MenuCommand::Copy),
            21 => return Some(MenuCommand::Paste),
            30 => return Some(MenuCommand::About),
            31 => return Some(MenuCommand::Exit),
            15 => return Some(MenuCommand::MoveProjectUp),
            16 => return Some(MenuCommand::MoveProjectDown),
            17 => return Some(MenuCommand::MoveTerminalLeft),
            18 => return Some(MenuCommand::MoveTerminalRight),
            101..=109 => ShortcutAction::SelectTerminalByIndex((tag - 100) as u8),
            _ => return None,
        };
        Some(MenuCommand::Shortcut(action))
    }

    /// English menu label (spec §2-1).
    pub fn title(self) -> &'static str {
        match self {
            MenuCommand::Shortcut(action) => match action {
                ShortcutAction::OpenTerminalSettings => "Settings…",
                ShortcutAction::OpenShellPicker => "New Terminal",
                ShortcutAction::CloseActiveTerminal => "Close Terminal",
                ShortcutAction::OpenNewProject => "New Project",
                ShortcutAction::RenameActiveProject => "Edit Project",
                ShortcutAction::DeleteActiveProject => "Delete Project",
                ShortcutAction::FocusPrevTerminal => "Previous Terminal",
                ShortcutAction::FocusNextTerminal => "Next Terminal",
                ShortcutAction::JumpToNextWaiting => "Next Waiting Terminal",
                ShortcutAction::ToggleViewerFocus => "Toggle Viewer Focus",
                ShortcutAction::ToggleSidebar => "Toggle Sidebar",
                ShortcutAction::TogglePreviews => "Toggle Previews",
                ShortcutAction::CycleProjectPrev => "Previous Project",
                ShortcutAction::CycleProjectNext => "Next Project",
                ShortcutAction::SelectTerminalByIndex(_) => "Select Terminal",
            },
            MenuCommand::Copy => "Copy",
            MenuCommand::Paste => "Paste",
            MenuCommand::About => "About noriba",
            MenuCommand::Exit => "Exit",
            MenuCommand::MoveProjectUp => "Move Project Up",
            MenuCommand::MoveProjectDown => "Move Project Down",
            MenuCommand::MoveTerminalLeft => "Move Terminal Left",
            MenuCommand::MoveTerminalRight => "Move Terminal Right",
        }
    }
}

/// The key a menu item displays for `cmd` under `scheme`: the shortcut
/// table's reverse lookup, plus the router's clipboard chords.
pub fn menu_key_equivalent(cmd: MenuCommand, scheme: ShortcutScheme) -> Option<KeyEquivalent> {
    match cmd {
        MenuCommand::Shortcut(action) => key_equivalent_for(action, scheme),
        MenuCommand::Copy => Some(copy_key_equivalent(scheme)),
        MenuCommand::Paste => Some(paste_key_equivalent(scheme)),
        MenuCommand::About
        | MenuCommand::Exit
        | MenuCommand::MoveProjectUp
        | MenuCommand::MoveProjectDown
        | MenuCommand::MoveTerminalLeft
        | MenuCommand::MoveTerminalRight => None,
    }
}

/// One entry of a Windows menu (v0.4.24 spec §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    Command(MenuCommand),
    Separator,
}

/// A top-level Windows menu: its title and entries, in order.
#[derive(Debug)]
pub struct MenuSection {
    pub title: &'static str,
    pub entries: &'static [MenuEntry],
}

const fn sc(action: ShortcutAction) -> MenuEntry {
    MenuEntry::Command(MenuCommand::Shortcut(action))
}

/// The Windows menu bar (spec §3.1): File / Edit / View / Help. Every
/// `MENU_COMMANDS` item plus About and Exit appears exactly once
/// (`Ctrl+1..9` is not in the menu, as on macOS).
pub const WINDOWS_MENU: &[MenuSection] = &[
    MenuSection {
        title: "File",
        entries: &[
            sc(ShortcutAction::OpenShellPicker),
            sc(ShortcutAction::CloseActiveTerminal),
            MenuEntry::Separator,
            sc(ShortcutAction::OpenNewProject),
            sc(ShortcutAction::RenameActiveProject),
            sc(ShortcutAction::DeleteActiveProject),
            MenuEntry::Separator,
            sc(ShortcutAction::OpenTerminalSettings),
            MenuEntry::Separator,
            MenuEntry::Command(MenuCommand::Exit),
        ],
    },
    MenuSection {
        title: "Edit",
        entries: &[
            MenuEntry::Command(MenuCommand::Copy),
            MenuEntry::Command(MenuCommand::Paste),
        ],
    },
    MenuSection {
        title: "View",
        entries: &[
            sc(ShortcutAction::FocusPrevTerminal),
            sc(ShortcutAction::FocusNextTerminal),
            MenuEntry::Command(MenuCommand::MoveTerminalLeft),
            MenuEntry::Command(MenuCommand::MoveTerminalRight),
            sc(ShortcutAction::JumpToNextWaiting),
            MenuEntry::Separator,
            sc(ShortcutAction::CycleProjectPrev),
            sc(ShortcutAction::CycleProjectNext),
            MenuEntry::Command(MenuCommand::MoveProjectUp),
            MenuEntry::Command(MenuCommand::MoveProjectDown),
            MenuEntry::Separator,
            sc(ShortcutAction::ToggleSidebar),
            sc(ShortcutAction::TogglePreviews),
        ],
    },
    MenuSection {
        title: "Help",
        entries: &[MenuEntry::Command(MenuCommand::About)],
    },
];

/// The shortcut a Windows menu item displays after its tab, e.g.
/// `Ctrl+Shift+T`, derived from the Windows shortcut table so it can
/// never disagree with the router. Exit shows the OS's `Alt+F4`.
pub fn windows_accelerator_text(cmd: MenuCommand) -> Option<String> {
    if cmd == MenuCommand::Exit {
        return Some("Alt+F4".to_string());
    }
    let eq = menu_key_equivalent(cmd, ShortcutScheme::Windows)?;
    let key = match eq.vk {
        0x41..=0x5A | 0x30..=0x39 => char::from_u32(eq.vk)?.to_string(),
        0xBC => ",".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        _ => return None,
    };
    let mut text = String::new();
    if eq.mods.ctrl {
        text.push_str("Ctrl+");
    }
    if eq.mods.shift {
        text.push_str("Shift+");
    }
    if eq.mods.alt {
        text.push_str("Alt+");
    }
    text.push_str(&key);
    Some(text)
}

/// The `NSMenuItem.keyEquivalent` string for a Win32 VK: lowercase
/// letters, digits, "," and the `NSEvent` function-key code points for
/// the arrows (`NSUpArrowFunctionKey` = U+F700, Down U+F701, Left U+F702,
/// Right U+F703). `None` for a VK the menu never displays.
pub fn appkit_key_equivalent(vk: u32) -> Option<String> {
    let ch = match vk {
        0x41..=0x5A => char::from_u32(vk + 0x20)?,
        0x30..=0x39 => char::from_u32(vk)?,
        0xBC => ',',
        0x26 => '\u{F700}',
        0x28 => '\u{F701}',
        0x25 => '\u{F702}',
        0x27 => '\u{F703}',
        _ => return None,
    };
    Some(ch.to_string())
}

/// Index one step from `current` in a `len`-long cycle order, wrapping.
/// `None` when there is nothing to cycle to (fewer than 2 entries).
pub fn one_step_index(current: usize, len: usize, forward: bool) -> Option<usize> {
    if len < 2 {
        return None;
    }
    Some(if forward {
        (current + 1) % len
    } else {
        (current + len - 1) % len
    })
}

impl App {
    /// Whether the menu item for `cmd` is enabled (`validateMenuItem:`).
    /// Every noriba item is disabled while a modal is shown (the modal
    /// owns all input, spec §2-2), and otherwise whenever it has nothing
    /// to act on.
    pub fn menu_item_enabled(&self, cmd: MenuCommand) -> bool {
        if !self.state.modal_stack.is_empty() {
            return false;
        }
        let active_project = self
            .state
            .active_project
            .and_then(|pid| self.state.projects.iter().find(|p| p.id == pid));
        let active_alive = self
            .state
            .active_terminal
            .and_then(|tid| self.state.find_terminal(tid))
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        match cmd {
            MenuCommand::Shortcut(action) => match action {
                ShortcutAction::OpenNewProject
                | ShortcutAction::OpenTerminalSettings
                | ShortcutAction::ToggleSidebar => true,
                ShortcutAction::OpenShellPicker => active_project.is_some(),
                ShortcutAction::CloseActiveTerminal => self.state.active_terminal.is_some(),
                // The default project can be neither renamed nor deleted
                // (the dispatch arms reject it too).
                ShortcutAction::RenameActiveProject | ShortcutAction::DeleteActiveProject => {
                    active_project.is_some_and(|p| !p.is_default)
                }
                ShortcutAction::FocusPrevTerminal | ShortcutAction::FocusNextTerminal => {
                    active_project.is_some_and(|p| p.terminals.len() >= 2)
                }
                ShortcutAction::JumpToNextWaiting => !self.state.attention.is_empty(),
                // Enabled while it can move focus either way.
                ShortcutAction::ToggleViewerFocus => {
                    self.viewer_has_focus()
                        || self.viewer_focusable()
                        || self.browser_has_focus()
                        || self.browser_focusable()
                }
                ShortcutAction::CycleProjectPrev | ShortcutAction::CycleProjectNext => {
                    self.state.projects.len() >= 2
                }
                ShortcutAction::TogglePreviews => {
                    active_project.is_some_and(|p| self.state.previews_toggle_available(p.id))
                }
                ShortcutAction::SelectTerminalByIndex(i) => active_project
                    .is_some_and(|p| (1..=p.terminals.len()).contains(&usize::from(i))),
            },
            // A focused viewer page owns the clipboard chords: Copy asks the
            // page, Paste does nothing (read-only page).
            MenuCommand::Copy => {
                self.viewer_has_focus() || self.selected_text().is_some_and(|t| !t.is_empty())
            }
            MenuCommand::Paste => !self.viewer_has_focus() && active_alive,
            MenuCommand::About | MenuCommand::Exit => true,
            // #239: enabled while the active project has a neighbour on
            // that side (a single project disables both).
            MenuCommand::MoveProjectUp => {
                active_project.is_some_and(|p| self.state.can_move_project_by(p.id, -1))
            }
            MenuCommand::MoveProjectDown => {
                active_project.is_some_and(|p| self.state.can_move_project_by(p.id, 1))
            }
            // #476: never for another PC's terminal.
            MenuCommand::MoveTerminalLeft => self
                .state
                .active_terminal
                .is_some_and(|t| self.state.can_move_terminal_by(t, -1)),
            MenuCommand::MoveTerminalRight => self
                .state
                .active_terminal
                .is_some_and(|t| self.state.can_move_terminal_by(t, 1)),
        }
    }

    /// A menu click (spec §2-2). Re-checks `menu_item_enabled` so a stale
    /// "enabled" answer (e.g. `validateMenuItem:` could not read the host)
    /// can never run a disabled command. Project cycling from the menu is
    /// one step committed immediately (spec §2-1) — there is no modifier
    /// release to wait for.
    pub fn dispatch_menu(&mut self, cmd: MenuCommand) {
        if !self.menu_item_enabled(cmd) {
            return;
        }
        match cmd {
            MenuCommand::Shortcut(ShortcutAction::CycleProjectPrev) => {
                self.cycle_project_one_step(false)
            }
            MenuCommand::Shortcut(ShortcutAction::CycleProjectNext) => {
                self.cycle_project_one_step(true)
            }
            MenuCommand::Shortcut(action) => {
                self.dispatch_shortcut(action);
            }
            MenuCommand::Copy => {
                self.handle_clipboard_chord(ClipboardChord::Copy);
            }
            MenuCommand::Paste => {
                self.handle_clipboard_chord(ClipboardChord::Paste);
            }
            MenuCommand::About => self.open_about(),
            MenuCommand::Exit => self.on_close_request(),
            MenuCommand::MoveProjectUp => {
                self.move_active_project(true);
            }
            MenuCommand::MoveProjectDown => {
                self.move_active_project(false);
            }
            MenuCommand::MoveTerminalLeft => {
                self.move_active_terminal(true);
            }
            MenuCommand::MoveTerminalRight => {
                self.move_active_terminal(false);
            }
        }
        self.invalidate();
    }

    /// Step the active project once through the display order and commit
    /// the MRU right away (the keyboard cycle defers the commit to the
    /// primary modifier's release instead).
    fn cycle_project_one_step(&mut self, forward: bool) {
        let snapshot = self.project_cycle_order();
        let current = self
            .state
            .active_project
            .and_then(|pid| snapshot.iter().position(|p| *p == pid))
            .unwrap_or(0);
        let Some(idx) = one_step_index(current, snapshot.len(), forward) else {
            return;
        };
        self.cycle_step(snapshot[idx]);
        self.commit_cycle_mru();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcut::{is_copy_chord, is_paste_chord, key_to_shortcut};
    use noriba_gallery::primitives::KeyMods;

    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_D: u32 = 0x44;
    const VK_N: u32 = 0x4E;
    const VK_R: u32 = 0x52;
    const VK_T: u32 = 0x54;
    const VK_W: u32 = 0x57;
    const VK_OEM_COMMA: u32 = 0xBC;

    /// Menu-only commands (#239): no shortcut, so no key equivalent.
    fn is_keyless(cmd: MenuCommand) -> bool {
        matches!(
            cmd,
            MenuCommand::MoveProjectUp
                | MenuCommand::MoveProjectDown
                | MenuCommand::MoveTerminalLeft
                | MenuCommand::MoveTerminalRight
        )
    }

    fn cmd_only(m: KeyMods) -> bool {
        m.cmd && !m.ctrl && !m.alt && !m.shift
    }

    #[test]
    fn tags_round_trip_and_are_unique() {
        let mut all: Vec<MenuCommand> = MENU_COMMANDS.to_vec();
        for i in 1..=9u8 {
            all.push(MenuCommand::Shortcut(
                ShortcutAction::SelectTerminalByIndex(i),
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for cmd in all {
            let tag = cmd.tag();
            assert_ne!(
                tag, 0,
                "{cmd:?}: tag 0 is AppKit's default for untagged items"
            );
            assert!(seen.insert(tag), "{cmd:?}: duplicate tag {tag}");
            assert_eq!(MenuCommand::from_tag(tag), Some(cmd), "{cmd:?}");
        }
        assert_eq!(MenuCommand::from_tag(0), None);
        assert_eq!(MenuCommand::from_tag(100), None);
        assert_eq!(MenuCommand::from_tag(110), None);
    }

    #[test]
    fn mac_menu_key_equivalents_match_the_spec_table() {
        // Spec §2-1: every noriba item is Cmd + one key, no other modifier.
        let expected: [(MenuCommand, Option<u32>); 19] = [
            (
                MenuCommand::Shortcut(ShortcutAction::OpenTerminalSettings),
                Some(VK_OEM_COMMA),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::OpenShellPicker),
                Some(VK_T),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::CloseActiveTerminal),
                Some(VK_W),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::OpenNewProject),
                Some(VK_N),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::RenameActiveProject),
                Some(VK_R),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::DeleteActiveProject),
                Some(VK_D),
            ),
            (MenuCommand::Copy, Some(0x43)),
            (MenuCommand::Paste, Some(0x56)),
            (
                MenuCommand::Shortcut(ShortcutAction::FocusPrevTerminal),
                Some(VK_LEFT),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::FocusNextTerminal),
                Some(VK_RIGHT),
            ),
            (MenuCommand::MoveTerminalLeft, None),
            (MenuCommand::MoveTerminalRight, None),
            (
                MenuCommand::Shortcut(ShortcutAction::JumpToNextWaiting),
                Some(0x4A),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::CycleProjectPrev),
                Some(VK_UP),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::CycleProjectNext),
                Some(VK_DOWN),
            ),
            (MenuCommand::MoveProjectUp, None),
            (MenuCommand::MoveProjectDown, None),
            (
                MenuCommand::Shortcut(ShortcutAction::ToggleSidebar),
                Some(0x42),
            ),
            (
                MenuCommand::Shortcut(ShortcutAction::TogglePreviews),
                Some(0x50),
            ),
        ];
        assert_eq!(
            expected.map(|(cmd, _)| cmd),
            MENU_COMMANDS,
            "MENU_COMMANDS order must follow spec §2-1"
        );
        for (cmd, vk) in expected {
            let eq = menu_key_equivalent(cmd, ShortcutScheme::Mac);
            let Some(vk) = vk else {
                // Menu-only commands (#239) have no key on either scheme.
                assert_eq!(eq, None, "{cmd:?} must have no Mac key equivalent");
                assert_eq!(
                    menu_key_equivalent(cmd, ShortcutScheme::Windows),
                    None,
                    "{cmd:?} must have no Windows key equivalent"
                );
                continue;
            };
            let eq = eq.unwrap_or_else(|| panic!("{cmd:?} has no Mac key equivalent"));
            assert_eq!(eq.vk, vk, "{cmd:?}");
            assert!(cmd_only(eq.mods), "{cmd:?} must be Cmd-only");
        }
    }

    #[test]
    fn every_mac_menu_key_equivalent_round_trips_through_the_router_tables() {
        // Spec §2-2: pressing the key a menu item displays must resolve to
        // that same item's action (the router consumes it before AppKit's
        // menu would), so the displayed key can never lie.
        for cmd in MENU_COMMANDS {
            if is_keyless(cmd) {
                continue;
            }
            let eq = menu_key_equivalent(cmd, ShortcutScheme::Mac)
                .unwrap_or_else(|| panic!("{cmd:?} has no Mac key equivalent"));
            let resolved = key_to_shortcut(eq.vk, eq.mods, ShortcutScheme::Mac);
            match cmd {
                MenuCommand::Shortcut(action) => {
                    assert_eq!(resolved, Some(action), "{cmd:?}");
                }
                MenuCommand::Copy => {
                    assert!(is_copy_chord(eq.vk, eq.mods, ShortcutScheme::Mac));
                    assert_eq!(
                        resolved, None,
                        "Cmd+C is a router chord, not a ShortcutAction"
                    );
                }
                MenuCommand::Paste => {
                    assert!(is_paste_chord(eq.vk, eq.mods, ShortcutScheme::Mac));
                    assert_eq!(
                        resolved, None,
                        "Cmd+V is a router chord, not a ShortcutAction"
                    );
                }
                MenuCommand::About
                | MenuCommand::Exit
                | MenuCommand::MoveProjectUp
                | MenuCommand::MoveProjectDown
                | MenuCommand::MoveTerminalLeft
                | MenuCommand::MoveTerminalRight => {
                    unreachable!("key-less commands are skipped above")
                }
            }
            assert!(
                appkit_key_equivalent(eq.vk).is_some(),
                "{cmd:?}: VK {:#x} has no AppKit key string",
                eq.vk
            );
        }
    }

    #[test]
    fn windows_scheme_key_equivalents_round_trip_too() {
        // Not displayed anywhere today, but keeps `menu_key_equivalent`
        // honest for both schemes.
        for cmd in MENU_COMMANDS {
            if is_keyless(cmd) {
                continue;
            }
            let eq = menu_key_equivalent(cmd, ShortcutScheme::Windows)
                .unwrap_or_else(|| panic!("{cmd:?} has no Windows key equivalent"));
            match cmd {
                MenuCommand::Shortcut(action) => assert_eq!(
                    key_to_shortcut(eq.vk, eq.mods, ShortcutScheme::Windows),
                    Some(action),
                    "{cmd:?}"
                ),
                MenuCommand::Copy => {
                    assert!(is_copy_chord(eq.vk, eq.mods, ShortcutScheme::Windows))
                }
                MenuCommand::Paste => {
                    assert!(is_paste_chord(eq.vk, eq.mods, ShortcutScheme::Windows))
                }
                MenuCommand::About
                | MenuCommand::Exit
                | MenuCommand::MoveProjectUp
                | MenuCommand::MoveProjectDown
                | MenuCommand::MoveTerminalLeft
                | MenuCommand::MoveTerminalRight => {
                    unreachable!("key-less commands are skipped above")
                }
            }
        }
    }

    #[test]
    fn appkit_key_strings() {
        assert_eq!(appkit_key_equivalent(0x54).as_deref(), Some("t"));
        assert_eq!(appkit_key_equivalent(0x31).as_deref(), Some("1"));
        assert_eq!(appkit_key_equivalent(VK_OEM_COMMA).as_deref(), Some(","));
        assert_eq!(appkit_key_equivalent(VK_UP).as_deref(), Some("\u{F700}"));
        assert_eq!(appkit_key_equivalent(VK_DOWN).as_deref(), Some("\u{F701}"));
        assert_eq!(appkit_key_equivalent(VK_LEFT).as_deref(), Some("\u{F702}"));
        assert_eq!(appkit_key_equivalent(VK_RIGHT).as_deref(), Some("\u{F703}"));
        assert_eq!(appkit_key_equivalent(0x0D), None);
    }

    #[test]
    fn one_step_index_wraps_and_needs_two_projects() {
        assert_eq!(one_step_index(0, 3, true), Some(1));
        assert_eq!(one_step_index(2, 3, true), Some(0));
        assert_eq!(one_step_index(0, 3, false), Some(2));
        assert_eq!(one_step_index(1, 2, false), Some(0));
        assert_eq!(one_step_index(0, 1, true), None);
        assert_eq!(one_step_index(0, 0, false), None);
    }

    #[test]
    fn every_menu_command_has_a_title() {
        for cmd in MENU_COMMANDS {
            assert!(!cmd.title().is_empty(), "{cmd:?}");
        }
        assert_eq!(
            MenuCommand::Shortcut(ShortcutAction::OpenTerminalSettings).title(),
            "Settings…"
        );
        assert_eq!(
            MenuCommand::Shortcut(ShortcutAction::OpenShellPicker).title(),
            "New Terminal"
        );
    }

    fn all_windows_commands() -> Vec<MenuCommand> {
        WINDOWS_MENU
            .iter()
            .flat_map(|s| s.entries.iter())
            .filter_map(|e| match e {
                MenuEntry::Command(c) => Some(*c),
                MenuEntry::Separator => None,
            })
            .collect()
    }

    /// Inverse of `windows_accelerator_text`, for the round trip below.
    fn parse_accelerator(text: &str) -> (u32, KeyMods) {
        let mut mods = KeyMods::default();
        let mut key = "";
        for part in text.split('+') {
            match part {
                "Ctrl" => mods.ctrl = true,
                "Shift" => mods.shift = true,
                "Alt" => mods.alt = true,
                k => key = k,
            }
        }
        let vk = match key {
            "Left" => VK_LEFT,
            "Up" => VK_UP,
            "Right" => VK_RIGHT,
            "Down" => VK_DOWN,
            "," => VK_OEM_COMMA,
            k if k.len() == 1 => k.chars().next().unwrap() as u32,
            k => panic!("unparsable key {k:?} in {text:?}"),
        };
        (vk, mods)
    }

    #[test]
    fn about_and_exit_tags_round_trip() {
        assert_eq!(MenuCommand::About.tag(), 30);
        assert_eq!(MenuCommand::Exit.tag(), 31);
        for cmd in [MenuCommand::About, MenuCommand::Exit] {
            assert_eq!(MenuCommand::from_tag(cmd.tag()), Some(cmd));
            assert!(!MENU_COMMANDS.iter().any(|c| c.tag() == cmd.tag()));
        }
        assert_eq!(MenuCommand::About.title(), "About noriba");
        assert_eq!(MenuCommand::Exit.title(), "Exit");
        assert_eq!(
            menu_key_equivalent(MenuCommand::About, ShortcutScheme::Mac),
            None
        );
        assert_eq!(
            menu_key_equivalent(MenuCommand::Exit, ShortcutScheme::Windows),
            None
        );
    }

    #[test]
    fn windows_menu_is_file_edit_view_help_with_every_command_once() {
        let titles: Vec<_> = WINDOWS_MENU.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["File", "Edit", "View", "Help"]);
        let mut expected: Vec<MenuCommand> = MENU_COMMANDS.to_vec();
        expected.push(MenuCommand::About);
        expected.push(MenuCommand::Exit);
        let listed = all_windows_commands();
        for cmd in &expected {
            assert_eq!(
                listed.iter().filter(|c| *c == cmd).count(),
                1,
                "{cmd:?} must appear exactly once"
            );
        }
        assert_eq!(listed.len(), expected.len(), "no extra commands");
        for section in WINDOWS_MENU {
            assert!(!matches!(
                section.entries.first(),
                Some(MenuEntry::Separator)
            ));
            assert!(!matches!(
                section.entries.last(),
                Some(MenuEntry::Separator)
            ));
        }
        assert_eq!(
            WINDOWS_MENU[3].entries,
            &[MenuEntry::Command(MenuCommand::About)]
        );
        assert_eq!(
            WINDOWS_MENU[0].entries.last(),
            Some(&MenuEntry::Command(MenuCommand::Exit))
        );
    }

    #[test]
    fn toggle_sidebar_is_tag_13_and_right_before_toggle_previews_in_the_view_menu() {
        let toggle = MenuCommand::Shortcut(ShortcutAction::ToggleSidebar);
        assert_eq!(toggle.tag(), 13);
        assert_eq!(MenuCommand::from_tag(13), Some(toggle));
        assert_eq!(toggle.title(), "Toggle Sidebar");
        let view = WINDOWS_MENU
            .iter()
            .find(|s| s.title == "View")
            .expect("View menu");
        assert_eq!(
            &view.entries[view.entries.len() - 3..],
            &[
                MenuEntry::Separator,
                MenuEntry::Command(toggle),
                MenuEntry::Command(MenuCommand::Shortcut(ShortcutAction::TogglePreviews)),
            ]
        );
        assert_eq!(
            appkit_key_equivalent(0x42).as_deref(),
            Some("b"),
            "⌘B shows as b"
        );
    }

    #[test]
    fn toggle_previews_is_tag_14_right_after_toggle_sidebar_in_the_view_menu() {
        let toggle = MenuCommand::Shortcut(ShortcutAction::TogglePreviews);
        assert_eq!(toggle.tag(), 14);
        assert_eq!(MenuCommand::from_tag(14), Some(toggle));
        assert_eq!(toggle.title(), "Toggle Previews");
        assert_eq!(MENU_COMMANDS.last(), Some(&toggle));
        let view = WINDOWS_MENU
            .iter()
            .find(|s| s.title == "View")
            .expect("View menu");
        assert_eq!(view.entries.last(), Some(&MenuEntry::Command(toggle)));
        assert_eq!(
            windows_accelerator_text(toggle).as_deref(),
            Some("Ctrl+Shift+P")
        );
        assert_eq!(
            appkit_key_equivalent(0x50).as_deref(),
            Some("p"),
            "⌘P shows as p"
        );
    }

    #[test]
    fn windows_accelerator_text_matches_the_spec_table() {
        let text = |a| windows_accelerator_text(MenuCommand::Shortcut(a)).unwrap();
        assert_eq!(text(ShortcutAction::OpenShellPicker), "Ctrl+Shift+T");
        assert_eq!(text(ShortcutAction::OpenTerminalSettings), "Ctrl+,");
        assert_eq!(text(ShortcutAction::FocusPrevTerminal), "Ctrl+Shift+Left");
        assert_eq!(text(ShortcutAction::CycleProjectNext), "Ctrl+Shift+Down");
        assert_eq!(text(ShortcutAction::JumpToNextWaiting), "Ctrl+Shift+J");
        assert_eq!(text(ShortcutAction::ToggleSidebar), "Ctrl+Shift+B");
        assert_eq!(
            windows_accelerator_text(MenuCommand::Copy).as_deref(),
            Some("Ctrl+Shift+C")
        );
        assert_eq!(
            windows_accelerator_text(MenuCommand::Exit).as_deref(),
            Some("Alt+F4")
        );
        assert_eq!(windows_accelerator_text(MenuCommand::About), None);
    }

    #[test]
    fn every_windows_accelerator_text_resolves_to_its_command_in_the_router() {
        for cmd in all_windows_commands() {
            if matches!(cmd, MenuCommand::About | MenuCommand::Exit) || is_keyless(cmd) {
                continue; // About / Move have none; Alt+F4 is the OS path
            }
            let text = windows_accelerator_text(cmd)
                .unwrap_or_else(|| panic!("{cmd:?} shows no shortcut"));
            let (vk, mods) = parse_accelerator(&text);
            match cmd {
                MenuCommand::Shortcut(action) => assert_eq!(
                    key_to_shortcut(vk, mods, ShortcutScheme::Windows),
                    Some(action),
                    "{text}"
                ),
                MenuCommand::Copy => assert!(is_copy_chord(vk, mods, ShortcutScheme::Windows)),
                MenuCommand::Paste => assert!(is_paste_chord(vk, mods, ShortcutScheme::Windows)),
                MenuCommand::About
                | MenuCommand::Exit
                | MenuCommand::MoveProjectUp
                | MenuCommand::MoveProjectDown
                | MenuCommand::MoveTerminalLeft
                | MenuCommand::MoveTerminalRight => unreachable!(),
            }
        }
    }

    #[test]
    fn move_project_commands_are_tags_15_16_with_titles_and_no_key() {
        for (cmd, tag, title) in [
            (MenuCommand::MoveProjectUp, 15, "Move Project Up"),
            (MenuCommand::MoveProjectDown, 16, "Move Project Down"),
        ] {
            assert_eq!(cmd.tag(), tag);
            assert_eq!(MenuCommand::from_tag(tag), Some(cmd));
            assert_eq!(cmd.title(), title);
            assert_eq!(menu_key_equivalent(cmd, ShortcutScheme::Windows), None);
            assert_eq!(menu_key_equivalent(cmd, ShortcutScheme::Mac), None);
            assert_eq!(windows_accelerator_text(cmd), None);
        }
    }

    /// #476; `view_menu_lists_move_project_right_after_cycle_project_next`
    /// pins their place, right after Next Terminal.
    #[test]
    fn move_terminal_commands_are_tags_17_18_with_titles_and_no_key() {
        for (cmd, tag, title) in [
            (MenuCommand::MoveTerminalLeft, 17, "Move Terminal Left"),
            (MenuCommand::MoveTerminalRight, 18, "Move Terminal Right"),
        ] {
            assert_eq!(cmd.tag(), tag);
            assert_eq!(MenuCommand::from_tag(tag), Some(cmd));
            assert_eq!(cmd.title(), title);
            assert_eq!(menu_key_equivalent(cmd, ShortcutScheme::Windows), None);
            assert_eq!(menu_key_equivalent(cmd, ShortcutScheme::Mac), None);
            assert_eq!(windows_accelerator_text(cmd), None);
        }
    }

    #[test]
    fn view_menu_lists_move_project_right_after_cycle_project_next() {
        let view = WINDOWS_MENU
            .iter()
            .find(|s| s.title == "View")
            .expect("View menu");
        assert_eq!(
            view.entries,
            &[
                sc(ShortcutAction::FocusPrevTerminal),
                sc(ShortcutAction::FocusNextTerminal),
                MenuEntry::Command(MenuCommand::MoveTerminalLeft),
                MenuEntry::Command(MenuCommand::MoveTerminalRight),
                sc(ShortcutAction::JumpToNextWaiting),
                MenuEntry::Separator,
                sc(ShortcutAction::CycleProjectPrev),
                sc(ShortcutAction::CycleProjectNext),
                MenuEntry::Command(MenuCommand::MoveProjectUp),
                MenuEntry::Command(MenuCommand::MoveProjectDown),
                MenuEntry::Separator,
                sc(ShortcutAction::ToggleSidebar),
                sc(ShortcutAction::TogglePreviews),
            ]
        );
    }
}
