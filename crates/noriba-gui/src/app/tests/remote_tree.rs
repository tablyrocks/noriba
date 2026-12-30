//! #87 Task 13: remote terminals show in the sidebar and the carousel with
//! their OS icon, a stale badge and no close button (spec §2.4).

use crate::state::project::ProjectPasscode;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_gallery::widgets::PreviewCard;
use noriba_messaging::mirror::{HostOs, TerminalState, TerminalUuid, Wait, WireStatus};

use crate::app::App;
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::remote::LinkState;
use crate::state::shell_choice::ShellChoice;
use crate::widget_id::WidgetId;
use crate::widget_tree::node::{PreviewCardLayout, TerminalRow};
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
    (app, pid, inbox)
}

fn state(id: TerminalUuid, name: &str, waiting: Option<Wait>) -> TerminalState {
    TerminalState {
        id,
        name: name.into(),
        role: "mac".into(),
        cols: 80,
        lines: 24,
        status: WireStatus::Idle,
        waiting,
        shares_screen: true,
    }
}

/// Feed `peer(1)` ("penkichi", macOS) with `all` and run Phase A's remote sync.
fn feed(app: &mut App, inbox: &Arc<Mutex<RemoteInbox>>, all: Vec<TerminalState>) {
    let peer = PeerKey { instance: [1; 16] };
    let mut inbox = inbox.lock().unwrap();
    inbox.events.push(InboxEvent::Hello {
        peer: peer.clone(),
        host: "penkichi".into(),
        os: HostOs::MacOs,
        app_version: "0.5.17".into(),
    });
    inbox.events.push(InboxEvent::Terminals {
        peer,
        all,
        kinds: Vec::new(),
    });
    drop(inbox);
    app.sync_remote_terminals(Instant::now());
}

fn remote_id(app: &App, pid: ProjectId) -> TerminalId {
    app.state().remote.of_project(pid).next().unwrap().id
}

fn rows(tree: &WidgetTree) -> &[TerminalRow] {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::Sidebar { current, .. } => Some(&current[..]),
            _ => None,
        })
        .expect("a sidebar")
}

fn cards(tree: &WidgetTree) -> &[PreviewCardLayout] {
    tree.nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::PreviewCarousel { cards, .. } => Some(&cards[..]),
            _ => None,
        })
        .expect("a carousel")
}

#[test]
fn a_waiting_remote_terminal_shows_attention_and_its_os_icon() {
    let (mut app, pid, inbox) = fixture();
    // #139: a carousel needs two rows, so a local one joins the remote one.
    app.test_seed_fake_session_inactive();
    let wait = Wait {
        epoch: 1,
        age_ms: 0,
        text: None,
    };
    feed(&mut app, &inbox, vec![state([1; 16], "claude", Some(wait))]);
    let rid = remote_id(&app, pid);

    let tree = app.test_build_widget_tree();
    let row = rows(&tree).iter().find(|r| r.tid == rid).expect("row");
    assert!(row.is_waiting);
    assert!(!row.is_running, "a waiting terminal is not running");
    assert_eq!(row.remote.map(|m| m.os), Some(HostOs::MacOs));
    assert_eq!(row.messaging_badge, None);
    let card = cards(&tree).iter().find(|c| c.tid == rid).expect("card");
    assert!(card.is_waiting);
    assert_eq!(card.remote.map(|m| m.os), Some(HostOs::MacOs));
    assert_eq!(card.messaging_badge, None);
}

#[test]
fn remote_running_is_a_process_and_agent_working_is_running() {
    let (mut app, pid, inbox) = fixture();
    let mut running = state([1; 16], "build", None);
    running.status = WireStatus::Running;
    let mut agent = state([3; 16], "claude", None);
    agent.status = WireStatus::AgentWorking;
    let mut dead = state([2; 16], "old", None);
    dead.status = WireStatus::Dead;
    feed(&mut app, &inbox, vec![running, agent, dead]);
    let ids: Vec<_> = app.state().remote.of_project(pid).map(|t| t.id).collect();
    let (build, claude, old) = (ids[0], ids[1], ids[2]); // sorted by name

    let tree = app.test_build_widget_tree();
    let r = |tid| rows(&tree).iter().find(|r| r.tid == tid).unwrap();
    assert!(r(build).is_process && !r(build).is_running && !r(build).is_dead);
    assert!(r(claude).is_running && !r(claude).is_process);
    assert!(r(old).is_dead && !r(old).is_running && !r(old).is_process);
    let c = |tid| cards(&tree).iter().find(|c| c.tid == tid).unwrap();
    assert!(c(build).is_process && !c(build).is_running && !c(build).is_dead);
    assert!(c(claude).is_running && !c(claude).is_process);
    assert!(c(old).is_dead && !c(old).is_running && !c(old).is_process);
}

#[test]
fn a_stale_remote_terminal_shows_the_unplugged_badge() {
    let (mut app, pid, inbox) = fixture();
    // #139: a carousel needs two rows, so a local one joins the remote one.
    app.test_seed_fake_session_inactive();
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_id(&app, pid);
    let tree = app.test_build_widget_tree();
    assert_eq!(
        rows(&tree).iter().find(|r| r.tid == rid).unwrap().remote,
        Some(crate::widget_tree::node::RemoteMark {
            os: HostOs::MacOs,
            stale: false
        })
    );

    app.state_mut().remote.get_mut(rid).unwrap().link = LinkState::Stale;
    let tree = app.test_build_widget_tree();
    let row = rows(&tree).iter().find(|r| r.tid == rid).unwrap();
    assert_eq!(row.remote.map(|m| m.stale), Some(true));
    let card = cards(&tree).iter().find(|c| c.tid == rid).unwrap();
    assert_eq!(card.remote.map(|m| m.stale), Some(true));
}

#[test]
fn a_remote_card_has_no_close_button() {
    let (mut app, pid, inbox) = fixture();
    let local = TerminalId::new();
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .push(TerminalSpec {
            home: None,
            id: local,
            shell: ShellChoice::Wsl { distribution: None },
            name: "local".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_id(&app, pid);
    app.render().unwrap();

    let tree = app.last_tree.as_ref().expect("a rendered frame");
    let close_centre = |card: &PreviewCardLayout| {
        let r = PreviewCard::new(card.rect, card.name.clone())
            .close_button()
            .rect;
        (r.x + r.width / 2.0, r.y + r.height / 2.0)
    };
    let remote = cards(tree).iter().find(|c| c.tid == rid).expect("card");
    let (x, y) = close_centre(remote);
    assert_eq!(app.hit_test_at(x, y), Some(WidgetId::PreviewCard(rid)));

    // A local card keeps its ✕ (the control that makes the check above mean something).
    let card = cards(tree)
        .iter()
        .find(|c| c.tid == local)
        .expect("local card");
    let (x, y) = close_centre(card);
    assert_eq!(
        app.hit_test_at(x, y),
        Some(WidgetId::CloseTerminalButton(local))
    );
}

#[test]
fn an_active_remote_terminal_names_the_header_and_marks_an_old_peer_read_only() {
    let (mut app, pid, _inbox) = fixture();
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    assert_eq!(app.state().active_terminal, Some(rid));
    // A peer older than 0.5.17 takes no replies; a current one drops the mark.
    let peer = app.state().remote.get(rid).unwrap().peer.clone();
    app.state_mut().remote.peer_mut(&peer).unwrap().app_version = "0.5.16".into();

    let tree = app.test_build_widget_tree();
    let (name, label) = tree
        .nodes
        .iter()
        .find_map(|n| match n {
            WidgetNode::MainTerminalContainer {
                session_name,
                status_label,
                ..
            } => Some((session_name.clone(), status_label.clone())),
            _ => None,
        })
        .expect("a main terminal container");
    assert_eq!(name.as_deref(), Some("claude (mac)"));
    let label = label.expect("a header label");
    assert!(label.text().contains("read-only"), "{}", label.text());
    assert!(label.text().contains("penkichi-2860"), "{}", label.text());
}

/// #438: deliveries only queue for local terminals; a remote row and card carry no held mark.
#[test]
fn a_remote_terminal_row_never_shows_the_held_mark() {
    let (mut app, pid, inbox) = fixture();
    app.test_seed_fake_session_inactive();
    feed(&mut app, &inbox, vec![state([1; 16], "claude", None)]);
    let rid = remote_id(&app, pid);
    let delivery = crate::app::delivery_queue::Delivery {
        text: "hello".into(),
        enter: true,
        allow_newlines: true,
        source: crate::app::delivery_queue::DeliverySource::Message,
    };
    assert_eq!(
        app.enqueue_delivery(rid, delivery),
        crate::app::deliveries::Enqueued::NotRunning
    );

    let tree = app.test_build_widget_tree();
    let row = rows(&tree).iter().find(|r| r.tid == rid).expect("row");
    assert_eq!(row.messaging_badge, None);
    let card = cards(&tree).iter().find(|c| c.tid == rid).expect("card");
    assert_eq!(card.messaging_badge, None);
}
