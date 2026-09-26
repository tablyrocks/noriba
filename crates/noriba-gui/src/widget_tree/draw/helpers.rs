use noriba_gallery::tokens::Rgb;
use noriba_render::Color;

/// `rgb` at `alpha` as a Canvas colour — the same four f32 values the old
/// `to_d2d_color` produced (both go through `Rgb::to_rgba_f32`).
pub(super) fn to_color(rgb: Rgb, alpha: f32) -> Color {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    Color { r, g, b, a }
}
