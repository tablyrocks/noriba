use super::*;
use std::collections::HashMap;
use std::io;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// A resolver backed by a map; `None` for a name is a resolution failure. Counts calls per name.
#[derive(Default)]
struct FakeResolver {
    answers: Mutex<HashMap<String, Option<Vec<Ipv4Addr>>>>,
    calls: Mutex<Vec<String>>,
}

impl FakeResolver {
    fn set(&self, name: &str, ips: &[Ipv4Addr]) {
        self.answers
            .lock()
            .unwrap()
            .insert(name.to_string(), Some(ips.to_vec()));
    }
    fn fail(&self, name: &str) {
        self.answers.lock().unwrap().insert(name.to_string(), None);
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Resolver for FakeResolver {
    fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>> {
        self.calls.lock().unwrap().push(name.to_string());
        match self.answers.lock().unwrap().get(name) {
            Some(Some(ips)) => Ok(ips.clone()),
            _ => Err(io::Error::other("no such host")),
        }
    }
}

fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
    Ipv4Addr::new(a, b, c, d)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn own(list: &[Ipv4Addr]) -> BTreeSet<Ipv4Addr> {
    list.iter().copied().collect()
}

const MIN: Duration = Duration::from_secs(60);

#[test]
fn a_name_resolves_to_its_ips_in_the_resolvers_order() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9), ip(100, 64, 0, 3)]);
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["work"]), &r, &own(&[]), Instant::now());
    assert_eq!(
        states,
        vec![(
            "work".to_string(),
            NameState::Resolved(vec![ip(100, 64, 0, 9), ip(100, 64, 0, 3)])
        )]
    );
    assert!(scope.contains(ip(100, 64, 0, 9)));
    assert!(scope.contains(ip(100, 64, 0, 3)));
}

#[test]
fn a_name_keeps_at_most_four_ips_after_dedup() {
    let r = FakeResolver::default();
    r.set(
        "many",
        &[
            ip(100, 64, 0, 1),
            ip(100, 64, 0, 1),
            ip(100, 64, 0, 2),
            ip(100, 64, 0, 3),
            ip(100, 64, 0, 4),
            ip(100, 64, 0, 5),
            ip(100, 64, 0, 6),
        ],
    );
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["many"]), &r, &own(&[]), Instant::now());
    assert_eq!(
        states[0].1,
        NameState::Resolved(vec![
            ip(100, 64, 0, 1),
            ip(100, 64, 0, 2),
            ip(100, 64, 0, 3),
            ip(100, 64, 0, 4)
        ])
    );
    assert!(scope.contains(ip(100, 64, 0, 4)));
    assert!(!scope.contains(ip(100, 64, 0, 5)));
}

#[test]
fn unspecified_broadcast_and_multicast_results_are_dropped() {
    let r = FakeResolver::default();
    r.set(
        "mixed",
        &[
            ip(0, 0, 0, 0),
            ip(255, 255, 255, 255),
            ip(224, 0, 0, 251),
            ip(100, 64, 0, 7),
        ],
    );
    r.set(
        "junk",
        &[ip(0, 0, 0, 0), ip(255, 255, 255, 255), ip(239, 1, 1, 1)],
    );
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["mixed", "junk"]), &r, &own(&[]), Instant::now());
    assert_eq!(states[0].1, NameState::Resolved(vec![ip(100, 64, 0, 7)]));
    assert_eq!(states[1].1, NameState::NotFound);
    assert!(scope.contains(ip(100, 64, 0, 7)));
    assert!(!scope.contains(ip(0, 0, 0, 0)));
    assert!(!scope.contains(ip(224, 0, 0, 251)));
}

#[test]
fn an_ip_literal_never_calls_the_resolver() {
    let r = FakeResolver::default();
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["100.120.19.84"]), &r, &own(&[]), Instant::now());
    assert!(r.calls().is_empty());
    assert_eq!(states[0].1, NameState::Resolved(vec![ip(100, 120, 19, 84)]));
    assert!(scope.contains(ip(100, 120, 19, 84)));
}

#[test]
fn a_name_resolving_to_an_own_ip_is_this_pc_and_stays_out_of_the_scope() {
    let r = FakeResolver::default();
    r.set("me", &[ip(100, 64, 0, 1), ip(100, 64, 0, 2)]);
    r.set("other", &[ip(100, 64, 0, 3)]);
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(
        &names(&["me", "other"]),
        &r,
        &own(&[ip(100, 64, 0, 2)]),
        Instant::now(),
    );
    assert_eq!(states[0].1, NameState::ThisPc);
    assert_eq!(states[1].1, NameState::Resolved(vec![ip(100, 64, 0, 3)]));
    assert!(!scope.contains(ip(100, 64, 0, 1)));
    assert!(!scope.contains(ip(100, 64, 0, 2)));
    assert!(scope.contains(ip(100, 64, 0, 3)));
}

#[test]
fn a_name_resolving_to_loopback_is_this_pc() {
    let r = FakeResolver::default();
    r.set("localhost", &[ip(127, 0, 0, 1)]);
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["localhost"]), &r, &own(&[]), Instant::now());
    assert_eq!(states[0].1, NameState::ThisPc);
    assert!(scope.is_empty());
}

#[test]
fn a_failure_inside_ten_minutes_on_the_same_interfaces_keeps_the_old_ips() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let me = own(&[ip(192, 168, 1, 5)]);
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &me, t0);
    r.fail("work");
    let (scope, states) = book.refresh(&names(&["work"]), &r, &me, t0 + 9 * MIN);
    assert_eq!(states[0].1, NameState::Resolved(vec![ip(100, 64, 0, 9)]));
    assert!(scope.contains(ip(100, 64, 0, 9)));
}

#[test]
fn an_empty_result_after_filtering_is_a_failure_that_keeps_the_old_ips() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &own(&[]), t0);
    r.set("work", &[ip(0, 0, 0, 0)]);
    let (_, states) = book.refresh(&names(&["work"]), &r, &own(&[]), t0 + MIN);
    assert_eq!(states[0].1, NameState::Resolved(vec![ip(100, 64, 0, 9)]));
}

#[test]
fn a_kept_result_does_not_get_its_time_refreshed() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &own(&[]), t0);
    r.fail("work");
    // Kept at 6 min, but that does not extend the keep: at 11 min since the good result it is gone.
    let (_, s1) = book.refresh(&names(&["work"]), &r, &own(&[]), t0 + 6 * MIN);
    assert_eq!(s1[0].1, NameState::Resolved(vec![ip(100, 64, 0, 9)]));
    let (scope, s2) = book.refresh(&names(&["work"]), &r, &own(&[]), t0 + 11 * MIN);
    assert_eq!(s2[0].1, NameState::NotFound);
    assert!(scope.is_empty());
}

#[test]
fn a_failure_after_an_interface_set_change_is_not_found_and_drops_the_old_ips() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &own(&[ip(192, 168, 1, 5)]), t0);
    r.fail("work");
    let (scope, states) = book.refresh(&names(&["work"]), &r, &own(&[ip(10, 0, 0, 5)]), t0 + MIN);
    assert_eq!(states[0].1, NameState::NotFound);
    assert!(scope.is_empty());
}

#[test]
fn a_failure_after_ten_minutes_is_not_found() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &own(&[]), t0);
    r.fail("work");
    let (scope, states) = book.refresh(&names(&["work"]), &r, &own(&[]), t0 + 10 * MIN);
    assert_eq!(states[0].1, NameState::NotFound);
    assert!(scope.is_empty());
}

#[test]
fn a_name_that_never_resolved_is_not_found() {
    let r = FakeResolver::default();
    let mut book = NameBook::new();
    let (scope, states) = book.refresh(&names(&["ghost"]), &r, &own(&[]), Instant::now());
    assert_eq!(states[0].1, NameState::NotFound);
    assert!(scope.is_empty());
}

#[test]
fn a_removed_names_kept_result_is_forgotten() {
    let r = FakeResolver::default();
    r.set("work", &[ip(100, 64, 0, 9)]);
    let t0 = Instant::now();
    let mut book = NameBook::new();
    book.refresh(&names(&["work"]), &r, &own(&[]), t0);
    let (scope, states) = book.refresh(&names(&[]), &r, &own(&[]), t0 + MIN);
    assert!(states.is_empty());
    assert!(scope.is_empty());
    r.fail("work");
    let (_, states) = book.refresh(&names(&["work"]), &r, &own(&[]), t0 + 2 * MIN);
    assert_eq!(states[0].1, NameState::NotFound);
}

#[test]
fn states_come_back_in_the_order_of_names() {
    let r = FakeResolver::default();
    r.set("b", &[ip(100, 64, 0, 2)]);
    r.set("a", &[ip(100, 64, 0, 1)]);
    let mut book = NameBook::new();
    let (_, states) = book.refresh(&names(&["b", "gone", "a"]), &r, &own(&[]), Instant::now());
    let order: Vec<&str> = states.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(order, ["b", "gone", "a"]);
    assert_eq!(states[1].1, NameState::NotFound);
}

#[test]
fn the_scope_is_the_union_of_every_resolved_name() {
    let r = FakeResolver::default();
    r.set("a", &[ip(100, 64, 0, 1)]);
    r.set("b", &[ip(100, 64, 0, 2)]);
    let mut book = NameBook::new();
    let (scope, _) = book.refresh(&names(&["a", "b"]), &r, &own(&[]), Instant::now());
    assert!(scope.contains(ip(100, 64, 0, 1)));
    assert!(scope.contains(ip(100, 64, 0, 2)));
}

#[test]
fn the_system_resolver_returns_an_ipv4_literal_without_dns() {
    assert_eq!(
        SystemResolver.resolve_v4("100.120.19.84").unwrap(),
        vec![ip(100, 120, 19, 84)]
    );
}

#[test]
fn a_wall_jump_of_thirty_seconds_with_five_mono_seconds_is_a_wake() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mono = Instant::now();
    let mut w = WakeDetector::new(wall, mono);
    assert!(w.observe(
        wall + Duration::from_secs(35),
        mono + Duration::from_secs(5)
    ));
}

#[test]
fn matching_wall_and_mono_progress_is_not_a_wake() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mono = Instant::now();
    let mut w = WakeDetector::new(wall, mono);
    assert!(!w.observe(wall + Duration::from_secs(5), mono + Duration::from_secs(5)));
}

#[test]
fn a_difference_just_under_thirty_seconds_is_not_a_wake() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mono = Instant::now();
    let mut w = WakeDetector::new(wall, mono);
    assert!(!w.observe(
        wall + Duration::from_secs(34),
        mono + Duration::from_secs(5)
    ));
}

#[test]
fn a_backwards_wall_step_of_forty_seconds_is_a_wake() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mono = Instant::now();
    let mut w = WakeDetector::new(wall, mono);
    assert!(w.observe(
        wall - Duration::from_secs(40),
        mono + Duration::from_secs(5)
    ));
}

#[test]
fn observe_always_moves_the_baseline() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mono = Instant::now();
    let mut w = WakeDetector::new(wall, mono);
    assert!(w.observe(
        wall + Duration::from_secs(100),
        mono + Duration::from_secs(5)
    ));
    // The next tick is measured against the previous observation, so a steady 5 s is quiet again.
    assert!(!w.observe(
        wall + Duration::from_secs(105),
        mono + Duration::from_secs(10)
    ));
}
