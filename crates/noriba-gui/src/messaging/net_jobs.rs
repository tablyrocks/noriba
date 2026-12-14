//! Network jobs of the messaging host: the worker's `NetJob` / `NetContext` and the `msg list` answer (split
//! out of `host.rs`; `host.rs` re-exports the public items so callers are unchanged). `msg send` is in
//! `net_send.rs`.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::InstanceId;
use noriba_messaging::route::NetView;
use noriba_pty::WakeFn;
use noriba_viewer::protocol::IpcResponse;

use super::IncomingQueue;
use super::net_send::Sender;
use crate::messaging::directory::{Directory, DirectoryRow};
use crate::messaging::guard::ProjectGuard;
use crate::messaging::list_view::{format_list, list_rows};
use crate::messaging::named::NamedHub;
use crate::messaging::registry::Registry;
use crate::messaging::watch_targets::CandidateSummary;
use crate::messaging::watch_targets::WatchTargets;
use noriba_messaging::mirror::wire::TerminalUuid;

/// Network work that must not run on the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetJob {
    List {
        role_filter: Option<String>,
        /// The terminals joined to the sender's own project host (UUID, role), copied on the UI thread like
        /// `sender_role`: the worker never reads UI state (spec 5.4). Another project's terminals are not in it.
        same_noriba: Vec<(TerminalUuid, String)>,
    },
    Send {
        sender_term: Option<String>,
        sender_role: Option<String>,
        target_id: Option<String>,
        target_role: Option<String>,
        message: String,
        no_enter: bool,
        all: bool,
        wait_secs: Option<u64>,
        /// The terminals joined to the sender's own project host (UUID, role), copied on the UI thread like
        /// `List`'s: the ambiguity rules of a prefix id read it (Task 23c), the worker never reads UI state.
        same_noriba: Vec<(TerminalUuid, String)>,
        /// When the IPC request was accepted: the first-job deadline (the wait, `--wait`) counts from it.
        accepted_at: Instant,
    },
}

/// Called once, on the worker thread, with the job's answer.
pub type NetReply = Box<dyn FnOnce(IpcResponse) + Send + 'static>;

/// Everything the worker needs; owned by the worker thread, never by `App`.
pub(super) struct NetContext {
    pub(super) master_key: MasterKey,
    /// This host's instance and listener port: a dial never targets either (`SelfPeer`, `OwnListener`).
    pub(super) instance: InstanceId,
    pub(super) listener_port: u16,
    pub(super) hostname: String,
    /// Set by the host's `Drop`: a send waiting for the directory ends at its
    /// next poll and the worker answers at once.
    pub(super) shutdown: Arc<AtomicBool>,
    /// The project's guard: the send budget a bare try takes, the tickets offered first, the attempt stops.
    pub(super) guard: ProjectGuard,
    /// The interface table the dial scope reads.
    pub(super) net: Arc<dyn NetView>,
    /// The named peers: a send dials a row of one with the same scope the watcher uses.
    pub(super) named: Arc<NamedHub>,
    /// A test's connect step (`HostParts::connector`).
    #[cfg(feature = "test-support")]
    pub(super) connector: Option<Arc<noriba_messaging::route::Connector>>,
    /// The project's authenticated directory: the rows of `msg list`.
    pub(super) directory: Arc<Directory>,
    /// The registry of this host's credential epoch: every `msg send` stream registers with it before its first
    /// read or write and is checked before the body is written.
    pub(super) registry: Arc<Registry>,
    /// Wakes the UI thread when a send's handshake end made a mismatch notice due.
    pub(super) wake: WakeFn,
    /// The host's incoming queue: a same-noriba delivery goes straight into it (spec 5.3).
    pub(super) incoming: Arc<IncomingQueue>,
    /// The mirror watcher's candidate table, read for the unauthenticated-candidates count only.
    pub(super) candidates: Arc<Mutex<WatchTargets>>,
    /// How long `msg list` waits for a PC that may be about to appear, in milliseconds. `LIST_DISCOVERY_WAIT`
    /// unless a test sets it through `MessagingHost::set_list_wait`.
    pub(super) list_wait_ms: Arc<AtomicU64>,
    /// Runs between the handshake and the body of every send (`MessagingHost::set_send_hook`, tests only).
    #[cfg(any(test, feature = "test-support"))]
    pub(super) send_hook: SendHook,
}

/// The shared slot of the test hook that runs between a send's handshake and its body.
#[cfg(any(test, feature = "test-support"))]
pub(crate) type SendHook = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

impl NetContext {
    /// Whether `a` is this host's own listener: its port is ours and its IP is loopback or one of our
    /// interfaces. If the interface table cannot be read, an own mDNS record on a LAN IP is not recognised
    /// here and counts as one unauthenticated candidate (acceptable: a count in a footer, nothing is hidden).
    fn own_listener<'a>(&'a self, own_ips: &'a [Ipv4Addr]) -> impl Fn(SocketAddrV4) -> bool + 'a {
        move |a: SocketAddrV4| {
            a.port() == self.listener_port && (a.ip().is_loopback() || own_ips.contains(a.ip()))
        }
    }

    /// The IPv4 addresses of this PC, read once per `msg list` (an OS adapter enumeration on the real `NetView`).
    fn own_ips(&self) -> Vec<Ipv4Addr> {
        self.net
            .interfaces()
            .map(|ifaces| ifaces.into_iter().map(|i| i.ip).collect())
            .unwrap_or_default()
    }

    /// The unauthenticated candidates now. This host's own listener (its own mDNS record) and every address the
    /// directory holds are not counted. Lock order: the candidate table, then the directory, then the guard.
    fn candidate_summary(&self, own_ips: &[Ipv4Addr]) -> CandidateSummary {
        let own = self.own_listener(own_ips);
        let skip = |a: SocketAddrV4| own(a) || self.directory.holds_addr(a);
        self.candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unauthenticated_summary(&self.guard, &skip)
    }

    /// Whether a PC may be about to appear in the directory (spec 5.4): any dial in flight except one to our own
    /// listener, whoever claims its address, or a `Connecting` directory entry that has no older data yet. This is
    /// not the footer's count: a dial past its claim or a ticketed redial is pending though not unauthenticated.
    fn list_wait_pending(&self, own_ips: &[Ipv4Addr]) -> bool {
        let own = self.own_listener(own_ips);
        let dials = self
            .candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .dials_in_flight(&own);
        dials > 0 || self.directory.has_connecting_without_data()
    }

    /// The directory rows for `msg list`. With none and a PC pending, it keeps waiting up to
    /// `LIST_DISCOVERY_WAIT` in all: a directory change that produced no row (a claim, a released claim) does not
    /// end the wait, only a row or the end of the pending state does.
    fn list_directory_rows(&self, own_ips: &[Ipv4Addr]) -> Vec<DirectoryRow> {
        let deadline =
            Instant::now() + Duration::from_millis(self.list_wait_ms.load(Ordering::Relaxed));
        loop {
            // The generation before the snapshot: a change in between is seen by `wait_past`, never lost.
            let seen = self.directory.generation();
            let rows = self.directory.snapshot();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if !rows.is_empty() || remaining.is_zero() || !self.list_wait_pending(own_ips) {
                return rows;
            }
            self.directory.wait_past(seen, remaining);
        }
    }

    pub(super) fn run(&self, job: NetJob) -> IpcResponse {
        match job {
            NetJob::List {
                role_filter,
                same_noriba,
            } => {
                // Rows come from the copied same-noriba table and the authenticated directory only; the mDNS
                // table never makes one. With another PC already in the directory the answer is immediate.
                let own_ips = self.own_ips();
                let rows = self.list_directory_rows(&own_ips);
                let rows = list_rows(
                    &same_noriba,
                    &self.hostname,
                    self.listener_port,
                    &rows,
                    role_filter.as_deref(),
                );
                IpcResponse::ok_with_data(format_list(&rows, &self.candidate_summary(&own_ips)))
            }
            NetJob::Send {
                sender_term,
                sender_role,
                target_id,
                target_role,
                message,
                no_enter,
                all,
                wait_secs,
                same_noriba,
                accepted_at,
            } => {
                let answer = self.send(
                    Sender {
                        host: &self.hostname,
                        term: sender_term.as_deref(),
                        role: sender_role.as_deref(),
                    },
                    target_id.as_deref(),
                    target_role.as_deref(),
                    &message,
                    no_enter,
                    all,
                    wait_secs,
                    &same_noriba,
                    accepted_at,
                );
                // `ok` / `error` / `data` keep their old meaning; the per-destination results ride beside them.
                match answer.result {
                    Ok(report) => IpcResponse::ok_with_data(report.text()),
                    Err(e) => IpcResponse::err(e.to_string()),
                }
                .with_targets(answer.targets)
            }
        }
    }
}
