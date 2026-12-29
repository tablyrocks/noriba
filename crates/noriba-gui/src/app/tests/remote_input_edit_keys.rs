//! #452: the viewing side sends Backspace, Delete, Home and End only to a peer
//! that takes them (v1.1.0+); for an older one the buttons are grey and the
//! status line says why.

use noriba_gallery::widgets::{REMOTE_INPUT_KEY_LABELS, StatusTone};
use noriba_messaging::mirror::{InputAction, InputKey};

use super::remote_input_panel::{
    click, field, hit_centre, key, panel_open, panel_view, peer, setup,
};
use crate::app::{App, InputRouter, KeyRouted};
use crate::shortcut::ShortcutScheme;
use crate::state::remote_input::{ReplyBlocked, ReplyStatus};
use crate::widget_id::WidgetId;
use crate::widget_tree::remote_input::status_label;

const EDIT: [InputKey; 4] = [
    InputKey::Backspace,
    InputKey::Delete,
    InputKey::Home,
    InputKey::End,
];
const HINT: &str = "BS / Del / Home / End need v1.1.0+";

const VK_BACK: u32 = 0x08;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_DELETE: u32 = 0x2E;

fn set_version(app: &mut App, v: &str) {
    app.state_mut()
        .remote
        .peer_mut(&peer())
        .unwrap()
        .app_version = v.into();
}

fn sent_keys(app: &App) -> Vec<InputAction> {
    app.test_remote_input_sends()
        .into_iter()
        .map(|s| s.3)
        .collect()
}

#[test]
fn clicking_an_edit_key_button_sends_that_key_once() {
    let (mut app, rid, _inbox) = setup();
    set_version(&mut app, "1.1.0");
    panel_open(&mut app, rid);
    app.render().unwrap();
    let view = panel_view(&app);
    assert!(view.edit_keys_enabled);
    assert_eq!(view.status, None, "a peer that takes them needs no hint");
    for key in EDIT {
        app.render().unwrap();
        let at = hit_centre(&app, &WidgetId::RemoteInputKey(key));
        click(&mut app, at);
    }
    assert_eq!(sent_keys(&app), EDIT.map(InputAction::Key).to_vec());
}

#[test]
fn an_older_peer_gets_no_edit_key_but_still_the_other_keys() {
    let (mut app, rid, _inbox) = setup();
    set_version(&mut app, "1.0.0");
    panel_open(&mut app, rid);
    app.render().unwrap();
    let view = panel_view(&app);
    assert!(view.keys_enabled && !view.edit_keys_enabled);
    assert_eq!(view.status.map(|s| s.text()).as_deref(), Some(HINT));
    for key in EDIT {
        let at = hit_centre(&app, &WidgetId::RemoteInputKey(key));
        click(&mut app, at);
        assert!(!app.send_remote_input_key(key));
    }
    assert!(sent_keys(&app).is_empty());
    // Refusing an edit key is not a failed send: the status line keeps the hint.
    assert_eq!(app.state().remote_input.as_ref().unwrap().last_result, None);
    let at = hit_centre(&app, &WidgetId::RemoteInputKey(InputKey::Down));
    click(&mut app, at);
    assert_eq!(sent_keys(&app), vec![InputAction::Key(InputKey::Down)]);
}

#[test]
fn with_the_panel_closed_an_older_peer_gets_no_edit_key() {
    let (mut app, _rid, _inbox) = setup();
    set_version(&mut app, "1.0.0");
    for key in EDIT {
        assert!(!app.send_remote_active_key(key), "{key:?}");
    }
    assert!(sent_keys(&app).is_empty());
    set_version(&mut app, "1.1.0");
    for key in EDIT {
        assert!(app.send_remote_active_key(key), "{key:?}");
    }
    assert_eq!(sent_keys(&app), EDIT.map(InputAction::Key).to_vec());
}

#[test]
fn the_hint_gives_way_to_a_block_and_to_the_last_result() {
    let text = |blocked, last, edit_keys| status_label(blocked, last, edit_keys).map(|l| l.text());
    assert_eq!(
        text(Some(ReplyBlocked::OldPeer), None, false).as_deref(),
        Some("Can't send: the remote noriba is too old (needs v0.5.17+)")
    );
    assert_eq!(
        text(None, Some(ReplyStatus::Delivered), false).as_deref(),
        Some("Delivered")
    );
    assert_eq!(text(None, None, false).as_deref(), Some(HINT));
    assert_eq!(
        status_label(None, None, false).map(|l| l.tone),
        Some(StatusTone::Waiting)
    );
    assert_eq!(text(None, None, true), None);
}

#[test]
fn the_keyboards_own_edit_keys_still_edit_the_field_and_send_nothing() {
    let (mut app, rid, _inbox) = setup();
    set_version(&mut app, "1.1.0");
    panel_open(&mut app, rid);
    let mut r = InputRouter::with_scheme(ShortcutScheme::Windows);
    app.test_type_into_remote_input("abc");
    for (vk, text, cursor) in [
        (VK_HOME, "abc", 0),
        (VK_DELETE, "bc", 0),
        (VK_END, "bc", 2),
        (VK_BACK, "b", 1),
    ] {
        assert_eq!(key(&mut app, &mut r, vk, 0), KeyRouted::Consumed);
        assert_eq!(field(&app).text, text, "vk {vk:#x}");
        assert_eq!(field(&app).cursor_pos, cursor, "vk {vk:#x}");
    }
    assert!(app.test_remote_input_sends().is_empty());
}

#[test]
fn every_key_has_a_label_and_a_hit_rect() {
    let (mut app, rid, _inbox) = setup();
    set_version(&mut app, "1.1.0");
    panel_open(&mut app, rid);
    app.render().unwrap();
    assert_eq!(REMOTE_INPUT_KEY_LABELS.len(), InputKey::ALL.len());
    let labels = [
        "↑",
        "↓",
        "←",
        "→",
        "Enter",
        "Esc",
        "Tab",
        "Ctrl+C",
        "PgUp",
        "PgDn",
        "Scroll ▲",
        "Scroll ▼",
        "BS",
        "Del",
        "Home",
        "End",
    ];
    for ((key, label), drawn) in InputKey::ALL
        .into_iter()
        .zip(labels)
        .zip(REMOTE_INPUT_KEY_LABELS)
    {
        assert_eq!(drawn, label, "{key:?}");
        assert!(
            app.test_widget_rect_px(&WidgetId::RemoteInputKey(key))
                .is_some(),
            "{key:?}"
        );
    }
}
