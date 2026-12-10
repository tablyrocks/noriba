//! #139: remote rows count for the carousel's hide like local ones.

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::mirror::{HostOs, TerminalState, TerminalUuid, WireStatus};

use crate::app::App;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::ProjectId;
use crate::widget_tree::{WidgetNode, WidgetTree};

fn fixture() -> (App, ProjectId, Arc<Mutex<RemoteInbox>>) {
    let mut app = App::new_test_app().unwrap();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = ProjectPasscode::set_in_store("pw-shared-secret");
    app.sync_messaging_hosts();
    let inbox = app.test_remote_inbox(pid);
    app.test_seed_active_terminal();
    (app, pid, inbox)
}

fn state(id: TerminalUuid, name: &str) -> TerminalState {
    TerminalState {
        id,
        name: name.into(),
        role: "mac".into(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
        waiting: None,
        shares_screen: true,
    }
}

fn peer() -> PeerKey {
    PeerKey { instance: [1; 16] }
}

fn feed(app: &mut App, inbox: &Arc<Mutex<RemoteInbox>>, all: Vec<TerminalState>) {
    let mut inbox = inbox.lock().unwrap();
    inbox.events.push(InboxEvent::Hello {
        peer: peer(),
        host: "penkichi".into(),
        os: HostOs::MacOs,
        app_version: "0.5.17".into(),
    });
    inbox.events.push(InboxEvent::Terminals {
        peer: peer(),
        all,
        kinds: Vec::new(),
    });
    drop(inbox);
    app.sync_remote_terminals(Instant::now());
}

fn has_carousel(tree: &WidgetTree) -> bool {
    tree.nodes
        .iter()
        .any(|n| matches!(n, WidgetNode::PreviewCarousel { .. }))
}

#[test]
fn a_peer_blip_keeps_previews_hidden() {
    let (mut app, _pid, inbox) = fixture();
    feed(&mut app, &inbox, vec![state([1; 16], "claude")]);
    assert!(has_carousel(&app.test_build_widget_tree()));
    app.toggle_previews();
    assert!(!has_carousel(&app.test_build_widget_tree()));
    inbox
        .lock()
        .unwrap()
        .events
        .push(InboxEvent::PeerLost { peer: peer() });
    // The frames during the blip: the peer's rows are gone but the hide stays.
    app.sync_remote_terminals(Instant::now());
    assert!(!has_carousel(&app.test_build_widget_tree()));
    feed(&mut app, &inbox, vec![state([1; 16], "claude")]);
    assert!(!has_carousel(&app.test_build_widget_tree()));
}

#[test]
fn a_new_remote_terminal_shows_previews() {
    let (mut app, _pid, inbox) = fixture();
    feed(&mut app, &inbox, vec![state([1; 16], "claude")]);
    app.toggle_previews();
    assert!(!has_carousel(&app.test_build_widget_tree()));
    feed(
        &mut app,
        &inbox,
        vec![state([1; 16], "claude"), state([2; 16], "build")],
    );
    assert!(has_carousel(&app.test_build_widget_tree()));
}

#[test]
fn a_remote_gone_down_to_one_row_hides() {
    let (mut app, pid, inbox) = fixture();
    feed(&mut app, &inbox, vec![state([1; 16], "claude")]);
    assert!(has_carousel(&app.test_build_widget_tree()));
    inbox.lock().unwrap().events.push(InboxEvent::Gone {
        peer: peer(),
        terminal: [1; 16],
    });
    app.sync_remote_terminals(Instant::now());
    assert_eq!(app.state().terminal_rows(pid).len(), 1);
    assert!(!has_carousel(&app.test_build_widget_tree()));
    assert!(!app.state().previews_toggle_available(pid));
}
