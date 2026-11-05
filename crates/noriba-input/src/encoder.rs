use crate::{KeyCode, KeyEvent, Modifiers};

pub fn encode(event: &KeyEvent, cursor_key_app_mode: bool) -> Vec<u8> {
    // DECCKM `?1h` — bare arrow keys use SS3 (`\EO<letter>`) instead of
    // CSI (`\E[<letter>`) so vim/less/Ink can distinguish "the user
    // pressed an arrow" from an incoming CSI sequence their key bindings
    // might see. Modified arrow keys keep the normal CSI form regardless
    // of DECCKM (xterm/kitty convention: modifiers demand the full
    // `\E[1;<mods><letter>` form which noriba does not yet emit).
    if cursor_key_app_mode
        && !event.modifiers.ctrl
        && !event.modifiers.alt
        && !event.modifiers.shift
    {
        match event.code {
            KeyCode::Up => return b"\x1bOA".to_vec(),
            KeyCode::Down => return b"\x1bOB".to_vec(),
            KeyCode::Right => return b"\x1bOC".to_vec(),
            KeyCode::Left => return b"\x1bOD".to_vec(),
            _ => {}
        }
    }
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

/// xterm modifier-parameter code (spec: xterm ctlseqs, CSI 1;<mod><letter>).
/// Shift=2, Alt=3, Ctrl=5, and combinations sum the flag bits over a base
/// of 1: `1 + shift + alt*2 + ctrl*4`.
fn xterm_modifier_param(m: &Modifiers) -> u32 {
    let mut n = 1;
    if m.shift {
        n += 1;
    }
    if m.alt {
        n += 2;
    }
    if m.ctrl {
        n += 4;
    }
    n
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
    // xterm-style CSI-parameterized encoding for arrows and Home/End when
    // any modifier is held. Bare (no modifier) is handled earlier by
    // encode_plain / DECCKM path; this branch fires only via
    // encode_with_modifiers where at least one of Ctrl/Shift/Alt is set.
    // Format: `ESC [ 1 ; <mods> <letter>` per xterm ctlseqs. PSReadLine
    // and readline key on this exact form for Ctrl+Left/Right (word
    // navigation), Shift+arrow (selection extension), etc.
    if let Some(letter) = match event.code {
        KeyCode::Up => Some('A'),
        KeyCode::Down => Some('B'),
        KeyCode::Right => Some('C'),
        KeyCode::Left => Some('D'),
        KeyCode::Home => Some('H'),
        KeyCode::End => Some('F'),
        _ => None,
    } {
        let m = xterm_modifier_param(&event.modifiers);
        return format!("\x1b[1;{m}{letter}").into_bytes();
    }
    // xterm-style CSI ~ parameterized encoding for PageUp, PageDown, Insert, Delete
    // when any modifier is held. Format: `ESC [ <num> ; <mods> ~` per xterm ctlseqs.
    if let Some(num) = match event.code {
        KeyCode::PageUp => Some(5),
        KeyCode::PageDown => Some(6),
        KeyCode::Insert => Some(2),
        KeyCode::Delete => Some(3),
        _ => None,
    } {
        let m = xterm_modifier_param(&event.modifiers);
        return format!("\x1b[{num};{m}~").into_bytes();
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
        assert_eq!(encode(&KeyEvent::char('a'), false), b"a".to_vec());
        assert_eq!(
            encode(&KeyEvent::char('あ'), false),
            "あ".as_bytes().to_vec()
        );
    }

    #[test]
    fn enter_encodes_as_cr() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Enter), false),
            b"\r".to_vec()
        );
    }

    #[test]
    fn backspace_encodes_as_del() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Backspace), false),
            b"\x7f".to_vec()
        );
    }

    #[test]
    fn tab_encodes_as_ht() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Tab), false),
            b"\t".to_vec()
        );
    }

    #[test]
    fn escape_encodes_as_esc() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Escape), false),
            b"\x1b".to_vec()
        );
    }

    #[test]
    fn arrow_keys_encode_as_csi_sequences() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Up), false),
            b"\x1b[A".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Down), false),
            b"\x1b[B".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Right), false),
            b"\x1b[C".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Left), false),
            b"\x1b[D".to_vec()
        );
    }

    #[test]
    fn home_end_encode_as_csi_h_and_f() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Home), false),
            b"\x1b[H".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::End), false),
            b"\x1b[F".to_vec()
        );
    }

    #[test]
    fn page_up_down_encode_as_csi_5_and_6_tilde() {
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::PageUp), false),
            b"\x1b[5~".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::PageDown), false),
            b"\x1b[6~".to_vec()
        );
    }

    #[test]
    fn ctrl_lowercase_letter_encodes_as_c0_control() {
        let ev = KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x03".to_vec());
    }

    #[test]
    fn ctrl_uppercase_letter_also_encodes_as_c0() {
        let ev = KeyEvent::char('C').with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x03".to_vec());
    }

    #[test]
    fn alt_char_prepends_escape() {
        let ev = KeyEvent::char('a').with_modifiers(Modifiers {
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1ba".to_vec());
    }

    #[test]
    fn ctrl_alt_char_prepends_escape_to_c0() {
        let ev = KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b\x03".to_vec());
    }

    #[test]
    fn shift_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\n".to_vec());
    }

    #[test]
    fn ctrl_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\n".to_vec());
    }

    #[test]
    fn ctrl_shift_enter_encodes_as_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\n".to_vec());
    }

    #[test]
    fn alt_enter_still_prepends_escape_to_cr() {
        // Alt-only (no shift/ctrl) keeps the existing behaviour: ESC + \r.
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b\r".to_vec());
    }

    #[test]
    fn alt_shift_enter_prepends_escape_to_lf() {
        let ev = KeyEvent::special(KeyCode::Enter).with_modifiers(Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b\n".to_vec());
    }

    #[test]
    fn app_cursor_mode_bare_arrows_encode_as_ss3() {
        // DECCKM `?1h`: bare arrow keys become SS3 (`\EO<letter>`).
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Up), true),
            b"\x1bOA".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Down), true),
            b"\x1bOB".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Right), true),
            b"\x1bOC".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Left), true),
            b"\x1bOD".to_vec()
        );
    }

    #[test]
    fn app_cursor_mode_off_arrows_stay_csi() {
        // Regression guard: with app mode false, arrows are back to CSI.
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Up), false),
            b"\x1b[A".to_vec()
        );
    }

    #[test]
    fn app_cursor_mode_does_not_affect_modified_arrows() {
        // Ctrl+Up in app mode still uses the xterm parameterized CSI form,
        // matching xterm/kitty convention that modifier keys are not
        // affected by DECCKM. Ctrl-modifier code is 5, so Ctrl+Up →
        // `\x1b[1;5A`.
        let ev = KeyEvent::special(KeyCode::Up).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, true), b"\x1b[1;5A".to_vec());
    }

    #[test]
    fn ctrl_arrow_encodes_as_xterm_csi_5() {
        // Ctrl+Left/Right — the load-bearing case for PSReadLine /
        // readline word-navigation (backward-word / forward-word). Bare
        // Left is `\x1b[D`; Ctrl+Left must be `\x1b[1;5D` so shells route
        // it to word movement rather than plain cursor movement.
        let ev = KeyEvent::special(KeyCode::Left).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;5D".to_vec());
        let ev = KeyEvent::special(KeyCode::Right).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;5C".to_vec());
    }

    #[test]
    fn shift_arrow_encodes_as_xterm_csi_2() {
        let ev = KeyEvent::special(KeyCode::Left).with_modifiers(Modifiers {
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;2D".to_vec());
    }

    #[test]
    fn alt_arrow_encodes_as_xterm_csi_3() {
        // Alt+arrow is intercepted by noriba's shortcut layer at runtime
        // (terminal navigation), so this encoding is defence-in-depth for
        // paths that bypass the shortcut layer (e.g. tests). Still worth
        // pinning to the xterm form rather than the legacy ESC-prefix
        // meta-escape encoding.
        let ev = KeyEvent::special(KeyCode::Right).with_modifiers(Modifiers {
            alt: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;3C".to_vec());
    }

    #[test]
    fn ctrl_home_end_encode_as_xterm_csi_5() {
        let ev = KeyEvent::special(KeyCode::Home).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;5H".to_vec());
        let ev = KeyEvent::special(KeyCode::End).with_modifiers(Modifiers {
            ctrl: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[1;5F".to_vec());
    }

    #[test]
    fn shift_page_up_down_encode_as_xterm_csi_2_tilde() {
        let ev = KeyEvent::special(KeyCode::PageUp).with_modifiers(Modifiers {
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[5;2~".to_vec());
        let ev = KeyEvent::special(KeyCode::PageDown).with_modifiers(Modifiers {
            shift: true,
            ..Default::default()
        });
        assert_eq!(encode(&ev, false), b"\x1b[6;2~".to_vec());
    }

    #[test]
    fn app_cursor_mode_does_not_affect_non_arrow_keys() {
        // Home/End/Enter/etc. are not "cursor keys" per DECCKM, so app
        // mode should not touch them.
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Home), true),
            b"\x1b[H".to_vec()
        );
        assert_eq!(
            encode(&KeyEvent::special(KeyCode::Enter), true),
            b"\r".to_vec()
        );
    }
}
