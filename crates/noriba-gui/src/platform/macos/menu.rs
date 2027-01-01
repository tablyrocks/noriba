//! Main menu bar (v0.5.0-mac.4 spec §2-1). AppKit-standard items use
//! AppKit's own selectors with a nil target, so the responder chain
//! (`NSApp` / the key `NSWindow`) handles and validates them (About is a
//! noriba item since v0.4.24, opening noriba's own dialog). Every
//! noriba item carries a [`MenuCommand`] tag and targets the single
//! [`MenuTarget`], which only queues the command on the `TerminalView`
//! (borrow rule 2): no `App` borrow is ever held across an AppKit call.
//!
//! Key equivalents are display-only for noriba items: the view's
//! `performKeyEquivalent:` hands Cmd keys to the router first (Task 2),
//! which consumes them before the menu would fire (spec §1.2, Q10).

use std::cell::RefCell;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSMenuItemValidation, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString};

use noriba_gallery::primitives::KeyMods;

use crate::app::{MENU_COMMANDS, MenuCommand, appkit_key_equivalent, menu_key_equivalent};
use crate::shortcut::{ShortcutAction, ShortcutScheme};

use super::event_loop::TerminalView;

/// Instance variables for `MenuTarget`.
pub struct MenuTargetIvars {
    /// The view whose `App` runs the commands; set by `run_app` once the
    /// view exists. Weak: the view is owned by its window.
    view: RefCell<Option<Weak<TerminalView>>>,
}

define_class!(
    // SAFETY:
    // - The superclass NSObject does not have any subclassing requirements.
    // - `MenuTarget` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MenuTargetIvars]
    pub struct MenuTarget;

    // SAFETY: NSObjectProtocol has no requirements beyond NSObject's own.
    unsafe impl NSObjectProtocol for MenuTarget {}

    impl MenuTarget {
        /// Action of every noriba item; the item's tag names the command.
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: &NSMenuItem) {
            let Some(cmd) = MenuCommand::from_tag(sender.tag()) else {
                tracing::warn!(tag = sender.tag(), "menu item with an unknown tag");
                return;
            };
            if let Some(view) = self.view() {
                // #169: a focused web page takes Copy / Paste itself.
                if !super::browser::take_edit(&view, cmd) {
                    view.dispatch_menu_command(cmd);
                }
            }
        }
    }

    // SAFETY: `validateMenuItem:` matches the NSMenuItemValidation
    // selector's signature and only reads state.
    unsafe impl NSMenuItemValidation for MenuTarget {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            // A single expression: `define_class!` converts the body's
            // value to `Bool`, but not an early `return false`.
            MenuCommand::from_tag(item.tag()).is_some_and(|cmd| {
                // #169: Copy / Paste stay enabled for a focused web page.
                self.view().is_some_and(|view| {
                    super::browser::owns_edit(&view, cmd) || view.menu_item_enabled(cmd)
                })
            })
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MenuTargetIvars {
            view: RefCell::new(None),
        });
        // SAFETY: The signature of `NSObject`'s `init` method is correct.
        unsafe { msg_send![super(this), init] }
    }

    /// Point the menu at `view` (called once `run_app` has created it).
    pub fn attach_view(&self, view: &TerminalView) {
        *self.ivars().view.borrow_mut() = Some(Weak::new(view));
    }

    /// The live view. The `RefCell` borrow ends inside this call, before
    /// the caller talks to the view.
    fn view(&self) -> Option<Retained<TerminalView>> {
        self.ivars().view.borrow().as_ref().and_then(Weak::load)
    }
}

/// Build the spec §2-1 main menu, install it (plus the Window menu) on
/// `app`, and return the target of every noriba item. The caller must
/// keep the returned `MenuTarget` alive for the process lifetime:
/// `NSMenuItem` holds its target weakly.
pub fn install_main_menu(mtm: MainThreadMarker, app: &NSApplication) -> Retained<MenuTarget> {
    // noriba is single-window; without this AppKit injects "Show Tab Bar"
    // / "Merge All Windows" into the View / Window menus.
    NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);

    let target = MenuTarget::new(mtm);
    let main_menu = NSMenu::new(mtm);
    let none = NSEventModifierFlags::empty();
    let cmd = NSEventModifierFlags::Command;

    // The first item's title is replaced by the app name by AppKit.
    let app_menu = submenu(mtm, &main_menu, "noriba");
    app_menu.addItem(&command_item(mtm, &target, MenuCommand::About));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&command_item(
        mtm,
        &target,
        MenuCommand::Shortcut(ShortcutAction::OpenTerminalSettings),
    ));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&standard_item(mtm, "Hide noriba", sel!(hide:), "h", cmd));
    app_menu.addItem(&standard_item(
        mtm,
        "Hide Others",
        sel!(hideOtherApplications:),
        "h",
        cmd | NSEventModifierFlags::Option,
    ));
    app_menu.addItem(&standard_item(
        mtm,
        "Show All",
        sel!(unhideAllApplications:),
        "",
        none,
    ));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&standard_item(
        mtm,
        "Quit noriba",
        sel!(terminate:),
        "q",
        cmd,
    ));

    let shell_menu = submenu(mtm, &main_menu, "Shell");
    for action in [
        ShortcutAction::OpenShellPicker,
        ShortcutAction::CloseActiveTerminal,
    ] {
        shell_menu.addItem(&command_item(mtm, &target, MenuCommand::Shortcut(action)));
    }
    shell_menu.addItem(&NSMenuItem::separatorItem(mtm));
    for action in [
        ShortcutAction::OpenNewProject,
        ShortcutAction::RenameActiveProject,
        ShortcutAction::DeleteActiveProject,
    ] {
        shell_menu.addItem(&command_item(mtm, &target, MenuCommand::Shortcut(action)));
    }

    let edit_menu = submenu(mtm, &main_menu, "Edit");
    edit_menu.addItem(&command_item(mtm, &target, MenuCommand::Copy));
    edit_menu.addItem(&command_item(mtm, &target, MenuCommand::Paste));
    // v0.5.0: the viewer page's Cmd+A (spec §4.4). A nil-target AppKit
    // item: with the page focused the WKWebView takes `selectAll:`; with
    // the terminal (or a sheet's `ModalView`) focused that view answers it
    // with a no-op, so the item stays enabled and Cmd+A neither beeps nor
    // does anything (MEV-039). Its key is written by hand on purpose: the
    // "render key equivalents from `shortcut::key_equivalent_for`" rule is
    // about noriba's own shortcuts, and Cmd+A is not one (the Mac shortcut
    // table has no Cmd+A); it is the page's edit key, which the router
    // leaves to the page (`viewer::keys::page_owns_key`).
    edit_menu.addItem(&standard_item(
        mtm,
        "Select All",
        sel!(selectAll:),
        "a",
        cmd,
    ));

    let view_menu = submenu(mtm, &main_menu, "View");
    for action in [
        ShortcutAction::FocusPrevTerminal,
        ShortcutAction::FocusNextTerminal,
        ShortcutAction::JumpToNextWaiting,
        ShortcutAction::CycleProjectPrev,
        ShortcutAction::CycleProjectNext,
    ] {
        view_menu.addItem(&command_item(mtm, &target, MenuCommand::Shortcut(action)));
        if action == ShortcutAction::FocusNextTerminal {
            // #476: menu-only, no key equivalent.
            for cmd in [
                MenuCommand::MoveTerminalLeft,
                MenuCommand::MoveTerminalRight,
            ] {
                view_menu.addItem(&command_item(mtm, &target, cmd));
            }
        }
    }
    // #239: menu-only, no key equivalent.
    view_menu.addItem(&command_item(mtm, &target, MenuCommand::MoveProjectUp));
    view_menu.addItem(&command_item(mtm, &target, MenuCommand::MoveProjectDown));
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
    view_menu.addItem(&command_item(
        mtm,
        &target,
        MenuCommand::Shortcut(ShortcutAction::ToggleSidebar),
    ));
    view_menu.addItem(&command_item(
        mtm,
        &target,
        MenuCommand::Shortcut(ShortcutAction::TogglePreviews),
    ));
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
    view_menu.addItem(&standard_item(
        mtm,
        "Enter Full Screen",
        sel!(toggleFullScreen:),
        "f",
        cmd | NSEventModifierFlags::Control,
    ));

    let window_menu = submenu(mtm, &main_menu, "Window");
    window_menu.addItem(&standard_item(
        mtm,
        "Minimize",
        sel!(performMiniaturize:),
        "m",
        cmd,
    ));
    window_menu.addItem(&standard_item(mtm, "Zoom", sel!(performZoom:), "", none));
    window_menu.addItem(&NSMenuItem::separatorItem(mtm));
    window_menu.addItem(&standard_item(
        mtm,
        "Bring All to Front",
        sel!(arrangeInFront:),
        "",
        none,
    ));

    app.setMainMenu(Some(&main_menu));
    // Lets AppKit list the window and keep Minimize / Zoom state current.
    app.setWindowsMenu(Some(&window_menu));
    target
}

/// A top-level menu titled `title`, appended to `parent`.
fn submenu(mtm: MainThreadMarker, parent: &NSMenu, title: &str) -> Retained<NSMenu> {
    let title = NSString::from_str(title);
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
    let item = NSMenuItem::new(mtm);
    item.setTitle(&title);
    item.setSubmenu(Some(&menu));
    parent.addItem(&item);
    menu
}

/// An item with `action` and no target: AppKit sends it up the
/// responder chain, whose owner (`NSApp` / the key window) also
/// validates it.
fn standard_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    key: &str,
    mods: NSEventModifierFlags,
) -> Retained<NSMenuItem> {
    // SAFETY: `action` is a one-argument (`sender`) selector implemented
    // by an object on the responder chain (AppKit-standard selectors) or
    // by `MenuTarget` (`menuAction:`); `title` / `key` are valid strings.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(key),
        )
    };
    item.setKeyEquivalentModifierMask(mods);
    item
}

/// A noriba item: tag = `cmd.tag()`, target = `target`, key equivalent
/// derived from the Mac shortcut table (spec §2-2).
fn command_item(
    mtm: MainThreadMarker,
    target: &MenuTarget,
    cmd: MenuCommand,
) -> Retained<NSMenuItem> {
    debug_assert!(
        MENU_COMMANDS.contains(&cmd) || matches!(cmd, MenuCommand::About | MenuCommand::Exit),
        "{cmd:?} must be listed in MENU_COMMANDS (or be About / Exit, which have no key) so its key equivalent is tested"
    );
    let (key, mods) = menu_key_equivalent(cmd, ShortcutScheme::Mac)
        .and_then(|eq| Some((appkit_key_equivalent(eq.vk)?, key_mods_to_ns(eq.mods))))
        .unwrap_or_else(|| (String::new(), NSEventModifierFlags::empty()));
    let item = standard_item(mtm, cmd.title(), sel!(menuAction:), &key, mods);
    item.setTag(cmd.tag());
    let target: &AnyObject = target;
    // SAFETY: `target` implements `menuAction:` / `validateMenuItem:`
    // (define_class! above) and outlives the menu: `run_app` keeps the
    // `Retained<MenuTarget>` alive until the process exits.
    unsafe { item.setTarget(Some(target)) };
    item
}

/// `KeyMods` → the item's `keyEquivalentModifierMask`.
fn key_mods_to_ns(mods: KeyMods) -> NSEventModifierFlags {
    let mut flags = NSEventModifierFlags::empty();
    if mods.cmd {
        flags |= NSEventModifierFlags::Command;
    }
    if mods.shift {
        flags |= NSEventModifierFlags::Shift;
    }
    if mods.alt {
        flags |= NSEventModifierFlags::Option;
    }
    if mods.ctrl {
        flags |= NSEventModifierFlags::Control;
    }
    flags
}
