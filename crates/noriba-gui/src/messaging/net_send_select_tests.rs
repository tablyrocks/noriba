//! Tests of the destinations of a send: how rows of the directory become destinations, and the wait for them
//! (spec 5.4 "一覧と宛先").

use std::net::SocketAddrV4;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;

use super::{
    Destination, Selection, SelectionKind, Sender, TriedKey, plan_payloads, select,
    select_destinations,
};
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
    let d = select_destinations(&rows(), &[], Some(&uuid(0x21)), None, false);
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
        terminals(&select_destinations(
            &rows(),
            &[],
            Some(&upper),
            None,
            false
        )),
        vec![0x11]
    );
    assert!(select_destinations(&rows(), &[], Some("1111"), None, true).is_empty());
    assert!(select_destinations(&rows(), &[], Some(""), None, true).is_empty());
    // The role given alongside an id never widens the match.
    assert_eq!(
        terminals(&select_destinations(
            &rows(),
            &[],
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
        terminals(&select_destinations(
            &rows(),
            &[],
            Some(prefix),
            None,
            false
        )),
        vec![0x11]
    );
    assert!(select_destinations(&rows(), &[], Some(&uuid(0x11)[..7]), None, false).is_empty());
    // Two rows share the prefix: an ambiguous prefix selects nobody without --all.
    let twin = vec![
        row(1, true, 4001, &[(0x11, "dev")]),
        row(2, true, 4002, &[(0x11, "dev")]),
    ];
    assert!(select_destinations(&twin, &[], Some(prefix), None, false).is_empty());
}

#[test]
fn a_role_keeps_every_terminal_with_that_role_live_rows_first() {
    let r = vec![
        row(2, false, 4002, &[(0x21, "dev")]),
        row(1, true, 4001, &[(0x11, "dev"), (0x12, "ops")]),
    ];
    assert_eq!(
        terminals(&select_destinations(&r, &[], None, Some("DEV"), false)),
        vec![0x11, 0x21],
        "case-insensitive, the live terminal before the stale one"
    );
    assert!(select_destinations(&r, &[], None, Some("nobody"), false).is_empty());
}

#[test]
fn all_alone_is_every_terminal_and_all_with_a_filter_keeps_the_filter() {
    assert_eq!(
        terminals(&select_destinations(&rows(), &[], None, None, true)),
        vec![0x11, 0x12, 0x21]
    );
    assert_eq!(
        terminals(&select_destinations(&rows(), &[], None, Some("dev"), true)),
        vec![0x11, 0x21]
    );
    assert!(select_destinations(&rows(), &[], None, None, false).is_empty());
}

#[test]
fn the_payload_is_addressed_to_the_exact_uuid_and_names_the_requested_role() {
    let dests = select_destinations(&rows(), &[], None, Some("dev"), false);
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
        select_destinations(&rows(), &[], Some(&uuid(0x12)), None, false),
        None,
        sender,
        "hi",
        false,
    );
    assert_eq!(by_id[0].1.target_role, None, "an id send names no role");
    let unjoined = plan_payloads(
        select_destinations(&rows(), &[], Some(&uuid(0x12)), None, false),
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
        guard: guard.clone(),
        net: Arc::new(super::fake::LoopbackNet),
        named: crate::messaging::named::NamedHub::disabled(),
        connector: None,
        directory,
        registry: Arc::new(Registry::new()),
        wake: Arc::new(|| {}),
        incoming: Arc::new(crate::messaging::IncomingQueue::new(
            Arc::new(|| {}),
            guard.clone(),
        )),
        candidates: Arc::new(Mutex::new(WatchTargets::new())),
        list_wait_ms: Arc::new(AtomicU64::new(0)),
        send_hook: Default::default(),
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
    let all = c.wait_for_destinations(None, Some("dev"), false, soon, &[], &[]);
    assert_eq!(terminals(&all), vec![0x11, 0x12]);
    let tried: Vec<TriedKey> = vec![all[0].tried_key()];
    let rest = c.wait_for_destinations(None, Some("dev"), false, soon, &tried, &[]);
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
    let first = c.wait_for_destinations(None, Some("dev"), false, soon, &[], &[]);
    let tried = vec![first[0].tried_key()];
    // The same instance and terminal now at another address (it moved): not the same destination.
    let session = dir.claim([1; 16], "127.0.0.1:4999".parse().unwrap(), "h");
    assert!(session.is_err(), "a live entry holds the instance");
    dir.end([1; 16], 1);
    let session = dir
        .claim([1; 16], "127.0.0.1:4999".parse().unwrap(), "h")
        .unwrap();
    assert!(dir.set_terminals([1; 16], session, vec![([0x11; 16], "dev".into())]));
    let again = c.wait_for_destinations(None, Some("dev"), false, soon, &tried, &[]);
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
    let found = c.wait_for_destinations(
        None,
        None,
        true,
        begun + Duration::from_millis(600),
        &[],
        &[],
    );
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
        &[],
    );
    assert!(found.is_empty());
    assert!(begun.elapsed() < Duration::from_millis(500));
}

// ---- the ambiguity rules of spec 5.4 (Task 23c) ----

fn pick(rows: &[DirectoryRow], same: &[u8], id: &str) -> Selection {
    let same: Vec<_> = same.iter().map(|n| ([*n; 16], "dev".to_string())).collect();
    select(rows, &same, Some(id), None, false, &[])
}

fn live_and_stale_copy() -> Vec<DirectoryRow> {
    // 0x31 is held by a live row (the restarted peer) and by the stale one it replaced.
    vec![
        row(3, true, 4003, &[(0x31, "dev")]),
        row(4, false, 4004, &[(0x31, "dev")]),
    ]
}

#[test]
fn a_live_entry_wins_over_the_stale_copy_of_the_same_uuid() {
    let sel = pick(&live_and_stale_copy(), &[], &uuid(0x31));
    assert_eq!(sel.kind, SelectionKind::Remote);
    assert_eq!(sel.dests.len(), 1);
    assert_eq!(sel.dests[0].instance, [3; 16], "the live one");
    // The same for a prefix.
    let by_prefix = pick(&live_and_stale_copy(), &[], &uuid(0x31)[..12]);
    assert_eq!(by_prefix.dests.len(), 1);
    assert!(by_prefix.dests[0].live);
}

#[test]
fn two_live_entries_with_one_uuid_are_ambiguous() {
    let rows = vec![
        row(3, true, 4003, &[(0x31, "dev")]),
        row(5, true, 4005, &[(0x31, "dev")]),
        row(4, false, 4004, &[(0x31, "dev")]),
    ];
    let sel = pick(&rows, &[], &uuid(0x31));
    assert_eq!(sel.kind, SelectionKind::Ambiguous);
    assert!(sel.dests.is_empty());
}

#[test]
fn two_stale_only_entries_are_ambiguous_and_one_is_not() {
    let two = vec![
        row(4, false, 4004, &[(0x31, "dev")]),
        row(5, false, 4005, &[(0x31, "dev")]),
    ];
    assert_eq!(pick(&two, &[], &uuid(0x31)).kind, SelectionKind::Ambiguous);
    let one = pick(&two[..1], &[], &uuid(0x31));
    assert_eq!(one.kind, SelectionKind::Remote);
    assert_eq!(one.dests.len(), 1);
    assert!(!one.dests[0].live, "a stale entry is still tried (#40)");
}

#[test]
fn a_full_uuid_of_a_same_noriba_terminal_goes_there_even_if_a_live_entry_has_it() {
    let rows = vec![row(3, true, 4003, &[(0x31, "dev")])];
    let sel = pick(&rows, &[0x31], &uuid(0x31));
    assert_eq!(sel.kind, SelectionKind::SameNoriba, "not ambiguous");
    assert!(sel.dests.is_empty(), "no remote copy is chosen");
}

#[test]
fn a_prefix_on_a_same_noriba_terminal_and_a_live_entry_is_ambiguous() {
    // 0x31 is on this noriba, 0x32 on a live remote row: both start with the same 8 characters.
    let a = uuid::Uuid::from_bytes([0x31; 16]).to_string();
    let b = {
        let mut bytes = [0x31; 16];
        bytes[15] = 0x32;
        bytes
    };
    let rows = vec![DirectoryRow {
        terminals: vec![(b, "dev".into())],
        ..row(3, true, 4003, &[])
    }];
    let sel = pick(&rows, &[0x31], &a[..8]);
    assert_eq!(sel.kind, SelectionKind::Ambiguous);
    // A prefix on the same-noriba terminal alone (no live entry) is that terminal's, not ambiguous.
    let alone = pick(&[], &[0x31], &a[..8]);
    assert_eq!(alone.kind, SelectionKind::SameNoriba);
    // ...and a stale remote copy does not make it ambiguous.
    let stale = vec![row(4, false, 4004, &[(0x31, "dev")])];
    assert_eq!(
        pick(&stale, &[0x31], &a[..8]).kind,
        SelectionKind::SameNoriba
    );
}

#[test]
fn a_role_never_selects_a_stale_copy_of_a_uuid_a_live_entry_holds() {
    let mut rows = live_and_stale_copy();
    rows.push(row(6, false, 4006, &[(0x41, "dev")]));
    let dests = select(&rows, &[], None, Some("dev"), false, &[]).dests;
    let picked: Vec<_> = dests.iter().map(|d| (d.terminal[0], d.live)).collect();
    assert_eq!(
        picked,
        vec![(0x31, true), (0x41, false)],
        "the live 0x31, then the stale-only 0x41 (a stale entry nobody holds is still tried)"
    );
    // The same under --all with a role.
    let all = select(&rows, &[], None, Some("dev"), true, &[]).dests;
    assert_eq!(all.iter().filter(|d| d.terminal[0] == 0x31).count(), 1);
}

// ---- live over stale in every selection (Task 23c round 1) ----

#[test]
fn all_drops_the_stale_copy_of_a_uuid_a_live_entry_holds_with_or_without_an_id() {
    let rows = live_and_stale_copy();
    let everyone = select(&rows, &[], None, None, true, &[]).dests;
    assert_eq!(everyone.len(), 1, "{everyone:?}");
    assert!(everyone[0].live);
    let by_id = select(&rows, &[], Some(&uuid(0x31)), None, true, &[]).dests;
    assert_eq!(by_id.len(), 1);
    assert!(by_id[0].live);
}

#[test]
fn a_terminal_already_tried_does_not_bring_back_its_stale_copy() {
    // The #40 retry: the live copy of 0x31 was tried and ended NotSent, so it is out of the candidates, and its
    // stale copy (another instance) must not take its place.
    let rows = live_and_stale_copy();
    let tried = vec![([3; 16], [0x31; 16], "127.0.0.3:4003".parse().unwrap())];
    assert!(
        select(&rows, &[], None, Some("dev"), false, &tried)
            .dests
            .is_empty()
    );
}

#[test]
fn a_prefix_that_fits_two_same_noriba_terminals_is_ambiguous() {
    let a = uuid::Uuid::from_bytes([0x31; 16]).to_string();
    let mut other = [0x31; 16];
    other[15] = 0x32;
    let same = vec![([0x31; 16], "dev".to_string()), (other, "dev".to_string())];
    let sel = select(&[], &same, Some(&a[..8]), None, false, &[]);
    assert_eq!(sel.kind, SelectionKind::Ambiguous);
    assert!(sel.dests.is_empty());
}

// ---- the same-noriba terminals in a selection (Task 24) ----

fn same_table() -> Vec<([u8; 16], String)> {
    vec![
        ([0x22; 16], "Dev".to_string()),
        ([0x21; 16], "dev".to_string()),
        ([0x23; 16], String::new()),
        ([0x24; 16], "ops".to_string()),
    ]
}

#[test]
fn a_role_keeps_the_same_noriba_terminals_of_that_role_in_a_fixed_order() {
    let sel = select(&[], &same_table(), None, Some("DEV"), false, &[]);
    assert_eq!(sel.local, vec![[0x21; 16], [0x22; 16]]);
    assert!(sel.dests.is_empty());
    // A terminal with no role never matches an empty role either.
    let none = select(&[], &same_table(), None, Some(""), false, &[]);
    assert!(none.local.is_empty());
}

#[test]
fn all_alone_keeps_every_same_noriba_terminal_and_all_with_an_id_only_the_fits() {
    let every = select(&[], &same_table(), None, None, true, &[]);
    assert_eq!(
        every.local,
        vec![[0x21; 16], [0x22; 16], [0x23; 16], [0x24; 16]]
    );
    let by_id = select(&[], &same_table(), Some(&uuid(0x24)), None, true, &[]);
    assert_eq!(by_id.local, vec![[0x24; 16]]);
    // Neither an id, a role nor `all`: nobody.
    let nobody = select(&[], &same_table(), None, None, false, &[]);
    assert!(nobody.local.is_empty() && nobody.dests.is_empty());
}

#[test]
fn an_id_selects_its_one_same_noriba_terminal_and_no_remote_one() {
    let rows = vec![row(3, true, 4003, &[(0x21, "dev")])];
    let exact = select(&rows, &same_table(), Some(&uuid(0x21)), None, false, &[]);
    assert_eq!(exact.kind, SelectionKind::SameNoriba);
    assert_eq!(exact.local, vec![[0x21; 16]]);
    assert!(
        exact.dests.is_empty(),
        "the same-noriba terminal wins over the row"
    );
    let lone = select(&[], &same_table(), Some(&uuid(0x24)[..8]), None, false, &[]);
    assert_eq!(lone.kind, SelectionKind::SameNoriba);
    assert_eq!(lone.local, vec![[0x24; 16]]);
}
