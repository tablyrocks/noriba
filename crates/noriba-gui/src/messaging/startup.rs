//! Building a project's `MessagingHost` off the UI thread (#74). The Argon2id
//! key derivation (~100 ms) and the mDNS daemon start must never run in a
//! frame, so Phase A starts a builder thread per project and takes the host
//! from it once it is ready; until then `noriba-cli` is answered `STARTING`
//! and retries.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use noriba_pty::WakeFn;
use zeroize::Zeroizing;

use super::{HostParts, MessagingHost};

/// The reply a `noriba-cli msg` request gets while its project's host is
/// still being built (the CLI retries on exactly this text).
pub(crate) const STARTING: &str = noriba_viewer::protocol::MSG_STARTING;

/// A host being built on its own thread.
pub(crate) struct HostBuilder {
    rx: Receiver<Result<MessagingHost, String>>,
    pub name: String,
    pub passcode: Zeroizing<String>,
}

/// Start building the host of project `name`. `wake` is posted once the
/// result is ready, so the next frame picks it up even when idle.
pub(crate) fn spawn_host_builder(
    name: String,
    passcode: Zeroizing<String>,
    wake: WakeFn,
    mdns: bool,
    parts: HostParts,
) -> HostBuilder {
    let (tx, rx) = channel();
    let (n, p) = (name.clone(), passcode.clone());
    let spawned = std::thread::Builder::new()
        .name("noriba-messaging-start".into())
        .spawn({
            let tx = tx.clone();
            move || {
                let built = build_host(&n, p, wake.clone(), mdns, parts);
                let _ = tx.send(built);
                wake();
            }
        });
    if let Err(e) = spawned {
        let _ = tx.send(Err(format!("cannot start a thread: {e}")));
    }
    HostBuilder { rx, name, passcode }
}

/// The blocking build, shared with the synchronous (test) path.
pub(crate) fn build_host(
    name: &str,
    passcode: Zeroizing<String>,
    wake: WakeFn,
    mdns: bool,
    parts: HostParts,
) -> Result<MessagingHost, String> {
    let discovery = if mdns {
        noriba_messaging::discovery::DiscoveryService::new().map_err(|e| format!("mDNS: {e}"))?
    } else {
        noriba_messaging::discovery::DiscoveryService::disabled()
    };
    MessagingHost::new_with_discovery(name, passcode, wake, discovery, parts)
        .map_err(|e| e.to_string())
}

impl HostBuilder {
    /// The finished host (or why it could not start), once; `None` while the
    /// thread still runs.
    pub fn try_take(&self) -> Option<Result<MessagingHost, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the startup thread ended".into())),
        }
    }
}
