//! #144: the tray icon image, composed from the app icon and a state overlay (spec §4.2).
//!
//! Pure pixel work with no OS calls: the platform supplies the app icon at the tray size and
//! turns the result into an `HICON` / `NSImage`. The tray is not themed, so the overlay colours
//! come from the default theme.

use noriba_config::AppTheme;
use noriba_gallery::tokens::{Palette, Rgb};

use super::summary::{TrayState, count_label};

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
    pub on_needs_you: Rgb,
}

impl IconColors {
    pub fn from_palette(palette: &Palette) -> Self {
        Self {
            working: palette.status_running,
            needs_you: palette.attention,
            on_needs_you: palette.on_primary,
        }
    }

    /// The colours of the default theme (the tray is not themed).
    pub fn default_colors() -> Self {
        Self::from_palette(&Palette::for_theme(AppTheme::default()))
    }
}

/// 3x5 glyphs, one entry per row; the low 3 bits are the columns (bit 2 = left).
const GLYPH_ROWS: usize = 5;
const GLYPH_COLS: u32 = 3;
const DIGITS: [[u8; GLYPH_ROWS]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b011, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b001, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
];
const PLUS: [u8; GLYPH_ROWS] = [0b000, 0b010, 0b111, 0b010, 0b000];

fn glyph(c: char) -> Option<&'static [u8; GLYPH_ROWS]> {
    match c {
        '0'..='9' => Some(&DIGITS[c as usize - '0' as usize]),
        '+' => Some(&PLUS),
        _ => None,
    }
}

/// `base` with the overlay of `state` on top; `Calm` returns the base unchanged.
pub fn compose_tray_icon(base: &IconImage, state: TrayState, colors: &IconColors) -> IconImage {
    let mut out = base.clone();
    let size = base.size;
    match state {
        TrayState::Calm => {}
        TrayState::Working => {
            let d = disc_diameter(size, 0.44);
            let (x0, y0) = (size.saturating_sub(d), size.saturating_sub(d));
            let ring = (size / 16).max(1);
            cut_ring(&mut out, x0, y0, d, ring);
            fill_disc(&mut out, x0, y0, d, colors.working);
        }
        TrayState::NeedsYou(n) => {
            let d = disc_diameter(size, 0.62);
            let x0 = size.saturating_sub(d);
            fill_disc(&mut out, x0, 0, d, colors.needs_you);
            draw_label(&mut out, &count_label(n), x0, 0, d, colors.on_needs_you);
        }
    }
    out
}

fn disc_diameter(size: u32, ratio: f32) -> u32 {
    (size as f32 * ratio).round() as u32
}

fn set_px(img: &mut IconImage, x: u32, y: u32, bgra: [u8; 4]) {
    if x >= img.size || y >= img.size {
        return;
    }
    let i = ((y * img.size + x) * 4) as usize;
    img.bgra[i..i + 4].copy_from_slice(&bgra);
}

/// Pixels whose centre lies within `radius` of the centre of the disc box at (`x0`,`y0`) of
/// diameter `d`; may include pixels outside the image (callers clip through `set_px`).
fn disc_pixels(x0: u32, y0: u32, d: u32, radius: f32) -> impl Iterator<Item = (u32, u32)> {
    let c = d as f32 / 2.0;
    let (cx, cy) = (x0 as f32 + c, y0 as f32 + c);
    let reach = radius.ceil() as i64 + 1;
    let lo_x = (cx as i64 - reach).max(0);
    let lo_y = (cy as i64 - reach).max(0);
    (lo_y..cy as i64 + reach + 1).flat_map(move |y| {
        (lo_x..cx as i64 + reach + 1).filter_map(move |x| {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            (dx * dx + dy * dy <= radius * radius).then_some((x as u32, y as u32))
        })
    })
}

fn fill_disc(img: &mut IconImage, x0: u32, y0: u32, d: u32, color: Rgb) {
    for (x, y) in disc_pixels(x0, y0, d, d as f32 / 2.0) {
        set_px(img, x, y, [color.b, color.g, color.r, 255]);
    }
}

/// Clears the pixels within `ring` px outside the disc so it separates from the base.
fn cut_ring(img: &mut IconImage, x0: u32, y0: u32, d: u32, ring: u32) {
    for (x, y) in disc_pixels(x0, y0, d, d as f32 / 2.0 + ring as f32) {
        set_px(img, x, y, [0, 0, 0, 0]);
    }
}

/// Draws `label` centred in the disc box, each glyph pixel a `max(1, size / 16)` square.
fn draw_label(img: &mut IconImage, label: &str, x0: u32, y0: u32, d: u32, color: Rgb) {
    let scale = (img.size / 16).max(1);
    let glyphs: Vec<_> = label.chars().filter_map(glyph).collect();
    if glyphs.is_empty() {
        return;
    }
    let n = glyphs.len() as u32;
    let width = n * GLYPH_COLS * scale + (n - 1) * scale;
    let height = GLYPH_ROWS as u32 * scale;
    let left = x0 + d.saturating_sub(width) / 2;
    let top = y0 + d.saturating_sub(height) / 2;
    for (i, g) in glyphs.iter().enumerate() {
        let gx = left + i as u32 * (GLYPH_COLS + 1) * scale;
        for (row, bits) in g.iter().enumerate() {
            for col in 0..GLYPH_COLS {
                if bits & (1 << (GLYPH_COLS - 1 - col)) == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = gx + col * scale + sx;
                        let py = top + row as u32 * scale + sy;
                        set_px(img, px, py, [color.b, color.g, color.r, 255]);
                    }
                }
            }
        }
    }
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

    fn colors() -> IconColors {
        IconColors {
            working: Rgb::new(0x11, 0x22, 0x33),
            needs_you: Rgb::new(0xAA, 0x44, 0x00),
            on_needs_you: Rgb::new(0xFF, 0xFF, 0xFF),
        }
    }

    fn px(img: &IconImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.size + x) * 4) as usize;
        img.bgra[i..i + 4].try_into().unwrap()
    }

    fn bgra(c: Rgb) -> [u8; 4] {
        [c.b, c.g, c.r, 255]
    }

    /// How many pixels of row `y` are `colour`.
    fn run_in_row(img: &IconImage, y: u32, colour: [u8; 4]) -> u32 {
        (0..img.size).filter(|&x| px(img, x, y) == colour).count() as u32
    }

    #[test]
    fn calm_returns_the_base() {
        let b = base(16);
        assert_eq!(compose_tray_icon(&b, TrayState::Calm, &colors()), b);
    }

    #[test]
    fn working_paints_the_bottom_right_disc_only() {
        let c = colors();
        let img = compose_tray_icon(&base(16), TrayState::Working, &c);
        // d = round(16 * 0.44) = 7, so the disc box is x,y 9..16 and its centre is (12.5, 12.5).
        assert_eq!(px(&img, 12, 12), bgra(c.working));
        assert_eq!(px(&img, 15, 12), bgra(c.working));
        assert_eq!(px(&img, 15, 0), BASE_PX);
        assert_eq!(px(&img, 0, 0), BASE_PX);
        assert_eq!(px(&img, 0, 15), BASE_PX);
        // The 1 px ring around the disc is cut transparent.
        assert_eq!(px(&img, 8, 12), [0, 0, 0, 0]);
        assert_eq!(px(&img, 7, 12), BASE_PX);
    }

    #[test]
    fn needs_you_paints_count_digits() {
        let c = colors();
        let img = compose_tray_icon(&base(16), TrayState::NeedsYou(3), &c);
        // d = round(16 * 0.62) = 10, disc box x 6..16, y 0..10; "3" at x 9..12, y 2..7.
        let on = bgra(c.on_needs_you);
        let disc = bgra(c.needs_you);
        let rows = ["111", "001", "011", "001", "111"];
        for (r, pattern) in rows.iter().enumerate() {
            for (col, ch) in pattern.chars().enumerate() {
                let want = if ch == '1' { on } else { disc };
                assert_eq!(
                    px(&img, 9 + col as u32, 2 + r as u32),
                    want,
                    "row {r} col {col}"
                );
            }
        }
        assert_eq!(px(&img, 15, 15), BASE_PX);
        assert_eq!(px(&img, 0, 0), BASE_PX);
    }

    #[test]
    fn ten_or_more_shows_nine_plus() {
        let c = colors();
        let ten = compose_tray_icon(&base(32), TrayState::NeedsYou(10), &c);
        assert_eq!(
            ten,
            compose_tray_icon(&base(32), TrayState::NeedsYou(99), &c)
        );
        assert_ne!(
            ten,
            compose_tray_icon(&base(32), TrayState::NeedsYou(9), &c)
        );
        // 32 px: scale 2, "9+" is 14 x 10 px; the plus bar (glyph row 2) spans its 3 columns.
        let on = bgra(c.on_needs_you);
        let (d, x0) = (20, 12);
        let left = x0 + (d - 14) / 2;
        let top = (d - 10) / 2;
        let plus_x = left + 8;
        let bar_y = top + 2 * 2;
        for dx in 0..6 {
            assert_eq!(px(&ten, plus_x + dx, bar_y), on);
        }
    }

    #[test]
    fn scales_to_32px() {
        let c = colors();
        let w = compose_tray_icon(&base(32), TrayState::Working, &c);
        // d = round(32 * 0.44) = 14: the widest row of the disc is 14 px.
        assert_eq!(run_in_row(&w, 25, bgra(c.working)), 14);
        assert_eq!(px(&w, 31, 0), BASE_PX);
        let n = compose_tray_icon(&base(32), TrayState::NeedsYou(1), &c);
        // d = round(32 * 0.62) = 20; row 10 is the disc centre, clear of the digit rows only
        // outside the glyph, so count the disc colour plus the glyph pixels: 20 in total.
        let on = bgra(c.on_needs_you);
        assert_eq!(
            run_in_row(&n, 10, bgra(c.needs_you)) + run_in_row(&n, 10, on),
            20
        );
        assert_eq!(px(&n, 0, 0), BASE_PX);
    }

    #[test]
    fn default_colors_come_from_the_default_theme() {
        let p = Palette::for_theme(AppTheme::default());
        let c = IconColors::default_colors();
        assert_eq!(c.working, p.status_running);
        assert_eq!(c.needs_you, p.attention);
        assert_eq!(c.on_needs_you, p.on_primary);
    }
}
