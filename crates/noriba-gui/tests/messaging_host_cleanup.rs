//! A dropped `MessagingHost` returns at once and cleans up on another thread (spec 5.7, "片付け"):
//! the accept-thread join and the mDNS unregister wait never run on the dropping (UI) thread, and a
//! cleanup thread that cannot be spawned is detached and logged, still without a wait.

use std::io::Write;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use noriba_gui::messaging::host_cleanup::{CleanupEvent, CleanupSeams, set_cleanup_seams};
use noriba_gui::state::ids::TerminalId;

const PROJECT: &str = "cleanup-test";
const PASSCODE: &str = "correct horse battery staple";
const STALL: Duration = Duration::from_secs(2);
const UI_BUDGET: Duration = Duration::from_millis(100);

/// A host built with the seams of `seams` (the accept loop reads `listener_stall` at construction),
/// with one joined terminal so the cleanup has an unregister to do.
fn seamed_host(
    seams: CleanupSeams,
) -> (noriba_gui::messaging::MessagingHost, Receiver<CleanupEvent>) {
    let (tx, rx) = mpsc::channel();
    set_cleanup_seams(CleanupSeams {
        probe: Some(tx),
        ..seams
    });
    let wake: noriba_pty::WakeFn = Arc::new(|| {});
    let mut host = noriba_gui::messaging::MessagingHost::new_for_test(
        PROJECT,
        PASSCODE,
        wake,
        noriba_messaging::discovery::DiscoveryService::disabled(),
    )
    .expect("messaging host");
    host.join(TerminalId::new(), "builder", None, false, false, false)
        .expect("join");
    // Let the accept loop enter its (stalled) turn before the drop.
    thread::sleep(Duration::from_millis(150));
    (host, rx)
}

fn timed_drop(host: noriba_gui::messaging::MessagingHost) -> Duration {
    let started = Instant::now();
    drop(host);
    started.elapsed()
}

#[test]
fn drop_returns_at_once_while_the_acceptor_sleeps_and_the_join_runs_elsewhere() {
    let (host, rx) = seamed_host(CleanupSeams {
        listener_stall: STALL,
        ..CleanupSeams::default()
    });
    let ui = thread::current().id();
    let started = Instant::now();
    let took = timed_drop(host);
    assert!(
        took < UI_BUDGET,
        "drop took {took:?} with the acceptor sleeping {STALL:?}"
    );

    let first = rx.recv_timeout(Duration::from_secs(5)).expect("join event");
    let CleanupEvent::Joined(id) = first else {
        panic!("expected the join first, got {first:?}");
    };
    assert_ne!(
        id, ui,
        "the accept thread is joined off the dropping thread"
    );
    assert!(
        started.elapsed() > Duration::from_millis(1000),
        "the join really waited for the sleeping acceptor, after drop had returned"
    );
    set_cleanup_seams(CleanupSeams::default());
}

#[test]
fn drop_returns_at_once_while_the_unregister_waits_and_it_runs_elsewhere() {
    let (host, rx) = seamed_host(CleanupSeams {
        unregister_stall: STALL,
        ..CleanupSeams::default()
    });
    let ui = thread::current().id();
    let started = Instant::now();
    let took = timed_drop(host);
    assert!(
        took < UI_BUDGET,
        "drop took {took:?} with the unregister waiting {STALL:?}"
    );

    let mut unregistered = None;
    while let Ok(ev) = rx.recv_timeout(Duration::from_secs(5)) {
        if let CleanupEvent::Unregistered(id) = ev {
            unregistered = Some(id);
            break;
        }
    }
    let id = unregistered.expect("unregister event");
    assert_ne!(id, ui, "the unregister runs off the dropping thread");
    assert!(
        started.elapsed() > Duration::from_millis(1500),
        "it waited after drop returned"
    );
    set_cleanup_seams(CleanupSeams::default());
}

#[derive(Clone, Default)]
struct LogBuf(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuf {
    type Writer = LogBuf;
    fn make_writer(&'a self) -> LogBuf {
        self.clone()
    }
}

#[test]
fn a_cleanup_thread_that_cannot_be_spawned_is_detached_and_logged_without_a_wait() {
    let (host, rx) = seamed_host(CleanupSeams {
        listener_stall: STALL,
        unregister_stall: STALL,
        ..CleanupSeams::default()
    });
    // The seam fails the spawn of the next cleanup thread; the probe is still ours.
    let (tx, rx2) = mpsc::channel();
    drop(rx);
    set_cleanup_seams(CleanupSeams {
        fail_spawn: true,
        listener_stall: STALL,
        unregister_stall: STALL,
        probe: Some(tx),
        ..CleanupSeams::default()
    });
    let log = LogBuf::default();
    let sub = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .finish();
    let took = tracing::subscriber::with_default(sub, || timed_drop(host));
    set_cleanup_seams(CleanupSeams::default());

    assert!(
        took < UI_BUDGET,
        "a failed spawn must not turn into a wait: {took:?}"
    );
    assert_eq!(
        rx2.recv_timeout(Duration::from_secs(1)),
        Ok(CleanupEvent::Detached)
    );
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(
        text.contains("host cleanup thread not spawned"),
        "the detach is logged: {text:?}"
    );
}
