//! #169: the loads noriba itself starts in a browser page (an opened URL,
//! the header's Back / Forward / Reload, the reload after a data clear)
//! and the ones a page starts by itself, as the download flood gate and
//! "Clear browser data" tell them apart.

use super::browser::{Route, SlowServer, Web, page};
use super::browser_data::{attachment, cookie_routes, names, stop_the_page, wait_for_clear};
use noriba_gui::browser::event::BrowserCommand;
use objc2_foundation::NSObjectProtocol;

pub fn a_page_that_reloads_itself_gets_one_download() {
    // Every document starts a download and then reloads itself.
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/loop",
                page(
                    "Loop",
                    "<script>sessionStorage.n = Number(sessionStorage.n || 0) + 1; \
                     const f = document.createElement('iframe'); f.style.display = 'none'; \
                     f.src = '/f'; document.body.appendChild(f); \
                     if (!sessionStorage.stop) setTimeout(() => location.reload(), 300);</script>",
                ),
            ),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    let documents =
        |w: &Web| -> u32 { w.eval("Number(sessionStorage.n || 0)").parse().unwrap_or(0) };
    let more = |w: &Web, n: u32| {
        let from = documents(w);
        w.until("the page reloaded itself again", |w| {
            documents(w) >= from + n
        });
        w.settle(300);
    };
    w.eval("location.href = '/loop'; 1");
    more(&w, 6);
    assert_eq!(names(&w.downloads), vec!["f.txt"], "one download only");
    assert_eq!(w.page().notice.as_deref(), Some("Blocked a download"));
    // Back and Reload in the header are the user's: the page starts over,
    // once for each.
    w.command(BrowserCommand::Reload);
    w.until("the download after Reload", |w| {
        names(&w.downloads).len() == 2
    });
    more(&w, 6);
    assert_eq!(names(&w.downloads).len(), 2, "{:?}", names(&w.downloads));
    // (The page stops reloading itself now: a reload of its own made just
    // after Back was asked for would take its place.)
    w.eval("sessionStorage.stop = 1; 1");
    w.settle(600);
    let reloads = documents(&w);
    w.settle(600);
    assert_eq!(documents(&w), reloads, "the page still reloads itself");
    // Back: the page it brings may download once without a press ...
    w.command(BrowserCommand::Back);
    w.until_url("/a");
    w.eval("location.href = '/f'; 1");
    w.until("the download after Back", |w| {
        names(&w.downloads).len() == 3
    });
    // ... and so may the one Forward brings, once. (It comes back as it
    // was left, without running its script again.)
    w.command(BrowserCommand::Forward);
    w.until_url("/loop");
    let again = "{ const f = document.createElement('iframe'); f.style.display = 'none'; \
         f.src = '/f'; document.body.appendChild(f); } 1";
    w.eval(again);
    w.until("the download after Forward", |w| {
        names(&w.downloads).len() == 4
    });
    // What that page then starts by itself is refused again.
    let tid = w.tid;
    w.h.with_app(|a| a.test_clear_browser_notice(tid));
    w.eval(
        "{ const f = document.createElement('iframe'); f.style.display = 'none'; \
         f.src = '/f'; document.body.appendChild(f); } 1",
    );
    w.until_notice("Blocked a download");
    w.settle(300);
    assert_eq!(names(&w.downloads).len(), 4, "{:?}", names(&w.downloads));
    stop_the_page(&w);
}

/// A page that starts a download as soon as it is loaded.
const DOWNLOADS_ON_LOAD: &str = "<script>{ const f = document.createElement('iframe'); \
    f.style.display = 'none'; f.src = '/f'; document.body.appendChild(f); }</script>";

pub fn the_reload_after_a_crash_gives_the_page_no_new_download() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/greedy", page("Greedy", DOWNLOADS_ON_LOAD)),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    // The user opens the page: its one download runs.
    w.open_url("/greedy");
    w.until("the page's download", |w| names(&w.downloads).len() == 1);
    let seq = w.page().document_seq;
    // Its process ends (a page can crash itself): noriba reloads it once
    // by itself, and that is not the user asking for anything.
    let tid = w.tid;
    w.h.with_app(|a| a.test_clear_browser_notice(tid));
    w.services().test_browser_process_terminated(w.tid);
    w.until("the page is back", |w| {
        let p = w.page();
        p.document_seq > seq && !p.loading
    });
    w.until_notice("Blocked a download");
    w.settle(300);
    assert_eq!(names(&w.downloads), vec!["f.txt"], "a file per crash");
    // The user's own Reload is asked for.
    w.command(BrowserCommand::Reload);
    w.until("the download after the user's Reload", |w| {
        names(&w.downloads).len() == 2
    });
    stop_the_page(&w);
}

pub fn a_file_noriba_opens_is_saved_whatever_the_page_shown_does() {
    // Page A used its one download and keeps trying, every 100 ms.
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            (
                "/busy",
                page(
                    "Busy",
                    "<script>window.__n = 0; setInterval(() => { window.__n++; \
                     const f = document.createElement('iframe'); f.style.display = 'none'; \
                     f.src = '/f'; document.body.appendChild(f); }, 100);</script>",
                ),
            ),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    w.open_url("/busy");
    w.until("the page's own download", |w| {
        names(&w.downloads) == ["f.txt"]
    });
    w.until_eval("window.__n > 5", "true");
    // The user opens a file that takes a while to answer: it is saved
    // when it comes, and A gets nothing of what that load is owed, before
    // or after. (WebKit holds the timers of the page shown back while the
    // load noriba started is on its way, so A cannot even try meanwhile;
    // the rule that keeps the two apart is tested in `download_flood`.)
    let late = SlowServer::start("s");
    w.open_absolute(&late.url("/late"));
    w.until("the opened file", |w| {
        names(&w.downloads).contains(&"late.txt".to_owned())
    });
    let tries: u32 = w.eval("window.__n").parse().unwrap();
    w.until("the page kept trying", |w| {
        w.eval("window.__n").parse::<u32>().unwrap() >= tries + 8
    });
    w.settle(300);
    assert_eq!(names(&w.downloads), vec!["f.txt", "late.txt"]);
    assert_eq!(
        std::fs::read_to_string(w.downloads.join("late.txt")).unwrap(),
        "the user's"
    );
    stop_the_page(&w);
}

pub fn a_crash_while_noriba_loads_leaves_the_reload_no_credit() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/greedy", page("Greedy", DOWNLOADS_ON_LOAD)),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    w.open_url("/greedy");
    w.until("the page's download", |w| names(&w.downloads) == ["f.txt"]);
    let seq = w.page().document_seq;
    // The user opens another URL, which never answers; before it commits
    // the page's process ends (a page can bring that about by itself).
    let slow = SlowServer::start("s");
    w.open_absolute(&slow.url("/slow-b"));
    w.until("the request for B", |_| slow.hits("/slow-b") == 1);
    let tid = w.tid;
    w.h.with_app(|a| a.test_clear_browser_notice(tid));
    // A real end of the process (WebKit's own test hook, the one that
    // also reports it): a dead process reports no failed navigation for
    // the load that was on its way.
    let view = w.services().test_browser_page(w.tid).unwrap();
    assert!(
        view.respondsToSelector(objc2::sel!(_killWebContentProcessAndResetState)),
        "WebKit has no hook to end the page's process"
    );
    // SAFETY: the web view answers the selector, which takes no argument
    // and returns nothing.
    let () = unsafe { objc2::msg_send![&*view, _killWebContentProcessAndResetState] };
    // noriba reloads the page once by itself: what the user's load was
    // owed is not handed to the page that comes back.
    w.until("the page is back", |w| {
        let p = w.page();
        p.document_seq > seq && !p.loading
    });
    w.until_notice("Blocked a download");
    w.settle(300);
    assert_eq!(names(&w.downloads), vec!["f.txt"], "an unasked download");
    stop_the_page(&w);
}

pub fn a_redirected_file_noriba_opens_is_saved() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/greedy", page("Greedy", DOWNLOADS_ON_LOAD)),
            (
                "/f",
                attachment("attachment; filename=\"f.txt\"", "payload"),
            ),
            // A release link: it answers with a redirect to where the file
            // really is (a CDN, a presigned URL).
            ("/release", Route::redirect("/cdn/file?sig=1")),
            (
                "/cdn/file",
                attachment("attachment; filename=\"asked.txt\"", "the user's"),
            ),
        ],
        "/a",
    );
    w.until_url("/a");
    // The page used its one download.
    w.open_url("/greedy");
    w.until("the page's download", |w| names(&w.downloads) == ["f.txt"]);
    // The user opens the release link: the file is saved although the
    // download is made from the address the redirect led to. And again.
    w.open_url("/release");
    w.until_notice("Saved asked.txt");
    w.open_url("/release");
    w.until_notice("Saved asked (1).txt");
    assert_eq!(
        names(&w.downloads),
        vec!["asked (1).txt", "asked.txt", "f.txt"]
    );
    stop_the_page(&w);
}

pub fn a_clear_reloads_the_page_shown_not_where_a_link_was_going() {
    let w = Web::open(&cookie_routes(), "/a");
    w.until_url("/a");
    // The user browsed on from the page that was opened ...
    w.eval("location.href = '/b'; 1");
    w.until_url("/b");
    let slow = SlowServer::start("s");
    // ... and the page is going somewhere else (a link) when the data is
    // cleared: the page shown is reloaded. Not the URL once opened, and
    // noriba does not ask again for where the page was going.
    w.eval(&format!("location.href = '{}'; 1", slow.url("/slow-x")));
    w.until("the request of the page", |_| slow.hits("/slow-x") == 1);
    let loads = |w: &Web, path: &str| w.http.hits().iter().filter(|h| *h == path).count();
    let (a, b) = (loads(&w, "/a"), loads(&w, "/b"));
    w.services().request_clear_browser_data();
    wait_for_clear(&w);
    w.until("the page shown is reloaded", |w| loads(w, "/b") == b + 1);
    w.until_url("/b");
    w.settle(300);
    assert_eq!(loads(&w, "/a"), a, "the URL once opened was loaded");
    assert_eq!(slow.hits("/slow-x"), 1, "noriba asked for it again");
}

pub fn urls_noriba_opens_are_asked_for() {
    let w = Web::open(
        &[
            ("/a", page("A", "a")),
            ("/f1", attachment("attachment; filename=\"one.txt\"", "1")),
            ("/f2", attachment("attachment; filename=\"two.txt\"", "2")),
        ],
        "/a",
    );
    w.until_url("/a");
    // Two URLs opened one after the other (the CLI, a clicked link) that
    // are both downloads: neither commits a document, both are saved.
    w.open_url("/f1");
    w.until_notice("Saved one.txt");
    w.open_url("/f2");
    w.until_notice("Saved two.txt");
    assert_eq!(names(&w.downloads), vec!["one.txt", "two.txt"]);
    // The files the user opened did not use up the page's own one
    // download; what it starts after that is refused.
    w.eval("location.href = '/f1'; 1");
    w.until_notice("Saved one (1).txt");
    w.eval("location.href = '/f2'; 1");
    w.until_notice("Blocked a download");
    assert_eq!(
        names(&w.downloads),
        vec!["one (1).txt", "one.txt", "two.txt"]
    );
}

pub fn a_page_on_its_way_goes_there_again_after_a_clear() {
    let w = Web::open(&cookie_routes(), "/a");
    w.until_url("/a");
    let slow = SlowServer::start("s");
    // The page is on its way to B (which never answers) when the data is
    // cleared: B is asked for again, and A is not brought back.
    w.open_absolute(&slow.url("/slow-b"));
    w.until("the request for B", |_| slow.hits("/slow-b") == 1);
    let loads_of_a = w.http.hits().iter().filter(|h| *h == "/a").count();
    w.services().request_clear_browser_data();
    wait_for_clear(&w);
    w.until("B is asked for again", |_| slow.hits("/slow-b") == 2);
    w.settle(400);
    assert_eq!(
        w.http.hits().iter().filter(|h| *h == "/a").count(),
        loads_of_a,
        "the page it was leaving was loaded again"
    );
}
