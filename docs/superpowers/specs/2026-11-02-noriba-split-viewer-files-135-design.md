# Split `viewer_nav.rs` and `app/viewer.rs` under 1,000 lines (#135) — Design Spec

Date: 2026-11-02 · Issue: #135 · Branch: `feat/split-viewer-files-135`

## 1. Background & Motivation

Noriba enforces Directive 4 ([#77](https://github.com/tablyrocks/noriba/issues/77)), requiring source files to remain strictly under ~1,000 lines. When files approach or cross this threshold, they must be decomposed behavior-neutrally into coherent child modules while keeping public APIs, callers, and test references intact.

Following the v0.5.26 image viewer release ([#47](https://github.com/tablyrocks/noriba/pull/47)), the Gate 2 review (`docs/superpowers/reviews/2026-10-27-noriba-v0.5.26-image-viewer-review.md`, Minor 7) flagged two files in `crates/noriba-gui/src/app/` as nearing the limit:
1. `crates/noriba-gui/src/app/viewer_nav.rs`: 859 lines (up from 837 before #47).
2. `crates/noriba-gui/src/app/viewer.rs`: 835 lines (up from 793 before #47).

Upcoming viewer enhancements—specifically rendering Mermaid diagrams in Markdown and standalone `.mmd` files ([#138](https://github.com/tablyrocks/noriba/issues/138))—will introduce syntax detection, bundled Webview asset coordination, and error reporting. Adding those features directly to the current files would push both over the 1,000-line ceiling.

Issue #135 schedules the preemptive decomposition of both files before #138 begins.

---

## 2. Goals, Non-Goals & Architectural Invariants

### 2.1 Goals
1. **Decompose `viewer_nav.rs` (859 lines)**:
   - Extract string constants and pure IPC reply formatting/filtering helpers into a child module `crates/noriba-gui/src/app/viewer_nav/replies.rs`.
   - Bring `viewer_nav.rs` to ~550 lines and `replies.rs` to ~310 lines.
2. **Decompose `viewer.rs` (835 lines)**:
   - Extract page message handling for PDF and image documents from `on_viewer_message` into a child module `crates/noriba-gui/src/app/viewer/page_messages.rs`.
   - Bring `viewer.rs` to ~715 lines and `page_messages.rs` to ~130 lines.
3. **100% Behavioral Neutrality**:
   - Zero semantic changes to IPC request/response protocols, Webview IPC, or UI state.
   - All tests pass identically before and after each refactoring step.
4. **Preserve QA Manifest References**:
   - Manifest `docs/qa/viewer.toml` explicitly cites tests under `noriba-gui[lib]::app::viewer_nav::tests::*`. The test module path in `viewer_nav.rs` must remain unchanged to ensure `cargo xtask qa lint` succeeds without modifying manifest files.

### 2.2 Non-Goals
- Adding new IPC commands, CLI flags, or file format renderers (reserved for #138 and subsequent issues).
- Refactoring unrelated viewer modules in `crates/noriba-gui/src/viewer/`.
- Changing the public surface of `noriba_gui::app::App`.

### 2.3 Subsystem & Project Invariants
- **Directive 3 (English Convention)**: All code comments and single-line git commits must be in English. Preserve all existing doc comments verbatim.
- **Directive 4 (~1,000-Line Limit)**: Neither original file nor newly created child modules may exceed 1,000 lines.
- **Directive 5 (Cross-Platform Rigor)**: Both `cargo check-win` and `cargo check-mac` must pass with `-D warnings` on every commit.
- **QA Reference Integrity**: Manifest references in `docs/qa/viewer.toml` must resolve accurately.

---

## 3. Structural Decomposition Design

### 3.1 `viewer_nav.rs` Decomposition

`crates/noriba-gui/src/app/viewer_nav.rs` currently mixes three distinct responsibilities:
- **Navigation state orchestration**: `answer_view_request`, `plan_jump`, `jump_to`, `goto`, `open_at`, `find`, `find_step`, `finish_find`, `step_session`, and parked page request management (`park_page_request`, `take_parked`, `on_find_result`, `on_outline_result`, `expire_page_requests_at`).
- **Reply formatting & text sanitization**: String constants, character folding, match count pluralization, location quote string generation, unit verification (`check_unit`), and document kind labeling.
- **Unit test suite**: Tests verifying formatting, folding, truncation, and outline generation.

#### Extraction Target: `crates/noriba-gui/src/app/viewer_nav/replies.rs`
The following elements move into `replies.rs`:
```rust
// String constants
pub(super) const NO_FILE: &str = ...;
pub(super) const LOADING: &str = ...;
pub(super) const NOT_ON_SCREEN: &str = ...;
pub(super) const NO_ANSWER: &str = ...;
pub(super) const PDF_BY_PAGE: &str = ...;
pub(super) const TEXT_BY_LINE: &str = ...;
pub(super) const IMAGE_NO_PLACE: &str = ...;
pub(super) const NO_PREVIOUS_FIND: &str = ...;
pub(super) const BACKGROUND: &str = ...;
pub(super) const LINE_TEXT_CHARS: usize = 80;
pub(super) const MAX_TEXT_CHARS: usize = 200;

// Pure text & match formatting helpers
pub(super) fn clean(s: &str) -> String;
pub(super) fn cap_matches(matches: Vec<PdfMatch>, truncated: bool) -> (Vec<PdfMatch>, bool);
pub(super) fn line_count(text: &str) -> u32;
pub(super) fn line_text(text: &str, line: u32) -> String;
pub(super) fn kind_name(path: &Path, content: Option<&DocContent>) -> &'static str;
pub(super) fn source_text(content: &DocContent) -> Option<&str>;
pub(super) fn matches_text(n: usize, truncated: bool) -> String;
pub(super) fn location_text(path: &str, loc: Location) -> String;
pub(super) fn check_unit(path: &Path, at: Location) -> Result<(), String>;
pub(super) fn text_matches(text: &str, query: &str) -> Result<(Vec<FoundMatch>, bool), String>;
pub(super) fn pdf_matches(matches: Vec<PdfMatch>) -> Vec<FoundMatch>;
pub(super) fn outline_text_rows(items: &[OutlineItem]) -> String;
pub(super) fn outline_pdf_rows(items: &[OutlineItem]) -> String;
```

#### Retained in `crates/noriba-gui/src/app/viewer_nav.rs`
- Module declaration: `mod replies; use replies::*;`
- `FindUse` enum.
- `impl App` navigation methods: `page_shows`, `display_path_for`, `answer_view_request`, `plan_jump`, `jump_to`, `goto`, `open_at`, `find`, `find_step`, `finish_find`, `step_session`, `outline`, `view_status`, `park_page_request`, `take_parked`, `on_find_result`, `on_outline_result`, `expire_page_requests_at`.
- Test seam methods: `test_set_page_reply_wait`, `test_set_viewer_ipc`, `test_park_request`, `test_set_viewer_declared`.
- `#[cfg(test)] mod tests`: Retained directly in `viewer_nav.rs` to preserve the exact symbol paths registered in `docs/qa/viewer.toml`.

**Line count projection**:
- `viewer_nav.rs`: ~550 lines (from 859 lines).
- `viewer_nav/replies.rs`: ~280 lines.

---

### 3.2 `app/viewer.rs` Decomposition

`crates/noriba-gui/src/app/viewer.rs` contains:
- WebView host configuration & platform error tracking.
- Viewer open / close / watch / unwatch lifecycle (`open_viewer`, `close_viewer`, `viewer_watch`, `viewer_unwatch`, etc.).
- Viewer focus and clipboard chord routing (`set_viewer_focused`, `handle_clipboard_chord`).
- Viewer surface presentation spec generation (`viewer_surface`, `viewer_body_rect`).
- Incoming WebView message decoding (`on_viewer_message`), where lines 529–638 handle PDF and image status updates.

#### Extraction Target: `crates/noriba-gui/src/app/viewer/page_messages.rs`
Extract the PDF and Image message handling methods into `impl App` blocks in `page_messages.rs`:
```rust
impl App {
    pub(super) fn on_viewer_pdf_position(
        &mut self,
        tid: TerminalId,
        version: u64,
        page: u32,
        pages: u32,
        y_ratio: f32,
        zoom: Option<f32>,
    );

    pub(super) fn on_viewer_pdf_info(
        &mut self,
        tid: TerminalId,
        version: u64,
        pages: u32,
    );

    pub(super) fn on_viewer_pdf_error(
        &mut self,
        tid: TerminalId,
        version: Option<u64>,
        error: noriba_viewer::protocol::PdfErrorKind,
        message: String,
    );

    pub(super) fn on_viewer_image_info(
        &mut self,
        tid: TerminalId,
        version: u64,
        width: u32,
        height: u32,
    );

    pub(super) fn on_viewer_image_view(
        &mut self,
        tid: TerminalId,
        version: u64,
        zoom: Option<f32>,
        x_ratio: f32,
        y_ratio: f32,
    );

    pub(super) fn on_viewer_image_error(
        &mut self,
        tid: TerminalId,
        version: u64,
    );
}
```

#### Retained in `crates/noriba-gui/src/app/viewer.rs`
- Module declaration: `mod page_messages;`
- In `on_viewer_message`, dispatch the six PDF/image message variants directly to the corresponding `self.on_viewer_*` helpers.
- Retain all other lifecycle, surface, focus, and clipboard chord routines.

**Line count projection**:
- `app/viewer.rs`: ~715 lines (from 835 lines).
- `app/viewer/page_messages.rs`: ~130 lines.

---

## 4. Verification Strategy

### 4.1 Automated Tooling & QA Gates
1. **Quality Manifest Lint**:
   `cargo xtask qa lint`
   Must pass without any missing test symbol errors.
2. **Cross-Platform Compilation**:
   `cargo check-win`
   `cargo check-mac`
   Both must pass cleanly with `-D warnings`.
3. **Targeted Test Execution**:
   `cargo test -p noriba-gui --lib app::viewer_nav`
   `cargo test -p noriba-gui --lib app::tests::viewer_`
   `cargo test -p noriba-gui`
4. **Full Workspace Verification**:
   `cargo test --workspace`
   `cargo fmt --all --check`
