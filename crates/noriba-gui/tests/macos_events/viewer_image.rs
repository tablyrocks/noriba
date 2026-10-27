//! v0.5.26: images in the viewer, in the real WKWebView, mirroring
//! `viewer_image_windows.rs` (spec §9.3): fit without upscaling, zoom past
//! the pane, a reload keeping the zoom, a switch between image terminals and
//! to Markdown, an inert SVG and a file that does not decode. The page is
//! checked through its DOM.

#[path = "../support/image_fixtures.rs"]
mod image_fixtures;

use image_fixtures::{PNG_1X1, PNG_2X1, PNG_40X10, PNG_200X10, PNG_WIDE, SVG_SCRIPTED};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::platform::macos::test_synth::MacHarness;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::state::ViewMode;

use super::viewer::{CHANGE_WAIT, until_eval, until_eval_for, wait_page};
use super::viewer_code::open_viewer_file;

const IMG_W: &str = "document.querySelector('#image img')?.style.width";
const IMG_NATURAL_W: &str = "document.querySelector('#image img')?.naturalWidth";
const OVERFLOW: &str = "document.documentElement.scrollWidth > innerWidth";

/// A Cmd + `KEY` key press in the page (replace KEY).
const CMD_KEY: &str = "dispatchEvent(new KeyboardEvent('keydown', {key:'KEY', metaKey:true})); 1";

/// Whether terminal `tid`'s saved image view satisfies `f`.
fn image_view_is(
    h: &MacHarness,
    tid: TerminalId,
    f: impl Fn(&noriba_gui::viewer::state::ImageView) -> bool,
) -> bool {
    h.with_app(|a| {
        a.state()
            .viewer
            .get(tid)
            .and_then(|s| s.image_view.as_ref())
            .is_some_and(&f)
    })
}

pub fn view066_a_png_opens_fitted_and_reports_its_size() {
    let (h, _, tid) = open_viewer_file("a.png", PNG_1X1);
    until_eval(&h, IMG_NATURAL_W, "1");
    until_eval(&h, IMG_W, "\"1px\"");
    wait_page(&h, "info", |h| {
        image_view_is(h, tid, |v| (v.width, v.height, v.zoom) == (1, 1, None))
    });
}

pub fn view066_zooming_past_fit_widens_the_image() {
    let (h, _, tid) = open_viewer_file("wide.png", PNG_WIDE);
    until_eval(&h, IMG_NATURAL_W, "4000");
    wait_page(&h, "fit shrinks it", |h| {
        h.page_eval(
            "document.querySelector('#image img').getBoundingClientRect().width < innerWidth",
        ) == "true"
    });
    assert_eq!(h.page_eval(OVERFLOW), "false");
    for _ in 0..4 {
        h.page_eval(&CMD_KEY.replace("KEY", "+"));
    }
    wait_page(&h, "zoom saved", |h| {
        image_view_is(h, tid, |v| v.zoom.is_some())
    });
    wait_page(&h, "overflow", |h| h.page_eval(OVERFLOW) == "true");
    assert_eq!(
        h.page_eval("getComputedStyle(document.querySelector('#image img')).maxWidth"),
        "\"none\""
    );
    h.page_eval(&CMD_KEY.replace("KEY", "0"));
    wait_page(&h, "fit again", |h| {
        image_view_is(h, tid, |v| v.zoom.is_none())
    });
    wait_page(&h, "no overflow", |h| h.page_eval(OVERFLOW) == "false");
}

/// An image narrower than the pane, zoomed past it, must grow past the pane
/// (a flex item would be shrunk back to it). The image is chosen from the
/// measured pane so that fit keeps it 1:1 (width <= innerWidth - 40, the
/// body padding) and a zoom under the 5.0 cap can overflow it
/// (innerWidth / 5 < width).
pub fn view066_zooming_a_narrow_image_past_the_pane_makes_the_body_scroll() {
    let (h, doc, tid) = open_viewer_file("narrow.png", PNG_40X10);
    until_eval(&h, IMG_NATURAL_W, "40");
    let inner: u32 = h.page_eval("innerWidth").parse().unwrap();
    let w: u32 = if inner < 200 { 40 } else { 200 };
    println!("view066 narrow image: innerWidth {inner}, fixture {w} px");
    assert!(
        inner / 5 < w && w + 40 <= inner,
        "no narrow fixture fits innerWidth {inner}: need innerWidth / 5 < width <= innerWidth - 40"
    );
    if w == 200 {
        std::fs::write(&doc, PNG_200X10).unwrap();
        until_eval_for(&h, IMG_NATURAL_W, "200", CHANGE_WAIT);
    }
    until_eval(&h, IMG_W, &format!("\"{w}px\""));
    assert_eq!(h.page_eval(OVERFLOW), "false");
    // Cmd + '+' (1.25 each) until the body overflows, at most 12 presses.
    for _ in 0..12 {
        h.page_eval(&CMD_KEY.replace("KEY", "+"));
        if h.page_eval(OVERFLOW) == "true" {
            break;
        }
    }
    wait_page(&h, "overflow", |h| h.page_eval(OVERFLOW) == "true");
    wait_page(&h, "zoom saved", |h| {
        image_view_is(h, tid, |v| v.zoom.is_some())
    });
}

pub fn view066_saving_the_image_keeps_the_zoom() {
    let (h, doc, _) = open_viewer_file("a.png", PNG_1X1);
    until_eval(&h, IMG_W, "\"1px\"");
    h.page_eval(&CMD_KEY.replace("KEY", "+"));
    until_eval(&h, IMG_W, "\"1.25px\"");
    let before = h.page_eval("document.querySelector('#image img').src");
    std::fs::write(&doc, PNG_2X1).unwrap();
    until_eval_for(&h, IMG_NATURAL_W, "2", CHANGE_WAIT);
    until_eval(&h, IMG_W, "\"2.5px\"");
    assert_ne!(
        h.page_eval("document.querySelector('#image img').src"),
        before,
        "a new version url"
    );
}

pub fn view066_switching_between_image_terminals_restores_each_view() {
    let (h, doc, a) = open_viewer_file("a.png", PNG_1X1);
    until_eval(&h, IMG_W, "\"1px\"");
    // A second terminal with its own image viewer, made active (like second_pdf_terminal).
    let path = doc.with_file_name("b.png");
    std::fs::write(&path, PNG_2X1).unwrap();
    let b = h.with_app(|app| {
        let t = app.test_seed_active_terminal();
        app.open_viewer(t, path.clone());
        t
    });
    h.render();
    until_eval(&h, IMG_NATURAL_W, "2");
    h.page_eval(&CMD_KEY.replace("KEY", "+"));
    until_eval(&h, IMG_W, "\"2.5px\"");
    wait_page(&h, "B's zoom saved", |h| {
        image_view_is(h, b, |v| v.zoom.is_some())
    });
    h.with_app(|app| app.set_active_terminal(a));
    h.render();
    until_eval(&h, IMG_W, "\"1px\"");
    assert!(
        image_view_is(&h, a, |v| v.zoom.is_none()),
        "A's own view, not B's"
    );
    h.with_app(|app| app.set_active_terminal(b));
    h.render();
    until_eval(&h, IMG_W, "\"2.5px\"");
}

pub fn view066_an_svg_with_a_script_is_shown_inert() {
    let (h, _, _) = open_viewer_file("s.svg", SVG_SCRIPTED.as_bytes());
    until_eval(&h, IMG_NATURAL_W, "40");
    assert_eq!(h.page_eval("document.title"), "\"\"");
    assert_eq!(
        h.page_eval(
            "performance.getEntriesByType('resource').some(e => e.name.includes('example.invalid'))"
        ),
        "false"
    );
}

pub fn view066_a_file_that_is_not_an_image_shows_the_decode_notice() {
    let (h, _, _) = open_viewer_file("bad.png", b"not a png");
    until_eval(
        &h,
        "document.getElementById('image-error')?.textContent",
        "\"Cannot decode this image\"",
    );
    wait_page(&h, "status", |h| {
        h.with_app(|a| a.test_viewer_header_status()).as_deref() == Some("Cannot decode this image")
    });
}

pub fn view066_switching_from_an_image_to_markdown_restores_the_raw_toggle() {
    let (h, doc, tid) = open_viewer_file("a.png", PNG_1X1);
    until_eval(&h, IMG_W, "\"1px\"");
    let md = doc.with_file_name("a.md");
    std::fs::write(&md, "# Title\n").unwrap();
    h.with_app(|a| a.open_viewer(tid, md));
    h.render();
    until_eval(
        &h,
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(
        h.page_eval("document.getElementById('image') === null"),
        "true"
    );
    h.with_app(|a| a.dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw)));
    h.render();
    until_eval(&h, "document.getElementById('raw').hidden", "false");

    h.with_app(|a| a.open_viewer(tid, doc));
    h.render();
    until_eval(&h, IMG_NATURAL_W, "1");
    until_eval(&h, IMG_W, "\"1px\"");
    assert_eq!(h.page_eval("document.getElementById('raw').hidden"), "true");
}
