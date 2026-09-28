use super::super::Terminal;
use super::super::types::Charset;

impl Terminal {
    /// Handle a non-CSI/OSC escape sequence. Only SCS for G0 / G1
    /// (`ESC ( F` / `ESC ) F`) is acted on; everything else (DECSC/DECRC,
    /// DECKPAM, DECALN, G2/G3 designation, …) is consumed silently.
    pub(in crate::terminal) fn handle_esc(&mut self, intermediates: &[u8], final_byte: u8) {
        match intermediates {
            b"(" => self.charsets[0] = Charset::from_scs_final(final_byte),
            b")" => self.charsets[1] = Charset::from_scs_final(final_byte),
            _ => tracing::trace!(
                ?intermediates,
                final_byte = format_args!("{:?}", final_byte as char),
                "ignored ESC sequence"
            ),
        }
    }
}
