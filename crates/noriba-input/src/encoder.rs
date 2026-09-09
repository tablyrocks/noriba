use crate::{KeyCode, KeyEvent, Modifiers};

pub fn encode(event: &KeyEvent) -> Vec<u8> {
    if event.modifiers.ctrl || event.modifiers.alt || event.modifiers.shift {
        return encode_with_modifiers(event);
    }
    encode_plain(event.code)
}

fn encode_plain(code: KeyCode) -> Vec<u8> {
    match code {
        KeyCode::Char(ch) => {
            let mut buf = [0u8; 4];
            ch.encode_utf8(&mut buf).as_bytes().to_vec()
        }
        KeyCode::Enter => b"\r".to_vec(),
        KeyCode::Backspace => b"\x7f".to_vec(),
        KeyCode::Tab => b"\t".to_vec(),
        KeyCode::Escape => b"\x1b".to_vec(),
        KeyCode::Up => b"\x1b[A".to_vec(),
        KeyCode::Down => b"\x1b[B".to_vec(),
        KeyCode::Right => b"\x1b[C".to_vec(),
        KeyCode::Left => b"\x1b[D".to_vec(),
        KeyCode::Home => b"\x1b[H".to_vec(),
        KeyCode::End => b"\x1b[F".to_vec(),
        KeyCode::PageUp => b"\x1b[5~".to_vec(),
        KeyCode::PageDown => b"\x1b[6~".to_vec(),
        KeyCode::Insert => b"\x1b[2~".to_vec(),
        KeyCode::Delete => b"\x1b[3~".to_vec(),
        KeyCode::F(n) => encode_function_key(n),
    }
}

fn encode_function_key(n: u8) -> Vec<u8> {
    match n {
        1 => b"\x1bOP".to_vec(),
        2 => b"\x1bOQ".to_vec(),
        3 => b"\x1bOR".to_vec(),
        4 => b"\x1bOS".to_vec(),
        5 => b"\x1b[15~".to_vec(),
        6 => b"\x1b[17~".to_vec(),
        7 => b"\x1b[18~".to_vec(),
        8 => b"\x1b[19~".to_vec(),
        9 => b"\x1b[20~".to_vec(),
        10 => b"\x1b[21~".to_vec(),
        11 => b"\x1b[23~".to_vec(),
        12 => b"\x1b[24~".to_vec(),
        _ => Vec::new(),
    }
}

fn encode_with_modifiers(event: &KeyEvent) -> Vec<u8> {
    // Modified Enter: Shift+Enter / Ctrl+Enter (or combinations) send LF
    // so Claude Code / PSReadLine can distinguish "commit input" (bare
    // Enter → CR) from "insert newline" (modified Enter → LF). Alt still
    // adds the ESC prefix on top.
    if matches!(event.code, KeyCode::Enter) && (event.modifiers.shift || event.modifiers.ctrl) {
        return if event.modifiers.alt {
            b"\x1b\n".to_vec()
        } else {
            b"\n".to_vec()
        };
    }
    let mut base = match event.code {
        KeyCode::Char(ch) if event.modifiers.ctrl => {
            let lowered = ch.to_ascii_lowercase();
            if lowered.is_ascii_lowercase() {
                vec![(lowered as u8) - b'a' + 1]
            } else {
                let mut buf = [0u8; 4];
                ch.encode_utf8(&mut buf).as_bytes().to_vec()
            }
        }
        _ => encode_plain(event.code),
    };
    if event.modifiers.alt {
        let mut out = Vec::with_capacity(base.len() + 1);
        out.push(0x1b);
        out.append(&mut base);
        return out;
    }
    base
}

#[allow(dead_code)]
fn _touch_modifiers_type(_: Modifiers) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KeyCode, KeyEvent};

    #[test]
    fn char_key_encodes_as_utf8() {
        assert_eq!(encode(&KeyEvent::char('a')), b"a".to_vec());
        assert_eq!(encode(&KeyEvent::char('あ')), "あ".as_bytes().to_vec());
    }

    #[test]
    fn enter_encodes_as_cr() {
        assert_eq!(encode(&KeyEvent::special(KeyCode::Enter)), b"\r".to_vec());
    }

    #[test]
    fn backspace_encodes_as_del() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Backspace)),
            b"\x7f".to_vec()
        );
    }

    #[test]
    fn tab_encodes_as_ht() {
        assert_eq!(encode(&KeyEvent::special(KeyCode::Tab)), b"\t".to_vec());
    }

    #[test]
    fn escape_encodes_as_esc() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Escape)),
            b"\x1b".to_vec()
        );
    }

    #[test]
    fn arrow_keys_encode_as_csi_sequences() {
        assert_eq!(encode(&KeyEvent::special(KeyCode::Up)), b"\x1b[A".to_vec());
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Down)),
            b"\x1b[B".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Right)),
            b"\x1b[C".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Left)),
            b"\x1b[D".to_vec()
        );
    }

    #[test]
    fn home_end_encode_as_csi_h_and_f() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Home)),
            b"\x1b[H".to_vec()
        );
        assert_eq!(encode(&KeyEvent::special(KeyCode::End)), b"\x1b[F".to_vec());
    }

    #[test]
    fn page_up_down_encode_as_csi_5_and_6_tilde() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::PageUp)),
            b"\x1b[5~".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::PageDown)),
            b"\x1b[6~".to_vec()
        );
    }

    #[test]
    fn ctrl_lowercase_letter_encodes_as_c0_control() {
        let ev = KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x03".to_vec());
    }

    #[test]
    fn ctrl_uppercase_letter_also_encodes_as_c0() {
        let ev = KeyEvent::char('C').with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x03".to_vec());
    }

    #[test]
    fn alt_char_prepends_escape() {
        let ev = KeyEvent::char('a').with_modifiers(Modifiers {
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x1ba".to_vec());
    }

    #[test]
    fn ctrl_alt_char_prepends_escape_to_c0() {
        let ev = KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x1b\x03".to_vec());
    }

    #[test]
    fn shift_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\n".to_vec());
    }

    #[test]
    fn ctrl_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\n".to_vec());
    }

    #[test]
    fn ctrl_shift_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\n".to_vec());
    }

    #[test]
    fn alt_enter_still_prepends_escape_to_cr() {
        // Alt-only (no shift/ctrl) keeps the existing behaviour: ESC + \r.
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x1b\r".to_vec());
    }

    #[test]
    fn alt_shift_enter_prepends_escape_to_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev), b"\x1b\n".to_vec());
    }
}
