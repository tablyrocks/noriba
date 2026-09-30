//! Option as Meta (v0.5.0-mac.4 §1-4).

use std::sync::{Arc, Mutex};

use noriba_config::OptionAsMeta;
use objc2_app_kit::NSEventModifierFlags;

use super::{local_queue, outgoing};
use crate::app::{App, KeyRouted};
use crate::platform::macos::event_loop::{MacHost, MacInputHost, key_down_input};
use crate::platform::macos::input::{
    NX_DEVICELALTKEYMASK, NX_DEVICERALTKEYMASK, meta_exempt_key, option_meta_applies,
};
use crate::platform::macos::redraw::RedrawScheduler;

const OPT: usize = NSEventModifierFlags::Option.0;

fn opt_flags(device: usize) -> NSEventModifierFlags {
    NSEventModifierFlags(OPT | device)
}

#[test]
fn option_meta_applies_matrix() {
    let left = OPT | NX_DEVICELALTKEYMASK;
    let right = OPT | NX_DEVICERALTKEYMASK;
    let both = OPT | NX_DEVICELALTKEYMASK | NX_DEVICERALTKEYMASK;
    for flags in [left, right, both] {
        assert!(!option_meta_applies(flags, OptionAsMeta::Off), "{flags:#x}");
        assert!(option_meta_applies(flags, OptionAsMeta::Both), "{flags:#x}");
    }
    assert!(option_meta_applies(left, OptionAsMeta::Left));
    assert!(!option_meta_applies(right, OptionAsMeta::Left));
    assert!(option_meta_applies(both, OptionAsMeta::Left));
    // No Option at all, or a stale device bit without the Option flag.
    for setting in [OptionAsMeta::Off, OptionAsMeta::Left, OptionAsMeta::Both] {
        assert!(!option_meta_applies(0, setting));
        assert!(!option_meta_applies(NX_DEVICELALTKEYMASK, setting));
    }
}

#[test]
fn only_the_jis_yen_key_is_meta_exempt() {
    assert!(meta_exempt_key(0x5D));
    assert!(!meta_exempt_key(0x0B)); // B
    assert!(!meta_exempt_key(0x2A)); // ANSI backslash
}

fn seeded_host_with(setting: OptionAsMeta) -> Option<(MacHost, Arc<Mutex<noriba_pty::FakePty>>)> {
    let settings = noriba_config::settings::SettingsState {
        keyboard: noriba_config::KeyboardSettings {
            option_as_meta: setting,
        },
        ..Default::default()
    };
    let app = match App::new_test_app_with_settings(settings) {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "macos::tests::seeded_host_with",
                &format!("App::new_test_app_with_settings failed: {e:?}"),
            );
            return None;
        }
    };
    let mut host = MacHost::new(
        app,
        MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
    );
    let (_tid, fake) = host.app.test_seed_fake_session();
    Some((host, fake))
}

fn press(host: &mut MacHost, key_code: u16, chars: &str, flags: NSEventModifierFlags) -> KeyRouted {
    let input = key_down_input(key_code, Some(chars), flags).expect("Option keys are routed");
    host.key_down(input)
}

#[test]
fn left_option_letter_is_meta_by_default() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bb");
}

#[test]
fn right_option_letter_is_left_to_appkit_under_left() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn right_option_letter_is_meta_under_both_and_nothing_is_under_off() {
    let Some((mut both, fake_both)) = seeded_host_with(OptionAsMeta::Both) else {
        return;
    };
    assert_eq!(
        press(&mut both, 0x03, "f", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake_both), b"\x1bf");
    let Some((mut off, fake_off)) = seeded_host_with(OptionAsMeta::Off) else {
        return;
    };
    assert_eq!(
        press(&mut off, 0x0B, "b", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake_off).is_empty());
}

#[test]
fn option_arrows_are_word_motion_whatever_the_setting() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Off) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x7B, "", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(
        press(&mut host, 0x7C, "", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bb\x1bf");
}

#[test]
fn meta_backspace_sends_esc_del_and_non_meta_arrow_up_stays_plain() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // readline backward-kill-word.
    assert_eq!(
        press(&mut host, 0x33, "\u{7f}", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    // A non-Meta Option leaves special keys exactly as in mac.3.
    assert_eq!(
        press(&mut host, 0x7E, "", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1b\x7f\x1b[A");
}

#[test]
fn left_option_shift_letter_sends_esc_uppercase_and_right_option_shift_stays_with_appkit() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // `charactersIgnoringModifiers` keeps Shift, so ⌥⇧B reports "B".
    // Left Option is Meta → ESC + uppercase B (readline M-B), no Shift
    // modifier encoding on top.
    assert_eq!(
        press(
            &mut host,
            0x0B,
            "B",
            opt_flags(NX_DEVICELALTKEYMASK) | NSEventModifierFlags::Shift
        ),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bB");
    // Right Option under `left` is not Meta even with Shift: MOD_ALT is
    // stripped, the router leaves the letter alone, and `keyDown:` falls
    // through to `interpretKeyEvents:` (AppKit composes e.g. "ı").
    assert_eq!(
        press(
            &mut host,
            0x0B,
            "B",
            opt_flags(NX_DEVICERALTKEYMASK) | NSEventModifierFlags::Shift
        ),
        KeyRouted::NotConsumed
    );
    assert_eq!(outgoing(&fake), b"\x1bB", "nothing more reached the PTY");
}

#[test]
fn option_yen_is_never_meta() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Both) else {
        return;
    };
    // JIS Option+¥ types "\" through interpretKeyEvents: (Q4).
    assert_eq!(
        press(&mut host, 0x5D, "¥", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn left_option_letter_is_left_to_appkit_while_a_modal_is_open() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    // Left Option+E is the dead-key accent: `interpretKeyEvents:` must
    // compose it in the text field instead of the router inserting "e".
    assert_eq!(
        press(&mut host, 0x0E, "e", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    let typed = host.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some(""));
    assert!(outgoing(&fake).is_empty(), "the modal traps the key");
}

#[test]
fn left_option_f_and_period_are_meta_by_default() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // readline forward-word.
    assert_eq!(
        press(&mut host, 0x03, "f", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    // readline yank-last-arg: punctuation is Meta too.
    assert_eq!(
        press(&mut host, 0x2F, ".", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bf\x1b.");
}

#[test]
fn option_arrows_are_word_motion_under_left_and_both_for_either_option_key() {
    for setting in [OptionAsMeta::Left, OptionAsMeta::Both] {
        let Some((mut host, fake)) = seeded_host_with(setting) else {
            return;
        };
        for device in [NX_DEVICELALTKEYMASK, NX_DEVICERALTKEYMASK] {
            assert_eq!(
                press(&mut host, 0x7B, "", opt_flags(device)),
                KeyRouted::Consumed,
                "{setting:?} left arrow, device {device:#x}"
            );
            assert_eq!(
                press(&mut host, 0x7C, "", opt_flags(device)),
                KeyRouted::Consumed,
                "{setting:?} right arrow, device {device:#x}"
            );
        }
        assert_eq!(
            outgoing(&fake),
            b"\x1bb\x1bf\x1bb\x1bf",
            "{setting:?}: ESC b / ESC f for each Option key"
        );
    }
}

/// QA KEY-010: saving the Option-as-Meta panel applies to the very next
/// keystroke, without a restart.
#[test]
fn saving_the_option_panel_applies_to_the_next_keystroke() {
    use crate::state::modal::terminal_settings::BottomLeftPanel;
    use crate::state::modal::{Modal, ModalForm};
    use crate::widget_id::WidgetId;

    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // Under `left` a right-Option letter is AppKit's (composed character).
    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::NotConsumed
    );

    let terminal = host.app.settings().terminal.clone();
    let mut modal = Modal::terminal_settings_for(
        &terminal,
        false,
        OptionAsMeta::Left,
        BottomLeftPanel::OptionAsMeta,
        Arc::new(vec!["Menlo".to_string()]),
    );
    let ModalForm::TerminalSettings(state) = &mut modal.form else {
        unreachable!("terminal settings modal");
    };
    state.handle_click(WidgetId::TerminalSettingsOptionAsMeta); // Left -> Both
    let (settings, wsl) = state.to_settings();
    host.app.push_modal(modal);
    host.app.confirm_terminal_settings(settings, wsl);
    // The modal closes as the dispatcher does after a confirm.
    host.app.test_pop_modal();
    assert!(host.app.modal_stack().is_empty());

    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bb");
}
