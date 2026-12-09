//! Messaging state and background daemon coordination for noriba-gui.

pub mod admission;
pub mod directory;
pub mod guard;
pub mod header;
pub mod host;
pub mod host_cleanup;
pub mod host_parts;
pub(crate) mod mirror_outbox;
pub mod mirror_publish;
#[doc(hidden)]
pub mod mirror_test_client;
pub mod mirror_watch;
pub mod registry;
pub mod remote_input;
pub mod sanitize;
pub mod sender_header;
pub(crate) mod startup;
pub mod watch_targets;

pub use header::*;
pub use host::*;
pub use host_parts::{HostParts, ProjectNet};
pub use sanitize::*;
pub use sender_header::*;
pub(crate) use startup::{HostBuilder, STARTING, build_host, spawn_host_builder};
#[cfg(test)]
mod mirror_publish_wake_tests;
#[cfg(test)]
mod normalize_tests;
