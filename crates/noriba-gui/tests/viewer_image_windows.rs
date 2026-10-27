//! v0.5.26: images in the viewer, in the real WebView2 (spec §9.3): fit
//! without upscaling, zoom past the pane, a reload keeping the zoom, a
//! switch between image terminals and to Markdown, an inert SVG and a file
//! that does not decode. The page is checked through its DOM, as in
//! `viewer_code_windows.rs`, whose fixture this binary shares.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;
#[path = "support/image_fixtures.rs"]
mod image_fixtures;

use fixture::Fixture;
use image_fixtures::{PNG_1X1, PNG_2X1, PNG_40X10, PNG_200X10, PNG_WIDE, SVG_SCRIPTED};
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::viewer::state::ViewMode;

const IMG_W: &str = "document.querySelector('#image img')?.style.width";
const IMG_NATURAL_W: &str = "document.querySelector('#image img')?.naturalWidth";
const OVERFLOW: &str = "document.documentElement.scrollWidth > innerWidth";

/// A Ctrl + `KEY` key press in the page (replace KEY).
const CTRL_KEY: &str = "dispatchEvent(new KeyboardEvent('keydown', {key:'KEY', ctrlKey:true})); 1";

#[test]
fn a_png_opens_fitted_without_upscaling_and_reports_its_size() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_NATURAL_W, "1");
    f.until_eval(IMG_W, "\"1px\"");
    let tid = f.tid;
    f.until("info", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .image_view
            .is_some_and(|v| (v.width, v.height, v.zoom) == (1, 1, None))
    });
}

#[test]
fn zooming_past_fit_makes_the_image_wider_than_the_pane() {
    let mut f = Fixture::open_file("wide.png", PNG_WIDE);
    f.ready_page();
    f.until_eval(IMG_NATURAL_W, "4000");
    f.until("fit shrinks it", |f| {
        f.eval("document.querySelector('#image img').getBoundingClientRect().width < innerWidth")
            == "true"
    });
    assert_eq!(f.eval(OVERFLOW), "false");
    for _ in 0..4 {
        f.eval(&CTRL_KEY.replace("KEY", "+"));
    }
    let tid = f.tid;
    f.until("zoom saved", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .image_view
            .is_some_and(|v| v.zoom.is_some())
    });
    f.until("overflow", |f| f.eval(OVERFLOW) == "true");
    assert_eq!(
        f.eval("getComputedStyle(document.querySelector('#image img')).maxWidth"),
        "\"none\""
    );
    f.eval(&CTRL_KEY.replace("KEY", "0"));
    f.until("fit again", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .image_view
            .is_some_and(|v| v.zoom.is_none())
    });
    f.until("no overflow", |f| f.eval(OVERFLOW) == "false");
}

/// Task 4 review: an image narrower than the pane, zoomed past it, must
/// grow past the pane (a flex item would be shrunk back to it). PNG_WIDE
/// cannot show this: its natural width is already wider than the pane.
/// The image is chosen from the measured pane so that fit keeps it 1:1
/// (width <= innerWidth - 40, the body padding) and a zoom under the 5.0 cap
/// can overflow it (innerWidth / 5 < width).
#[test]
fn zooming_a_narrow_image_past_the_pane_makes_the_body_scroll() {
    // One fixture at a time (WEBVIEW_LOCK): open the 40 px image, measure the
    // pane, and write the 200 px one over it when the pane is too wide.
    let mut f = Fixture::open_file("narrow.png", PNG_40X10);
    f.ready_page();
    f.until_eval(IMG_NATURAL_W, "40");
    let inner: u32 = f.eval("innerWidth").parse().unwrap();
    let w: u32 = if inner < 200 { 40 } else { 200 };
    assert!(
        inner / 5 < w && w + 40 <= inner,
        "no narrow fixture fits innerWidth {inner}: need innerWidth / 5 < width <= innerWidth - 40"
    );
    if w == 200 {
        std::fs::write(f.dir.path().join("doc").join("narrow.png"), PNG_200X10).unwrap();
        f.until_eval(IMG_NATURAL_W, "200");
    }
    f.until_eval(IMG_W, &format!("\"{w}px\""));
    assert_eq!(f.eval(OVERFLOW), "false");
    // Ctrl + '+' (1.25 each) until the body overflows, at most 12 presses.
    for _ in 0..12 {
        f.eval(&CTRL_KEY.replace("KEY", "+"));
        if f.eval(OVERFLOW) == "true" {
            break;
        }
    }
    f.until("overflow", |f| f.eval(OVERFLOW) == "true");
    let tid = f.tid;
    f.until("zoom saved", |f| {
        f.app()
            .state()
            .viewer
            .get(tid)
            .unwrap()
            .image_view
            .is_some_and(|v| v.zoom.is_some())
    });
}

#[test]
fn saving_the_image_keeps_the_zoom_and_shows_the_new_version() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_W, "\"1px\"");
    f.eval(&CTRL_KEY.replace("KEY", "+"));
    f.until_eval(IMG_W, "\"1.25px\"");
    let before = f.eval("document.querySelector('#image img').src");
    std::fs::write(f.dir.path().join("doc").join("a.png"), PNG_2X1).unwrap();
    f.until_eval(IMG_NATURAL_W, "2");
    f.until_eval(IMG_W, "\"2.5px\"");
    assert_ne!(
        f.eval("document.querySelector('#image img').src"),
        before,
        "a new version url"
    );
}

#[test]
fn switching_between_image_terminals_restores_each_view() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_W, "\"1px\"");
    let a = f.tid;
    // A second terminal with its own image viewer, made active (like second_pdf_terminal).
    let path = f.dir.path().join("doc").join("b.png");
    std::fs::write(&path, PNG_2X1).unwrap();
    let b = f.app().test_seed_active_terminal();
    f.app().open_viewer(b, path);
    f.until_eval(IMG_NATURAL_W, "2");
    f.eval(&CTRL_KEY.replace("KEY", "+"));
    f.until_eval(IMG_W, "\"2.5px\"");
    f.until("B's zoom saved", |f| {
        f.app()
            .state()
            .viewer
            .get(b)
            .unwrap()
            .image_view
            .is_some_and(|v| v.zoom.is_some())
    });
    f.app().set_active_terminal(a);
    f.until_eval(IMG_W, "\"1px\"");
    assert_eq!(
        f.app()
            .state()
            .viewer
            .get(a)
            .unwrap()
            .image_view
            .unwrap()
            .zoom,
        None,
        "A's own view, not B's"
    );
    f.app().set_active_terminal(b);
    f.until_eval(IMG_W, "\"2.5px\"");
}

#[test]
fn an_svg_with_a_script_is_shown_inert() {
    let mut f = Fixture::open_file("s.svg", SVG_SCRIPTED.as_bytes());
    f.ready_page();
    f.until_eval(IMG_NATURAL_W, "40");
    assert_eq!(f.eval("document.title"), "\"\"");
    assert_eq!(
        f.eval(
            "performance.getEntriesByType('resource').some(e => e.name.includes('example.invalid'))"
        ),
        "false"
    );
}

#[test]
fn a_file_that_is_not_an_image_shows_the_decode_notice() {
    let mut f = Fixture::open_file("bad.png", b"not a png");
    f.ready_page();
    f.until_eval(
        "document.getElementById('image-error')?.textContent",
        "\"Cannot decode this image\"",
    );
    f.until("status", |f| {
        f.app().test_viewer_header_status().as_deref() == Some("Cannot decode this image")
    });
}

#[test]
fn switching_from_an_image_to_markdown_and_back_restores_each_view() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_W, "\"1px\"");
    let tid = f.tid;
    let md = f.dir.path().join("doc").join("a.md");
    std::fs::write(&md, "# Title\n").unwrap();
    f.app().open_viewer(tid, md);
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent",
        "\"Title\"",
    );
    assert_eq!(f.eval("document.getElementById('image') === null"), "true");
    f.app()
        .dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw));
    f.until_eval("document.getElementById('raw').hidden", "false");

    let png = f.dir.path().join("doc").join("a.png");
    f.app().open_viewer(tid, png);
    f.until_eval(IMG_NATURAL_W, "1");
    f.until_eval(IMG_W, "\"1px\"");
    assert_eq!(f.eval("document.getElementById('raw').hidden"), "true");
}
