//! The authenticated roster: sessions, stale data, caps, wake-ups (spec 5.4 "書き換えの規則").

use super::*;
use crate::messaging::guard::FakeClock;
use std::net::Ipv4Addr;
use std::thread;

const SEC: Duration = Duration::from_secs(1);
const A: InstanceId = [0xA1; 16];
const B: InstanceId = [0xB2; 16];

fn addr(n: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, n), 4000 + u16::from(n))
}
fn uuid(n: u8) -> TerminalUuid {
    [n; 16]
}
fn term(n: u8, role: &str) -> (TerminalUuid, String) {
    (uuid(n), role.to_string())
}
fn dir() -> (Directory, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (Directory::new(clock.clone()), clock)
}
fn inst(n: u16) -> InstanceId {
    let mut i = [0u8; 16];
    i[..2].copy_from_slice(&n.to_be_bytes());
    i
}
/// Claim and give a first list: a Usable entry.
fn usable(d: &Directory, p: InstanceId, a: u8, list: Vec<(TerminalUuid, String)>) -> u64 {
    let s = d.claim(p, addr(a), "pc").unwrap();
    assert!(d.set_terminals(p, s, list));
    s
}
fn rows(d: &Directory) -> Vec<DirectoryRow> {
    let mut r = d.snapshot();
    r.sort_by_key(|r| r.instance);
    r
}

#[test]
fn claim_gives_increasing_sessions_across_instances() {
    let (d, _) = dir();
    let s1 = d.claim(A, addr(1), "a").unwrap();
    let s2 = d.claim(B, addr(2), "b").unwrap();
    assert!(s2 > s1);
}

#[test]
fn claim_is_refused_over_connecting_and_usable_not_over_nothing() {
    let (d, _) = dir();
    let s = d.claim(A, addr(1), "a").unwrap();
    assert_eq!(d.claim(A, addr(9), "a"), Err(AlreadyConnected));
    let _ = d.set_terminals(A, s, vec![]);
    assert_eq!(d.claim(A, addr(9), "a"), Err(AlreadyConnected));
    assert!(d.claim(B, addr(2), "b").is_ok());
}

#[test]
fn a_connecting_entry_is_never_a_row() {
    let (d, _) = dir();
    d.claim(A, addr(1), "a").unwrap();
    assert!(d.snapshot().is_empty());
    assert!(!d.has_other_pc());
}

#[test]
fn first_list_even_empty_makes_the_entry_usable() {
    let (d, _) = dir();
    let s = d.claim(A, addr(1), "a").unwrap();
    let _ = d.set_terminals(A, s, vec![]);
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert!(r[0].live && r[0].terminals.is_empty());
    assert_eq!(r[0].addr, addr(1));
    assert!(d.has_other_pc());
}

#[test]
fn later_lists_replace_and_gone_removes_one_terminal() {
    let (d, _) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x"), term(2, "y")]);
    let _ = d.set_terminals(A, s, vec![term(2, "y"), term(3, "z")]);
    assert_eq!(rows(&d)[0].terminals, vec![term(2, "y"), term(3, "z")]);
    d.gone(A, s, uuid(2));
    assert_eq!(rows(&d)[0].terminals, vec![term(3, "z")]);
}

#[test]
fn writes_from_an_old_session_change_nothing() {
    let (d, _) = dir();
    let old = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, old);
    let new = d.claim(A, addr(2), "pc").unwrap();
    assert_ne!(old, new);
    // The other entry is outstanding so a stray write would be visible.
    usable(&d, B, 3, vec![term(7, "b")]);
    let _ = d.set_terminals(A, old, vec![term(9, "late")]);
    d.gone(A, old, uuid(1));
    d.end(A, old);
    d.remove_on_wrong_peer(A, old + 1000);
    let r = rows(&d);
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].terminals, vec![term(1, "x")]);
    assert!(!r[0].live, "still the stale row of the old data");
    let _ = d.set_terminals(A, new, vec![term(4, "n")]);
    assert_eq!(rows(&d)[0].terminals, vec![term(4, "n")]);
    // A write from the settled old session cannot touch the new Usable entry.
    let _ = d.set_terminals(A, old, vec![term(9, "late")]);
    d.gone(A, old, uuid(4));
    d.end(A, old);
    d.remove_on_wrong_peer(A, old);
    let r = rows(&d);
    assert!(r[0].live);
    assert_eq!(r[0].terminals, vec![term(4, "n")]);
    assert_eq!(r[1].terminals, vec![term(7, "b")]);
}

#[test]
fn writes_for_an_unknown_instance_do_nothing() {
    let (d, _) = dir();
    let _ = d.set_terminals(A, 1, vec![term(1, "x")]);
    d.gone(A, 1, uuid(1));
    d.end(A, 1);
    d.remove_on_wrong_peer(A, 1);
    assert!(d.snapshot().is_empty());
    assert_eq!(d.generation(), 0);
}

#[test]
fn usable_end_goes_stale_and_is_still_a_row() {
    let (d, _) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert!(!r[0].live);
    assert_eq!(r[0].terminals, vec![term(1, "x")]);
    assert!(d.has_other_pc());
    // A second end of the same session does not restart the clock.
    let (d2, c2) = dir();
    let s2 = usable(&d2, A, 1, vec![]);
    d2.end(A, s2);
    c2.advance(100 * SEC);
    d2.end(A, s2);
    c2.advance(60 * SEC);
    d2.sweep(c2.now());
    assert!(d2.snapshot().is_empty());
}

#[test]
fn stale_entry_expires_after_150_seconds_not_before() {
    let (d, c) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    c.advance(150 * SEC);
    d.sweep(c.now());
    assert_eq!(d.snapshot().len(), 1, "exactly 150 s is kept");
    c.advance(Duration::from_millis(1));
    d.sweep(c.now());
    assert!(d.snapshot().is_empty());
    assert!(!d.has_other_pc());
}

#[test]
fn claim_over_stale_keeps_old_data_as_a_stale_row_until_the_first_list() {
    let (d, _) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    let n = d.claim(A, addr(5), "new").unwrap();
    let e = d.entry(A).unwrap();
    assert_eq!(e.state, EntryState::Connecting);
    assert_eq!(e.addr, addr(1));
    assert!(e.stale_since.is_some() && e.connecting_since.is_some());
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert!(!r[0].live);
    assert_eq!(r[0].addr, addr(1));
    assert_eq!(r[0].terminals, vec![term(1, "x")]);
    let _ = d.set_terminals(A, n, vec![term(2, "y")]);
    let r = rows(&d);
    assert!(r[0].live);
    assert_eq!(r[0].addr, addr(5));
    assert_eq!(r[0].host, "new");
    assert_eq!(r[0].terminals, vec![term(2, "y")]);
    assert!(d.entry(A).unwrap().stale_since.is_none());
}

#[test]
fn a_connecting_end_over_stale_keeps_the_old_clock_without_extending_it() {
    let (d, c) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    let t0 = d.entry(A).unwrap().stale_since;
    c.advance(100 * SEC);
    let n = d.claim(A, addr(5), "new").unwrap();
    c.advance(30 * SEC);
    d.end(A, n);
    let e = d.entry(A).unwrap();
    assert_eq!(e.state, EntryState::Stale);
    assert_eq!(e.stale_since, t0, "the clock is not reset");
    assert_eq!(e.addr, addr(1));
    assert_eq!(e.terminals, Some(vec![term(1, "x")]));
    // 130 s after the stale mark: still there; 151 s: gone (not 100 + 150).
    c.advance(10 * SEC);
    d.sweep(c.now());
    assert_eq!(d.snapshot().len(), 1);
    c.advance(11 * SEC);
    d.sweep(c.now());
    assert!(d.snapshot().is_empty());
}

#[test]
fn a_connecting_end_with_no_older_entry_removes_it_and_frees_the_claim() {
    let (d, _) = dir();
    let s = d.claim(A, addr(1), "a").unwrap();
    d.end(A, s);
    assert!(d.entry(A).is_none());
    assert!(d.claim(A, addr(1), "a").is_ok());
}

#[test]
fn a_stale_entry_whose_clock_runs_out_while_reconnecting_stops_being_a_row() {
    let (d, c) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    d.claim(A, addr(5), "new").unwrap();
    c.advance(151 * SEC);
    d.sweep(c.now());
    assert!(d.snapshot().is_empty());
    assert_eq!(d.entry(A).unwrap().state, EntryState::Connecting);
}

#[test]
fn remove_on_wrong_peer_removes_only_a_matching_stale_entry() {
    let (d, _) = dir();
    let live = usable(&d, A, 1, vec![term(1, "x")]);
    let other = usable(&d, B, 2, vec![term(2, "y")]);
    d.end(B, other);
    d.remove_on_wrong_peer(A, live);
    assert_eq!(d.snapshot().len(), 2, "a live entry is untouched");
    d.remove_on_wrong_peer(B, other + 100);
    assert_eq!(d.snapshot().len(), 2, "a wrong session is ignored");
    d.remove_on_wrong_peer(B, other);
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].instance, A);
}

#[test]
fn a_wrong_peer_with_the_claim_session_leaves_stale_data_under_the_claim() {
    let (d, _) = dir();
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    let n = d.claim(A, addr(5), "new").unwrap();
    d.remove_on_wrong_peer(A, n);
    assert_eq!(d.snapshot().len(), 1);
}

#[test]
fn a_list_keeps_at_most_256_terminals() {
    let (d, _) = dir();
    let list: Vec<_> = (0..300u16)
        .map(|i| {
            let mut u = [0u8; 16];
            u[..2].copy_from_slice(&i.to_be_bytes());
            (u, String::new())
        })
        .collect();
    let s = usable(&d, A, 1, list.clone());
    assert_eq!(rows(&d)[0].terminals, list[..256].to_vec());
    let _ = d.set_terminals(A, s, list);
    assert_eq!(rows(&d)[0].terminals.len(), 256);
}

#[test]
fn host_and_roles_are_cleaned_like_the_remote_view() {
    let (d, _) = dir();
    let long = "h".repeat(300);
    let s = d.claim(A, addr(1), &format!("pc\x1b[31m\n{long}")).unwrap();
    let _ = d.set_terminals(
        A,
        s,
        vec![
            term(1, "work\x1b\u{9b}er"),
            term(2, "has space"),
            term(3, "a@b"),
            term(6, "a[2J"),
            term(4, ""),
            term(5, &"r".repeat(100)),
        ],
    );
    let r = &rows(&d)[0];
    assert!(!r.host.chars().any(char::is_control));
    assert!(r.host.starts_with("pc[31m"));
    assert_eq!(r.host.chars().count(), 64, "capped like clean_host");
    assert_eq!(r.terminals[0].1, "worker");
    // A role that is not a valid token keeps the terminal without a role.
    assert_eq!(r.terminals[1], term(2, ""));
    assert_eq!(r.terminals[2], term(3, ""));
    assert_eq!(r.terminals[3], term(6, ""));
    assert_eq!(r.terminals[4], term(4, ""));
    assert_eq!(r.terminals[5].1.chars().count(), 64);
}

#[test]
fn sweep_caps_connecting_and_stale_at_64_oldest_first_and_spares_usable() {
    let (d, c) = dir();
    // 3 Usable entries first: never dropped by the cap.
    for n in 0..3u16 {
        let s = d.claim(inst(1000 + n), addr(1), "u").unwrap();
        let _ = d.set_terminals(inst(1000 + n), s, vec![]);
    }
    // 40 stale, then 30 connecting: 70 > 64, so the 6 oldest stale go.
    for n in 0..40u16 {
        let s = d.claim(inst(n), addr(2), "s").unwrap();
        let _ = d.set_terminals(inst(n), s, vec![]);
        d.end(inst(n), s);
        c.advance(Duration::from_millis(10));
    }
    for n in 100..130u16 {
        d.claim(inst(n), addr(3), "c").unwrap();
        c.advance(Duration::from_millis(10));
    }
    d.sweep(c.now());
    let live = d.snapshot().iter().filter(|r| r.live).count();
    assert_eq!(live, 3);
    let stale = d.snapshot().iter().filter(|r| !r.live).count();
    assert_eq!(stale, 34, "6 oldest stale dropped: 40 - 6");
    assert!(d.entry(inst(5)).is_none() && d.entry(inst(6)).is_some());
    assert!(d.entry(inst(100)).is_some(), "connecting ones are newer");
    assert!(d.entry(inst(1000)).is_some());
}

#[test]
fn sweep_cap_never_drops_usable_even_when_they_alone_exceed_it() {
    let (d, c) = dir();
    for n in 0..70u16 {
        usable(&d, inst(n), 1, vec![]);
    }
    d.sweep(c.now());
    assert_eq!(d.snapshot().len(), 70);
}

#[test]
fn generation_moves_on_every_row_or_state_change_and_not_on_ignored_writes() {
    let (d, _) = dir();
    let g0 = d.generation();
    let s = d.claim(A, addr(1), "a").unwrap();
    let g1 = d.generation();
    assert!(g1 > g0, "claim");
    let _ = d.set_terminals(A, s, vec![term(1, "x")]);
    let g2 = d.generation();
    assert!(g2 > g1, "first list");
    let _ = d.set_terminals(A, s, vec![term(1, "x"), term(2, "y")]);
    let g3 = d.generation();
    assert!(g3 > g2, "list");
    d.gone(A, s, uuid(2));
    let g4 = d.generation();
    assert!(g4 > g3, "gone");
    d.gone(A, s, uuid(99));
    let _ = d.set_terminals(A, s + 50, vec![]);
    d.end(A, s + 50);
    d.remove_on_wrong_peer(A, s);
    assert_eq!(d.generation(), g4, "ignored writes change nothing");
    d.end(A, s);
    let g5 = d.generation();
    assert!(g5 > g4, "stale");
    let n = d.claim(A, addr(2), "a").unwrap();
    let g6 = d.generation();
    assert!(g6 > g5, "claim over stale");
    d.end(A, n);
    let g7 = d.generation();
    assert!(g7 > g6, "release");
    d.remove_on_wrong_peer(A, s);
    assert!(d.generation() > g7, "removal");
}

#[test]
fn wait_past_times_out_when_nothing_changes() {
    let (d, _) = dir();
    let seen = d.generation();
    assert!(!d.wait_past(seen, Duration::from_millis(50)));
}

#[test]
fn wait_past_returns_at_once_for_a_change_made_after_the_read() {
    let (d, _) = dir();
    let seen = d.generation();
    d.claim(A, addr(1), "a").unwrap();
    let t = Instant::now();
    assert!(d.wait_past(seen, Duration::from_secs(10)));
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn wait_past_wakes_for_a_change_from_another_thread() {
    let (d, _) = dir();
    let d = Arc::new(d);
    let seen = d.generation();
    let d2 = d.clone();
    let h = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        d2.claim(A, addr(1), "a").unwrap();
    });
    let t = Instant::now();
    assert!(d.wait_past(seen, Duration::from_secs(10)));
    assert!(t.elapsed() < Duration::from_secs(5));
    h.join().unwrap();
}

#[test]
fn a_poisoned_lock_does_not_stop_the_directory() {
    let (d, _) = dir();
    let d = Arc::new(d);
    let d2 = d.clone();
    let _ = thread::spawn(move || {
        let _g = d2.state.lock().unwrap();
        panic!("poison");
    })
    .join();
    assert!(d.claim(A, addr(1), "a").is_ok());
}

/// A late `WrongPeer` about the old data must not remove the newer data of the same instance (F1 A).
#[test]
fn a_wrong_peer_about_old_data_does_not_remove_newer_data() {
    let (d, _) = dir();
    let s1 = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s1);
    usable(&d, B, 8, vec![term(8, "b")]);
    let row = rows(&d).remove(0);
    assert_eq!(row.session, s1, "the row carries the session of its data");
    // The claim of S2 arrives, gets its list at Y, and ends: Stale with data Y.
    let s2 = d.claim(A, addr(2), "y").unwrap();
    assert_eq!(
        rows(&d)[0].session,
        s1,
        "still the old data under the claim"
    );
    let _ = d.set_terminals(A, s2, vec![term(2, "y")]);
    d.end(A, s2);
    // The WrongPeer was about X (session s1).
    d.remove_on_wrong_peer(A, row.session);
    let r = rows(&d);
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].addr, addr(2));
    assert_eq!(r[0].session, s2);
}

/// A released claim leaves the old data, and its `WrongPeer` still removes it (F1 B).
#[test]
fn a_wrong_peer_about_old_data_removes_it_after_a_claim_was_released() {
    let (d, _) = dir();
    let s1 = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s1);
    usable(&d, B, 8, vec![term(8, "b")]);
    let row = rows(&d).remove(0);
    let s2 = d.claim(A, addr(2), "y").unwrap();
    d.end(A, s2);
    assert_eq!(
        rows(&d)[0].session,
        s1,
        "a release does not change the data's session"
    );
    d.remove_on_wrong_peer(A, row.session);
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].instance, B);
}

/// During a claim over stale data the stale row is removed, the claim survives (F1 C).
#[test]
fn a_wrong_peer_during_a_claim_drops_only_the_stale_data() {
    let (d, _) = dir();
    let s1 = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s1);
    usable(&d, B, 8, vec![term(8, "b")]);
    let s2 = d.claim(A, addr(2), "y").unwrap();
    let row = rows(&d).into_iter().find(|r| r.instance == A).unwrap();
    d.remove_on_wrong_peer(A, row.session);
    let r = rows(&d);
    assert_eq!(r.len(), 1, "the stale row is gone");
    assert_eq!(r[0].instance, B);
    let e = d.entry(A).unwrap();
    assert_eq!(e.state, EntryState::Connecting);
    assert!(e.terminals.is_none() && e.stale_since.is_none());
    assert_eq!(d.claim(A, addr(3), "z"), Err(AlreadyConnected));
    let _ = d.set_terminals(A, s2, vec![term(2, "y")]);
    let r = rows(&d);
    assert_eq!(r.len(), 2);
    assert!(r[0].live && r[0].addr == addr(2) && r[0].session == s2);
}

/// A Connecting entry dropped by the cap tells its connection it is no longer current (F2).
#[test]
fn a_connecting_entry_dropped_by_the_cap_reports_not_current_and_is_not_recreated() {
    let (d, c) = dir();
    let first = d.claim(inst(1), addr(1), "first").unwrap();
    assert!(d.is_current(inst(1), first));
    let mut second = 0;
    for n in 2..=65u16 {
        c.advance(Duration::from_millis(10));
        let s = d.claim(inst(n), addr(2), "c").unwrap();
        if n == 2 {
            second = s;
        }
    }
    d.sweep(c.now());
    assert!(
        d.entry(inst(1)).is_none(),
        "the oldest Connecting entry went"
    );
    assert!(!d.is_current(inst(1), first));
    assert!(!d.set_terminals(inst(1), first, vec![term(1, "x")]));
    assert!(d.entry(inst(1)).is_none(), "not recreated");
    assert!(d.snapshot().is_empty());
    assert!(
        d.is_current(inst(2), second),
        "a kept entry is still current"
    );
}

#[test]
fn set_terminals_reports_current_for_live_sessions_only() {
    let (d, _) = dir();
    let s = d.claim(A, addr(1), "a").unwrap();
    assert!(d.set_terminals(A, s, vec![]), "first list");
    assert!(d.set_terminals(A, s, vec![term(1, "x")]), "later list");
    assert!(!d.set_terminals(A, s + 1, vec![]), "another session");
    d.end(A, s);
    assert!(
        !d.is_current(A, s),
        "a Stale entry's session is not current"
    );
    assert!(!d.set_terminals(A, s, vec![]));
}

/// `sweep` and `remove_on_wrong_peer` bump the generation exactly when rows or states change (rule 8).
#[test]
fn sweep_and_wrong_peer_bump_the_generation_only_when_something_changes() {
    let (d, c) = dir();
    let live = usable(&d, B, 8, vec![term(8, "b")]);
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    // Nothing to drop: no bump, however often it runs.
    let g = d.generation();
    d.sweep(c.now());
    d.sweep(c.now());
    assert_eq!(d.generation(), g, "a sweep that changes nothing");
    // The 150 s expiry of a Stale entry.
    c.advance(151 * SEC);
    d.sweep(c.now());
    assert!(d.generation() > g, "stale expiry");
    assert!(d.is_current(B, live));
    let g = d.generation();
    d.sweep(c.now());
    assert_eq!(d.generation(), g, "a repeated sweep");

    // The 150 s step on stale data under a Connecting claim.
    let s = usable(&d, A, 1, vec![term(1, "x")]);
    d.end(A, s);
    d.claim(A, addr(2), "y").unwrap();
    let g = d.generation();
    c.advance(151 * SEC);
    d.sweep(c.now());
    assert!(d.generation() > g, "stale data under a claim expires");
    assert_eq!(d.entry(A).unwrap().state, EntryState::Connecting);

    // `remove_on_wrong_peer` over a claim that carries stale data.
    let (d2, _) = dir();
    let s = usable(&d2, A, 1, vec![term(1, "x")]);
    d2.end(A, s);
    d2.claim(A, addr(2), "y").unwrap();
    let g = d2.generation();
    d2.remove_on_wrong_peer(A, s + 1000);
    assert_eq!(d2.generation(), g, "another session");
    d2.remove_on_wrong_peer(A, s);
    assert!(d2.generation() > g, "wrong peer over a claim");
}

#[test]
fn the_cap_dropping_an_entry_bumps_the_generation() {
    let (d, c) = dir();
    for n in 0..64u16 {
        d.claim(inst(n), addr(2), "c").unwrap();
        c.advance(Duration::from_millis(10));
    }
    let g = d.generation();
    d.sweep(c.now());
    assert_eq!(d.generation(), g, "64 entries are within the cap");
    d.claim(inst(64), addr(2), "c").unwrap();
    let g = d.generation();
    d.sweep(c.now());
    assert!(d.generation() > g, "65th entry: the oldest is dropped");
    assert!(d.entry(inst(0)).is_none());
}

#[test]
fn the_hello_host_replaces_the_claims_host_of_the_current_session_only() {
    let (d, _) = dir();
    // The claim goes in before the peer's Hello is read, so it has no host yet.
    let s = d.claim(A, addr(1), "").unwrap();
    d.set_host(A, s + 1, "wrong session");
    d.set_host(A, s, "pc\x1b[31m");
    let _ = d.set_terminals(A, s, vec![term(1, "dev")]);
    assert_eq!(rows(&d)[0].host, "pc[31m", "cleaned like the claim's host");
    // Usable: the host can still be corrected for the same session, never for another.
    d.set_host(A, s, "renamed");
    assert_eq!(rows(&d)[0].host, "renamed");
    d.set_host(A, s + 1, "other");
    assert_eq!(rows(&d)[0].host, "renamed");
    // A stale entry keeps what it had.
    d.end(A, s);
    d.set_host(A, s, "late");
    assert_eq!(rows(&d)[0].host, "renamed");
    // Nothing for an instance without an entry.
    d.set_host(B, 1, "nobody");
    assert!(rows(&d).iter().all(|r| r.instance != B));
}

#[test]
fn holds_addr_names_the_entry_and_the_claim_addresses() {
    let (d, _) = dir();
    let s = d.claim(A, addr(1), "a").unwrap();
    assert!(d.holds_addr(addr(1)), "a Connecting claim");
    let _ = d.set_terminals(A, s, vec![]);
    assert!(d.holds_addr(addr(1)));
    d.end(A, s);
    // A claim over the stale entry keeps both: the entry's own address and the claim's.
    let _ = d.claim(A, addr(2), "a").unwrap();
    assert!(d.holds_addr(addr(1)) && d.holds_addr(addr(2)));
    assert!(!d.holds_addr(addr(3)));
}

#[test]
fn a_connecting_entry_without_older_data_is_pending_but_a_stale_one_under_a_claim_is_not() {
    let (d, _clock) = dir();
    assert!(!d.has_connecting_without_data());
    let s = d.claim(inst(1), addr(1), "A").unwrap();
    assert!(d.has_connecting_without_data());
    assert!(d.set_terminals(inst(1), s, vec![]));
    assert!(!d.has_connecting_without_data(), "Usable");
    d.end(inst(1), s);
    let s2 = d.claim(inst(1), addr(1), "A").unwrap();
    assert!(
        !d.has_connecting_without_data(),
        "it still carries stale data (a row)"
    );
    d.end(inst(1), s2);
    let s3 = d.claim(inst(2), addr(2), "B").unwrap();
    d.end(inst(2), s3);
    assert!(!d.has_connecting_without_data(), "a released claim");
}

#[test]
fn a_new_epoch_clears_every_row_and_refuses_a_claim_of_the_old_one() {
    let (d, _) = dir();
    let s = usable(&d, A, 1, vec![term(1, "dev")]);
    let stale = usable(&d, B, 2, vec![term(2, "ops")]);
    d.end(B, stale);
    assert_eq!(rows(&d).len(), 2, "a live and a stale row of epoch 0");
    let before = d.generation();
    d.begin_epoch(1);
    assert!(d.snapshot().is_empty(), "no old-epoch row is listed");
    assert!(!d.has_other_pc() && !d.holds_addr(addr(1)));
    assert!(d.generation() > before, "the waiters are woken");
    assert!(
        !d.is_current(A, s),
        "the old session is no longer the entry's"
    );
    assert!(
        !d.set_terminals(A, s, vec![term(9, "late")]),
        "a late write of the old session changes nothing"
    );
    assert!(d.snapshot().is_empty());
    assert!(
        d.claim_in(0, A, addr(1), "pc").is_err(),
        "a dial that began in the old epoch cannot claim"
    );
    assert!(d.snapshot().is_empty() && !d.has_connecting_without_data());
    let s = d
        .claim_in(1, A, addr(1), "pc")
        .expect("the new epoch claims");
    assert!(d.set_terminals(A, s, vec![term(1, "dev")]));
    assert_eq!(rows(&d).len(), 1);
    // A claim of a newer epoch than the directory knows (a guard that advanced alone) adopts it.
    let s2 = d
        .claim_in(2, B, addr(2), "pc")
        .expect("a newer epoch claims");
    assert!(
        d.snapshot().is_empty(),
        "the epoch-1 row went with the adoption"
    );
    assert!(d.set_terminals(B, s2, vec![term(2, "ops")]));
    assert!(d.claim_in(1, A, addr(1), "pc").is_err());
}
