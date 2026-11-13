//! #169: a joined, screen-sharing terminal with a browser page publishes only
//! its terminal grid and terminal list to a mirror subscriber; the page's
//! title, URL and downloads never leave the machine (spec §4 [remote view],
//! [leaks to other views]).

use std::time::{Duration, Instant};

use noriba_messaging::mirror::MirrorFrame;

use super::mirror_publish::{connect_v2, fixture, wait_for_viewer};
use crate::browser::event::BrowserEvent;

const NEEDLES: [&str; 4] = ["SECRET-TITLE", "secret.example", "SECRET-FILE", "s3cret"];

#[test]
fn a_page_title_url_and_download_never_reach_the_mirror_list_or_screen() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, fake) = fixture();
    app.test_disable_viewer_watch();

    // A page whose title, URL and saved file carry the needles.
    let url = noriba_viewer::web::WebUrl::parse("https://secret.example/p?token=s3cret").unwrap();
    app.open_url_in_browser(tid, url);
    let g = app.state().browser.get(tid).unwrap().generation;
    app.on_browser_event(tid, g, BrowserEvent::TitleChanged("SECRET-TITLE".into()));
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Navigated {
            url: "https://secret.example/inner?token=s3cret".into(),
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
    app.resize(1600, 900);
    app.render().expect("render");
    // Positive controls: every needle is on the page side, so a missing one
    // in the mirror means something.
    let page = app.state().browser.get(tid).unwrap();
    assert_eq!(page.title, "SECRET-TITLE");
    assert!(
        page.url.as_str().contains("s3cret"),
        "{:?}",
        page.url.as_str()
    );
    assert!(
        page.notice
            .as_ref()
            .is_some_and(|n| n.text.contains("SECRET-FILE")),
        "{:?}",
        page.notice
    );
    let header = format!("{:?}", app.test_browser_header_view(tid).unwrap());
    assert!(header.contains("secret"), "{header}");

    // A subscriber announcing 0.5.25 is sent `TerminalsV2` (see `connect_v2`).
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    c.send(&MirrorFrame::Wants {
        terminals: vec![tid.into_uuid().into_bytes()],
    });
    let end = Instant::now() + Duration::from_secs(3);
    while app
        .messaging_hosts()
        .values()
        .next()
        .unwrap()
        .mirror_wants()
        .is_empty()
    {
        assert!(Instant::now() < end, "the Wants never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }
    fake.lock().unwrap().push_incoming(b"visible-grid-text\r\n");
    app.test_pump_all_sessions();
    app.sync_mirror_publish(Instant::now());
    app.sync_mirror_publish(Instant::now() + Duration::from_millis(150));

    let mut frames = Vec::new();
    while let Some(f) = c.recv_timeout(Duration::from_millis(500)) {
        frames.push(f);
    }
    // Screens are cell-per-character, so their rows are joined into text
    // first (a needle would never match across cells in the Debug form).
    let mut all = format!("{frames:?}");
    for f in &frames {
        if let MirrorFrame::Screen { rows, .. } = f {
            for (_, row) in rows {
                all.push_str(
                    &row.cells
                        .iter()
                        .map(|c| c.text.as_str())
                        .collect::<String>(),
                );
                all.push(' ');
            }
        }
    }
    // Positive controls: the list and the screen did go out.
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, MirrorFrame::TerminalsV2 { .. })),
        "no terminal list was published: {all}"
    );
    assert!(
        frames
            .iter()
            .any(|f| matches!(f, MirrorFrame::Screen { .. }))
            && all.contains("visible-grid-text"),
        "no screen with the grid text was published: {all}"
    );
    for n in NEEDLES {
        assert!(!all.contains(n), "{n} reached the mirror: {all}");
    }
}
