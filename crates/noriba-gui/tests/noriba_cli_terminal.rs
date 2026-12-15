//! End-to-end integration tests for `noriba-cli terminal open`, `noriba-cli terminal close`
//! and `noriba-cli terminal peek`.
//!
//! Drives the IPC request handling pipeline through `App::handle_ipc_request`
//! on a headless test app with fake spawn enabled.

use noriba_gui::app::App;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_viewer::protocol::IpcRequest;

#[test]
fn terminal_open_spawns_session_in_active_project_and_outputs_id() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();
    let active_pid = app.state().active_project.unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec!["echo".into(), "hello".into()],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "response failed: {:?}", resp.error);
    let new_tid_str = resp.data.expect("returns terminal id in data");
    let new_tid: TerminalId = new_tid_str.parse().expect("valid terminal uuid");
    assert_ne!(new_tid, caller);
    assert!(app.has_terminal(new_tid));

    // Verify terminal exists in the active project
    let project = app
        .state()
        .projects
        .iter()
        .find(|p| p.id == active_pid)
        .expect("active project exists");
    assert!(project.terminals.iter().any(|t| t.id == new_tid));
}

#[test]
fn test_cli_terminal_open_background() {
    let open = |app: &mut App, caller: TerminalId, background: bool| {
        let resp = app.handle_ipc_request(IpcRequest::TerminalOpen {
            terminal: caller.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
            background,
        });
        assert!(resp.ok, "response failed: {:?}", resp.error);
        resp.data
            .unwrap()
            .parse::<TerminalId>()
            .expect("valid uuid")
    };

    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let bg = open(&mut app, caller, true);
    assert_ne!(bg, caller);
    assert!(app.has_terminal(bg));
    assert_eq!(app.active_terminal(), Some(caller));

    let fg = open(&mut app, caller, false);
    assert!(app.has_terminal(fg));
    assert_eq!(app.active_terminal(), Some(fg));
}

#[test]
fn terminal_open_respects_custom_cwd_and_shell() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let temp_dir = tempfile::tempdir().unwrap();
    let custom_cwd = temp_dir.path().to_path_buf();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: Some("pwsh".into()),
        cwd: Some(custom_cwd.clone()),
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "response failed: {:?}", resp.error);
    let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();

    let spec = app
        .state()
        .find_terminal(new_tid)
        .expect("new terminal spec exists");
    assert_eq!(spec.cwd.as_deref(), Some(custom_cwd.as_path()));
    assert!(matches!(spec.shell, ShellChoice::PowerShell7));
}

#[test]
fn terminal_open_with_role_joins_messaging_synchronously() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: Some("tester".into()),
        desc: Some("integration test worker".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "open failed: {:?}", resp.error);
    let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();

    // Verify messaging status has the joined terminal
    let status_req = IpcRequest::MsgStatus {
        terminal: new_tid.to_string(),
    };
    let status_resp = app.handle_ipc_request(status_req);
    assert!(status_resp.ok, "status failed: {:?}", status_resp.error);
    let status_data = status_resp.data.expect("status data present");
    assert!(status_data.contains("Joined: true"));
    assert!(status_data.contains("Role: tester"));
    assert!(status_data.contains("Description: integration test worker"));
}

#[test]
fn terminal_close_removes_session_cleanly() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let open_req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let open_resp = app.handle_ipc_request(open_req);
    assert!(open_resp.ok, "open failed: {:?}", open_resp.error);
    let new_tid_str = open_resp.data.unwrap();
    let new_tid: TerminalId = new_tid_str.parse().unwrap();
    assert!(app.has_terminal(new_tid));

    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: new_tid_str,
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(close_resp.ok, "close failed: {:?}", close_resp.error);
    assert!(!app.has_terminal(new_tid));
}

#[test]
fn terminal_close_with_prefix_succeeds() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let open_req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let open_resp = app.handle_ipc_request(open_req);
    assert!(open_resp.ok, "open failed: {:?}", open_resp.error);
    let new_tid_str = open_resp.data.unwrap();
    let new_tid: TerminalId = new_tid_str.parse().unwrap();
    assert!(app.has_terminal(new_tid));

    // Close using 8-character prefix
    let prefix = &new_tid_str[..8];
    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: prefix.to_string(),
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(close_resp.ok, "close failed: {:?}", close_resp.error);
    assert!(!app.has_terminal(new_tid));
}

#[test]
fn terminal_close_unknown_fails() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    // Unknown full UUID
    let fake_tid = TerminalId::new();
    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: fake_tid.to_string(),
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(!close_resp.ok);
    assert!(
        close_resp
            .error
            .as_deref()
            .unwrap()
            .contains("terminal not found")
    );

    // Short prefix (< 8 chars) also fails
    let short_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: "abcdef".to_string(),
    };
    let short_resp = app.handle_ipc_request(short_req);
    assert!(!short_resp.ok);
    assert!(
        short_resp
            .error
            .as_deref()
            .unwrap()
            .contains("terminal not found")
    );
}

#[test]
fn terminal_open_with_role_joins_messaging_bus_synchronously() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec!["fake-agent".into(), "--model".into(), "haiku".into()],
        close_on_exit: false,
        role: Some("sdd-worker-1".into()),
        desc: Some("SDD Worker Task 1".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: false,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "terminal open failed: {:?}", resp.error);
    let new_tid_str = resp.data.expect("returns terminal id in data");
    let new_tid: TerminalId = new_tid_str.parse().expect("valid terminal uuid");

    // Terminal must exist in app state
    assert!(app.has_terminal(new_tid));

    // Verify messaging status has joined
    let status_req = IpcRequest::MsgStatus {
        terminal: new_tid.to_string(),
    };
    let status_resp = app.handle_ipc_request(status_req);
    assert!(status_resp.ok, "status failed: {:?}", status_resp.error);
    let status_data = status_resp.data.expect("status data present");
    assert!(status_data.contains("Joined: true"));
    assert!(status_data.contains("Role: sdd-worker-1"));
    assert!(status_data.contains("Description: SDD Worker Task 1"));

    // Verify terminal close cleanly unregisters
    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: new_tid_str,
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(
        close_resp.ok,
        "terminal close failed: {:?}",
        close_resp.error
    );
    assert!(!app.has_terminal(new_tid));
}

/// Open a background terminal from `caller` and return its id.
fn open_background(app: &mut App, caller: TerminalId) -> TerminalId {
    let resp = app.handle_ipc_request(IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
        background: true,
    });
    assert!(resp.ok, "open failed: {:?}", resp.error);
    resp.data.unwrap().parse().expect("valid terminal uuid")
}

fn peek(
    app: &mut App,
    caller: TerminalId,
    target_id: String,
    lines: Option<u16>,
) -> noriba_viewer::protocol::IpcResponse {
    app.handle_ipc_request(IpcRequest::TerminalPeek {
        terminal: caller.to_string(),
        target_id,
        lines,
    })
}

/// Exit codes of `terminal peek` are pinned by the CLI unit tests: this file
/// runs no CLI process, it only drives `handle_ipc_request`.
#[test]
fn terminal_peek_prints_the_screen_of_a_terminal_opened_by_the_cli() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();
    let new_tid = open_background(&mut app, caller);
    app.test_push_session_bytes(new_tid, b"build ok\r\nwaiting\r\n");

    let prefix = new_tid.to_string()[..8].to_string();
    let all = peek(&mut app, caller, prefix.clone(), None);
    assert!(all.ok, "peek failed: {:?}", all.error);
    assert_eq!(all.data.as_deref(), Some("build ok\nwaiting\n"));

    let last = peek(&mut app, caller, prefix, Some(1));
    assert!(last.ok, "peek failed: {:?}", last.error);
    assert_eq!(last.data.as_deref(), Some("waiting\n"));
}

/// Exit codes of `terminal peek` are pinned by the CLI unit tests: this file
/// runs no CLI process, it only drives `handle_ipc_request`.
#[test]
fn terminal_peek_cannot_reach_another_projects_terminal() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();
    let first_pid = app.state().active_project.unwrap();

    let other_pid = app.state_mut().add_project("other".into());
    app.state_mut().set_active_project(other_pid);
    let (foreign, _fake) = app.test_seed_fake_session();
    app.test_push_session_bytes(foreign, b"secret\r\n");
    app.state_mut().set_active_project(first_pid);

    let full = peek(&mut app, caller, foreign.to_string(), None);
    assert!(!full.ok);
    assert_eq!(
        full.error.as_deref(),
        Some(format!("terminal not found: {foreign}").as_str())
    );
    assert!(full.data.is_none());

    let unknown = TerminalId::new();
    let missing = peek(&mut app, caller, unknown.to_string(), None);
    assert!(!missing.ok);
    assert_eq!(
        missing.error.as_deref(),
        Some(format!("terminal not found: {unknown}").as_str())
    );
}

/// Exit codes of `terminal peek` are pinned by the CLI unit tests: this file
/// runs no CLI process, it only drives `handle_ipc_request`.
#[test]
fn terminal_peek_does_not_change_the_active_terminal() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();
    let bg = open_background(&mut app, caller);
    app.test_push_session_bytes(bg, b"hello\r\n");
    assert_eq!(app.active_terminal(), Some(caller));

    let resp = peek(&mut app, caller, bg.to_string(), None);
    assert!(resp.ok, "peek failed: {:?}", resp.error);
    assert_eq!(app.active_terminal(), Some(caller));
}
