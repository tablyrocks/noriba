//! The `SendEnv` to `DialEnv` conversion of `msg send` (split out of `net_send.rs`, #77).

use noriba_messaging::handshake::Kind;
use noriba_messaging::named::NamedScope;

use super::SendEnv;
use crate::messaging::dial_step::DialEnv;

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
        connector: None,
    }
}
