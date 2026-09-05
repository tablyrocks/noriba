use noriba_input::{KeyCode, KeyEvent, Modifiers};

pub fn vk_to_key_event(vk: u32, mods: u32) -> Option<KeyEvent> {
    let code = match vk {
        0x08 => KeyCode::Backspace,
        0x09 => KeyCode::Tab,
        0x0d => KeyCode::Enter,
        0x1b => KeyCode::Escape,
        0x21 => KeyCode::PageUp,
        0x22 => KeyCode::PageDown,
        0x23 => KeyCode::End,
        0x24 => KeyCode::Home,
        0x25 => KeyCode::Left,
        0x26 => KeyCode::Up,
        0x27 => KeyCode::Right,
        0x28 => KeyCode::Down,
        0x2d => KeyCode::Insert,
        0x2e => KeyCode::Delete,
        0x70..=0x7b => KeyCode::F((vk - 0x70 + 1) as u8),
        _ => return None,
    };
    Some(KeyEvent::special(code).with_modifiers(mods_from_bits(mods)))
}

pub fn char_to_key_event(ch: char, _mods: u32) -> Option<KeyEvent> {
    // NUL and the control chars that WM_KEYDOWN already surfaces as
    // KeyCode::Backspace/Tab/Enter/Escape (plus DEL) are dropped here so we
    // don't send them twice. Everything else - including Ctrl+letter control
    // bytes like ETX (0x03) - is forwarded as a `Char` so the PTY receives it.
    if matches!(ch as u32, 0x00 | 0x08 | 0x09 | 0x0a | 0x0d | 0x1b | 0x7f) {
        return None;
    }
    Some(KeyEvent::char(ch))
}

fn mods_from_bits(mods: u32) -> Modifiers {
    Modifiers {
        ctrl: mods & 1 != 0,
        alt: mods & 2 != 0,
        shift: mods & 4 != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_input::{KeyCode, Modifiers};

    const VK_UP: u32 = 0x26;
    const VK_LEFT: u32 = 0x25;
    const VK_HOME: u32 = 0x24;

    #[test]
    fn arrow_up_maps_to_up() {
        let ev = vk_to_key_event(VK_UP, 0).unwrap();
        assert_eq!(ev.code, KeyCode::Up);
    }

    #[test]
    fn arrow_left_maps_to_left() {
        let ev = vk_to_key_event(VK_LEFT, 0).unwrap();
        assert_eq!(ev.code, KeyCode::Left);
    }

    #[test]
    fn home_maps_to_home() {
        let ev = vk_to_key_event(VK_HOME, 0).unwrap();
        assert_eq!(ev.code, KeyCode::Home);
    }

    #[test]
    fn ctrl_flag_is_propagated() {
        let ev = vk_to_key_event(VK_UP, 1).unwrap();
        assert_eq!(
            ev.modifiers,
            Modifiers {
                ctrl: true,
                alt: false,
                shift: false
            }
        );
    }

    #[test]
    fn char_maps_to_char_key() {
        let ev = char_to_key_event('a', 0).unwrap();
        assert_eq!(ev.code, KeyCode::Char('a'));
    }

    #[test]
    fn null_or_control_char_is_rejected_since_wm_keydown_covers_them() {
        assert!(char_to_key_event('\u{00}', 0).is_none());
        assert!(char_to_key_event('\u{08}', 0).is_none()); // BS handled via VK
        assert!(char_to_key_event('\u{09}', 0).is_none()); // Tab handled via VK
        assert!(char_to_key_event('\u{0d}', 0).is_none()); // Enter handled via VK
        assert!(char_to_key_event('\u{1b}', 0).is_none()); // Escape handled via VK
    }

    #[test]
    fn ctrl_letter_control_chars_pass_through_so_pty_sees_them() {
        // Ctrl+C arrives via WM_CHAR as ETX (0x03) - it must reach the PTY.
        let ev = char_to_key_event('\u{03}', 0).unwrap();
        assert_eq!(ev.code, KeyCode::Char('\u{03}'));
    }

    #[test]
    fn astral_scalar_survives_after_surrogate_decoding() {
        // 😊 (U+1F60A) is what a WM_CHAR surrogate pair combines to; once
        // decoded, it must not be dropped by the control-char filter.
        let ev = char_to_key_event('😊', 0).unwrap();
        assert_eq!(ev.code, KeyCode::Char('😊'));
    }
}
