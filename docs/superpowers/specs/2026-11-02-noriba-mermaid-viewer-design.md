# Viewer: Render Mermaid Diagrams in Markdown and .mmd Files (#138) — Design Spec

Date: 2026-11-02 · Issue: #138 · Branch: `feat/viewer-mermaid-138`

## 1. Background & Motivation

Design documentation and implementation specifications written by agents (e.g. under `docs/superpowers/`) frequently incorporate sequence diagrams, flowcharts, class diagrams, and state diagrams expressed in Mermaid syntax.

Currently, `noriba`'s built-in file viewer renders Markdown fenced code blocks tagged `mermaid` as plain syntax-highlighted code blocks. Reading a complex sequence or flow diagram as raw text inside the viewer pane is suboptimal compared to visual inspection.

Issue #138 introduces native, offline visual rendering for Mermaid diagrams in two primary contexts:
1. **Inline within Markdown**: Fenced code blocks tagged `mermaid` (` ```mermaid `) render as SVG diagrams inline, auto-fitting to the document container width.
2. **Standalone Mermaid files**: `.mmd` and `.mermaid` files open as interactive graphical diagrams in the viewer, utilizing `image-view.js` for initial fit-to-window, smooth mouse-drag panning, and `Ctrl+wheel` zooming (25%–500%).

All rendering executes strictly inside the platform WebView offline, using bundled vendor assets without network access, adhering to noriba's strict sandbox CSP and performance invariants.

---

## 2. Goals, Non-Goals & Architectural Invariants

### 2.1 Goals
1. **Markdown Inline Mermaid**:
   - Replace `<pre><code class="language-mermaid">` blocks with visually rendered SVG diagrams within `#doc`.
   - Scale SVG diagrams to fit the document body width (`max-width: 100%; height: auto;`), ensuring clean document flow without horizontal layout breaking.
   - On syntax or parsing errors, display a clear error badge accompanied by the formatted original source code rather than blank content.
2. **Standalone `.mmd` / `.mermaid` Files**:
   - Classify `.mmd` and `.mermaid` files as `DocumentKind::Mermaid`.
   - Render the diagram to SVG within WebView, feeding it directly into `image-view.js` (`noribaImage.open`) to provide full pan/zoom/fit capabilities.
   - Display header view with `Mermaid`, dimensions, and zoom level indicator (`fit`, `100%`, etc.).
3. **On-Demand Dynamic Loading**:
   - Bundle `mermaid.min.js` under `crates/noriba-viewer/assets/`.
   - Load Mermaid asynchronously only when a document contains `language-mermaid` or when viewing a `.mmd` / `.mermaid` file, keeping initial load cost and memory overhead for regular files at zero.
4. **Theme Synchronization**:
   - Automatically configure Mermaid themes to match noriba's active color scheme (`theme: 'dark'` in dark mode, `theme: 'default'` in light mode).

### 2.2 Non-Goals
- Supporting live two-way Mermaid editing inside the viewer (the viewer remains a read-only document and preview pane).
- Fetching remote external diagram assets, images, or CDNs (strictly offline).
- Implementing native Rust SVG rasterization (rendering is delegated to WebView).

### 2.3 Subsystem & Project Invariants
- **Directive 3 (English Convention)**: All code comments and single-line git commits must be in English.
- **Directive 4 (~1,000-Line Guideline)**: Newly added or modified files must not exceed 1,000 lines. Following #135, both `viewer_nav.rs` and `viewer.rs` have ample headroom (~690 and ~754 lines).
- **Directive 5 (Cross-Platform Rigor)**: Must compile cleanly and pass tests on both Windows MSVC (`cargo check-win`) and macOS Apple Silicon (`cargo check-mac`).
- **Sandbox Security & CSP**: Mermaid initialization must use `securityLevel: 'strict'` to disallow script execution inside SVGs.

---

## 3. Detailed Architecture & Component Breakdown

### 3.1 Rust Host: Document Classification & State (`crates/noriba-viewer` & `crates/noriba-gui`)

#### 1. File Type Resolution (`crates/noriba-viewer/src/resolve.rs`)
- Expand `DocumentKind`:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum DocumentKind {
      Markdown,
      Pdf,
      Code,
      Image,
      Mermaid,
  }
  ```
- Implement `DocumentKind` methods:
  - `label(self, path: &Path) -> &'static str`: Returns `"Mermaid"` for `DocumentKind::Mermaid`.
  - `has_lines(self) -> bool`: Returns `false` for `DocumentKind::Mermaid` (rendered as image-like canvas, not line-addressed).
  - `max_bytes(self) -> u64`: Returns `MAX_FILE_BYTES` (10 MB).
- Update `document_kind(path: &Path)`:
  - Matches extensions `mmd` and `mermaid` (case-insensitive) to `DocumentKind::Mermaid`.

#### 2. Viewer State & Content Loading (`crates/noriba-gui/src/viewer/`)
- In `crates/noriba-gui/src/viewer/state.rs`:
  ```rust
  pub enum DocContent {
      Markdown { html: String, raw: String },
      Pdf { bytes: Vec<u8>, digest: u64 },
      Code { text: String, language: &'static str, highlight: bool },
      Image { bytes: Vec<u8>, mime: &'static str, digest: u64 },
      Mermaid { text: String },
  }
  ```
- In `crates/noriba-gui/src/viewer/watch/worker.rs`:
  - When `DocumentKind::Mermaid`, read file bytes as UTF-8 (normalized CRLF to LF) and package as `DocContent::Mermaid { text }`.
- Surface spec (`crates/noriba-gui/src/app/viewer.rs`):
  - Passes `doc_kind = "mermaid"` and text to the WebView surface specification.

---

### 3.2 WebView Client Architecture (`crates/noriba-viewer/assets/`)

#### 1. Asset Bundling
- Add `crates/noriba-viewer/assets/mermaid.min.js` (bundled pre-compiled vendor script).
- Add `crates/noriba-viewer/assets/LICENSE-mermaid` (MIT license).
- Register assets in `crates/noriba-viewer/src/lib.rs` and `build.rs` if needed for resource serving.

#### 2. On-Demand Dynamic Loader (`viewer.js`)
- Introduce a lazy loader helper in `viewer.js`:
  ```javascript
  let mermaidLoaded = false;
  let mermaidLoading = null;

  async function ensureMermaid() {
    if (mermaidLoaded) return window.mermaid;
    if (mermaidLoading) return mermaidLoading;
    mermaidLoading = new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.src = 'mermaid.min.js';
      s.onload = () => {
        mermaidLoaded = true;
        mermaidLoading = null;
        resolve(window.mermaid);
      };
      s.onerror = (e) => {
        mermaidLoading = null;
        reject(e);
      };
      document.head.appendChild(s);
    });
    return mermaidLoading;
  }
  ```

#### 3. Theme Configuration
- Function `configureMermaid(mermaid, isDark)`:
  ```javascript
  mermaid.initialize({
    startOnLoad: false,
    theme: isDark ? 'dark' : 'default',
    securityLevel: 'strict',
    fontFamily: getComputedStyle(document.body).fontFamily,
  });
  ```

#### 4. Markdown Inline Diagram Rendering
- When `setDocument` is called with Markdown:
  ```javascript
  const mermaidBlocks = document.querySelectorAll('#doc pre code.language-mermaid');
  if (mermaidBlocks.length > 0) {
    const mermaid = await ensureMermaid();
    configureMermaid(mermaid, isDark());
    for (let i = 0; i < mermaidBlocks.length; i++) {
      const codeEl = mermaidBlocks[i];
      const preEl = codeEl.parentElement;
      const rawCode = codeEl.textContent;
      const diagramId = `mermaid-svg-${docVersion}-${i}`;
      try {
        const { svg } = await mermaid.render(diagramId, rawCode);
        const container = document.createElement('div');
        container.className = 'mermaid-diagram';
        container.innerHTML = svg;
        preEl.replaceWith(container);
      } catch (err) {
        // Display error message and fallback to highlighted/raw code block
        const errBanner = document.createElement('div');
        errBanner.className = 'mermaid-error';
        errBanner.textContent = `Mermaid syntax error: ${err.message || err}`;
        preEl.before(errBanner);
      }
    }
  }
  ```
- CSS (`viewer.css`):
  ```css
  .mermaid-diagram {
    display: flex;
    justify-content: center;
    margin: 1.5em 0;
    max-width: 100%;
    overflow: hidden;
  }
  .mermaid-diagram svg {
    max-width: 100%;
    height: auto;
  }
  .mermaid-error {
    background: rgba(220, 53, 69, 0.15);
    color: var(--color-error, #e55353);
    border-left: 3px solid #e55353;
    padding: 0.5em 0.8em;
    font-size: 0.85em;
    margin-bottom: 0.5em;
    border-radius: 2px;
  }
  ```

#### 5. Standalone `.mmd` Rendering via `image-view.js`
- When `setDocument` receives `{ kind: 'mermaid', text, version }`:
  - Invoke `ensureMermaid()`.
  - Render `mermaid.render('standalone-mermaid', text)`.
  - If successful:
    - Convert SVG string to Blob / Data URL: `const svgUrl = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);`
    - Call `noribaImage.open({ src: svgUrl, mime: 'image/svg+xml', version, host: $('doc'), post })`.
    - This automatically grants full pan, drag, zoom (25%–500%), and window fit!
  - If parsing fails:
    - Display error container with error description and syntax-highlighted source.

---

## 4. Verification Strategy

### 4.1 Automated QA Manifest Integration
Add a new item to `docs/qa/viewer.toml`:
```toml
[[item]]
id = "VIEW-014"
title = "Mermaid diagrams in Markdown render as responsive SVGs in place of fenced code blocks; invalid diagrams show parse errors and source; standalone .mmd and .mermaid files open with zoom and pan; offline execution with no network requests"
introduced = "v0.5.34"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-viewer[lib]::resolve::tests::mermaid_extension_detection",
  "noriba-gui[lib]::app::tests::viewer_documents::standalone_mermaid_loads_as_mermaid_kind",
  "noriba-gui[test:viewer_surface_windows]::markdown_mermaid_renders_svg",
]
```

### 4.2 Unit & Integration Tests
1. **`crates/noriba-viewer/src/resolve.rs`**:
   - Test `.mmd` and `.mermaid` resolve to `DocumentKind::Mermaid`.
   - Verify `has_lines()` is false and `label()` is `"Mermaid"`.
2. **`crates/noriba-gui/src/viewer/state.rs` & `app/tests/viewer_documents.rs`**:
   - Test `DocContent::Mermaid` loading and version handling.
3. **WebView integration tests (`tests/viewer_surface_windows.rs` & `tests/macos_events/`)**:
   - Verify SVG output generated for `language-mermaid`.
   - Verify fallback banner on syntax errors.

### 4.3 Static Checks & Dual-Gate Release
- `cargo fmt --all --check`
- `cargo check-win`
- `cargo check-mac`
- `cargo xtask qa lint`
- `cargo test -p noriba-viewer`
- `cargo test -p noriba-gui`
- `cargo test --workspace`
