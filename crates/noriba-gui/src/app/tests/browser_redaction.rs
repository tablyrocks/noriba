//! #169 Task 11: what the logs and the other surfaces may carry of a page
//! (spec §4 [secrets], [leaks to other views]).

use std::io::Write;
use std::sync::{Arc, Mutex};

use tracing_subscriber::fmt::MakeWriter;

use crate::app::App;
use crate::browser::event::BrowserEvent;
use crate::state::ids::TerminalId;

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Capture {
    type Writer = Capture;
    fn make_writer(&'a self) -> Capture {
        self.clone()
    }
}

/// Runs `f` with every tracing event (down to TRACE) captured as text.
fn captured(f: impl FnOnce()) -> String {
    let cap = Capture::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(cap.clone())
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, f);
    let bytes = cap.0.lock().unwrap().clone();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn app_with_viewer() -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, "/w/x.md".into(), true);
    (app, tid)
}

const SECRET_URL: &str = "https://a.example/p?token=s3cret";

fn assert_clean(log: &str) {
    assert!(!log.contains("s3cret"), "the query reached the log: {log}");
    assert!(!log.contains("/p"), "the path reached the log: {log}");
}

#[test]
fn logs_never_carry_query_or_path() {
    let (mut app, tid) = app_with_viewer();
    let log = captured(|| {
        // A message that does not decode, with a URL in it.
        app.on_viewer_message(&format!(
            r#"{{"kind":"link","href":"{SECRET_URL}","source":"gopher"}}"#
        ));
        // A link that opens, then one that asks.
        app.on_viewer_message(&format!(
            r#"{{"kind":"link","href":"{SECRET_URL}","text":"{SECRET_URL}","source":"markdown"}}"#
        ));
        app.on_viewer_message(&format!(
            r#"{{"kind":"link","href":"{SECRET_URL}","text":"x","source":"markdown"}}"#
        ));
        // The OS opener refuses a URL it will not launch, and a good one.
        app.window().open_url("https://a.example/p?token=s3cret\"x");
        app.window().open_url(SECRET_URL);
        app.window().open_url("not a url?token=s3cret/p");
        // Neither a page message nor a link: only its size may be logged.
        app.on_viewer_message(&format!(r#"{{"kind":"nope","href":"{SECRET_URL}"}}"#));
    });
    assert_clean(&log);
    assert!(
        log.contains("ignored viewer message"),
        "the ignored-message line never ran: {log}"
    );
    assert!(
        log.contains("https://a.example"),
        "the host is what is logged"
    );
    // The page did open (the open log carries the host only).
    assert!(app.state().browser.get(tid).is_some());
}

#[test]
fn an_unparsable_url_is_logged_as_invalid() {
    let (app, _) = app_with_viewer();
    let log = captured(|| app.window().open_url("not a url?token=s3cret/p"));
    assert!(log.contains("<invalid url>"), "{log}");
    assert_clean(&log);
}

/// The text the sidebar rows, rail tiles, preview cards and headings carry.
fn sidebar_and_preview_text(app: &mut App) -> String {
    use crate::widget_tree::node::WidgetNode;
    let tree = app.test_build_widget_tree();
    let mut out = String::new();
    let mut push = |s: &str| {
        out.push_str(s);
        out.push(char::from(10));
    };
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar {
                tiles,
                current,
                elsewhere,
                current_heading,
                elsewhere_heading,
                ..
            } => {
                tiles.iter().for_each(|t| push(&t.name));
                for row in current.iter().chain(elsewhere) {
                    push(&row.name);
                    row.secondary.iter().for_each(|t| push(t));
                    row.trailing.iter().for_each(|t| push(t));
                }
                current_heading.iter().for_each(|t| push(t));
                elsewhere_heading.iter().for_each(|t| push(t));
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                cards.iter().for_each(|c| push(&c.name));
            }
            _ => {}
        }
    }
    out
}

#[test]
fn page_title_and_url_never_reach_sidebar_previews_tray_or_notifications() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.resize(1600, 900);
    app.render().expect("render");
    let url = noriba_viewer::web::WebUrl::parse("https://secret.example/").unwrap();
    app.open_url_in_browser(tid, url);
    let g = app.state().browser.get(tid).unwrap().generation;
    app.on_browser_event(tid, g, BrowserEvent::TitleChanged("SECRET-TITLE".into()));
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Navigated {
            url: "https://secret.example/inner".into(),
            can_go_back: false,
            can_go_forward: false,
            security: crate::browser::state::Security::Https,
        },
    );
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::DownloadSaved {
            file_name: "SECRET-FILE.pdf".into(),
            path: "C:/Downloads/SECRET-FILE.pdf".into(),
        },
    );
    app.render().expect("render");
    let needles = ["SECRET-TITLE", "secret.example", "SECRET-FILE"];

    // Positive control: the page's own header carries them.
    let header = format!("{:?}", app.test_browser_header_view(tid).unwrap());
    assert!(header.contains("secret"), "{header}");
    // Every needle is on the page side, so its absence elsewhere means something.
    let page = app.state().browser.get(tid).unwrap();
    assert_eq!(page.title, "SECRET-TITLE");
    assert!(page.url.as_str().contains("secret.example"));
    assert!(
        page.notice
            .as_ref()
            .is_some_and(|n| n.text.contains("SECRET-FILE")),
        "{:?}",
        page.notice
    );

    // The sidebar rows, rail tiles, preview cards and headings.
    let rows = sidebar_and_preview_text(&mut app);
    // The tray / menu bar summary (its rows are tooltips and popup text).
    let tray = format!(
        "{:?}",
        crate::status_item::summary::build_status_summary(
            &crate::status_item::summary::SummaryInput {
                state: &app.state,
                sessions: &app.sessions,
                wait_texts: &app.last_wait_text,
                hide_body: false,
            },
            std::time::Instant::now(),
        )
    );
    // The OS notifications posted for the frames so far.
    app.test_run_notification_syncs();
    let notes = format!("{:?}", app.window().test_os_notify_commands());
    for n in needles {
        assert!(!rows.contains(n), "{n} reached the sidebar: {rows}");
        assert!(!tray.contains(n), "{n} reached the tray: {tray}");
        assert!(!notes.contains(n), "{n} reached a notification: {notes}");
    }
    // The OS window title is the literal "noriba" set once at creation
    // (no code path sets it from page text; checked by reading the sources
    // in the report).
}
