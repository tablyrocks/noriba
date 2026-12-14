//! Helpers shared by the CPace end-to-end test files (`messaging_cpace_relay.rs`, `messaging_cpace_tickets.rs`,
//! `messaging_cpace_restart.rs`; #357): hosts of one process with a guard, directory and loopback-only
//! `NetView` of their own, the production send path, and the small waits of a test. Every item is used by every
//! file that includes this module (a file-specific helper stays in that file), so no item needs a lint allowance.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::admission::AdmissionLimits;
use noriba_gui::messaging::guard::{Clock, SystemClock};
use noriba_gui::messaging::watch_targets::WatchTargets;
use noriba_gui::messaging::{Destination, MessagingHost, ProjectNet, SendEnv, send_to};
use noriba_gui::state::ids::TerminalId;
use noriba_messaging::crypto::{MasterKey, project_tag};
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::mirror::wire::{TerminalState, WireStatus};
use noriba_messaging::net::SendOutcome;
use noriba_messaging::protocol::{MessagePayload, WIRE_VERSION};
use noriba_messaging::route::{IfaceV4, NetView};

pub const PROJECT: &str = "cpace-test";
pub const PASSCODE: &str = "correct horse battery staple";
pub const SEND_TIMEOUT: Duration = Duration::from_secs(5);

pub fn loopback(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

/// The project key, derived once (Argon2id): every handshake of a test reuses it, so no derivation runs inside a
/// timed section (a msg1 deadline, a send timeout).
pub fn key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive(PROJECT, PASSCODE))
        .clone()
}

pub fn wait_until(what: &str, d: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + d;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// The interface table of a PC that has only loopback and routes everything out of it: every dial of a test
/// peer on 127.0.0.1 passes the scope and the route check without reading the OS tables.
pub struct LoopbackNet;

impl NetView for LoopbackNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: Ipv4Addr::LOCALHOST,
            prefix: 8,
        }])
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(Ipv4Addr::LOCALHOST)
    }
}

/// The default budgets (5 guesses), every limit widened for the several connections of one IP that every
/// loopback peer makes.
pub fn wide_limits() -> AdmissionLimits {
    AdmissionLimits {
        normal: 64,
        per_ip: 64,
        handshake: 64,
        threads: 128,
        ..AdmissionLimits::default()
    }
}

/// A project state on `clock` with `limits` and the loopback-only interface table.
pub fn net_on(clock: Arc<dyn Clock>, limits: AdmissionLimits) -> ProjectNet {
    let mut net = ProjectNet::with_clock(clock);
    net.admission = noriba_gui::messaging::admission::Admission::new(limits);
    net.net = Arc::new(LoopbackNet);
    net
}

pub fn host_on(net: &ProjectNet) -> MessagingHost {
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    MessagingHost::new_with_discovery(
        PROJECT,
        zeroize::Zeroizing::new(PASSCODE.to_string()),
        wake,
        DiscoveryService::disabled(),
        net.host_parts(),
    )
    .expect("messaging host")
}

/// A host on the real clock with wide limits.
pub fn host() -> MessagingHost {
    host_on(&net_on(Arc::new(SystemClock), wide_limits()))
}

/// The record of a listener on `port` as it would be browsed.
pub fn record(id: &str, role: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_{port}._noriba._tcp.local."),
        project_tag: project_tag(PROJECT),
        terminal_id: id.into(),
        role: role.into(),
        host: "another-host".into(),
        desc: None,
        port,
        addresses: vec!["127.0.0.1".parse().unwrap()],
    }
}

/// `host` joins the terminal `tid` with `role` and publishes it.
pub fn join_as(host: &mut MessagingHost, tid: TerminalId, role: &str) {
    host.join(tid, role, None, true, false, true).expect("join");
    host.publish_terminals(
        vec![TerminalState {
            id: *tid.into_uuid().as_bytes(),
            name: "t".into(),
            role: role.into(),
            cols: 4,
            lines: 2,
            status: WireStatus::Idle,
            waiting: None,
            shares_screen: true,
        }],
        Vec::new(),
    );
}

/// `host` joins a terminal with `role` and publishes it; answers the terminal's id.
pub fn join_terminal(host: &mut MessagingHost, role: &str) -> String {
    let tid = TerminalId::new();
    join_as(host, tid, role);
    tid.into_uuid().to_string()
}

/// A host with a terminal of `role`: the host and the terminal's id.
pub fn receiver(role: &str) -> (MessagingHost, String) {
    let mut h = host();
    let id = join_terminal(&mut h, role);
    (h, id)
}

fn payload(content: &str, target_id: &str) -> MessagePayload {
    MessagePayload {
        v: WIRE_VERSION,
        sender_host: "a-host".into(),
        sender_term: None,
        sender_role: None,
        target_id: Some(target_id.into()),
        target_role: None,
        content: content.into(),
        no_enter: false,
    }
}

/// A destination for `b`'s terminal `id` at `addr`.
pub fn destination(b: &MessagingHost, addr: SocketAddrV4, id: &str) -> Destination {
    Destination {
        instance: b.instance(),
        terminal: *uuid::Uuid::parse_str(id).unwrap().as_bytes(),
        role: "worker".into(),
        host: "another-host".into(),
        addr,
        live: true,
        session: 0,
    }
}

/// `msg send` of `content` from `a` to `dest`, through the production send path of the host's own guard,
/// directory and registry (a fresh candidate table: nothing of the watcher's backoffs is shared).
pub fn send(a: &MessagingHost, dest: &Destination, content: &str) -> SendOutcome {
    send_with_hook(a, dest, content, None)
}

/// `send` with `after_handshake` run between the handshake and the body (the test seam of the send path).
pub fn send_with_hook(
    a: &MessagingHost,
    dest: &Destination,
    content: &str,
    after_handshake: Option<&(dyn Fn() + Send + Sync)>,
) -> SendOutcome {
    let targets = Mutex::new(WatchTargets::new());
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let key = key();
    let named = noriba_gui::messaging::named::NamedHub::disabled();
    let env = SendEnv {
        key: &key,
        instance: a.instance(),
        listener_port: a.listener_port(),
        guard: a.guard(),
        directory: a.directory(),
        targets: &targets,
        net: &LoopbackNet,
        named: &named,
        connector: None,
        registry: a.registry(),
        wake: &wake,
        after_handshake,
    };
    send_to(
        dest,
        &env,
        &payload(content, &uuid::Uuid::from_bytes(dest.terminal).to_string()),
        SEND_TIMEOUT,
    )
}

/// What `host` has been given, waiting up to `wait` for the first message.
pub fn incoming(host: &MessagingHost, wait: Duration) -> Vec<String> {
    let end = Instant::now() + wait;
    loop {
        let got: Vec<String> = host
            .drain_incoming()
            .into_iter()
            .map(|m| m.content)
            .collect();
        if !got.is_empty() || Instant::now() >= end {
            return got;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Whether `a` has stopped its bare attempts at `addr` (spec 5.7: a bare try that ends in `BadTag` pauses the address).
pub fn paused(a: &MessagingHost, addr: SocketAddrV4) -> bool {
    a.guard().status().paused.iter().any(|(p, _)| *p == addr)
}
