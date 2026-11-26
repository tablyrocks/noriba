use super::super::Terminal;
use super::super::types::Charset;

impl Terminal {
    /// Handle a non-CSI/OSC escape sequence: SCS for G0 / G1
    /// (`ESC ( F` / `ESC ) F`), IND (`ESC D`), NEL (`ESC E`) and RI
    /// (`ESC M`), DECSC (`ESC 7`) and DECRC (`ESC 8`), and RIS (`ESC c`,
    /// the full reset, #5; it also ends an open OSC 8 hyperlink, #3).
    /// Everything else (DECKPAM, DECALN, G2/G3 designation, …) is consumed
    /// silently.
    #[inline(never)]
    pub(in crate::terminal) fn handle_esc(&mut self, intermediates: &[u8], final_byte: u8) {
        match (intermediates, final_byte) {
            (b"(", f) => self.charsets[0] = Charset::from_scs_final(f),
            (b")", f) => self.charsets[1] = Charset::from_scs_final(f),
            (b"", b'D') => self.index(),
            (b"", b'E') => {
                self.carriage_return();
                self.index();
            }
            (b"", b'M') => self.reverse_index(),
            (b"", b'7') => self.save_cursor(),
            (b"", b'8') => self.restore_cursor(),
            (b"", b'c') => self.reset_to_initial_state(),
            _ => tracing::trace!(
                ?intermediates,
                final_byte = format_args!("{:?}", final_byte as char),
                "ignored ESC sequence"
            ),
        }
    }
}
