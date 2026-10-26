//! Pseudo-terminal (PTY) abstraction.
//! Provides a trait-based interface with an in-memory FakePty for tests
//! and a NativePty backed by portable-pty (ConPTY on Windows, openpty on
//! unix). On Windows, [`conpty`] installs the bundled console host that
//! portable-pty then uses (v0.5.23, #124).

#[cfg(windows)]
pub mod conpty;
mod fake;
mod native;
mod traits;

pub use fake::FakePty;
pub use native::{NativePty, PtySpec, WakeFn};
pub use traits::{ProcessExitStatus, Pty, PtyError};

/// The value of `key` in the environment a spawned child starts from,
/// before `PtySpec.env` is applied. On Windows portable-pty rebuilds it
/// from the registry (system + user), so it can differ from this
/// process's own environment (e.g. folders `cargo run` added to PATH).
pub fn child_base_env(key: &str) -> Option<std::ffi::OsString> {
    portable_pty::CommandBuilder::new("noriba-env-probe")
        .get_env(key)
        .map(std::ffi::OsStr::to_os_string)
}
