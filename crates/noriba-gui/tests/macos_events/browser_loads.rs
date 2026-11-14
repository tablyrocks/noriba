//! #169: the loads noriba itself starts in a browser page (an opened URL,
//! the header's Back / Forward / Reload, the reload after a data clear)
//! and the ones a page starts by itself, as the download flood gate and
//! "Clear browser data" tell them apart.

use super::browser::{SlowServer, Web, page};
use super::browser_data::{attachment, cookie_routes, names, stop_the_page, wait_for_clear};
use noriba_gui::browser::event::BrowserCommand;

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
                     setTimeout(() => location.reload(), 300);</script>",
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
    // Back: the page it brings may download once without a press ...
    w.command(BrowserCommand::Back);
    w.until_url("/a");
    w.eval("location.href = '/f'; 1");
    w.until("the download after Back", |w| {
        names(&w.downloads).len() == 3
    });
    // ... and so may the one Forward brings, once.
    w.command(BrowserCommand::Forward);
    w.until("the download after Forward", |w| {
        names(&w.downloads).len() == 4
    });
    more(&w, 6);
    assert_eq!(names(&w.downloads).len(), 4, "{:?}", names(&w.downloads));
    stop_the_page(&w);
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
    // What the page then starts by itself is refused.
    w.eval("location.href = '/f1'; 1");
    w.until_notice("Blocked a download");
    assert_eq!(names(&w.downloads), vec!["one.txt", "two.txt"]);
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
