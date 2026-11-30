//! Windows-only: a line of `SidebarListPane::cells_for_width(w)` ASCII
//! characters, measured with the real UI font (DirectWrite), fits the
//! label area of the row.

#![cfg(target_os = "windows")]

use noriba_gallery::text_layout::TextMeasure;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::SidebarListPane;
use noriba_render::RenderBackend;
use noriba_render::d2d::D2dBackend;

fn fonts() -> UiFonts {
    let backend = D2dBackend::new_offscreen(4, 4, 1.0).expect("D2dBackend::new_offscreen");
    UiFonts::new(backend.font_loader()).expect("UiFonts::new")
}

#[test]
fn cells_for_width_fits_the_label_area_in_the_real_font() {
    let fonts = fonts();
    for width in [208.0_f32, 239.0, 451.0] {
        let cells = SidebarListPane::cells_for_width(width);
        let label_area = (width
            - 2.0 * SidebarListPane::PAD_PX
            - SidebarListPane::LABEL_PAD_X
            - SidebarListPane::BUTTON_PX)
            .max(0.0);
        for ch in ["W", "a"] {
            let line = ch.repeat(cells);
            let measured = fonts.measure(SidebarListPane::LABEL_STYLE, &line);
            assert!(
                measured <= label_area,
                "width={width}, cells={cells}, ch={ch:?}: measured {measured} DIP > label_area {label_area} DIP"
            );
        }
    }
}
