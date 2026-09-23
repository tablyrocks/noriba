//! Glyph-inclusive snapshot, for eyeballing a refactor before and after
//! ON THE SAME MACHINE.
//!
//! Not a committed fixture and not a CI gate. The terminal font is
//! system-installed (`Cascadia Mono` by default) and
//! `apply_text_rendering_params` inherits the user's own ClearType gamma,
//! contrast and level — so the exact pixels are a property of the
//! machine, not of the code. What IS machine-independent lives in
//! `grid_geometry.rs`.
//!
//! Usage:
//!   cargo test -p noriba-render --test grid_golden -- --ignored --nocapture
//! then record the printed hash in the plan doc, refactor, and run again.

#![cfg(target_os = "windows")]

mod common;

use common::OffscreenTarget;
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GraphicsDevice, GridPainter};
use noriba_terminal::{CursorStyle, Row, Terminal};

const W: u32 = 640;
const H: u32 = 320;
const COLS: u16 = 50;
const ROWS: u16 = 6;

// SGR colour (indexed and truecolor), full-width Japanese, box drawing
// and an emoji cluster — the same content used to judge whether text is
// still readable at 0.45x scale.
const SAMPLE: &[u8] = b"\x1b[32m$ pnpm dev\x1b[0m\r\n\
    \x1b[38;2;120;200;255mready on :3000\x1b[0m\r\n\
    \xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e\xe3\x81\xae\xe8\xa1\xa8\xe7\xa4\xba\r\n\
    \xe2\x94\x8c\xe2\x94\x80\xe2\x94\x80\xe2\x94\x90 box drawing\r\n\
    \xf0\x9f\x8e\x89 emoji cluster\r\n";

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Write BGRA pixels (as returned by `OffscreenTarget::read_back`) out as
/// a binary PPM (P6). PPM needs no crate — a text header followed by raw
/// RGB triples — and is a format any image viewer can open, which is all
/// a human eyeballing a before/after snapshot needs.
fn write_ppm(path: &std::path::Path, buf: &[u8], width: u32, height: u32) {
    let mut out = Vec::with_capacity(buf.len() + 32);
    out.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
    for chunk in buf.as_chunks::<4>().0 {
        // BGRA -> RGB, dropping alpha.
        out.push(chunk[2]);
        out.push(chunk[1]);
        out.push(chunk[0]);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create target dir");
    }
    std::fs::write(path, &out).expect("write PPM");
}

#[test]
#[ignore = "machine-specific snapshot; run manually for before/after comparison"]
fn dump_full_grid_snapshot() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut painter = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    )
    .expect("GridPainter::new");
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    let mut term = Terminal::new(COLS, ROWS);
    term.feed(SAMPLE);

    let rows: Vec<&Row> = (0..term.viewport_rows())
        .map(|r| term.visible_row(r).expect("visible_row"))
        .collect();

    // Exercise a cursor and a selection span too, since those are part
    // of what a later refactor (moving DPI out of the font size, into
    // Direct2D) could disturb.
    let cursor = Some((4u16, 1u16, CursorStyle::Block));
    let selection_spans: [(u16, u16, u16); 1] = [(0, 0, 10)];

    // IME composition overlay: `paint_composition_overlay` is a separate
    // coordinate path from the grid/cursor above, and is the highest-risk
    // area of the DPI migration (a drift there grows toward the
    // bottom-right instead of failing loudly). Anchored away from (0, 0)
    // so a coordinate regression has somewhere to show up, with a mix of
    // attr bytes 0 (Input, underlined), 1 (TargetConverted, selection
    // background) and 3 (Hint, dimmed foreground) so all three overlay
    // styles are pinned. `attrs` is one byte per UTF-16 code unit; all
    // four kanji below are BMP, so it's one byte per character.
    let composition_text = "変換候補";
    let composition_attrs: [u8; 4] = [0, 1, 1, 3];
    let composition = Some((
        composition_text,
        composition_attrs.as_slice(),
        2usize,
        6u16,
        3u16,
    ));

    target.draw(&device, |ctx| {
        unsafe { ctx.Clear(Some(&painter.background())) };
        painter
            .paint(
                ctx,
                (0.0, 0.0),
                &rows,
                term.cols(),
                term.viewport_rows(),
                cursor,
                true,
                &selection_spans,
                composition,
            )
            .expect("paint");
    });

    let buf = target.read_back();

    // Not a claim that the RIGHT thing was drawn — only that something
    // was. A buffer that's empty or a single uniform colour would mean
    // the paint call silently drew nothing, which is worth failing on
    // even though this test is otherwise a manual tool, not a gate.
    assert!(!buf.is_empty(), "readback should not be empty");
    let first = buf[0..4].to_vec();
    let uniform = buf
        .as_chunks::<4>()
        .0
        .iter()
        .all(|px| px == first.as_slice());
    assert!(
        !uniform,
        "readback is a single uniform colour — nothing was drawn"
    );

    let hash = fnv1a(&buf);
    println!("grid_golden hash: {hash:016x}");

    let out_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/grid_golden.ppm");
    write_ppm(&out_path, &buf, W, H);
    println!("grid_golden PPM written to: {}", out_path.display());
}
