//! v0.5.0-mac.4 Task 5 (spec §2-2): `App::menu_item_enabled` /
//! `App::dispatch_menu` against a headless test `App`. OS-neutral — the
//! AppKit builder only translates these answers. Clipboard items are
//! exercised on macOS only (headless clipboard) in
//! `platform/macos/tests/menu.rs`; the Windows test window uses the real
//! system clipboard.

use noriba_gui::app::{App, MENU_COMMANDS, MenuCommand};
use noriba_gui::shortcut::ShortcutAction;
use noriba_gui::state::modal::Modal;
use noriba_terminal::SelectionMode;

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
        app.state().project_mru[0],
        b,
        "MRU reorder is committed at once"
    );

    app.dispatch_menu(sc(ShortcutAction::CycleProjectPrev)); // MRU [B, General]
    assert_eq!(app.state().active_project, Some(general));
    assert_eq!(app.state().project_mru[0], general);
}

#[test]
fn menu_project_cycle_follows_the_display_order() {
    let mut app = App::new_test_app().expect("test app");
    let a = app.state().projects[0].id;
    let b = app.state_mut().add_project("B".into());
    let c = app.state_mut().add_project("C".into());
    app.state_mut().set_active_project(c); // MRU [C, A, B], display [A, B, C]
    app.state_mut().set_active_project(a); // MRU [A, C, B]

    app.dispatch_menu(sc(ShortcutAction::CycleProjectNext));
    assert_eq!(app.state().active_project, Some(b), "the row below A");
    app.dispatch_menu(sc(ShortcutAction::CycleProjectNext));
    assert_eq!(app.state().active_project, Some(c));
    app.dispatch_menu(sc(ShortcutAction::CycleProjectNext));
    assert_eq!(app.state().active_project, Some(a), "wraps");
    app.dispatch_menu(sc(ShortcutAction::CycleProjectPrev));
    assert_eq!(app.state().active_project, Some(c), "wraps back");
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

// ---- MENU-002: every item does what its shortcut does ----------------------

/// A comparable, id-free picture of what a command changed: the modal
/// stack's kinds, the terminal count, and the active project / terminal as
/// positions (ids are random per app).
#[derive(Debug, PartialEq, Eq)]
struct Effect {
    modals: Vec<&'static str>,
    terminals: usize,
    active_project: Option<usize>,
    active_terminal: Option<usize>,
}

/// Project "B" (non-default, active) holding two fake terminals with the
/// first one active, so every menu item has a target and is enabled.
fn prepared_app() -> App {
    let mut app = App::new_test_app().expect("test app");
    let b = app.state_mut().add_project("B".into());
    app.state_mut().set_active_project(b);
    app.test_seed_fake_session();
    app.test_seed_fake_session();
    let first = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == b)
        .unwrap()
        .terminals[0]
        .id;
    app.state_mut().set_active_terminal(first);
    app
}

fn effect(app: &App) -> Effect {
    let state = app.state();
    let all: Vec<_> = state.projects.iter().flat_map(|p| &p.terminals).collect();
    Effect {
        modals: app
            .modal_stack()
            .iter()
            .map(|m| m.form.kind_name())
            .collect(),
        terminals: all.len(),
        active_project: state
            .projects
            .iter()
            .position(|p| Some(p.id) == state.active_project),
        active_terminal: all.iter().position(|t| Some(t.id) == state.active_terminal),
    }
}

#[test]
fn menu_items_do_what_their_shortcuts_do() {
    let actions = [
        ShortcutAction::OpenTerminalSettings,
        ShortcutAction::CloseActiveTerminal,
        ShortcutAction::OpenNewProject,
        ShortcutAction::RenameActiveProject,
        ShortcutAction::DeleteActiveProject,
        ShortcutAction::FocusPrevTerminal,
        ShortcutAction::FocusNextTerminal,
    ];
    // On macOS "New Terminal" spawns the login shell at once (a real
    // process); its no-picker behaviour is checked with the spawn path.
    let picker: &[ShortcutAction] = if cfg!(target_os = "windows") {
        &[ShortcutAction::OpenShellPicker]
    } else {
        &[]
    };

    for action in actions.into_iter().chain(picker.iter().copied()) {
        let mut by_menu = prepared_app();
        let mut by_key = prepared_app();
        let before = effect(&by_menu);
        by_menu.dispatch_menu(sc(action));
        by_key.dispatch_shortcut(action);
        let (menu, key) = (effect(&by_menu), effect(&by_key));
        assert_eq!(menu, key, "{action:?}: the menu click and the key agree");
        // Focus-next needs a second terminal; the others must change something.
        assert_ne!(menu, before, "{action:?} had no visible effect");
    }
}

#[test]
fn menu_items_open_the_modal_their_title_promises() {
    for (action, kind) in [
        (ShortcutAction::OpenTerminalSettings, "TerminalSettings"),
        (ShortcutAction::CloseActiveTerminal, "CloseTerminal"),
        (ShortcutAction::OpenNewProject, "NewProject"),
        (ShortcutAction::RenameActiveProject, "RenameProject"),
        (ShortcutAction::DeleteActiveProject, "DeleteProject"),
    ] {
        let mut app = prepared_app();
        app.dispatch_menu(sc(action));
        assert_eq!(top_modal_kind(&app), Some(kind), "{action:?}");
    }
}

#[test]
fn menu_paste_sends_the_clipboard_to_the_active_terminal() {
    let mut app = App::new_test_app().expect("test app");
    let (_tid, fake) = app.test_seed_fake_session();
    assert!(app.window().write_clipboard_text("echo from menu"));

    app.dispatch_menu(MenuCommand::Paste);

    assert_eq!(fake.lock().unwrap().outgoing(), b"echo from menu");
}

#[test]
fn menu_copy_with_a_selection_writes_exactly_the_selection() {
    let mut app = App::new_test_app().expect("test app");
    let (_tid, fake) = app.test_seed_fake_session();
    let _ = app.render();
    let from = app.test_cell_center_px(0, 0).expect("laid out");
    let to = app.test_cell_center_px(4, 0).expect("laid out");
    fake.lock().unwrap().push_incoming(b"alpha beta");
    app.test_pump_all_sessions();
    app.begin_selection(from.0, from.1, SelectionMode::Character);
    app.update_selection(to.0, to.1);
    let selected = app.selected_text().expect("a selection exists");
    assert_eq!(selected, "alpha");
    assert!(app.window().write_clipboard_text("keep"));
    assert!(app.menu_item_enabled(MenuCommand::Copy));

    app.dispatch_menu(MenuCommand::Copy);

    assert_eq!(app.window().read_clipboard_text().as_deref(), Some("alpha"));
}

#[test]
fn next_waiting_terminal_is_enabled_only_when_something_waits() {
    let mut app = prepared_app();
    assert!(!app.menu_item_enabled(sc(ShortcutAction::JumpToNextWaiting)));
    let (_tid, fake) = app.test_seed_fake_session_inactive();
    fake.lock().unwrap().push_incoming(b"\x1b]9;hi\x07");
    app.test_pump_all_sessions();
    app.test_run_notification_syncs();
    assert!(app.menu_item_enabled(sc(ShortcutAction::JumpToNextWaiting)));
}

#[test]
fn about_opens_once_and_closes_with_enter_escape_or_ok() {
    let mut app = App::new_test_app().expect("test app");
    app.open_about();
    assert_eq!(top_modal_kind(&app), Some("About"));
    app.open_about();
    assert_eq!(app.modal_stack().len(), 1, "a second About never stacks");
    for close in [0usize, 1, 2] {
        if app.modal_stack().is_empty() {
            app.open_about();
        }
        match close {
            0 => app.confirm_top_modal(),
            1 => app.close_top_modal_cancel(),
            _ => {
                let _ = app.dispatch(noriba_gui::dispatch::WidgetAction::ModalPrimary);
            }
        }
        finish_modal_animation(&mut app);
        assert!(app.modal_stack().is_empty(), "close path {close}");
    }
}

/// Run the modal's closing animation to its end (copied from
/// `tests/exit_request.rs`).
fn finish_modal_animation(app: &mut App) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !app.modal_stack().is_empty() && std::time::Instant::now() < deadline {
        app.drive_modal_animation();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn menu_about_opens_the_about_modal() {
    let mut app = App::new_test_app().expect("test app");
    assert!(app.menu_item_enabled(MenuCommand::About));
    app.dispatch_menu(MenuCommand::About);
    assert_eq!(top_modal_kind(&app), Some("About"));
}

#[test]
fn menu_exit_quits_at_once_without_terminals() {
    let mut app = App::new_test_app().expect("test app");
    assert!(app.menu_item_enabled(MenuCommand::Exit));
    app.dispatch_menu(MenuCommand::Exit);
    assert!(app.modal_stack().is_empty());
    assert_eq!(app.window().test_quit_requests(), 1);
}

#[test]
fn menu_exit_with_a_live_terminal_asks_first() {
    let mut app = App::new_test_app().expect("test app");
    let _ = app.test_seed_fake_session();
    app.dispatch_menu(MenuCommand::Exit);
    assert_eq!(top_modal_kind(&app), Some("ExitApp"));
    assert_eq!(app.window().test_quit_requests(), 0);
}

#[test]
fn menu_commands_do_nothing_while_a_modal_is_open() {
    let mut app = App::new_test_app().expect("test app");
    let _ = app.test_seed_fake_session();
    app.open_about();
    for cmd in [MenuCommand::About, MenuCommand::Exit] {
        assert!(!app.menu_item_enabled(cmd), "{cmd:?}");
        app.dispatch_menu(cmd);
    }
    assert_eq!(app.modal_stack().len(), 1);
    assert_eq!(top_modal_kind(&app), Some("About"));
    assert_eq!(app.window().test_quit_requests(), 0);
}

#[test]
fn toggle_sidebar_menu_item_is_enabled_and_toggles_once() {
    let mut app = App::new_test_app().expect("test app");
    let toggle = sc(ShortcutAction::ToggleSidebar);
    assert!(
        app.menu_item_enabled(toggle),
        "enabled even with no terminal"
    );
    app.dispatch_menu(toggle);
    assert!(app.state().sidebar_collapsed);
    app.dispatch_menu(toggle);
    assert!(!app.state().sidebar_collapsed);
    app.push_modal(Modal::new_project());
    assert!(!app.menu_item_enabled(toggle));
    app.dispatch_menu(toggle);
    assert!(
        !app.state().sidebar_collapsed,
        "a modal blocks the menu item"
    );
}

#[test]
fn toggle_previews_menu_item_is_enabled_only_with_two_rows_and_toggles_once() {
    let mut app = App::new_test_app().expect("test app");
    let toggle = sc(ShortcutAction::TogglePreviews);
    assert!(!app.menu_item_enabled(toggle), "no terminal");
    app.test_seed_fake_session();
    assert!(!app.menu_item_enabled(toggle), "one row");
    app.test_seed_fake_session();
    assert!(app.menu_item_enabled(toggle), "two rows");
    let hidden = |app: &App| {
        let pid = app.state().active_project.unwrap();
        app.state()
            .projects
            .iter()
            .find(|p| p.id == pid)
            .unwrap()
            .previews_hidden
            .is_some()
    };
    app.dispatch_menu(toggle);
    assert!(hidden(&app));
    app.dispatch_menu(toggle);
    assert!(!hidden(&app));
    app.push_modal(Modal::new_project());
    assert!(!app.menu_item_enabled(toggle));
    app.dispatch_menu(toggle);
    assert!(!hidden(&app), "a modal blocks the menu item");
}
