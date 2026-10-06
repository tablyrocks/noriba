//! v0.5.0 plan 2 Task 1: the toast overlay backend joins the main window's
//! DirectComposition tree as a child visual with its own swap chain.
#![cfg(target_os = "windows")]

use noriba_gui::window::Window;
use noriba_render::d2d::D2dBackend;
use noriba_render::{Color, RenderBackend, RenderFrame};

fn main_backend(w: &Window) -> D2dBackend {
    D2dBackend::new(w.hwnd(), 320, 240, 1.0).expect("main backend")
}

#[test]
fn a_window_backend_exposes_its_composition_and_an_offscreen_one_does_not() {
    let w = Window::create_test().expect("test window");
    let main = main_backend(&w);
    assert!(main.composition().is_some());
    let off = D2dBackend::new_offscreen(16, 16, 1.0).expect("offscreen");
    assert!(off.composition().is_none());
}

#[test]
fn an_overlay_presents_on_its_own_swap_chain_and_shares_the_font_loader() {
    let w = Window::create_test().expect("test window");
    let main = main_backend(&w);
    let mut overlay = D2dBackend::new_overlay(&main, 320, 240).expect("overlay");
    assert!(std::rc::Rc::ptr_eq(
        &main.dwrite_font_loader(),
        &overlay.dwrite_font_loader()
    ));
    assert_eq!(overlay.dpi_scale(), main.dpi_scale());
    let mut frame = overlay.begin_frame(1.0).expect("begin");
    frame.canvas().clear(Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    });
    frame.end_frame().expect("present");
    assert_eq!(overlay.present_count(), 1);
    assert_eq!(main.present_count(), 0, "the main swap chain is untouched");
    overlay.resize(400, 300).expect("resize");
    assert_eq!(overlay.size(), (400, 300));
    main.commit_composition().expect("commit");
}

#[test]
fn an_overlay_can_be_dropped_before_its_parent() {
    let w = Window::create_test().expect("test window");
    let main = main_backend(&w);
    let overlay = D2dBackend::new_overlay(&main, 64, 64).expect("overlay");
    drop(overlay);
    main.commit_composition()
        .expect("commit after removing the child");
}
