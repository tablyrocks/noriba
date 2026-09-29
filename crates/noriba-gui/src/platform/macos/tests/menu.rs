//! Main menu plumbing (v0.5.0-mac.4 Task 5, spec §2-2).

use super::{outgoing, seeded_host};
use crate::app::MenuCommand;
use crate::platform::macos::event_loop::PendingInput;

#[test]
fn mac_host_menu_paste_reaches_the_pty_through_the_clipboard() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("echo hi"));
    host.apply(PendingInput::Menu(MenuCommand::Paste));
    assert_eq!(outgoing(&fake), b"echo hi");
}

#[test]
fn mac_host_menu_copy_without_selection_leaves_the_clipboard_alone() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("keep"));
    host.apply(PendingInput::Menu(MenuCommand::Copy));
    assert_eq!(
        host.app.window().read_clipboard_text().as_deref(),
        Some("keep")
    );
}

#[test]
fn mac_host_menu_command_is_ignored_while_a_modal_is_open() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("echo hi"));
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    host.apply(PendingInput::Menu(MenuCommand::Paste));
    assert!(outgoing(&fake).is_empty(), "the modal owns all input");
}
