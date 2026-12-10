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
    /// Keeps the writer's registry (and so its mark) alive.
    _registry: Arc<EpochRegistry>,
    _guard: RegistrationGuard,
    _thread: thread::JoinHandle<()>,
    _hello_tx: SyncSender<HelloInfo>,
    _commit_rx: Receiver<()>,
}

/// Starts a writer whose epoch is `registry` under `mark`, and tells it the peer's `Hello` was good.
fn start(registry: Arc<EpochRegistry>, mark: u64, guard: RegistrationGuard) -> Run {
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
        alive: Mutex::new(None),
        _registration: holder.register(&server).unwrap(),
    });
    let publishers = Arc::new(MirrorPublishers::new(Arc::new(|| {})));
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
        who: (ids.epoch(), [5; 16], Ipv4Addr::LOCALHOST),
        ticket: None,
    };
    let mut stream = server;
    let thread = thread::spawn(move || {
        let _holder = holder;
        write_loop(w, &mut stream, &mut FrameWriter::new(&[9u8; 32]), &rx);
    });
    hello_tx
        .send(HelloInfo {
            wait_kinds: false,
            listen_port: 0,
        })
        .unwrap();
    Run {
        client,
        reader: FrameReader::new(&[9u8; 32], 1 << 20),
        shared,
        _registry: registry,
        _guard: guard,
        _thread: thread,
        _hello_tx: hello_tx,
        _commit_rx: commit_rx,
    }
}

impl Run {
    fn next(&mut self) -> Option<MirrorFrame> {
        let bytes = self.reader.read(&mut self.client).ok()?;
        MirrorFrame::decode(&bytes).ok()
    }
}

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
    assert!(matches!(run.next(), Some(MirrorFrame::Hello { .. })));
    assert!(matches!(run.next(), Some(MirrorFrame::Terminals { .. })));
    // The registry moves on (the writer's own socket is not the registered one, so only the mark tells it).
    registry.cutover();
    run.shared.queue_control(PublishCmd::Terminals {
        all: Vec::new(),
        kinds: Vec::new(),
    });
    assert!(run.next().is_none(), "a list went out after the cutover");
}
