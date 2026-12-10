//! Tests of the destinations of a send: how rows of the directory become destinations, and the wait for them
//! (spec 5.4 "一覧と宛先").

use std::net::SocketAddrV4;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;

use super::{Destination, Sender, TriedKey, plan_payloads, select_destinations};
use crate::messaging::directory::{Directory, DirectoryRow};
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::host::net_jobs::NetContext;
use crate::messaging::registry::Registry;
use crate::messaging::watch_targets::WatchTargets;

fn uuid(n: u8) -> String {
    uuid::Uuid::from_bytes([n; 16]).to_string()
}

fn row(instance: u8, live: bool, port: u16, terminals: &[(u8, &str)]) -> DirectoryRow {
    DirectoryRow {
        instance: [instance; 16],
        session: 1,
        live,
        host: format!("host{instance}"),
        addr: SocketAddrV4::new([127, 0, 0, instance].into(), port),
        terminals: terminals
            .iter()
            .map(|(t, role)| ([*t; 16], (*role).to_string()))
            .collect(),
    }
}

fn terminals(dests: &[Destination]) -> Vec<u8> {
    dests.iter().map(|d| d.terminal[0]).collect()
}

fn rows() -> Vec<DirectoryRow> {
    vec![
        row(1, true, 4001, &[(0x11, "dev"), (0x12, "ops")]),
        row(2, false, 4002, &[(0x21, "dev")]),
    ]
}

#[test]
fn a_destination_carries_the_rows_instance_address_and_liveness() {
    let d = select_destinations(&rows(), Some(&uuid(0x21)), None, false);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].instance, [2; 16]);
    assert_eq!(d[0].addr, "127.0.0.2:4002".parse::<SocketAddrV4>().unwrap());
    assert!(!d[0].live, "a stale row's destination is not live");
    assert_eq!(d[0].role, "dev");
    assert_eq!(d[0].host, "host2");
    assert_eq!(
        d[0].tried_key(),
        ([2; 16], [0x21; 16], "127.0.0.2:4002".parse().unwrap())
    );
}

#[test]
fn an_id_matches_exactly_case_insensitively_and_never_as_a_substring() {
    let upper = uuid(0x11).to_ascii_uppercase();
    assert_eq!(
        terminals(&select_destinations(&rows(), Some(&upper), None, false)),
        vec![0x11]
    );
    assert!(select_destinations(&rows(), Some("1111"), None, true).is_empty());
    assert!(select_destinations(&rows(), Some(""), None, true).is_empty());
    // The role given alongside an id never widens the match.
    assert_eq!(
        terminals(&select_destinations(
            &rows(),
            Some(&uuid(0x11)),
            Some("ops"),
            false
        )),
        vec![0x11]
    );
}

#[test]
fn an_id_prefix_needs_eight_characters_and_one_match() {
    let prefix = &uuid(0x11)[..8];
    assert_eq!(
        terminals(&select_destinations(&rows(), Some(prefix), None, false)),
        vec![0x11]
    );
    assert!(select_destinations(&rows(), Some(&uuid(0x11)[..7]), None, false).is_empty());
    // Two rows share the prefix: an ambiguous prefix selects nobody without --all.
    let twin = vec![
        row(1, true, 4001, &[(0x11, "dev")]),
        row(2, true, 4002, &[(0x11, "dev")]),
    ];
    assert!(select_destinations(&twin, Some(prefix), None, false).is_empty());
}

#[test]
fn a_role_keeps_every_terminal_with_that_role_live_rows_first() {
    let r = vec![
        row(2, false, 4002, &[(0x21, "dev")]),
        row(1, true, 4001, &[(0x11, "dev"), (0x12, "ops")]),
    ];
    assert_eq!(
        terminals(&select_destinations(&r, None, Some("DEV"), false)),
        vec![0x11, 0x21],
        "case-insensitive, the live terminal before the stale one"
    );
    assert!(select_destinations(&r, None, Some("nobody"), false).is_empty());
}

#[test]
fn all_alone_is_every_terminal_and_all_with_a_filter_keeps_the_filter() {
    assert_eq!(
        terminals(&select_destinations(&rows(), None, None, true)),
        vec![0x11, 0x12, 0x21]
    );
    assert_eq!(
        terminals(&select_destinations(&rows(), None, Some("dev"), true)),
        vec![0x11, 0x21]
    );
    assert!(select_destinations(&rows(), None, None, false).is_empty());
}

#[test]
fn the_payload_is_addressed_to_the_exact_uuid_and_names_the_requested_role() {
    let dests = select_destinations(&rows(), None, Some("dev"), false);
    let sender = Sender {
        host: "ME",
        term: Some("t1"),
        role: Some("boss"),
    };
    let plan = plan_payloads(dests, Some("dev"), sender, "hi", true);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0].1.target_id.as_deref(), Some(uuid(0x11).as_str()));
    assert_eq!(plan[0].1.target_role.as_deref(), Some("dev"));
    assert_eq!(plan[0].1.sender_role.as_deref(), Some("boss"));
    assert!(plan[0].1.no_enter);
    assert_eq!(plan[0].1.sender_host, "ME");
    let by_id = plan_payloads(
        select_destinations(&rows(), Some(&uuid(0x12)), None, false),
        None,
        sender,
        "hi",
        false,
    );
    assert_eq!(by_id[0].1.target_role, None, "an id send names no role");
    let unjoined = plan_payloads(
        select_destinations(&rows(), Some(&uuid(0x12)), None, false),
        None,
        Sender {
            host: "ME",
            term: None,
            role: None,
        },
        "hi",
        false,
    );
    assert_eq!(
        unjoined[0].1.sender_role, None,
        "an unjoined sender names no role"
    );
    assert_eq!(unjoined[0].1.sender_term, None);
}

// ---- the wait ----

fn ctx(directory: Arc<Directory>) -> NetContext {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    NetContext {
        master_key: MasterKey::derive("p", "c"),
        instance: [0xA0; 16],
        listener_port: 1,
        hostname: "me".into(),
        shutdown: Arc::new(AtomicBool::new(false)),
        guard,
        net: Arc::new(super::fake::LoopbackNet),
        directory,
        registry: Arc::new(Registry::new()),
        wake: Arc::new(|| {}),
        candidates: Arc::new(Mutex::new(WatchTargets::new())),
        list_wait_ms: Arc::new(AtomicU64::new(0)),
    }
}

fn usable(dir: &Directory, instance: u8, port: u16, terminals: &[(u8, &str)]) -> u64 {
    let addr = SocketAddrV4::new([127, 0, 0, instance].into(), port);
    let session = dir.claim([instance; 16], addr, "h").unwrap();
    let list = terminals
        .iter()
        .map(|(t, r)| ([*t; 16], (*r).to_string()))
        .collect();
    assert!(dir.set_terminals([instance; 16], session, list));
    session
}

#[test]
fn the_wait_reads_the_directory_and_leaves_out_what_was_tried() {
    let dir = Arc::new(Directory::new(Arc::new(SystemClock)));
    usable(&dir, 1, 4001, &[(0x11, "dev"), (0x12, "dev")]);
    let c = ctx(dir);
    let soon = Instant::now() + Duration::from_millis(300);
    let all = c.wait_for_destinations(None, Some("dev"), false, soon, &[]);
    assert_eq!(terminals(&all), vec![0x11, 0x12]);
    let tried: Vec<TriedKey> = vec![all[0].tried_key()];
    let rest = c.wait_for_destinations(None, Some("dev"), false, soon, &tried);
    assert_eq!(
        terminals(&rest),
        vec![0x12],
        "only that terminal is skipped"
    );
}

#[test]
fn the_tried_record_is_keyed_by_instance_terminal_and_address() {
    let dir = Arc::new(Directory::new(Arc::new(SystemClock)));
    usable(&dir, 1, 4001, &[(0x11, "dev")]);
    let c = ctx(dir.clone());
    let soon = Instant::now() + Duration::from_millis(200);
    let first = c.wait_for_destinations(None, Some("dev"), false, soon, &[]);
    let tried = vec![first[0].tried_key()];
    // The same instance and terminal now at another address (it moved): not the same destination.
    let session = dir.claim([1; 16], "127.0.0.1:4999".parse().unwrap(), "h");
    assert!(session.is_err(), "a live entry holds the instance");
    dir.end([1; 16], 1);
    let session = dir
        .claim([1; 16], "127.0.0.1:4999".parse().unwrap(), "h")
        .unwrap();
    assert!(dir.set_terminals([1; 16], session, vec![([0x11; 16], "dev".into())]));
    let again = c.wait_for_destinations(None, Some("dev"), false, soon, &tried);
    assert_eq!(
        terminals(&again),
        vec![0x11],
        "the new address is a new destination"
    );
    assert_eq!(again[0].addr.port(), 4999);
}

#[test]
fn a_directory_change_wakes_the_wait() {
    let dir = Arc::new(Directory::new(Arc::new(SystemClock)));
    let c = ctx(dir.clone());
    let adder = {
        let dir = dir.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            usable(&dir, 1, 4001, &[(0x11, "dev")]);
        })
    };
    let begun = Instant::now();
    let found = c.wait_for_destinations(
        None,
        Some("dev"),
        false,
        begun + Duration::from_secs(5),
        &[],
    );
    adder.join().unwrap();
    assert_eq!(terminals(&found), vec![0x11]);
    assert!(
        begun.elapsed() < Duration::from_millis(1500),
        "woken by the change, not by the deadline: {:?}",
        begun.elapsed()
    );
}

#[test]
fn a_send_to_everyone_waits_the_whole_window() {
    let dir = Arc::new(Directory::new(Arc::new(SystemClock)));
    usable(&dir, 1, 4001, &[(0x11, "dev")]);
    let c = ctx(dir);
    let begun = Instant::now();
    let found = c.wait_for_destinations(None, None, true, begun + Duration::from_millis(600), &[]);
    assert_eq!(terminals(&found), vec![0x11]);
    assert!(begun.elapsed() >= Duration::from_millis(550));
}

#[test]
fn a_host_being_dropped_ends_the_wait_at_once() {
    let dir = Arc::new(Directory::new(Arc::new(SystemClock)));
    let c = ctx(dir);
    c.shutdown.store(true, Ordering::Relaxed);
    let begun = Instant::now();
    let found = c.wait_for_destinations(
        None,
        Some("dev"),
        false,
        begun + Duration::from_secs(5),
        &[],
    );
    assert!(found.is_empty());
    assert!(begun.elapsed() < Duration::from_millis(500));
}
