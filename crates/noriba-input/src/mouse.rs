//! SGR mouse encoding (`?1006` mode). Pure Rust, no OS dependencies —
//! the GUI hands us cell coordinates + modifier state and gets back the
//! raw bytes to write into the PTY. Only SGR encoding is implemented;
//! X10/UTF-8 encodings are non-goals (see spec §2).

/// Modifier state at the time of the mouse event. Booleans keep the
/// call site self-documenting (a caller reading
/// `MouseModifiers { shift: true, .. }` doesn't need to remember which
/// bit is which).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseModifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Which button (or wheel direction) fired the event. `WheelUp` /
/// `WheelDown` are folded into the same enum as the physical buttons
/// because SGR encodes them into the same button-code slot with
/// numbers 64/65.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

/// What happened to the button. `Move` is only meaningful when a
/// physical button is held (xterm's ButtonEvent tracking mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

/// Encode a mouse event as SGR (`?1006`) bytes for the PTY. `col` and
/// `row` are **1-based** cell coordinates (leftmost column is `1`,
/// topmost row is `1`) — the wire protocol demands 1-based even though
/// noriba's internal grid coordinates are 0-based.
///
/// Output shape: `\x1b[<Cb;Cx;CyM` for a press/move, `\x1b[<Cb;Cx;Cym`
/// for a release (note the lowercase `m`). The button code `Cb` is
/// composed as `base + modifier_bits + motion_bit` where:
///
///  - `base` is 0/1/2 for Left/Middle/Right and 64/65 for wheel
///  - `modifier_bits` is `4 * shift + 8 * alt + 16 * ctrl`
///  - `motion_bit` is 32 when `action == Move` (drag-in-progress)
pub fn encode_mouse_event(
    button: MouseButton,
    action: MouseAction,
    col: u16,
    row: u16,
    mods: MouseModifiers,
) -> Vec<u8> {
    let base: u16 = match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::WheelUp => 64,
        MouseButton::WheelDown => 65,
    };
    let mod_bits = (mods.shift as u16) * 4 + (mods.alt as u16) * 8 + (mods.ctrl as u16) * 16;
    let motion_bit = if matches!(action, MouseAction::Move) {
        32
    } else {
        0
    };
    let cb = base + mod_bits + motion_bit;
    let terminator = if matches!(action, MouseAction::Release) {
        'm'
    } else {
        'M'
    };
    // 1-based coordinates clamp to a minimum of 1 to guard against off-by-one
    // callers; the terminal grid clamps the maximum already.
    let cx = col.max(1);
    let cy = row.max(1);
    format!("\x1b[<{cb};{cx};{cy}{terminator}").into_bytes()
}

/// Convenience for wheel-notch events. Wheel is modelled as a `Press`
/// (release is not meaningful for a wheel notch in the SGR encoding).
pub fn encode_wheel(button: MouseButton, col: u16, row: u16, mods: MouseModifiers) -> Vec<u8> {
    debug_assert!(
        matches!(button, MouseButton::WheelUp | MouseButton::WheelDown),
        "encode_wheel called with non-wheel button {button:?}",
    );
    encode_mouse_event(button, MouseAction::Press, col, row, mods)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(v: &[u8]) -> &str {
        std::str::from_utf8(v).unwrap()
    }

    #[test]
    fn left_press_at_col3_row2_no_mods_produces_sgr_press() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            3,
            2,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;3;2M");
    }

    #[test]
    fn left_release_uses_lowercase_m_terminator() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Release,
            3,
            2,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;3;2m");
    }

    #[test]
    fn shift_ctrl_alt_bits_or_into_button_code() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            1,
            1,
            MouseModifiers {
                shift: true,
                alt: true,
                ctrl: true,
            },
        );
        // 0 + 4 (shift) + 8 (alt) + 16 (ctrl) = 28
        assert_eq!(bytes(&out), "\x1b[<28;1;1M");
    }

    #[test]
    fn motion_ors_bit_32_into_button_code() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Move,
            5,
            4,
            MouseModifiers::default(),
        );
        // 0 + 32 (motion) = 32
        assert_eq!(bytes(&out), "\x1b[<32;5;4M");
    }

    #[test]
    fn wheel_up_encodes_button_64() {
        let out = encode_wheel(MouseButton::WheelUp, 10, 5, MouseModifiers::default());
        assert_eq!(bytes(&out), "\x1b[<64;10;5M");
    }

    #[test]
    fn wheel_down_encodes_button_65() {
        let out = encode_wheel(MouseButton::WheelDown, 10, 5, MouseModifiers::default());
        assert_eq!(bytes(&out), "\x1b[<65;10;5M");
    }

    #[test]
    fn zero_col_row_clamped_to_one_based_min() {
        let out = encode_mouse_event(
            MouseButton::Left,
            MouseAction::Press,
            0,
            0,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&out), "\x1b[<0;1;1M");
    }

    #[test]
    fn middle_and_right_button_codes() {
        let m = encode_mouse_event(
            MouseButton::Middle,
            MouseAction::Press,
            1,
            1,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&m), "\x1b[<1;1;1M");
        let r = encode_mouse_event(
            MouseButton::Right,
            MouseAction::Press,
            1,
            1,
            MouseModifiers::default(),
        );
        assert_eq!(bytes(&r), "\x1b[<2;1;1M");
    }
}
