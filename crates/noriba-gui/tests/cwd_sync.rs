//! Integration test for the OSC 7 -> Session::observed_cwd -> TerminalSpec.cwd
//! round-trip introduced in v0.3.2 (P5 cwd tracking).
//!
//! `App::sync_terminal_cwds` (in the `noriba` bin crate) cannot be driven
//! directly from here: `App` needs a live HWND and Direct2D device to
//! construct, neither of which an integration test can provide. Instead
//! this drives the same pure logic the bin crate calls -
//! `noriba_gui::cwd_sync::sync_terminal_cwds` - against `Session`s built
//! from `FakePty`s via `noriba_gui::session::session_with_fake`, which
//! exercises the full FakePty -> Terminal -> Session::observed_cwd ->
//! TerminalSpec.cwd chain end to end.

#![cfg(target_os = "windows")]

use std::collections::HashMap;
use std::path::Path;

use noriba_gui::cwd_sync::sync_terminal_cwds;
use noriba_gui::session::session_with_fake;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{Project, TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;

fn project_with_terminal(tid: TerminalId) -> Project {
    let mut project = Project::default_seed();
    project.terminals.push(TerminalSpec {
        id: tid,
        shell: ShellChoice::PowerShell5,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
    });
    project
}

#[test]
fn osc_7_from_fake_pty_updates_terminal_spec_cwd() {
    let (session, fake) = session_with_fake(80, 24);
    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    let mut projects = vec![project_with_terminal(tid)];

    // No OSC 7 emitted yet -> cwd stays None, and nothing is reported dirty.
    let changed = sync_terminal_cwds(&sessions, &mut projects);
    assert!(!changed);
    assert!(projects[0].terminals[0].cwd.is_none());

    // Simulate the shell emitting OSC 7 for `/home/yoichiro`.
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro\x07");
    sessions.get_mut(&tid).unwrap().pump();

    let changed = sync_terminal_cwds(&sessions, &mut projects);
    assert!(changed);
    assert_eq!(
        projects[0].terminals[0].cwd.as_deref(),
        Some(Path::new("/home/yoichiro"))
    );

    // Re-syncing without new output should not report a change.
    let changed = sync_terminal_cwds(&sessions, &mut projects);
    assert!(!changed);

    // Simulate a `cd /`.
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/\x07");
    sessions.get_mut(&tid).unwrap().pump();

    let changed = sync_terminal_cwds(&sessions, &mut projects);
    assert!(changed);
    assert_eq!(
        projects[0].terminals[0].cwd.as_deref(),
        Some(Path::new("/"))
    );
}
