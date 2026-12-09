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
use noriba_messaging::handshake::{Endpoints, Kind, OfferPlan, initiate};
use noriba_messaging::mirror::{FrameReader, FrameWriter, HostOs, MIRROR_VERSION, MirrorFrame};

use crate::messaging::guard::{ProjectGuard, SystemClock};

pub struct TestMirrorClient {
    stream: TcpStream,
    writer: FrameWriter,
    frames: Receiver<MirrorFrame>,
    paused: Arc<AtomicBool>,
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
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the host");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("handshake timeout");
        let ends = Endpoints::of_initiator(&stream).expect("endpoints of the dialled socket");
        // Each test client is a peer of its own: a guard of its own, whose send budget it never exhausts.
        let guard = ProjectGuard::new(Arc::new(SystemClock));
        let lease = guard
            .try_send_lease()
            .expect("a fresh guard has a send budget");
        let session = initiate(
            &mut stream,
            ends,
            key,
            CI_LAN,
            Kind::Mirror,
            session_instance,
            None,
            OfferPlan::Bare(lease),
            &guard,
        )
        .expect("mirror handshake");
        stream.set_read_timeout(None).expect("clear timeout");
        let mut reader: FrameReader = session.recv;
        let mut read_stream = stream.try_clone().expect("clone");
        // A timed-out read poisons a `FrameReader`, so a thread blocks on it
        // and `recv_timeout` waits on the channel instead.
        let (tx, frames) = mpsc::channel();
        let paused = Arc::new(AtomicBool::new(false));
        let gate = paused.clone();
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
        });
        let mut client = Self {
            stream,
            writer: session.send,
            frames,
            paused,
        };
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

    /// Sends one frame; a connection the host already closed is ignored.
    pub fn send(&mut self, f: &MirrorFrame) {
        let _ = self.writer.write(&mut self.stream, &f.encode());
    }

    /// Stops (or resumes) reading the socket, so the host's writes back up.
    /// A frame already being read is still delivered.
    pub fn pause_reading(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    /// The next frame, or `None` after `d` or once the connection ended.
    pub fn recv_timeout(&mut self, d: Duration) -> Option<MirrorFrame> {
        self.frames.recv_timeout(d).ok()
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
