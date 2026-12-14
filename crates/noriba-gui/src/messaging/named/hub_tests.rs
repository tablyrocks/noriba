//! Tests of the process-wide named-peers hub (#375): plain shared state, no threads and no network.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use noriba_messaging::named::{NameState, NamedScope};

use super::{LookupNameState, NameStatus, NamedHub, PortState, TagLookup};

fn ip(d: u8) -> Ipv4Addr {
    Ipv4Addr::new(100, 120, 19, d)
}

fn addr(d: u8) -> SocketAddrV4 {
    SocketAddrV4::new(ip(d), 5000)
}

fn counted() -> (Arc<NamedHub>, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let seen = wakes.clone();
    let hub = NamedHub::new(Arc::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    }));
    (hub, wakes)
}

fn status(name: &str) -> NameStatus {
    NameStatus {
        name: name.into(),
        state: NameState::Resolved(vec![ip(84)]),
        lookup: LookupNameState::Pending,
        tags: Vec::new(),
    }
}

#[test]
fn a_disabled_hub_has_an_empty_scope_and_every_getter_works() {
    let hub = NamedHub::disabled();
    assert!(hub.scope().is_empty());
    assert_eq!(hub.answers_for(&[1; 32]), (0, Vec::new()));
    assert_eq!(hub.name_for(addr(1), &[1; 32]), None);
    assert!(hub.take_lost().is_empty());
    assert_eq!(hub.states(), (Vec::new(), PortState::Off));
    assert!(hub.proved().is_empty());
    // Setters work too, and the absent wake is not an error.
    hub.set_states(vec![status("a")], PortState::Listening);
    assert_eq!(hub.states().1, PortState::Listening);
}

#[test]
fn the_scope_is_a_snapshot_that_set_scope_replaces() {
    let hub = NamedHub::disabled();
    let before = hub.scope();
    hub.set_scope(NamedScope::new([ip(84)]));
    assert!(
        before.is_empty(),
        "a snapshot already taken does not change"
    );
    assert!(hub.scope().contains(ip(84)));
    hub.set_scope(NamedScope::default());
    assert!(hub.scope().is_empty());
}

#[test]
fn answers_are_kept_per_tag_and_the_generation_of_a_tag_increments() {
    let hub = NamedHub::disabled();
    let (a, b) = ([1; 32], [2; 32]);
    assert_eq!(hub.answers_for(&a).0, 0);
    hub.set_answers(a, vec![(addr(84), "alpha".into())]);
    hub.set_answers(b, vec![(addr(85), "beta".into())]);
    let (gen1, rows) = hub.answers_for(&a);
    assert_eq!(rows, vec![(addr(84), "alpha".to_string())]);
    hub.set_answers(
        a,
        vec![(addr(84), "alpha".into()), (addr(86), "gamma".into())],
    );
    let (gen2, rows) = hub.answers_for(&a);
    assert_eq!(gen2, gen1 + 1);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        hub.answers_for(&b).0,
        gen1,
        "the other tag's generation is its own"
    );
    assert_eq!(hub.name_for(addr(86), &a), Some("gamma".to_string()));
    assert_eq!(
        hub.name_for(addr(85), &a),
        None,
        "an answer of tag b is not a's"
    );
    assert_eq!(hub.name_for(addr(85), &b), Some("beta".to_string()));
}

#[test]
fn proved_instances_are_recorded_per_name_and_read_as_a_copy() {
    let hub = NamedHub::disabled();
    hub.record_proved("alpha", [1; 16]);
    hub.record_proved("alpha", [1; 16]);
    hub.record_proved("alpha", [2; 16]);
    hub.record_proved("beta", [3; 16]);
    let mut copy = hub.proved();
    assert_eq!(copy["alpha"], HashSet::from([[1; 16], [2; 16]]));
    assert_eq!(copy["beta"], HashSet::from([[3; 16]]));
    copy.clear();
    assert_eq!(hub.proved().len(), 2, "the copy is detached");
}

#[test]
fn lost_sessions_are_queued_once_and_taken_once() {
    let hub = NamedHub::disabled();
    hub.session_lost(addr(84));
    hub.session_lost(addr(85));
    hub.session_lost(addr(84));
    let mut lost = hub.take_lost();
    lost.sort();
    assert_eq!(lost, vec![addr(84), addr(85)]);
    assert!(hub.take_lost().is_empty());
}

#[test]
fn set_states_wakes_the_ui_only_when_the_value_changed() {
    let (hub, wakes) = counted();
    hub.set_states(vec![status("a")], PortState::Listening);
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    hub.set_states(vec![status("a")], PortState::Listening);
    assert_eq!(wakes.load(Ordering::SeqCst), 1, "unchanged: no wake");
    hub.set_states(vec![status("a")], PortState::Unavailable);
    assert_eq!(wakes.load(Ordering::SeqCst), 2, "the port changed");
    let mut other = status("a");
    other.lookup = LookupNameState::Reachable;
    hub.set_states(vec![other.clone()], PortState::Unavailable);
    assert_eq!(wakes.load(Ordering::SeqCst), 3, "a PC state changed");
    assert_eq!(hub.states(), (vec![other.clone()], PortState::Unavailable));
    other.tags = vec![([1u8; 32], TagLookup::NotThere)];
    hub.set_states(vec![other.clone()], PortState::Unavailable);
    assert_eq!(wakes.load(Ordering::SeqCst), 4, "a tag state changed");
    assert_eq!(hub.states(), (vec![other], PortState::Unavailable));
}

#[test]
fn the_wake_runs_with_no_hub_lock_held() {
    // The wake reads the hub back; a lock held across it would deadlock this test.
    let slot: Arc<std::sync::Mutex<Option<Arc<NamedHub>>>> = Arc::default();
    let (reader, ran) = (slot.clone(), Arc::new(AtomicUsize::new(0)));
    let flag = ran.clone();
    let probe = NamedHub::new(Arc::new(move || {
        if let Some(h) = reader.lock().unwrap().as_ref() {
            let _ = h.states();
            let _ = h.scope();
        }
        flag.fetch_add(1, Ordering::SeqCst);
    }));
    *slot.lock().unwrap() = Some(probe.clone());
    probe.set_states(vec![status("a")], PortState::Listening);
    assert_eq!(ran.load(Ordering::SeqCst), 1, "the wake ran");
    // Break the hub -> wake -> slot -> hub cycle.
    slot.lock().unwrap().take();
}
