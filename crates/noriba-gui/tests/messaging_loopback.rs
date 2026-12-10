//! spec §7.1 `messaging_loopback`: the whole delivery path inside one process
//! with a real mDNS daemon. Two `MessagingHost`s of the same project (as two
//! noriba instances on one LAN would be) register, discover each other through
//! the base service type filtered on the TXT `project` (v0.5.5), reach the peer
//! over loopback (`candidate_addrs`),
//! authenticate with the project key and hand the frame to the joined
//! terminal's queue, waking the app. A host with another passcode is neither
//! listed nor delivered to, and a terminal that left is gone for the next send.
//! Every test uses its own project name so their mDNS worlds do not overlap.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::messaging::{HostParts, IncomingMessage, MessagingHost, NetJob, SendKit};
use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::discovery::DiscoveryService;
use noriba_pty::WakeFn;
use noriba_viewer::protocol::IpcResponse;

const PASSCODE: &str = "loopback passcode";

/// A host with a live mDNS daemon.
fn real_host(project: &str, passcode: &str) -> (MessagingHost, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = wakes.clone();
    let wake: WakeFn = Arc::new(move || {
        w.fetch_add(1, Ordering::SeqCst);
    });
    let discovery = DiscoveryService::new().expect("mDNS daemon");
    let host = MessagingHost::new_with_discovery(
        project,
        zeroize::Zeroizing::new(passcode.to_string()),
        wake,
        discovery,
        HostParts::standalone(),
    )
    .expect("messaging host");
    (host, wakes)
}

fn run(host: &MessagingHost, job: NetJob) -> IpcResponse {
    let (tx, rx) = mpsc::channel();
    host.submit(
        job,
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    rx.recv_timeout(REPLY_TIMEOUT)
        .expect("the worker answers inside the IPC budget")
}

/// `msg list` as the CLI would see it: the data rows of the table and its footer lines. Since Task 23a the
/// list shows the same-noriba table and the authenticated directory only, never an mDNS record, so a terminal
/// that another host joined is not listed here until a mirror session authenticated it.
fn list_text(host: &MessagingHost) -> (Vec<String>, Vec<String>) {
    let resp = run(
        host,
        NetJob::List {
            role_filter: None,
            same_noriba: Vec::new(),
        },
    );
    assert!(resp.ok, "{:?}", resp.error);
    let data = resp.data.unwrap_or_default();
    let mut lines = data.lines().skip(2);
    let rows = lines
        .by_ref()
        .take_while(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    let footers = lines
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    (rows, footers)
}

fn send(host: &MessagingHost, job: NetJob) -> IpcResponse {
    run(host, job)
}

fn send_to_role(role: &str, message: &str, no_enter: bool) -> NetJob {
    NetJob::Send {
        sender_term: Some("sender-term".into()),
        sender_role: Some("mac".into()),
        target_id: None,
        target_role: Some(role.into()),
        message: message.into(),
        no_enter,
        all: false,
        wait_secs: Some(3),
    }
}

fn wait_for_incoming(host: &MessagingHost) -> Vec<IncomingMessage> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let got = host.drain_incoming();
        if !got.is_empty() || Instant::now() >= deadline {
            return got;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_message_sent_by_one_host_reaches_the_joined_terminal_of_another_over_mdns_and_tcp() {
    const PROJECT: &str = "loopback-roundtrip";
    let (mut receiver, wakes) = real_host(PROJECT, PASSCODE);
    let (sender, _) = real_host(PROJECT, PASSCODE);
    let tid = TerminalId::new();
    receiver
        .join(tid, "worker", Some("loopback"), true, false, true)
        .expect("join");
    let id = tid.into_uuid().to_string();

    // Discovery alone never makes a list row (Task 23a); the send below finds the terminal through mDNS.
    let (rows, _) = list_text(&sender);
    assert!(
        !rows.iter().any(|r| r.starts_with(&id)),
        "an mDNS record is no row: {rows:?}"
    );

    let resp = send(&sender, send_to_role("worker", "echo loopback", true));
    assert!(resp.ok, "{:?}", resp.error);
    assert_eq!(
        resp.data.as_deref(),
        Some("Message delivered to 1 terminal(s)")
    );

    let got = wait_for_incoming(&receiver);
    assert_eq!(got.len(), 1, "exactly one delivery: {got:?}");
    assert_eq!(got[0].content, "echo loopback");
    assert_eq!(
        got[0].target_id.as_deref(),
        Some(id.as_str()),
        "the sender resolved the role to the exact terminal id"
    );
    assert!(got[0].no_enter);
    assert_eq!(
        got[0].sender_term.as_deref(),
        Some("sender-term"),
        "v0.5.7: the receiver keeps the sending terminal's id for the header"
    );
    assert_eq!(got[0].sender_role.as_deref(), Some("mac"));
    assert!(
        wakes.load(Ordering::SeqCst) >= 1,
        "the receiver wakes the app"
    );
    assert!(
        sender.drain_incoming().is_empty(),
        "the sender never delivers to itself"
    );

    receiver.leave(tid).expect("leave");
    // A Wi-Fi access point can reflect the receiver's last announcement back
    // tens of ms after its Goodbye, so a send that starts at once may still
    // see the terminal for a moment; it is retried until discovery settled.
    let settle = Instant::now() + Duration::from_secs(3);
    let resp = loop {
        let resp = send(&sender, send_to_role("worker", "echo again", false));
        if !resp.ok || Instant::now() >= settle {
            break resp;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // Whatever a send inside that window delivered is not the point here.
    let _ = receiver.drain_incoming();
    assert!(!resp.ok, "{resp:?}");
    assert!(
        resp.error
            .as_deref()
            .unwrap_or("")
            .contains("no matching destination"),
        "after leave the Goodbye removed the terminal: {:?}",
        resp.error
    );
    assert!(wait_for_incoming(&receiver).is_empty());
}

/// v0.5.5: the round trip above lists the terminal right after it joined,
/// while its daemon is still announcing, so even the subtype browse of
/// v0.5.4 found it (the announcement carries the subtype PTR in its answers)
/// and `msg list` was empty in real use, where the peer joined long before
/// anyone browsed. Here the browsing host's daemon is created only after the
/// peer's probe and both announcements are over, so it has nothing cached
/// and can only learn of the peer from a query reply.
#[test]
fn a_terminal_that_joined_long_ago_is_reached_by_a_host_started_later_and_not_listed_from_mdns() {
    const PROJECT: &str = "loopback-latecomer";
    let (mut receiver, _) = real_host(PROJECT, PASSCODE);
    let tid = TerminalId::new();
    receiver
        .join(tid, "worker", None, true, false, true)
        .expect("join");
    let id = tid.into_uuid().to_string();
    // mdns-sd probes for ~750 ms, announces, and announces once more ~1.1 s
    // later; nothing unsolicited goes out after that.
    std::thread::sleep(Duration::from_secs(4));

    let (sender, _) = real_host(PROJECT, PASSCODE);
    let (rows, _) = list_text(&sender);
    assert!(
        !rows.iter().any(|r| r.starts_with(&id)),
        "an mDNS record is no row: {rows:?}"
    );

    let resp = send(&sender, send_to_role("worker", "echo late", true));
    assert!(resp.ok, "{:?}", resp.error);
    let got = wait_for_incoming(&receiver);
    assert_eq!(got.len(), 1, "exactly one delivery: {got:?}");
    assert_eq!(got[0].content, "echo late");
    assert_eq!(got[0].target_id.as_deref(), Some(id.as_str()));

    receiver.leave(tid).expect("leave");
}

#[test]
fn a_host_with_another_passcode_is_never_delivered_to() {
    const PROJECT: &str = "loopback-passcodes";
    let (mut other, other_wakes) = real_host(PROJECT, "a different passcode");
    let (sender, _) = real_host(PROJECT, PASSCODE);
    let tid = TerminalId::new();
    other
        .join(tid, "worker", None, true, false, true)
        .expect("join");

    // Even a direct, mis-keyed connection to its port is refused at the
    // handshake. The mDNS tag is of the project NAME only (#357), so
    // discovery can list the terminal; the handshake still refuses every
    // delivery (the authenticated roster that hides it arrives with Task 17).
    let addr = format!("127.0.0.1:{}", other.listener_port())
        .parse()
        .unwrap();
    let key = noriba_messaging::crypto::MasterKey::derive(PROJECT, PASSCODE);
    let payload = noriba_messaging::protocol::MessagePayload::new(
        "ME",
        Some(tid.into_uuid().to_string()),
        None,
        "x",
    );
    let kit = SendKit::new();
    let env = kit.env(&key, [0xAB; 16], 0);
    assert!(
        matches!(
            noriba_gui::messaging::send_to(addr, &env, &payload, Duration::from_secs(3)),
            noriba_messaging::net::SendOutcome::NotSent(
                noriba_messaging::net::NotSentReason::Handshake(_)
            )
        ),
        "the wrong project key does not pass the handshake"
    );

    // The tag is of the project NAME only, so mDNS shows the other-passcode terminal to the browse; the
    // authenticated directory never holds it (Task 23a flips the old "listed until" assertion): no row, and the
    // address is counted in the unauthenticated-candidates footer once the watcher has it as a candidate.
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let (rows, footers) = list_text(&sender);
        assert!(
            !rows
                .iter()
                .any(|r| r.contains(&tid.into_uuid().to_string())),
            "never listed: {rows:?}"
        );
        if footers
            .iter()
            .any(|f| f.contains("unauthenticated candidate(s)"))
        {
            break;
        }
        assert!(Instant::now() < deadline, "the candidate was never counted");
        std::thread::sleep(Duration::from_millis(200));
    }

    let resp = send(&sender, send_to_role("worker", "echo nope", false));
    assert!(!resp.ok, "{resp:?}");
    assert!(
        resp.error
            .as_deref()
            .unwrap_or("")
            .contains("failed to deliver"),
        "{:?}",
        resp.error
    );
    assert!(wait_for_incoming(&other).is_empty());
    assert_eq!(
        other_wakes.load(Ordering::SeqCst),
        0,
        "nothing woke the other app"
    );
}

/// v0.5.6: a send proceeds at the first *deliverable* match. mdns-sd answers a
/// browse once per interface and IP family (each reply holding only that
/// interface's addresses, delayed by its own random 10-50 ms), so the first
/// `ServiceResolved` of a record carries one address chosen by that race:
/// measured on a Windows host, 20 of 20 first events held exactly one address
/// and 2 of 20 only an IPv6 one. The peer here advertises another host name,
/// so loopback is not an option and the send must find an IPv4 address. The
/// deterministic proof is the `send_can_stop` unit test; this one runs the
/// predicate over the `PeerTable` a continuous browse of a real daemon fills
/// (the first `Resolved` of a fullname may hold no IPv4 address, the merged
/// record must). The id is fresh so a Gate 1 run on another host of the same
/// LAN cannot answer for this peer.
#[test]
fn a_send_to_a_peer_on_another_host_never_stops_browsing_before_it_has_an_ipv4_address() {
    use noriba_gui::messaging::{candidate_addrs, select_targets, send_can_stop};
    use noriba_messaging::peers::{PeerEvent, PeerTable};
    const PROJECT: &str = "loopback-first-event";
    const LOCAL_HOST: &str = "the-sending-host";
    const PEER_HOST: &str = "a-peer-elsewhere";
    let id = TerminalId::new().into_uuid().to_string();
    let tag = noriba_messaging::crypto::project_tag(PROJECT);

    // The table's merge rule, deterministically: an address-less first record
    // is not deliverable, the same fullname with an IPv4 address is.
    let seeded = PeerTable::new();
    let mut first = noriba_messaging::discovery::DiscoveredPeer {
        instance_name: format!("{id}_40060._noriba._tcp.local."),
        project_tag: tag.clone(),
        terminal_id: id.clone(),
        role: "worker".into(),
        host: PEER_HOST.into(),
        desc: None,
        port: 40060,
        addresses: vec!["fe80::1".parse().unwrap()],
    };
    seeded.apply(PeerEvent::Resolved(first.clone()));
    assert!(!send_can_stop(
        &seeded.snapshot(),
        Some(&id),
        None,
        LOCAL_HOST
    ));
    first.addresses = vec!["192.168.0.25".parse().unwrap()];
    seeded.apply(PeerEvent::Resolved(first));
    assert!(send_can_stop(
        &seeded.snapshot(),
        Some(&id),
        None,
        LOCAL_HOST
    ));

    // Against a real daemon: once the table's record satisfies the predicate
    // it holds a candidate to try.
    let registrar = DiscoveryService::new().expect("mDNS daemon");
    let instance = registrar
        .register_terminal(&tag, &id, "worker", PEER_HOST, None, 40060)
        .expect("register");
    let browser = DiscoveryService::new().expect("mDNS daemon");
    let table = PeerTable::new();
    let mut browse = browser
        .browse_peers_continuous(&tag, table.clone())
        .expect("browse");
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let seen = table.generation();
        let peers = table.snapshot();
        if send_can_stop(&peers, Some(&id), None, LOCAL_HOST) {
            let targets = select_targets(peers, Some(&id), None, false);
            assert_eq!(targets.len(), 1, "the peer is found");
            assert!(
                !candidate_addrs(&targets[0], LOCAL_HOST).is_empty(),
                "deliverable, advertised {:?}",
                targets[0].addresses
            );
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "no deliverable record: {peers:?}");
        table.wait_past(seen, remaining);
    }
    browse.stop();
    registrar.unregister(&instance).expect("unregister");
}
