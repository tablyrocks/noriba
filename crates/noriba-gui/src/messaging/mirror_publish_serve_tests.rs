//! Tests of the writer of `mirror_publish_serve.rs`: nothing is written once the epoch's registry has moved on.

use std::io;
use std::net::{SocketAddrV4, TcpListener};
use std::time::Duration;

use noriba_messaging::route::IfaceV4;

use super::*;
use crate::messaging::guard::SystemClock;
use crate::messaging::mirror_publish::{MirrorPublishers, hello_frame};

struct NoNet;

impl NetView for NoNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(Vec::new())
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Err(io::Error::other("not used"))
    }
}

/// What the client end of a writer run read.
struct Run {
    client: TcpStream,
    reader: FrameReader,
    shared: Arc<Shared>,
    /// The guard the writer records into.
    ids: ProjectGuard,
    /// Keeps the writer's registry (and so its mark) alive.
    _registry: Arc<EpochRegistry>,
    _guard: RegistrationGuard,
    thread: thread::JoinHandle<()>,
    _hello_tx: SyncSender<HelloInfo>,
    _commit_rx: Receiver<()>,
}

/// Starts a writer whose epoch is `registry` under `mark`, and tells it the peer's `Hello` was good.
fn start(registry: Arc<EpochRegistry>, mark: u64, guard: RegistrationGuard) -> Run {
    start_with(registry, mark, guard, false, None)
}

/// `start` with the ticket the connection made and a hook that runs inside its commit.
fn start_with(
    registry: Arc<EpochRegistry>,
    mark: u64,
    guard: RegistrationGuard,
    with_ticket: bool,
    commit_hook: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Run {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(700)))
        .unwrap();
    // The connection's own registration lives in a registry nobody cuts over.
    let holder = EpochRegistry::new();
    let (tx, rx) = mpsc::sync_channel(QUEUE_DEPTH);
    let shared = Arc::new(Shared {
        closed: AtomicBool::new(false),
        ctl: server.try_clone().unwrap(),
        tx,
        screens_queued: AtomicUsize::new(0),
        wait_kinds: AtomicBool::new(false),
        lists_ok: AtomicBool::new(false),
        dirty: Mutex::default(),
        lists_queued: AtomicBool::new(false),
        alive: Mutex::new(None),
        _registration: holder.register(&server).unwrap(),
    });
    let publishers = Arc::new(MirrorPublishers::new(Arc::new(|| {})));
    *lock(&publishers.commit_hook) = commit_hook;
    let reservation = publishers.reserve([5; 16], &shared).unwrap();
    let (hello_tx, hello_rx) = mpsc::sync_channel(1);
    let (commit_tx, commit_rx) = mpsc::sync_channel(1);
    let ids = ProjectGuard::new(Arc::new(SystemClock));
    ids.set_own_instance([0x0F; 16]);
    let w = Writer {
        shared: shared.clone(),
        wants: Arc::default(),
        shutdown: Arc::new(AtomicBool::new(false)),
        hello: hello_frame([0x0F; 16], "h".into(), 0),
        registry: registry.clone(),
        mark,
        publishers,
        reservation,
        hello_rx,
        commit_tx,
        guard: ids.clone(),
        net: Arc::new(NoNet),
        who: Inbound {
            epoch: ids.epoch(),
            peer: [5; 16],
            ip: Ipv4Addr::LOCALHOST,
        },
        ticket: with_ticket.then(|| noriba_messaging::handshake::PendingTicket {
            id: [1; 16],
            secret: zeroize::Zeroizing::new([2; 32]),
            peer: [5; 16],
            epoch: ids.epoch(),
        }),
    };
    let mut stream = server;
    let thread = thread::spawn(move || {
        let _holder = holder;
        write_loop(w, &mut stream, &mut FrameWriter::new(&[9u8; 32]), &rx);
    });
    hello_tx
        .send(HelloInfo {
            wait_kinds: false,
            lists: false,
            listen_port: 0,
        })
        .unwrap();
    Run {
        client,
        reader: FrameReader::new(&[9u8; 32], 1 << 20),
        shared,
        ids,
        _registry: registry,
        _guard: guard,
        thread,
        _hello_tx: hello_tx,
        _commit_rx: commit_rx,
    }
}

impl Run {
    /// The next frame, waiting at most the short bound: for a read that expects nothing (the client's own socket stays
    /// open, so an absence cannot end on EOF and has to time out).
    fn next(&mut self) -> Option<MirrorFrame> {
        self.next_within(Duration::from_millis(700))
    }

    /// The next frame, waiting up to `d`: for a read that must produce one, where only a late-scheduled writer
    /// thread can make it slow.
    fn next_within(&mut self, d: Duration) -> Option<MirrorFrame> {
        self.client.set_read_timeout(Some(d)).unwrap();
        let bytes = self.reader.read(&mut self.client).ok()?;
        MirrorFrame::decode(&bytes).ok()
    }
}

/// How long a frame that must arrive is waited for.
const MUST_ARRIVE: Duration = Duration::from_secs(5);

#[test]
fn a_writer_whose_registry_moved_on_before_its_first_write_writes_nothing() {
    let registry = Arc::new(EpochRegistry::new());
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let dummy = TcpStream::connect(other.local_addr().unwrap()).unwrap();
    let guard = registry.register(&dummy).unwrap();
    let stale = guard.mark();
    registry.cutover();
    let mut run = start(registry, stale, guard);
    assert!(run.next().is_none(), "a frame went out under a stale mark");
}

#[test]
fn a_writer_stops_writing_the_moment_its_registry_moves_on() {
    let registry = Arc::new(EpochRegistry::new());
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let dummy = TcpStream::connect(other.local_addr().unwrap()).unwrap();
    let guard = registry.register(&dummy).unwrap();
    let mark = guard.mark();
    let mut run = start(registry.clone(), mark, guard);
    // Positive control: under a current mark the `Hello` and the first list go out.
    assert!(matches!(
        run.next_within(MUST_ARRIVE),
        Some(MirrorFrame::Hello { .. })
    ));
    assert!(matches!(
        run.next_within(MUST_ARRIVE),
        Some(MirrorFrame::Terminals { .. })
    ));
    // The writer is past its commit and in its loop (so the per-write check is the one that must stop it).
    wait_until("the commit", || lock(&run.shared.alive).is_some());
    // The registry moves on (the writer's own socket is not the registered one, so only the mark tells it).
    registry.cutover();
    run.shared.queue_control(PublishCmd::Terminals {
        all: Vec::new(),
        kinds: Vec::new(),
    });
    assert!(run.next().is_none(), "a list went out after the cutover");
}

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !cond() {
        assert!(std::time::Instant::now() < end, "{what} never happened");
        thread::sleep(Duration::from_millis(10));
    }
}

/// A run whose writer reaches its commit, with the cutover (when `cut`) landing inside the commit: both writes
/// before it passed their check.
fn commit_run(cut: bool) -> Run {
    let registry = Arc::new(EpochRegistry::new());
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let dummy = TcpStream::connect(other.local_addr().unwrap()).unwrap();
    let guard = registry.register(&dummy).unwrap();
    let mark = guard.mark();
    let cutter = registry.clone();
    let hook: Option<Arc<dyn Fn() + Send + Sync>> = cut.then(|| {
        let f: Arc<dyn Fn() + Send + Sync> = Arc::new(move || cutter.cutover());
        f
    });
    let mut run = start_with(registry, mark, guard, true, hook);
    assert!(matches!(
        run.next_within(MUST_ARRIVE),
        Some(MirrorFrame::Hello { .. })
    ));
    assert!(matches!(
        run.next_within(MUST_ARRIVE),
        Some(MirrorFrame::Terminals { .. })
    ));
    run
}

/// Spec 5.2 / 5.7: a writer whose epoch is cut over between its last write and its commit must record nothing; the
/// guard may already belong to the host that replaced it, and the peer bound the ticket to the old instance.
#[test]
fn a_commit_after_a_cutover_records_no_ticket_and_no_mirror() {
    let run = commit_run(true);
    // A correct writer returns right after its failed check, so waiting for it makes the absence deterministic.
    wait_until("the writer to end", || run.thread.is_finished());
    assert!(
        !run.ids.has_tickets(&[5; 16]),
        "a ticket was installed after the cutover"
    );
    assert!(
        lock(&run.shared.alive).is_none(),
        "a mirror was counted after the cutover"
    );
}

/// The control of the test above: the same run with no cutover records the ticket (of the guard's own epoch) and
/// counts the mirror.
#[test]
fn a_commit_in_the_current_epoch_records_the_ticket_and_the_mirror() {
    let run = commit_run(false);
    wait_until("the commit to record", || lock(&run.shared.alive).is_some());
    assert!(run.ids.has_tickets(&[5; 16]));
}

/// #474: a `Wants` that adds a terminal while the writer forgets its old mark keeps the new mark.
#[test]
fn forgetting_a_mark_never_takes_a_newer_one_with_it() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    let (tx, _rx) = mpsc::sync_channel(QUEUE_DEPTH);
    let both: HashSet<TerminalUuid> = HashSet::from([[1; 16], [2; 16]]);
    let shared = Shared {
        closed: AtomicBool::new(false),
        ctl: server.try_clone().unwrap(),
        tx,
        screens_queued: AtomicUsize::new(0),
        wait_kinds: AtomicBool::new(false),
        lists_ok: AtomicBool::new(true),
        dirty: Mutex::new(both.clone()),
        lists_queued: AtomicBool::new(false),
        alive: Mutex::new(None),
        _registration: EpochRegistry::new().register(&server).unwrap(),
    };
    let publishers = MirrorPublishers::new(Arc::new(|| {}));
    for id in &both {
        publishers.set_sharing(*id, true);
    }
    let wants = Mutex::new(both.clone());
    let (sent_tx, sent_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let other = thread::scope(|s| {
        let (shared, wants, publishers, listed) = (&shared, &wants, &publishers, &both);
        s.spawn(move || {
            flush_lists(shared, wants, publishers, listed, |f| {
                let MirrorFrame::List { terminal, .. } = f else {
                    panic!("only lists are flushed");
                };
                sent_tx.send(*terminal).unwrap();
                go_rx.recv().is_ok()
            })
        });
        // The writer is inside its first write, so its snapshot of the marks holds the other terminal too.
        let first = sent_rx.recv_timeout(MUST_ARRIVE).unwrap();
        let other = *both.iter().find(|id| **id != first).unwrap();
        lock(wants).remove(&other);
        // Holding `dirty` stops the writer where it removes the mark of the terminal nobody wants.
        let dirty = lock(&shared.dirty);
        go_tx.send(()).unwrap();
        wait_until("the writer to hold `wants` until the mark is gone", || {
            wants.try_lock().is_err()
        });
        // The reader's half of a `Wants` that adds the terminal again.
        s.spawn(move || {
            lock(wants).insert(other);
            shared.mark_list(other);
        });
        drop(dirty);
        other
    });
    assert!(lock(&shared.dirty).contains(&other));
}
