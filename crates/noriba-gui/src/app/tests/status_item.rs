//! #144 (spec §4.1, §4.3, §5.3): App drives the tray status item and its popup from Phase A.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::widgets::status_popup::{POPUP_WIDTH_DIP, PopupInteraction, PopupItem};
use noriba_pty::FakePty;

use crate::app::{App, DeadlineKind};
use crate::attention::{Attention, AttentionSource};
use crate::state::ids::TerminalId;
use crate::status_item::{PopupKey, StatusItemInput, TrayState};

/// An agent asks a question (OSC 7501 blocked, kind question, msg "Allow Bash?").
const QUESTION: &[u8] = b"\x1b]7501;state=blocked:kind=question:msg=QWxsb3cgQmFzaD8=\x07";

/// An app with an idle active terminal plus a terminal in another project.
fn two_project_app() -> (App, TerminalId, TerminalId, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().unwrap();
    let (active, _) = app.test_seed_fake_session();
    let (_, other, fake) = app.test_add_project_with_fake_terminal();
    (app, active, other, fake)
}

/// `tid` asks its question and a frame runs (Phase A takes it in).
fn ask(app: &mut App, fake: &Arc<Mutex<FakePty>>) {
    fake.lock().unwrap().push_incoming(QUESTION);
    app.render().unwrap();
}

fn wait_since(app: &mut App, tid: TerminalId, since: Instant) {
    app.state_mut().attention.insert(
        tid,
        Attention::Waiting {
            since,
            source: AttentionSource::Title,
            kind: noriba_gallery::widgets::WaitKind::Permission,
        },
    );
}

fn popup_open(app: &App) -> bool {
    app.window().test_status_popup_open()
}

/// The centre of `item` in the popup as last pushed, unscrolled.
fn centre_of(app: &App, item: PopupItem) -> (f32, f32) {
    let view = app.window().test_status_item().expect("a pushed view");
    let (_, r) = view
        .popup
        .item_rects(POPUP_WIDTH_DIP, 0.0)
        .into_iter()
        .find(|(i, _)| *i == item)
        .expect("the item is in the popup");
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

fn click(app: &mut App, item: PopupItem) {
    let (x, y) = centre_of(app, item);
    app.on_status_item_input(StatusItemInput::Click { x, y });
}

fn age_deadline(app: &App) -> Option<Instant> {
    app.frame_deadlines.deadline_of(DeadlineKind::StatusItemAge)
}

#[test]
fn status_item_pushes_only_when_the_view_changes() {
    let (mut app, _, _, _) = two_project_app();
    app.render().unwrap();
    app.render().unwrap();
    assert_eq!(app.window().test_status_item_pushes(), 1);
    assert_eq!(
        app.window().test_status_item().unwrap().state,
        TrayState::Calm
    );
}

#[test]
fn status_item_updates_while_the_window_is_hidden() {
    let mut app = App::new_test_app().unwrap();
    app.test_seed_fake_session();
    let (_, fake) = app.test_seed_fake_session_inactive();
    app.state_mut().window_state.minimized = true;
    ask(&mut app, &fake);
    let view = app.window().test_status_item().expect("pushed in Phase A");
    assert_eq!(view.state, TrayState::Waiting(1));
    assert_eq!(view.tooltip, "noriba — 1 waiting");
    assert_eq!(view.popup.sections[0].header, "Waiting · 1");
}

#[test]
fn an_os_appearance_change_pushes_the_same_view_again() {
    let (mut app, _, _, fake) = two_project_app();
    ask(&mut app, &fake);
    let pushes = app.window().test_status_item_pushes();
    let view = app.window().test_status_item();
    app.on_os_appearance_changed();
    assert_eq!(app.window().test_status_item_pushes(), pushes + 1);
    assert_eq!(app.window().test_status_item(), view);
    // A frame with nothing new still pushes nothing.
    app.render().unwrap();
    assert_eq!(app.window().test_status_item_pushes(), pushes + 1);
}

#[test]
fn icon_click_toggles_the_popup() {
    let (mut app, _, _, _) = two_project_app();
    app.render().unwrap();
    app.on_status_item_input(StatusItemInput::IconClicked);
    assert!(popup_open(&app));
    assert_eq!(app.status_popup, Some(PopupInteraction::default()));
    app.on_status_item_input(StatusItemInput::IconClicked);
    assert!(!popup_open(&app));
    assert_eq!(app.status_popup, None);
}

#[test]
fn escape_and_dismiss_close_it() {
    let (mut app, _, _, _) = two_project_app();
    app.render().unwrap();
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Esc));
    assert!(!popup_open(&app));
    assert_eq!(app.status_popup, None);

    app.on_status_item_input(StatusItemInput::IconClicked);
    assert!(popup_open(&app));
    app.on_status_item_input(StatusItemInput::Dismissed);
    assert!(!popup_open(&app));
    assert_eq!(app.status_popup, None);
}

#[test]
fn clicking_a_row_activates_that_terminal_across_projects() {
    let (mut app, _, other, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    click(&mut app, PopupItem::Row(0));
    assert_eq!(app.state().active_terminal, Some(other));
    assert_eq!(app.window().test_bring_to_front_requests(), 1);
    assert!(!popup_open(&app));
    assert_eq!(app.status_popup, None);
}

#[test]
fn keyboard_selection_and_enter_activate_a_row() {
    let (mut app, _, other, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    assert_eq!(
        app.status_popup.and_then(|ui| ui.selected),
        Some(PopupItem::Row(0))
    );
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Enter));
    assert_eq!(app.state().active_terminal, Some(other));
    assert!(!popup_open(&app));
}

#[test]
fn open_noriba_only_brings_noriba_forward() {
    let (mut app, active, _, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    click(&mut app, PopupItem::OpenNoriba);
    assert_eq!(app.state().active_terminal, Some(active));
    assert_eq!(app.window().test_bring_to_front_requests(), 1);
    assert!(!popup_open(&app));
}

#[test]
fn hover_follows_the_pointer_and_leave_clears_it() {
    let (mut app, _, _, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    let (x, y) = centre_of(&app, PopupItem::Row(0));
    app.on_status_item_input(StatusItemInput::Hover { x, y });
    assert_eq!(
        app.status_popup.and_then(|ui| ui.hover),
        Some(PopupItem::Row(0))
    );
    app.on_status_item_input(StatusItemInput::Leave);
    assert_eq!(app.status_popup.and_then(|ui| ui.hover), None);
}

#[test]
fn a_row_click_with_a_modal_open_only_brings_noriba_forward() {
    let (mut app, active, _, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.test_push_dummy_modal();
    click(&mut app, PopupItem::Row(0));
    assert_eq!(app.state().active_terminal, Some(active));
    assert_eq!(app.window().test_bring_to_front_requests(), 1);
    assert!(!popup_open(&app));
}

#[test]
fn activating_a_vanished_terminal_only_closes_the_popup() {
    let (mut app, active, other, fake) = two_project_app();
    ask(&mut app, &fake);
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.test_close_terminal(other);
    click(&mut app, PopupItem::Row(0));
    assert!(!popup_open(&app));
    assert_eq!(app.window().test_bring_to_front_requests(), 0);
    assert_eq!(app.state().active_terminal, Some(active));
}

#[test]
fn selection_and_hover_follow_their_terminal_when_the_rows_shift() {
    let (mut app, _, other, _) = two_project_app();
    let (b, _) = app.test_seed_fake_session_inactive();
    let (c, _) = app.test_seed_fake_session_inactive();
    let ago = |secs| {
        Instant::now()
            .checked_sub(Duration::from_secs(secs))
            .expect("clock")
    };
    wait_since(&mut app, other, ago(300));
    wait_since(&mut app, b, ago(120));
    app.render().unwrap();
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    let (x, y) = centre_of(&app, PopupItem::Row(1));
    app.on_status_item_input(StatusItemInput::Hover { x, y });
    assert_eq!(
        app.status_popup.map(|ui| (ui.selected, ui.hover)),
        Some((Some(PopupItem::Row(1)), Some(PopupItem::Row(1))))
    );

    // An older wait arrives at the top: both now point one row further down, still at `b`.
    wait_since(&mut app, c, ago(600));
    app.render().unwrap();
    assert_eq!(
        app.status_popup.map(|ui| (ui.selected, ui.hover)),
        Some((Some(PopupItem::Row(2)), Some(PopupItem::Row(2))))
    );
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Enter));
    assert_eq!(app.state().active_terminal, Some(b));
}

#[test]
fn a_selected_terminal_that_leaves_the_popup_drops_the_selection() {
    let (mut app, _, other, _) = two_project_app();
    let (b, _) = app.test_seed_fake_session_inactive();
    let ago = |secs| {
        Instant::now()
            .checked_sub(Duration::from_secs(secs))
            .expect("clock")
    };
    wait_since(&mut app, other, ago(300));
    wait_since(&mut app, b, ago(120));
    app.render().unwrap();
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    app.state_mut().attention.remove(&b);
    app.render().unwrap();
    assert_eq!(app.status_popup.and_then(|ui| ui.selected), None);

    // The footer has no terminal and stays selected.
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Up));
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    app.on_status_item_input(StatusItemInput::Key(PopupKey::Down));
    assert_eq!(
        app.status_popup.and_then(|ui| ui.selected),
        Some(PopupItem::OpenNoriba)
    );
    wait_since(&mut app, b, ago(60));
    app.render().unwrap();
    assert_eq!(
        app.status_popup.and_then(|ui| ui.selected),
        Some(PopupItem::OpenNoriba)
    );
}

#[test]
fn opening_the_popup_does_not_end_a_wait() {
    let (mut app, _, other, fake) = two_project_app();
    ask(&mut app, &fake);
    assert!(app.state().attention.contains_key(&other));
    app.on_status_item_input(StatusItemInput::IconClicked);
    app.render().unwrap();
    assert!(app.state().attention.contains_key(&other));
    assert_eq!(
        app.window().test_status_item().unwrap().state,
        TrayState::Waiting(1)
    );
}

#[test]
fn status_item_age_deadline_is_armed_while_something_waits() {
    let (mut app, _, other, _) = two_project_app();
    app.render().unwrap();
    assert_eq!(age_deadline(&app), None, "nothing waits");

    let since = Instant::now()
        .checked_sub(Duration::from_secs(90))
        .expect("the clock is past 90 s");
    wait_since(&mut app, other, since);
    app.render().unwrap();
    assert_eq!(
        age_deadline(&app),
        Some(since + Duration::from_secs(120)),
        "the next whole minute of the wait"
    );

    app.state_mut().attention.remove(&other);
    app.render().unwrap();
    assert_eq!(age_deadline(&app), None, "disarmed when the wait ends");
}

#[test]
fn os_notification_click_still_activates() {
    let (mut app, _, other, _) = two_project_app();
    app.on_os_notification_clicked(other);
    assert_eq!(app.state().active_terminal, Some(other));
    assert_eq!(app.window().test_bring_to_front_requests(), 1);
}

/// #357: a click on a project-scoped notification brings noriba forward and nothing else. Its id is a project
/// id, so even one that equals a live terminal's UUID must not activate that terminal.
#[test]
fn a_project_scoped_notification_click_only_brings_the_window_forward() {
    use crate::os_notify::NotifyKey;
    use crate::state::ids::ProjectId;
    let (mut app, _, other, _) = two_project_app();
    let before = app.state().active_terminal;
    assert_ne!(before, Some(other));
    let same_uuid = ProjectId::from_uuid(other.into_uuid());
    for key in [
        NotifyKey::PasscodeMismatch(same_uuid),
        NotifyKey::PasscodePolicy(same_uuid),
    ] {
        app.on_os_notification_key_clicked(key);
    }
    assert_eq!(app.state().active_terminal, before, "no terminal lookup");
    assert_eq!(app.window().test_bring_to_front_requests(), 2);
    app.on_os_notification_key_clicked(NotifyKey::Terminal(other));
    assert_eq!(app.state().active_terminal, Some(other), "a terminal key");
}

/// While the window is minimized a due tray age gets a wake-up instead of a paint (no
/// `WM_PAINT` reaches a minimized window), and the frame it brings re-arms the next age.
#[cfg(target_os = "windows")]
#[test]
fn a_due_tray_age_wakes_a_minimized_window_and_is_rearmed_by_its_frame() {
    let (mut app, _, other, _) = two_project_app();
    let since = Instant::now()
        .checked_sub(Duration::from_secs(90))
        .expect("the clock is past 90 s");
    wait_since(&mut app, other, since);
    app.state_mut().window_state.minimized = true;
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).expect("clock");
    app.frame_deadlines
        .arm(DeadlineKind::StatusItemAge, past, now);
    let (full_before, _) = app.window().test_invalidation_counts();

    let mut router = crate::app::InputRouter::new();
    router.on_deadline(&mut app);
    let (full_after, _) = app.window().test_invalidation_counts();
    assert_eq!(full_after, full_before + 1, "one wake-up was requested");

    app.render().unwrap();
    let next = age_deadline(&app).expect("re-armed by the hidden frame");
    assert!(next > Instant::now(), "the next age is ahead: {next:?}");
    assert_eq!(next, since + Duration::from_secs(120));
}
