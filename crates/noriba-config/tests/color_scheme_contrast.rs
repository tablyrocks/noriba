//! Every built-in terminal color scheme keeps all 16 ANSI slots readable on
//! its default background (#207: WCAG contrast ratio of at least 2.0:1).

use noriba_config::{RgbColor, builtin_color_schemes};

const MIN_SLOT_CONTRAST: f64 = 2.0;

/// WCAG 2 relative luminance of an sRGB colour.
fn relative_luminance(c: RgbColor) -> f64 {
    fn channel(v: u8) -> f64 {
        let v = f64::from(v) / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
}

/// WCAG 2 contrast ratio, symmetric in its arguments.
fn contrast_ratio(a: RgbColor, b: RgbColor) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn every_scheme_keeps_every_ansi_slot_readable_on_its_background() {
    let mut failures = Vec::new();
    for scheme in builtin_color_schemes() {
        for (slot, color) in scheme.palette.iter().copied().enumerate() {
            let ratio = contrast_ratio(color, scheme.default_bg);
            if ratio < MIN_SLOT_CONTRAST {
                failures.push(format!("{} slot {slot}: {ratio:.3}:1", scheme.id));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "ANSI slots below {MIN_SLOT_CONTRAST}:1 against default_bg:\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_scheme_keeps_the_default_foreground_readable() {
    for scheme in builtin_color_schemes() {
        let ratio = contrast_ratio(scheme.default_fg, scheme.default_bg);
        assert!(ratio >= 4.0, "{} default_fg: {ratio:.2}:1", scheme.id);
    }
}
