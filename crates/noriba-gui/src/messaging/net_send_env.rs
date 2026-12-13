//! The environment of a `msg send`: the `SendEnv` to `DialEnv` conversion and the test sender `SendKit` (split out
//! of `net_send.rs`, #77).

#[cfg(any(test, feature = "test-support"))]
use std::sync::{Arc, Mutex};

#[cfg(any(test, feature = "test-support"))]
use noriba_messaging::crypto::MasterKey;
#[cfg(any(test, feature = "test-support"))]
use noriba_messaging::handshake::InstanceId;
use noriba_messaging::handshake::Kind;
use noriba_messaging::named::NamedScope;
#[cfg(feature = "test-support")]
use noriba_messaging::route::Connector;
#[cfg(any(test, feature = "test-support"))]
use noriba_messaging::route::NetView;
#[cfg(any(test, feature = "test-support"))]
use noriba_pty::WakeFn;

use super::SendEnv;
use crate::messaging::dial_step::DialEnv;
#[cfg(any(test, feature = "test-support"))]
use crate::messaging::directory::Directory;
#[cfg(any(test, feature = "test-support"))]
use crate::messaging::guard::ProjectGuard;
#[cfg(any(test, feature = "test-support"))]
use crate::messaging::named::NamedHub;
#[cfg(any(test, feature = "test-support"))]
use crate::messaging::registry::Registry;
#[cfg(any(test, feature = "test-support"))]
use crate::messaging::watch_targets::WatchTargets;

/// What one message connection dials with: `env`'s guard, registry, interface table and identity, on the named
/// scope the caller read for this send (it keeps the snapshot alive while the connections of the send run).
pub(super) fn dial_env<'a>(env: &SendEnv<'a>, named: &'a NamedScope) -> DialEnv<'a> {
    DialEnv {
        guard: env.guard,
        registry: env.registry,
        net: env.net,
        key: env.key,
        own_instance: env.instance,
        listen_port: env.listener_port,
        kind: Kind::Message,
        named,
        #[cfg(feature = "test-support")]
        connector: env.connector.cloned(),
    }
}

/// A sender of its own for tests: a project guard nobody else uses (the default budgets, the real clock), a fresh
/// registry and the real interface table unless `with_net` gives another, so a test that plays a peer needs no host.
#[cfg(any(test, feature = "test-support"))]
pub struct SendKit {
    guard: ProjectGuard,
    directory: Arc<Directory>,
    targets: Arc<Mutex<WatchTargets>>,
    net: Arc<dyn NetView>,
    named: Arc<NamedHub>,
    #[cfg(feature = "test-support")]
    connector: Option<Arc<Connector>>,
    registry: Arc<Registry>,
    wake: WakeFn,
    after_handshake: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[cfg(any(test, feature = "test-support"))]
impl SendKit {
    pub fn new() -> Self {
        Self::with_guard(ProjectGuard::new(Arc::new(
            crate::messaging::guard::SystemClock,
        )))
    }

    pub fn with_guard(guard: ProjectGuard) -> Self {
        Self::with_net(guard, Arc::new(noriba_messaging::route::SystemNetView))
    }

    pub fn with_net(guard: ProjectGuard, net: Arc<dyn NetView>) -> Self {
        Self {
            guard,
            directory: Arc::new(Directory::new(Arc::new(
                crate::messaging::guard::SystemClock,
            ))),
            targets: Arc::new(Mutex::new(WatchTargets::new())),
            net,
            named: NamedHub::disabled(),
            #[cfg(feature = "test-support")]
            connector: None,
            registry: Arc::new(Registry::new()),
            wake: Arc::new(|| {}),
            after_handshake: None,
        }
    }

    /// The named-peers hub every send of this kit reads its scope from (a disabled one by default).
    pub fn with_named(mut self, named: Arc<NamedHub>) -> Self {
        self.named = named;
        self
    }

    /// The connect step of every send of this kit (a test maps a tunnel address to a loopback listener).
    #[cfg(feature = "test-support")]
    pub fn with_connector(mut self, connector: Arc<Connector>) -> Self {
        self.connector = Some(connector);
        self
    }

    /// Runs `hook` between the handshake and the body of every send made through this kit.
    pub fn after_handshake(mut self, hook: impl Fn() + Send + Sync + 'static) -> Self {
        self.after_handshake = Some(Arc::new(hook));
        self
    }

    pub fn guard(&self) -> &ProjectGuard {
        &self.guard
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// The directory a `WrongPeer` at a stale row is applied to.
    pub fn directory(&self) -> &Arc<Directory> {
        &self.directory
    }

    /// The candidate table a send records its `Io` ends in.
    pub fn targets(&self) -> &Arc<Mutex<WatchTargets>> {
        &self.targets
    }

    pub fn env<'a>(
        &'a self,
        key: &'a MasterKey,
        instance: InstanceId,
        listener_port: u16,
    ) -> SendEnv<'a> {
        SendEnv {
            key,
            instance,
            listener_port,
            guard: &self.guard,
            directory: &self.directory,
            targets: &self.targets,
            net: self.net.as_ref(),
            named: &self.named,
            #[cfg(feature = "test-support")]
            connector: self.connector.as_ref(),
            registry: &self.registry,
            wake: &self.wake,
            after_handshake: self.after_handshake.as_deref(),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for SendKit {
    fn default() -> Self {
        Self::new()
    }
}
