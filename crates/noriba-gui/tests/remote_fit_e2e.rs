//! #479 end to end over loopback: two or three real `App`s (one host PC and
//! one or two viewing PCs). Each `App` has its own instance id, shares the
//! seeded project name and passcode, and announces 1.2.0. mDNS is off: each
//! viewing PC is handed the host PC's `PeerEvent::Resolved` record directly.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::primitives::Rect;
use noriba_gui::app::App;
use noriba_gui::messaging::gethostname;
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::project::ProjectPasscode;
use noriba_gui::widget_tree::draw::remote_scale;
use noriba_input::{KeyCode, KeyEvent, Modifiers};
use noriba_messaging::discovery::DiscoveredPeer;
use noriba_messaging::mirror::InputKey;
use noriba_messaging::peers::PeerEvent;
use noriba_pty::FakePty;
use noriba_viewer::protocol::IpcRequest;

const PASSCODE: &str = "e2e fit passcode";
const HOST_SIZE: (u16, u16) = (200, 50);
const VIEWER_A_SIZE: (u16, u16) = (100, 30);
const VIEWER_B_SIZE: (u16, u16) = (80, 24);
const WAIT_WITHIN: Duration = Duration::from_secs(5);
const CELL: (f32, f32) = (10.0, 20.0);

struct HostPc {
    app: App,
    pid: ProjectId,
    tid: TerminalId,
    remote_id: [u8; 16],
    _fake: Arc<Mutex<FakePty>>,
}

impl HostPc {
    fn new() -> Self {
        let mut app = App::new_test_app().expect("host app");
        let pid = app.state().active_project.expect("seeded project");
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .expect("project")
            .passcode = ProjectPasscode::set_in_store(PASSCODE);
        app.set_window_active_for_test(true);
        app.set_window_focus(true);
        let (tid, fake) = app.test_seed_fake_session();
        app.test_set_fit_layout(HOST_SIZE);
        // Occluded keeps `render()` in Phase A so the test's `HOST_SIZE` layout stays intact.
        app.set_window_occluded(true);
        app.render().expect("host initial render");
        let host = app
            .messaging_hosts()
            .get(&pid)
            .expect("host builds a messaging host");
        host.test_set_mirror_app_version("1.2.0");
        let _resp = app.handle_ipc_request(IpcRequest::MsgJoin {
            terminal: tid.into_uuid().to_string(),
            role: "dev".into(),
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
        });
        app.render().expect("host publish render");
        let remote_id = tid.into_uuid().into_bytes();
        Self {
            app,
            pid,
            tid,
            remote_id,
            _fake: fake,
        }
    }

    fn port(&self) -> u16 {
        self.app.messaging_hosts()[&self.pid].listener_port()
    }

    fn project_name(&self) -> String {
        self.app.messaging_hosts()[&self.pid]
            .project_name()
            .to_string()
    }

    fn dims(&self) -> (u16, u16) {
        self.app.test_session_dims(self.tid)
    }

    fn sized_for(&self) -> Option<&str> {
        self.app.test_sized_for(self.tid)
    }

    fn viewers(&self) -> usize {
        self.app.messaging_hosts()[&self.pid].viewers()
    }

    fn sever(&self) {
        self.app.messaging_hosts()[&self.pid]
            .registry()
            .sever_transports();
    }

    fn has_connected_fit_slot(&self, size: (u16, u16)) -> bool {
        self.app.test_has_connected_fit_slot(size)
    }

    fn peer_record(&self) -> DiscoveredPeer {
        DiscoveredPeer {
            instance_name: "host-dev".into(),
            project_tag: noriba_messaging::crypto::project_tag(&self.project_name()),
            terminal_id: uuid::Uuid::from_bytes(self.remote_id).to_string(),
            role: "dev".into(),
            host: gethostname(),
            desc: None,
            port: self.port(),
            addresses: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        }
    }

    fn press_key(&mut self, ch: char) {
        self.app.handle_key(KeyEvent {
            code: KeyCode::Char(ch),
            modifiers: Modifiers::default(),
        });
    }
}

struct ViewerPc {
    app: App,
    pid: ProjectId,
    rid: TerminalId,
}

impl ViewerPc {
    fn new(host: &HostPc, size: (u16, u16)) -> Self {
        let mut app = App::new_test_app().expect("viewer app");
        let pid = app.state().active_project.expect("seeded project");
        app.state_mut()
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .expect("project")
            .passcode = ProjectPasscode::set_in_store(PASSCODE);
        app.set_window_active_for_test(true);
        app.set_window_focus(true);
        app.test_set_fit_layout(size);
        // Occluded keeps `render()` in Phase A so each viewer keeps its configured size
        // without a layout pass overwriting `remote_fits.layout`.
        app.set_window_occluded(true);
        app.render().expect("viewer initial render");
        let vhost = app
            .messaging_hosts()
            .get(&pid)
            .expect("viewer builds a messaging host");
        vhost.test_set_mirror_app_version("1.2.0");
        vhost.peers().apply(PeerEvent::Resolved(host.peer_record()));
        Self {
            app,
            pid,
            rid: TerminalId::new(),
        }
    }

    fn reconnect(&self, host: &HostPc) {
        let vhost = &self.app.messaging_hosts()[&self.pid];
        vhost.peers().apply(PeerEvent::Resolved(host.peer_record()));
    }

    fn disconnect(&self) {
        let vhost = &self.app.messaging_hosts()[&self.pid];
        vhost.peers().apply(PeerEvent::Removed {
            fullname: "host-dev".into(),
        });
    }

    fn select_remote(&mut self) {
        self.app.set_active_terminal(self.rid);
        self.app.test_note_user_selected();
    }

    fn remote_dims(&self) -> Option<(u16, u16)> {
        self.app
            .state()
            .remote
            .get(self.rid)
            .map(|r| (r.cols, r.lines))
    }

    fn scale_for(&self, layout: (u16, u16)) -> Option<f32> {
        let r = self.app.state().remote.get(self.rid)?;
        let area = Rect::new(0.0, 0.0, layout.0 as f32 * CELL.0, layout.1 as f32 * CELL.1);
        Some(remote_scale(area, r.cols, r.lines, CELL))
    }
}

/// Drive `host` and `viewers` in Phase A until `pred` holds, or panic after `WAIT_WITHIN`.
fn pump_until(
    host: &mut HostPc,
    viewers: &mut [&mut ViewerPc],
    what: &str,
    mut pred: impl FnMut(&HostPc, &[&mut ViewerPc]) -> bool,
) {
    let deadline = Instant::now() + WAIT_WITHIN;
    loop {
        host.app.render().expect("host render");
        for v in viewers.iter_mut() {
            v.app.render().expect("viewer render");
        }
        if pred(host, viewers) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn discover(host: &mut HostPc, v: &mut ViewerPc) {
    let pid = v.pid;
    let mut found = None;
    pump_until(host, &mut [v], "remote row discovery", |_, vs| {
        if let Some(id) = vs[0]
            .app
            .state()
            .remote
            .of_project(pid)
            .map(|t| t.id)
            .next()
        {
            found = Some(id);
            true
        } else {
            false
        }
    });
    v.rid = found.expect("remote row id");
}

#[test]
fn selecting_shrinks_and_a_host_key_restores() {
    let mut host = HostPc::new();
    let mut viewer = ViewerPc::new(&host, VIEWER_A_SIZE);
    assert_eq!(host.dims(), HOST_SIZE);

    discover(&mut host, &mut viewer);
    viewer.select_remote();

    pump_until(
        &mut host,
        &mut [&mut viewer],
        "host and viewer to shrink to viewer size",
        |h, vs| h.dims() == VIEWER_A_SIZE && vs[0].remote_dims() == Some(VIEWER_A_SIZE),
    );
    assert_eq!(viewer.scale_for(VIEWER_A_SIZE), Some(1.0));
    assert!(host.sized_for().is_some());

    // A key typed on the host PC takes the size back to the host layout.
    host.press_key('x');
    pump_until(
        &mut host,
        &mut [&mut viewer],
        "host and viewer to restore host layout size",
        |h, vs| h.dims() == HOST_SIZE && vs[0].remote_dims() == Some(HOST_SIZE),
    );
    assert_eq!(host.sized_for(), None);
}

#[test]
fn a_woken_viewer_does_not_steal_the_size() {
    let mut host = HostPc::new();
    let mut viewer = ViewerPc::new(&host, VIEWER_A_SIZE);
    discover(&mut host, &mut viewer);
    viewer.select_remote();

    pump_until(
        &mut host,
        &mut [&mut viewer],
        "initial fit to viewer size",
        |h, vs| h.dims() == VIEWER_A_SIZE && vs[0].remote_dims() == Some(VIEWER_A_SIZE),
    );

    // Remove the mDNS record and sever the live transport so the connection truly drops.
    viewer.disconnect();
    host.sever();
    pump_until(
        &mut host,
        &mut [&mut viewer],
        "host to observe disconnect",
        |h, _| h.viewers() == 0,
    );

    // Operate the host PC while disconnected; the size returns to the host layout.
    host.press_key('a');
    pump_until(&mut host, &mut [&mut viewer], "host restore", |h, _| {
        h.dims() == HOST_SIZE && h.sized_for().is_none()
    });

    // Reconnect without touching the viewer; wait until the host has both the live
    // connection and the viewer's re-sent `Fit { operated: false }` slot.
    viewer.reconnect(&host);
    pump_until(
        &mut host,
        &mut [&mut viewer],
        "viewer reconnect and non-operated Fit slot",
        |h, vs| {
            h.viewers() == 1
                && vs[0].remote_dims() == Some(HOST_SIZE)
                && h.has_connected_fit_slot(VIEWER_A_SIZE)
        },
    );
    assert_eq!(
        host.dims(),
        HOST_SIZE,
        "a woken viewer must not steal the size"
    );
    assert_eq!(host.sized_for(), None);

    // A scroll on the viewer operates it and fits the terminal again.
    assert!(viewer.app.test_send_remote_active_key(InputKey::ScrollUp));
    pump_until(
        &mut host,
        &mut [&mut viewer],
        "viewer scroll to fit again",
        |h, vs| h.dims() == VIEWER_A_SIZE && vs[0].remote_dims() == Some(VIEWER_A_SIZE),
    );
}

#[test]
fn the_last_of_two_viewers_wins() {
    let mut host = HostPc::new();
    let mut viewer_a = ViewerPc::new(&host, VIEWER_A_SIZE);
    let mut viewer_b = ViewerPc::new(&host, VIEWER_B_SIZE);

    discover(&mut host, &mut viewer_a);
    discover(&mut host, &mut viewer_b);

    viewer_a.select_remote();
    pump_until(
        &mut host,
        &mut [&mut viewer_a, &mut viewer_b],
        "viewer A to win first",
        |h, _| h.dims() == VIEWER_A_SIZE,
    );

    viewer_b.select_remote();
    pump_until(
        &mut host,
        &mut [&mut viewer_a, &mut viewer_b],
        "viewer B to win last",
        |h, vs| {
            h.dims() == VIEWER_B_SIZE
                && vs[0].remote_dims() == Some(VIEWER_B_SIZE)
                && vs[1].remote_dims() == Some(VIEWER_B_SIZE)
        },
    );
    assert_eq!(viewer_a.remote_dims(), Some(VIEWER_B_SIZE));

    // Operating viewer A again expands the host back to viewer A's size (last wins, not smallest).
    assert!(viewer_a.app.test_send_remote_active_key(InputKey::ScrollUp));
    pump_until(
        &mut host,
        &mut [&mut viewer_a, &mut viewer_b],
        "viewer A to win again after viewer B",
        |h, vs| {
            h.dims() == VIEWER_A_SIZE
                && vs[0].remote_dims() == Some(VIEWER_A_SIZE)
                && vs[1].remote_dims() == Some(VIEWER_A_SIZE)
        },
    );
}

#[test]
fn a_waiting_fit_goes_out_in_phase_a_while_the_window_is_occluded() {
    let mut host = HostPc::new();
    let mut viewer = ViewerPc::new(&host, VIEWER_A_SIZE);
    discover(&mut host, &mut viewer);

    // `ViewerPc::new` starts occluded, so `render()` runs Phase A only (no layout pass).
    viewer.select_remote();
    // Prime the 300 ms settle timer via Phase A.
    viewer.app.render().expect("viewer Phase A prime");
    assert_eq!(host.dims(), HOST_SIZE);

    // Keep running Phase A only until the 300 ms settle time elapses and the real host resizes.
    pump_until(
        &mut host,
        &mut [&mut viewer],
        "occluded Phase A fit to reach real host",
        |h, vs| h.dims() == VIEWER_A_SIZE && vs[0].remote_dims() == Some(VIEWER_A_SIZE),
    );
    assert_eq!(viewer.scale_for(VIEWER_A_SIZE), Some(1.0));
}
