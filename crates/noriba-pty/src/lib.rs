//! Pseudo-terminal (PTY) abstraction.
//! Provides a trait-based interface with an in-memory FakePty for tests
//! and a WindowsPty backed by ConPTY on Windows.

#[cfg(target_os = "windows")]
mod conpty;
mod fake;
mod traits;

#[cfg(target_os = "windows")]
pub use conpty::{PtySpec, WakeFn, WindowsPty};
pub use fake::FakePty;
pub use traits::{ProcessExitStatus, Pty, PtyError};
