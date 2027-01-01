//! The installed main menu, walked as `NSMenuItem`s (v0.4.18 Task 9).
//!
//! Nothing here clicks or performs an item: Hide / Minimize / Full Screen /
//! Quit are proven by their title, key equivalent and action alone (spec
//! §9.1, global constraints).

use objc2::ClassType;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSEventModifierFlags as F, NSMenu, NSMenuItem, NSWindow};
use objc2_foundation::NSObjectProtocol;

use noriba_gallery::primitives::KeyMods;
use noriba_gui::app::{MenuCommand, appkit_key_equivalent, menu_key_equivalent};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::side_effects;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::shortcut::{ShortcutAction, ShortcutScheme};

type Listing = Vec<(String, String, F)>;

fn items(menu: &NSMenu) -> Vec<Retained<NSMenuItem>> {
    menu.itemArray().to_vec()
}

fn top_level(h: &MacHarness) -> Vec<(String, Retained<NSMenu>)> {
    let main = h.main.app.mainMenu().expect("main menu");
    items(&main)
        .into_iter()
        .map(|i| (i.title().to_string(), i.submenu().expect("submenu")))
        .collect()
}

fn menu_named(h: &MacHarness, name: &str) -> Retained<NSMenu> {
    top_level(h)
        .into_iter()
        .find(|(t, _)| t == name)
        .unwrap_or_else(|| panic!("no {name} menu"))
        .1
}

/// (title, key equivalent, modifier mask) of every non-separator item.
fn listing(menu: &NSMenu) -> Listing {
    items(menu)
        .into_iter()
        .filter(|i| !i.isSeparatorItem())
        .map(|i| {
            (
                i.title().to_string(),
                i.keyEquivalent().to_string(),
                i.keyEquivalentModifierMask(),
            )
        })
        .collect()
}

/// Asserts `expected` appears in `installed` in order (AppKit injects its
/// own Edit / Window items after `finishLaunching`, e.g. AutoFill, Start
/// Dictation, Emoji & Symbols, the window list, tiling).
fn assert_in_order(installed: &Listing, expected: &Listing) {
    let mut it = installed.iter();
    for want in expected {
        assert!(
            it.any(|got| got == want),
            "missing or out of order: {want:?} in {installed:?}"
        );
    }
}

fn row(title: &str, key: &str, mask: F) -> (String, String, F) {
    (title.to_string(), key.to_string(), mask)
}

fn mods_to_flags(m: KeyMods) -> F {
    let mut f = F::empty();
    if m.cmd {
        f |= F::Command;
    }
    if m.shift {
        f |= F::Shift;
    }
    if m.alt {
        f |= F::Option;
    }
    if m.ctrl {
        f |= F::Control;
    }
    f
}

/// What the menu builder is expected to install for a noriba command: its
/// title plus the Mac shortcut table's key and modifiers, translated
/// independently of `platform::macos::menu`.
fn noriba_row(cmd: MenuCommand) -> (String, String, F) {
    let eq = menu_key_equivalent(cmd, ShortcutScheme::Mac)
        .unwrap_or_else(|| panic!("{cmd:?} has a Mac key equivalent"));
    let key = appkit_key_equivalent(eq.vk).unwrap_or_else(|| panic!("{cmd:?} key is displayable"));
    (cmd.title().to_string(), key, mods_to_flags(eq.mods))
}

fn shortcut(a: ShortcutAction) -> MenuCommand {
    MenuCommand::Shortcut(a)
}

fn find_action(h: &MacHarness, key: &str, mask: F) -> Option<Sel> {
    top_level(h)
        .iter()
        .flat_map(|(_, m)| items(m))
        .find(|i| i.keyEquivalent().to_string() == key && i.keyEquivalentModifierMask() == mask)
        .and_then(|i| i.action())
}

pub fn menu001_menu_bar_matches_the_spec() {
    let h = MacHarness::new();
    let names: Vec<String> = top_level(&h).into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        names,
        ["noriba", "Shell", "Edit", "View", "Window"],
        "no Help menu"
    );
    let cmd = F::Command;
    let left = "\u{F702}";
    let right = "\u{F703}";
    let up = "\u{F700}";
    let down = "\u{F701}";

    // The Mac table's keys, spelled out so a wrong table entry is caught
    // here as well as by the builder-derived rows below.
    let new_terminal = noriba_row(shortcut(ShortcutAction::OpenShellPicker));
    assert_eq!(new_terminal, row("New Terminal", "t", cmd));

    // noriba: AppKit adds nothing, so it must match exactly.
    let app_menu = listing(&menu_named(&h, "noriba"));
    let settings = noriba_row(shortcut(ShortcutAction::OpenTerminalSettings));
    assert_eq!(settings, row("Settings…", ",", cmd));
    assert_eq!(
        app_menu,
        vec![
            row("About noriba", "", F::empty()),
            settings,
            row("Hide noriba", "h", cmd),
            row("Hide Others", "h", cmd | F::Option),
            row("Show All", "", F::empty()),
            row("Quit noriba", "q", cmd),
        ]
    );

    // Shell: exact (AppKit adds nothing).
    assert_eq!(
        listing(&menu_named(&h, "Shell")),
        vec![
            noriba_row(shortcut(ShortcutAction::OpenShellPicker)),
            noriba_row(shortcut(ShortcutAction::CloseActiveTerminal)),
            noriba_row(shortcut(ShortcutAction::OpenNewProject)),
            noriba_row(shortcut(ShortcutAction::RenameActiveProject)),
            noriba_row(shortcut(ShortcutAction::DeleteActiveProject)),
        ]
    );
    assert_eq!(
        listing(&menu_named(&h, "Shell")),
        vec![
            row("New Terminal", "t", cmd),
            row("Close Terminal", "w", cmd),
            row("New Project", "n", cmd),
            row("Edit Project", "r", cmd),
            row("Delete Project", "d", cmd),
        ],
        "the Mac table's literal keys"
    );

    // Edit: Copy / Paste first; AppKit may append its own items.
    let edit = listing(&menu_named(&h, "Edit"));
    assert_in_order(
        &edit,
        &vec![
            noriba_row(MenuCommand::Copy),
            noriba_row(MenuCommand::Paste),
        ],
    );
    assert_in_order(&edit, &vec![row("Copy", "c", cmd), row("Paste", "v", cmd)]);
    assert_eq!(
        &edit[..3],
        &[
            row("Copy", "c", cmd),
            row("Paste", "v", cmd),
            row("Select All", "a", cmd),
        ],
        "Copy, Paste and Select All lead the Edit menu"
    );
    // v0.5.0: Select All is the page's (nil target, AppKit's selectAll:).
    let select_all = items(&menu_named(&h, "Edit"))
        .into_iter()
        .find(|i| i.title().to_string() == "Select All")
        .expect("Select All");
    assert_eq!(select_all.action(), Some(objc2::sel!(selectAll:)));
    assert!(select_all.target().is_none(), "nil target");

    // View: AppKit adds its own fn-F "Enter Full Screen" after ours, so the
    // list is checked in order, and the ten noriba items must lead
    // (Move Terminal Left / Right, #476, and Move Project Up / Down, #239, are menu-only: no key equivalent).
    let view = listing(&menu_named(&h, "View"));
    let expected_view = vec![
        noriba_row(shortcut(ShortcutAction::FocusPrevTerminal)),
        noriba_row(shortcut(ShortcutAction::FocusNextTerminal)),
        row("Move Terminal Left", "", F::empty()),
        row("Move Terminal Right", "", F::empty()),
        noriba_row(shortcut(ShortcutAction::JumpToNextWaiting)),
        noriba_row(shortcut(ShortcutAction::CycleProjectPrev)),
        noriba_row(shortcut(ShortcutAction::CycleProjectNext)),
        row("Move Project Up", "", F::empty()),
        row("Move Project Down", "", F::empty()),
        noriba_row(shortcut(ShortcutAction::ToggleSidebar)),
        row("Enter Full Screen", "f", cmd | F::Control),
    ];
    assert_in_order(&view, &expected_view);
    assert_eq!(&view[..10], &expected_view[..10], "noriba items lead View");
    assert_in_order(
        &view,
        &vec![
            row("Previous Terminal", left, cmd),
            row("Next Terminal", right, cmd),
            row("Move Terminal Left", "", F::empty()),
            row("Move Terminal Right", "", F::empty()),
            row("Next Waiting Terminal", "j", cmd),
            row("Previous Project", up, cmd),
            row("Next Project", down, cmd),
            row("Move Project Up", "", F::empty()),
            row("Move Project Down", "", F::empty()),
            row("Toggle Sidebar", "b", cmd),
            row("Enter Full Screen", "f", cmd | F::Control),
        ],
    );
    assert_eq!(
        view[..10].iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        [
            "Previous Terminal",
            "Next Terminal",
            "Move Terminal Left",
            "Move Terminal Right",
            "Next Waiting Terminal",
            "Previous Project",
            "Next Project",
            "Move Project Up",
            "Move Project Down",
            "Toggle Sidebar"
        ]
    );

    // Window: AppKit appends the window list etc.
    assert_in_order(
        &listing(&menu_named(&h, "Window")),
        &vec![
            row("Minimize", "m", cmd),
            row("Zoom", "", F::empty()),
            row("Bring All to Front", "", F::empty()),
        ],
    );

    assert!(
        !NSWindow::allowsAutomaticWindowTabbing(h.mtm),
        "no Show Tab Bar / Merge All Windows"
    );
    for (name, menu) in top_level(&h) {
        for t in listing(&menu).iter().map(|r| r.0.as_str()) {
            assert!(
                !matches!(t, "Show Tab Bar" | "Merge All Windows"),
                "{name} ▸ {t}"
            );
        }
    }
}

pub fn menu004_standard_items_are_wired_to_appkit_actions() {
    let h = MacHarness::new();
    let menus = top_level(&h);
    let want: [(&str, &str, Sel); 7] = [
        ("noriba", "Hide noriba", sel!(hide:)),
        ("noriba", "Hide Others", sel!(hideOtherApplications:)),
        ("noriba", "Show All", sel!(unhideAllApplications:)),
        ("Window", "Minimize", sel!(performMiniaturize:)),
        ("Window", "Zoom", sel!(performZoom:)),
        ("View", "Enter Full Screen", sel!(toggleFullScreen:)),
        ("Window", "Bring All to Front", sel!(arrangeInFront:)),
    ];
    for (menu, title, action) in want {
        let m = &menus.iter().find(|(t, _)| t == menu).unwrap().1;
        let item = items(m)
            .into_iter()
            .find(|i| i.title().to_string() == title)
            .unwrap_or_else(|| panic!("{menu} ▸ {title}"));
        assert_eq!(item.action(), Some(action), "{title}");
        assert!(
            item.target().is_none(),
            "{title} goes up the responder chain"
        );
    }
    // v0.4.24: About is a noriba item that opens noriba's own dialog.
    let noriba = &menus.iter().find(|(t, _)| t == "noriba").unwrap().1;
    let about = items(noriba)
        .into_iter()
        .find(|i| i.title().to_string() == "About noriba")
        .expect("About noriba");
    assert_eq!(about.action(), Some(sel!(menuAction:)));
    assert_eq!(about.tag(), MenuCommand::About.tag());
    assert!(about.target().is_some(), "About targets MenuTarget");
    let windows_menu = h.main.app.windowsMenu().expect("windows menu");
    assert!(std::ptr::eq(
        &*windows_menu,
        &*menus.iter().find(|(t, _)| t == "Window").unwrap().1
    ));
}

pub fn key004_appkit_chords_resolve_to_their_menu_actions() {
    let h = MacHarness::new();
    assert_eq!(
        find_action(&h, "f", F::Command | F::Control),
        Some(sel!(toggleFullScreen:))
    );
    assert_eq!(find_action(&h, "h", F::Command), Some(sel!(hide:)));
    assert_eq!(
        find_action(&h, "m", F::Command),
        Some(sel!(performMiniaturize:))
    );
    assert_eq!(find_action(&h, "q", F::Command), Some(sel!(terminate:)));
}

/// Drops notices driven by timers or the OS (sheet attach, tick threads,
/// power state) that can land in the same window as the action under test
/// but can never be caused by `selectAll:`; input-like variants are kept.
fn input_dispatches(all: Vec<PendingInput>) -> Vec<PendingInput> {
    all.into_iter()
        .filter(|p| {
            !matches!(
                p,
                PendingInput::Occluded(_)
                    | PendingInput::AnimTick
                    | PendingInput::BlinkTick
                    | PendingInput::PowerSource(_)
                    | PendingInput::LowPowerMode(_)
            )
        })
        .collect()
}

/// MEV-039 (v0.5.0): Edit > Select All (nil target, `selectAll:`) is
/// answered by the terminal view and by a sheet's `ModalView` with a silent
/// no-op, so with either first responder the item auto-enables and Cmd+A
/// neither beeps nor does anything. No harness window is ever key, so the
/// nil-target search AppKit runs from the key window is replayed with the
/// first responder as the explicit target.
pub fn mev039_select_all_is_a_silent_no_op_on_the_terminal_and_sheet_views() {
    let h = MacHarness::new();
    let (_, pty) = h.seed_fake_session();
    h.render();
    let select_all = items(&menu_named(&h, "Edit"))
        .into_iter()
        .find(|i| i.title().to_string() == "Select All")
        .expect("Select All");
    let action = sel!(selectAll:);

    // Validation as AppKit does it: the target found for the action is the
    // first responder itself, and it has no validateMenuItem: of its own,
    // so the item is enabled. Then the action is sent and does nothing.
    let check = |window: &NSWindow, what: &str| {
        let responder = window.firstResponder().expect("first responder");
        assert!(
            responder.respondsToSelector(action),
            "{what} implements selectAll:"
        );
        assert!(
            !responder.respondsToSelector(sel!(validateMenuItem:)),
            "{what} has no validateMenuItem:, so the item auto-enables"
        );
        // SAFETY: main thread; `selectAll:` takes one optional sender.
        let target = unsafe {
            h.main
                .app
                .targetForAction_to_from(action, Some(&responder), Some(&select_all))
        };
        let target = target.unwrap_or_else(|| panic!("{what} answers selectAll:"));
        let responder_obj: &objc2::runtime::AnyObject = &responder;
        assert!(
            std::ptr::eq(&*target, responder_obj),
            "{what} is the target"
        );
        h.take_dispatched();
        h.take_key_routed();
        side_effects::take_for_test();
        // SAFETY: as above; the target implements the action.
        let sent = unsafe {
            h.main
                .app
                .sendAction_to_from(action, Some(&target), Some(&select_all))
        };
        assert!(sent, "{what} handled selectAll:");
        h.pump();
        let d = input_dispatches(h.take_dispatched());
        assert!(d.is_empty(), "{what}: nothing dispatched: {d:?}");
        assert!(h.take_key_routed().is_empty(), "{what}: no router decision");
        assert!(
            side_effects::take_for_test().is_empty(),
            "{what}: no side effect"
        );
        assert!(
            pty.lock().unwrap().outgoing().is_empty(),
            "{what}: nothing typed"
        );
    };

    let view: &objc2_app_kit::NSView = h.main.view.as_super();
    assert!(h.main.window.makeFirstResponder(Some(view)));
    check(&h.main.window, "the terminal view");

    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    h.wait_for_sheets(1);
    let sheet = h.sheet(0).expect("sheet");
    let field_before = h.with_app(|a| {
        a.modal_stack()
            .last()
            .and_then(|m| m.text_field())
            .map(|t| t.text.clone())
    });
    check(&sheet, "the sheet's view");
    let field_after = h.with_app(|a| {
        a.modal_stack()
            .last()
            .and_then(|m| m.text_field())
            .map(|t| t.text.clone())
    });
    assert_eq!(field_before, field_after, "the sheet's field is untouched");
}
