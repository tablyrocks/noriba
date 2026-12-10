//! A mirror subscriber for tests (`#[doc(hidden)]`): connects, authenticates
//! as a mirror peer, sends its `Hello` and decodes what the host sends. It
//! never sends a `Heartbeat` on its own.

use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{
    Endpoints, HandshakeFailure, Kind, OfferPlan, PendingTicket, TicketCopy, initiate,
};
use noriba_messaging::mirror::{FrameReader, FrameWriter, HostOs, MIRROR_VERSION, MirrorFrame};

use crate::messaging::guard::{ProjectGuard, SystemClock};

pub struct TestMirrorClient {
    stream: TcpStream,
    writer: FrameWriter,
    frames: Receiver<MirrorFrame>,
    paused: Arc<AtomicBool>,
    /// Raised when the reading thread ends: the host closed the connection.
    closed: Arc<AtomicBool>,
    /// The ticket the handshake made (a mirror connection creates one on both sides).
    ticket: Option<PendingTicket>,
}

impl TestMirrorClient {
    pub fn connect(port: u16, key: &MasterKey, instance: [u8; 16]) -> Self {
        Self::connect_with_version(port, key, instance, "test")
    }

    /// `connect` announcing `app_version` in the `Hello`.
    pub fn connect_with_version(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        app_version: &str,
    ) -> Self {
        Self::connect_as_host(port, key, instance, app_version, "test")
    }

    /// `connect_with_version` announcing `host` in the `Hello`.
    pub fn connect_as_host(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        app_version: &str,
        host: &str,
    ) -> Self {
        Self::connect_announcing(port, key, instance, instance, app_version, host)
    }

    /// `connect_as_host` whose handshake announces `session_instance` while the `Hello` names
    /// `hello_instance` (the host must close such a peer).
    pub fn connect_announcing(
        port: u16,
        key: &MasterKey,
        session_instance: [u8; 16],
        hello_instance: [u8; 16],
        app_version: &str,
        host: &str,
    ) -> Self {
        let mut client = Self::connect_silent(port, key, session_instance);
        client.send(&MirrorFrame::Hello {
            v: MIRROR_VERSION,
            instance: hello_instance,
            host: host.into(),
            os: HostOs::Other,
            app_version: app_version.into(),
            // A test client has no listener of its own.
            listen_port: 0,
        });
        client
    }

    /// `connect` whose `Hello` announces `listen_port` as the port its listener answers on.
    pub fn connect_listening_on(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        listen_port: u16,
    ) -> Self {
        let mut client = Self::connect_silent(port, key, instance);
        client.send_hello(instance, listen_port);
        client
    }

    /// Authenticates as a mirror peer of `instance` and stops there: no `Hello` is sent until
    /// [`TestMirrorClient::send_hello`] (the publisher reads it before it says anything).
    pub fn connect_silent(port: u16, key: &MasterKey, instance: [u8; 16]) -> Self {
        // Each test client is a peer of its own: a guard of its own, whose send budget it never exhausts.
        let guard = ProjectGuard::new(Arc::new(SystemClock));
        let lease = guard
            .try_send_lease()
            .expect("a fresh guard has a send budget");
        Self::connect_planned(port, key, instance, None, OfferPlan::Bare(lease), &guard)
            .expect("mirror handshake")
    }

    /// A connection made with a lease taken earlier and the host handle `pinned` as the ticket policy, as a dial of a
    /// host whose epoch ended after the lease was taken would run it: the session and its ticket carry `pinned`'s
    /// epoch.
    pub fn connect_pinned(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        lease: Box<dyn noriba_messaging::handshake::SendLease>,
        pinned: &ProjectGuard,
    ) -> Self {
        Self::connect_planned(port, key, instance, None, OfferPlan::Bare(lease), pinned)
            .expect("mirror handshake")
    }

    /// The ticket the handshake of this connection made, once (the peer holds the same one).
    pub fn take_ticket(&mut self) -> Option<PendingTicket> {
        self.ticket.take()
    }

    /// A reconnect that offers `ticket` (made by an earlier connection to `expect`) with its first counter, and
    /// stops after the handshake like `connect_silent`.
    pub fn connect_ticketed(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        expect: [u8; 16],
        ticket: &PendingTicket,
    ) -> Result<Self, HandshakeFailure> {
        let guard = ProjectGuard::new(Arc::new(SystemClock));
        let plan = OfferPlan::Ticketed {
            ticket: TicketCopy {
                id: ticket.id,
                secret: ticket.secret.clone(),
                peer: ticket.peer,
            },
            counter: 1,
        };
        Self::connect_planned(port, key, instance, Some(expect), plan, &guard)
    }

    fn connect_planned(
        port: u16,
        key: &MasterKey,
        instance: [u8; 16],
        expect: Option<[u8; 16]>,
        plan: OfferPlan,
        guard: &ProjectGuard,
    ) -> Result<Self, HandshakeFailure> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the host");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("handshake timeout");
        let ends = Endpoints::of_initiator(&stream).expect("endpoints of the dialled socket");
        let session = initiate(
            &mut stream,
            ends,
            key,
            CI_LAN,
            Kind::Mirror,
            instance,
            expect,
            plan,
            guard,
        )?;
        stream.set_read_timeout(None).expect("clear timeout");
        let mut reader: FrameReader = session.recv;
        let mut read_stream = stream.try_clone().expect("clone");
        // A timed-out read poisons a `FrameReader`, so a thread blocks on it
        // and `recv_timeout` waits on the channel instead.
        let (tx, frames) = mpsc::channel();
        let paused = Arc::new(AtomicBool::new(false));
        let gate = paused.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let ended = closed.clone();
        std::thread::spawn(move || {
            loop {
                while gate.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                let Ok(bytes) = reader.read(&mut read_stream) else {
                    break;
                };
                let Ok(frame) = MirrorFrame::decode(&bytes) else {
                    break;
                };
                if tx.send(frame).is_err() {
                    break;
                }
            }
            ended.store(true, Ordering::Release);
        });
        Ok(Self {
            stream,
            writer: session.send,
            frames,
            paused,
            closed,
            ticket: session.ticket,
        })
    }

    /// Sends a plain `Hello` for `instance` announcing `listen_port`.
    pub fn send_hello(&mut self, instance: [u8; 16], listen_port: u16) {
        self.send(&MirrorFrame::Hello {
            v: MIRROR_VERSION,
            instance,
            host: "test".into(),
            os: HostOs::Other,
            app_version: "test".into(),
            listen_port,
        });
    }

    /// Sends one frame; a connection the host already closed is ignored.
    pub fn send(&mut self, f: &MirrorFrame) {
        let _ = self.writer.write(&mut self.stream, &f.encode());
    }

    /// Stops (or resumes) reading the socket, so the host's writes back up.
    /// A frame already being read is still delivered.
    pub fn pause_reading(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    /// Whether the host ended the connection (frames it sent before may still be unread).
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// The next frame, or `None` after `d` or once the connection ended.
    pub fn recv_timeout(&mut self, d: Duration) -> Option<MirrorFrame> {
        self.frames.recv_timeout(d).ok()
    }

    /// Every frame until the connection ends, for at most `d`; `true` when it ended. It stops only when no frame
    /// is left and the connection is closed, so a farewell sent just before the close is never missed.
    pub fn frames_until_closed(&mut self, d: Duration) -> (Vec<MirrorFrame>, bool) {
        let end = Instant::now() + d;
        let mut frames = Vec::new();
        while Instant::now() < end {
            let left = end.saturating_duration_since(Instant::now());
            // `closed` is stored after the reader's last send, so a connection seen closed before this receive has
            // nothing left in the channel once the receive finds it empty.
            let was_closed = self.is_closed();
            match self.recv_timeout(left.min(Duration::from_millis(100))) {
                Some(f) => frames.push(f),
                None if was_closed => return (frames, true),
                None => {}
            }
        }
        (frames, false)
    }

    /// The first frame within `d` that `pred` accepts (others are skipped).
    pub fn wait_for(
        &mut self,
        d: Duration,
        pred: impl Fn(&MirrorFrame) -> bool,
    ) -> Option<MirrorFrame> {
        let end = Instant::now() + d;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let f = self.recv_timeout(left)?;
            if pred(&f) {
                return Some(f);
            }
        }
    }
}

impl Drop for TestMirrorClient {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
