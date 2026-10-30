//! #144: the tray icon image, composed from the app icon and a state dot (spec §4.2).
//!
//! Pure pixel work with no OS calls: the platform supplies the app icon at the tray size and
//! turns the result into an `HICON` / `NSImage`. The tray sits on OS chrome, not the app theme,
//! so the dot colours are the Sky palette of the OS appearance (#158 spec §4.5). The dot carries
//! no number: at tray size digits are unreadable (the count is in the tooltip and the popup).

use noriba_config::{AppTheme, ThemeConcept, ThemeMode};
use noriba_gallery::tokens::{Palette, Rgb};

use super::summary::TrayState;

/// A square BGRA image, straight (non-premultiplied) alpha, row-major, `size * size * 4` bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct IconImage {
    pub size: u32,
    pub bgra: Vec<u8>,
}

/// The colours of the tray states: the rail's tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconColors {
    pub waiting: Rgb,
    pub error: Rgb,
    pub done: Rgb,
    pub running: Rgb,
}

impl IconColors {
    pub fn from_palette(palette: &Palette) -> Self {
        Self {
            waiting: palette.attention,
            error: palette.status_failed,
            done: palette.status_success,
            running: palette.status_running,
        }
    }

    /// The Sky Dark colours on a dark taskbar / menu bar, Sky Light on a light one; never the
    /// user's app theme.
    pub fn for_os_appearance(dark: bool) -> Self {
        let mode = if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Self::from_palette(&Palette::for_theme(AppTheme {
            concept: ThemeConcept::Sky,
            mode,
        }))
    }

    /// The colour of `state`; `None` for calm.
    pub fn of(&self, state: TrayState) -> Option<Rgb> {
        match state {
            TrayState::Calm => None,
            TrayState::Running => Some(self.running),
            TrayState::Done => Some(self.done),
            TrayState::Error => Some(self.error),
            TrayState::Waiting(_) => Some(self.waiting),
        }
    }
}

/// Dot radius as a fraction of the icon size, the same for every state (#144 D20, #158).
const DOT_RADIUS: f32 = 0.30;
/// Supersampling grid per edge pixel (`SUBSAMPLES` x `SUBSAMPLES` samples).
const SUBSAMPLES: u32 = 4;

/// `base` with the dot of `state` on top; `Calm` returns the base unchanged.
pub fn compose_tray_icon(base: &IconImage, state: TrayState, colors: &IconColors) -> IconImage {
    let mut out = base.clone();
    if let Some(color) = colors.of(state) {
        paint_dot(&mut out, base.size as f32 * DOT_RADIUS, color);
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
    use noriba_config::{ThemeConcept, ThemeMode};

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

    fn sky(mode: ThemeMode) -> Palette {
        Palette::for_theme(AppTheme {
            concept: ThemeConcept::Sky,
            mode,
        })
    }

    /// Every state but calm, with the colour it paints in `c`.
    fn signalling(c: &IconColors) -> [(TrayState, Rgb); 4] {
        [
            (TrayState::Running, c.running),
            (TrayState::Done, c.done),
            (TrayState::Error, c.error),
            (TrayState::Waiting(2), c.waiting),
        ]
    }

    #[test]
    fn tray_colors_follow_the_os_appearance_not_the_theme() {
        for (dark, mode) in [(false, ThemeMode::Light), (true, ThemeMode::Dark)] {
            let c = IconColors::for_os_appearance(dark);
            let p = sky(mode);
            assert_eq!(c.waiting, p.attention, "dark {dark}");
            assert_eq!(c.error, p.status_failed, "dark {dark}");
            assert_eq!(c.done, p.status_success, "dark {dark}");
            assert_eq!(c.running, p.status_running, "dark {dark}");
        }
        assert_ne!(
            IconColors::for_os_appearance(false),
            IconColors::for_os_appearance(true)
        );
        // Spec section 4.5: Sky Light / Dark attention.
        assert_eq!(
            IconColors::for_os_appearance(false).waiting,
            Rgb::new(0x9E, 0x5E, 0x00)
        );
        assert_eq!(
            IconColors::for_os_appearance(true).waiting,
            Rgb::new(0xFB, 0xBF, 0x24)
        );
    }

    #[test]
    fn calm_returns_the_base() {
        let b = base(16);
        assert_eq!(
            compose_tray_icon(&b, TrayState::Calm, &IconColors::for_os_appearance(false)),
            b
        );
    }

    #[test]
    fn every_tray_state_but_calm_paints_one_dot_in_its_color() {
        let c = IconColors::for_os_appearance(true);
        let size = 32u32;
        // r = 0.30 * 32 = 9.6, centre (22.4, 22.4).
        let (cx, r) = (size as f32 - 9.6, 9.6f32);
        for (state, colour) in signalling(&c) {
            let img = compose_tray_icon(&base(size), state, &c);
            for y in 0..size {
                for x in 0..size {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cx);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d <= r - 1.0 {
                        assert_eq!(px(&img, x, y), bgra(colour), "{state:?} ({x},{y})");
                    } else if d > r + 1.0 {
                        assert_ne!(px(&img, x, y), bgra(colour), "{state:?} ({x},{y})");
                    }
                }
            }
            assert_eq!(px(&img, 31, 0), BASE_PX);
            assert_eq!(px(&img, 0, 0), BASE_PX);
            assert_eq!(px(&img, 0, 31), BASE_PX);
            // Pixel 11 on row 22 lies wholly in the transparent ring around the disc.
            assert_eq!(px(&img, 11, 22), [0, 0, 0, 0], "{state:?}");
        }
    }

    #[test]
    fn waiting_looks_the_same_for_any_count() {
        let c = IconColors::for_os_appearance(false);
        let one = compose_tray_icon(&base(16), TrayState::Waiting(1), &c);
        assert_eq!(one, compose_tray_icon(&base(16), TrayState::Waiting(3), &c));
        assert_eq!(
            one,
            compose_tray_icon(&base(16), TrayState::Waiting(12), &c)
        );
    }

    #[test]
    fn scales_to_16_20_24_32() {
        let c = IconColors::for_os_appearance(false);
        for size in [16u32, 20, 24, 32] {
            for (state, colour) in signalling(&c) {
                let img = compose_tray_icon(&base(size), state, &c);
                let d = (size as f32 * 0.60).round() as i64;
                let row = (size as f32 - d as f32 / 2.0) as u32;
                let got = run_in_row(&img, row, bgra(colour)) as i64;
                assert!((got - d).abs() <= 1, "size {size} {state:?}: {got} vs {d}");
                assert_eq!(px(&img, 0, 0), BASE_PX);
            }
        }
    }

    #[test]
    fn edges_are_anti_aliased() {
        let c = IconColors::for_os_appearance(true);
        for (state, _) in signalling(&c) {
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
}
