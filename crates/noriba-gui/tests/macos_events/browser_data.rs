//! #169: what a browser page leaves behind and what goes away with it:
//! downloads (spec §4 [downloads]), "Clear browser data" (spec §5.8), the
//! page's lifetime (spec §5.7: released with its terminal's web slot) and a
//! crashed page (spec §5.10).

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::browser::{Route, SlowServer, Web, page};
use super::browser_focus::click_page;
use noriba_gui::browser::event::{BrowserCommand, BrowserEvent};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::side_effects::{self, SideEffect};
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::state::modal::ModalForm;
use noriba_viewer::protocol::Slot;
use objc2::rc::{Weak, autoreleasepool};
use objc2_web_kit::WKWebView;

pub fn attachment(disposition: &str, body: &str) -> Route {
    Route {
        status: 200,
        headers: vec![
            ("Content-Type".into(), "application/octet-stream".into()),
            ("Content-Disposition".into(), disposition.into()),
        ],
        body: body.as_bytes().to_vec(),
    }
}

/// The names in `dir`, sorted (empty when it does not exist).
pub fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Whether `path` carries the `com.apple.quarantine` noriba itself set
/// (its value names the agent; WebKit's own mark does not name noriba).
fn quarantined(path: &Path) -> bool {
    let name = CString::new("com.apple.quarantine").unwrap();
    let path = CString::new(path.as_os_str().as_bytes()).unwrap();
    let mut value = [0u8; 512];
    // SAFETY: valid NUL-terminated strings and a buffer of the given size.
    let len = unsafe {
        libc::getxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    usize::try_from(len).is_ok_and(|n| String::from_utf8_lossy(&value[..n]).contains(";noriba;"))
}

/// The staging folders downloads leave in the temp folder.
fn staging_folders() -> usize {
    names(&std::env::temp_dir())
        .iter()
        .filter(|n| n.starts_with("noriba-download-"))
        .count()
}

fn download_modal(w: &Web) -> bool {
    w.h.with_app(|a| {
        matches!(
            a.modal_stack().last().map(|m| &m.form),
            Some(ModalForm::BrowserDownload { .. })
        )
    })
}

pub fn a_download_is_saved_quarantined_under_a_sanitized_name_and_never_opened() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/f",
                attachment("attachment; filename=\"../../evil.txt\"", "payload"),
            ),
            (
                "/bidi",
                attachment(
                    "attachment; filename*=UTF-8''report%E2%80%AEfdp.txt",
                    "payload",
                ),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    let seq = w.page().document_seq;
    let staged = staging_folders();
    side_effects::take_for_test();
    w.eval("location.href = '/f'; 1");
    // WebKit hands `.._.._evil.txt` (separators already replaced); noriba
    // drops the leading dots, so nothing hidden and nothing outside.
    w.until_notice("Saved _.._evil.txt");
    let saved = w.downloads.join("_.._evil.txt");
    assert_eq!(
        names(&w.downloads),
        vec!["_.._evil.txt"],
        "inside the folder only"
    );
    assert!(
        !w.downloads.parent().unwrap().join("evil.txt").exists(),
        "the name escaped the download folder"
    );
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "payload");
    assert!(quarantined(&saved), "com.apple.quarantine is set");
    assert_eq!(staging_folders(), staged, "the staging folder is gone");
    // The page stayed where it was: a download starts no document.
    assert_eq!(w.page().url, w.http.url("/a"));
    assert_eq!(w.page().document_seq, seq);
    assert_eq!(w.services().test_browser_active_downloads(), 0);

    // The same name again gets a number; the first file is not touched.
    // (Beyond a document's first download each one needs the user's press.)
    std::fs::write(&saved, "mine now").unwrap();
    click_page(&w);
    w.eval("location.href = '/f'; 1");
    w.until_notice("Saved _.._evil (1).txt");
    assert_eq!(
        names(&w.downloads),
        vec!["_.._evil (1).txt", "_.._evil.txt"]
    );
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "mine now");
    assert!(quarantined(&w.downloads.join("_.._evil (1).txt")));

    // A name WebKit passes on as it is (a right-to-left override hidden in
    // it) is cleaned by noriba before anything is written.
    click_page(&w);
    w.eval("location.href = '/bidi'; 1");
    w.until_notice("Saved reportfdp.txt");
    assert!(names(&w.downloads).contains(&"reportfdp.txt".to_string()));
    click_page(&w);
    w.eval("location.href = '/f'; 1");
    w.until_notice("Saved _.._evil (2).txt");

    // "Show in folder" selects the file; nothing was ever opened.
    let tid = w.tid;
    w.h.with_app(|a| a.dispatch(WidgetAction::BrowserNoticeAction(tid)));
    let effects: Vec<SideEffect> = side_effects::take_for_test()
        .into_iter()
        .filter(|e| {
            matches!(
                e,
                SideEffect::RevealPath(_)
                    | SideEffect::OpenPath(_)
                    | SideEffect::OpenFolder(_)
                    | SideEffect::OpenUrl(_)
            )
        })
        .collect();
    assert_eq!(
        effects,
        vec![SideEffect::RevealPath(w.downloads.join("_.._evil (2).txt"))]
    );
}

pub fn a_download_link_to_page_made_content_is_saved_and_never_shown() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let seq = w.page().document_seq;
    // A page offers content it made itself (`blob:`) through a link with
    // the `download` attribute: it is saved, the page does not navigate.
    w.eval(
        "{ const a = document.createElement('a'); \
         a.href = URL.createObjectURL(new Blob(['made here'], { type: 'text/plain' })); \
         a.download = '../note.txt'; document.body.appendChild(a); a.click(); } 1",
    );
    w.until("the saved notice", |w| {
        w.page().notice.is_some_and(|n| n.starts_with("Saved "))
    });
    let saved = names(&w.downloads);
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(
        saved[0].ends_with("note.txt") && !saved[0].starts_with('.'),
        "{saved:?}"
    );
    let path = w.downloads.join(&saved[0]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "made here");
    assert!(quarantined(&path));
    assert_eq!(w.page().url, w.http.url("/a"));
    assert_eq!(w.page().document_seq, seq);
    assert_eq!(w.eval("document.title"), "\"A\"");
}

pub fn an_executable_download_asks_and_discard_leaves_nothing() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/setup",
                attachment("attachment; filename=\"setup.dmg\"", "app"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    let staged = staging_folders();
    let services = w.services();
    w.eval("location.href = '/setup'; 1");
    w.until("the download asks", download_modal);
    w.h.wait_for_sheets(1);
    assert_eq!(services.test_browser_held_downloads().len(), 1);
    w.settle(300);
    assert!(
        names(&w.downloads).is_empty(),
        "nothing is saved before Save"
    );

    // Discard: nothing is left, anywhere.
    let request = services.test_browser_held_downloads()[0];
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: false,
    });
    w.h.with_app(|a| a.test_pop_modal());
    w.until("the download is gone", |w| {
        w.services().test_browser_active_downloads() == 0
    });
    w.settle(300);
    assert!(
        names(&w.downloads).is_empty(),
        "a discarded download left a file"
    );
    assert_eq!(staging_folders(), staged, "the staging folder is gone");
    assert!(services.test_browser_held_downloads().is_empty());
    // A second answer for it changes nothing.
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: true,
    });
    w.settle(200);
    assert!(names(&w.downloads).is_empty());

    // Save: the file arrives, quarantined.
    click_page(&w);
    w.eval("location.href = '/setup'; 1");
    w.until("the download asks again", download_modal);
    let request = services.test_browser_held_downloads()[0];
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: true,
    });
    w.h.with_app(|a| a.test_pop_modal());
    w.until_notice("Saved setup.dmg");
    assert_eq!(names(&w.downloads), vec!["setup.dmg"]);
    assert!(quarantined(&w.downloads.join("setup.dmg")));
    assert_eq!(staging_folders(), staged);
}

pub fn a_held_download_is_discarded_once_when_its_page_crashes_closes_or_the_app_quits() {
    for how in ["crash", "replace", "close", "quit"] {
        let w = Web::open(
            &[
                ("/a", page("A", "a")),
                ("/b", page("B", "b")),
                (
                    "/setup",
                    attachment("attachment; filename=\"setup.dmg\"", "app"),
                ),
            ],
            "/a",
        );
        w.until_url("/a");
        let staged = staging_folders();
        let services = w.services();
        w.eval("location.href = '/setup'; 1");
        w.until("the download is held", |w| {
            !w.services().test_browser_held_downloads().is_empty()
        });
        match how {
            "crash" => services.test_browser_process_terminated(w.tid),
            "replace" => {
                w.open_url("/b");
                w.until_url("/b");
            }
            "close" => {
                let tid = w.tid;
                w.h.with_app(|a| a.close_pane(tid, Some(Slot::Web)));
                w.until("the page is gone", |w| {
                    w.services().test_browser_page_count() == 0
                });
            }
            _ => services.test_shutdown_browser(),
        }
        w.settle(300);
        assert!(
            services.test_browser_held_downloads().is_empty(),
            "{how}: a download is still held"
        );
        assert_eq!(services.test_browser_active_downloads(), 0, "{how}");
        assert!(names(&w.downloads).is_empty(), "{how}: a file was saved");
        assert_eq!(staging_folders(), staged, "{how}: a staging folder is left");
    }
}

/// When the top download confirmation started its Save guard.
fn guard_started(w: &Web) -> std::time::Instant {
    w.h.with_app(|a| match a.modal_stack().last().map(|m| &m.form) {
        Some(ModalForm::BrowserDownload { opened_at, .. }) => *opened_at,
        _ => panic!("no download confirmation on top"),
    })
}

pub fn the_save_guard_restarts_when_the_download_sheet_is_shown() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/setup",
                attachment("attachment; filename=\"setup.dmg\"", "app"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    w.h.take_dispatched();
    w.eval("location.href = '/setup'; 1");
    w.until("the download asks", download_modal);
    w.h.wait_for_sheets(1);
    // Attaching the sheet told the App, which starts the guard over.
    assert!(
        w.h.take_dispatched()
            .contains(&PendingInput::ModalSurfacesChanged)
    );
    // The sheet is shown later still (AppKit had kept it behind another
    // sheet): the guard starts over once more, so a click made before it
    // appeared cannot save the file.
    let backdated = std::time::Instant::now() - noriba_gui::state::modal::SAVE_GUARD * 4;
    w.h.with_app(|a| {
        if let Some(ModalForm::BrowserDownload { opened_at, .. }) =
            a.modal_stack_mut().last_mut().map(|m| &mut m.form)
        {
            *opened_at = backdated;
        }
    });
    let sheet = w.h.sheet(0).expect("the confirmation's sheet");
    let object: &objc2::runtime::AnyObject = &sheet;
    // SAFETY: an immutable AppKit notification name, posted with the sheet
    // as its object (what AppKit itself posts).
    unsafe {
        objc2_foundation::NSNotificationCenter::defaultCenter().postNotificationName_object(
            objc2_app_kit::NSWindowDidBecomeKeyNotification,
            Some(object),
        );
    }
    w.h.pump();
    assert!(guard_started(&w) > backdated, "the guard restarted");
    w.h.with_app(|a| a.dispatch(WidgetAction::ModalPrimary));
    w.settle(200);
    assert!(download_modal(&w), "an early Save was ignored");
    assert_eq!(w.services().test_browser_held_downloads().len(), 1);
    assert!(names(&w.downloads).is_empty());
}

/// Ask for the executable download once more. `true`: the App asked the
/// user (answered here with Discard); `false`: it discarded it unasked.
fn asks_for_download(w: &Web) -> bool {
    asks_after(w, "location.href = '/setup'; 1")
}

/// A click on a `download` link to content the page made, named `tool.command`.
const DOWNLOAD_LINK: &str = "{ const a = document.createElement('a'); \
    a.href = URL.createObjectURL(new Blob(['#!/bin/sh'], { type: 'text/plain' })); \
    a.download = 'tool.command'; document.body.appendChild(a); a.click(); } 1";

/// Run `js` (which starts an executable download). `true`: the App asked
/// the user (answered here with Discard); `false`: it discarded it unasked.
fn asks_after(w: &Web, js: &str) -> bool {
    w.take_events();
    // The user's press: without one only a document's first download runs.
    click_page(w);
    w.eval(js);
    let mut confirmed = false;
    w.until("the download reaches the App", |w| {
        confirmed |= w
            .take_events()
            .iter()
            .any(|e| matches!(e, BrowserEvent::DownloadConfirm { .. }));
        confirmed
    });
    w.settle(200);
    if !download_modal(w) {
        return false;
    }
    let request = w.services().test_browser_held_downloads()[0];
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: false,
    });
    w.h.with_app(|a| a.test_pop_modal());
    w.until("the download is gone", |w| {
        w.services().test_browser_active_downloads() == 0
    });
    true
}

pub fn repeated_download_navigations_hit_the_gate_and_only_a_page_load_resets_it() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/b", page("B", "b")),
            (
                "/setup",
                attachment("attachment; filename=\"setup.dmg\"", "app"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    let seq = w.page().document_seq;
    // A document may ask three times; a download navigation never commits,
    // so it starts no document and the count goes on.
    for i in 0..3 {
        assert!(asks_for_download(&w), "download {i} asked");
    }
    assert!(!asks_for_download(&w), "the fourth was discarded unasked");
    assert_eq!(w.page().document_seq, seq);
    // A same-document change does not reset it either.
    w.eval("history.pushState({}, '', '/pushed'); location.hash = 'frag'; 1");
    w.until("the URL followed", |w| {
        w.page().url.ends_with("/pushed#frag")
    });
    assert_eq!(w.page().document_seq, seq, "pushState started a document");
    assert!(!asks_for_download(&w), "pushState reset the download count");
    // A real page load does.
    w.eval("location.href = '/b'; 1");
    w.until_url("/b");
    assert!(w.page().document_seq > seq);
    assert!(asks_for_download(&w), "a new document may ask again");
    assert!(names(&w.downloads).is_empty());
}

pub fn a_download_link_to_an_executable_type_asks_and_counts_toward_the_gate() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let services = w.services();
    // Held like any executable download: one confirmation, nothing saved.
    w.take_events();
    w.eval(DOWNLOAD_LINK);
    w.until("the download asks", download_modal);
    w.settle(300);
    assert_eq!(
        services.test_browser_held_downloads().len(),
        1,
        "asked once"
    );
    let confirmations = w
        .take_events()
        .iter()
        .filter(|e| matches!(e, BrowserEvent::DownloadConfirm { file_name, .. } if file_name == "tool.command"))
        .count();
    assert_eq!(confirmations, 1, "one DownloadConfirm for tool.command");
    assert!(
        names(&w.downloads).is_empty(),
        "nothing is saved before Save"
    );
    // Save: it arrives quarantined, and the page did not navigate.
    let request = services.test_browser_held_downloads()[0];
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: true,
    });
    w.h.with_app(|a| a.test_pop_modal());
    w.until_notice("Saved tool.command");
    assert_eq!(names(&w.downloads), vec!["tool.command"]);
    assert!(quarantined(&w.downloads.join("tool.command")));
    assert_eq!(w.page().url, w.http.url("/a"));
    // That was the document's first; two more may ask, the fourth may not.
    for i in 1..3 {
        assert!(asks_after(&w, DOWNLOAD_LINK), "download {i} asked");
    }
    assert!(
        !asks_after(&w, DOWNLOAD_LINK),
        "the fourth was discarded unasked"
    );
    assert_eq!(names(&w.downloads), vec!["tool.command"]);
    assert_eq!(services.test_browser_active_downloads(), 0);
}

/// A page that starts a download every 150 ms by itself, in turn an
/// attachment in a hidden frame and a click on a `download` link to
/// content it made, and counts them in `__n`.
const FLOOD: &str = "<script>window.__n = 0; setInterval(() => { \
    if (window.__n++ % 2) { const f = document.createElement('iframe'); f.style.display = 'none'; \
    f.src = '/f'; document.body.appendChild(f); } else { const a = document.createElement('a'); \
    a.href = URL.createObjectURL(new Blob(['made'], { type: 'text/plain' })); a.download = 'b.txt'; \
    document.body.appendChild(a); a.click(); } }, 150);</script>";

/// Leave a page that keeps starting downloads before the test ends: one
/// cancelled at the very end would still be known to the network process
/// when the harness removes the test's data store.
pub fn stop_the_page(w: &Web) {
    w.eval("location.href = '/a'; 1");
    w.until_eval("document.title", "\"A\"");
    w.settle(500);
}

/// Wait until the flood page tried `more` further downloads.
fn flood_tries(w: &Web, more: u32) {
    let from: u32 = w.eval("window.__n").parse().unwrap();
    w.until("the page tried again", |w| {
        w.eval("window.__n").parse::<u32>().unwrap() >= from + more
    });
    w.settle(300);
}

pub fn a_page_cannot_flood_the_download_folder() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/flood", page("Flood", FLOOD)),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    let staged = staging_folders();
    w.eval("location.href = '/flood'; 1");
    w.until_url("/flood");
    // The document's first download runs; the timer gets nothing more.
    flood_tries(&w, 12);
    assert_eq!(names(&w.downloads).len(), 1, "{:?}", names(&w.downloads));
    assert_eq!(w.page().notice.as_deref(), Some("Blocked a download"));
    assert_eq!(w.services().test_browser_active_downloads(), 0);
    assert_eq!(
        staging_folders(),
        staged,
        "a cancelled download staged nothing"
    );
    // A press of the user pays for exactly one more.
    click_page(&w);
    w.until("the download the user asked for", |w| {
        names(&w.downloads).len() == 2
    });
    flood_tries(&w, 8);
    assert_eq!(names(&w.downloads).len(), 2, "{:?}", names(&w.downloads));
    // A document the page loads by itself does not start over.
    w.eval("location.reload(); 1");
    w.settle(700);
    flood_tries(&w, 8);
    assert_eq!(names(&w.downloads).len(), 2, "{:?}", names(&w.downloads));
    // The header's Reload is the user's: one download again, and no more.
    w.command(BrowserCommand::Reload);
    w.until("the reloaded page's download", |w| {
        names(&w.downloads).len() == 3
    });
    flood_tries(&w, 8);
    assert_eq!(names(&w.downloads).len(), 3, "{:?}", names(&w.downloads));
    // A key pressed in the page is the user's action as well.
    let view = w.services().test_browser_page(w.tid).unwrap();
    view.keyDown(&events::key_down(
        w.h.window_number(),
        objc2_app_kit::NSEventModifierFlags::empty(),
        "a",
        "a",
        kc::A,
    ));
    w.until("the download the key asked for", |w| {
        names(&w.downloads).len() == 4
    });
    flood_tries(&w, 8);
    assert_eq!(names(&w.downloads).len(), 4, "{:?}", names(&w.downloads));
    // A page that is not shown gets nothing, even for a press.
    // SAFETY: an immutable AppKit notification name.
    w.h.notify_window(unsafe { objc2_app_kit::NSWindowDidMiniaturizeNotification });
    w.until("the page hides", |w| {
        w.services()
            .test_browser_page(w.tid)
            .is_some_and(|p| p.isHidden())
    });
    w.services().test_browser_user_pressed(w.tid);
    flood_tries(&w, 8);
    assert_eq!(names(&w.downloads).len(), 4, "{:?}", names(&w.downloads));
    stop_the_page(&w);
}

pub fn the_quarantine_origin_is_read_when_the_download_starts() {
    let w = Web::open(&[("/a", page("A", "a")), ("/b", page("B", "b"))], "/a");
    w.until_url("/a");
    let services = w.services();
    // Content the page made itself has no web URL: its origin is the
    // page's, as it is when the download starts.
    w.eval(DOWNLOAD_LINK);
    w.until("the download is held", |w| {
        !w.services().test_browser_held_downloads().is_empty()
    });
    let origin = w
        .http
        .origin
        .rsplit_once(':')
        .map(|(host, _port)| host.to_owned())
        .unwrap();
    assert_eq!(
        services.test_browser_download_origins(),
        vec![Some(origin)],
        "scheme and host only"
    );
}

pub fn content_without_a_web_address_is_quarantined_as_the_document_shown() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    // The page is on its way to another host (which never answers): the
    // web view already names that one.
    let slow = SlowServer::start("s");
    let elsewhere = slow.url("/slow").replace("127.0.0.1", "localhost");
    w.eval(&format!("location.href = '{elsewhere}'; 1"));
    w.until("the request", |_| slow.hits("/slow") == 1);
    // A `data:` download has no web address of its own: its origin is the
    // document that is shown, not where the page is going.
    w.eval(
        "{ const a = document.createElement('a'); a.href = 'data:text/plain,%23!/bin/sh'; \
         a.download = 'tool.command'; document.body.appendChild(a); a.click(); } 1",
    );
    w.until("the download is held", |w| {
        !w.services().test_browser_held_downloads().is_empty()
    });
    assert_eq!(
        w.services().test_browser_download_origins(),
        vec![Some("http://127.0.0.1".to_owned())]
    );
    w.eval("window.stop(); 1");
}

pub fn the_download_confirmation_names_the_file_as_it_will_be_saved() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/setup",
                attachment("attachment; filename=\"setup.dmg\"", "app"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    // A file of that name is already in the folder.
    std::fs::create_dir_all(&w.downloads).unwrap();
    std::fs::write(w.downloads.join("setup.dmg"), "mine").unwrap();
    w.take_events();
    w.eval("location.href = '/setup'; 1");
    let mut asked = None;
    w.until("the download asks", |w| {
        asked = asked.take().or_else(|| {
            w.take_events().into_iter().find_map(|e| match e {
                BrowserEvent::DownloadConfirm { file_name, .. } => Some(file_name),
                _ => None,
            })
        });
        asked.is_some() && download_modal(w)
    });
    assert_eq!(asked.as_deref(), Some("setup (1).dmg"));
    let request = w.services().test_browser_held_downloads()[0];
    w.command(BrowserCommand::ResolveDownload {
        request,
        keep: true,
    });
    w.h.with_app(|a| a.test_pop_modal());
    w.until_notice("Saved setup (1).dmg");
    assert_eq!(names(&w.downloads), vec!["setup (1).dmg", "setup.dmg"]);
    assert_eq!(
        std::fs::read_to_string(w.downloads.join("setup.dmg")).unwrap(),
        "mine"
    );
}

pub fn cookie_routes() -> [(&'static str, Route); 3] {
    let mut set = page("Set", "set");
    set.headers
        .push(("Set-Cookie".into(), "sid=abc; Max-Age=3600; Path=/".into()));
    [
        ("/set", set),
        ("/a", page("A", "a")),
        ("/b", page("B", "b")),
    ]
}

pub fn wait_for_clear(w: &Web) {
    w.until("the clear ran", |w| {
        let s = w.services();
        s.test_browser_clear_data_requests() == 0 && s.test_browser_clears_running() == 0
    });
}

pub fn clear_data_removes_cookies() {
    let w = Web::open(&cookie_routes(), "/set");
    w.until_url("/set");
    w.eval("location.href = '/a'; 1");
    w.until_url("/a");
    assert!(
        w.http.hits().contains(&"cookie /a sid=abc".to_string()),
        "the cookie was stored: {:?}",
        w.http.hits()
    );
    let seq = w.page().document_seq;
    w.services().request_clear_browser_data();
    wait_for_clear(&w);
    assert_eq!(w.services().take_browser_clear_failure(), None);
    // The open page is reloaded after the clear: let that finish first.
    w.until("the page is reloaded", |w| {
        let p = w.page();
        p.document_seq > seq && !p.loading
    });
    w.eval("location.href = '/b'; 1");
    w.until_url("/b");
    let hits = w.http.hits();
    assert!(
        !hits.iter().any(|h| h.starts_with("cookie /b")),
        "a cookie survived the clear: {hits:?}"
    );
    assert_eq!(w.eval("document.cookie"), "\"\"");
}

pub fn clear_data_reloads_the_open_page() {
    let w = Web::open(&cookie_routes(), "/set");
    w.until_url("/set");
    w.eval("location.href = '/a'; 1");
    w.until_url("/a");
    // The open document keeps what it knows in memory.
    w.eval("window.__session = document.cookie; 1");
    assert_eq!(w.eval("window.__session"), "\"sid=abc\"");
    let seq = w.page().document_seq;
    let loads = |w: &Web, what: &str| w.http.hits().iter().filter(|h| *h == what).count();
    let (pages, with_cookie) = (loads(&w, "/a"), loads(&w, "cookie /a sid=abc"));
    w.services().request_clear_browser_data();
    wait_for_clear(&w);
    assert_eq!(w.services().take_browser_clear_failure(), None);
    // The page is loaded again, without the cookie and without its memory.
    w.until("the page is reloaded", |w| {
        let p = w.page();
        p.document_seq > seq && !p.loading
    });
    assert_eq!(w.page().url, w.http.url("/a"));
    assert_eq!(w.eval("typeof window.__session"), "\"undefined\"");
    assert_eq!(w.eval("document.cookie"), "\"\"");
    assert_eq!(loads(&w, "/a"), pages + 1, "loaded once more");
    assert_eq!(
        loads(&w, "cookie /a sid=abc"),
        with_cookie,
        "the reload carried no cookie"
    );
}

pub fn clear_data_works_with_no_page_open() {
    let h = noriba_gui::platform::macos::test_synth::MacHarness::new();
    let services = h.main_window_services();
    services.request_clear_browser_data();
    h.pump_until("the clear ran", |_| {
        services.test_browser_clear_data_requests() == 0
            && services.test_browser_clears_running() == 0
    });
    assert_eq!(services.take_browser_clear_failure(), None);
    assert_eq!(
        services.test_browser_page_count(),
        0,
        "no page was made for it"
    );
    assert_eq!(h.main.container.subviews().count(), 1);
}

pub fn a_new_page_holds_its_first_load_until_the_clear_completes() {
    let w = Web::open_without_waiting(&cookie_routes(), "/a", |h| {
        let s = h.main_window_services();
        s.test_hold_browser_clear(true);
        s.request_clear_browser_data();
    });
    // The page exists, but its first load waits for the clear (which
    // WebKit has finished and the seam holds back).
    w.until("the page and the held clear", |w| {
        let s = w.services();
        s.test_browser_page(w.tid).is_some() && s.test_browser_held_clears() == 1
    });
    w.settle(400);
    assert!(
        !w.http.hits().iter().any(|h| h == "/a"),
        "the page loaded before the data was cleared"
    );
    // A reload meanwhile (the user's, or the App's after a crash) does not
    // start the held load.
    w.command(BrowserCommand::Reload);
    w.services().test_browser_process_terminated(w.tid);
    w.settle(400);
    assert!(
        w.http.hits().is_empty(),
        "a reload loaded the page before the data was cleared: {:?}",
        w.http.hits()
    );
    // A new URL meanwhile replaces the held one: it must not load early,
    // and the old first URL must not come back.
    w.open_url("/b");
    w.settle(400);
    assert!(w.http.hits().is_empty(), "{:?}", w.http.hits());
    w.services().test_release_browser_clear();
    w.until_url("/b");
    assert!(
        !w.http.hits().iter().any(|h| h == "/a"),
        "the old URL loaded"
    );
    // A held first load starts once: it is not reloaded on top, as the
    // pages that were already open are.
    w.settle(400);
    assert_eq!(
        w.http.hits().iter().filter(|h| *h == "/b").count(),
        1,
        "{:?}",
        w.http.hits()
    );
    assert_eq!(w.services().test_browser_clears_running(), 0);
}

pub fn closing_the_web_pane_releases_the_webview() {
    // Everything up to the close runs in a pool of its own, as a turn of
    // the real run loop does: only a weak reference to the web view leaves
    // it, so nothing of the test keeps the view alive.
    let (w, weak): (Web, Weak<WKWebView>) = autoreleasepool(|_| {
        let w = Web::open(&[("/a", page("A", "a")), ("/b", page("B", "b"))], "/a");
        w.until_url("/a");
        let weak = Weak::from_retained(&w.services().test_browser_page(w.tid).unwrap());
        assert_eq!(w.h.main.container.subviews().count(), 2);
        let tid = w.tid;
        w.h.with_app(|a| a.close_pane(tid, Some(Slot::Web)));
        w.until("the page is gone", |w| {
            w.services().test_browser_page_count() == 0
        });
        (w, weak)
    });
    assert_eq!(
        w.h.main.container.subviews().count(),
        1,
        "removed from the view tree"
    );
    w.until("the WKWebView is deallocated", |_| {
        autoreleasepool(|_| weak.load().is_none())
    });
    // The frame that follows the close does not bring it back.
    w.settle(300);
    assert_eq!(w.services().test_browser_page_count(), 0);

    // Opening again makes a fresh page.
    w.open_url("/b");
    w.until_url("/b");
    assert_eq!(w.services().test_browser_page_count(), 1);

    // The host's own `Close` while the App still declares the page: the
    // declaration left in the slot does not remake it.
    w.command(BrowserCommand::Close);
    w.until("the page is gone again", |w| {
        w.services().test_browser_page_count() == 0
    });
    w.settle(400);
    assert_eq!(
        w.services().test_browser_page_count(),
        0,
        "a stale declaration remade the closed page"
    );
}

pub fn closing_the_terminal_releases_the_webview() {
    let (w, weak): (Web, Weak<WKWebView>) = autoreleasepool(|_| {
        let w = Web::open(&[("/a", page("A", "a"))], "/a");
        w.until_url("/a");
        let weak = Weak::from_retained(&w.services().test_browser_page(w.tid).unwrap());
        assert_eq!(w.h.main.container.subviews().count(), 2);
        let tid = w.tid;
        w.h.with_app(|a| a.close_terminal(tid));
        w.until("the page is gone", |w| {
            w.services().test_browser_page_count() == 0
        });
        (w, weak)
    });
    assert_eq!(
        w.h.main.container.subviews().count(),
        1,
        "removed from the view tree"
    );
    w.until("the WKWebView is deallocated", |_| {
        autoreleasepool(|_| weak.load().is_none())
    });
    w.settle(300);
    assert_eq!(w.services().test_browser_page_count(), 0);
    w.services().test_shutdown_browser();
    w.settle(200);
    assert_eq!(w.services().test_browser_page_count(), 0);
}

pub fn closing_one_terminal_leaves_another_terminals_webview_intact() {
    let (w, weak_a): (Web, Weak<WKWebView>) = autoreleasepool(|_| {
        let w = Web::open(&[("/a", page("A", "a")), ("/b", page("B", "b"))], "/a");
        w.until_url("/a");
        let weak_a = Weak::from_retained(&w.services().test_browser_page(w.tid).unwrap());
        let other = w.other;
        let url_b = noriba_viewer::web::WebUrl::parse(&w.http.url("/b")).unwrap();
        w.h.with_app(|a| {
            a.set_active_terminal(other);
            a.open_url_in_browser(other, url_b);
        });
        w.until("page B", |w| {
            w.services().test_browser_page(other).is_some()
                && w.h
                    .with_app(|a| a.test_browser_page(other).is_some_and(|p| p.title == "B"))
        });
        assert_eq!(w.services().test_browser_page_count(), 2);
        let tid = w.tid;
        w.h.with_app(|a| a.close_terminal(tid));
        w.until("one page remains", |w| {
            w.services().test_browser_page_count() == 1
        });
        (w, weak_a)
    });
    w.until("closed terminal's WKWebView is deallocated", |_| {
        autoreleasepool(|_| weak_a.load().is_none())
    });
    let other = w.other;
    assert!(w.services().test_browser_page(other).is_some());
    let services = w.services();
    let eval_id = services.test_browser_eval(other, "document.title");
    assert_ne!(eval_id, 0, "other terminal's WKWebView must remain ready");
    let mut title = None;
    w.until("other WKWebView script result", |_| {
        title = services.test_browser_eval_result(eval_id);
        title.is_some()
    });
    assert_eq!(title.as_deref(), Some("\"B\""));
    services.test_shutdown_browser();
    w.settle(200);
    assert_eq!(services.test_browser_page_count(), 0);
}

pub fn shutdown_releases_every_page_and_a_queued_turn_recreates_none() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    // A turn is queued (a new declaration), then the host shuts down.
    w.open_url("/a");
    w.h.render();
    w.services().test_shutdown_browser();
    w.settle(300);
    assert_eq!(w.services().test_browser_page_count(), 0);
    assert_eq!(w.h.main.container.subviews().count(), 1);
}

pub fn a_crashed_page_reloads_once_then_hides_behind_the_body_text() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let loads = |w: &Web| w.http.hits().iter().filter(|h| h.as_str() == "/a").count();
    assert_eq!(loads(&w), 1);
    let services = w.services();
    let hidden = |w: &Web| {
        w.services()
            .test_browser_page(w.tid)
            .is_some_and(|p| p.isHidden())
    };
    // The first termination: the App asks for one reload.
    services.test_browser_process_terminated(w.tid);
    w.until("the reload", |w| loads(w) == 2);
    assert!(!hidden(&w));
    // Another one right after: the App gives up; the page hides so the
    // body text and its Reload button are reachable.
    services.test_browser_process_terminated(w.tid);
    w.until("the page hides", hidden);
    assert_eq!(loads(&w), 2, "no second automatic reload");
    // The body's Reload button tries again and the page comes back.
    let tid = w.tid;
    w.h.with_app(|a| a.dispatch(WidgetAction::BrowserReload(tid)));
    w.until("the page is back", |w| loads(w) == 3 && !hidden(w));
}

pub fn a_minimized_window_hides_the_page() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let hidden = |w: &Web| {
        w.services()
            .test_browser_page(w.tid)
            .is_some_and(|p| p.isHidden())
    };
    // SAFETY: immutable AppKit notification names.
    let (mini, demini) = unsafe {
        (
            objc2_app_kit::NSWindowDidMiniaturizeNotification,
            objc2_app_kit::NSWindowDidDeminiaturizeNotification,
        )
    };
    w.h.notify_window(mini);
    w.until("the page hides", hidden);
    w.h.notify_window(demini);
    w.until("the page shows again", |w| !hidden(w));
}
