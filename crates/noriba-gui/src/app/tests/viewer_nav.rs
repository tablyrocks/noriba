//! v0.5.14 `view goto` / `find` / `outline` / `status` and `open … at`
//! answered by `App` (spec §2.3-§2.7, §6.2, §6.3).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_viewer::location::Location;
use noriba_viewer::protocol::{IpcRequest, JumpTarget, TextPos};

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::shell_choice::available_picker_shells;
use crate::viewer::state::{DocContent, PageRequestKind};
use crate::viewer::watch::{LoadEvent, WatchKey};

const PLAN: &str = "# Title\n\nintro\n\n## Overview\n\nthe quick brown fox\n\n## End\n";

/// A cwd-relative path as `quote::display_path` prints it on this OS.
fn rel(p: &str) -> String {
    p.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Apply a finished load of `content` to `tid`'s current viewer.
fn load(app: &mut App, tid: TerminalId, content: DocContent) {
    let generation = app.state().viewer.get(tid).unwrap().generation;
    app.test_apply_load_event(LoadEvent::Loaded {
        key: WatchKey { tid, generation },
        content: Arc::new(content),
    });
}

fn markdown(raw: &str) -> DocContent {
    DocContent::Markdown {
        html: String::new(),
        raw: raw.into(),
    }
}

fn pdf() -> DocContent {
    DocContent::Pdf {
        bytes: noriba_viewer::test_pdf::simple_text(2),
        digest: 7,
    }
}

/// An app whose active terminal (cwd = a temp dir) shows the loaded
/// `<tmp>/docs/plan.md`.
fn md_app() -> (App, TerminalId, String, PathBuf, tempfile::TempDir) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let t = tid.into_uuid().to_string();
    let dir = tempfile::tempdir().unwrap();
    app.test_set_terminal_cwd(tid, dir.path().to_str().unwrap());
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    let path = dir.path().join("docs").join("plan.md");
    std::fs::write(&path, PLAN).unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: path.clone(),
        at: None,
    });
    assert!(r.ok, "{r:?}");
    load(&mut app, tid, markdown(PLAN));
    (app, tid, t, path, dir)
}

/// `name` (`/`-separated, written under the temp dir) opened in `tid`'s
/// viewer and loaded with `content`.
fn reopen(
    app: &mut App,
    tid: TerminalId,
    dir: &tempfile::TempDir,
    name: &str,
    content: DocContent,
) {
    let path = name
        .split('/')
        .fold(dir.path().to_path_buf(), |p, c| p.join(c));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, "x").unwrap();
    app.open_viewer(tid, path);
    load(app, tid, content);
}

#[test]
fn goto_sets_a_jump_and_answers_with_the_line_text() {
    let (mut app, tid, t, _, _dir) = md_app();
    app.test_set_viewer_declared(Some(tid));
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Lines { first: 5, last: 7 },
    });
    assert_eq!(
        r.data.as_deref(),
        Some(format!("{}:5-7 \"## overview\"", rel("docs/plan.md")).as_str())
    );
    let j = app.state().viewer.get(tid).unwrap().jump.clone().unwrap();
    assert_eq!(
        j.target,
        JumpTarget::Lines {
            first: 5,
            last: 7,
            text: None
        }
    );
    let again = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t,
        at: Location::Lines { first: 1, last: 1 },
    });
    assert!(again.ok);
    assert!(
        app.state()
            .viewer
            .get(tid)
            .unwrap()
            .jump
            .as_ref()
            .unwrap()
            .seq
            > j.seq
    );
}

#[test]
fn goto_validates_lines_pages_and_kinds() {
    let (mut app, tid, t, _, _dir) = md_app();
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Lines {
            first: 999,
            last: 999,
        },
    });
    assert_eq!(
        r.error.as_deref(),
        Some("line 999 is beyond the end of the file (9 lines)")
    );
    assert!(app.state().viewer.get(tid).unwrap().jump.is_none());
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Pages { first: 3, last: 3 },
    });
    assert_eq!(
        r.error.as_deref(),
        Some("a Markdown or source file is addressed by line (12), not by page")
    );
    app.close_viewer(tid);
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t,
        at: Location::Lines { first: 1, last: 1 },
    });
    assert_eq!(r.error.as_deref(), Some("no file is open in the viewer"));
}

#[test]
fn goto_in_a_pdf_moves_to_the_first_page_and_checks_the_page_count() {
    let (mut app, tid, t, _, dir) = md_app();
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    app.test_set_viewer_declared(Some(tid));
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Pages { first: 3, last: 5 },
    });
    assert_eq!(
        r.data.as_deref(),
        Some("x.pdf p.3"),
        "page count unknown yet"
    );
    assert_eq!(
        app.state()
            .viewer
            .get(tid)
            .unwrap()
            .jump
            .as_ref()
            .unwrap()
            .target,
        JumpTarget::Page { page: 3 }
    );
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(r#"{{"kind":"pdf-info","version":{v},"pages":4}}"#));
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Pages { first: 2, last: 2 },
    });
    assert_eq!(r.data.as_deref(), Some("x.pdf p.2 of 4"));
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t.clone(),
        at: Location::Pages { first: 9, last: 9 },
    });
    assert_eq!(
        r.error.as_deref(),
        Some("page 9 is beyond the last page (4)")
    );
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: t,
        at: Location::Lines { first: 1, last: 1 },
    });
    assert_eq!(
        r.error.as_deref(),
        Some("a PDF is addressed by page (p.3), not by line")
    );
}

#[test]
fn a_jump_from_a_background_terminal_waits_in_its_state_and_says_so() {
    let mut app = App::new_test_app().unwrap();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    app.dispatch(WidgetAction::SelectTerminal(a));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.md");
    std::fs::write(&path, PLAN).unwrap();
    let tb = b.into_uuid().to_string();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: tb.clone(),
        path,
        at: None,
    });
    assert!(r.ok, "{r:?}");
    load(&mut app, b, markdown(PLAN));
    let r = app.handle_ipc_request(IpcRequest::Goto {
        terminal: tb,
        at: Location::Lines { first: 5, last: 5 },
    });
    let data = r.data.unwrap();
    assert!(
        data.ends_with("\"## overview\" (shown when this terminal is active)"),
        "{data}"
    );
    assert!(app.state().viewer.get(b).unwrap().jump.is_some());
    assert_eq!(app.state().active_terminal, Some(a));
    assert!(
        app.viewer_surface().is_none_or(|s| s.jump.is_none()),
        "the active terminal's surface carries no jump"
    );
}

#[test]
fn open_with_a_location_jumps_without_reloading_the_same_file_and_queues_on_a_new_one() {
    let (mut app, tid, t, path, _dir) = md_app();
    let (g, v) = {
        let s = app.state().viewer.get(tid).unwrap();
        (s.generation, s.version)
    };
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: path.clone(),
        at: Some(Location::Lines { first: 5, last: 5 }),
    });
    assert_eq!(
        r.data.as_deref(),
        Some(format!("{}:5 \"## overview\"", rel("docs/plan.md")).as_str())
    );
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!((s.generation, s.version), (g, v), "no reload");
    assert!(s.jump.is_some());
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: path.clone(),
        at: Some(Location::Lines {
            first: 99,
            last: 99,
        }),
    });
    assert_eq!(
        r.error.as_deref(),
        Some("line 99 is beyond the end of the file (9 lines)")
    );
    let other = path.with_file_name("other.md");
    std::fs::write(&other, "# O\n").unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t.clone(),
        path: other.clone(),
        at: Some(Location::Lines { first: 1, last: 1 }),
    });
    assert_eq!(
        r.data.as_deref(),
        Some(format!("{}:1", rel("docs/other.md")).as_str()),
        "not loaded yet: no line text"
    );
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.path, other);
    assert!(s.jump.is_some());
    let pdf = path.with_file_name("x.pdf");
    std::fs::write(&pdf, noriba_viewer::test_pdf::simple_text(1)).unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: t,
        path: pdf,
        at: Some(Location::Lines { first: 1, last: 1 }),
    });
    assert_eq!(
        r.error.as_deref(),
        Some("a PDF is addressed by page (p.3), not by line")
    );
    assert_eq!(
        app.state().viewer.get(tid).unwrap().path,
        other,
        "a refused open does not open"
    );
}

#[test]
fn find_in_markdown_lists_jumps_and_steps() {
    let (mut app, tid, t, _, _dir) = md_app();
    app.test_set_viewer_declared(Some(tid));
    let plan = rel("docs/plan.md");
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "OVERVIEW".into(),
        list: false,
        nth: None,
    });
    let data = r.data.unwrap();
    assert!(
        data.starts_with(&format!(
            "1 match for \"OVERVIEW\" in {plan}\n1  {plan}:5  "
        )),
        "{data}"
    );
    assert!(
        data.ends_with(&format!("\njumped to #1 ({plan}:5)")),
        "{data}"
    );
    assert_eq!(
        app.state()
            .viewer
            .get(tid)
            .unwrap()
            .jump
            .as_ref()
            .unwrap()
            .target,
        JumpTarget::Lines {
            first: 5,
            last: 5,
            text: Some("overview".into())
        }
    );
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t.clone(),
        forward: true,
    });
    assert_eq!(r.error.as_deref(), Some("no more matches (1 of 1)"));
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "the".into(),
        list: true,
        nth: None,
    });
    assert!(!r.data.unwrap().contains("jumped"));
    assert_eq!(
        app.state()
            .viewer
            .get(tid)
            .unwrap()
            .find
            .as_ref()
            .unwrap()
            .current,
        None
    );
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t.clone(),
        forward: true,
    });
    assert!(
        r.data.unwrap().starts_with("jumped to #1 of "),
        "--next after --list goes to #1"
    );
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "zzz".into(),
        list: false,
        nth: None,
    });
    assert_eq!(r.error.as_deref(), Some("no matches for \"zzz\""));
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "the".into(),
        list: false,
        nth: Some(7),
    });
    assert_eq!(r.error.as_deref(), Some("match 7 does not exist (1 match)"));
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "zzz".into(),
        list: false,
        nth: None,
    });
    assert!(!r.ok);
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t,
        forward: false,
    });
    assert_eq!(
        r.error.as_deref(),
        Some("no previous find"),
        "a failed find clears the session (§2.5 item 2)"
    );
}

#[test]
fn find_steps_both_ways_and_searches_again_after_a_reload() {
    let (mut app, tid, t, _, _dir) = md_app();
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "##".into(),
        list: false,
        nth: Some(2),
    });
    let data = r.data.unwrap();
    assert!(data.starts_with("2 matches for \"##\" in "), "{data}");
    assert!(
        data.ends_with(&format!("jumped to #2 ({}:9)", rel("docs/plan.md"))),
        "{data}"
    );
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t.clone(),
        forward: false,
    });
    assert!(
        r.data
            .unwrap()
            .starts_with(&format!("jumped to #1 of 2 ({}:5)  ", rel("docs/plan.md")))
    );
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t.clone(),
        forward: false,
    });
    assert_eq!(r.error.as_deref(), Some("already at the first match"));
    // The file changed: `--next` searches the new text first.
    load(&mut app, tid, markdown("## a\n## b\n## c\n"));
    let r = app.handle_ipc_request(IpcRequest::FindStep {
        terminal: t,
        forward: true,
    });
    assert!(
        r.data
            .unwrap()
            .starts_with(&format!("jumped to #2 of 3 ({}:2)  ", rel("docs/plan.md")))
    );
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(s.find.as_ref().unwrap().version, s.version);
}

#[test]
fn a_pdf_find_is_refused_off_screen_parked_on_screen_and_answered_by_the_page() {
    let (mut app, tid, t, _, dir) = md_app();
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    let find = |q: &str| IpcRequest::Find {
        terminal: t.clone(),
        query: q.into(),
        list: false,
        nth: None,
    };
    let r = app.handle_ipc_request(find("fox"));
    assert_eq!(
        r.error.as_deref(),
        Some(
            "the PDF is not on screen (switch to this terminal and show the window), so it cannot be searched"
        )
    );
    app.test_set_viewer_declared(Some(tid));
    let rx = app.test_park_request(find("fox"));
    assert!(rx.try_recv().is_err(), "parked");
    let (req, v) = {
        let s = app.state().viewer.get(tid).unwrap();
        let p = s.page_request.clone().unwrap();
        assert_eq!(
            p.kind,
            PageRequestKind::FindInPdf {
                query: "fox".into()
            }
        );
        (p.req, s.version)
    };
    let result = |req: u64, version: u64| {
        format!(
            r#"{{"kind":"find-result","req":{req},"version":{version},"matches":[{{"page":2,"excerpt":"…fox…","start":{{"item":1,"offset":0}},"end":{{"item":1,"offset":3}}}}],"truncated":false}}"#
        )
    };
    app.on_viewer_message(&result(req + 100, v));
    app.on_viewer_message(&result(req, v + 100));
    assert!(rx.try_recv().is_err(), "another req or version is ignored");
    app.on_viewer_message(&result(req, v));
    assert_eq!(
        rx.recv().unwrap().data.as_deref(),
        Some("1 match for \"fox\" in x.pdf\n1  x.pdf p.2  …fox…\njumped to #1 (x.pdf p.2)")
    );
    let s = app.state().viewer.get(tid).unwrap();
    assert_eq!(
        s.jump.as_ref().unwrap().target,
        JumpTarget::PdfMatch {
            page: 2,
            start: TextPos { item: 1, offset: 0 },
            end: TextPos { item: 1, offset: 3 }
        }
    );
    assert!(s.page_request.is_none(), "answered");
    // A second parked request is not answered by a stale result.
    let rx2 = app.test_park_request(find("dog"));
    app.on_viewer_message(&result(req, v));
    assert!(rx2.try_recv().is_err());
    // Nothing answers: the deadline does.
    let rx3 = app.test_park_request(IpcRequest::Outline { terminal: t });
    app.expire_page_requests_at(Instant::now() + Duration::from_secs(31));
    assert_eq!(
        rx3.recv().unwrap().error.as_deref(),
        Some("the viewer page did not answer")
    );
    assert_eq!(
        rx2.recv().unwrap().error.as_deref(),
        Some("the viewer page did not answer")
    );
}

#[test]
fn a_pdf_find_or_outline_is_refused_at_once_while_the_window_is_hidden() {
    let (mut app, tid, t, _, dir) = md_app();
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    // The last frame declared the page, then the window was hidden: Phase B
    // no longer runs, so the page could never be asked.
    app.test_set_viewer_declared(Some(tid));
    const HIDDEN: &str = "the PDF is not on screen (switch to this terminal and show the window), so it cannot be searched";
    for occluded in [false, true] {
        app.state_mut().window_state.minimized = !occluded;
        app.state_mut().window_state.occluded = occluded;
        let rx = app.test_park_request(IpcRequest::Find {
            terminal: t.clone(),
            query: "fox".into(),
            list: false,
            nth: None,
        });
        assert_eq!(rx.try_recv().unwrap().error.as_deref(), Some(HIDDEN));
        let rx = app.test_park_request(IpcRequest::Outline {
            terminal: t.clone(),
        });
        assert_eq!(rx.try_recv().unwrap().error.as_deref(), Some(HIDDEN));
        assert!(app.state().viewer.get(tid).unwrap().page_request.is_none());
    }
}

#[test]
fn outline_comes_from_the_markdown_text_or_says_why_not() {
    let (mut app, tid, t, _, dir) = md_app();
    let outline = |app: &mut App| {
        app.handle_ipc_request(IpcRequest::Outline {
            terminal: t.clone(),
        })
    };
    assert_eq!(
        outline(&mut app).data.as_deref(),
        Some("1  # Title\n5  ## Overview\n9  ## End")
    );
    reopen(
        &mut app,
        tid,
        &dir,
        "src/main.rs",
        DocContent::Code {
            text: "fn main() {}\n".into(),
            language: "rust",
            highlight: true,
        },
    );
    assert_eq!(
        outline(&mut app).data.as_deref(),
        Some("no outline (source file)")
    );
    reopen(&mut app, tid, &dir, "flat.md", markdown("just text\n"));
    assert_eq!(
        outline(&mut app).data.as_deref(),
        Some("no outline (no headings)")
    );
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    app.test_set_viewer_declared(Some(tid));
    let v = app.state().viewer.get(tid).unwrap().version;
    let outline_result = |app: &mut App, items: &str| {
        let req = app
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .page_request
            .clone()
            .unwrap();
        assert_eq!(req.kind, PageRequestKind::Outline);
        app.on_viewer_message(&format!(
            r#"{{"kind":"outline-result","req":{},"version":{v},"items":{items}}}"#,
            req.req
        ));
    };
    let rx = app.test_park_request(IpcRequest::Outline {
        terminal: t.clone(),
    });
    outline_result(
        &mut app,
        r#"[{"level":1,"title":"Chapter One","page":1},{"level":1,"title":"Chapter Two","page":2},{"level":2,"title":"Section 2.1","page":2},{"level":2,"title":"Lost","page":null}]"#,
    );
    assert_eq!(
        rx.recv().unwrap().data.as_deref(),
        Some("p.1  Chapter One\np.2  Chapter Two\np.2    Section 2.1\np.?    Lost")
    );
    let rx = app.test_park_request(IpcRequest::Outline { terminal: t });
    outline_result(&mut app, "[]");
    assert_eq!(
        rx.recv().unwrap().data.as_deref(),
        Some("no outline (the PDF has no bookmarks)")
    );
}

#[test]
fn status_reports_the_lines_or_page_on_screen() {
    let (mut app, tid, t, path, dir) = md_app();
    let status = |app: &mut App| {
        app.handle_ipc_request(IpcRequest::ViewStatus {
            terminal: t.clone(),
            slot: None,
        })
    };
    let plan = rel("docs/plan.md");
    assert_eq!(
        status(&mut app).data,
        Some(format!("{plan} (Markdown, 9 lines; not shown yet)"))
    );
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.2,"version":{v},"first_line":3,"last_line":9}}"#
    ));
    assert_eq!(
        app.state().viewer.get(tid).unwrap().lines_on_screen,
        Some((3, 9))
    );
    assert_eq!(
        status(&mut app).data,
        Some(format!("{plan}:3-9 (Markdown, 9 lines)"))
    );
    let code: String = (1..=210).map(|i| format!("line {i}\n")).collect();
    reopen(
        &mut app,
        tid,
        &dir,
        "src/main.rs",
        DocContent::Code {
            text: code,
            language: "rust",
            highlight: true,
        },
    );
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.0,"version":{v},"first_line":1,"last_line":38}}"#
    ));
    assert_eq!(
        status(&mut app).data,
        Some(format!("{} (Rust, 210 lines)", rel("src/main.rs:1-38")))
    );
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    assert_eq!(
        status(&mut app).data.as_deref(),
        Some("x.pdf (PDF; not shown yet)")
    );
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(
        r#"{{"kind":"pdf-position","version":{v},"page":3,"pages":120,"y_ratio":0.0}}"#
    ));
    assert_eq!(
        status(&mut app).data.as_deref(),
        Some("x.pdf p.3 of 120 (PDF)")
    );
    app.open_viewer(tid, path);
    assert_eq!(status(&mut app).data, Some(format!("{plan} (loading)")));
    let r = app.handle_ipc_request(IpcRequest::Find {
        terminal: t.clone(),
        query: "x".into(),
        list: false,
        nth: None,
    });
    assert_eq!(
        r.error.as_deref(),
        Some("the document is still loading, retry")
    );
}

/// Review fix (Task 4): through the real IPC server and the Phase A pump, a
/// parked request that the page never answers reaches the client as "the
/// viewer page did not answer", not as the server's own "not responding";
/// parking arms a frame deadline so the expiry runs on time.
#[test]
fn an_unanswered_pdf_find_reaches_the_cli_as_did_not_answer() {
    use std::io::{BufRead, BufReader, Write};

    let (mut app, tid, t, _, dir) = md_app();
    reopen(&mut app, tid, &dir, "x.pdf", pdf());
    app.test_set_viewer_declared(Some(tid));
    app.test_set_page_reply_wait(Duration::from_millis(300));
    let key = format!("nav{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let endpoint = if cfg!(windows) {
        noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id())
    } else {
        std::env::temp_dir()
            .join(noriba_viewer::protocol::ipc_endpoint_name(
                &key,
                std::process::id(),
            ))
            .display()
            .to_string()
    };
    let server = crate::viewer::ipc::IpcServer::start(endpoint).unwrap();
    let ep = server.endpoint().to_string();
    app.test_set_viewer_ipc(server);
    let line = noriba_viewer::protocol::encode_request(&IpcRequest::Find {
        terminal: t,
        query: "fox".into(),
        list: false,
        nth: None,
    })
    .unwrap();
    let client = std::thread::spawn(move || {
        #[cfg(windows)]
        let mut s = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&ep)
            .unwrap();
        #[cfg(unix)]
        let mut s = std::os::unix::net::UnixStream::connect(&ep).unwrap();
        s.write_all(line.as_bytes()).unwrap();
        let mut out = String::new();
        BufReader::new(s).read_line(&mut out).unwrap();
        out
    });
    let started = Instant::now();
    let mut parked_at = None;
    while !client.is_finished() {
        assert!(started.elapsed() < Duration::from_secs(3), "no answer");
        app.sync_viewer_requests();
        if parked_at.is_none()
            && let Some(p) = app.state().viewer.get(tid).unwrap().page_request.clone()
        {
            parked_at = Some(p.req);
            let deadline = app.viewer_page_requests[0].0.deadline;
            assert_eq!(
                app.frame_deadlines.earliest(),
                Some(deadline),
                "parking asks for a frame at the deadline"
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(parked_at.is_some(), "the find was parked for the page");
    let resp = noriba_viewer::protocol::decode_response(client.join().unwrap().trim_end()).unwrap();
    assert_eq!(
        resp.error.as_deref(),
        Some("the viewer page did not answer")
    );
    assert!(app.state().viewer.get(tid).unwrap().page_request.is_none());
    assert!(started.elapsed() < Duration::from_secs(3));
}
