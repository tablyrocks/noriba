//! `DiscoveryService` lifecycle (v0.5.4 Gate 2 review, Important): an
//! `unregister` returns only once the daemon has put the Goodbye (TTL = 0) on
//! the wire, and dropping the service shuts the mdns-sd daemon thread down
//! (its loop otherwise runs until process exit, keeping the 5353 socket).
//! These tests start a real daemon on this machine's interfaces; they talk
//! to nobody else.

use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService, SERVICE_TYPE};
use noriba_messaging::peers::PeerTable;

const PROJECT_HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn service() -> DiscoveryService {
    DiscoveryService::new().expect("mDNS daemon starts")
}

#[test]
fn unregister_of_an_unknown_instance_is_an_error_not_a_silent_success() {
    let svc = service();
    assert!(svc.unregister("nobody_1").is_err());
}

#[test]
fn register_then_unregister_is_acknowledged_once() {
    let svc = service();
    let instance = svc
        .register_terminal(PROJECT_HASH, "term-ack", "dev", "ack-host", None, 4321)
        .expect("register");
    assert_eq!(instance, "term-ack_4321");
    svc.unregister(&instance)
        .expect("the daemon acknowledges the Goodbye");
    assert!(
        svc.unregister(&instance).is_err(),
        "a second unregister finds nothing to say goodbye to"
    );
}

#[test]
fn shutdown_is_acknowledged_and_leaves_a_disabled_service() {
    let mut svc = service();
    assert!(svc.is_enabled());
    svc.shutdown()
        .expect("the daemon acknowledges the shutdown");
    assert!(!svc.is_enabled());
    svc.shutdown().expect("a second shutdown is a no-op");
    let name = svc
        .register_terminal(PROJECT_HASH, "term-late", "dev", "h", None, 1)
        .expect("a shut-down service hands back the name like a disabled one");
    assert_eq!(name, "term-late_1");
    assert!(svc.unregister(&name).is_ok());
}

#[test]
fn a_disabled_service_has_no_op_unregister_and_shutdown() {
    let mut svc = DiscoveryService::disabled();
    assert!(svc.unregister("anything").is_ok());
    svc.shutdown().expect("nothing to shut down");
    let table = PeerTable::new();
    let mut handle = svc
        .browse_peers_continuous(PROJECT_HASH, Arc::clone(&table))
        .expect("a disabled service browses nothing");
    handle.stop();
    assert!(table.snapshot().is_empty());
}

/// Waits (up to `limit`) until `pred` holds for the table's snapshot.
fn wait_until(
    table: &PeerTable,
    limit: Duration,
    pred: impl Fn(&[DiscoveredPeer]) -> bool,
) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        let seen = table.generation();
        if pred(&table.snapshot()) {
            return true;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        table.wait_past(seen, left.min(Duration::from_millis(200)));
    }
}

#[test]
fn register_then_browse_finds_the_terminal_and_goodbye_removes_it() {
    let svc = service();
    let browser = service();
    let instance = svc
        .register_terminal(
            PROJECT_HASH,
            "term-rt",
            "reviewer",
            "rt-host",
            Some("round trip"),
            4322,
        )
        .expect("register");

    let table = PeerTable::new();
    let mut handle = browser
        .browse_peers_continuous(PROJECT_HASH, Arc::clone(&table))
        .expect("browse");
    assert!(
        wait_until(&table, Duration::from_secs(5), |peers| peers
            .iter()
            .any(|p| p.terminal_id == "term-rt")),
        "another daemon's registration is browsable, found {:?}",
        table.snapshot()
    );
    let found = table.snapshot();
    let me = found
        .iter()
        .find(|p| p.terminal_id == "term-rt")
        .expect("found above");
    assert_eq!(me.instance_name, format!("{instance}.{SERVICE_TYPE}"));
    assert_eq!(me.role, "reviewer");
    assert_eq!(me.host, "rt-host");
    assert_eq!(me.desc.as_deref(), Some("round trip"));
    assert_eq!(me.port, 4322);
    assert!(!me.addresses.is_empty(), "addresses are resolved: {me:?}");

    svc.unregister(&instance).expect("goodbye");
    // RFC 6762 §10.1: a record withdrawn by a Goodbye is kept for one more
    // second (mdns-sd reads its TTL 0 as 1) and only then evicted, which is
    // what hands the browse its `ServiceRemoved`. A Wi-Fi access point can
    // also reflect the last announcement back tens of ms after the Goodbye
    // and restart that second, so the browse (which never stops) outlasts it.
    assert!(
        wait_until(&table, Duration::from_secs(5), |peers| peers
            .iter()
            .all(|p| p.terminal_id != "term-rt")),
        "the Goodbye (TTL = 0) removes the terminal: {:?}",
        table.snapshot()
    );
    handle.stop();
}

#[test]
fn a_terminal_of_another_project_is_not_browsed() {
    // Hashes nobody else in this binary registers under (the other tests
    // run in parallel and would otherwise be found here).
    const REGISTERED: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    const BROWSED: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    let svc = service();
    let instance = svc
        .register_terminal(REGISTERED, "term-other", "dev", "other-host", None, 4323)
        .expect("register");
    let table = PeerTable::new();
    let mut handle = svc
        .browse_peers_continuous(BROWSED, Arc::clone(&table))
        .expect("browse");
    let appeared = wait_until(&table, Duration::from_secs(2), |peers| !peers.is_empty());
    assert!(
        !appeared,
        "another project's terminal is not resolved: {:?}",
        table.snapshot()
    );
    handle.stop();
    svc.unregister(&instance).expect("goodbye");
}

/// v0.5.5 hotfix: `msg list` on one noriba saw nobody registered by another
/// noriba, on the same host or across the LAN. mdns-sd (0.21.5) answers a
/// subtype PTR question with the base-type PTR in the answer section and the
/// subtype PTR only among the additionals, and a browsing daemon drops a
/// reply whose answers name none of its own queries, so a subtype browse
/// never learned of a peer. The same-daemon round trip above passes anyway
/// (own registrations are resolved locally), which is why this went unseen.
#[test]
fn a_terminal_registered_by_another_daemon_is_browsed() {
    const HASH: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    let registrar = service();
    let instance = registrar
        .register_terminal(HASH, "term-remote", "worker", "remote-host", None, 4324)
        .expect("register");
    // Let the registrar finish probing and send its unsolicited announcements
    // (mdns-sd announces twice within ~2 s of registering): a browse that
    // starts while an announcement is in flight is handed the subtype PTR in
    // that announcement's answers and passes by luck. A real `msg list` runs
    // long after the peer joined and only ever sees query replies.
    std::thread::sleep(Duration::from_secs(4));

    let browser = service();
    let table = PeerTable::new();
    let mut handle = browser
        .browse_peers_continuous(HASH, Arc::clone(&table))
        .expect("browse");
    assert!(
        wait_until(&table, Duration::from_secs(5), |peers| peers
            .iter()
            .any(|p| p.terminal_id == "term-remote")),
        "another daemon's registration is browsable, found {:?}",
        table.snapshot()
    );
    let found = table.snapshot();
    let peer = found
        .iter()
        .find(|p| p.terminal_id == "term-remote")
        .expect("found above");
    assert_eq!(peer.role, "worker");
    assert_eq!(peer.port, 4324);
    assert!(
        !peer.addresses.is_empty(),
        "addresses are resolved: {peer:?}"
    );

    handle.stop();
    registrar.unregister(&instance).expect("goodbye");
}
