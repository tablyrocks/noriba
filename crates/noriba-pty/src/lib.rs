//! Pseudo-terminal (PTY) abstraction.
//! Provides a trait-based interface with an in-memory FakePty for tests
//! and a NativePty backed by portable-pty (ConPTY on Windows, openpty on
//! unix).

mod fake;
mod native;
mod traits;

pub use fake::FakePty;
pub use native::{NativePty, PtySpec, WakeFn};
pub use traits::{ProcessExitStatus, Pty, PtyError};
