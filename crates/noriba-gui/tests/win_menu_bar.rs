#![cfg(target_os = "windows")]
//! v0.4.24: the Windows menu bar through the real `wnd_proc` and `Runner`
//! (spec §3). The test window gets the production menu from
//! `Window::test_install_menu`; it is a hidden no-activate window.

use std::sync::{Arc, Mutex};

use noriba_gui::app::{App, MenuCommand, MenuEntry, WINDOWS_MENU};
use noriba_gui::shortcut::ShortcutAction;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::modal::Modal;
use noriba_gui::window::test_synth::{HandlerHarness, KeyState, install_handler_for_test};
use noriba_gui::window::{Runner, Window, menu_item_label};
use noriba_pty::FakePty;
use windows::Win32::UI::WindowsAndMessaging::{
    GetMenu, GetMenuItemCount, GetMenuItemID, GetMenuState, GetMenuStringW, GetSubMenu,
    GetSystemMenu, HMENU, MF_BYCOMMAND, MF_BYPOSITION, MF_GRAYED, MF_SEPARATOR, SC_CLOSE,
    SC_KEYMENU, WM_COMMAND, WM_INITMENUPOPUP, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const VK_F10: u32 = 0x79;

struct Bar {
    h: HandlerHarness<Runner>,
    fake: Option<(TerminalId, Arc<Mutex<FakePty>>)>,
}

fn bar(with_terminal: bool) -> Bar {
    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    window.test_install_menu();
    let mut app = App::new_test_app_on(window, Default::default(), Vec::new()).expect("test app");
    let fake = with_terminal.then(|| app.test_seed_fake_session());
    let h = install_handler_for_test(window, Runner::new(app));
    Bar { h, fake }
}

impl Bar {
    fn app(&self) -> &App {
        self.h.handler().app()
    }
    fn top_modal_kind(&self) -> Option<&'static str> {
        self.app().modal_stack().last().map(|m| m.form.kind_name())
    }
    fn menu(&self) -> HMENU {
        unsafe { GetMenu(self.h.hwnd()) }
    }
    fn popup(&self, pos: i32) -> HMENU {
        unsafe { GetSubMenu(self.menu(), pos) }
    }
    /// Send WM_INITMENUPOPUP for top-level menu `pos` and return whether
    /// each command id is greyed.
    fn greyed_after_init(&mut self, pos: i32) -> Vec<(isize, bool)> {
        let popup = self.popup(pos);
        self.h
            .send(WM_INITMENUPOPUP, popup.0 as usize, pos as isize);
        let n = unsafe { GetMenuItemCount(Some(popup)) };
        (0..n)
            .filter_map(|i| {
                let id = unsafe { GetMenuItemID(popup, i) };
                (id != 0 && id != u32::MAX).then(|| {
                    let state = unsafe { GetMenuState(popup, id, MF_BYCOMMAND) };
                    (id as isize, state & MF_GRAYED.0 != 0)
                })
            })
            .collect()
    }
    fn outgoing(&self) -> Vec<u8> {
        self.fake
            .as_ref()
            .map(|(_, f)| f.lock().unwrap().outgoing().to_vec())
            .unwrap_or_default()
    }
}

fn menu_string(menu: HMENU, pos: u32) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetMenuStringW(menu, pos, Some(&mut buf), MF_BYPOSITION) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn sc(a: ShortcutAction) -> isize {
    MenuCommand::Shortcut(a).tag()
}

#[test]
fn menu_bar_matches_windows_menu_with_accelerators() {
    let b = bar(false);
    let menu = b.menu();
    assert!(!menu.is_invalid(), "test_install_menu attached a menu");
    let count = unsafe { GetMenuItemCount(Some(menu)) };
    assert_eq!(count as usize, WINDOWS_MENU.len());
    for (pos, section) in WINDOWS_MENU.iter().enumerate() {
        assert_eq!(menu_string(menu, pos as u32), section.title);
        let popup = b.popup(pos as i32);
        assert_eq!(
            unsafe { GetMenuItemCount(Some(popup)) } as usize,
            section.entries.len()
        );
        for (i, entry) in section.entries.iter().enumerate() {
            match entry {
                MenuEntry::Separator => {
                    let state = unsafe { GetMenuState(popup, i as u32, MF_BYPOSITION) };
                    assert!(state & MF_SEPARATOR.0 != 0, "{} #{i}", section.title);
                }
                MenuEntry::Command(cmd) => {
                    assert_eq!(
                        unsafe { GetMenuItemID(popup, i as i32) } as isize,
                        cmd.tag()
                    );
                    assert_eq!(menu_string(popup, i as u32), menu_item_label(*cmd));
                }
            }
        }
    }
    assert_eq!(
        menu_item_label(MenuCommand::Shortcut(ShortcutAction::OpenShellPicker)),
        "New Terminal\tCtrl+Shift+T"
    );
    assert_eq!(menu_item_label(MenuCommand::Exit), "Exit\tAlt+F4");
    assert_eq!(menu_item_label(MenuCommand::About), "About noriba");
}

#[test]
fn init_menu_popup_greys_what_the_app_cannot_run() {
    let mut b = bar(false);
    let file = b.greyed_after_init(0);
    let greyed = |list: &[(isize, bool)], tag: isize| {
        list.iter()
            .find(|(id, _)| *id == tag)
            .map(|(_, g)| *g)
            .expect("listed")
    };
    // Seeded: the default project, no terminal.
    assert!(!greyed(&file, sc(ShortcutAction::OpenShellPicker)));
    assert!(greyed(&file, sc(ShortcutAction::CloseActiveTerminal)));
    assert!(greyed(&file, sc(ShortcutAction::RenameActiveProject)));
    assert!(greyed(&file, sc(ShortcutAction::DeleteActiveProject)));
    assert!(!greyed(&file, sc(ShortcutAction::OpenTerminalSettings)));
    assert!(!greyed(&file, MenuCommand::Exit.tag()));
    let edit = b.greyed_after_init(1);
    assert!(greyed(&edit, MenuCommand::Copy.tag()));
    assert!(greyed(&edit, MenuCommand::Paste.tag()));
    let help = b.greyed_after_init(3);
    assert!(!greyed(&help, MenuCommand::About.tag()));

    // With a modal open everything is greyed.
    b.h.send(WM_COMMAND, MenuCommand::About.tag() as usize, 0);
    assert_eq!(b.top_modal_kind(), Some("About"));
    for pos in 0..4 {
        for (id, g) in b.greyed_after_init(pos) {
            assert!(g, "menu {pos} id {id} greyed under a modal");
        }
    }
}

#[test]
fn wm_command_runs_each_item_once() {
    let cases: [(isize, Option<&str>); 5] = [
        (sc(ShortcutAction::OpenNewProject), Some("NewProject")),
        (
            sc(ShortcutAction::OpenTerminalSettings),
            Some("TerminalSettings"),
        ),
        (
            sc(ShortcutAction::CloseActiveTerminal),
            Some("CloseTerminal"),
        ),
        (MenuCommand::About.tag(), Some("About")),
        (MenuCommand::Exit.tag(), Some("ExitApp")),
    ];
    for (tag, want) in cases {
        let mut b = bar(true);
        b.h.send(WM_COMMAND, tag as usize, 0);
        assert_eq!(b.top_modal_kind(), want, "tag {tag}");
        assert_eq!(b.app().modal_stack().len(), 1, "tag {tag} ran once");
        drop(b); // only one HandlerHarness may live on a thread
    }
    let mut b = bar(false);
    b.h.send(WM_COMMAND, sc(ShortcutAction::ToggleSidebar) as usize, 0);
    assert!(b.app().state().sidebar_collapsed, "Toggle Sidebar ran once");
    drop(b);
    let mut b = bar(true);
    b.h.send(WM_COMMAND, 9999, 0);
    assert_eq!(b.top_modal_kind(), None, "unknown id is ignored");
}

#[test]
fn wm_command_from_a_control_or_accelerator_is_ignored() {
    let mut b = bar(true);
    let about = MenuCommand::About.tag() as usize;
    b.h.send(WM_COMMAND, (1 << 16) | about, 0); // accelerator notification
    assert_eq!(b.top_modal_kind(), None);
    b.h.send(WM_COMMAND, about, 0x1234); // control notification (lparam = HWND)
    assert_eq!(b.top_modal_kind(), None);
}

#[test]
fn init_menu_popup_matches_menu_item_enabled_in_every_state() {
    let mut b = bar(false);
    let check = |b: &mut Bar, state: &str| -> Vec<(isize, bool)> {
        let mut all = Vec::new();
        for pos in 0..4 {
            for (id, greyed) in b.greyed_after_init(pos) {
                let cmd = MenuCommand::from_tag(id).expect("menu id is a command tag");
                assert_eq!(
                    greyed,
                    !b.app().menu_item_enabled(cmd),
                    "{state}: {cmd:?} (menu {pos})"
                );
                all.push((id, greyed));
            }
        }
        all
    };
    let greyed = |list: &[(isize, bool)], tag: isize| {
        list.iter()
            .find(|(id, _)| *id == tag)
            .map(|(_, g)| *g)
            .expect("listed")
    };

    // (a) default project, no terminal.
    let a = check(&mut b, "default project, no terminal");
    assert!(greyed(&a, sc(ShortcutAction::CloseActiveTerminal)));
    assert!(greyed(&a, MenuCommand::Paste.tag()));

    // (b) a live terminal: Close and Paste ungreyed.
    b.h.handler_mut().app_mut().test_seed_fake_session();
    b.h.handler_mut().app_mut().test_seed_fake_session();
    let s = check(&mut b, "two live terminals");
    assert!(!greyed(&s, sc(ShortcutAction::CloseActiveTerminal)));
    assert!(!greyed(&s, MenuCommand::Paste.tag()));
    assert!(!greyed(&s, sc(ShortcutAction::FocusNextTerminal)));

    // (c) a non-default active project: Rename / Delete / project cycling.
    {
        let app = b.h.handler_mut().app_mut();
        let pid = app.state_mut().add_project("B".into());
        app.state_mut().set_active_project(pid);
    }
    let c = check(&mut b, "non-default active project");
    assert!(!greyed(&c, sc(ShortcutAction::RenameActiveProject)));
    assert!(!greyed(&c, sc(ShortcutAction::DeleteActiveProject)));
    assert!(!greyed(&c, sc(ShortcutAction::CycleProjectNext)));
    assert!(!greyed(&c, sc(ShortcutAction::CycleProjectPrev)));

    // (d) a modal open: everything greyed.
    b.h.handler_mut().app_mut().push_modal(Modal::new_project());
    let d = check(&mut b, "modal open");
    assert!(d.iter().all(|(_, g)| *g), "all greyed under a modal");
}

#[test]
fn system_menu_popup_is_left_alone() {
    let mut b = bar(false);
    let sys = unsafe { GetSystemMenu(b.h.hwnd(), false) };
    // HIWORD(lparam) = 1 marks the window (system) menu.
    b.h.send(WM_INITMENUPOPUP, sys.0 as usize, 1 << 16);
    let state = unsafe { GetMenuState(sys, SC_CLOSE, MF_BYCOMMAND) };
    assert_eq!(state & MF_GRAYED.0, 0, "Close stays enabled");
}

#[test]
fn sc_keymenu_and_f10_are_swallowed_and_f10_reaches_the_shell() {
    // Proves the sends below return (a send that reached DefWindowProc's
    // SC_KEYMENU handling would block in the menu loop and hang the test)
    // and that F10 reaches the shell. Whether a real window enters the menu
    // loop is the manual row WEV-017.
    let mut b = bar(true);
    b.h.send(WM_SYSCOMMAND, SC_KEYMENU as usize, 0); // bare Alt
    b.h.send(WM_SYSCOMMAND, SC_KEYMENU as usize, 0x20); // Alt+Space
    {
        let _keys = KeyState::set(0);
        b.h.send(WM_SYSKEYDOWN, VK_F10 as usize, 0x0044_0001);
        b.h.send(WM_SYSKEYUP, VK_F10 as usize, 0xC044_0001u32 as isize);
    }
    b.h.pump();
    assert!(
        b.outgoing().windows(5).any(|w| w == b"\x1b[21~"),
        "F10 still reaches the shell: {:?}",
        b.outgoing()
    );
    assert_eq!(b.top_modal_kind(), None);
}

#[test]
fn installing_the_menu_shrinks_the_client_area_the_app_sees() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let window = Window::create_test_with_real_proc().expect("window");
    let mut before = RECT::default();
    unsafe { GetClientRect(window.hwnd(), &mut before) }.unwrap();
    window.test_install_menu();
    let mut after = RECT::default();
    unsafe { GetClientRect(window.hwnd(), &mut after) }.unwrap();
    assert!(
        after.bottom < before.bottom,
        "the menu bar takes client height"
    );
    // `Window::client_size` (what the resize path reads) is the real client
    // rect, never `adjust_client_to_outer`'s one-line estimate.
    assert_eq!(
        window.client_size(),
        (after.right as u32, after.bottom as u32)
    );
}
