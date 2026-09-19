#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessExitStatus {
    pub code: Option<u32>,
    pub success: bool,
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
