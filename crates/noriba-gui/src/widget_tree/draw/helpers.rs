use noriba_gallery::tokens::Rgb;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

pub(super) fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b, a] = rgb.to_rgba_f32(alpha);
    D2D1_COLOR_F { r, g, b, a }
}
