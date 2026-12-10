//! `msg list` answers from the same-noriba table and the authenticated directory only (spec 5.3 / 5.4, Task 23a).
//! Hosts here use a disabled discovery service and loopback only; an "mDNS record" is a record applied to the
//! host's peer table by hand, which is all a forger on the LAN could do.

use std::net::{SocketAddrV4, TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::messaging::{LIST_DISCOVERY_WAIT, MessagingHost, NetJob};
use noriba_gui::viewer::ipc::REPLY_TIMEOUT;
use noriba_messaging::discovery::{DiscoveredPeer, DiscoveryService};
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Stage};
use noriba_messaging::peers::PeerEvent;
use noriba_viewer::protocol::IpcResponse;

const PROJECT: &str = "list-test";
const PASSCODE: &str = "correct horse battery staple";

/// A host that stays off the LAN (no mDNS daemon) and wakes nobody.
fn host() -> (MessagingHost, ()) {
    let wake: noriba_pty::WakeFn = std::sync::Arc::new(|| {});
    let host = MessagingHost::new_for_test(PROJECT, PASSCODE, wake, DiscoveryService::disabled())
        .expect("messaging host");
    (host, ())
}

fn uuid_str(n: u8) -> String {
    uuid::Uuid::from_bytes([n; 16]).to_string()
}

fn list(host: &MessagingHost, local: Vec<([u8; 16], String)>, role: Option<&str>) -> IpcResponse {
    let (tx, rx) = mpsc::channel();
    host.submit(
        NetJob::List {
            role_filter: role.map(str::to_string),
            same_noriba: local,
        },
        Box::new(move |resp| {
            let _ = tx.send(resp);
        }),
    );
    rx.recv_timeout(REPLY_TIMEOUT).expect("the list answers")
}

fn table(host: &MessagingHost, local: Vec<([u8; 16], String)>) -> String {
    let resp = list(host, local, None);
    assert!(resp.ok, "{:?}", resp.error);
    resp.data.expect("table")
}

/// The data rows of a table: the lines after the header and the rule, up to the first blank line.
fn data_rows(text: &str) -> Vec<&str> {
    text.lines().skip(2).take_while(|l| !l.is_empty()).collect()
}

fn footers(text: &str) -> Vec<&str> {
    text.lines()
        .skip(2)
        .skip_while(|l| !l.is_empty())
        .filter(|l| !l.is_empty())
        .collect()
}

fn usable(host: &MessagingHost, n: u8, name: &str, port: u16, terminals: &[(u8, &str)]) -> u64 {
    let dir = host.directory();
    let addr: SocketAddrV4 = format!("192.168.1.{n}:{port}").parse().unwrap();
    let session = dir.claim([n; 16], addr, name).unwrap();
    let list = terminals
        .iter()
        .map(|(t, role)| ([*t; 16], role.to_string()))
        .collect();
    assert!(dir.set_terminals([n; 16], session, list));
    session
}

fn forged(id: &str, role: &str, host: &str, ip: &str, port: u16) -> DiscoveredPeer {
    DiscoveredPeer {
        instance_name: format!("{id}_{port}._noriba._tcp.local."),
        project_tag: noriba_messaging::crypto::project_tag(PROJECT),
        terminal_id: id.into(),
        role: role.into(),
        host: host.into(),
        desc: None,
        port,
        addresses: vec![ip.parse().unwrap()],
    }
}

/// A listener that accepts and never answers: a dial to it stays "connecting" until its own timeout.
struct Silent {
    port: u16,
    _held: std::sync::Arc<std::sync::Mutex<Vec<TcpStream>>>,
}

fn silent_listener() -> Silent {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let held = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let h = held.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            h.lock().unwrap().push(s);
        }
    });
    Silent { port, _held: held }
}

/// Applies a forged record that points at `silent` and waits until the watcher has a dial in flight to it
/// (the footer says so). Returns when `connecting 1` shows.
fn until_connecting(host: &MessagingHost, silent: &Silent) {
    host.peers().apply(PeerEvent::Resolved(forged(
        &uuid_str(0xEE),
        "ghost",
        "GHOST",
        "127.0.0.1",
        silent.port,
    )));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if table(host, Vec::new()).contains("connecting 1") {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "no dial in flight to the silent listener"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_rows_are_the_same_noriba_table_and_the_usable_and_stale_directory_entries() {
    let (host, _) = host();
    usable(&host, 2, "LIVE", 4002, &[(0x21, "worker")]);
    let old = usable(&host, 3, "OLD", 4003, &[(0x31, "manager")]);
    assert!(old > 0);
    host.directory().end([3; 16], old);
    // A Connecting claim without a list is not a row.
    host.directory()
        .claim([4; 16], "192.168.1.4:4004".parse().unwrap(), "CONN")
        .unwrap();

    let text = table(&host, vec![([0x11; 16], "dev".into())]);
    let rows = data_rows(&text);
    assert_eq!(rows.len(), 3, "{text}");
    let here = gethostname();
    assert!(
        rows[0].starts_with(&uuid_str(0x11)) && rows[0].contains("dev") && rows[0].contains(&here),
        "the local row first, host = this PC: {text}"
    );
    assert!(
        rows[0]
            .trim_end()
            .ends_with(&host.listener_port().to_string()),
        "{text}"
    );
    assert!(
        rows[1].contains("LIVE") && rows[1].trim_end().ends_with("4002"),
        "{text}"
    );
    assert!(
        rows[2].contains("OLD") && rows[2].trim_end().ends_with("4003"),
        "{text}"
    );
    assert!(
        !text.contains("CONN"),
        "a connecting claim is no row: {text}"
    );
}

fn gethostname() -> String {
    noriba_gui::messaging::gethostname()
}

#[test]
fn a_forged_mdns_row_never_appears_and_does_not_remove_the_real_one() {
    let (host, _) = host();
    usable(&host, 2, "REAL", 4002, &[(0x21, "worker")]);
    let id = uuid_str(0x21);
    // Same UUID, another host, a better-looking role: the table must still show the directory's row only.
    let fake = forged(&id, "boss", "EVIL", "192.168.1.66", 4066);
    host.peers().apply(PeerEvent::Resolved(fake.clone()));
    let text = table(&host, Vec::new());
    assert!(!text.contains("EVIL") && !text.contains("boss"), "{text}");
    assert_eq!(data_rows(&text).len(), 1, "{text}");
    assert!(text.contains("REAL") && text.contains("worker"), "{text}");

    host.peers().apply(PeerEvent::Removed {
        fullname: fake.instance_name,
    });
    let text = table(&host, Vec::new());
    assert!(
        text.contains("REAL") && text.contains(&id),
        "the real row stays: {text}"
    );
}

#[test]
fn another_projects_terminals_are_not_in_the_list_of_this_host() {
    // The UI thread copies only the sender's own project host's table; this host is given none of Y's, so a
    // list shows exactly what it was given (the app-level copy is tested in `app::tests::messaging_list`).
    let (host, _) = host();
    let text = table(&host, vec![([0x11; 16], "dev".into())]);
    assert_eq!(data_rows(&text).len(), 1, "{text}");
    assert!(!text.contains(&uuid_str(0x99)));
}

#[test]
fn a_remote_row_sharing_a_local_uuid_is_starred_with_one_footer_line() {
    let (host, _) = host();
    usable(&host, 2, "LIVE", 4002, &[(0x11, "worker"), (0x21, "other")]);
    let text = table(&host, vec![([0x11; 16], "dev".into())]);
    let rows = data_rows(&text);
    assert_eq!(rows.len(), 3, "both rows of the shared UUID show: {text}");
    assert_eq!(
        rows.iter().filter(|r| r.contains("*LIVE")).count(),
        1,
        "{text}"
    );
    assert!(
        rows[0].contains(&gethostname()) && !rows[0].contains('*'),
        "{text}"
    );
    assert_eq!(
        footers(&text),
        vec![
            "* the terminal shares an ID with a terminal of this noriba; it cannot be addressed by ID, send by role"
        ],
        "{text}"
    );
}

#[test]
fn unauthenticated_candidates_get_a_footer_with_the_breakdown() {
    let (host, _) = host();
    let silent = silent_listener();
    // A candidate whose address has an attempt stop: never dialled, counted as stopped.
    let stopped: SocketAddrV4 = "127.0.0.9:5999".parse().unwrap();
    host.peers().apply(PeerEvent::Resolved(forged(
        &uuid_str(0xDD),
        "stopped",
        "STOP",
        "127.0.0.9",
        5999,
    )));
    host.guard().on_initiator_end(
        host.guard().epoch(),
        stopped,
        Err(HandshakeFailure {
            error: HandshakeError::BadTag,
            ticketed: false,
            stage: Stage::AfterMsg1,
            tags_verified: false,
        }),
        false,
    );
    until_connecting(&host, &silent);

    let text = table(&host, Vec::new());
    assert_eq!(
        data_rows(&text).len(),
        0,
        "candidates are never rows: {text}"
    );
    assert_eq!(
        footers(&text),
        vec!["2 unauthenticated candidate(s) (attempt stop 1, budget wait 0, connecting 1)"],
        "{text}"
    );
    assert!(
        !text.contains("GHOST") && !text.contains("ghost"),
        "no TXT content: {text}"
    );
    assert!(
        !text.contains("STOP") && !text.contains("stopped"),
        "{text}"
    );
}

#[test]
fn the_discovery_wait_applies_with_a_connecting_candidate_and_no_other_pc() {
    let (host, _) = host();
    let silent = silent_listener();
    until_connecting(&host, &silent);
    let started = Instant::now();
    let _ = table(&host, Vec::new());
    let took = started.elapsed();
    assert!(
        took >= LIST_DISCOVERY_WAIT - Duration::from_millis(100)
            && took < Duration::from_millis(1500),
        "waited the discovery wait once, took {took:?}"
    );
}

#[test]
fn no_discovery_wait_when_the_directory_already_has_another_pc() {
    let (host, _) = host();
    let silent = silent_listener();
    until_connecting(&host, &silent);
    host.set_list_wait(LONG_WAIT);
    usable(&host, 2, "LIVE", 4002, &[(0x21, "worker")]);
    let started = Instant::now();
    let text = table(&host, Vec::new());
    assert!(
        started.elapsed() < LONG_WAIT - Duration::from_secs(1),
        "another PC is known, nothing to wait for, took {:?}",
        started.elapsed()
    );
    assert!(text.contains("LIVE"), "{text}");
}

/// The list wait the timing tests run with, so "answered at the row" (<= 0.5 s) and "answered at the wait's end"
/// are more than a second apart. One test keeps the production `LIST_DISCOVERY_WAIT`.
const LONG_WAIT: Duration = Duration::from_secs(3);

/// Runs `steps` (millisecond offset, action) on a thread while the list is asked once; returns the answer
/// and how long it took.
fn list_while(
    host: &MessagingHost,
    steps: Vec<(u64, Box<dyn FnOnce() + Send>)>,
) -> (String, Duration) {
    let filler = std::thread::spawn(move || {
        let t0 = Instant::now();
        for (at, step) in steps {
            std::thread::sleep(Duration::from_millis(at).saturating_sub(t0.elapsed()));
            step();
        }
    });
    let started = Instant::now();
    let text = table(host, Vec::new());
    let took = started.elapsed();
    filler.join().unwrap();
    (text, took)
}

#[test]
fn a_row_that_arrives_after_the_claim_is_in_the_answer_and_ends_the_wait() {
    let (host, _) = host();
    let silent = silent_listener();
    until_connecting(&host, &silent);
    host.set_list_wait(LONG_WAIT);
    let (d1, d2) = (host.directory().clone(), host.directory().clone());
    let (text, took) = list_while(
        &host,
        vec![
            (
                100,
                Box::new(move || {
                    d1.claim([2; 16], "192.168.1.2:4002".parse().unwrap(), "LATE")
                        .unwrap();
                }),
            ),
            (
                500,
                Box::new(move || {
                    assert!(d2.set_terminals([2; 16], 1, vec![([0x21; 16], "worker".into())]));
                }),
            ),
        ],
    );
    assert!(
        text.contains("LATE"),
        "the first list's row is in the answer: {text}"
    );
    assert!(
        took >= Duration::from_millis(400) && took < LONG_WAIT - Duration::from_secs(1),
        "the claim did not end the wait, the row did: {took:?}"
    );
}

#[test]
fn a_claim_that_ends_without_a_list_gives_no_row_within_the_wait() {
    let (host, _) = host();
    let silent = silent_listener();
    until_connecting(&host, &silent);
    host.set_list_wait(LONG_WAIT);
    let (d1, d2) = (host.directory().clone(), host.directory().clone());
    let (text, took) = list_while(
        &host,
        vec![
            (
                100,
                Box::new(move || {
                    d1.claim([2; 16], "192.168.1.2:4002".parse().unwrap(), "GONE")
                        .unwrap();
                }),
            ),
            (300, Box::new(move || d2.end([2; 16], 1))),
        ],
    );
    assert!(!text.contains("GONE"), "{text}");
    assert!(
        took >= LONG_WAIT - Duration::from_millis(200)
            && took < LONG_WAIT + Duration::from_millis(1500),
        "the pending dial keeps the wait going to its end and no longer: {took:?}"
    );
}

#[test]
fn a_connecting_directory_entry_without_data_holds_the_list_for_its_first_list() {
    // No dial at all: the claim alone ("connecting", spec 5.4) is what the list waits for.
    let (host, _) = host();
    host.set_list_wait(LONG_WAIT);
    let (d1, d2) = (host.directory().clone(), host.directory().clone());
    let session = d1
        .claim([2; 16], "192.168.1.2:4002".parse().unwrap(), "LATE")
        .unwrap();
    let (text, took) = list_while(
        &host,
        vec![(
            500,
            Box::new(move || {
                assert!(d2.set_terminals([2; 16], session, vec![([0x21; 16], "worker".into())]));
            }),
        )],
    );
    assert!(text.contains("LATE"), "{text}");
    assert!(
        took >= Duration::from_millis(400) && took < LONG_WAIT - Duration::from_secs(1),
        "{took:?}"
    );
}

#[test]
fn a_data_less_claim_that_never_lists_does_not_outlast_the_wait() {
    let (host, _) = host();
    host.set_list_wait(LONG_WAIT);
    host.directory()
        .claim([2; 16], "192.168.1.2:4002".parse().unwrap(), "STUCK")
        .unwrap();
    let started = Instant::now();
    let text = table(&host, Vec::new());
    let took = started.elapsed();
    assert!(!text.contains("STUCK"), "{text}");
    assert!(
        took >= LONG_WAIT - Duration::from_millis(200)
            && took < LONG_WAIT + Duration::from_millis(1500),
        "{took:?}"
    );
}

#[test]
fn an_empty_stored_role_prints_a_question_mark_and_never_matches_a_role_filter() {
    let (host, _) = host();
    usable(&host, 2, "LIVE", 4002, &[(0x21, "")]);
    let text = table(&host, Vec::new());
    let cells: Vec<&str> = data_rows(&text)[0].split_whitespace().collect();
    assert_eq!(cells[1], "?", "{text}");
    assert_eq!(cells.len(), 4, "four columns for readers: {text}");
    let resp = list(&host, Vec::new(), Some("?"));
    assert_eq!(data_rows(resp.data.as_deref().unwrap()).len(), 0);
}
