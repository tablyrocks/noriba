use crate::traits::{ProcessExitStatus, Pty, PtyError};
use std::collections::VecDeque;

pub struct FakePty {
    incoming: VecDeque<u8>,
    outgoing: Vec<u8>,
    alive: bool,
    size: (u16, u16),
    /// Every resize, with how many bytes had been written before it.
    resizes: Vec<(u16, u16, usize)>,
    exit_status: Option<ProcessExitStatus>,
}

impl FakePty {
    pub fn new() -> Self {
        Self {
            incoming: VecDeque::new(),
            outgoing: Vec::new(),
            alive: true,
            size: (80, 24),
            resizes: Vec::new(),
            exit_status: None,
        }
    }

    pub fn push_incoming(&mut self, data: &[u8]) {
        self.incoming.extend(data.iter().copied());
    }

    pub fn outgoing(&self) -> &[u8] {
        &self.outgoing
    }

    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// Every resize as `(cols, rows, bytes written before it)`: proves how many there were and their order.
    pub fn resizes(&self) -> &[(u16, u16, usize)] {
        &self.resizes
    }

    pub fn kill(&mut self) {
        self.alive = false;
    }

    pub fn set_exit_status(&mut self, status: Option<ProcessExitStatus>) {
        self.exit_status = status;
    }
}

impl Default for FakePty {
    fn default() -> Self {
        Self::new()
    }
}

impl Pty for FakePty {
    fn write(&mut self, data: &[u8]) -> Result<(), PtyError> {
        if !self.alive {
            return Err(PtyError::Closed);
        }
        self.outgoing.extend_from_slice(data);
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, PtyError> {
        if !self.alive && self.incoming.is_empty() {
            return Err(PtyError::Closed);
        }
        let mut n = 0;
        while n < buf.len() {
            match self.incoming.pop_front() {
                Some(b) => {
                    buf[n] = b;
                    n += 1;
                }
                None => break,
            }
        }
        Ok(n)
    }

    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        self.size = (cols, rows);
        self.resizes.push((cols, rows, self.outgoing.len()));
        Ok(())
    }

    fn is_alive(&self) -> bool {
        self.alive
    }

    fn exit_status(&self) -> Option<ProcessExitStatus> {
        self.exit_status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::Pty;

    #[test]
    fn fake_pty_write_records_outgoing() {
        let mut p = FakePty::new();
        p.write(b"hello").unwrap();
        assert_eq!(p.outgoing(), b"hello");
    }

    #[test]
    fn fake_pty_read_returns_pushed_incoming() {
        let mut p = FakePty::new();
        p.push_incoming(b"ok");
        let mut buf = [0u8; 8];
        let n = p.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"ok");
    }

    #[test]
    fn fake_pty_read_returns_zero_when_no_data() {
        let mut p = FakePty::new();
        let mut buf = [0u8; 8];
        let n = p.read(&mut buf).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn fake_pty_resize_updates_size() {
        let mut p = FakePty::new();
        p.resize(120, 40).unwrap();
        assert_eq!(p.size(), (120, 40));
        p.write(b"ab").unwrap();
        p.resize(100, 30).unwrap();
        assert_eq!(p.resizes(), [(120, 40, 0), (100, 30, 2)]);
    }

    #[test]
    fn fake_pty_exit_status_tracks_configured_value() {
        let mut pty = FakePty::new();
        assert_eq!(pty.exit_status(), None);

        pty.set_exit_status(Some(ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: None,
        }));
        assert_eq!(
            pty.exit_status(),
            Some(ProcessExitStatus {
                code: Some(1),
                success: false,
                signal: None,
            })
        );
    }

    #[test]
    fn fake_pty_exit_status_carries_the_signal_name() {
        let mut pty = FakePty::new();
        pty.set_exit_status(Some(ProcessExitStatus {
            code: Some(1),
            success: false,
            signal: Some("Killed: 9".to_string()),
        }));
        assert_eq!(
            pty.exit_status().and_then(|s| s.signal),
            Some("Killed: 9".to_string())
        );
    }
}
