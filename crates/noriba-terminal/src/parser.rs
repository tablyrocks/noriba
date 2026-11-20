/// Largest OSC payload buffered (bytes); a longer OSC is dropped whole, up to its terminator.
pub const OSC_BUFFER_CAP: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParserEvent {
    Print(u8),
    Execute(u8),
    Csi {
        params: Vec<u16>,
        intermediates: Vec<u8>,
        final_byte: u8,
    },
    /// An OSC (Operating System Command) sequence, split on `;` into
    /// separate byte segments. For `ESC ] 0 ; my title BEL` the params
    /// come out as `[b"0", b"my title"]`. The body is left as raw bytes
    /// because different OSC kinds carry different payload encodings
    /// (title strings are UTF-8, colour queries are ASCII, etc.).
    Osc {
        params: Vec<Vec<u8>>,
    },
    /// An escape sequence that is neither CSI nor OSC: `ESC`, zero or
    /// more intermediates (0x20..=0x2f), then one final byte
    /// (0x30..=0x7e). `ESC ( B` (SCS: designate G0 = US-ASCII) arrives as
    /// `intermediates: [b'(']`, `final_byte: b'B'`; single-byte forms such
    /// as `ESC 7` carry no intermediates.
    Esc {
        intermediates: Vec<u8>,
        final_byte: u8,
    },
}

/// Upper bound on intermediates collected for an `ESC` sequence. Real
/// sequences carry at most two; extra bytes are consumed but dropped so a
/// malformed stream cannot grow the buffer without bound.
const ESC_INTERMEDIATES_CAP: usize = 4;

enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    OscString,
    OscStringEsc, // saw ESC inside OSC; awaiting `\` for ST termination
    /// Body of a DCS / SOS / PM / APC string (`ESC P` / `X` / `^` / `_`):
    /// every byte is dropped until ST; nothing is buffered (#4).
    IgnoreString,
    /// Saw ESC inside an ignored string; `\` completes ST, any other byte
    /// ends the string and starts a new escape sequence.
    IgnoreStringEsc,
}

pub struct Parser {
    state: State,
    params: Vec<u16>,
    intermediates: Vec<u8>,
    current_param: Option<u16>,
    osc_buffer: Vec<u8>,
    /// The current OSC outgrew `OSC_BUFFER_CAP`: its bytes are discarded up to the terminator.
    osc_overflow: bool,
    /// Introducer of the ignored string (`P`, `X`, `^` or `_`), for logs only.
    string_kind: u8,
    /// Bytes dropped from the current ignored string, for logs only.
    string_len: usize,
}

impl Parser {
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            params: Vec::new(),
            intermediates: Vec::new(),
            current_param: None,
            osc_buffer: Vec::new(),
            osc_overflow: false,
            string_kind: 0,
            string_len: 0,
        }
    }

    /// Whether the parser is between sequences, where a printable byte
    /// (0x20..=0x7E) always yields `ParserEvent::Print` unchanged. Lets
    /// `Terminal::feed` skip building an event for plain text.
    #[inline]
    pub fn is_ground(&self) -> bool {
        matches!(self.state, State::Ground)
    }

    pub fn advance(&mut self, byte: u8) -> Option<ParserEvent> {
        match self.state {
            State::Ground => self.ground(byte),
            State::Escape => self.escape(byte),
            State::EscapeIntermediate => self.escape_intermediate(byte),
            State::CsiEntry => self.csi_entry(byte),
            State::CsiParam => self.csi_param(byte),
            State::CsiIntermediate => self.csi_intermediate(byte),
            State::OscString => self.osc_string(byte),
            State::OscStringEsc => self.osc_string_esc(byte),
            State::IgnoreString => self.ignore_string(byte),
            State::IgnoreStringEsc => self.ignore_string_esc(byte),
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
            b']' => {
                self.state = State::OscString;
                self.osc_buffer.clear();
                self.osc_overflow = false;
                None
            }
            b'P' | b'X' | b'^' | b'_' => {
                // DCS / SOS / PM / APC: consumed up to ST, never printed (#4).
                self.state = State::IgnoreString;
                self.string_kind = byte;
                self.string_len = 0;
                None
            }
            _ => {
                self.intermediates.clear();
                self.escape_intermediate(byte)
            }
        }
    }

    /// Body of a non-CSI/OSC escape sequence (DEC/xterm VT500 model):
    /// intermediates accumulate until a final byte ends the sequence, and
    /// neither is ever printed. C0 controls other than ESC/CAN/SUB abort
    /// to Ground, mirroring the CSI states.
    fn escape_intermediate(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x1b => {
                // ESC restarts the sequence.
                self.intermediates.clear();
                self.state = State::Escape;
                None
            }
            0x20..=0x2f => {
                if self.intermediates.len() < ESC_INTERMEDIATES_CAP {
                    self.intermediates.push(byte);
                }
                self.state = State::EscapeIntermediate;
                None
            }
            0x30..=0x7e => {
                self.state = State::Ground;
                Some(ParserEvent::Esc {
                    intermediates: std::mem::take(&mut self.intermediates),
                    final_byte: byte,
                })
            }
            0x7f => None,
            _ => {
                // CAN / SUB abort the sequence; other C0 and non-ASCII
                // bytes bail to Ground like a malformed CSI.
                tracing::trace!(
                    byte_hex = format_args!("{:#x}", byte),
                    "escape sequence aborted by {:?}",
                    byte as char
                );
                self.state = State::Ground;
                self.intermediates.clear();
                None
            }
        }
    }

    /// CSI Entry: the first byte after ESC[. May be a private-mode prefix
    /// (`? < = >`, 0x3c..=0x3f) that we capture as an intermediate, so terminal.rs
    /// can distinguish (and safely ignore) private CSIs like `ESC[?25h`.
    fn csi_entry(&mut self, byte: u8) -> Option<ParserEvent> {
        if (0x3c..=0x3f).contains(&byte) {
            self.intermediates.push(byte);
            self.state = State::CsiParam;
            return None;
        }
        self.csi_param(byte)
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
                tracing::warn!(
                    byte_hex = format_args!("{:#x}", byte),
                    partial_params = ?self.params,
                    "malformed CSI parameter byte {:?}, bailing to Ground",
                    byte as char
                );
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
                tracing::warn!(
                    byte_hex = format_args!("{:#x}", byte),
                    "malformed CSI intermediate byte {:?}, bailing to Ground",
                    byte as char
                );
                self.state = State::Ground;
                self.params.clear();
                self.intermediates.clear();
                None
            }
        }
    }

    /// Consume the body of an OSC sequence (e.g. `ESC ] 0 ; title BEL`).
    /// v0.1.0 buffers the payload and emits a `ParserEvent::Osc` on
    /// termination so consumers (Terminal) can react to title changes and
    /// other OSC-family commands.
    fn osc_string(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x07 => {
                // BEL terminates OSC.
                let ev = self.emit_osc();
                self.state = State::Ground;
                Some(ev)
            }
            0x1b => {
                self.state = State::OscStringEsc;
                None
            }
            _ => {
                if self.osc_buffer.len() >= OSC_BUFFER_CAP {
                    self.osc_overflow = true;
                    self.osc_buffer = Vec::new();
                } else if !self.osc_overflow {
                    self.osc_buffer.push(byte);
                }
                None
            }
        }
    }

    fn osc_string_esc(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            b'\\' => {
                // ESC \ = ST (String Terminator).
                let ev = self.emit_osc();
                self.state = State::Ground;
                Some(ev)
            }
            _ => {
                // Stray ESC inside OSC: reset to Ground defensively and drop
                // the partial payload.
                tracing::warn!(
                    byte_hex = format_args!("{:#x}", byte),
                    osc_len = self.osc_buffer.len(),
                    "stray ESC inside OSC {:?}, dropping partial payload",
                    byte as char
                );
                self.state = State::Ground;
                self.osc_buffer.clear();
                None
            }
        }
    }

    fn emit_osc(&mut self) -> ParserEvent {
        if std::mem::take(&mut self.osc_overflow) {
            // Oversized OSC: dropped whole; an empty command is ignored downstream.
            self.osc_buffer = Vec::new();
            return ParserEvent::Osc { params: Vec::new() };
        }
        let buffer = std::mem::take(&mut self.osc_buffer);
        let params: Vec<Vec<u8>> = buffer.split(|&b| b == b';').map(<[u8]>::to_vec).collect();
        ParserEvent::Osc { params }
    }

    /// Drop one byte of a DCS / SOS / PM / APC string. Only ST, CAN / SUB
    /// or another ESC end it; BEL does not (unlike OSC), as in VT500 / xterm.
    fn ignore_string(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x1b => {
                self.state = State::IgnoreStringEsc;
                None
            }
            0x18 | 0x1a => {
                self.log_ignored_string("aborted by CAN / SUB");
                self.state = State::Ground;
                None
            }
            _ => {
                self.string_len = self.string_len.saturating_add(1);
                None
            }
        }
    }

    /// ESC inside an ignored string: `\` is ST; anything else ends the
    /// string and is handled as the byte after a fresh ESC.
    fn ignore_string_esc(&mut self, byte: u8) -> Option<ParserEvent> {
        if byte == b'\\' {
            self.log_ignored_string("ended by ST");
            self.state = State::Ground;
            return None;
        }
        self.log_ignored_string("ended by ESC");
        self.state = State::Escape;
        self.escape(byte)
    }

    /// Trace an ignored string's kind and length; the payload is never logged.
    fn log_ignored_string(&self, how: &'static str) {
        tracing::trace!(
            kind = format_args!("{:?}", self.string_kind as char),
            len = self.string_len,
            "ignored string {how}"
        );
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
    fn is_ground_only_between_sequences() {
        let mut p = Parser::new();
        assert!(p.is_ground());
        for &b in b"\x1b[1;2" {
            p.advance(b);
            assert!(!p.is_ground());
        }
        p.advance(b'H');
        assert!(p.is_ground());
        for &b in b"\x1b]0;t" {
            p.advance(b);
            assert!(!p.is_ground());
        }
        p.advance(0x07);
        assert!(p.is_ground());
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

    #[test]
    fn csi_private_mode_show_cursor_captures_question_prefix_as_intermediate() {
        let evs = events(b"\x1b[?25h");
        assert_eq!(
            evs,
            vec![ParserEvent::Csi {
                params: vec![25],
                intermediates: vec![b'?'],
                final_byte: b'h'
            }]
        );
    }

    #[test]
    fn csi_private_mode_does_not_leak_body_to_ground() {
        // Regression for the bug where "?25h" leaked as printable "25h".
        let evs = events(b"\x1b[?25hX");
        assert_eq!(
            evs,
            vec![
                ParserEvent::Csi {
                    params: vec![25],
                    intermediates: vec![b'?'],
                    final_byte: b'h'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn osc_sequence_terminated_by_bel_emits_event_with_semi_split_params() {
        let evs = events(b"\x1b]0;hello\x07X");
        assert_eq!(
            evs,
            vec![
                ParserEvent::Osc {
                    params: vec![b"0".to_vec(), b"hello".to_vec()]
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn osc_sequence_terminated_by_st_emits_event() {
        let evs = events(b"\x1b]2;title text\x1b\\X");
        assert_eq!(
            evs,
            vec![
                ParserEvent::Osc {
                    params: vec![b"2".to_vec(), b"title text".to_vec()]
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn osc_with_no_semicolon_yields_a_single_param() {
        let evs = events(b"\x1b]999\x07");
        assert_eq!(
            evs,
            vec![ParserEvent::Osc {
                params: vec![b"999".to_vec()]
            }]
        );
    }

    #[test]
    fn osc_with_multiple_semicolons_splits_all_segments() {
        let evs = events(b"\x1b]52;c;SGVsbG8=\x07");
        assert_eq!(
            evs,
            vec![ParserEvent::Osc {
                params: vec![b"52".to_vec(), b"c".to_vec(), b"SGVsbG8=".to_vec()]
            }]
        );
    }

    #[test]
    fn stray_esc_inside_osc_drops_the_payload_defensively() {
        // `ESC` followed by a byte that is not `\` should abort the OSC and
        // return to Ground without emitting an event, so downstream state
        // does not react to a half-received title.
        let evs = events(b"\x1b]0;hi\x1bZfoo");
        assert_eq!(
            evs,
            vec![
                ParserEvent::Print(b'f'),
                ParserEvent::Print(b'o'),
                ParserEvent::Print(b'o'),
            ]
        );
    }
    #[test]
    fn esc_with_intermediate_emits_esc_event_and_prints_nothing() {
        let evs = events(b"\x1b(BX");
        assert_eq!(
            evs,
            vec![
                ParserEvent::Esc {
                    intermediates: vec![b'('],
                    final_byte: b'B'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn single_byte_esc_emits_esc_event_without_intermediates() {
        let evs = events(b"\x1b7");
        assert_eq!(
            evs,
            vec![ParserEvent::Esc {
                intermediates: vec![],
                final_byte: b'7'
            }]
        );
    }

    #[test]
    fn esc_inside_escape_restarts_the_sequence() {
        let evs = events(b"\x1b(\x1b)0");
        assert_eq!(
            evs,
            vec![ParserEvent::Esc {
                intermediates: vec![b')'],
                final_byte: b'0'
            }]
        );
    }

    #[test]
    fn can_and_sub_abort_escape_sequences() {
        let evs = events(b"\x1b(\x18A\x1b\x1aB");
        assert_eq!(
            evs,
            vec![ParserEvent::Print(b'A'), ParserEvent::Print(b'B')]
        );
    }

    #[test]
    fn esc_intermediates_are_capped() {
        let evs = events(b"\x1b((((((((B");
        assert_eq!(
            evs,
            vec![ParserEvent::Esc {
                intermediates: vec![b'('; ESC_INTERMEDIATES_CAP],
                final_byte: b'B'
            }]
        );
    }

    #[test]
    fn osc_longer_than_the_cap_is_dropped_and_parsing_recovers() {
        let mut bytes = b"\x1b]0;".to_vec();
        bytes.extend(std::iter::repeat_n(b'a', OSC_BUFFER_CAP + 10));
        bytes.push(0x07);
        bytes.extend_from_slice(b"\x1b]0;ok\x07");
        let mut p = Parser::new();
        let mut out = Vec::new();
        for &b in &bytes {
            if let Some(ev) = p.advance(b) {
                out.push(ev);
            }
        }
        assert_eq!(
            out,
            vec![
                ParserEvent::Osc { params: vec![] },
                ParserEvent::Osc {
                    params: vec![b"0".to_vec(), b"ok".to_vec()]
                },
            ]
        );
        assert!(p.osc_buffer.capacity() <= 2 * OSC_BUFFER_CAP);
    }

    /// Claude Code's Kitty graphics support query, sent at start-up (#4).
    const KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

    #[test]
    fn apc_kitty_graphics_query_is_consumed_without_events() {
        let mut bytes = KITTY_QUERY.to_vec();
        bytes.push(b'X');
        assert_eq!(events(&bytes), vec![ParserEvent::Print(b'X')]);
    }

    #[test]
    fn dcs_sos_pm_payloads_are_consumed_up_to_st() {
        for &intro in b"PX^" {
            let mut bytes = vec![0x1b, intro];
            bytes.extend_from_slice(b"+q544e\x1b\\X");
            assert_eq!(
                events(&bytes),
                vec![ParserEvent::Print(b'X')],
                "ESC {:?}",
                intro as char
            );
        }
    }

    #[test]
    fn controls_and_high_bytes_inside_a_string_are_dropped() {
        // BEL does not end the string; 0x9c (8-bit ST) is not interpreted.
        let evs = events(b"\x1b_a\x07\r\n\x08\x7f\xc3\xa9\x9cb\x1b\\X");
        assert_eq!(evs, vec![ParserEvent::Print(b'X')]);
    }

    #[test]
    fn can_and_sub_abort_an_ignored_string() {
        assert_eq!(events(b"\x1bPabc\x18X"), vec![ParserEvent::Print(b'X')]);
        assert_eq!(events(b"\x1b_abc\x1aY"), vec![ParserEvent::Print(b'Y')]);
    }

    #[test]
    fn esc_other_than_st_ends_the_string_and_starts_a_new_sequence() {
        assert_eq!(
            events(b"\x1b_Gabc\x1b[31mX"),
            vec![
                ParserEvent::Csi {
                    params: vec![31],
                    intermediates: vec![],
                    final_byte: b'm'
                },
                ParserEvent::Print(b'X'),
            ]
        );
        assert_eq!(
            events(b"\x1bPq\x1b]0;t\x07"),
            vec![ParserEvent::Osc {
                params: vec![b"0".to_vec(), b"t".to_vec()]
            }]
        );
    }

    #[test]
    fn esc_inside_a_string_behaves_like_a_fresh_esc() {
        // Every byte after an in-string ESC, except `\` (ST), must be handled
        // exactly as the byte after a fresh ESC (#4).
        for &intro in b"PX^_" {
            for b in (0u8..=255).filter(|&b| b != b'\\') {
                let tail = [0x1b, b, b'A', b'1', b'm', b'Z'];
                let mut in_string = vec![0x1b, intro, b'q'];
                in_string.extend_from_slice(&tail);
                assert_eq!(
                    events(&in_string),
                    events(&tail),
                    "ESC {:?} then {b:#04x}",
                    intro as char
                );
            }
        }
    }

    #[test]
    fn double_esc_inside_a_string_restarts_the_escape() {
        // The second ESC restarts the escape; `\` then ends a plain ESC sequence.
        assert_eq!(
            events(b"\x1b_a\x1b\x1b\\X"),
            vec![
                ParserEvent::Esc {
                    intermediates: vec![],
                    final_byte: b'\\'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn string_introducer_after_an_intermediate_stays_an_esc_final() {
        assert_eq!(
            events(b"\x1b(_X"),
            vec![
                ParserEvent::Esc {
                    intermediates: vec![b'('],
                    final_byte: b'_'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn is_ground_is_false_inside_an_ignored_string() {
        let mut p = Parser::new();
        for &b in &KITTY_QUERY[..KITTY_QUERY.len() - 1] {
            p.advance(b);
            assert!(!p.is_ground());
        }
        p.advance(b'\\');
        assert!(p.is_ground());
    }

    #[test]
    fn large_ignored_string_is_consumed_and_parsing_recovers() {
        let mut bytes = b"\x1b_Ga=T,f=100;".to_vec();
        bytes.extend(std::iter::repeat_n(b'A', 3 * OSC_BUFFER_CAP));
        bytes.extend_from_slice(b"\x1b\\X");
        assert_eq!(events(&bytes), vec![ParserEvent::Print(b'X')]);
    }
}
