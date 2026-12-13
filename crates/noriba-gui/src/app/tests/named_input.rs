//! #375: keys on the Settings modal's Network tab through the App: the paste chord reads the clipboard into the
//! focused field, and typing keeps the caret of a long name inside its field.

use std::sync::Arc;

use noriba_config::settings::TerminalSettings;
use noriba_gallery::primitives::{KeyMods, Rect};

use crate::app::App;
use crate::shortcut::ShortcutScheme;
use crate::state::modal::Modal;
use crate::state::modal::terminal_settings::SettingsTab;
use crate::widget_id::WidgetId;

const VK_V: u32 = 0x56;

/// An App with the Settings modal open on the Network tab, `focus` on, and the name field given a real width.
fn app_on(focus: WidgetId) -> App {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::terminal_settings(
        &TerminalSettings::default(),
        false,
        Arc::new(vec!["Cascadia Mono".into()]),
    ));
    app.test_with_top_settings_state(|s| {
        s.set_tab(SettingsTab::Network);
        s.network.field.rect = Rect::new(0.0, 0.0, 412.0, 32.0);
        s.handle_click(focus);
    });
    app
}

fn ctrl() -> KeyMods {
    KeyMods {
        ctrl: true,
        ..KeyMods::default()
    }
}

fn paste(app: &mut App, clipboard: &str) {
    assert!(app.window().write_clipboard_text(clipboard));
    app.dispatch_key_maybe_modal_outcome_with(VK_V, ctrl(), None, ShortcutScheme::Windows);
}

fn read<T>(
    app: &mut App,
    f: impl FnOnce(&mut crate::state::modal::terminal_settings::TerminalSettingsState) -> T,
) -> T {
    let mut out = None;
    app.test_with_top_settings_state(|s| out = Some(f(s)));
    out.unwrap()
}

#[test]
fn the_paste_chord_puts_the_clipboard_text_in_the_name_field() {
    let mut app = app_on(WidgetId::ModalNetworkPeerField);
    paste(&mut app, "home-pc.tail1234.ts.net\r\nsecond line");
    assert_eq!(
        read(&mut app, |s| s.network.field.text.clone()),
        "home-pc.tail1234.ts.net"
    );
}

#[test]
fn the_paste_chord_keeps_digits_within_five_in_the_port_field() {
    let mut app = app_on(WidgetId::ModalNetworkLookupPort);
    read(&mut app, |s| s.network.port_field.select_all());
    paste(&mut app, "47a1b2c3d4");
    assert_eq!(
        read(&mut app, |s| s.network.port_field.text.clone()),
        "47123"
    );
}

#[test]
fn typing_a_long_name_keeps_the_caret_in_the_field() {
    let mut app = app_on(WidgetId::ModalNetworkPeerField);
    for _ in 0..60 {
        app.dispatch_key_maybe_modal_outcome_with(
            0,
            KeyMods::default(),
            Some('a'),
            ShortcutScheme::Windows,
        );
    }
    assert!(read(&mut app, |s| s.network.field.scroll_offset_dip) > 0.0);
}
