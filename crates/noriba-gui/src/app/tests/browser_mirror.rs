//! #169: a joined, screen-sharing terminal with a browser page publishes only
//! its terminal grid and terminal list to a mirror subscriber; the page's
//! title, URL and downloads never leave the machine (spec §4 [remote view],
//! [leaks to other views]).

use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::mirror::MirrorFrame;
use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::browser::event::BrowserEvent;
use crate::messaging::mirror_test_client::TestMirrorClient;

const PASS: &str = "mirror-pass";
const NEEDLES: [&str; 4] = ["SECRET-TITLE", "secret.example", "SECRET-FILE", "s3cret"];

#[test]
fn a_page_title_url_and_download_never_reach_the_mirror_list_or_screen() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let pid = app.state().active_project.expect("seeded project");
    app.state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .unwrap()
        .passcode = Some(PASS.into());
    let (tid, fake) = app.test_seed_fake_session();
    let resp = app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: tid.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");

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
    // Positive control: the page's own header carries them.
    let state = format!("{:?}", app.test_browser_header_view(tid).unwrap());
    assert!(state.contains("secret"), "{state}");

    let host = app.messaging_hosts().values().next().expect("a host");
    let key = MasterKey::derive(host.project_name(), PASS);
    let mut c =
        TestMirrorClient::connect_with_version(host.listener_port(), &key, [7; 16], "0.5.25");
    let end = Instant::now() + Duration::from_secs(3);
    while app.messaging_hosts().values().next().unwrap().viewers() == 0 {
        assert!(Instant::now() < end, "the subscriber never registered");
        std::thread::sleep(Duration::from_millis(10));
    }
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
