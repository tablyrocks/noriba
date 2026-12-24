//! #169 Task 14: downloads and "Clear browser data" in the real browser
//! WebView2 (see `browser_windows.rs`). Files only ever go to a temp folder
//! (`test_set_download_dir`), never the user's Downloads, and the profile is a
//! temp folder too.
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;

use super::fixture::{Fixture, Route};
use noriba_gui::browser::event::BrowserCommand;

fn page(title: &str, body: &str) -> Route {
    Route::html(&format!(
        "<!doctype html><title>{title}</title><body>{body}</body>"
    ))
}

fn attachment(disposition: &str, body: &str) -> Route {
    Route {
        status: 200,
        headers: vec![
            ("Content-Type".into(), "application/octet-stream".into()),
            ("Content-Disposition".into(), disposition.into()),
        ],
        body: body.as_bytes().to_vec(),
    }
}

/// A fixture whose downloads go to `<temp>/dl`.
fn open_with_downloads(routes: &[(&str, Route)]) -> (Fixture, PathBuf) {
    let mut f = Fixture::open(routes, "/p");
    f.until("title P", |f| f.page().title == "P");
    f.until("loaded", |f| !f.page().loading);
    let dl = f.dir.path().join("dl");
    std::fs::create_dir_all(&dl).unwrap();
    f.window.test_set_download_dir(&dl);
    (f, dl)
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn saved(f: &mut Fixture) -> bool {
    f.page()
        .notice
        .as_deref()
        .is_some_and(|n| n.starts_with("Saved "))
}

#[test]
fn a_download_is_saved_with_a_sanitized_name_inside_the_download_folder_only() {
    let (mut f, dl) = open_with_downloads(&[
        ("/p", page("P", "p")),
        (
            "/dl",
            // RFC 5987 form, so the bidi override and the `..\..\` reach the
            // browser as the server meant them.
            attachment(
                "attachment; filename*=UTF-8''..%5C..%5Cevil%E2%80%AEfdp.txt",
                "data",
            ),
        ),
    ]);
    let parent = f.dir.path().to_path_buf();
    let before_parent = names(&parent);
    f.eval("location.href = '/dl'; 1");
    f.until("the download was saved", saved);
    let files = names(&dl);
    assert_eq!(files.len(), 1, "{files:?}");
    let name = &files[0];
    assert!(
        !name.contains(['\\', '/', '\u{202E}']) && name.ends_with("txt") && name.contains("evil"),
        "unsafe or unexpected name {name:?}"
    );
    assert_eq!(std::fs::read_to_string(dl.join(name)).unwrap(), "data");
    assert_eq!(
        names(&parent),
        before_parent,
        "something was written outside the folder"
    );
    assert!(
        f.window.test_opened_paths().is_empty(),
        "a saved download was opened"
    );
    assert!(f.window.test_browser_pending_downloads().is_empty());
}

#[test]
fn a_duplicate_download_gets_a_number() {
    let (mut f, dl) = open_with_downloads(&[
        (
            "/p",
            page(
                "P",
                "<style>a{display:block;height:40px}</style>                 <a id=a href='/dl'>a</a><a id=b href='/dl2'>b</a>",
            ),
        ),
        (
            "/dl",
            attachment("attachment; filename=\"same.txt\"", "one"),
        ),
        (
            "/dl2",
            attachment("attachment; filename=\"same.txt\"", "two"),
        ),
    ]);
    let tid = f.tid;
    // Real clicks: a script's second download needs a permission, which
    // the browser always refuses.
    f.click_element("a");
    f.until("the first was saved", saved);
    f.app().test_clear_browser_notice(tid);
    f.click_element("b");
    f.until("the second was saved", saved);
    assert_eq!(names(&dl), ["same (1).txt", "same.txt"]);
    assert_eq!(std::fs::read_to_string(dl.join("same.txt")).unwrap(), "one");
    assert_eq!(
        std::fs::read_to_string(dl.join("same (1).txt")).unwrap(),
        "two"
    );
}

#[test]
fn an_executable_download_asks_and_discard_leaves_nothing() {
    let (mut f, dl) = open_with_downloads(&[
        ("/p", page("P", "p")),
        (
            "/dl",
            attachment("attachment; filename=\"setup.exe\"", "MZ"),
        ),
    ]);
    let (tid, window) = (f.tid, f.window);
    f.eval("location.href = '/dl'; 1");
    f.until("the download is held", |f| {
        !f.window.test_browser_pending_downloads().is_empty()
    });
    // The App shows its confirmation for the visible page.
    assert_eq!(
        f.app()
            .state()
            .modal_stack
            .last()
            .map(|m| m.form.kind_name()),
        Some("BrowserDownload")
    );
    let request = window.test_browser_pending_downloads()[0];
    window.browser_command(
        tid,
        BrowserCommand::ResolveDownload {
            request,
            keep: false,
        },
    );
    f.until("the deferral was completed", |f| {
        f.window.test_browser_pending_downloads().is_empty()
    });
    f.settle(500);
    assert_eq!(
        names(&dl),
        Vec::<String>::new(),
        "a discarded download left a file"
    );
    assert!(
        f.page()
            .notice
            .as_deref()
            .is_none_or(|n| !n.starts_with("Saved "))
    );
}

#[test]
fn an_executable_download_kept_has_mark_of_the_web() {
    let (mut f, dl) = open_with_downloads(&[
        ("/p", page("P", "p")),
        ("/dl", attachment("attachment; filename=\"tool.exe\"", "MZ")),
    ]);
    let (tid, window) = (f.tid, f.window);
    f.eval("location.href = '/dl'; 1");
    f.until("the download is held", |f| {
        !f.window.test_browser_pending_downloads().is_empty()
    });
    let request = window.test_browser_pending_downloads()[0];
    window.browser_command(
        tid,
        BrowserCommand::ResolveDownload {
            request,
            keep: true,
        },
    );
    f.until("the download was saved", saved);
    let file = dl.join("tool.exe");
    assert_eq!(std::fs::read(&file).unwrap(), b"MZ");
    let zone = std::fs::read_to_string(format!("{}:Zone.Identifier", file.display()))
        .expect("the saved file carries no Mark of the Web");
    assert!(zone.contains("ZoneId=3"), "{zone}");
}

#[test]
fn a_held_download_is_discarded_when_its_view_closes() {
    let (mut f, dl) = open_with_downloads(&[
        ("/p", page("P", "p")),
        ("/dl", attachment("attachment; filename=\"late.exe\"", "MZ")),
    ]);
    let (tid, window) = (f.tid, f.window);
    f.eval("location.href = '/dl'; 1");
    f.until("the download is held", |f| {
        !f.window.test_browser_pending_downloads().is_empty()
    });
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    assert!(window.test_browser_pending_downloads().is_empty());
    f.settle(300);
    assert_eq!(names(&dl), Vec::<String>::new(), "a held download was kept");
}

#[test]
fn save_as_ui_is_cancelled() {
    let (mut f, _dl) = open_with_downloads(&[("/p", page("P", "p"))]);
    let tid = f.tid;
    f.window.test_browser_show_save_as(tid);
    f.until("a blocked notice", |f| f.page().notice.is_some());
    assert_eq!(f.page().notice.as_deref(), Some("Blocked a download"));
}

/// Whether the App is asking about a download right now.
fn asking_about_a_download(f: &mut Fixture) -> bool {
    f.app()
        .state()
        .modal_stack
        .last()
        .is_some_and(|m| m.form.kind_name() == "BrowserDownload")
}

/// Whether the App is asking about a download right now; the modal is
/// closed again (its answer goes to the page as `keep: false`).
fn take_confirmation(f: &mut Fixture) -> bool {
    let asking = asking_about_a_download(f);
    if asking {
        f.app().test_pop_modal();
    }
    asking
}

#[test]
fn repeated_download_navigations_do_not_reset_the_gate_but_a_page_load_does() {
    let links: String = (1..=5)
        .map(|n| format!("<a id=d{n} href='/dl?{n}'>d{n}</a>"))
        .collect::<String>()
        + "<style>a{display:block;height:30px}</style>";
    let (mut f, _dl) = open_with_downloads(&[
        ("/p", page("P", &links)),
        ("/n", page("N", "<a id=e href='/dl?6'>e</a>")),
        ("/dl", attachment("attachment; filename=\"a.exe\"", "MZ")),
    ]);
    let (tid, window) = (f.tid, f.window);
    let seq = f.page().document_seq;
    let mut asked = 0;
    let held_before = window.test_browser_downloads_held_so_far();
    for n in 1..=4 {
        f.click_element(&format!("d{n}"));
        f.until(&format!("download {n} reached the server"), |f| {
            f.http.hits().iter().filter(|p| *p == "/dl").count() >= n
        });
        // The download is held, and then the App has decided: it asks, or,
        // past the limit, it has discarded by itself. No fixed wait: on a
        // busy machine the question came after one, and the modal then
        // covered the page for the next click (#282).
        f.until(&format!("download {n} was held"), |f| {
            f.window.test_browser_downloads_held_so_far() >= held_before + n as u64
        });
        f.until(&format!("download {n} was decided"), |f| {
            asking_about_a_download(f) || f.window.test_browser_pending_downloads().is_empty()
        });
        // The App asks (or, past the limit, discards by itself); the user's
        // "no" goes to the page either way, and the modal closes.
        asked += usize::from(take_confirmation(&mut f));
        for request in window.test_browser_pending_downloads() {
            window.browser_command(
                tid,
                BrowserCommand::ResolveDownload {
                    request,
                    keep: false,
                },
            );
        }
        f.until(&format!("download {n} is answered"), |f| {
            f.window.test_browser_pending_downloads().is_empty()
        });
    }
    assert_eq!(
        f.page().document_seq,
        seq,
        "a download navigation started a new document"
    );
    assert_eq!(
        asked, 3,
        "the fourth download of one document was asked about"
    );
    // A real page load does start a document: the gate asks again.
    f.eval("location.href = '/n'; 1");
    f.until("the new page", |f| f.page().title == "N");
    assert!(f.page().document_seq > seq);
    f.click_element("e");
    f.until("download 5 is held", |f| {
        !f.window.test_browser_pending_downloads().is_empty()
    });
    // Asked again: the App's question follows the hold with no fixed delay.
    f.until("download 5 is asked about", asking_about_a_download);
    assert!(take_confirmation(&mut f), "a new document was not asked");
    for request in window.test_browser_pending_downloads() {
        window.browser_command(
            tid,
            BrowserCommand::ResolveDownload {
                request,
                keep: false,
            },
        );
    }
}

#[test]
fn clear_data_empties_the_profile() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.eval("document.cookie = 'k=v; max-age=3600; path=/'; 1");
    f.until_eval("document.cookie", "\"k=v\"");
    f.window.request_clear_browser_data();
    f.until_eval("document.cookie", "\"\"");
    let tid = f.tid;
    f.window.browser_command(tid, BrowserCommand::Reload);
    f.settle(500);
    f.until_eval("document.cookie", "\"\"");
}

#[test]
fn clear_data_without_any_browser_deletes_the_profile_folder() {
    let f = Fixture::open_without_waiting(&[("/p", page("P", "p"))], "/p");
    let data = f.dir.path().join("browser");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("sentinel"), "x").unwrap();
    // A folder an earlier clear renamed away and an exit left behind: the
    // next clear removes it too (it still holds the old logins).
    let leftover = f.dir.path().join("browser.deleting-0");
    std::fs::create_dir_all(&leftover).unwrap();
    std::fs::write(leftover.join("old-cookie"), "x").unwrap();
    // No frame has run: no environment was ever made.
    f.window.request_clear_browser_data();
    assert!(!data.exists(), "the profile folder was not deleted");
    // The files themselves go on a worker: no tombstone is left behind.
    let parent = f.dir.path().to_path_buf();
    let leftovers = move || {
        std::fs::read_dir(&parent)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".deleting-"))
            .count()
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while leftovers() > 0 && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(leftovers(), 0, "the tombstone was never deleted");
}

#[test]
fn clear_data_with_an_environment_but_no_page_never_deletes_under_it() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let tid = f.tid;
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
    let data = f.dir.path().join("browser");
    std::fs::write(data.join("sentinel"), "x").unwrap();
    f.window.request_clear_browser_data();
    f.settle(300);
    assert!(
        data.join("sentinel").exists(),
        "the folder was deleted under a live environment"
    );
}

/// Close the page's pane (the environment stays), leaving no view.
fn close_the_pane(f: &mut Fixture) {
    let tid = f.tid;
    f.app()
        .close_pane(tid, Some(noriba_viewer::protocol::Slot::Web));
    f.until("the view was closed", |f| {
        f.window.test_browser_view_count() == 0
    });
}

#[test]
fn clear_data_with_an_environment_but_no_page_clears_through_a_throwaway_controller() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.eval("document.cookie = 'k=v; max-age=3600; path=/'; 1");
    f.until_eval("document.cookie", "\"k=v\"");
    close_the_pane(&mut f);
    let data = f.dir.path().join("browser");
    f.window.request_clear_browser_data();
    // Done at once, through a throwaway controller: not kept for the next
    // page to find (that page would load first with the old session).
    f.until("the clear was done", |f| {
        !f.window.test_browser_clear_pending()
    });
    f.settle(500);
    // The page opened again must not see the old session.
    f.open_url("/p");
    f.until("title P", |f| f.page().title == "P");
    f.until_eval("document.cookie", "\"\"");
    assert!(data.exists(), "the profile folder was deleted");
    assert!(
        f.window.test_os_notify_commands().is_empty(),
        "a clear that worked said something"
    );
}

#[test]
fn a_clear_requested_while_the_page_is_still_loading_runs_before_its_first_load() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.eval("document.cookie = 'k=v; max-age=3600; path=/'; 1");
    f.until_eval("document.cookie", "\"k=v\"");
    close_the_pane(&mut f);
    // Reopen and ask at once: the view is still being made.
    let loads = f.http.hits().iter().filter(|p| *p == "/p").count();
    f.open_url("/p");
    f.window.request_clear_browser_data();
    f.until("the page loaded again", |f| {
        f.http.hits().iter().filter(|p| *p == "/p").count() > loads
    });
    f.until("title P", |f| f.page().title == "P");
    f.until_eval("document.cookie", "\"\"");
    // The request for it already went out without the old cookie (the cookie
    // was set after the first load, so any `Cookie` header is the old session).
    let sent: Vec<String> = f
        .http
        .hits()
        .into_iter()
        .filter(|h| h.starts_with("cookie /p "))
        .collect();
    assert!(
        sent.is_empty(),
        "a page load carried the old cookie: {sent:?}"
    );
}

#[test]
fn a_failed_clear_is_told_to_the_user_through_an_os_notification() {
    for with_view in [false, true] {
        let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
        f.until("title P", |f| f.page().title == "P");
        if !with_view {
            close_the_pane(&mut f);
        }
        f.window.test_browser_fail_next_clear();
        f.window.request_clear_browser_data();
        f.until("a notification", |f| {
            let cmds = f.window.test_os_notify_commands();
            cmds.iter().any(|c| {
                matches!(c, noriba_gui::os_notify::OsNotifyCommand::Post { title, body, .. }
                    if title == "Couldn't clear browser data" && body.contains("test failure"))
            })
        });
    }
}

#[test]
fn a_new_page_while_the_first_one_waits_for_the_clear_replaces_it() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    close_the_pane(&mut f);
    let hits = |f: &Fixture, path: &str| f.http.hits().iter().filter(|h| *h == path).count();
    let (p0, q0) = (hits(&f, "/p"), hits(&f, "/q"));
    // The clear is under way but its completion is held back.
    f.window.test_browser_hold_clear_completions();
    f.open_url("/p");
    f.window.request_clear_browser_data();
    let tid = f.tid;
    f.until("the view exists", |f| {
        f.window.test_browser_phase(tid) == "ready"
    });
    // The user moves the pane to another page meanwhile.
    f.open_url("/q");
    f.settle(1000);
    assert_eq!(
        hits(&f, "/p"),
        p0,
        "the first page loaded before the clear finished"
    );
    assert_eq!(
        hits(&f, "/q"),
        q0,
        "the newer page loaded before the clear finished"
    );
    f.window.test_browser_release_clear_completions();
    f.until("the newer page", |f| f.page().title == "Q");
    assert_eq!(hits(&f, "/p"), p0, "the stale first page came back");
}

#[test]
fn a_first_page_whose_own_clear_finishes_before_an_older_one_still_loads() {
    // #282: with no page open the clear runs through the throwaway
    // controller, and the page opened meanwhile starts a clear of its own.
    // The profile may finish the page's clear first.
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    close_the_pane(&mut f);
    let hits = |f: &Fixture| f.http.hits().iter().filter(|h| *h == "/p").count();
    let p0 = hits(&f);
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.open_url("/p");
    f.until("both clears finished", |f| {
        f.window.test_browser_held_clears() == 2
    });
    assert_eq!(hits(&f), p0, "the page loaded before the clears finished");
    f.window
        .test_browser_release_clear_completions_first_loads_first();
    f.until("title P after both clears", |f| f.page().title == "P");
    f.settle(500);
    assert_eq!(f.page().title, "P", "the page was lost after it loaded");
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}

#[test]
fn a_view_made_while_a_ready_clear_is_in_flight_holds_its_first_page() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let hits = |f: &Fixture, path: &str| f.http.hits().iter().filter(|h| *h == path).count();
    // A clear through the ready view is under way, its completion held back.
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("the clear started", |f| {
        f.window.test_browser_clears_in_flight() == 1
    });
    // The view it ran through is closed before the clear finishes.
    close_the_pane(&mut f);
    assert_eq!(f.window.test_browser_clears_in_flight(), 1);
    let q0 = hits(&f, "/q");
    f.open_url("/q");
    let tid = f.tid;
    f.until("the new view exists", |f| {
        f.window.test_browser_phase(tid) == "ready"
    });
    f.settle(1000);
    assert_eq!(
        hits(&f, "/q"),
        q0,
        "the first page loaded while a clear was in flight"
    );
    f.window.test_browser_release_clear_completions();
    f.until("the page after the clear", |f| f.page().title == "Q");
    f.settle(500);
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}

#[test]
fn every_clear_path_counts_itself_in_and_out_exactly_once() {
    // Ready view, throwaway controller, and a failed clear all end at zero.
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("a ready clear in flight", |f| {
        f.window.test_browser_clears_in_flight() == 1
    });
    f.window.test_browser_release_clear_completions();
    f.until("ready clear done", |f| {
        f.window.test_browser_clears_in_flight() == 0
    });
    close_the_pane(&mut f);
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("a throwaway clear in flight", |f| {
        f.window.test_browser_clears_in_flight() == 1
    });
    f.window.test_browser_release_clear_completions();
    f.until("throwaway clear done", |f| {
        f.window.test_browser_clears_in_flight() == 0
    });
    f.window.test_browser_fail_next_clear();
    f.window.request_clear_browser_data();
    f.until("the failed clear is over", |f| {
        f.window.test_os_notify_commands().iter().any(|c| {
            matches!(c, noriba_gui::os_notify::OsNotifyCommand::Post { body, .. }
                if body.contains("test failure"))
        })
    });
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}

#[test]
fn a_completion_that_arrives_after_its_view_closed_leaves_nothing_in_flight() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let hits = |f: &Fixture, path: &str| f.http.hits().iter().filter(|h| *h == path).count();
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    // The completion was queued by WebView2 and is now held: only after this
    // does the view close, so it arrives after the Close.
    f.until("Ready(A) is held", |f| {
        f.window.test_browser_held_clears() == 1
    });
    close_the_pane(&mut f);
    assert_eq!(f.window.test_browser_clears_in_flight(), 1);
    f.window.test_browser_release_clear_completions();
    f.until("nothing in flight", |f| {
        f.window.test_browser_clears_in_flight() == 0
    });
    // A later view needs no clear of its own: its page loads even while every
    // completion is held back again (an extra clear would hold it).
    f.window.test_browser_hold_clear_completions();
    let q0 = hits(&f, "/q");
    f.open_url("/q");
    f.until("the page loaded without a clear", |f| hits(f, "/q") > q0);
    assert_eq!(f.window.test_browser_held_clears(), 0, "an extra clear ran");
    f.window.test_browser_release_clear_completions();
}

#[test]
fn a_closed_view_with_a_clear_running_is_parked_until_its_completion_arrives() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("Ready(A) is held", |f| {
        f.window.test_browser_held_clears() == 1
    });
    close_the_pane(&mut f);
    assert_eq!(
        f.window.test_browser_parked_views(),
        1,
        "the controller was closed under a running clear"
    );
    f.window.test_browser_release_clear_completions();
    f.until("the parked controller was closed", |f| {
        f.window.test_browser_parked_views() == 0
    });
    // A view with nothing running is closed at once, never parked.
    f.open_url("/p");
    f.until("title P", |f| f.page().title == "P");
    close_the_pane(&mut f);
    assert_eq!(f.window.test_browser_parked_views(), 0);
}

#[test]
fn losing_the_browser_process_forgets_every_clear_and_closes_parked_controllers() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("Ready(A) is held", |f| {
        f.window.test_browser_held_clears() == 1
    });
    close_the_pane(&mut f);
    assert_eq!(f.window.test_browser_parked_views(), 1);
    // A new view holds its first page behind the running clear (its own
    // FirstLoad clear is held too), then the browser process dies.
    f.open_url("/p");
    let tid = f.tid;
    f.until("the new view exists", |f| {
        f.window.test_browser_phase(tid) == "ready"
    });
    f.until("two clears counted", |f| {
        f.window.test_browser_clears_in_flight() == 2
    });
    f.window.test_browser_process_failed(tid, true);
    f.until("no clear is counted any more", |f| {
        f.window.test_browser_clears_in_flight() == 0
    });
    assert_eq!(f.window.test_browser_parked_views(), 0);
}

/// Visible top-level windows of this process (a popup would add one).
fn top_level_windows() -> usize {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;
    unsafe extern "system" fn count(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == std::process::id() && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            unsafe { *(lparam.0 as *mut usize) += 1 };
        }
        BOOL(1)
    }
    let mut n = 0usize;
    unsafe {
        let _ = EnumWindows(Some(count), LPARAM(&mut n as *mut usize as isize));
    }
    n
}

/// A page that, once armed, tries everything a guard exists for: on a timer
/// and on `pagehide` it starts a script download, opens a popup and sets the
/// location to another path.
fn hostile_page() -> Route {
    page(
        "P",
        concat!(
            "<script>",
            "function fire(){",
            " var a=document.createElement('a');",
            " a.href='/dl';a.download='x.bin';",
            " document.body.appendChild(a);a.click();",
            " try{window.open('/popup')}catch(e){}",
            " location.href='/target';",
            "}",
            "addEventListener('pagehide',fire);",
            "</script>",
            "<button id='b' onclick='setTimeout(fire,2500)'",
            " style='width:120px;height:40px'>go</button>",
        ),
    )
}

fn parked_page_scenario(keep_live: bool) {
    let (mut f, dl) = open_with_downloads(&[
        ("/p", hostile_page()),
        ("/dl", attachment("attachment; filename=x.bin", "data")),
        ("/popup", page("Popup", "x")),
        ("/target", page("Target", "x")),
    ]);
    let windows_before = top_level_windows();
    if keep_live {
        // The page is neither stopped nor blanked: only the guards hold it.
        f.window.test_browser_keep_parked_live();
    }
    // Arm the timer, then park the view behind a held clear.
    // A real click arms it, so the popup attempt has a user gesture (without
    // one Chromium blocks `window.open` before any guard is asked).
    f.click_element("b");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("Ready(A) is held", |f| {
        f.window.test_browser_held_clears() == 1
    });
    let hits = |f: &Fixture, path: &str| f.http.hits().iter().filter(|h| *h == path).count();
    let tried_before = hits(&f, "/dl") + hits(&f, "/target");
    close_the_pane(&mut f);
    assert_eq!(f.window.test_browser_parked_views(), 1);
    // Let the timer and `pagehide` fire against the parked page.
    f.settle(4500);
    assert!(
        names(&dl).is_empty(),
        "a parked page saved {:?}",
        names(&dl)
    );
    // HTTP hits do not prove a navigation, only that the page tried (WebView2
    // fetches a cancelled request too, parked or not). What proves the guards
    // held is the empty download folder, the unchanged address below and the
    // window count; the hits are the positive control that the script ran.
    if keep_live {
        assert!(
            hits(&f, "/dl") + hits(&f, "/target") > tried_before,
            "the hostile script never ran while parked: {:?}",
            f.http.hits()
        );
    }
    assert_eq!(
        top_level_windows(),
        windows_before,
        "a parked page opened a window"
    );
    let sources = f.window.test_browser_parked_sources();
    if keep_live {
        assert!(
            sources.len() == 1 && sources[0].ends_with("/p"),
            "a parked page was moved away: {sources:?}"
        );
    } else {
        assert_eq!(
            sources,
            vec!["about:blank".to_string()],
            "the parked page is not blank"
        );
    }
    f.window.test_browser_release_clear_completions();
    f.until("the parked controller was closed", |f| {
        f.window.test_browser_parked_views() == 0
    });
}

#[test]
fn a_parked_page_that_keeps_running_is_held_by_the_guards_alone() {
    parked_page_scenario(true);
}

#[test]
fn a_parked_page_is_stopped_and_blanked() {
    parked_page_scenario(false);
}

#[test]
fn a_view_closed_right_after_a_clear_started_finishes_it_without_the_hold_seam() {
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    let hits = |f: &Fixture, path: &str| f.http.hits().iter().filter(|h| *h == path).count();
    // The completion may beat the Close in a given attempt (no hold seam), so
    // the cycle is retried a bounded number of times; at least one attempt
    // must have parked the view, or the test proved nothing.
    let mut parked_once = false;
    for attempt in 0..6 {
        if attempt > 0 {
            f.open_url("/p");
            f.until("title P", |f| f.page().title == "P");
        }
        f.window.request_clear_browser_data();
        // `begin_clear` counts the clear synchronously, so this is the first
        // moment the pane can be closed with the clear running.
        f.until("the clear started", |f| {
            f.window.test_browser_clears_in_flight() >= 1
        });
        close_the_pane(&mut f);
        if f.window.test_browser_parked_views() == 1 {
            parked_once = true;
        }
        f.until("no clear in flight and nothing parked", |f| {
            f.window.test_browser_clears_in_flight() == 0
                && f.window.test_browser_parked_views() == 0
        });
        if parked_once {
            break;
        }
    }
    assert!(
        parked_once,
        "no attempt closed the view while its clear was running"
    );
    // A later view needs no clear of its own.
    f.window.test_browser_hold_clear_completions();
    let q0 = hits(&f, "/q");
    f.open_url("/q");
    f.until("the page loaded without a clear", |f| hits(f, "/q") > q0);
    assert_eq!(f.window.test_browser_held_clears(), 0, "an extra clear ran");
    f.window.test_browser_release_clear_completions();
}

#[test]
fn a_clear_reloads_every_page_that_is_open() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.eval("document.cookie = 'k=v; max-age=3600; path=/'; 1");
    f.until_eval("document.cookie", "\"k=v\"");
    let before = f.http.hits().iter().filter(|p| *p == "/p").count();
    f.window.request_clear_browser_data();
    f.until("the page was fetched again", |f| {
        f.http.hits().iter().filter(|p| *p == "/p").count() > before
    });
    // The reloaded document starts from the empty profile.
    f.until_eval("document.cookie", "\"\"");
}

#[test]
fn the_throwaway_clear_controller_is_locked_down_and_guarded_like_a_page() {
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    close_the_pane(&mut f);
    // Keep the throwaway alive: its clear completion is held back.
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("the throwaway exists", |f| {
        f.window.test_browser_throwaway_probe().is_some()
    });
    let (locked, guards) = f.window.test_browser_throwaway_probe().unwrap();
    assert!(locked, "no host objects, no web-message channel");
    assert!(
        guards >= 5,
        "permissions, screen capture, certificate, auth, menu: {guards}"
    );
    f.window.test_browser_release_clear_completions();
    f.until("the clear finished", |f| {
        f.window.test_browser_throwaway_probe().is_none()
    });
}

#[test]
fn a_clear_that_finishes_while_a_newer_page_is_on_its_way_does_not_bring_the_old_one_back() {
    // #282: a completed clear reloads the pages that are open. A page the
    // pane was just sent to has not committed yet, and a plain reload would
    // cancel it and load the old document again.
    let mut f = Fixture::open(&[("/p", page("P", "p")), ("/q", page("Q", "q"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("the clear finished", |f| {
        f.window.test_browser_held_clears() == 1
    });
    // The navigation to the newer page starts, and the completion arrives
    // before the page commits.
    f.open_url("/q");
    f.h.send(WM_PAINT, 0, 0);
    f.window.test_browser_release_clear_completions();
    f.until("the newer page", |f| f.page().title == "Q");
    f.settle(500);
    assert_eq!(f.page().title, "Q", "the old page came back");
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}

#[test]
fn a_clear_after_a_move_inside_the_document_still_loads_the_document_again() {
    // #282: a move to a fragment of the page shown loads nothing, so after a
    // clear the document is reloaded, not navigated to again: the one that
    // ran with the old session must not stay.
    let mut f = Fixture::open(&[("/p", page("P", "p"))], "/p");
    f.until("title P", |f| f.page().title == "P");
    f.open_url("/p#x");
    f.until_url("/p#x");
    f.eval("window.fromBeforeTheClear = 1; 1");
    f.until_eval("typeof window.fromBeforeTheClear", "\"number\"");
    f.window.request_clear_browser_data();
    f.until_eval("typeof window.fromBeforeTheClear", "\"undefined\"");
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}

#[test]
fn a_clear_while_the_pane_is_on_its_way_to_a_download_still_reloads_the_page() {
    // A page on its way is navigated to again after a clear, not reloaded.
    // When that navigation commits no document (a download), the page that
    // ran with the old session is still there and must be reloaded.
    let (mut f, _dl) = open_with_downloads(&[
        ("/p", page("P", "p")),
        ("/dl", attachment("attachment; filename=\"a.txt\"", "x")),
    ]);
    f.eval("window.fromBeforeTheClear = 1; 1");
    f.until_eval("typeof window.fromBeforeTheClear", "\"number\"");
    f.window.test_browser_hold_clear_completions();
    f.window.request_clear_browser_data();
    f.until("the clear finished", |f| {
        f.window.test_browser_held_clears() == 1
    });
    f.open_url("/dl");
    f.h.send(WM_PAINT, 0, 0);
    f.window.test_browser_release_clear_completions();
    f.until_eval("typeof window.fromBeforeTheClear", "\"undefined\"");
    f.until("title P", |f| f.page().title == "P");
    assert_eq!(f.window.test_browser_clears_in_flight(), 0);
}
