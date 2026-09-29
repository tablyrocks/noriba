/// How a PTY child process ended.
///
/// `signal` is the OS's human-readable signal description when the child
/// was killed by a signal (unix `strsignal` text, e.g. `"Segmentation
/// fault: 11"` on macOS). It is always `None` on Windows, and `None` for a
/// normal exit on unix. `code` is `Some(1)` for a signal death (portable-pty
/// has no numeric code for it), so UI code must check `signal` first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessExitStatus {
    pub code: Option<u32>,
    pub success: bool,
    pub signal: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("io error: {0}")]
    Io(String),
    #[error("pty is closed")]
    Closed,
    #[error("{0}")]
    Other(String),
}

pub trait Pty: Send {
    fn write(&mut self, data: &[u8]) -> Result<(), PtyError>;
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, PtyError>;
    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError>;
    fn is_alive(&self) -> bool;
    fn exit_status(&self) -> Option<ProcessExitStatus> {
        None
    }
}
