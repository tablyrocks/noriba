// spike-03-coretext: CoreText glyph rendering for 英数 / CJK / 絵文字, plus
// Q2 metrics collection (ascent / descent / leading / line-height and
// per-codepoint advance-width) for later comparison against DirectWrite
// (Windows side, measured separately — see notes.md).
//
// Pass conditions (verification status recorded in notes.md, NOT here):
//   1. "Hello 世界 🎉" renders with SF Mono
//   2. Emoji renders in color (not grayscale)
//   3. Fullwidth chars (世/界) render at 2x the halfwidth (Hello) advance width
//
// Implementation path: Option A (PNG output), not Option B (Metal texture
// blit). Rationale (full writeup in notes.md's "実装メモ"):
//   - CoreText's automatic font cascading (fallback to a CJK system font /
//     Apple Color Emoji for glyphs missing from the base Latin monospace
//     font) plus `CTLine::draw` into a `CGBitmapContext` already exercises
//     exactly the glyph-rendering surface this spike needs to validate — no
//     NSWindow/CAMetalLayer round-trip is required to observe it.
//   - This crate therefore has NO AppKit/Metal dependency at all (contrast
//     with spike-01/02): `main()` never touches `NSApplication`, runs to
//     completion headlessly on `cargo run`, and produces its evidence file
//     (`docs/superpowers/spikes/assets/mac-poc-spike-03-multilang.png`)
//     directly — no window to visually gate on.
//   - PNG encoding is delegated to the `image` crate (pure Rust) rather
//     than hand-rolling a PNG encoder or wrapping ImageIO's
//     `CGImageDestination` (not exposed by the `core-graphics` crate).
//
// Per this task's HYBRID scope instructions, the implementing agent did NOT
// run this binary (build / clippy / fmt only — see notes.md's "実行状況").
// Every metric printed below is therefore unverified pending the user's own
// `cargo run 2>&1 | tee metrics.log`.

use std::path::{Path, PathBuf};

use core_foundation::attributed_string::CFMutableAttributedString;
use core_foundation::base::{CFRange, TCFType};
use core_foundation::string::CFString;
use core_graphics::base::kCGImageAlphaPremultipliedLast;
use core_graphics::color::CGColor;
use core_graphics::color_space::CGColorSpace;
use core_graphics::context::CGContext;
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_text::font::{CTFont, new_from_name};
use core_text::line::CTLine;
use core_text::string_attributes::{kCTFontAttributeName, kCTForegroundColorAttributeName};
use unicode_width::UnicodeWidthChar;

/// The multilang test string pass condition (1) requires to render.
const TEST_STRING: &str = "Hello 世界 🎉";

/// Individual codepoints pass condition (3) is measured against.
const TEST_CODEPOINTS: &[(char, &str)] = &[
    ('A', "U+0041 ascii"),
    ('中', "U+4E2D CJK"),
    ('あ', "U+3042 hiragana"),
    ('😀', "U+1F600 emoji"),
    ('🎉', "U+1F389 party popper"),
];

/// The three fonts Q2 metrics must be collected for. SF Mono may be absent
/// on some macOS installs (it historically shipped with Xcode/Terminal
/// rather than as a guaranteed system font) — see `measure_named_font`.
const Q2_METRIC_FONTS: &[&str] = &["SF Mono", "Menlo", "Monaco"];

const METRIC_FONT_SIZE: f64 = 16.0;
/// Second, larger render pass purely so the PNG evidence file is legible at
/// a glance without zooming. The 16pt metrics-size line is *also* rendered,
/// directly below, so both scales are visible side by side in one image.
const EVIDENCE_DISPLAY_SIZE: f64 = 64.0;

const CANVAS_PADDING: f64 = 24.0;
const LINE_GAP: f64 = 24.0;

/// Background / foreground chosen to echo noriba's terminal aesthetic
/// (dark canvas, light glyphs) rather than a plain white test card.
const BACKGROUND_RGB: (f64, f64, f64) = (0.05, 0.05, 0.08);
const FOREGROUND_RGB: (f64, f64, f64) = (0.92, 0.92, 0.95);

fn main() {
    let display_font = load_display_font();
    println!(
        "[spike-03] resolved display font family: {}",
        display_font.family_name()
    );

    println!("\n=== Q2 font metrics (ascent / descent / leading / line-height) ===");
    for name in Q2_METRIC_FONTS {
        measure_named_font(name, METRIC_FONT_SIZE);
    }

    println!(
        "\n=== unicode-width vs CoreText advance-width ({}, {METRIC_FONT_SIZE}pt) ===",
        display_font.family_name()
    );
    for (ch, desc) in TEST_CODEPOINTS {
        let ct_advance = ct_advance_width(&display_font, &ch.to_string());
        let uw = ch.width();
        println!("[spike-03] '{ch}' ({desc}): CT advance={ct_advance:.2}px, unicode-width={uw:?}");
    }

    let output_path = evidence_output_path();
    render_evidence_png(&display_font, &output_path);
    println!(
        "\n[spike-03] wrote evidence PNG to {}",
        output_path.display()
    );
    println!(
        "[spike-03] manual verify: (1) \"Hello 世界 🎉\" legible, (2) 🎉/emoji in color, \
         (3) 世/界 visibly ~2x the width of a Latin letter"
    );
}

/// Loads the font actually used to render the evidence PNG and to measure
/// per-codepoint advance-width: SF Mono, falling back to Menlo. Unlike
/// `measure_named_font` below (which measures all three fixed fonts
/// independently and tolerates any one being missing), this fallback chain
/// must produce *some* font to render with, so it ends in `.expect()` —
/// Menlo has shipped unconditionally on every macOS release since Snow
/// Leopard, so this is expected to never actually panic on a real Mac.
fn load_display_font() -> CTFont {
    if let Ok(font) = new_from_name("SF Mono", METRIC_FONT_SIZE) {
        println!("[spike-03] display font: SF Mono {METRIC_FONT_SIZE}pt");
        return font;
    }
    println!("[spike-03] SF Mono unavailable, falling back to Menlo {METRIC_FONT_SIZE}pt");
    new_from_name("Menlo", METRIC_FONT_SIZE)
        .expect("neither SF Mono nor Menlo is installed on this system — cannot render")
}

/// Measures and prints Q2 metrics for one of the three fixed Q2 fonts.
/// A missing font is reported loudly (not a silent skip) and does not
/// panic the whole run — the other two fonts' metrics are still useful
/// data even if one font is absent on this particular machine.
fn measure_named_font(name: &str, pt_size: f64) {
    match new_from_name(name, pt_size) {
        Ok(font) => print_font_metrics(name, &font),
        Err(()) => {
            println!(
                "[spike-03] WARNING: font '{name}' not found on this system — skipping its Q2 metrics"
            );
        }
    }
}

fn print_font_metrics(label: &str, font: &CTFont) {
    let ascent = font.ascent();
    let descent = font.descent();
    let leading = font.leading();
    let line_height = ascent + descent + leading;
    println!(
        "[spike-03] {label} {size}pt: ascent={ascent:.2}, descent={descent:.2}, leading={leading:.2}, line_height={line_height:.2}",
        size = font.pt_size(),
    );
}

/// Builds a single-run `CTLine` for `text` entirely in `font`, following
/// the same `CFMutableAttributedString` + `kCTFontAttributeName` pattern as
/// the `core-text` crate's own `run.rs` test (`create_runs`).
///
/// Also stamps `kCTForegroundColorAttributeName` (= `FOREGROUND_RGB`) onto
/// the whole run. `CTLine::draw` does not reliably inherit the drawing
/// context's `set_rgb_fill_color` state for glyph fill — see the
/// `root cause` note in notes.md — so the color must be carried as an
/// attribute on the attributed string itself, which CoreText always
/// honors ahead of context state.
fn build_line(font: &CTFont, text: &str) -> CTLine {
    let mut attr_string = CFMutableAttributedString::new();
    attr_string.replace_str(&CFString::new(text), CFRange::init(0, 0));
    let len = attr_string.char_len();
    let (fr, fg, fb) = FOREGROUND_RGB;
    let color = CGColor::rgb(fr, fg, fb, 1.0);
    // SAFETY: `kCTFontAttributeName` / `kCTForegroundColorAttributeName` are
    // CoreText-owned static CFStringRefs, valid for the process's entire
    // lifetime; reading them here to pass as attribute keys is CoreText's
    // documented usage.
    unsafe {
        attr_string.set_attribute(CFRange::init(0, len), kCTFontAttributeName, font);
        attr_string.set_attribute(
            CFRange::init(0, len),
            kCTForegroundColorAttributeName,
            &color,
        );
    }
    CTLine::new_with_attributed_string(attr_string.as_concrete_TypeRef())
}

/// CoreText's measured advance-width for a single codepoint, used to
/// cross-check against `unicode-width`'s halfwidth/fullwidth judgment.
fn ct_advance_width(font: &CTFont, text: &str) -> f64 {
    build_line(font, text).get_typographic_bounds().width
}

/// Resolves the evidence PNG's output path relative to this crate's own
/// manifest directory (always absolute), so it is correct regardless of
/// the cwd `cargo run` was invoked from.
fn evidence_output_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../docs/superpowers/spikes/assets/mac-poc-spike-03-multilang.png")
}

/// Renders `TEST_STRING` twice — once at `METRIC_FONT_SIZE` (the exact size
/// Q2 metrics above were measured at) and once at `EVIDENCE_DISPLAY_SIZE`
/// (purely for legibility) — into a single PNG, stacked top to bottom.
fn render_evidence_png(display_font: &CTFont, output_path: &Path) {
    let big_font = display_font.clone_with_font_size(EVIDENCE_DISPLAY_SIZE);

    let small_line = build_line(display_font, TEST_STRING);
    let big_line = build_line(&big_font, TEST_STRING);
    let small_bounds = small_line.get_typographic_bounds();
    let big_bounds = big_line.get_typographic_bounds();

    let content_width = small_bounds.width.max(big_bounds.width);
    let content_height = small_bounds.ascent
        + small_bounds.descent
        + small_bounds.leading
        + LINE_GAP
        + big_bounds.ascent
        + big_bounds.descent
        + big_bounds.leading;

    let width = (content_width + 2.0 * CANVAS_PADDING).ceil() as usize;
    let height = (content_height + 2.0 * CANVAS_PADDING).ceil() as usize;

    let context = create_bitmap_context(width, height);
    fill_background(&context, width, height);

    let (fr, fg, fb) = FOREGROUND_RGB;
    context.set_rgb_fill_color(fr, fg, fb, 1.0);

    // CGContext's default (unflipped) coordinate origin for a
    // self-allocated bitmap context is bottom-left with y increasing
    // upward, matching CTLine's own drawing convention (no flip transform
    // needed for glyphs to come out right-side-up). The pixel buffer
    // `CGBitmapContextGetData` returns is nonetheless stored top-down, so
    // "near the top of the image" means "near `height`", not "near 0".
    let small_baseline_y = height as f64 - CANVAS_PADDING - small_bounds.ascent;
    context.set_text_position(CANVAS_PADDING, small_baseline_y);
    small_line.draw(&context);

    let big_baseline_y = small_baseline_y
        - small_bounds.descent
        - small_bounds.leading
        - LINE_GAP
        - big_bounds.ascent;
    context.set_text_position(CANVAS_PADDING, big_baseline_y);
    big_line.draw(&context);

    save_context_as_png(context, width, height, output_path);
}

fn create_bitmap_context(width: usize, height: usize) -> CGContext {
    let color_space = CGColorSpace::create_device_rgb();
    let bytes_per_row = width * 4;
    CGContext::create_bitmap_context(
        None,
        width,
        height,
        8,
        bytes_per_row,
        &color_space,
        kCGImageAlphaPremultipliedLast,
    )
}

fn fill_background(context: &CGContext, width: usize, height: usize) {
    let (r, g, b) = BACKGROUND_RGB;
    context.set_rgb_fill_color(r, g, b, 1.0);
    context.fill_rect(CGRect::new(
        &CGPoint::new(0.0, 0.0),
        &CGSize::new(width as f64, height as f64),
    ));
}

/// Extracts the bitmap context's raw pixel buffer and writes it out as a
/// PNG. Copies row-by-row via `bytes_per_row()` (queried from the context
/// rather than assumed) in case CoreGraphics ever pads rows beyond the
/// requested `width * 4` bytes on some OS version.
fn save_context_as_png(mut context: CGContext, width: usize, height: usize, output_path: &Path) {
    let bytes_per_row = context.bytes_per_row();
    let raw = context.data();
    let rgba: Vec<u8> = raw
        .chunks(bytes_per_row)
        .take(height)
        .flat_map(|row| &row[..width * 4])
        .copied()
        .collect();

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .expect("evidence asset directory must be creatable (or already exist)");
    }

    let image = image::RgbaImage::from_raw(width as u32, height as u32, rgba)
        .expect("raw buffer length must equal width * height * 4 by construction above");
    image
        .save(output_path)
        .expect("failed to write evidence PNG — check disk space / permissions");
}
