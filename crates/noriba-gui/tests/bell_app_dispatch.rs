//! QA NOTIF-001 / 002 / 004 / 005: `App::sync_bell_events` turns a BEL from a
//! session into the system sound, the taskbar / Dock request and the unread
//! badge. `bell_sync_pipeline.rs` checks the pure matrix and the App state
//! (Windows only); these tests also observe the platform calls the App makes
//! (`play_bell_sound`, `flash_taskbar`) through the `#[doc(hidden)]` counters,
//! and run on both OSes (the macOS headless window makes the calls no-ops).

use noriba_config::BellStyle;
use noriba_gallery::primitives::Rect;
use noriba_gui::app::App;
use noriba_gui::session::session_with_fake;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::node::WidgetNode;

struct Setup {
    app: App,
    active: TerminalId,
    inactive: TerminalId,
}

/// An app with two terminals (`active` is the active one), the given bell
/// style and window focus, where only the requested terminals rang the bell.
fn ring(
    style: BellStyle,
    window_active: bool,
    bell_in_active: bool,
    bell_in_inactive: bool,
) -> Setup {
    let mut app = App::new_test_app().expect("test app");
    app.settings.terminal.bell = style;
    app.set_window_active_for_test(window_active);

    let active = TerminalId::new();
    let inactive = TerminalId::new();
    for tid in [active, inactive] {
        app.state_mut().projects[0].terminals.push(TerminalSpec {
            id: tid,
            shell: ShellChoice::PowerShell5,
            name: String::new(),
            cwd: None,
            status: TerminalStatus::Alive,
        });
    }
    app.state_mut().set_active_terminal(active);

    for (tid, rings) in [(active, bell_in_active), (inactive, bell_in_inactive)] {
        let (mut session, fake) = session_with_fake(80, 24);
        if rings {
            fake.lock().unwrap().push_incoming(b"\x07");
        }
        session.pump();
        app.insert_test_session(tid, session);
    }
    app.sync_bell_events();
    Setup {
        app,
        active,
        inactive,
    }
}

#[test]
fn bell_sound_plays_for_all_and_audible_but_not_for_visual_or_off() {
    for (style, sound, flash) in [
        (BellStyle::All, 1, true),
        (BellStyle::Audible, 1, false),
        (BellStyle::Visual, 0, true),
        (BellStyle::Off, 0, false),
    ] {
        let s = ring(style, true, true, false);
        assert_eq!(s.app.bell_sound_call_count(), sound, "sound for {style:?}");
        assert_eq!(s.app.bell_flash.is_some(), flash, "flash for {style:?}");
    }
}

#[test]
fn a_burst_of_bells_in_several_terminals_plays_one_sound_per_sync() {
    let s = ring(BellStyle::All, true, true, true);
    assert_eq!(s.app.bell_sound_call_count(), 1);
}

#[test]
fn background_window_bell_requests_one_attention_flash_and_marks_the_badge() {
    // The window is in the background and a background terminal rings.
    let s = ring(BellStyle::All, false, false, true);
    assert_eq!(s.app.flash_taskbar_call_count(), 1);
    assert!(s.app.state().unread_bells.contains(&s.inactive));

    // The active terminal ringing behind another app also asks once.
    let s = ring(BellStyle::Visual, false, true, false);
    assert_eq!(s.app.flash_taskbar_call_count(), 1);

    // Audible only never flashes the taskbar / Dock.
    let s = ring(BellStyle::Audible, false, true, false);
    assert_eq!(s.app.flash_taskbar_call_count(), 0);
}

#[test]
fn frontmost_window_bell_never_requests_attention() {
    let s = ring(BellStyle::All, true, true, false);
    assert_eq!(s.app.flash_taskbar_call_count(), 0);
    assert!(s.app.state().unread_bells.is_empty());
}

#[test]
fn frontmost_window_bell_in_another_terminal_badges_it_without_a_flash() {
    let s = ring(BellStyle::All, true, false, true);
    assert_eq!(
        s.app.flash_taskbar_call_count(),
        0,
        "no Dock / taskbar flash"
    );
    assert!(s.app.state().unread_bells.contains(&s.inactive));
    assert!(!s.app.state().unread_bells.contains(&s.active));
}

#[test]
fn a_background_terminals_bell_badges_its_row_and_card_until_it_is_activated() {
    let mut s = ring(BellStyle::All, true, false, true);
    let pid = s.app.state().projects[0].id;
    s.app.state_mut().expanded_projects.insert(pid);

    let viewport = Rect::new(0.0, 0.0, 1280.0, 720.0);
    let badges = |app: &mut App| {
        let tree = build_widget_tree(app.state_mut(), viewport, (8.0, 16.0));
        let mut row = None;
        let mut card = None;
        for node in &tree.nodes {
            match node {
                WidgetNode::Sidebar { project_rows, .. } => {
                    row = project_rows
                        .iter()
                        .flat_map(|p| &p.terminals)
                        .find(|t| t.tid == s.inactive)
                        .map(|t| t.has_unread_bell);
                }
                WidgetNode::PreviewCarousel { cards, .. } => {
                    card = cards
                        .iter()
                        .find(|c| c.tid == s.inactive)
                        .map(|c| c.has_unread_bell);
                }
                _ => {}
            }
        }
        (row, card)
    };
    assert_eq!(badges(&mut s.app), (Some(true), Some(true)));

    s.app.set_active_terminal(s.inactive);
    assert!(
        s.app.state().unread_bells.is_empty(),
        "cleared on activation"
    );
    assert_eq!(badges(&mut s.app), (Some(false), Some(false)));
    assert_eq!(s.app.flash_taskbar_call_count(), 0, "never a Dock bounce");
}
