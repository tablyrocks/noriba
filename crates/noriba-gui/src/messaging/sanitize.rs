//! Content hygiene for text that arrives over the network and ends up in a
//! PTY as a paste.

/// Drop every character that could steer the terminal or the shell instead
/// of being typed: ESC, the other C0 controls (except tab, newline and
/// carriage return, which are text layout), DEL and the C1 controls (an
/// 8-bit CSI, for example). It also drops the bidi controls and invisible
/// format characters that `noriba_viewer::link::is_hidden_format_char` names
/// (#42), which could make a pasted command line look different from what
/// runs. Visible text, including non-ASCII text, passes through unchanged.
pub fn sanitize_content(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r')
                || !(c.is_control()
                    || ('\u{80}'..='\u{9f}').contains(&c)
                    || noriba_viewer::link::is_hidden_format_char(c))
        })
        .collect()
}

/// The two spellings of the bracketed-paste close sequence: 7-bit `ESC [ 201 ~`
/// and 8-bit `CSI 201 ~`.
const PASTE_CLOSE: [&str; 2] = ["\x1b[201~", "\u{9b}201~"];

/// Remove every bracketed-paste close sequence from text that is about to go
/// inside `ESC[200~ … ESC[201~`, so the paste can only be ended by us.
/// Removal repeats until nothing changes: deleting an inner occurrence must
/// not splice an outer one together (`ESC[20` + `ESC[201~` + `1~`).
pub fn strip_paste_close(text: &str) -> String {
    let mut out = text.to_string();
    loop {
        let before = out.len();
        for seq in PASTE_CLOSE {
            out = out.replace(seq, "");
        }
        if out.len() == before {
            return out;
        }
    }
}
