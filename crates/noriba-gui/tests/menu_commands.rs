//! v0.5.0-mac.4 Task 5 (spec §2-2): `App::menu_item_enabled` /
//! `App::dispatch_menu` against a headless test `App`. OS-neutral — the
//! AppKit builder only translates these answers. Clipboard items are
//! exercised on macOS only (headless clipboard) in
//! `platform/macos/tests/menu.rs`; the Windows test window uses the real
//! system clipboard.

use noriba_gui::app::{App, MENU_COMMANDS, MenuCommand};
use noriba_gui::shortcut::ShortcutAction;
use noriba_gui::state::modal::Modal;

fn sc(action: ShortcutAction) -> MenuCommand {
    MenuCommand::Shortcut(action)
}

fn top_modal_kind(app: &App) -> Option<&'static str> {
    app.modal_stack().last().map(|m| m.form.kind_name())
}

#[test]
fn seeded_app_without_terminals_enables_only_what_has_a_target() {
    // Seeded: one default project ("General"), no terminal.
    let app = App::new_test_app().expect("test app");
    assert!(app.menu_item_enabled(sc(ShortcutAction::OpenNewProject)));
    assert!(app.menu_item_enabled(sc(ShortcutAction::OpenTerminalSettings)));
    assert!(app.menu_item_enabled(sc(ShortcutAction::OpenShellPicker)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::CloseActiveTerminal)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::RenameActiveProject)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::DeleteActiveProject)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::FocusPrevTerminal)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::FocusNextTerminal)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::CycleProjectPrev)));
    assert!(!app.menu_item_enabled(sc(ShortcutAction::CycleProjectNext)));
    assert!(!app.menu_item_enabled(MenuCommand::Copy));
    assert!(!app.menu_item_enabled(MenuCommand::Paste));
}

#[test]
fn active_terminal_enables_close_and_paste_but_not_copy_without_selection() {
    let mut app = App::new_test_app().expect("test app");
    app.test_seed_fake_session();
    assert!(app.menu_item_enabled(sc(ShortcutAction::CloseActiveTerminal)));
    assert!(app.menu_item_enabled(MenuCommand::Paste));
    assert!(!app.menu_item_enabled(MenuCommand::Copy));
    // One terminal: nothing to focus-cycle to.
    assert!(!app.menu_item_enabled(sc(ShortcutAction::FocusNextTerminal)));
    app.test_seed_fake_session();
    assert!(app.menu_item_enabled(sc(ShortcutAction::FocusNextTerminal)));
}

#[test]
fn every_menu_item_is_disabled_while_a_modal_is_shown() {
    let mut app = App::new_test_app().expect("test app");
    app.test_seed_fake_session();
    app.push_modal(Modal::new_project());
    for cmd in MENU_COMMANDS {
        assert!(
            !app.menu_item_enabled(cmd),
            "{cmd:?} must be disabled under a modal"
        );
    }
}

#[test]
fn non_default_active_project_enables_rename_delete_and_cycling() {
    let mut app = App::new_test_app().expect("test app");
    let pid = app.state_mut().add_project("B".into());
    app.state_mut().set_active_project(pid);
    assert!(app.menu_item_enabled(sc(ShortcutAction::RenameActiveProject)));
    assert!(app.menu_item_enabled(sc(ShortcutAction::DeleteActiveProject)));
    assert!(app.menu_item_enabled(sc(ShortcutAction::CycleProjectPrev)));
    assert!(app.menu_item_enabled(sc(ShortcutAction::CycleProjectNext)));
}

#[test]
fn menu_project_cycle_steps_once_and_commits_immediately() {
    let mut app = App::new_test_app().expect("test app");
    let general = app.state().projects[0].id;
    let b = app.state_mut().add_project("B".into()); // [General, B], General active

    app.dispatch_menu(sc(ShortcutAction::CycleProjectNext));
    assert_eq!(app.state().active_project, Some(b));
    assert_eq!(
        app.state().projects[0].id,
        b,
        "MRU reorder is committed at once"
    );

    app.dispatch_menu(sc(ShortcutAction::CycleProjectPrev)); // [B, General]
    assert_eq!(app.state().active_project, Some(general));
    assert_eq!(app.state().projects[0].id, general);
}

#[test]
fn menu_new_project_opens_its_modal() {
    let mut app = App::new_test_app().expect("test app");
    app.dispatch_menu(sc(ShortcutAction::OpenNewProject));
    assert_eq!(top_modal_kind(&app), Some("NewProject"));
}

#[test]
fn menu_command_under_a_modal_does_nothing() {
    let mut app = App::new_test_app().expect("test app");
    app.push_modal(Modal::new_project());
    app.dispatch_menu(sc(ShortcutAction::OpenNewProject));
    app.dispatch_menu(sc(ShortcutAction::OpenTerminalSettings));
    assert_eq!(app.modal_stack().len(), 1);
    assert_eq!(top_modal_kind(&app), Some("NewProject"));
}
