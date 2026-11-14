//! #169: which pane of a terminal is in front, and how the browser page and
//! the front survive a workspace save / restore.

use noriba_config::workspace::{PersistedBrowser, PersistedFront, WorkspaceState};
use noriba_viewer::web::WebUrl;

use crate::browser::pane::PaneFront;
use crate::state::app_state::AppState;
use crate::state::ids::TerminalId;
use crate::state::persist::snapshot;
use crate::state::project::{TerminalSpec, TerminalStatus};
use crate::state::shell_choice::ShellChoice;

fn url(s: &str) -> WebUrl {
    WebUrl::parse(s).unwrap()
}

fn state_with_terminal() -> (AppState, TerminalId) {
    let (mut state, pid) = AppState::seeded();
    let id = TerminalId::new();
    state
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .terminals
        .push(TerminalSpec {
            home: None,
            id,
            shell: ShellChoice::platform_default(),
            name: "t".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        });
    state.active_terminal = Some(id);
    (state, id)
}

fn terminal_of(
    ws: &WorkspaceState,
    id: TerminalId,
) -> &noriba_config::workspace::PersistedTerminalSpec {
    ws.projects
        .iter()
        .flat_map(|p| &p.terminals)
        .find(|t| t.id == id.into_uuid())
        .unwrap()
}

#[test]
fn pane_front_follows_open_and_close() {
    let (mut state, t) = state_with_terminal();
    assert!(!state.pane_open(t));
    assert_eq!(state.effective_front(t), None);

    state.viewer.open(t, "a.md".into(), true);
    state.set_front(t, PaneFront::File);
    assert_eq!(state.effective_front(t), Some(PaneFront::File));

    state.open_web(t, url("https://a.example/"));
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));

    // Closing the web page with a file still open brings the file forward.
    assert!(state.close_web(t));
    assert_eq!(state.effective_front(t), Some(PaneFront::File));
    assert!(state.viewer.get(t).is_some(), "the file slot is untouched");

    // Closing the last one leaves no pane.
    state.open_web(t, url("https://a.example/"));
    state.viewer.close(t, true);
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));
    assert!(state.close_web(t));
    assert!(!state.pane_open(t));
    assert!(!state.pane_front.contains_key(&t));
}

#[test]
fn with_both_slots_the_stored_front_wins_and_defaults_to_file() {
    let (mut state, t) = state_with_terminal();
    state.viewer.open(t, "a.md".into(), true);
    state.browser.open(t, url("https://a.example/"));
    assert_eq!(state.effective_front(t), Some(PaneFront::File));
    state.set_front(t, PaneFront::Web);
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));
}

#[test]
fn forgetting_a_terminal_drops_its_browser_and_front() {
    let (mut state, t) = state_with_terminal();
    state.open_web(t, url("https://a.example/"));
    state.forget_terminal_notifications(t);
    assert!(state.browser.get(t).is_none());
    assert!(!state.pane_front.contains_key(&t));
}

#[test]
fn browser_url_and_front_are_saved_without_query_and_restored() {
    let (mut state, t) = state_with_terminal();
    state.open_web(t, url("https://a.example/p?token=x#f"));
    let ws = snapshot(&state);
    let spec = terminal_of(&ws, t);
    assert_eq!(spec.browser.as_ref().unwrap().url, "https://a.example/p");
    assert_eq!(spec.front, PersistedFront::Web);

    let restored = AppState::from_workspace(&ws);
    assert_eq!(
        restored.browser.get(t).unwrap().url.as_str(),
        "https://a.example/p"
    );
    assert_eq!(restored.effective_front(t), Some(PaneFront::Web));
}

#[test]
fn a_file_in_front_is_saved_as_the_default_front() {
    let (mut state, t) = state_with_terminal();
    state.viewer.open(t, "a.md".into(), true);
    state.browser.open(t, url("https://a.example/"));
    state.set_front(t, PaneFront::File);
    let ws = snapshot(&state);
    assert_eq!(terminal_of(&ws, t).front, PersistedFront::File);
    assert!(terminal_of(&ws, t).browser.is_some());
}

#[test]
fn restore_drops_a_url_that_no_longer_parses() {
    let long = format!("https://a.example/{}", "x".repeat(3000));
    for bad in ["javascript:alert(1)", long.as_str()] {
        // No file: the terminal restores with no pane at all.
        let (state, t) = state_with_terminal();
        let mut ws = snapshot(&state);
        let spec = ws
            .projects
            .iter_mut()
            .flat_map(|p| &mut p.terminals)
            .find(|s| s.id == t.into_uuid())
            .unwrap();
        spec.browser = Some(PersistedBrowser { url: bad.into() });
        spec.front = PersistedFront::Web;
        let restored = AppState::from_workspace(&ws);
        assert!(restored.browser.get(t).is_none());
        assert_eq!(restored.effective_front(t), None);
        assert!(restored.find_terminal(t).is_some(), "the terminal restores");

        // With a file: the file is what shows.
        let spec = ws
            .projects
            .iter_mut()
            .flat_map(|p| &mut p.terminals)
            .find(|s| s.id == t.into_uuid())
            .unwrap();
        spec.viewer = Some(noriba_config::workspace::PersistedViewer {
            path: "a.md".into(),
            mode: Default::default(),
            scroll: 0.0,
            pdf_page: None,
            pdf_zoom: None,
        });
        let restored = AppState::from_workspace(&ws);
        assert_eq!(restored.effective_front(t), Some(PaneFront::File));
    }
}

#[test]
fn opening_a_file_brings_file_forward_and_closing_it_clears_the_slot() {
    let (mut state, t) = state_with_terminal();
    state.open_web(t, url("http://127.0.0.1:9/x"));
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));

    // No set_front by hand: opening a file is what brings File forward.
    state.open_file(t, "a.md".into(), true);
    assert_eq!(state.effective_front(t), Some(PaneFront::File));

    // A page opened later is in front again, then the file comes back
    // forward on its own when the file is opened once more.
    state.open_web(t, url("http://127.0.0.1:9/y"));
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));
    state.open_file(t, "b.md".into(), true);
    assert_eq!(state.effective_front(t), Some(PaneFront::File));

    // Closing the file leaves the page in front; the web slot is untouched.
    assert!(state.close_file(t, true));
    assert!(state.viewer.get(t).is_none());
    assert_eq!(state.effective_front(t), Some(PaneFront::Web));
    assert!(state.browser.get(t).is_some());

    // Closing the only remaining pane drops the stored front.
    assert!(state.close_web(t));
    assert!(!state.pane_open(t));
    assert!(!state.close_file(t, true));
    assert!(!state.pane_front.contains_key(&t));
}

#[test]
fn closing_the_file_of_a_file_only_terminal_drops_the_stored_front() {
    let (mut state, t) = state_with_terminal();
    state.open_file(t, "a.md".into(), true);
    assert!(state.pane_front.contains_key(&t));
    assert!(state.close_file(t, true));
    assert!(!state.pane_front.contains_key(&t));
    assert!(!state.pane_open(t));
}
