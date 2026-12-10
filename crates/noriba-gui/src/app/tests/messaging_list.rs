//! `msg list` copies the sender's own project host's join table into the job on the UI thread (spec 5.3 / 5.4):
//! another project in the same process never appears, and the worker is given a copy, not a view of UI state.

use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::app::messaging::IpcStep;
use crate::messaging::NetJob;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::ProjectPasscode;

struct Two {
    app: App,
    alpha_a: TerminalId,
    alpha_b: TerminalId,
    beta_term: TerminalId,
}

fn set_passcode(app: &mut App, pid: ProjectId, passcode: &str) {
    let p = app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    p.passcode = ProjectPasscode::set_in_store(passcode);
}

fn join(app: &mut App, tid: TerminalId, role: &str) {
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: role.into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
}

/// Alpha with two terminals, Beta with one; all three joined, with different roles.
fn two_projects() -> Two {
    let mut app = App::new_test_app().unwrap();
    let alpha = app.state().active_project.expect("seeded project");
    set_passcode(&mut app, alpha, "first-project-pass");
    let alpha_a = app.test_seed_active_terminal();
    let alpha_b = app.test_seed_active_terminal();
    let beta = app.state_mut().add_project("Beta".into());
    set_passcode(&mut app, beta, "second-project-pass");
    app.state_mut().set_active_project(beta);
    let beta_term = app.test_seed_active_terminal();
    app.state_mut().set_active_project(alpha);
    join(&mut app, alpha_a, "dev");
    join(&mut app, alpha_b, "tester");
    join(&mut app, beta_term, "secret");
    Two {
        app,
        alpha_a,
        alpha_b,
        beta_term,
    }
}

fn list_job(app: &mut App, sender: TerminalId, role_filter: Option<&str>) -> NetJob {
    let step = app.dispatch_ipc_request(
        IpcRequest::MsgList {
            terminal: sender.into_uuid().to_string(),
            role_filter: role_filter.map(str::to_string),
        },
        std::time::Instant::now(),
    );
    let IpcStep::Network(_, job) = step else {
        panic!("a list goes to the worker");
    };
    job
}

fn same_noriba(job: NetJob) -> Vec<([u8; 16], String)> {
    let NetJob::List {
        mut same_noriba, ..
    } = job
    else {
        panic!("a list job");
    };
    same_noriba.sort();
    same_noriba
}

#[test]
fn the_job_carries_the_joined_terminals_of_the_senders_project_only() {
    let mut t = two_projects();
    let mut want = vec![
        (*t.alpha_a.into_uuid().as_bytes(), "dev".to_string()),
        (*t.alpha_b.into_uuid().as_bytes(), "tester".to_string()),
    ];
    want.sort();
    let got = same_noriba(list_job(&mut t.app, t.alpha_a, None));
    assert_eq!(got, want);
    assert!(
        !got.iter()
            .any(|(id, _)| id == t.beta_term.into_uuid().as_bytes()),
        "project Beta's terminal never appears in Alpha's list"
    );
}

#[test]
fn the_other_project_gets_its_own_table() {
    let mut t = two_projects();
    let got = same_noriba(list_job(&mut t.app, t.beta_term, None));
    assert_eq!(
        got,
        vec![(*t.beta_term.into_uuid().as_bytes(), "secret".to_string())]
    );
}

#[test]
fn the_role_filter_is_left_to_the_worker() {
    let mut t = two_projects();
    let job = list_job(&mut t.app, t.alpha_a, Some("tester"));
    let NetJob::List {
        role_filter,
        same_noriba,
    } = job
    else {
        panic!("a list job");
    };
    assert_eq!(role_filter.as_deref(), Some("tester"));
    assert_eq!(
        same_noriba.len(),
        2,
        "the copy is not filtered on the UI thread"
    );
}

#[test]
fn each_project_lists_exactly_its_own_table_from_one_app() {
    // One App, both senders: any pick of a single host (whatever the map order) fails one of the two calls.
    let mut t = two_projects();
    let mut alpha = vec![
        (*t.alpha_a.into_uuid().as_bytes(), "dev".to_string()),
        (*t.alpha_b.into_uuid().as_bytes(), "tester".to_string()),
    ];
    alpha.sort();
    let beta = vec![(*t.beta_term.into_uuid().as_bytes(), "secret".to_string())];
    assert_eq!(same_noriba(list_job(&mut t.app, t.alpha_a, None)), alpha);
    assert_eq!(same_noriba(list_job(&mut t.app, t.beta_term, None)), beta);
}
