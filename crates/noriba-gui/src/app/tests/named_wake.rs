//! #375: a change of the named-peer states repaints the Settings modal only while that modal is open on the
//! Network tab; anywhere else the hub's wake does nothing visible.

use std::sync::Arc;

use noriba_config::settings::TerminalSettings;
use noriba_messaging::named::NameState;

use crate::app::App;
use crate::messaging::named::{LookupNameState, NameStatus, PortState};
use crate::state::modal::Modal;
use crate::state::modal::terminal_settings::SettingsTab;

fn settings_modal_on(tab: SettingsTab) -> Modal {
    let mut modal = Modal::terminal_settings(
        &TerminalSettings::default(),
        false,
        Arc::new(vec!["Cascadia Mono".into()]),
    );
    if let crate::state::modal::ModalForm::TerminalSettings(state) = &mut modal.form {
        state.set_tab(tab);
    }
    modal
}

/// Moves the hub's states to something new, as the lookup thread does.
fn change_states(app: &App, n: usize) {
    let states = (0..n)
        .map(|i| NameStatus {
            name: format!("pc-{i}"),
            state: NameState::NotFound,
            lookup: LookupNameState::Pending,
        })
        .collect();
    app.named_hub.set_states(states, PortState::Listening);
}

/// Full-window invalidations recorded so far (Windows test windows count them); `None` elsewhere.
fn invalidations(app: &App) -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        Some(app.window().test_invalidation_counts().0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        None
    }
}

/// Runs the sync; returns what it reported and how many invalidations it caused (`None` off Windows).
fn sync(app: &mut App) -> (bool, Option<u32>) {
    let before = invalidations(app);
    let reported = app.sync_named_status_modal();
    let caused = before.zip(invalidations(app)).map(|(b, a)| a - b);
    (reported, caused)
}

fn assert_repainted(app: &mut App, why: &str) {
    let (reported, caused) = sync(app);
    assert!(reported, "{why}");
    if let Some(n) = caused {
        assert!(n > 0, "{why}: the window was not invalidated");
    }
}

fn assert_silent(app: &mut App, why: &str) {
    let (reported, caused) = sync(app);
    assert!(!reported, "{why}");
    if let Some(n) = caused {
        assert_eq!(n, 0, "{why}: the window was invalidated");
    }
}

#[test]
fn a_state_change_repaints_the_network_tab() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Network));
    change_states(&app, 1);
    assert_repainted(&mut app, "the Network tab repaints");
    assert_silent(&mut app, "one repaint per change, not one per frame");
}

#[test]
fn a_state_change_does_nothing_visible_on_the_other_tabs() {
    for tab in [
        SettingsTab::Terminal,
        SettingsTab::Appearance,
        SettingsTab::Notifications,
        SettingsTab::WebBrowser,
    ] {
        let mut app = App::new_test_app().unwrap();
        app.push_modal(settings_modal_on(tab));
        change_states(&app, 1);
        assert_silent(&mut app, &format!("{tab:?} stays as it is"));
    }
}

#[test]
fn a_state_change_with_no_modal_does_nothing_visible() {
    let mut app = App::new_test_app().unwrap();
    change_states(&app, 2);
    assert_silent(&mut app, "no modal");
}

#[test]
fn a_change_seen_while_on_another_tab_is_not_replayed_later() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Terminal));
    change_states(&app, 1);
    assert_silent(&mut app, "another tab");
    app.test_with_top_settings_state(|s| s.set_tab(SettingsTab::Network));
    // Opening the tab draws the current states anyway; the old change needs no extra frame.
    assert_silent(&mut app, "the old change needs no extra frame");
    change_states(&app, 2);
    assert_repainted(&mut app, "a new change repaints");
}

#[test]
fn an_unchanged_state_is_not_a_change() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Network));
    change_states(&app, 1);
    assert_repainted(&mut app, "first change");
    change_states(&app, 1);
    assert_silent(&mut app, "same states");
}

/// What the Network tab's first row would show after the widget tree `render` draws is built (a modal in a native
/// window adds no node, so the state the next paint reads is looked at instead).
fn first_row_state_after_build(app: &mut App) -> String {
    let _ = app.test_build_widget_tree();
    let mut state = String::new();
    app.test_with_top_settings_state(|s| state = s.network.look("pc-0").state);
    state
}

#[test]
fn the_network_tab_is_drawn_from_the_hubs_states_each_time_it_is_built() {
    let mut app = App::new_test_app().unwrap();
    let modal = settings_modal_on(SettingsTab::Network).with_network(
        noriba_config::network::NetworkSettings {
            peers: vec!["pc-0".into()],
            lookup_port: noriba_config::network::DEFAULT_LOOKUP_PORT,
        },
    );
    app.push_modal(modal);
    assert_eq!(
        first_row_state_after_build(&mut app),
        "\u{25CC} Looking up\u{2026}",
        "no state yet: still looking up"
    );
    change_states(&app, 1); // pc-0 is NotFound, the port Listening
    assert_eq!(
        first_row_state_after_build(&mut app),
        "\u{2715} Name not found"
    );
    let mut port = None;
    app.test_with_top_settings_state(|s| port = Some(s.network.port_state));
    assert_eq!(port, Some(PortState::Listening));
}

#[test]
fn the_hubs_states_are_not_read_for_a_tab_that_does_not_draw_them() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Terminal));
    change_states(&app, 3);
    app.feed_network_live();
    let mut live = None;
    app.test_with_top_settings_state(|s| live = Some(s.network.live.len()));
    assert_eq!(live, Some(0), "nothing was fed to a tab that is not shown");
}

fn connected_rows(counts: &[usize]) -> Vec<crate::app::NamedRowView> {
    counts
        .iter()
        .enumerate()
        .map(|(i, n)| crate::app::NamedRowView {
            name: format!("pc-{i}"),
            ips: Vec::new(),
            state: if *n == 0 {
                crate::app::NamedRowState::NoAnswer
            } else {
                crate::app::NamedRowState::Connected(*n)
            },
        })
        .collect()
}

/// `Connected (n)` comes from the proved instances and the directories, neither of which moves the hub's states
/// version: a change of it must still repaint the open Network tab.
#[test]
fn a_change_of_the_connected_count_repaints_the_network_tab() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Network));
    assert_silent(&mut app, "nothing connected yet");
    app.test_override_named_rows(connected_rows(&[1]));
    assert_repainted(&mut app, "a session came up");
    assert_silent(&mut app, "one repaint per change");
    app.test_override_named_rows(connected_rows(&[2]));
    assert_repainted(&mut app, "a second project connected");
    app.test_override_named_rows(connected_rows(&[0]));
    assert_repainted(&mut app, "the session ended");
    assert_silent(&mut app, "no change");
}

#[test]
fn a_connected_count_change_does_nothing_visible_off_the_network_tab() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(settings_modal_on(SettingsTab::Terminal));
    app.test_override_named_rows(connected_rows(&[1]));
    assert_silent(&mut app, "another tab");
}
