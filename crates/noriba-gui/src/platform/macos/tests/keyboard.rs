//! Keyboard adapter: `translate_key_down`, control characters and
//! `MacHost::key_down` routing (spec §4.2, mac.4 §1-3).

use objc2_app_kit::NSEventModifierFlags;

use super::{outgoing, seeded_host};
use crate::app::KeyRouted;
use crate::platform::macos::event_loop::{KeyDownInput, PendingInput, key_down_input};
use crate::platform::macos::input::{
    MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, ctrl_control_char, translate_key_down,
};

const NO_FLAGS: NSEventModifierFlags = NSEventModifierFlags::empty();

fn vk_of(key_code: u16, chars: &str) -> Option<u32> {
    translate_key_down(key_code, Some(chars), NO_FLAGS).map(|(vk, _)| vk)
}

#[test]
fn translate_key_down_letters_follow_the_layout_character() {
    // US: kVK_ANSI_T produces "t".
    assert_eq!(vk_of(0x11, "t"), Some(0x54));
    // Dvorak: the physical ANSI "K" key produces "t" → still VK_T.
    assert_eq!(vk_of(0x28, "t"), Some(0x54));
    // AZERTY: the physical ANSI "Q" key produces "a" → VK_A.
    assert_eq!(vk_of(0x0C, "a"), Some(0x41));
    // Shift keeps `charactersIgnoringModifiers` uppercase; same VK.
    assert_eq!(
        translate_key_down(0x11, Some("T"), NSEventModifierFlags::Shift),
        Some((0x54, MOD_SHIFT))
    );
    // A non-Latin layout (Cyrillic "е" on the ANSI "T" key) falls back to
    // the key's ANSI position, like Win32 VKs on a Russian layout.
    assert_eq!(vk_of(0x11, "е"), Some(0x54));
}

#[test]
fn translate_key_down_digits_survive_shift_and_azerty() {
    assert_eq!(vk_of(0x12, "1"), Some(0x31));
    assert_eq!(vk_of(0x1D, "0"), Some(0x30));
    // US Shift+1 reports "!" — the digit comes from the key position so
    // Ctrl+Shift+1..9 still selects a terminal.
    assert_eq!(
        translate_key_down(
            0x12,
            Some("!"),
            NSEventModifierFlags::Control | NSEventModifierFlags::Shift
        ),
        Some((0x31, MOD_CTRL | MOD_SHIFT))
    );
    // AZERTY's unshifted top row is "&", still VK_1 (Win32 parity).
    assert_eq!(vk_of(0x12, "&"), Some(0x31));
}

#[test]
fn translate_key_down_maps_non_character_keys_by_key_code() {
    let table: &[(u16, u32)] = &[
        (0x24, 0x0D), // Return
        (0x4C, 0x0D), // keypad Enter
        (0x30, 0x09), // Tab
        (0x31, 0x20), // Space
        (0x33, 0x08), // Delete (backspace)
        (0x75, 0x2E), // ForwardDelete
        (0x35, 0x1B), // Escape
        (0x7B, 0x25), // Left
        (0x7E, 0x26), // Up
        (0x7C, 0x27), // Right
        (0x7D, 0x28), // Down
        (0x73, 0x24), // Home
        (0x77, 0x23), // End
        (0x74, 0x21), // PageUp
        (0x79, 0x22), // PageDown
        (0x7A, 0x70), // F1
        (0x78, 0x71), // F2
        (0x63, 0x72), // F3
        (0x76, 0x73), // F4
        (0x60, 0x74), // F5
        (0x61, 0x75), // F6
        (0x62, 0x76), // F7
        (0x64, 0x77), // F8
        (0x65, 0x78), // F9
        (0x6D, 0x79), // F10
        (0x67, 0x7A), // F11
        (0x6F, 0x7B), // F12
    ];
    for &(key_code, vk) in table {
        // The characters AppKit reports for these keys (private-use
        // function-key code points, "\r", ...) never override the table.
        assert_eq!(
            translate_key_down(key_code, Some("\u{F700}"), NO_FLAGS),
            Some((vk, 0)),
            "kVK 0x{key_code:02X}"
        );
        assert_eq!(translate_key_down(key_code, None, NO_FLAGS), Some((vk, 0)));
    }
}

#[test]
fn translate_key_down_modifiers_follow_d13() {
    assert_eq!(
        translate_key_down(
            0x7B,
            None,
            NSEventModifierFlags::Control | NSEventModifierFlags::Shift
        ),
        Some((0x25, MOD_CTRL | MOD_SHIFT))
    );
    // Option sets MOD_ALT (mac.4 §1-4).
    assert_eq!(
        translate_key_down(0x11, Some("t"), NSEventModifierFlags::Option),
        Some((0x54, MOD_ALT))
    );
    // mac.4 §1-1: Command sets MOD_CMD.
    assert_eq!(
        translate_key_down(0x11, Some("t"), NSEventModifierFlags::Command),
        Some((0x54, MOD_CMD))
    );
    // Ctrl+, opens Terminal Settings: "," → VK_OEM_COMMA.
    assert_eq!(
        translate_key_down(0x2B, Some(","), NSEventModifierFlags::Control),
        Some((0xBC, MOD_CTRL))
    );
}

#[test]
fn translate_key_down_unknown_keys_are_none() {
    // ISO section key with a character outside the tables.
    assert_eq!(translate_key_down(0x0A, Some("§"), NO_FLAGS), None);
    assert_eq!(translate_key_down(0x0A, None, NO_FLAGS), None);
}

#[test]
fn ctrl_letter_synthesizes_a_control_character() {
    assert_eq!(ctrl_control_char(Some("c"), MOD_CTRL), Some('\u{3}'));
    assert_eq!(
        ctrl_control_char(Some("C"), MOD_CTRL | MOD_SHIFT),
        Some('\u{3}')
    );
    assert_eq!(ctrl_control_char(Some("d"), MOD_CTRL), Some('\u{4}'));
    assert_eq!(ctrl_control_char(Some("["), MOD_CTRL), Some('\u{1b}'));
    assert_eq!(ctrl_control_char(Some("\\"), MOD_CTRL), Some('\u{1c}'));
    assert_eq!(ctrl_control_char(Some("_"), MOD_CTRL), Some('\u{1f}'));
    // NUL (Ctrl+@) is dropped.
    assert_eq!(ctrl_control_char(Some("@"), MOD_CTRL), None);
    // Outside `@A-Z[\]^_`, without Ctrl, or no characters: nothing.
    assert_eq!(ctrl_control_char(Some("1"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(Some("é"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(Some("c"), 0), None);
    assert_eq!(ctrl_control_char(Some("c"), MOD_SHIFT), None);
    assert_eq!(ctrl_control_char(Some("cd"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(None, MOD_CTRL), None);
}

#[test]
fn mac_host_key_down_routes_special_keys_and_ctrl_chars() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    let enter = KeyDownInput {
        vk: Some(0x0D),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(enter), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\r");

    // Ctrl+C: not a shortcut → the synthesized ETX reaches the PTY.
    let ctrl_c = KeyDownInput {
        vk: Some(0x43),
        mods: MOD_CTRL,
        ctrl_char: Some('\u{3}'),
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(ctrl_c), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\r\x03");

    // A plain letter is left to `interpretKeyEvents:`.
    let letter = KeyDownInput {
        vk: Some(0x41),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(letter), KeyRouted::NotConsumed);
    assert_eq!(outgoing(&fake), b"\r\x03");
}

#[test]
fn key_down_ctrl_underscore_reaches_the_pty_as_unit_separator() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // US Ctrl+Shift+- : charactersIgnoringModifiers is "_", and no VK is
    // derivable for kVK_ANSI_Minus + "_".
    let input = key_down_input(
        0x1B,
        Some("_"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .expect("Ctrl+_ must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    // Ctrl+^ where the layout types "^" unshifted (German: the ISO key,
    // no VK) → RS.
    let input = key_down_input(0x0A, Some("^"), NSEventModifierFlags::Control)
        .expect("Ctrl+^ must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x1f\x1e");
    // mac.4 Q3: Ctrl+Shift+6 is no longer SelectTerminalByIndex(6) on the
    // Mac scheme, so it sends RS like any other Ctrl+^.
    let input = key_down_input(
        0x16,
        Some("^"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .unwrap();
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x1f\x1e\x1e");
}

#[test]
fn key_down_ctrl_without_a_control_char_inserts_nothing() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Ctrl+1 (not a shortcut without Shift), Ctrl+-, and a Ctrl'd key no
    // table knows: Windows produces no WM_CHAR for any of them, so none
    // may fall through to `interpretKeyEvents:`.
    for (key_code, chars) in [(0x12, "1"), (0x1B, "-"), (0x0A, "§")] {
        let input = key_down_input(key_code, Some(chars), NSEventModifierFlags::Control)
            .unwrap_or_else(|| panic!("Ctrl+{chars} must not reach interpretKeyEvents:"));
        assert_eq!(host.key_down(input), KeyRouted::Consumed, "Ctrl+{chars}");
    }
    assert!(outgoing(&fake).is_empty());
    // Without Ctrl an unknown key still goes to `interpretKeyEvents:`.
    assert_eq!(key_down_input(0x0A, Some("§"), NO_FLAGS), None);
    // A plain letter is still left to the character path.
    let letter = key_down_input(0x00, Some("a"), NO_FLAGS).unwrap();
    assert_eq!(host.key_down(letter), KeyRouted::NotConsumed);
}

#[test]
fn mac_host_ctrl_release_is_forwarded_as_vk_control() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    // Nothing to commit; must simply not panic.
    host.apply(PendingInput::KeyUp(0x11));
    host.apply(PendingInput::Key(KeyDownInput {
        vk: Some(0x0D),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    }));
}

#[test]
fn mac_host_cmd_shortcut_is_consumed_by_the_router() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    let input = key_down_input(0x2D, Some("n"), NSEventModifierFlags::Command)
        .expect("Cmd+N must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(
        host.app.modal_stack().last().map(|m| m.form.kind_name()),
        Some("NewProject")
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn mac_host_unbound_cmd_chords_are_left_to_appkit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // ⌘H (Hide), ⌃⌘F (Enter Full Screen: must not become ACK), ⌘Home,
    // ⌘M (Minimize) and ⌘Q (Quit).
    for (key_code, chars, flags) in [
        (0x04, "h", NSEventModifierFlags::Command),
        (
            0x03,
            "f",
            NSEventModifierFlags::Command | NSEventModifierFlags::Control,
        ),
        (0x73, "", NSEventModifierFlags::Command),
        (0x2E, "m", NSEventModifierFlags::Command),
        (0x0C, "q", NSEventModifierFlags::Command),
    ] {
        let input = key_down_input(key_code, Some(chars), flags).expect("routed");
        assert_eq!(host.key_down(input), KeyRouted::NotConsumed, "{chars:?}");
    }
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn mac_host_ctrl_shift_letter_reaches_the_pty() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Q3: Ctrl+Shift+T is DC4 on the Mac, not "new terminal".
    let input = key_down_input(
        0x11,
        Some("T"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .unwrap();
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x14");
    assert!(host.app.modal_stack().is_empty());
}

#[test]
fn mac_host_command_release_commits_a_project_cycle() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    host.app.test_state_mut().add_project("B".into());
    let snapshot = host.app.snapshot_project_ids();
    let down = key_down_input(0x7D, None, NSEventModifierFlags::Command).unwrap();
    assert_eq!(host.key_down(down), KeyRouted::Consumed);
    let target = host.app.state().active_project.unwrap();
    assert_ne!(target, snapshot[0], "Cmd+Down must preview another project");
    assert_eq!(host.app.snapshot_project_ids(), snapshot);
    host.apply(PendingInput::KeyUp(
        crate::shortcut::ShortcutScheme::Mac.primary_release_vk(),
    ));
    assert_eq!(host.app.snapshot_project_ids()[0], target);
}

#[test]
fn mac_host_cmd_v_during_marked_text_pastes_and_keeps_the_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Headless window: in-memory clipboard shared by `App::window()` clones.
    assert!(host.app.window().write_clipboard_text("pasted"));
    host.app.begin_composition();
    host.app.update_composition("かな".into(), vec![0, 0], 2);
    // kVK_ANSI_V with Command, as `performKeyEquivalent:` hands it over;
    // `keyDown:`'s "marked text → interpretKeyEvents:" skip is never reached.
    let input = key_down_input(0x09, Some("v"), NSEventModifierFlags::Command)
        .expect("Cmd+V must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    // Only the clipboard reaches the PTY — never the preedit.
    assert_eq!(outgoing(&fake), b"pasted");
    // The composition is not silently dropped: still marked for the IME.
    assert_eq!(
        host.app.composition().map(|c| c.text.as_str()),
        Some("かな")
    );
    assert_eq!(host.app.ime_marked_utf16_len(), Some(2));
}
