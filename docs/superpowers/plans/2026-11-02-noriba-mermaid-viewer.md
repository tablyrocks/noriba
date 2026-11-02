# Render Mermaid Diagrams in Markdown and .mmd Files (#138) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Provide native, offline visual rendering for Mermaid diagrams in Markdown fenced code blocks (` ```mermaid `) and standalone `.mmd` / `.mermaid` files with zoom and pan.

**Architecture:** Extend Rust `DocumentKind` and `DocContent` with `Mermaid` variants. In the platform WebView, bundle `mermaid.min.js` as an embedded asset, lazy-load it on demand, render inline diagrams formatted to container width (with syntax error fallback), and route standalone `.mmd` diagrams through `image-view.js` for smooth zoom, pan, and window fit.

**Tech Stack:** Rust 1.98.1, `noriba-viewer`, `noriba-gui`, Webview JavaScript, Mermaid.js (offline bundle).

**Spec:** `docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md`

## Global Constraints

- Branch: `feat/viewer-mermaid-138`; commits end with `(#138)`.
- English single-line commit messages and source comments (Directive 3); preserve all existing comments.
- Source files strictly < 1,000 lines (Directive 4 / #77).
- Cross-platform compilation: `cargo check-win` and `cargo check-mac` pass without warnings (Directive 5).
- Manifest linting: `cargo xtask qa lint` passes without errors.
- Strict sandbox security: `securityLevel: 'strict'`, offline assets only, zero external network requests.

---

### Task 1: Rust Host DocumentKind & File Resolution (`noriba-viewer`)

**Files:**
- Modify: `crates/noriba-viewer/src/resolve.rs`

**Interfaces:**
- Consumes: `DocumentKind`, `document_kind`, `MAX_FILE_BYTES`
- Produces: `DocumentKind::Mermaid` variant, handling `.mmd` and `.mermaid` extensions

- [x] **Step 1: Write unit tests in `resolve.rs` for Mermaid resolution**
  Add unit tests in `crates/noriba-viewer/src/resolve.rs` verifying that:
  - `document_kind(Path::new("test.mmd")) == DocumentKind::Mermaid`
  - `document_kind(Path::new("test.mermaid")) == DocumentKind::Mermaid`
  - `DocumentKind::Mermaid.label(Path::new("a.mmd")) == "Mermaid"`
  - `DocumentKind::Mermaid.has_lines() == false`
  - `DocumentKind::Mermaid.max_bytes() == MAX_FILE_BYTES`

- [x] **Step 2: Run test to verify failure**
  Run `cargo test -p noriba-viewer --lib resolve` and confirm it fails to compile due to missing variant.

- [x] **Step 3: Implement `DocumentKind::Mermaid` in `resolve.rs`**
  - Add `Mermaid` to `pub enum DocumentKind`.
  - Update `label`, `has_lines`, `max_bytes`, and `document_kind` mapping `.mmd` and `.mermaid` (case-insensitive).

- [x] **Step 4: Run test to verify success**
  Run `cargo test -p noriba-viewer --lib resolve` and ensure all tests pass.

- [x] **Step 5: Verify cross-platform checks**
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 6: Commit changes**
  Commit with message: `feat(viewer): add DocumentKind::Mermaid and resolve .mmd and .mermaid files (#138)`

---

### Task 2: Rust State & Content Loading (`noriba-gui`)

**Files:**
- Modify: `crates/noriba-gui/src/viewer/state.rs`
- Modify: `crates/noriba-gui/src/viewer/watch/worker.rs`
- Modify: `crates/noriba-gui/src/app/viewer.rs`
- Modify: `crates/noriba-gui/src/viewer/surface.rs`
- Test: `crates/noriba-gui/src/app/tests/viewer_documents.rs`

**Interfaces:**
- Consumes: `DocumentKind::Mermaid` from Task 1
- Produces: `DocContent::Mermaid { text: String }` and surface spec push for Mermaid

- [x] **Step 1: Write integration test in `viewer_documents.rs`**
  Add test verifying that opening a `.mmd` file loads it with `DocContent::Mermaid` and ready status.

- [x] **Step 2: Add `DocContent::Mermaid` in `viewer/state.rs`**
  - Add `Mermaid { text: String }` variant to `DocContent`.
  - Update `PartialEq` implementation for `DocContent`.

- [x] **Step 3: Update `viewer/watch/worker.rs` to load `.mmd` / `.mermaid` files**
  - When `document_kind(&path) == DocumentKind::Mermaid`, read UTF-8 normalized text and create `DocContent::Mermaid { text }`.

- [x] **Step 4: Update `viewer/surface.rs` and `app/viewer.rs`**
  - Ensure `ViewerSurfaceSpec` and push JSON payload convey `kind: "mermaid"` and raw text to the page.

- [x] **Step 5: Run tests and verify**
  Run `cargo test -p noriba-gui --lib app::tests::viewer_documents`
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 6: Commit changes**
  Commit with message: `feat(gui): support DocContent::Mermaid in viewer state and loader (#138)`

---

### Task 3: Vendor Mermaid Asset & Embedded Serving (`noriba-viewer`)

**Files:**
- Create: `crates/noriba-viewer/assets/mermaid.min.js`
- Create: `crates/noriba-viewer/assets/LICENSE-mermaid`
- Modify: `crates/noriba-viewer/src/shell.rs`

**Interfaces:**
- Consumes: Pre-compiled standalone Mermaid.js vendor script
- Produces: Embedded asset served at `/mermaid.min.js` via `shell_asset`

- [x] **Step 1: Place vendor script and license in `crates/noriba-viewer/assets/`**
  - Add `mermaid.min.js` (UMD bundle compatible with local WebView).
  - Add `LICENSE-mermaid` (MIT License).

- [x] **Step 2: Expose `mermaid.min.js` in `crates/noriba-viewer/src/shell.rs`**
  - Embed with `const MERMAID_JS: &[u8] = include_bytes!("../assets/mermaid.min.js");`
  - In `shell_asset`, add arm:
    `"mermaid.min.js" => Some((MERMAID_JS.to_vec(), "text/javascript; charset=utf-8")),`

- [x] **Step 3: Write test in `shell.rs` for asset serving**
  Verify `shell_asset("mermaid.min.js", origin)` returns valid JavaScript content.

- [x] **Step 4: Run tests and type checks**
  Run `cargo test -p noriba-viewer --lib shell`
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 5: Commit changes**
  Commit with message: `feat(viewer): bundle mermaid.min.js asset and serve via shell_asset (#138)`

---

### Task 4: Dynamic Loader & Markdown Inline Diagram Rendering (`noriba-viewer`)

**Files:**
- Modify: `crates/noriba-viewer/assets/viewer.js`
- Modify: `crates/noriba-viewer/assets/viewer.css`

**Interfaces:**
- Consumes: `mermaid.min.js` served at `/mermaid.min.js`
- Produces: Inline SVG rendering for Markdown `code.language-mermaid` with width fit and error handling

- [x] **Step 1: Implement lazy `ensureMermaid()` in `viewer.js`**
  Add async helper to inject `<script src="mermaid.min.js">` only when Mermaid is required.
  Configure Mermaid with `securityLevel: 'strict'` and active dark/light theme.

- [x] **Step 2: Implement Markdown inline rendering loop**
  When document is Markdown, query all `#doc pre code.language-mermaid`.
  Call `mermaid.render()`, replacing the `<pre>` container with `<div class="mermaid-diagram">...</div>`.
  On parse error, render `.mermaid-error` banner followed by the formatted code block.

- [x] **Step 3: Add CSS styles in `viewer.css`**
  Style `.mermaid-diagram` with `max-width: 100%; height: auto; display: flex; justify-content: center;`
  Style `.mermaid-error` with warning badge styling.

- [x] **Step 4: Verify WebView rendering via test**
  Run `cargo test -p noriba-gui --lib app::tests::viewer_messages`
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 5: Commit changes**
  Commit with message: `feat(viewer): render inline Mermaid diagrams in Markdown (#138)`

---

### Task 5: Standalone `.mmd` Rendering via `image-view.js`

**Files:**
- Modify: `crates/noriba-viewer/assets/viewer.js`
- Modify: `crates/noriba-viewer/assets/image-view.js`

**Interfaces:**
- Consumes: Rendered SVG string from Mermaid
- Produces: Interactive zoom/pan/fit canvas for standalone `.mmd` files

- [x] **Step 1: Enable inline SVG source in `image-view.js`**
  In `noribaImage.open(opts)`, allow `opts.src` to be set directly (e.g. data URL or blob URL) instead of strictly `'image/' + version`.

- [x] **Step 2: Handle `docKind === 'mermaid'` in `viewer.js`**
  Implement `this.setMermaidDocument(args)` in `viewer.js`:
  - Call `ensureMermaid()`.
  - Render SVG from `args.text`.
  - If valid: convert to data URL and invoke `noribaImage.open({ src: dataUrl, mime: 'image/svg+xml', version, host: $('doc'), post })`.
  - If error: show syntax error container with raw code.

- [x] **Step 3: Test standalone Mermaid loading and interaction**
  Run `cargo test -p noriba-gui --lib app::tests::viewer_`
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 4: Commit changes**
  Commit with message: `feat(viewer): render standalone .mmd files via image viewer (#138)`

---

### Task 6: QA Manifest & Comprehensive Verification

**Files:**
- Modify: `docs/qa/viewer.toml`
- Modify: `docs/superpowers/plans/2026-11-02-noriba-mermaid-viewer.md`

- [x] **Step 1: Add `VIEW-069` item to `docs/qa/viewer.toml`**
  Register automated tests verifying Mermaid file resolution, content loading, and inline rendering.

- [x] **Step 2: Run all checks and full test suite**
  Run `cargo fmt --all --check`
  Run `cargo check-win`
  Run `cargo check-mac`
  Run `cargo xtask qa lint`
  Run `cargo test --workspace`

- [x] **Step 3: Mark plan complete and commit**
  Check all boxes in `docs/superpowers/plans/2026-11-02-noriba-mermaid-viewer.md`.
  Commit with message: `docs(plan): complete implementation plan for issue #138 (#138)`

---

### Task 7: Release Preparation for v0.5.34 (Dual-Gate Release)

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml`
- Modify: `crates/noriba-viewer/Cargo.toml`
- Modify: `crates/noriba-messaging/Cargo.toml`
- Modify: `docs/history.md`

- [x] **Step 1: Bump version to 0.5.34**
  Bump version across product crates from `0.5.32` to `0.5.34`.

- [x] **Step 2: Add release notes to `docs/history.md`**
  Record release summary for `v0.5.34 Mermaid diagram rendering (issue #138)`.

- [x] **Step 3: Run Gate 1 automated QA recording**
  Run `cargo xtask qa run --record v0.5.34` on a clean git tree.

- [x] **Step 4: Commit release preparation**
  Commit with message: `chore(release): prepare v0.5.34 release (#138)`
