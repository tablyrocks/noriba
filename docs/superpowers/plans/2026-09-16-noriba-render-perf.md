# noriba Grid Render Performance Optimization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate input and display sluggishness when the noriba window is maximized by optimizing the render hot path in `GridPainter` (background pass Run-Length span batching and default bg skip) and `TextEngine` (zero-allocation UTF-16 stack buffer encoding).

**Architecture:** Replace the 1-cell-at-a-time `ctx.FillRectangle` background loop in `GridPainter` with a single full-grid fill of `default_bg` plus an in-place run-length span scanner (`for_each_non_default_bg_span`) for colored cells, reducing background draw calls from 12,000–30,000 to ~1–30 per frame. In `TextEngine`, replace `ch.to_string()` and `HSTRING::from(...)` heap allocations in `draw_char` and `draw_cluster` with stack-allocated UTF-16 buffers (`[u16; 2]` and `[u16; 32]`), dropping per-frame heap allocations from thousands to zero. Validate using `grid_golden.rs` against the post-optimization baseline hash `9a272229094168dd` (Task 1 intentionally eliminates fractional-cell-boundary antialias seams, shifting the pre-optimization baseline `e615ab8786713cd6` by ≤ 1/255 on 0.43% of channels — see spec §4.2).

**Tech Stack:** Rust 1.98.1 (pinned), `windows` crate `=0.62.2` (pinned), Direct2D / DirectWrite, workspace edition 2024 / resolver 3.

**Spec:** [`docs/superpowers/specs/2026-09-16-noriba-render-perf-design.md`](../specs/2026-09-16-noriba-render-perf-design.md)

## Global Constraints

- **Target OS:** Windows 10 22H2 / Windows 11 only (`#[cfg(target_os = "windows")]` gates where applicable).
- **Rust toolchain:** 1.98.1 pinned via `rust-toolchain.toml`; do not bump.
- **`windows` crate:** `=0.62.2` pinned in workspace deps; do not bump.
- **Workspace edition:** 2024, `resolver = "3"`.
- **Comments:** English only (per CLAUDE.md).
- **Commit messages:** English, one-line conventional commits (`perf(...)`, `test(...)`, etc.).
- **Branch:** `feature/perf-grid-render` single branch.
- **Verification gate:** `cargo test --workspace`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and golden test hash `9a272229094168dd` (post-optimization baseline; see spec §5.1 for provenance).

---

## File Structure

- **`crates/noriba-render/src/grid_painter.rs`**
  - Add `for_each_non_default_bg_span(row: &Row, cols: u16, f: impl FnMut(u16, u16, &Color))` helper.
  - In `GridPainter::paint`: fill `grid_rect` with `default_bg` in 1 call, then invoke `for_each_non_default_bg_span` to draw coalesced non-default background spans.
  - Inline unit tests in `mod tests` verifying span coalescing, default bg omission, and edge-of-row boundary cases.
- **`crates/noriba-render/src/text.rs`**
  - Modify `draw_char` to encode into stack buffer `[u16; 2]` via `ch.encode_utf16(&mut buf)` with zero heap allocation.
  - Modify `draw_cluster` to encode into stack buffer `[u16; 32]` with heap fallback only for >32 units.
  - Inline unit tests in `mod tests` verifying BMP, astral surrogate pairs, and cluster sequences.
- **`crates/noriba-render/tests/grid_golden.rs`**
  - Existing offscreen Direct2D snapshot test verifying hash match `9a272229094168dd` (post-optimization baseline).

---

### Task 1: Background Pass Optimization in `GridPainter`

**Files:**
- Modify: `crates/noriba-render/src/grid_painter.rs:301-315`
- Test: `crates/noriba-render/src/grid_painter.rs` (inline unit tests)
- Test: `crates/noriba-render/tests/grid_golden.rs`

**Interfaces:**
- Produces: `for_each_non_default_bg_span(row: &Row, cols: u16, f: impl FnMut(u16, u16, &Color))`
- Modifies: `GridPainter::paint` background pass

- [x] **Step 1: Write failing unit tests for `for_each_non_default_bg_span`**

In `crates/noriba-render/src/grid_painter.rs` under `#[cfg(test)] mod tests`, add tests for span batching:

```rust
#[test]
fn bg_spans_skips_default_bg_and_merges_contiguous_colors() {
    use noriba_terminal::{Cell, Color, Row};
    let mut row = Row::new(8);
    // cells: [Default, Default, Red, Red, Red, Blue, Default, Blue]
    row.cells[2].bg = Color::Indexed(1);
    row.cells[3].bg = Color::Indexed(1);
    row.cells[4].bg = Color::Indexed(1);
    row.cells[5].bg = Color::Indexed(4);
    row.cells[7].bg = Color::Indexed(4);

    let mut spans = Vec::new();
    for_each_non_default_bg_span(&row, 8, |start, end, color| {
        spans.push((start, end, *color));
    });

    assert_eq!(
        spans,
        vec![
            (2, 5, Color::Indexed(1)),
            (5, 6, Color::Indexed(4)),
            (7, 8, Color::Indexed(4)),
        ]
    );
}

#[test]
fn bg_spans_empty_when_all_default() {
    use noriba_terminal::Row;
    let row = Row::new(10);
    let mut count = 0;
    for_each_non_default_bg_span(&row, 10, |_, _, _| count += 1);
    assert_eq!(count, 0);
}
```

- [x] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-render --lib bg_spans`
Expected: FAIL (cannot find function `for_each_non_default_bg_span`)

- [x] **Step 3: Implement `for_each_non_default_bg_span` and update `GridPainter::paint`**

In `crates/noriba-render/src/grid_painter.rs`:

```rust
/// Scan `row` up to `cols` and invoke `f(start_col, end_col_exclusive, color)`
/// for each contiguous span of non-default background color. Cells with
/// `Color::Default` are skipped because the caller already clears the entire
/// grid background in one shot.
pub(crate) fn for_each_non_default_bg_span(
    row: &Row,
    cols: u16,
    mut f: impl FnMut(u16, u16, &Color),
) {
    let mut c = 0;
    let limit = (cols as usize).min(row.cells.len());
    while c < limit {
        let cell = &row.cells[c];
        if cell.bg == Color::Default {
            c += 1;
            continue;
        }
        let span_bg = &cell.bg;
        let start_c = c as u16;
        c += 1;
        while c < limit && &row.cells[c].bg == span_bg {
            c += 1;
        }
        f(start_c, c as u16, span_bg);
    }
}
```

In `GridPainter::paint`:
Replace lines 301–315 with:

```rust
            // Background pass.
            // 1. Fill entire grid with default background in a single draw call.
            let grid_rect = D2D_RECT_F {
                left: origin.0,
                top: origin.1,
                right: origin.0 + cols as f32 * cw,
                bottom: origin.1 + lines as f32 * ch,
            };
            ctx.FillRectangle(&grid_rect, &self.default_bg);

            // 2. Only paint spans with non-default background colors. Contiguous
            // cells with the same color on the same line are coalesced into a
            // single FillRectangle call.
            for r in 0..lines {
                let row = rows[r as usize];
                for_each_non_default_bg_span(row, cols, |start_c, end_c, bg| {
                    let brush = self.brush_for_bg(bg);
                    let rect = D2D_RECT_F {
                        left: origin.0 + start_c as f32 * cw,
                        top: origin.1 + r as f32 * ch,
                        right: origin.0 + end_c as f32 * cw,
                        bottom: origin.1 + (r as f32 + 1.0) * ch,
                    };
                    ctx.FillRectangle(&rect, brush);
                });
            }
```

- [x] **Step 4: Run tests to verify unit test passes and golden test hash matches**

Run: `cargo test -p noriba-render --lib bg_spans`
Expected: PASS

Run: `cargo test -p noriba-render --test grid_golden -- --ignored --nocapture`
Expected: PASS with `grid_golden hash: 9a272229094168dd` (post-optimization baseline; drifts ≤ 1/255 on ≤ 1% of channels from the pre-optimization baseline `e615ab8786713cd6` — this drift IS the seam-elimination win, see spec §4.2).

- [x] **Step 5: Commit Task 1**

```powershell
git add crates/noriba-render/src/grid_painter.rs
git commit -m "perf(render): coalesce background spans and skip default bg fill"
```

---

### Task 2: Zero-Allocation Foreground Pass in `TextEngine`

**Files:**
- Modify: `crates/noriba-render/src/text.rs:141-218`
- Test: `crates/noriba-render/src/text.rs` (inline unit tests)
- Test: `crates/noriba-render/tests/grid_golden.rs`

**Interfaces:**
- Modifies: `TextEngine::draw_char`, `TextEngine::draw_cluster`
- Produces: `encode_char_utf16`, `encode_cluster_utf16`

- [x] **Step 1: Write failing unit tests for UTF-16 stack encoding helpers**

In `crates/noriba-render/src/text.rs` under `#[cfg(test)] mod tests`, add:

```rust
#[test]
fn encode_char_utf16_handles_bmp_and_astral_scalars() {
    let mut buf = [0u16; 2];
    // BMP character: 1 code unit
    let res = encode_char_utf16('A', &mut buf);
    assert_eq!(res, &[0x0041]);

    // Japanese Kanji (BMP): 1 code unit
    let res = encode_char_utf16('漢', &mut buf);
    assert_eq!(res, &[0x6F22]);

    // Emoji (Astral, surrogate pair): 2 code units
    let res = encode_char_utf16('🦀', &mut buf);
    assert_eq!(res, &[0xD83E, 0xDD80]);
}

#[test]
fn encode_cluster_utf16_stack_and_fallback() {
    let mut stack_buf = [0u16; 32];
    let mut heap_buf = None;

    // Standard emoji cluster (e.g. 🎉)
    let s = encode_cluster_utf16("🎉", &mut stack_buf, &mut heap_buf);
    assert_eq!(s, &[0xD83C, 0xDF89]);
    assert!(heap_buf.is_none());

    // ZWJ family sequence (👨‍👩‍👧‍👦 = 7 code units)
    let s = encode_cluster_utf16("👨‍👩‍👧‍👦", &mut stack_buf, &mut heap_buf);
    assert_eq!(s.len(), 7);
    assert!(heap_buf.is_none());
}
```

- [x] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-render --lib encode_char_utf16`
Expected: FAIL (cannot find function `encode_char_utf16`)

- [x] **Step 3: Implement helpers and update `draw_char` / `draw_cluster`**

In `crates/noriba-render/src/text.rs`:

```rust
/// Encode a single `char` into UTF-16 using a stack-allocated buffer without
/// any heap allocation.
pub(crate) fn encode_char_utf16(ch: char, buf: &mut [u16; 2]) -> &[u16] {
    ch.encode_utf16(buf)
}

/// Encode a grapheme cluster string into UTF-16 using `stack_buf` when length <= 32,
/// only spilling to `heap_buf` for abnormally long clusters.
pub(crate) fn encode_cluster_utf16<'a>(
    text: &str,
    stack_buf: &'a mut [u16; 32],
    heap_buf: &'a mut Option<Vec<u16>>,
) -> &'a [u16] {
    let mut len = 0;
    for u in text.encode_utf16() {
        if len < stack_buf.len() && heap_buf.is_none() {
            stack_buf[len] = u;
            len += 1;
        } else {
            let v = heap_buf.get_or_insert_with(|| {
                let mut vec = Vec::with_capacity(text.len());
                vec.extend_from_slice(&stack_buf[..len]);
                vec
            });
            v.push(u);
        }
    }
    if let Some(ref h) = heap_buf {
        h.as_slice()
    } else {
        &stack_buf[..len]
    }
}
```

Update `TextEngine::draw_char`:
```rust
    pub fn draw_char(
        &self,
        context: &ID2D1DeviceContext,
        ch: char,
        x: f32,
        y: f32,
        brush: &ID2D1SolidColorBrush,
        cell_span: u16,
    ) {
        let mut buf = [0u16; 2];
        let wide = encode_char_utf16(ch, &mut buf);
        let span = cell_span.max(1) as f32;
        let left = snap_to_pixel(x, self.dpi_scale);
        let top = snap_to_pixel(y, self.dpi_scale);
        unsafe {
            context.DrawText(
                wide,
                &self.format,
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left,
                    top,
                    right: left + self.cell_width * span,
                    bottom: top + self.cell_height,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
```

Update `TextEngine::draw_cluster`:
```rust
    pub fn draw_cluster(
        &self,
        context: &ID2D1DeviceContext,
        text: &str,
        x: f32,
        y: f32,
        brush: &ID2D1SolidColorBrush,
        cell_span: u16,
    ) {
        let mut stack_buf = [0u16; 32];
        let mut heap_buf = None;
        let wide = encode_cluster_utf16(text, &mut stack_buf, &mut heap_buf);
        let span = cell_span.max(1) as f32;
        let left = snap_to_pixel(x, self.dpi_scale);
        let top = snap_to_pixel(y, self.dpi_scale);
        unsafe {
            context.DrawText(
                wide,
                &self.format,
                &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left,
                    top,
                    right: left + self.cell_width * span,
                    bottom: top + self.cell_height,
                },
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
```

- [x] **Step 4: Run tests to verify unit tests pass and golden test hash matches**

Run: `cargo test -p noriba-render --lib encode_char_utf16`
Expected: PASS

Run: `cargo test -p noriba-render --test grid_golden -- --ignored --nocapture`
Expected: PASS with `grid_golden hash: 9a272229094168dd` (unchanged from Task 1 — Task 2 is pixel-perfect on its own).

- [x] **Step 5: Commit Task 2**

```powershell
git add crates/noriba-render/src/text.rs
git commit -m "perf(render): eliminate heap allocations in draw_char and draw_cluster"
```

---

### Task 3: Workspace Suite & Golden Hash Final Verification

**Files:**
- Test: All crates across workspace

- [x] **Step 1: Run full test suite across workspace**

Run: `cargo test --workspace`
Expected: All tests pass. _(2026-09-16 verified: all suites green, 45+170+79+50+…+208 tests pass across the workspace, 0 failed.)_

- [x] **Step 2: Run clippy and format check**

Run:
```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: Zero warnings, zero formatting diffs. _(2026-09-16 verified: fmt clean, clippy clean.)_

- [x] **Step 3: Run golden test one final time**

Run: `cargo test -p noriba-render --test grid_golden -- --ignored --nocapture`
Expected: PASS with `grid_golden hash: 9a272229094168dd`.

- [x] **Step 4: Commit any cleanups if needed** _(N/A — fmt & clippy clean on first run. The follow-up `docs(render): update grid_golden baseline to post-optimization hash` commit replaces this step.)_

If fmt or clippy required minor reflowing:
```powershell
git commit -am "chore: format and clippy cleanups"
```

---

### Task 4: Manual QA Verification

**Files:**
- Verify: `noriba-gui` and `noriba-gallery` applications

- [ ] **Step 1: Launch noriba and maximize window**

Run: `cargo run -p noriba-gui`
- Maximize the window.
- Type characters rapidly (e.g. `ls -la`, typing long command lines, holding down keys, BackSpace).
- Verify: Immediate responsive cursor and characters with zero sluggishness or delay.

- [ ] **Step 2: High-frequency terminal output**

Inside maximized terminal:
- Run `Get-ChildItem -Recurse C:\Windows\System32` (or bash equivalent).
- Verify: Smooth, fast scroll without freezing or stuttering.

- [ ] **Step 3: Japanese IME inline conversion**

Inside maximized terminal:
- Switch to Japanese input (ATOK / MS-IME).
- Type `henkankouho` and press Space to convert.
- Verify: Preedit overlay, underlines, and target highlight are positioned accurately.

- [ ] **Step 4: PreviewCarousel thumbnail check**

- Spawn 2 additional terminals (`+ WSL` or `+ PS5`).
- Verify: Preview cards in carousel render scaled-down terminals correctly with proper active highlight.

- [ ] **Step 5: Widget showcase audit**

Run: `cargo run -p noriba-gallery`
- Verify: All 13 composed widgets in the gallery render correctly.
