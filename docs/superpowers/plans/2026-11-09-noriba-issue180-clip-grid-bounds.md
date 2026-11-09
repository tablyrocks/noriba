# Issue #180: Clip Terminal Grid to Grid Bounds Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:noriba-subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Clip terminal grid drawing in `GridPainter::paint` to `grid_rect` so that box-drawing characters and overhanging glyphs at the grid perimeter do not bleed into container padding.

**Architecture:** Wrap the paint operations in `GridPainter::paint` (`crates/noriba-render/src/grid/mod.rs`) between `canvas.push_clip(ClipShape::Rect { bounds: grid_rect, antialiased: true })` and `canvas.pop_clip()`. Update op-stream tests in `recording_tests.rs` and add regression pixel tests in `crates/noriba-render/tests/grid_bounds_clip.rs` and `docs/qa/render.toml`.

**Tech Stack:** Rust, Direct2D (`windows-rs`), Metal/CoreText (`objc2`), `noriba-render`.

**Spec:** `docs/superpowers/specs/2026-11-09-noriba-issue180-clip-grid-bounds-design.md`

## Global Constraints

- Pinned toolchain: Rust 1.98.1 (`cargo check-win` and `cargo check-mac` with zero Clippy warnings).
- Single-line English commits and English comments.
- Zero Bare Subagent Invariant: When executing tasks via subagents, always specify `--model <model>` and `--effort <level>`.

---

### Task 1: Add Whole-Grid Clipping in `GridPainter::paint` & Update Op-Stream Tests

**Files:**
- Modify: `crates/noriba-render/src/grid/mod.rs`
- Modify: `crates/noriba-render/src/grid/recording_tests.rs`

- [x] **Step 1: Update `GridPainter::paint` to push and pop `ClipShape::Rect`**
Wrap the body of `GridPainter::paint` in `crates/noriba-render/src/grid/mod.rs` with `canvas.push_clip(ClipShape::Rect { bounds: grid_rect, antialiased: true })` and `canvas.pop_clip()`.

- [x] **Step 2: Update `recording_tests.rs` to reflect `PushClip` and `PopClip`**
Update `b_focused_block_cursor_fills_then_restamps_the_glyph_in_default_bg` and `e_ime_hint_style_draws_the_glyph_at_half_alpha_without_underline_then_the_caret` to verify `PushClip` at index 0 and `PopClip` at index `n - 1`. Add a dedicated unit test `grid_paint_emits_push_and_pop_clip_matching_grid_bounds`.

- [x] **Step 3: Run unit tests to verify pass**
```powershell
cargo test -p noriba-render --lib
```

- [x] **Step 4: Commit changes**
```powershell
git commit -m "feat(render): clip terminal grid to grid bounds in GridPainter::paint (#180)"
```

---

### Task 2: Add Pixel Regression Test & QA Manifest Entry

**Files:**
- Create: `crates/noriba-render/tests/grid_bounds_clip.rs`
- Modify: `docs/qa/render.toml`

- [x] **Step 1: Write pixel readback regression test in `crates/noriba-render/tests/grid_bounds_clip.rs`**
Render a grid with a box-drawing character or wide character at column `cols - 1`, and verify that pixels past `origin.0 + cols * cw` are strictly untouched.

- [x] **Step 2: Add `RENDER-038` to `docs/qa/render.toml` and run QA lint**
```powershell
cargo xtask qa lint
```

- [x] **Step 3: Run regression test**
```powershell
cargo test -p noriba-render --test grid_bounds_clip
```

- [x] **Step 4: Commit changes**
```powershell
git commit -m "test(render): verify grid boundary clipping prevents glyph bleed (#180)"
```

---

### Task 3: Dual-Gate Verification & History Documentation

**Files:**
- Modify: `docs/history.md`

- [x] **Step 1: Run cross-platform checks and full workspace tests**
```powershell
cargo check-win
cargo check-mac
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo test --workspace
```

- [x] **Step 2: Update `docs/history.md`**
Record Issue #180 under `## Unreleased / Next Release`.

- [x] **Step 3: Commit documentation updates**
```powershell
git commit -m "docs: record terminal grid boundary clipping in history (#180)"
```
