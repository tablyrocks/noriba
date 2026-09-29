//! NSEvent → OS-neutral `(VK, MOD_*)` translation (D13) and the pointer
//! conversions the `TerminalView` adapter feeds `InputRouter` with.
//!
//! CRITICAL (mac.0 spike-05, undocumented by Apple, found in winit's
//! source): conforming to `NSTextInputClient` alone fires nothing. The
//! view MUST override `keyDown:` and forward the event to
//! `-interpretKeyEvents:` so AppKit routes it to `insertText:` /
//! `setMarkedText:` / `doCommandBySelector:` (spec §4.2 step 4).

use noriba_config::OptionAsMeta;
use objc2_app_kit::NSEventModifierFlags;

/// Win32 virtual-key code of a key-down, from its AppKit `keyCode` (kVK)
/// and `charactersIgnoringModifiers`, plus its `MOD_*` bits (D13, spec
/// §4.2). `None` for keys no router consumer knows; those still reach
/// `interpretKeyEvents:`.
///
/// Resolution order:
/// 1. Non-character keys (Return, Tab, Space, Delete, arrows, F1–F12, …)
///    by kVK — their `characters` are control / private-use code points.
/// 2. The layout's character: an ASCII letter or digit is its own VK
///    (uppercased), US punctuation maps to the `VK_OEM_*` Win32 reports
///    for it. Letters follow the layout, so `Ctrl+Shift+T` is the key
///    that types "T" on Dvorak / AZERTY too.
/// 3. The key's ANSI position, for characters step 2 does not know: a
///    shifted digit (`charactersIgnoringModifiers` keeps Shift, so US
///    Shift+1 reads "!"), AZERTY's unshifted top row, non-Latin layouts
///    — matching the positional digit / letter VKs Win32 reports there.
///
/// Control, Shift, Option and Command map to modifier bits (`ns_modifiers_to_mods`).
pub fn translate_key_down(
    key_code: u16,
    chars_ignoring_modifiers: Option<&str>,
    flags: NSEventModifierFlags,
) -> Option<(u32, u32)> {
    let vk = special_key_vk(key_code)
        .or_else(|| chars_ignoring_modifiers.and_then(char_vk))
        .or_else(|| ansi_position_vk(key_code))?;
    Some((vk, ns_modifiers_to_mods(flags)))
}

/// kVK → VK for keys that do not produce a printable character.
fn special_key_vk(key_code: u16) -> Option<u32> {
    Some(match key_code {
        0x24 | 0x4C => 0x0D, // Return, keypad Enter → VK_RETURN
        0x30 => 0x09,        // Tab → VK_TAB
        0x31 => 0x20,        // Space → VK_SPACE
        0x33 => 0x08,        // Delete (backspace) → VK_BACK
        0x35 => 0x1B,        // Escape → VK_ESCAPE
        0x72 => 0x2D,        // Help (Insert on PC keyboards) → VK_INSERT
        0x75 => 0x2E,        // ForwardDelete → VK_DELETE
        0x74 => 0x21,        // PageUp → VK_PRIOR
        0x79 => 0x22,        // PageDown → VK_NEXT
        0x77 => 0x23,        // End → VK_END
        0x73 => 0x24,        // Home → VK_HOME
        0x7B => 0x25,        // LeftArrow → VK_LEFT
        0x7E => 0x26,        // UpArrow → VK_UP
        0x7C => 0x27,        // RightArrow → VK_RIGHT
        0x7D => 0x28,        // DownArrow → VK_DOWN
        0x7A => 0x70,        // F1
        0x78 => 0x71,        // F2
        0x63 => 0x72,        // F3
        0x76 => 0x73,        // F4
        0x60 => 0x74,        // F5
        0x61 => 0x75,        // F6
        0x62 => 0x76,        // F7
        0x64 => 0x77,        // F8
        0x65 => 0x78,        // F9
        0x6D => 0x79,        // F10
        0x67 => 0x7A,        // F11
        0x6F => 0x7B,        // F12
        _ => return None,
    })
}

/// A single-character `charactersIgnoringModifiers` → VK: ASCII letters
/// and digits are their own VK, US punctuation the `VK_OEM_*` code.
fn char_vk(chars: &str) -> Option<u32> {
    let mut it = chars.chars();
    let ch = it.next()?;
    if it.next().is_some() {
        return None;
    }
    if ch.is_ascii_alphanumeric() {
        return Some(ch.to_ascii_uppercase() as u32);
    }
    Some(match ch {
        ';' => 0xBA,  // VK_OEM_1
        '=' => 0xBB,  // VK_OEM_PLUS
        ',' => 0xBC,  // VK_OEM_COMMA
        '-' => 0xBD,  // VK_OEM_MINUS
        '.' => 0xBE,  // VK_OEM_PERIOD
        '/' => 0xBF,  // VK_OEM_2
        '`' => 0xC0,  // VK_OEM_3
        '[' => 0xDB,  // VK_OEM_4
        '\\' => 0xDC, // VK_OEM_5
        ']' => 0xDD,  // VK_OEM_6
        '\'' => 0xDE, // VK_OEM_7
        _ => return None,
    })
}

/// kVK_ANSI_* letter / digit key → the VK of the character it carries
/// on the ANSI (US) layout.
fn ansi_position_vk(key_code: u16) -> Option<u32> {
    let ch = match key_code {
        0x00 => 'A',
        0x01 => 'S',
        0x02 => 'D',
        0x03 => 'F',
        0x04 => 'H',
        0x05 => 'G',
        0x06 => 'Z',
        0x07 => 'X',
        0x08 => 'C',
        0x09 => 'V',
        0x0B => 'B',
        0x0C => 'Q',
        0x0D => 'W',
        0x0E => 'E',
        0x0F => 'R',
        0x10 => 'Y',
        0x11 => 'T',
        0x12 => '1',
        0x13 => '2',
        0x14 => '3',
        0x15 => '4',
        0x16 => '6',
        0x17 => '5',
        0x19 => '9',
        0x1A => '7',
        0x1C => '8',
        0x1D => '0',
        0x1F => 'O',
        0x20 => 'U',
        0x22 => 'I',
        0x23 => 'P',
        0x25 => 'L',
        0x26 => 'J',
        0x28 => 'K',
        0x2D => 'N',
        0x2E => 'M',
        _ => return None,
    };
    Some(ch as u32)
}

/// The control character a `Ctrl+<char>` keydown stands for (spec §4.2):
/// `charactersIgnoringModifiers` in ASCII `@A-Z[\]^_` (letters in either
/// case) → `0x00..=0x1F`, with NUL dropped. `interpretKeyEvents:` never
/// inserts these, so the adapter hands them to `InputRouter::on_scalar`
/// itself — the WM_CHAR Windows gets from `TranslateMessage`.
pub fn ctrl_control_char(chars_ignoring_modifiers: Option<&str>, mods: u32) -> Option<char> {
    if mods & MOD_CTRL == 0 {
        return None;
    }
    let mut it = chars_ignoring_modifiers?.chars();
    let ch = it.next()?.to_ascii_uppercase();
    if it.next().is_some() || !('@'..='_').contains(&ch) {
        return None;
    }
    let code = (ch as u8) & 0x1F;
    (code != 0).then_some(char::from(code))
}

pub use crate::dispatch::MouseButton;

pub const MOD_CTRL: u32 = 1;
pub const MOD_ALT: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
/// Command (v0.5.0-mac.4, spec §1-1).
pub const MOD_CMD: u32 = 8;

/// AppKit modifier flags → `MOD_*` bits (D13, revised for mac.4 §1-1).
/// Control, Shift, Option and Command map. Whether an Option key acts as
/// Meta is decided per key by `option_meta_applies`; a non-Meta Option has
/// its `MOD_ALT` stripped by `MacHost::key_down`.
pub fn ns_modifiers_to_mods(flags: NSEventModifierFlags) -> u32 {
    let mut mods = 0;
    if flags.contains(NSEventModifierFlags::Control) {
        mods |= MOD_CTRL;
    }
    if flags.contains(NSEventModifierFlags::Shift) {
        mods |= MOD_SHIFT;
    }
    if flags.contains(NSEventModifierFlags::Option) {
        mods |= MOD_ALT;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        mods |= MOD_CMD;
    }
    mods
}

/// `NX_DEVICELALTKEYMASK` (IOKit `IOLLEvent.h`): the left Option key's
/// device-dependent bit in `NSEvent.modifierFlags`.
pub const NX_DEVICELALTKEYMASK: usize = 0x20;
/// `NX_DEVICERALTKEYMASK`: the right Option key's device-dependent bit.
pub const NX_DEVICERALTKEYMASK: usize = 0x40;

/// Whether the Option key held in `modifier_flags` (raw
/// `NSEvent.modifierFlags`) acts as Meta under `setting` (spec §1-4).
/// `Left` needs the left key's device bit; `Both` any Option; `Off` never.
pub fn option_meta_applies(modifier_flags: usize, setting: OptionAsMeta) -> bool {
    if modifier_flags & NSEventModifierFlags::Option.0 == 0 {
        return false;
    }
    match setting {
        OptionAsMeta::Off => false,
        OptionAsMeta::Left => modifier_flags & NX_DEVICELALTKEYMASK != 0,
        OptionAsMeta::Both => true,
    }
}

/// Keys whose Option combination is character input on its own and is
/// never treated as Meta: the JIS ¥ key (`kVK_JIS_Yen`), whose `Option+¥`
/// types `\` (Q4 — JIS internal keyboards have no right Option key).
pub fn meta_exempt_key(key_code: u16) -> bool {
    key_code == 0x5D
}

/// `charactersIgnoringModifiers` when it is exactly one scalar: the
/// character a Meta key sends after `ESC`.
pub fn single_scalar(chars: Option<&str>) -> Option<char> {
    let mut it = chars?.chars();
    let ch = it.next()?;
    it.next().is_none().then_some(ch)
}

pub const MB_LEFT: u32 = 1;
pub const MB_MIDDLE: u32 = 2;
pub const MB_RIGHT: u32 = 4;

/// `NSEvent.pressedMouseButtons` (bit 0 = left, 1 = right, 2 = middle,
/// higher bits = extra buttons) → `MB_*` bits. Extra buttons are dropped
/// (only the left button is wired, Windows parity).
pub fn pressed_buttons_to_mask(pressed: usize) -> u32 {
    let mut mask = 0;
    if pressed & (1 << 0) != 0 {
        mask |= MB_LEFT;
    }
    if pressed & (1 << 1) != 0 {
        mask |= MB_RIGHT;
    }
    if pressed & (1 << 2) != 0 {
        mask |= MB_MIDDLE;
    }
    mask
}

/// `WHEEL_DELTA`: raw units per wheel notch, the unit `InputRouter::on_wheel`
/// accumulates.
const WHEEL_DELTA: f64 = 120.0;

/// A `scrollWheel:` delta (AppKit sign: positive = scroll up) → raw
/// `WHEEL_DELTA` units (spec §4.1).
///
/// - Line-based deltas (`hasPreciseScrollingDeltas == NO`, a notched
///   mouse wheel) are lines: `delta_y × 120`.
/// - Precise deltas (trackpad / Magic Mouse) are DIPs:
///   `delta_y / cell_height_dip × 120 / scroll_lines`, so one notch of
///   `scroll_lines` lines costs `cell_height_dip × scroll_lines` DIP of
///   travel and the scrollback follows the finger. The sub-unit fraction
///   is kept in `carry` (dropped on a direction reversal, as
///   `wheel::accumulate_wheel` does) so slow gestures are not truncated
///   to zero.
///
/// Zero / non-finite metrics clamp to 1 and a non-finite delta yields 0,
/// so a bogus event can never poison `carry`.
pub fn wheel_delta_to_raw(
    delta_y: f64,
    precise: bool,
    cell_height_dip: f32,
    scroll_lines: u32,
    carry: &mut f64,
) -> i32 {
    if !delta_y.is_finite() {
        return 0;
    }
    if !precise {
        *carry = 0.0;
        return (delta_y * WHEEL_DELTA).round() as i32;
    }
    let cell_h = f64::from(cell_height_dip);
    let cell_h = if cell_h.is_finite() && cell_h >= 1.0 {
        cell_h
    } else {
        1.0
    };
    let lines = f64::from(scroll_lines.max(1));
    if (*carry > 0.0 && delta_y < 0.0) || (*carry < 0.0 && delta_y > 0.0) {
        *carry = 0.0;
    }
    let units = *carry + delta_y / cell_h * WHEEL_DELTA / lines;
    let raw = units.trunc();
    *carry = units - raw;
    raw as i32
}
