//! Messaging hosts are keyed by project (v0.5.4 Gate 2 review, C4): a
//! `noriba-cli msg` request uses the passcode of the terminal's own project,
//! not the active one, and Phase A keeps the hosts in step with the project
//! list. Test apps never register on mDNS.

use crate::state::project::ProjectPasscode;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use crate::app::App;
use crate::messaging::host_cleanup::{CleanupSeams, set_cleanup_seams};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::Project;

struct Fixture {
    app: App,
    alpha: ProjectId,
    alpha_term: TerminalId,
    beta: ProjectId,
    beta_term: TerminalId,
}

impl Fixture {
    /// The Alpha project, which owns `alpha_term`.
    fn project(&self) -> &Project {
        self.app
            .state()
            .projects
            .iter()
            .find(|p| p.id == self.alpha)
            .expect("alpha project")
    }
}

/// Two projects with a passcode and one terminal each; Alpha is active.
fn fixture() -> Fixture {
    let mut app = App::new_test_app().unwrap();
    let alpha = app.state().active_project.expect("seeded project");
    set_passcode(&mut app, alpha, Some("first-project-pass"));
    let alpha_term = app.test_seed_active_terminal();

    let beta = app.state_mut().add_project("Beta".into());
    set_passcode(&mut app, beta, Some("second-project-pass"));
    app.state_mut().set_active_project(beta);
    let beta_term = app.test_seed_active_terminal();

    app.state_mut().set_active_project(alpha);
    Fixture {
        app,
        alpha,
        alpha_term,
        beta,
        beta_term,
    }
}

fn set_passcode(app: &mut App, pid: ProjectId, passcode: Option<&str>) {
    let p = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    p.passcode = passcode.map_or(ProjectPasscode::None, ProjectPasscode::set_in_store);
}

fn join(app: &mut App, tid: TerminalId) -> IpcResponse {
    join_with(app, tid, false)
}

fn join_with(app: &mut App, tid: TerminalId, raw: bool) -> IpcResponse {
    join_full(app, tid, raw, true)
}

fn join_full(app: &mut App, tid: TerminalId, raw: bool, share_screen: bool) -> IpcResponse {
    app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw,
        share_screen,
    })
}

/// #44 cycle 2: the host re-checks the role, so a raw IPC client that skips
/// the CLI parser still gets an error response for an invalid role.
#[test]
fn msg_join_with_an_invalid_role_returns_an_error_response() {
    let mut f = fixture();
    for role in ["bad role", "bad@role", "bad]role"] {
        let resp = f.app.handle_ipc_request(IpcRequest::MsgJoin {
            terminal: f.alpha_term.into_uuid().to_string(),
            role: role.into(),
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
        });
        assert!(
            !resp.ok && resp.error.is_some(),
            "role {role:?} should get an error response, got {resp:?}"
        );
    }
}

/// #44 cycle 2: `terminal open` with an invalid role answers with an error
/// response and spawns no terminal, so the project's terminal list is unchanged.
#[test]
fn terminal_open_with_an_invalid_role_returns_an_error_response_and_spawns_no_terminal() {
    let mut f = fixture();
    let count = f.project().terminals.len();
    let resp = f.app.handle_ipc_request(IpcRequest::TerminalOpen {
        terminal: f.alpha_term.into_uuid().to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: Some("bad role".into()),
        desc: None,
        auto_enter: false,
        raw: false,
        share_screen: true,
        background: false,
    });
    assert!(
        !resp.ok && resp.error.is_some(),
        "an invalid role should get an error response, got {resp:?}"
    );
    assert_eq!(f.project().terminals.len(), count);
}

#[test]
fn join_uses_the_terminals_own_project_not_the_active_one() {
    let mut f = fixture();
    assert_eq!(f.app.state().active_project, Some(f.alpha));

    let resp = join(&mut f.app, f.beta_term);
    assert!(resp.ok, "{resp:?}");

    let hosts = f.app.messaging_hosts();
    let beta_host = hosts.get(&f.beta).expect("a host for Beta");
    assert_eq!(beta_host.project_name(), "Beta");
    assert_eq!(beta_host.passcode(), "second-project-pass");
    assert!(beta_host.get_info(f.beta_term).is_some());
    assert!(
        !hosts.contains_key(&f.alpha),
        "the active project gets no host until one of its terminals asks"
    );
}

#[test]
fn switching_the_active_project_keeps_every_join() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);
    assert!(join(&mut f.app, f.alpha_term).ok);

    f.app.state_mut().set_active_project(f.beta);
    f.app.sync_messaging_hosts();

    let hosts = f.app.messaging_hosts();
    assert!(hosts[&f.alpha].get_info(f.alpha_term).is_some());
    assert!(hosts[&f.beta].get_info(f.beta_term).is_some());
}

#[test]
fn clearing_the_passcode_drops_the_host_in_phase_a() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);
    let registry = f.app.messaging_hosts()[&f.beta].registry().clone();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let stream = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let registration = registry.register(&stream).expect("registered");

    set_passcode(&mut f.app, f.beta, None);
    f.app.sync_messaging_hosts();

    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
    assert!(
        !registry.current(registration.mark()),
        "dropping the host cuts its registry over"
    );
    let status = f.app.handle_ipc_request(IpcRequest::MsgStatus {
        terminal: f.beta_term.into_uuid().to_string(),
    });
    assert!(!status.ok, "{status:?}");
}

/// Gate 2 re-review I: a daemon / listener that cannot start used to be
/// reported as "no passcode configured", which sends the user to the wrong
/// place. The two reasons are distinct on every `msg` path.
#[test]
fn a_host_that_cannot_start_is_reported_as_such_not_as_a_missing_passcode() {
    let mut f = fixture();
    f.app
        .test_fail_messaging_host("mDNS daemon: address in use");

    let joined = join(&mut f.app, f.beta_term);
    let err = joined.error.clone().unwrap_or_default();
    assert!(
        !joined.ok
            && err.starts_with("messaging could not start: ")
            && err.contains("address in use"),
        "{joined:?}"
    );
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));

    let sent = f.app.handle_ipc_request(IpcRequest::MsgSend {
        terminal: f.beta_term.into_uuid().to_string(),
        target_id: None,
        target_role: Some("dev".into()),
        message: "x".into(),
        no_enter: false,
        all: false,
        wait_secs: None,
    });
    assert!(
        sent.error
            .as_deref()
            .is_some_and(|e| e.contains("could not start")),
        "{sent:?}"
    );

    // Without a passcode the reason is the passcode, as before.
    set_passcode(&mut f.app, f.alpha, None);
    let no_pass = join(&mut f.app, f.alpha_term);
    assert_eq!(
        no_pass.error.as_deref(),
        Some("no passcode configured for this project")
    );
}

#[test]
fn renaming_the_project_rebuilds_the_host_and_keeps_the_join() {
    let mut f = fixture();
    assert!(join_with(&mut f.app, f.beta_term, true).ok);
    let old_port = f.app.messaging_hosts()[&f.beta].listener_port();

    f.app
        .state_mut()
        .rename_project(f.beta, "Beta2".into())
        .unwrap();
    f.app.sync_messaging_hosts();

    let host = &f.app.messaging_hosts()[&f.beta];
    assert_eq!(host.project_name(), "Beta2");
    let info = host.get_info(f.beta_term).expect("join carried over");
    assert_eq!(info.role, "dev");
    assert!(info.auto_enter);
    assert!(
        info.raw,
        "v0.5.7: --raw is carried over to the rebuilt host"
    );
    let _ = old_port; // a rebuilt host may bind a new port; the join is what matters
}

/// v0.5.7: `msg status` tells the agent whether deliveries carry the sender
/// header, so a plain-shell receiver can see it forgot `--raw`.
#[test]
fn status_reports_whether_the_sender_header_is_on() {
    let mut f = fixture();
    let status = |app: &mut App, tid: TerminalId| {
        app.handle_ipc_request(IpcRequest::MsgStatus {
            terminal: tid.into_uuid().to_string(),
        })
        .data
        .unwrap_or_default()
    };
    assert!(join_with(&mut f.app, f.alpha_term, false).ok);
    assert_eq!(
        status(&mut f.app, f.alpha_term),
        "Joined: true\nRole: dev\nAuto-Enter: ON\nSender-Header: ON\nScreen: shared\nViewers: 0"
    );
    assert!(join_with(&mut f.app, f.beta_term, true).ok);
    assert_eq!(
        status(&mut f.app, f.beta_term),
        "Joined: true\nRole: dev\nAuto-Enter: ON\nSender-Header: OFF\nScreen: shared\nViewers: 0"
    );
    let info = f.app.messaging_hosts()[&f.beta]
        .get_info(f.beta_term)
        .expect("joined");
    assert!(info.raw);
}

#[test]
fn status_reports_screen_sharing_and_the_viewer_count() {
    let mut f = fixture();
    let status = |app: &mut App, tid: TerminalId| {
        app.handle_ipc_request(IpcRequest::MsgStatus {
            terminal: tid.into_uuid().to_string(),
        })
        .data
        .unwrap_or_default()
    };
    assert!(join_full(&mut f.app, f.alpha_term, false, true).ok);
    let shared = status(&mut f.app, f.alpha_term);
    assert!(shared.ends_with("\nScreen: shared\nViewers: 0"), "{shared}");
    assert!(join_full(&mut f.app, f.beta_term, false, false).ok);
    let off = status(&mut f.app, f.beta_term);
    assert!(off.ends_with("\nScreen: off\nViewers: 0"), "{off}");
    let info = f.app.messaging_hosts()[&f.beta]
        .get_info(f.beta_term)
        .expect("joined");
    assert!(!info.share_screen);
}

#[test]
fn deleting_a_project_drops_its_host() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);

    f.app.state_mut().delete_project_cascade(f.beta);
    f.app.sync_messaging_hosts();

    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
}

/// #357 (spec 5.7): the guard, the admission counts and the directory of a project are made with its first host,
/// stay when the host is rebuilt (the old host's registry is cut over, the new host has its own), and go with the
/// project.
#[test]
fn a_projects_guard_is_made_with_its_first_host_survives_a_rebuild_and_goes_with_the_project() {
    let mut f = fixture();
    assert!(f.app.messaging_nets.is_empty(), "nothing before a host");
    assert!(join(&mut f.app, f.beta_term).ok);
    assert!(f.app.messaging_nets.contains_key(&f.beta));
    assert!(
        !f.app.messaging_nets.contains_key(&f.alpha),
        "Alpha has no host yet, so no state"
    );

    // Something recognisable in the guard, and a transport registered with the first host's epoch.
    let guard = f.app.messaging_nets[&f.beta].guard.clone();
    guard.drain_send_budget();
    assert_eq!(guard.budgets().0, 0);
    let old_registry = f.app.messaging_hosts()[&f.beta].registry().clone();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let stream = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let registration = old_registry.register(&stream).expect("registered");
    assert!(old_registry.current(registration.mark()));

    f.app
        .state_mut()
        .rename_project(f.beta, "Beta2".into())
        .unwrap();
    f.app.sync_messaging_hosts();

    let host = &f.app.messaging_hosts()[&f.beta];
    assert_eq!(host.project_name(), "Beta2");
    // A rename is a new epoch (spec 5.7): both budgets are full again. The state is still the project's, not the
    // host's: the new host's guard is the same one, so draining it drains the project's.
    assert_eq!(
        host.guard().budgets().0,
        5,
        "the epoch's end refilled the budgets"
    );
    host.guard().drain_send_budget();
    assert_eq!(
        guard.budgets().0,
        0,
        "the new host's guard is the project's own"
    );
    assert!(
        !old_registry.current(registration.mark()),
        "the replaced host's transports are cut over"
    );
    assert!(
        !std::sync::Arc::ptr_eq(host.registry(), &old_registry),
        "a rebuilt host has a registry of its own"
    );
    assert!(
        host.registry()
            .current(host.registry().register(&stream).unwrap().mark())
    );

    f.app.state_mut().delete_project_cascade(f.beta);
    f.app.sync_messaging_hosts();
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
    assert!(
        !f.app.messaging_nets.contains_key(&f.beta),
        "the project's state goes with the project"
    );
}

/// #357 review F1: a project whose passcode was cleared has no host, but its guard stays (the project still
/// exists); deleting it then must still drop that state.
#[test]
fn deleting_a_project_with_no_host_drops_its_messaging_state() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);
    assert!(f.app.messaging_nets.contains_key(&f.beta));

    set_passcode(&mut f.app, f.beta, None);
    f.app.sync_messaging_hosts();
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
    assert!(
        f.app.messaging_nets.contains_key(&f.beta),
        "the project still exists: its guard stays"
    );

    f.app.state_mut().delete_project_cascade(f.beta);
    f.app.sync_messaging_hosts();
    assert!(!f.app.messaging_nets.contains_key(&f.beta));
}

#[test]
fn closing_a_joined_terminal_leaves_its_host() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);

    f.app.close_terminal(f.beta_term);

    assert!(
        f.app.messaging_hosts()[&f.beta]
            .get_info(f.beta_term)
            .is_none()
    );
}

// --- the project modal is the only way a passcode reaches `Project.passcode` ---

use crate::state::modal::Modal;

fn type_into_focused(app: &mut App, text: &str) {
    let modal = app.state_mut().modal_stack.last_mut().expect("modal");
    let field = modal.text_field_mut().expect("a text field is focused");
    field.select_all();
    let _ = field.cut();
    for c in text.chars() {
        field.insert_char(c);
    }
}

/// Confirms the top modal and lets its closing animation finish (instant
/// for a native modal on Windows, ~100 ms inline on a headless macOS test
/// window), so `on_complete` has run.
fn confirm_and_settle(app: &mut App) {
    app.confirm_top_modal();
    for _ in 0..100 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

fn passcode_of(app: &App, name: &str) -> Option<String> {
    app.state()
        .projects
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("project {name}"))
        .passcode
        .as_set()
        .map(str::to_string)
}

#[test]
fn creating_and_renaming_a_project_through_the_modal_writes_the_trimmed_passcode() {
    let mut app = App::new_test_app().unwrap();

    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Lan");
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    type_into_focused(&mut app, "  s3cret-pass-ok  ");
    confirm_and_settle(&mut app);
    assert_eq!(passcode_of(&app, "Lan").as_deref(), Some("s3cret-pass-ok"));
    let pid = app
        .state()
        .projects
        .iter()
        .find(|p| p.name == "Lan")
        .unwrap()
        .id;

    // Rename keeps a passcode it was opened with ...
    app.push_modal(Modal::rename_project(
        pid,
        "Lan",
        &ProjectPasscode::set_in_store("s3cret-pass-ok"),
    ));
    type_into_focused(&mut app, "Lan2");
    confirm_and_settle(&mut app);
    assert_eq!(passcode_of(&app, "Lan2").as_deref(), Some("s3cret-pass-ok"));

    // ... and clearing the field removes it (whitespace counts as empty).
    app.push_modal(Modal::rename_project(
        pid,
        "Lan2",
        &ProjectPasscode::set_in_store("s3cret-pass-ok"),
    ));
    app.state_mut().modal_stack.last_mut().unwrap().focus_next();
    type_into_focused(&mut app, "   ");
    confirm_and_settle(&mut app);
    assert_eq!(passcode_of(&app, "Lan2"), None);

    // A project created without a passcode has none.
    app.push_modal(Modal::new_project());
    type_into_focused(&mut app, "Plain");
    confirm_and_settle(&mut app);
    assert_eq!(passcode_of(&app, "Plain"), None);
}

/// v0.5.7: a send names the role its own terminal joined with, resolved on
/// the UI thread; a terminal that only sends names none.
#[test]
fn a_send_names_the_role_the_sending_terminal_joined_with_or_none() {
    use crate::app::messaging::IpcStep;
    use crate::messaging::NetJob;

    let mut f = fixture();
    let send = |tid: TerminalId| IpcRequest::MsgSend {
        terminal: tid.into_uuid().to_string(),
        target_id: Some("ae800694-f7ae-42cd-9c9d-1560e7ff05bd".into()),
        target_role: None,
        message: "hi".into(),
        no_enter: false,
        all: false,
        wait_secs: None,
    };

    let IpcStep::Network(
        pid,
        NetJob::Send {
            sender_term,
            sender_role,
            ..
        },
    ) = f
        .app
        .dispatch_ipc_request(send(f.alpha_term), std::time::Instant::now())
    else {
        panic!("a send is a network job");
    };
    assert_eq!(pid, f.alpha);
    assert_eq!(sender_term, Some(f.alpha_term.into_uuid().to_string()));
    assert_eq!(sender_role, None, "not joined: no role to name");

    assert!(join(&mut f.app, f.alpha_term).ok);
    let IpcStep::Network(_, NetJob::Send { sender_role, .. }) = f
        .app
        .dispatch_ipc_request(send(f.alpha_term), std::time::Instant::now())
    else {
        panic!("a send is a network job");
    };
    assert_eq!(sender_role.as_deref(), Some("dev"));
}

#[test]
fn a_project_with_a_passcode_gets_its_host_in_phase_a_without_any_msg_request() {
    let mut f = fixture();
    assert!(f.app.messaging_hosts().is_empty());
    f.app.sync_messaging_hosts();
    let hosts = f.app.messaging_hosts();
    assert!(hosts.contains_key(&f.alpha));
    assert!(hosts.contains_key(&f.beta));
}

fn status(app: &mut App, tid: TerminalId) -> IpcResponse {
    app.handle_ipc_request(IpcRequest::MsgStatus {
        terminal: tid.into_uuid().to_string(),
    })
}

/// Pump Phase A until the async build lands (at most 2 s).
fn pump_until_host(app: &mut App, pid: ProjectId) {
    for _ in 0..100 {
        app.sync_messaging_hosts();
        if app.messaging_hosts().contains_key(&pid) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the host never came up");
}

#[test]
fn an_async_start_answers_starting_then_ok() {
    let mut f = fixture();
    f.app.test_set_messaging_async_start();
    let first = status(&mut f.app, f.alpha_term);
    assert!(!first.ok);
    assert_eq!(
        first.error.as_deref(),
        Some(noriba_viewer::protocol::MSG_STARTING)
    );
    pump_until_host(&mut f.app, f.alpha);
    let second = status(&mut f.app, f.alpha_term);
    assert!(second.ok, "{second:?}");
}

#[test]
fn a_rename_during_startup_keeps_the_joins() {
    let mut f = fixture();
    // The first host is built synchronously and joined, then the project is
    // renamed while the replacement is built in the background.
    assert!(join(&mut f.app, f.beta_term).ok);
    f.app.test_set_messaging_async_start();
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == f.beta)
        .unwrap()
        .name = "Beta2".into();
    f.app.sync_messaging_hosts();
    // The old host does no work while the new one is built (spec 5.7): it left service at the switch.
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
    for _ in 0..100 {
        f.app.sync_messaging_hosts();
        if f.app
            .messaging_hosts()
            .get(&f.beta)
            .is_some_and(|h| h.project_name() == "Beta2")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let host = &f.app.messaging_hosts()[&f.beta];
    assert_eq!(host.project_name(), "Beta2");
    assert!(host.get_info(f.beta_term).is_some());
}

#[test]
fn a_joined_terminal_is_persisted_in_workspace_and_leave_clears_it() {
    let mut f = fixture();
    let resp = join(&mut f.app, f.alpha_term);
    assert!(resp.ok, "{resp:?}");

    let term = f
        .app
        .state()
        .find_terminal(f.alpha_term)
        .expect("alpha_term exists");
    let join_info = term.messaging.as_ref().expect("join info is persisted");
    assert_eq!(join_info.role, "dev");
    assert!(join_info.auto_enter);

    let leave_resp = f.app.handle_ipc_request(IpcRequest::MsgLeave {
        terminal: f.alpha_term.into_uuid().to_string(),
    });
    assert!(leave_resp.ok, "{leave_resp:?}");

    let term_after = f
        .app
        .state()
        .find_terminal(f.alpha_term)
        .expect("alpha_term exists");
    assert!(
        term_after.messaging.is_none(),
        "leave clears persisted join"
    );
}

#[test]
fn a_restored_workspace_rejoins_terminals_when_messaging_host_installs() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.alpha_term).ok);

    let ws = crate::state::persist::snapshot(f.app.state());
    let mut restored_app = App::new_test_app().unwrap();
    *restored_app.state_mut() = crate::state::app_state::AppState::from_workspace(&ws);
    // The saved file holds only the store marker (`Loading` after restore);
    // stand in for the boot load that fills the passcode back in (#332).
    for p in &mut restored_app.state_mut().projects {
        if p.id == f.alpha && p.passcode == ProjectPasscode::Loading {
            p.passcode = ProjectPasscode::set_in_store("first-project-pass");
        }
    }

    assert!(restored_app.messaging_hosts().is_empty());
    restored_app.sync_messaging_hosts();

    let hosts = restored_app.messaging_hosts();
    let host = hosts.get(&f.alpha).expect("host for alpha project");
    let info = host
        .get_info(f.alpha_term)
        .expect("alpha_term was auto-rejoined");
    assert_eq!(info.role, "dev");
    assert!(info.auto_enter);

    let st = status(&mut restored_app, f.alpha_term);
    assert!(st.ok);
    assert!(st.data.as_deref().unwrap().contains("Joined: true"));
}

fn status_error(app: &mut App, tid: TerminalId) -> Option<String> {
    app.handle_ipc_request(IpcRequest::MsgStatus {
        terminal: tid.into_uuid().to_string(),
    })
    .error
}

/// #332: a passcode still being read from the OS store is "wait", not
/// "missing"; `noriba-cli` does not retry on it.
#[test]
fn a_loading_passcode_is_reported_as_waiting_for_the_store() {
    let mut f = fixture();
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == f.beta)
        .unwrap()
        .passcode = ProjectPasscode::Loading;
    assert_eq!(
        status_error(&mut f.app, f.beta_term).as_deref(),
        Some(noriba_viewer::protocol::MSG_PASSCODE_LOADING)
    );
    let joined = join(&mut f.app, f.beta_term);
    assert_eq!(
        joined.error.as_deref(),
        Some(noriba_viewer::protocol::MSG_PASSCODE_LOADING)
    );
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
}

/// #332: a denied / failed store read is not a missing passcode either.
#[test]
fn an_unreadable_passcode_is_reported_as_such_not_as_missing() {
    use crate::passcode_store::StoreError;
    let mut f = fixture();
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == f.beta)
        .unwrap()
        .passcode = ProjectPasscode::Unreadable(StoreError::Denied);
    let joined = join(&mut f.app, f.beta_term);
    assert_eq!(
        joined.error.as_deref(),
        Some(noriba_viewer::protocol::MSG_PASSCODE_UNREADABLE)
    );
    assert_eq!(
        status_error(&mut f.app, f.beta_term).as_deref(),
        Some(noriba_viewer::protocol::MSG_PASSCODE_UNREADABLE)
    );
    assert!(!f.app.messaging_hosts().contains_key(&f.beta));
}

/// #332: guards the old text for a project with no passcode at all.
#[test]
fn a_missing_passcode_still_says_no_passcode() {
    let mut f = fixture();
    set_passcode(&mut f.app, f.beta, None);
    assert_eq!(
        status_error(&mut f.app, f.beta_term).as_deref(),
        Some("no passcode configured for this project")
    );
}

/// #332: `terminal open --role` names the store state too.
#[test]
fn terminal_open_with_a_role_reports_the_store_state() {
    let mut f = fixture();
    f.app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == f.alpha)
        .unwrap()
        .passcode = ProjectPasscode::Loading;
    let count = f.project().terminals.len();
    let resp = f.app.handle_ipc_request(IpcRequest::TerminalOpen {
        terminal: f.alpha_term.into_uuid().to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: Some("dev".into()),
        desc: None,
        auto_enter: false,
        raw: false,
        share_screen: true,
        background: false,
    });
    assert_eq!(
        resp.error.as_deref(),
        Some(noriba_viewer::protocol::MSG_PASSCODE_LOADING)
    );
    assert_eq!(f.project().terminals.len(), count);
}

/// A connected subscriber of Beta's host that has taken the list every subscriber is sent on registration.
fn subscriber_with_a_list(
    f: &mut Fixture,
) -> crate::messaging::mirror_test_client::TestMirrorClient {
    use noriba_messaging::mirror::MirrorFrame;
    assert!(join(&mut f.app, f.beta_term).ok);
    f.app.sync_mirror_publish(std::time::Instant::now());
    let host = &f.app.messaging_hosts()[&f.beta];
    let key =
        noriba_messaging::crypto::MasterKey::derive(host.project_name(), "second-project-pass");
    let mut c = crate::messaging::mirror_test_client::TestMirrorClient::connect_with_version(
        host.listener_port(),
        &key,
        [9; 16],
        "0.5.25",
    );
    match c.wait_for(std::time::Duration::from_secs(3), |f| {
        matches!(f, MirrorFrame::TerminalsV2 { .. })
    }) {
        Some(MirrorFrame::TerminalsV2 { .. }) => {}
        other => panic!("expected the registration list, got {other:?}"),
    }
    c
}

/// The lists a subscriber is sent until its connection ends (or `within` passes), and whether it ended.
fn lists_until_closed(
    c: &mut crate::messaging::mirror_test_client::TestMirrorClient,
    within: std::time::Duration,
) -> (Vec<usize>, bool) {
    use noriba_messaging::mirror::MirrorFrame;
    let (frames, closed) = c.frames_until_closed(within);
    let lists = frames
        .into_iter()
        .filter_map(|f| match f {
            MirrorFrame::TerminalsV2 { all, .. } => Some(all.len()),
            _ => None,
        })
        .collect();
    (lists, closed)
}

/// #357 D11: a deleted project says goodbye (the empty list) to its subscribers before its epoch ends.
#[test]
fn deleting_a_project_says_goodbye_to_its_subscribers() {
    let mut f = fixture();
    let mut c = subscriber_with_a_list(&mut f);
    // The farewell has to leave within the flush wait; give the writer far more than the production 500 ms.
    set_cleanup_seams(CleanupSeams {
        farewell_flush: Some(std::time::Duration::from_secs(5)),
        ..CleanupSeams::default()
    });

    f.app.state_mut().delete_project_cascade(f.beta);
    f.app.sync_messaging_hosts();

    let (lists, closed) = lists_until_closed(&mut c, std::time::Duration::from_secs(5));
    set_cleanup_seams(CleanupSeams::default());
    assert_eq!(lists, vec![0], "the farewell is the empty list: {lists:?}");
    assert!(closed);
}

/// #357 D11: a cleared passcode ends the epoch first; its peers may no longer hold the passcode, so no goodbye.
#[test]
fn clearing_the_passcode_ends_the_epoch_without_a_goodbye() {
    let mut f = fixture();
    let mut c = subscriber_with_a_list(&mut f);

    set_passcode(&mut f.app, f.beta, None);
    f.app.sync_messaging_hosts();

    let (lists, closed) = lists_until_closed(&mut c, std::time::Duration::from_secs(5));
    assert!(lists.is_empty(), "nothing after the cutover: {lists:?}");
    assert!(closed);
}

/// #357 spec 5.2: the tickets of a project belong to the installed host. A rebuilt host takes the guard over when it
/// is installed, so the tickets the peers bound to the old instance end then.
#[test]
fn installing_a_rebuilt_host_ends_the_tickets_bound_to_the_old_instance() {
    let mut f = fixture();
    assert!(join(&mut f.app, f.beta_term).ok);
    let guard = f.app.messaging_nets[&f.beta].guard.clone();
    guard.install_ticket(noriba_messaging::handshake::PendingTicket {
        id: [1; 16],
        secret: zeroize::Zeroizing::new([2; 32]),
        peer: [7; 16],
        epoch: guard.epoch(),
    });
    assert!(guard.has_tickets(&[7; 16]));

    f.app
        .state_mut()
        .rename_project(f.beta, "Beta2".into())
        .unwrap();
    f.app.sync_messaging_hosts();

    assert_eq!(f.app.messaging_hosts()[&f.beta].project_name(), "Beta2");
    assert!(
        guard.ticket_ids().is_empty(),
        "the old instance's tickets ended at the install"
    );
}
