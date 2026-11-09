# Issue #180: Clip Terminal Grid to Grid Bounds Design Specification

## 1. Background & Problem Statement

In `noriba`, the main terminal container (`MainTerminalContainer`) provides a 10px body padding (`BODY_PADDING_PX = 10.0`) surrounding the centered terminal grid. The terminal grid has dimensions `grid_w = cols * cw` and `grid_h = lines * ch`, placed at `(grid_ox, grid_oy)`.

When users select Japanese or CJK monospace fonts (such as Bizin Gothic, BIZ UDGothic, or certain fallback fonts) where Box Drawing characters (U+2500..U+257F, e.g. `─`, `│`, `┌`, `┐`, `└`, `┘`) have full-width glyph advances (~2 cells wide, ~21 DIPs) while terminal applications and `noriba-terminal` treat them as 1 cell wide (`char_cell_width = 1`), rendering a horizontal line across the entire width of the terminal (such as divider lines in CLI applications like Antigravity, Claude Code, htop) causes the glyph at the rightmost column (`cols - 1`) to extend past the right edge of the terminal grid (`grid_ox + grid_w`).

Currently, `paint_active_grid` in `noriba-gui` clips only to `ClipShape::BottomRounded { bounds: Bounds::from(body_rect), radius: radius_px }`. Because `body_rect` is 10px larger than the grid on all sides, wide glyphs at the rightmost column protrude past the terminal grid boundary directly into the container's 10px padding area. Similarly, glyph descenders or vertical box drawing at the bottom edge could bleed into the bottom padding.

## 2. Goals & Non-Goals

### Goals
1. Ensure the terminal grid in `GridPainter::paint` is strictly clipped to its layout bounds `grid_rect` (`(origin.0, origin.1, origin.0 + cols * cw, origin.1 + lines * ch)`).
2. Prevent any glyph advance overhangs, box-drawing characters, cursors, or IME overlays at the boundary of the grid from bleeding into the container padding or adjacent UI elements.
3. Preserve internal glyph overhangs (such as natural italic kerning or overhanging symbols like U+26A0 `⚠`) across cells *inside* the grid.
4. Verify the behavior with automated op-stream tests (`RecordingCanvas`) and pixel readback tests (`D2dBackend` on Windows and `MetalCanvas` on macOS).
5. Pass cross-platform type checks (`cargo check-win`, `cargo check-mac`), lints (`clippy`), formatting (`cargo fmt`), and manifest validation (`cargo xtask qa lint`).

### Non-Goals
- Per-cell clipping of normal text glyphs inside the grid: intra-cell overhangs are intentional for font legibility and ClearType/kerning fidelity (see `d2d::glyph_cache::tests::overhanging_glyph_is_not_clipped`).
- Changing the terminal's character width table: box drawing characters must remain 1 cell in `noriba-terminal` so cursor positions and line wraps match standard terminal application expectations.

## 3. Technical Architecture & Implementation

### 3.1 Clipping in `GridPainter::paint`
In `crates/noriba-render/src/grid/mod.rs`, `GridPainter::paint` calculates `grid_rect`:
```rust
let grid_rect = Bounds {
    left: origin.0,
    top: origin.1,
    right: origin.0 + cols as f32 * cw,
    bottom: origin.1 + lines as f32 * ch,
};
```
We wrap the entire painting logic in:
```rust
canvas.push_clip(ClipShape::Rect {
    bounds: grid_rect,
    antialiased: true,
});
// 1. Fill entire grid with default background
// 2. Non-default background spans
// 3. Selection highlight pass
// 4. Foreground glyph pass
// 5. Link underline pass
// 6. Cursor pass
// 7. Composition overlay pass
canvas.pop_clip();
```

### 3.2 Benefits of Whole-Grid Clipping in `GridPainter`
1. **Universal coverage**: Every caller of `GridPainter::paint` (`paint_active_grid` in main terminal, `paint_remote_grid` for remote terminals, `ScaledTerminalRenderer` in preview cards/gallery, snapshots) automatically inherits grid clipping without duplicated clipping logic.
2. **Minimal overhead**: Exactly one `push_clip` and one `pop_clip` per frame (D2D `PushAxisAlignedClip` / `PopAxisAlignedClip` and Metal scissor rect set).
3. **No cell-by-cell performance penalty**: Internal cells draw freely without clipping overhead.

### 3.3 Test Strategy
1. **Op-Stream Verification**: Update `recording_tests.rs` in `noriba-render` to assert that `PushClip(ClipShape::Rect)` is emitted first and `PopClip` is emitted last.
2. **Pixel Readback Test (`grid_bounds_clip.rs`)**:
   Render a terminal grid with a box-drawing character `─` (and/or wide glyph with span 1) at column `cols - 1`. Read back the pixel buffer and assert that every pixel with `x >= origin.0 + cols * cw` is untouched (exact clear/background color).
3. **QA Manifest**: Add `RENDER-038` to `docs/qa/render.toml`.
