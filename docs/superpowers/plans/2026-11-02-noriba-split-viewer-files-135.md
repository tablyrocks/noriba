# Split `viewer_nav.rs` and `app/viewer.rs` under 1,000 lines (#135) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Decompose `crates/noriba-gui/src/app/viewer_nav.rs` and `crates/noriba-gui/src/app/viewer.rs` strictly under 1,000 lines behavior-neutrally before upcoming viewer features land.

**Architecture:** Preserve all existing public and crate APIs, IPC behaviors, and test suites. Extract IPC reply/formatting helpers from `viewer_nav.rs` into child module `viewer_nav/replies.rs`, and extract PDF/Image page message handling from `viewer.rs` into child module `viewer/page_messages.rs`.

**Tech Stack:** Rust 1.98.1, `noriba-gui` crate, `noriba-viewer` protocol/find crates.

**Spec:** `docs/superpowers/specs/2026-11-02-noriba-split-viewer-files-135-design.md`

## Global Constraints

- Branch: `feat/split-viewer-files-135`; commits end with `(#135)`.
- English single-line commit messages and source comments (Directive 3); preserve all existing comments.
- Zero behavior changes: all tests must pass before and after each task.
- `cargo check-win` and `cargo check-mac` pass without warnings.
- `cargo xtask qa lint` passes without errors.
- Line counts of target files strictly < 1,000 lines.

---

### Task 1: Split `crates/noriba-gui/src/app/viewer_nav.rs`

**Files:**
- Create: `crates/noriba-gui/src/app/viewer_nav/replies.rs`
- Modify: `crates/noriba-gui/src/app/viewer_nav.rs`

- [x] **Step 1: Create `app/viewer_nav/replies.rs` and move formatting/reply helpers**
  Extract string constants and helper functions from `viewer_nav.rs` into `crates/noriba-gui/src/app/viewer_nav/replies.rs`:
  - Constants: `NO_FILE`, `LOADING`, `NOT_ON_SCREEN`, `NO_ANSWER`, `PDF_BY_PAGE`, `TEXT_BY_LINE`, `IMAGE_NO_PLACE`, `NO_PREVIOUS_FIND`, `BACKGROUND`, `LINE_TEXT_CHARS`, `MAX_TEXT_CHARS`.
  - Helpers: `clean`, `cap_matches`, `line_count`, `line_text`, `kind_name`, `source_text`, `matches_text`, `location_text`, `check_unit`, `text_matches`, `pdf_matches`, `outline_text_rows`, `outline_pdf_rows`.
  - Ensure all extracted items are marked `pub(super)`.

- [x] **Step 2: Update `crates/noriba-gui/src/app/viewer_nav.rs`**
  - Add `mod replies;` and `use replies::*;`.
  - Keep `#[cfg(test)] mod tests` in `viewer_nav.rs` so tests maintain their exact symbol paths in `docs/qa/viewer.toml`.

- [x] **Step 3: Verify line counts and test suites**
  - Check line counts: `viewer_nav.rs` (< 600 lines) and `replies.rs` (< 350 lines).
  - Run `cargo check-win`
  - Run `cargo check-mac`
  - Run `cargo test -p noriba-gui --lib app::viewer_nav`
  - Run `cargo test -p noriba-gui --lib app::tests::viewer_nav`
  - Run `cargo xtask qa lint`

- [x] **Step 4: Commit changes**
  Commit with message: `refactor(gui): extract reply helpers from viewer_nav.rs (#135)`

---

### Task 2: Split `crates/noriba-gui/src/app/viewer.rs`

**Files:**
- Create: `crates/noriba-gui/src/app/viewer/page_messages.rs`
- Modify: `crates/noriba-gui/src/app/viewer.rs`

- [x] **Step 1: Create `app/viewer/page_messages.rs` and extract message handlers**
  Implement helper methods on `App` for PDF and image messages in `crates/noriba-gui/src/app/viewer/page_messages.rs`:
  - `on_viewer_pdf_position(tid, version, page, pages, y_ratio, zoom)`
  - `on_viewer_pdf_info(tid, version, pages)`
  - `on_viewer_pdf_error(tid, version, error, message)`
  - `on_viewer_image_info(tid, version, width, height)`
  - `on_viewer_image_view(tid, version, zoom, x_ratio, y_ratio)`
  - `on_viewer_image_error(tid, version)`

- [x] **Step 2: Update `crates/noriba-gui/src/app/viewer.rs`**
  - Declare `mod page_messages;`.
  - In `on_viewer_message`, replace inline matches for `PageMessage::PdfPosition`, `PdfInfo`, `ImageInfo`, `ImageView`, `ImageError`, `PdfError` with calls to the extracted methods.

- [x] **Step 3: Verify line counts and test suites**
  - Check line counts: `viewer.rs` (< 750 lines) and `page_messages.rs` (< 200 lines).
  - Run `cargo check-win`
  - Run `cargo check-mac`
  - Run `cargo test -p noriba-gui --lib app::tests::viewer_messages`
  - Run `cargo test -p noriba-gui`
  - Run `cargo xtask qa lint`

- [x] **Step 4: Commit changes**
  Commit with message: `refactor(gui): extract page message handlers from viewer.rs (#135)`

---

### Task 3: Comprehensive Verification & Plan Completion

- [x] **Step 1: Run comprehensive workspace verification**
  - Run `cargo fmt --all --check`
  - Run `cargo check-win`
  - Run `cargo check-mac`
  - Run `cargo xtask qa lint`
  - Run `cargo test --workspace`

- [x] **Step 2: Mark implementation plan complete and commit**
  - Check all boxes in `docs/superpowers/plans/2026-11-02-noriba-split-viewer-files-135.md`.
  - Commit with message: `docs(plan): complete implementation plan for issue #135 (#135)`
