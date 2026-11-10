# Issue #79: Reflow Line-Fill Coloured Row Split Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `noriba-subagent-driven-development` or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prevent full-width coloured rows (such as Claude Code diffs or BCE cleared lines) from splitting into a text row and a solid-colour blank row when narrowing the terminal, by treating trailing uniform-background blanks as a "line fill" that is trimmed before re-chunking and re-padded at the new width.

**Architecture:** Extend the reflow pipeline in `crates/noriba-terminal/src/terminal/ops.rs`: introduce a `LogicalLine` structure carrying `cells: Vec<Cell>` and `fill_bg: Color`. When trimming trailing cells from logical lines, extract trailing uniform-background spaces (`attrs == default`, `link == None`, `text == None`, `bg != Default`) as `fill_bg`. During `reflow_lines`, pad the right edge of the last chunk (or an empty line) with `fill_bg` instead of `Cell::default()`.

**Tech Stack:** Rust, `noriba-terminal`, pure-Rust VT and buffer operations.

**Spec:** [`docs/superpowers/specs/2026-11-10-noriba-reflow-coloured-row-split-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-10-noriba-reflow-coloured-row-split-design.md)

**Security Review:** Not Required (memory-only reflow calculation; touches no IPC, shell, or file paths).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77) (`ops.rs` is currently 893 lines, expected ~930 lines).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Never weaken existing cursor clamp and wide-character wrap invariants.

---

## Phase 1: Line-Fill Extraction & Data Structure

### Task 1: Define `LogicalLine` and Line-Fill Trimming in `ops.rs`

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/ops.rs`
- Test: `crates/noriba-terminal/src/terminal/tests/reflow.rs`

**Interfaces:**
- Produces:
  ```rust
  struct LogicalLine {
      cells: Vec<Cell>,
      fill_bg: Color,
  }
  fn trim_line_fill(cells: &mut Vec<Cell>) -> Color;
  ```

- [ ] **Step 1: Write failing unit test for line-fill trimming**
  In `crates/noriba-terminal/src/terminal/tests/reflow.rs`:
  - Test that trailing default blanks are stripped without setting `fill_bg`.
  - Test that trailing blanks with uniform `bg = Color::Indexed(4)` are stripped and yield `fill_bg = Color::Indexed(4)`.
  - Test that an entirely blank row with uniform `bg = Color::Indexed(4)` yields `cells.is_empty()` and `fill_bg = Color::Indexed(4)`.
  - Test that intermediate spaces inside text (e.g. `"a  b"` followed by coloured blanks) preserve `"a  b"`.
  - Test that blanks with attributes (e.g. underline or OSC 8 link) are not treated as line fill.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-terminal --test reflow
  ```

- [ ] **Step 3: Implement `LogicalLine` and `trim_line_fill` in `ops.rs`**
  - Define `LogicalLine` and helper `is_fill_blank(cell: &Cell, expected_bg: Color) -> bool`.
  - In `reflow_screen_to_cols`, convert `Vec<Vec<Cell>>` into `Vec<LogicalLine>` by trimming `Cell::default()` first, then popping any trailing uniform-background blanks and recording `fill_bg`.
  - Maintain cursor clamp logic: if `line.cells.is_empty()`, keep original column; otherwise clamp to `line.cells.len()`.

- [ ] **Step 4: Run test and cross-target check**
  ```powershell
  cargo test -p noriba-terminal
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit and create Draft PR**
  - Commit: `feat(terminal): extract line fill background during logical line reflow (#79)`
  - Push branch: `git push -u origin feature/issue-79-reflow-coloured-row-split`
  - Create draft PR:
    ```powershell
    gh pr create --draft --title "feat(terminal): prevent coloured row split on reflow (#79)" --body "Closes #79. Treats trailing uniform-background blanks as a line fill and re-pads at the new width."
    ```

---

## Phase 2: Reflow Padding & Split Prevention

### Task 2: Update `reflow_lines` to Pad with `fill_bg` and Prevent Row Split

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/ops.rs`
- Test: `crates/noriba-terminal/src/terminal/tests/reflow.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/bce.rs`

**Interfaces:**
- Consumes: `LogicalLine { cells, fill_bg }`
- Produces:
  ```rust
  fn reflow_lines(
      lines: &[LogicalLine],
      cols: u16,
      cursor_pos: Option<(usize, u16)>,
  ) -> (Vec<Row>, Option<(usize, u16)>);
  ```

- [ ] **Step 1: Write failing unit tests for narrowing reflow and empty row reflow**
  In `crates/noriba-terminal/src/terminal/tests/reflow.rs`:
  - `reflow_shrinking_coloured_line_does_not_split`:
    80-column line with 20 text chars + 60 blue blanks narrowed to 60 columns. Verify output row count is 1 (not 2), `wrapped == false`, cols 0..20 are text, and cols 20..60 are blue blanks.
  - `reflow_full_width_coloured_blank_row_preserves_single_row`:
    20-column line filled entirely with blue blanks narrowed to 10 columns (verify 1 row of 10 blue blanks) and widened to 30 columns (verify 1 row of 30 blue blanks).
  - `reflow_wrapped_coloured_line_pads_only_last_chunk`:
    A 15-char text line with blue line-fill narrowed to 10 cols creates Chunk 1 (10 chars, fully packed, wrapped=false) and Chunk 2 (5 chars text + 5 cols blue fill, wrapped=true).
  In `crates/noriba-terminal/src/terminal/tests/bce.rs`:
  - Update `reflow_keeps_coloured_blanks` to assert that when a 10-column BCE cleared line is widened to 20 columns, columns 10..20 are now padded with the blue background rather than default black.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-terminal --test reflow
  cargo test -p noriba-terminal --test bce
  ```

- [ ] **Step 3: Implement `fill_bg` padding in `reflow_lines`**
  - Update `reflow_lines` to accept `&[LogicalLine]`.
  - For empty lines (`line.cells.is_empty()`):
    If `line.fill_bg != Color::Default`, emit a row where all `cols` cells have `bg: line.fill_bg`.
    Otherwise, emit `Row::blank(cols)`.
  - For non-empty lines:
    When constructing each `Row`, initialize `cells` with `Cell { bg: line.fill_bg, ..Cell::default() }` if `line.fill_bg != Color::Default`, or `Cell::default()`.
    Only the last chunk retains the trailing padding; previous chunks are fully covered by character cells (`col_used == cols`).

- [ ] **Step 4: Verify tests pass and cross-target check**
  ```powershell
  cargo test -p noriba-terminal
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and post review comment to PR**
  - Commit: `feat(terminal): pad reflowed chunks with line fill background (#79)`
  - Push: `git push origin feature/issue-79-reflow-coloured-row-split`
  - Post review comment:
    ```powershell
    gh pr comment --body "Task 2 Complete: reflow_lines now pads with fill_bg, preventing colored row splits on resize and cleanly extending line fills."
    ```

---

## Phase 3: End-to-End VT Sequence & Full Workspace Verification

### Task 3: VT Sequence Integration Tests & Workspace Quality Checks

**Files:**
- Test: `crates/noriba-terminal/src/terminal/tests/reflow.rs`

- [ ] **Step 1: Write end-to-end VT integration tests via `Terminal::feed`**
  - Feed `\x1b[44m` (blue bg), write `"diff text"`, feed `\x1b[K` (erase to right edge), feed `\x1b[0m`.
  - Call `terminal.resize(narrower_cols, rows)`.
  - Verify `terminal.active_screen().buffer` has exactly 1 row in the viewport, no extra wrapped blank row was pushed below, and the background fills up to `narrower_cols`.
  - Feed full-width background erase `\x1b[42m\x1b[2K\x1b[0m` on 80 cols, resize to 40 cols, verify exactly 1 green row.

- [ ] **Step 2: Run all workspace tests, clippy, and QA lint**
  ```powershell
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  cargo check-win
  cargo check-mac
  cargo xtask qa lint
  ```

- [ ] **Step 3: Verify line count guideline (#77)**
  Check that `crates/noriba-terminal/src/terminal/ops.rs` remains under 1,000 lines.

- [ ] **Step 4: Commit, push, and post review comment to PR**
  - Commit: `test(terminal): add end-to-end VT reflow tests for coloured row line fill (#79)`
  - Push: `git push origin feature/issue-79-reflow-coloured-row-split`
  - Post review comment:
    ```powershell
    gh pr comment --body "Task 3 Complete: Full VT sequence integration tests pass, workspace clippy and cross-target checks clean, line count under 1,000 lines."
    ```
