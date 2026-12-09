//! Messaging state and background daemon coordination for noriba-gui.

pub mod header;
pub mod host;
mod host_serve;
pub(crate) mod mirror_outbox;
pub mod mirror_publish;
#[doc(hidden)]
pub mod mirror_test_client;
pub mod mirror_watch;
mod net_jobs;
pub mod remote_input;
pub mod sanitize;
pub mod sender_header;
pub(crate) mod startup;

pub use header::*;
pub use host::*;
pub use sanitize::*;
pub use sender_header::*;
pub(crate) use startup::{HostBuilder, STARTING, build_host, spawn_host_builder};
#[cfg(test)]
mod mirror_publish_wake_tests;
