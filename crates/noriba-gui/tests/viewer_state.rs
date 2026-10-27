use std::path::PathBuf;

use noriba_config::workspace::{PersistedViewMode, PersistedViewer};
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::TerminalSpec;
use noriba_gui::state::shell_choice::ShellChoice;
use noriba_gui::viewer::state::{DocStatus, ViewMode, ViewerHub, sanitize_ratio};

fn tid() -> TerminalId {
    TerminalId::new()
}

#[test]
fn open_in_the_active_terminal_is_seen_and_in_a_background_one_is_unseen() {
    let mut hub = ViewerHub::default();
    let (a, b) = (tid(), tid());
    hub.open(a, PathBuf::from("/w/a.md"), true);
    hub.open(b, PathBuf::from("/w/b.md"), false);
    assert!(!hub.has_unseen(a));
    assert!(hub.has_unseen(b));
    hub.mark_seen(b);
    assert!(!hub.has_unseen(b));
}

#[test]
fn reopening_replaces_the_file_and_bumps_the_generation() {
    let mut hub = ViewerHub::default();
    let a = tid();
    let g1 = hub.open(a, PathBuf::from("/w/a.md"), true);
    let g2 = hub.open(a, PathBuf::from("/w/b.md"), true);
    assert!(g2 > g1);
    let st = hub.get(a).unwrap();
    assert_eq!(st.path, PathBuf::from("/w/b.md"));
    assert_eq!(st.status, DocStatus::Loading);
    assert_eq!(st.mode, ViewMode::Preview);
}

#[test]
fn close_and_forget_remove_the_state() {
    let mut hub = ViewerHub::default();
    let a = tid();
    hub.open(a, PathBuf::from("/w/a.md"), true);
    assert!(hub.close(a, true));
    assert!(!hub.close(a, true));
    hub.open(a, PathBuf::from("/w/a.md"), true);
    hub.forget(a);
    assert!(hub.get(a).is_none());
}

#[test]
fn only_closing_the_active_terminals_viewer_clears_focus() {
    let mut hub = ViewerHub::default();
    let (a, b) = (tid(), tid());
    hub.open(a, PathBuf::from("/w/a.md"), true);
    hub.open(b, PathBuf::from("/w/b.md"), false);
    hub.focused = true;
    assert!(hub.close(b, false));
    assert!(hub.focused, "a background viewer closed");
    assert!(hub.close(a, true));
    assert!(!hub.focused);
}

#[test]
fn persisted_round_trip_keeps_path_mode_and_scroll() {
    let mut hub = ViewerHub::default();
    let a = tid();
    hub.restore(
        a,
        PersistedViewer {
            path: PathBuf::from("/w/a.md"),
            mode: PersistedViewMode::Raw,
            scroll: 0.3,
            pdf_page: None,
            pdf_zoom: None,
        },
    );
    let p = hub.persisted(a).unwrap();
    assert_eq!((p.mode, p.scroll), (PersistedViewMode::Raw, 0.3));
    assert!(!hub.has_unseen(a), "a restored viewer is not a new open");
}

#[test]
fn restore_sanitises_a_hand_edited_scroll() {
    let mut hub = ViewerHub::default();
    let (a, b) = (tid(), tid());
    let mk = |scroll| PersistedViewer {
        path: PathBuf::from("/w/a.md"),
        mode: PersistedViewMode::Preview,
        scroll,
        pdf_page: None,
        pdf_zoom: None,
    };
    hub.restore(a, mk(f32::NAN));
    hub.restore(b, mk(5.0));
    assert_eq!(hub.get(a).unwrap().scroll, 0.0);
    assert_eq!(hub.get(b).unwrap().scroll, 1.0);
}

#[test]
fn sanitize_ratio_falls_back_on_non_finite_and_clamps() {
    assert_eq!(sanitize_ratio(f32::NAN, 0.5), 0.5);
    assert_eq!(sanitize_ratio(f32::INFINITY, 0.5), 0.5);
    assert_eq!(sanitize_ratio(2.0, 0.5), 1.0);
    assert_eq!(sanitize_ratio(-1.0, 0.5), 0.0);
    assert_eq!(sanitize_ratio(0.4, 0.5), 0.4);
}

#[test]
fn closing_a_terminal_forgets_its_viewer() {
    let mut state = AppState::seeded().0;
    let t = tid();
    let mut spec = TerminalSpec::plant(ShellChoice::platform_default(), None);
    spec.id = t;
    state.projects[0].terminals.push(spec);
    state.active_terminal = Some(t);
    state.viewer.open(t, PathBuf::from("/w/a.md"), true);
    state.close_terminal(t);
    assert!(state.viewer.get(t).is_none());
}

#[test]
fn workspace_snapshot_carries_the_viewer() {
    let mut state = AppState::seeded().0;
    let t = tid();
    let mut spec = TerminalSpec::plant(ShellChoice::platform_default(), None);
    spec.id = t;
    state.projects[0].terminals.push(spec);
    state.active_terminal = Some(t);
    state.viewer.open(t, PathBuf::from("/w/a.md"), true);
    let ws = noriba_gui::state::persist::snapshot(&state);
    let saved = ws
        .projects
        .iter()
        .flat_map(|p| &p.terminals)
        .find(|s| s.id == t.into_uuid())
        .unwrap();
    assert_eq!(
        saved.viewer.as_ref().unwrap().path,
        PathBuf::from("/w/a.md")
    );
    let back = AppState::from_workspace(&ws);
    assert!(back.viewer.get(t).is_some());
}

#[test]
fn pdf_content_equality_is_by_digest_not_by_bytes() {
    use noriba_gui::viewer::state::DocContent;
    let a = DocContent::Pdf {
        bytes: vec![1, 2, 3],
        digest: 7,
    };
    let b = DocContent::Pdf {
        bytes: vec![9, 9, 9],
        digest: 7,
    };
    let c = DocContent::Pdf {
        bytes: vec![1, 2, 3],
        digest: 8,
    };
    assert_eq!(
        a, b,
        "same digest and length: equal without comparing bytes"
    );
    assert_ne!(a, c);
    assert!(a.is_pdf());
    assert!(
        !DocContent::Markdown {
            html: String::new(),
            raw: String::new()
        }
        .is_pdf()
    );
}

#[test]
fn image_content_equality_is_by_digest_not_by_bytes() {
    use noriba_gui::viewer::state::DocContent;
    let a = DocContent::Image {
        bytes: vec![1, 2, 3],
        mime: "image/png",
        digest: 7,
    };
    let b = DocContent::Image {
        bytes: vec![9, 9, 9],
        mime: "image/png",
        digest: 7,
    };
    let c = DocContent::Image {
        bytes: vec![1, 2, 3],
        mime: "image/png",
        digest: 8,
    };
    assert_eq!(
        a, b,
        "same digest and length: equal without comparing bytes"
    );
    assert_ne!(a, c);
    assert!(a.has_bytes() && !a.is_pdf());
    assert!(
        DocContent::Pdf {
            bytes: vec![],
            digest: 0
        }
        .has_bytes()
    );
    assert!(
        !DocContent::Markdown {
            html: String::new(),
            raw: String::new()
        }
        .has_bytes()
    );
}

#[test]
fn image_view_sanitized_falls_back_to_fit_and_clamps_the_ratios() {
    use noriba_gui::viewer::state::ImageView;
    let v = ImageView {
        width: 10,
        height: 5,
        zoom: Some(f32::NAN),
        x_ratio: 2.0,
        y_ratio: -1.0,
    }
    .sanitized();
    assert_eq!(v.zoom, None);
    assert_eq!((v.x_ratio, v.y_ratio), (1.0, 0.0));
    assert_eq!((v.width, v.height), (10, 5));
}

#[test]
fn restore_sanitises_pdf_page_and_zoom() {
    use noriba_gui::viewer::state::PdfView;
    let mut hub = ViewerHub::default();
    let a = tid();
    hub.restore(
        a,
        PersistedViewer {
            path: PathBuf::from("/w/r.pdf"),
            mode: PersistedViewMode::Preview,
            scroll: 0.0,
            pdf_page: Some(0),
            pdf_zoom: Some(f32::NAN),
        },
    );
    assert_eq!(
        hub.get(a).unwrap().pdf_view,
        Some(PdfView {
            page: 1,
            pages: 0,
            y_ratio: 0.0,
            zoom: None
        })
    );
    hub.restore(
        a,
        PersistedViewer {
            path: PathBuf::from("/w/r.pdf"),
            mode: PersistedViewMode::Preview,
            scroll: 0.0,
            pdf_page: Some(7),
            pdf_zoom: Some(50.0),
        },
    );
    let v = hub.get(a).unwrap().pdf_view.unwrap();
    assert_eq!(
        (v.page, v.zoom),
        (7, Some(5.0)),
        "zoom is clamped to 0.25..=5"
    );
    let p = hub.persisted(a).unwrap();
    assert_eq!((p.pdf_page, p.pdf_zoom), (Some(7), Some(5.0)));
    hub.restore(
        a,
        PersistedViewer {
            path: PathBuf::from("/w/a.md"),
            mode: PersistedViewMode::Raw,
            scroll: 0.3,
            pdf_page: None,
            pdf_zoom: None,
        },
    );
    assert_eq!(hub.get(a).unwrap().pdf_view, None);
    assert_eq!(hub.persisted(a).unwrap().pdf_page, None);
}
