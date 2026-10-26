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
use std::path::{Path, PathBuf};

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
        profile_id: None,
        command: None,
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

// ---------- Task 5: fixed-title-resend suppression via last_synced_title ----------

// Mirror `App::sync_terminal_names` behaviour for integration testing —
// `App` itself needs a live HWND (MEMORY feedback_apptest_appstate_pattern).
fn sync_names(
    sessions: &mut HashMap<TerminalId, noriba_gui::session::Session>,
    projects: &mut [Project],
) -> bool {
    let updates: Vec<(TerminalId, String)> = sessions
        .iter_mut()
        .filter_map(|(tid, session)| {
            let t = session.take_title_update()?;
            if t.is_empty() || noriba_gui::cwd_sync::is_pathlike_title(&t) {
                return None;
            }
            if noriba_gui::cwd_sync::is_fixed_prompt_title(&t)
                && session.last_synced_title() == Some(&t)
            {
                return None;
            }
            Some((*tid, t))
        })
        .collect();
    let mut changed = false;
    for (tid, title) in &updates {
        if let Some(session) = sessions.get_mut(tid) {
            session.set_last_synced_title(Some(title.clone()));
        }
        for project in projects.iter_mut() {
            if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == *tid) {
                if spec.name != *title {
                    spec.name = title.clone();
                    changed = true;
                }
                break;
            }
        }
    }
    changed
}

#[test]
fn fixed_title_resend_does_not_clobber_cwd_derived_name() {
    // 1. shell first emits OSC 0 "pwsh" (fixed prompt title)
    let (mut session, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]0;pwsh\x07");
    session.pump();

    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    let mut projects = vec![project_with_terminal(tid)];

    // First title sync mirrors "pwsh" into spec.name.
    sync_names(&mut sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "pwsh");

    // 2. shell emits OSC 7 with cwd — spec.name flips to basename.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
    session.pump();
    sync_terminal_cwds(&sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "noriba");

    // 3. shell re-emits the SAME fixed title "pwsh" on the next prompt.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock().unwrap().push_incoming(b"\x1b]0;pwsh\x07");
    session.pump();

    // 4. sync_names must SKIP this repeat and leave "noriba" intact.
    sync_names(&mut sessions, &mut projects);
    assert_eq!(
        projects[0].terminals[0].name, "noriba",
        "fixed-title resend must not overwrite cwd-derived name"
    );
}

#[test]
fn new_title_after_cwd_wins() {
    // Verify that an ACTUAL title change (user runs `title my-task`) still overrides.
    let (mut session, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]0;pwsh\x07");
    session.pump();
    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    let mut projects = vec![project_with_terminal(tid)];
    sync_names(&mut sessions, &mut projects);

    let session = sessions.get_mut(&tid).unwrap();
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro\x07");
    session.pump();
    sync_terminal_cwds(&sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "yoichiro");

    // Now a NEW title arrives.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock().unwrap().push_incoming(b"\x1b]0;my-task\x07");
    session.pump();
    sync_names(&mut sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "my-task");
}

#[test]
fn pathlike_title_does_not_overwrite_cwd_derived_name() {
    // Simulates the QA scenario: after restore, spec.cwd is Some and spec.name
    // is the cwd basename. Shell then auto-emits its exe path as OSC 0/2 title.
    // The filter must skip that title so spec.name stays as the cwd basename.

    let (mut session, fake) = session_with_fake(80, 24);
    // Prime the session with a cwd (simulates restore or first OSC 7).
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
    session.pump();
    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    let mut projects = vec![project_with_terminal(tid)];

    sync_terminal_cwds(&sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "noriba");

    // Now the shell auto-emits its exe path as OSC 0/2.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]0;C:\\Program Files\\PowerShell\\7\\pwsh.exe\x07");
    session.pump();

    // sync_names must SKIP the path-like title and leave "noriba" intact.
    sync_names(&mut sessions, &mut projects);
    assert_eq!(
        projects[0].terminals[0].name, "noriba",
        "path-like OSC 0/2 title must not overwrite cwd-derived name"
    );
}

#[test]
fn sync_cwds_overwrites_pathlike_name_even_if_cwd_matches() {
    // Simulates: workspace.toml was saved with an exe name in spec.name and
    // spec.cwd = /home/yoichiro/projects/noriba.
    // Shell starts up in that same cwd and emits OSC 7.
    // sync_terminal_cwds must overwrite the pathlike name with "noriba".
    let (mut session, fake) = session_with_fake(80, 24);
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
    session.pump();
    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);

    let mut project = project_with_terminal(tid);
    project.terminals[0].name = r"C:\Program Files\PowerShell\7\pwsh.exe".to_string();
    project.terminals[0].cwd = Some(PathBuf::from("/home/yoichiro/projects/noriba"));
    let mut projects = vec![project];

    let changed = sync_terminal_cwds(&sessions, &mut projects);
    assert!(changed, "must report changed when repairing pathlike name");
    assert_eq!(
        projects[0].terminals[0].name, "noriba",
        "pathlike spec.name must be repaired by sync_terminal_cwds"
    );
}

#[test]
fn re_emitting_same_custom_title_after_cwd_wins() {
    // 1. User sets custom title "my-task" -> name becomes "my-task".
    let (mut session, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]0;my-task\x07");
    session.pump();

    let tid = TerminalId::new();
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    let mut projects = vec![project_with_terminal(tid)];

    sync_names(&mut sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "my-task");

    // 2. User cd's to another directory -> name becomes cwd basename.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro/projects/noriba\x07");
    session.pump();
    sync_terminal_cwds(&sessions, &mut projects);
    assert_eq!(projects[0].terminals[0].name, "noriba");

    // 3. User sets the SAME custom title "my-task" again.
    let session = sessions.get_mut(&tid).unwrap();
    fake.lock().unwrap().push_incoming(b"\x1b]0;my-task\x07");
    session.pump();

    // 4. sync_names must NOT suppress it; it should overwrite "noriba" with "my-task".
    sync_names(&mut sessions, &mut projects);
    assert_eq!(
        projects[0].terminals[0].name, "my-task",
        "re-emitting the same custom title after cwd change must update the name"
    );
}
