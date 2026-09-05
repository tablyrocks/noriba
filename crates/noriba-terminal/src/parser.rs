#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParserEvent {
    Print(u8),
    Execute(u8),
    Csi {
        params: Vec<u16>,
        intermediates: Vec<u8>,
        final_byte: u8,
    },
}

enum State {
    Ground,
    Escape,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
}

pub struct Parser {
    state: State,
    params: Vec<u16>,
    intermediates: Vec<u8>,
    current_param: Option<u16>,
}

impl Parser {
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            params: Vec::new(),
            intermediates: Vec::new(),
            current_param: None,
        }
    }

    pub fn advance(&mut self, byte: u8) -> Option<ParserEvent> {
        match self.state {
            State::Ground => self.ground(byte),
            State::Escape => self.escape(byte),
            State::CsiEntry | State::CsiParam => self.csi_param(byte),
            State::CsiIntermediate => self.csi_intermediate(byte),
        }
    }

    fn ground(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x1b => {
                self.state = State::Escape;
                None
            }
            0x00..=0x1f | 0x7f => Some(ParserEvent::Execute(byte)),
            _ => Some(ParserEvent::Print(byte)),
        }
    }

    fn escape(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            b'[' => {
                self.state = State::CsiEntry;
                self.params.clear();
                self.intermediates.clear();
                self.current_param = None;
                None
            }
            _ => {
                // Unknown escape: revert to Ground (v0.0.1 keeps it simple)
                self.state = State::Ground;
                None
            }
        }
    }

    fn csi_param(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            b'0'..=b'9' => {
                let d = (byte - b'0') as u16;
                let cur = self
                    .current_param
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(d);
                self.current_param = Some(cur);
                self.state = State::CsiParam;
                None
            }
            b';' => {
                self.params.push(self.current_param.unwrap_or(0));
                self.current_param = None;
                self.state = State::CsiParam;
                None
            }
            0x20..=0x2f => {
                if let Some(v) = self.current_param.take() {
                    self.params.push(v);
                }
                self.intermediates.push(byte);
                self.state = State::CsiIntermediate;
                None
            }
            0x40..=0x7e => {
                if let Some(v) = self.current_param.take() {
                    self.params.push(v);
                }
                let ev = ParserEvent::Csi {
                    params: std::mem::take(&mut self.params),
                    intermediates: std::mem::take(&mut self.intermediates),
                    final_byte: byte,
                };
                self.state = State::Ground;
                Some(ev)
            }
            _ => {
                // Malformed CSI: bail to Ground.
                self.state = State::Ground;
                self.params.clear();
                self.intermediates.clear();
                self.current_param = None;
                None
            }
        }
    }

    fn csi_intermediate(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x20..=0x2f => {
                self.intermediates.push(byte);
                None
            }
            0x40..=0x7e => {
                let ev = ParserEvent::Csi {
                    params: std::mem::take(&mut self.params),
                    intermediates: std::mem::take(&mut self.intermediates),
                    final_byte: byte,
                };
                self.state = State::Ground;
                Some(ev)
            }
            _ => {
                self.state = State::Ground;
                self.params.clear();
                self.intermediates.clear();
                None
            }
        }
    }
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(bytes: &[u8]) -> Vec<ParserEvent> {
        let mut p = Parser::new();
        let mut out = Vec::new();
        for &b in bytes {
            if let Some(ev) = p.advance(b) {
                out.push(ev);
            }
        }
        out
    }

    #[test]
    fn printable_bytes_emit_print_events() {
        let evs = events(b"AB");
        assert_eq!(
            evs,
            vec![ParserEvent::Print(b'A'), ParserEvent::Print(b'B')]
        );
    }

    #[test]
    fn c0_controls_emit_execute_events() {
        let evs = events(b"\r\n");
        assert_eq!(
            evs,
            vec![ParserEvent::Execute(b'\r'), ParserEvent::Execute(b'\n')]
        );
    }

    #[test]
    fn csi_no_params_final_byte_only() {
        let evs = events(b"\x1b[H");
        assert_eq!(
            evs,
            vec![ParserEvent::Csi {
                params: vec![],
                intermediates: vec![],
                final_byte: b'H'
            }]
        );
    }

    #[test]
    fn csi_single_param() {
        let evs = events(b"\x1b[5A");
        assert_eq!(
            evs,
            vec![ParserEvent::Csi {
                params: vec![5],
                intermediates: vec![],
                final_byte: b'A'
            }]
        );
    }

    #[test]
    fn csi_multi_params_separated_by_semicolons() {
        let evs = events(b"\x1b[12;34H");
        assert_eq!(
            evs,
            vec![ParserEvent::Csi {
                params: vec![12, 34],
                intermediates: vec![],
                final_byte: b'H'
            }]
        );
    }

    #[test]
    fn csi_empty_param_becomes_zero() {
        let evs = events(b"\x1b[;5H");
        assert_eq!(
            evs,
            vec![ParserEvent::Csi {
                params: vec![0, 5],
                intermediates: vec![],
                final_byte: b'H'
            }]
        );
    }
}
