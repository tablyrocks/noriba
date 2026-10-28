//! #144: the tray icon image, composed from the app icon and a state dot (spec §4.2).
//!
//! Pure pixel work with no OS calls: the platform supplies the app icon at the tray size and
//! turns the result into an `HICON` / `NSImage`. The tray is not themed, so the dot colours are
//! fixed. The dot carries no number: at tray size digits are unreadable (the count is in the
//! tooltip and the popup).

use noriba_config::AppTheme;
use noriba_gallery::tokens::{Palette, Rgb};

use super::summary::TrayState;

/// A square BGRA image, straight (non-premultiplied) alpha, row-major, `size * size * 4` bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct IconImage {
    pub size: u32,
    pub bgra: Vec<u8>,
}

/// The overlay colours of the tray states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconColors {
    pub working: Rgb,
    pub needs_you: Rgb,
}

impl IconColors {
    pub fn from_palette(palette: &Palette) -> Self {
        Self {
            working: palette.status_running,
            needs_you: palette.attention,
        }
    }

    /// The colours of the default theme (the macOS menu bar title).
    pub fn default_colors() -> Self {
        Self::from_palette(&Palette::for_theme(AppTheme::default()))
    }

    /// The fixed colours of the Windows tray dots (blue working, red-orange needs you).
    pub fn tray() -> Self {
        Self {
            working: Rgb::new(0x2F, 0x80, 0xED),
            needs_you: Rgb::new(0xF2, 0x54, 0x2D),
        }
    }
}

/// Dot radius as a fraction of the icon size: working / needs you.
const WORKING_RADIUS: f32 = 0.26;
const NEEDS_YOU_RADIUS: f32 = 0.30;
/// Supersampling grid per edge pixel (`SUBSAMPLES` x `SUBSAMPLES` samples).
const SUBSAMPLES: u32 = 4;

/// `base` with the dot of `state` on top; `Calm` returns the base unchanged.
pub fn compose_tray_icon(base: &IconImage, state: TrayState, colors: &IconColors) -> IconImage {
    let mut out = base.clone();
    let size = base.size as f32;
    match state {
        TrayState::Calm => {}
        TrayState::Working => paint_dot(&mut out, size * WORKING_RADIUS, colors.working),
        TrayState::NeedsYou(_) => paint_dot(&mut out, size * NEEDS_YOU_RADIUS, colors.needs_you),
    }
    out
}

/// Fraction of the pixel (`x`,`y`) covered by the disc at (`cx`,`cy`) of `radius`.
fn coverage(x: u32, y: u32, cx: f32, cy: f32, radius: f32) -> f32 {
    let n = SUBSAMPLES;
    let mut inside = 0;
    for sy in 0..n {
        for sx in 0..n {
            let px = x as f32 + (sx as f32 + 0.5) / n as f32 - cx;
            let py = y as f32 + (sy as f32 + 0.5) / n as f32 - cy;
            if px * px + py * py <= radius * radius {
                inside += 1;
            }
        }
    }
    inside as f32 / (n * n) as f32
}

/// Cuts a transparent ring around a bottom-right disc of `radius`, then paints the disc, both
/// anti-aliased, so the dot stands off any taskbar colour.
fn paint_dot(img: &mut IconImage, radius: f32, color: Rgb) {
    let size = img.size;
    let centre = size as f32 - radius;
    let ring = ((size as f32 / 16.0).round() as u32).max(1) as f32;
    let reach = (radius + ring).ceil() as u32 + 1;
    let lo = size.saturating_sub(2 * reach);
    for y in lo..size {
        for x in lo..size {
            let knock = coverage(x, y, centre, centre, radius + ring);
            if knock == 0.0 {
                continue;
            }
            let disc = coverage(x, y, centre, centre, radius);
            let i = ((y * size + x) * 4) as usize;
            let under = [
                img.bgra[i],
                img.bgra[i + 1],
                img.bgra[i + 2],
                img.bgra[i + 3],
            ];
            let px = if disc >= 1.0 {
                [color.b, color.g, color.r, 255]
            } else {
                blend(under, knock, [color.b, color.g, color.r], disc)
            };
            img.bgra[i..i + 4].copy_from_slice(&px);
        }
    }
}

/// `under` faded by the knockout `knock`, then the disc colour at `disc` coverage over it
/// (straight alpha); fully transparent results are stored as all zeros.
fn blend(under: [u8; 4], knock: f32, disc_bgr: [u8; 3], disc: f32) -> [u8; 4] {
    let under_a = under[3] as f32 / 255.0 * (1.0 - knock);
    let out_a = disc + under_a * (1.0 - disc);
    if out_a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let mix = |d: u8, u: u8| {
        let v = (d as f32 * disc + u as f32 * under_a * (1.0 - disc)) / out_a;
        v.round().clamp(0.0, 255.0) as u8
    };
    [
        mix(disc_bgr[0], under[0]),
        mix(disc_bgr[1], under[1]),
        mix(disc_bgr[2], under[2]),
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_PX: [u8; 4] = [10, 20, 30, 255];

    fn base(size: u32) -> IconImage {
        IconImage {
            size,
            bgra: BASE_PX.repeat((size * size) as usize),
        }
    }

    fn px(img: &IconImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.size + x) * 4) as usize;
        img.bgra[i..i + 4].try_into().unwrap()
    }

    fn bgra(c: Rgb) -> [u8; 4] {
        [c.b, c.g, c.r, 255]
    }

    /// How many pixels of row `y` are exactly `colour`.
    fn run_in_row(img: &IconImage, y: u32, colour: [u8; 4]) -> u32 {
        (0..img.size).filter(|&x| px(img, x, y) == colour).count() as u32
    }

    #[test]
    fn calm_returns_the_base() {
        let b = base(16);
        assert_eq!(
            compose_tray_icon(&b, TrayState::Calm, &IconColors::tray()),
            b
        );
    }

    #[test]
    fn working_paints_a_blue_bottom_right_dot() {
        let c = IconColors::tray();
        let img = compose_tray_icon(&base(32), TrayState::Working, &c);
        // r = 0.26 * 32 = 8.32, centre (23.68, 23.68), ring = 2.
        assert_eq!(px(&img, 23, 23), [0xED, 0x80, 0x2F, 255]);
        assert_eq!(px(&img, 31, 0), BASE_PX);
        assert_eq!(px(&img, 0, 0), BASE_PX);
        assert_eq!(px(&img, 0, 31), BASE_PX);
        // Pixel 14 on row 23 lies wholly in the transparent ring around the disc.
        assert_eq!(px(&img, 14, 23), [0, 0, 0, 0]);
    }

    #[test]
    fn needs_you_paints_a_bigger_red_orange_dot_without_digits() {
        let c = IconColors::tray();
        let size = 32u32;
        let working = compose_tray_icon(&base(size), TrayState::Working, &c);
        for n in [3usize, 12] {
            let img = compose_tray_icon(&base(size), TrayState::NeedsYou(n), &c);
            assert_eq!(px(&img, 22, 22), [0x2D, 0x54, 0xF2, 255]);
            // r = 0.30 * 32 = 9.6, centre (22.4, 22.4); every pixel well inside is the colour.
            let (cx, r) = (size as f32 - 9.6, 9.6f32);
            for y in 0..size {
                for x in 0..size {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cx);
                    if (dx * dx + dy * dy).sqrt() <= r - 1.0 {
                        assert_eq!(px(&img, x, y), [0x2D, 0x54, 0xF2, 255], "({x},{y})");
                    }
                }
            }
            let big = run_in_row(&img, 22, bgra(c.needs_you));
            let small = run_in_row(&working, 23, bgra(c.working));
            assert!(big > small, "{big} vs {small}");
        }
    }

    #[test]
    fn needs_you_looks_the_same_for_any_count() {
        let c = IconColors::tray();
        let one = compose_tray_icon(&base(16), TrayState::NeedsYou(1), &c);
        assert_eq!(
            one,
            compose_tray_icon(&base(16), TrayState::NeedsYou(3), &c)
        );
        assert_eq!(
            one,
            compose_tray_icon(&base(16), TrayState::NeedsYou(12), &c)
        );
    }

    #[test]
    fn scales_to_16_20_24_32() {
        let c = IconColors::tray();
        for size in [16u32, 20, 24, 32] {
            for (state, ratio, colour) in [
                (TrayState::Working, 0.52f32, c.working),
                (TrayState::NeedsYou(2), 0.60, c.needs_you),
            ] {
                let img = compose_tray_icon(&base(size), state, &c);
                let d = (size as f32 * ratio).round() as i64;
                let row = (size as f32 - d as f32 / 2.0) as u32;
                let got = run_in_row(&img, row, bgra(colour)) as i64;
                assert!((got - d).abs() <= 1, "size {size} {state:?}: {got} vs {d}");
                assert_eq!(px(&img, 0, 0), BASE_PX);
            }
        }
    }

    #[test]
    fn edges_are_anti_aliased() {
        let c = IconColors::tray();
        for state in [TrayState::Working, TrayState::NeedsYou(1)] {
            let img = compose_tray_icon(&base(32), state, &c);
            let soft = img
                .bgra
                .iter()
                .skip(3)
                .step_by(4)
                .filter(|&&a| a > 0 && a < 255)
                .count();
            assert!(soft > 0, "{state:?} has no partially transparent pixel");
        }
    }

    #[test]
    fn tray_colours_are_fixed() {
        let c = IconColors::tray();
        assert_eq!(c.working, Rgb::new(0x2F, 0x80, 0xED));
        assert_eq!(c.needs_you, Rgb::new(0xF2, 0x54, 0x2D));
    }

    #[test]
    fn default_colors_come_from_the_default_theme() {
        let p = Palette::for_theme(AppTheme::default());
        let c = IconColors::default_colors();
        assert_eq!(c.working, p.status_running);
        assert_eq!(c.needs_you, p.attention);
    }
}
