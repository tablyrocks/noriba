//! v0.5.10 (spec §4): what the bytes fed since the last
//! [`Terminal::take_fed_change`](super::Terminal::take_fed_change) changed,
//! so the GUI can leave a frame undrawn when the shell only hid or showed
//! the cursor while it waits for a key's echo.

use crate::ParserEvent;

/// What a run of `Terminal::feed` calls changed, from least to most
/// visible (`max` merges two runs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FedChange {
    /// Nothing a frame shows: no complete sequence yet, or only SGR (it
    /// sets the pen for later cells and never restyles an existing one).
    #[default]
    Nothing,
    /// Only DECTCEM (`CSI ? 25 h` / `CSI ? 25 l`), with any of the above.
    CursorVisibility,
    /// Anything else: text, controls, cursor moves, erases, scrolls, other
    /// modes, OSC and ESC sequences. Assumed visible.
    Content,
}

impl FedChange {
    /// Classify one parsed event. Exact on purpose: only a CSI whose whole
    /// parameter list is `? 25` with final `h` / `l`, or a plain SGR (no
    /// intermediates), is anything but `Content`.
    pub(super) fn of(ev: &ParserEvent) -> Self {
        match ev {
            ParserEvent::Csi {
                params,
                intermediates,
                final_byte,
            } => match (intermediates.as_slice(), final_byte) {
                (b"?", b'h' | b'l') if params.as_slice() == [25] => Self::CursorVisibility,
                ([], b'm') => Self::Nothing,
                _ => Self::Content,
            },
            _ => Self::Content,
        }
    }
}
