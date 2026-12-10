use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use super::*;

/// A connected pair: (our side, the peer's side with a read timeout).
fn pair() -> (TcpStream, TcpStream) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let ours = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (peer, _) = l.accept().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    (ours, peer)
}

/// `true` when the peer sees the connection end (EOF or reset) rather than a read timeout.
fn peer_sees_end(peer: &mut TcpStream) -> bool {
    let mut b = [0u8; 1];
    match peer.read(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    }
}

#[test]
fn register_after_cutover_is_refused() {
    let r = Registry::new();
    r.cutover();
    let (ours, _peer) = pair();
    assert!(matches!(r.register(&ours), Err(Closed)));
}

#[test]
fn cutover_shuts_down_every_registered_transport() {
    let r = Registry::new();
    let (a, mut pa) = pair();
    let (b, mut pb) = pair();
    let _ga = r.register(&a).unwrap();
    let _gb = r.register(&b).unwrap();
    r.cutover();
    assert!(peer_sees_end(&mut pa), "first transport must be shut down");
    assert!(peer_sees_end(&mut pb), "second transport must be shut down");
}

#[test]
fn a_registered_transport_is_not_touched_before_cutover() {
    let r = Registry::new();
    let (a, mut pa) = pair();
    let _g = r.register(&a).unwrap();
    pa.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    assert!(!peer_sees_end(&mut pa));
}

#[test]
fn the_mark_is_current_until_a_cutover_and_never_again() {
    let r = Registry::new();
    let (a, _pa) = pair();
    let g = r.register(&a).unwrap();
    let old = g.mark();
    assert!(r.current(old));
    assert!(!r.current(old + 1), "a mark that was never handed out");
    r.cutover();
    assert!(!r.current(old), "a write after the cutover is refused");
    assert!(
        !r.current(old + 1),
        "the closed registry has no current mark"
    );
}

#[test]
fn dropping_a_guard_removes_its_entry() {
    let r = Registry::new();
    let (a, _pa) = pair();
    let (b, _pb) = pair();
    let ga = r.register(&a).unwrap();
    let _gb = r.register(&b).unwrap();
    assert_eq!(r.registered(), 2);
    drop(ga);
    assert_eq!(r.registered(), 1);
}

#[test]
fn a_dropped_entry_is_not_shut_down_by_the_cutover() {
    let r = Registry::new();
    let (a, mut pa) = pair();
    drop(r.register(&a).unwrap());
    r.cutover();
    pa.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    assert!(
        !peer_sees_end(&mut pa),
        "an unregistered transport is the owner's to close"
    );
}

#[test]
fn a_registration_between_the_close_and_the_shutdowns_is_refused() {
    // The lock is released before the shutdowns run; the registry must already be closed then,
    // or a transport registered in that window would outlive its epoch.
    let r = Registry::new();
    let (a, mut pa) = pair();
    let _g = r.register(&a).unwrap();
    let (late, _pl) = pair();
    r.cutover_between(|| {
        assert!(matches!(r.register(&late), Err(Closed)));
    });
    assert!(peer_sees_end(&mut pa));
}

#[test]
fn a_guard_that_outlives_a_dropped_registry_handle_drops_without_harm() {
    // The guard shares the registry's state, so dropping the `Registry` first leaves the guard valid: its drop
    // removes its entry from the shared state and neither panics nor shuts the transport down.
    let r = Registry::new();
    let (a, mut pa) = pair();
    let g = r.register(&a).unwrap();
    let mark = g.mark();
    drop(r);
    assert!(
        !peer_sees_end(&mut pa),
        "dropping the handle shuts nothing down"
    );
    assert_eq!(g.mark(), mark);
    drop(g);
}

#[test]
fn a_second_cutover_changes_nothing_and_a_guard_drop_after_it_leaves_no_entry() {
    let r = Registry::new();
    let (a, _pa) = pair();
    let g = r.register(&a).unwrap();
    let mark = g.mark();
    r.cutover();
    r.cutover();
    assert!(!r.current(mark));
    drop(g);
    assert_eq!(r.registered(), 0);
}

#[test]
fn marks_differ_across_registries() {
    // Every registry starts from its own mark (the counter is process-global), so a transport of one registry
    // cannot pass `current` of another. A cutover closes its registry for good, so no mark can be observed
    // after one; the marks of registries made afterwards are still distinct from every earlier one.
    let (a, b) = (Registry::new(), Registry::new());
    let (sa, _pa) = pair();
    let (sb, _pb) = pair();
    let (ga, gb) = (a.register(&sa).unwrap(), b.register(&sb).unwrap());
    assert_ne!(ga.mark(), gb.mark());
    assert!(
        !b.current(ga.mark()),
        "a mark of another registry is not current"
    );
    assert!(!a.current(gb.mark()));
    let before = ga.mark();
    a.cutover();
    b.cutover();
    let (c, d) = (Registry::new(), Registry::new());
    let marks = [before, gb.mark(), mark_of(&c), mark_of(&d)];
    for (i, m) in marks.iter().enumerate() {
        assert!(
            !marks[i + 1..].contains(m),
            "mark {m} appears twice: {marks:?}"
        );
    }
}

/// The mark a fresh registration of `r` carries.
fn mark_of(r: &Registry) -> u64 {
    let (s, _p) = pair();
    r.register(&s).unwrap().mark()
}
