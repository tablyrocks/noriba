# Image viewer (Issue #47) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The file viewer opens PNG / JPG / JPEG / GIF / WebP / SVG files on their own, fitted to the pane, with zoom and scroll, and a clicked image path opens in the viewer instead of asking for an external app.

**Architecture:** A fourth `DocumentKind::Image` whose bytes are loaded like a PDF's and served to the page as `image/<version>` (the PDF's `pdf/<version>` path generalised); a small classic script `image-view.js` shows them in an `<img>` with fit / zoom / pan and reports dimensions, zoom and scroll offsets back as three new `PageMessage`s that the host keeps in `ViewerState.image_view` (per terminal, in memory only). `document_kind` stops returning `Option` because every extension now has a kind.

**Tech Stack:** Rust 1.98.1 (`windows =0.62.2`, `objc2`), serde / serde_json, plain JS in WebView2 / WKWebView, highlight.js untouched.

**Spec:** `docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md` (read it first; section numbers below are its sections).

## Global Constraints

- Branch `feat/image-viewer` off `main` (`8b8d0f2f`); one commit per task, single-line English messages; never push.
- Both OSes must pass `cargo check-win` / `cargo check-mac` after every task (Directive 5); files stay under ~1,000 lines (Directive 4): `app/viewer_nav.rs` is at 837 and `page_sync.rs` at 687 — keep additions small there.
- Source comments single-line English; keep every existing comment and docstring.
- Image kinds: exactly `png jpg jpeg gif webp svg` (the existing `IMAGE_EXTENSIONS`), size limit `MAX_FILE_BYTES` (10 MB), zoom range `PDF_ZOOM_MIN..=PDF_ZOOM_MAX` (0.25..=5.0), wheel step ×1.1, key step ×1.25.
- Exact copy: header / status label `PNG` `JPEG` `GIF` `WebP` `SVG`; CLI errors `an image has no lines or pages to address`; outline reply `no outline (image)`; status replies `<path> (PNG 1200×800, 75%)` / `<path> (PNG 1200×800, fit)` / `<path> (PNG; not shown yet)` / `<path> (PNG; cannot be decoded)`; page notice `Cannot decode this image`; too-large text stays `Too large (max 10 MB)`.
- SVG is only ever shown through `<img src="image/<version>">`; CSP (`shell.rs`) is not changed; no `innerHTML` of file content.
- Nothing is persisted to `workspace.toml` for images (D16); `noriba-config` is not touched.
- Tests never touch user data (temp dirs only); WebView tests are not run concurrently with `cargo xtask qa run`.

## Review Focus

1. A `.png` whose bytes are not an image (text, truncated file): the page must show `Cannot decode this image` and `view status` must say `cannot be decoded`, never a blank pane — Task 5 (Windows) / Task 6 (macOS) test `a_file_that_is_not_an_image_shows_the_decode_notice`.
2. An SVG with `<script>` or an external `<image href>`: nothing runs or is fetched — Task 5 / 6 test `an_svg_with_a_script_is_shown_inert`.
3. A reload (same terminal, new version) must keep zoom and offsets; a switch to another terminal's image must show that terminal's own view, never the previous terminal's — Task 1 `page_sync` tests and Task 5 `switching_between_image_terminals_restores_each_view`.
4. Zoom above fit must let the body scroll horizontally (the global `img { max-width:100% }` would silently clamp it) — Task 5 test `zooming_past_fit_makes_the_image_wider_than_the_pane`.
5. Opening an image must declare its bytes to the resource handler, or `image/<version>` 404s with no compile error — Task 2 test `viewer_surface_declares_the_bytes_of_an_image`.

---

### Task 0: Branch and spec commit

**Files:**
- Commit: `docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md`, `docs/superpowers/plans/2026-10-26-noriba-issue47-image-viewer.md`

- [ ] **Step 1: Create the branch**

```bash
git checkout -b feat/image-viewer main
```

- [ ] **Step 2: Commit the spec and the plan**

```bash
git add docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md docs/superpowers/plans/2026-10-26-noriba-issue47-image-viewer.md
git commit -m "docs(spec): design and plan for opening image files in the viewer (#47)"
```

---

### Task 1: `DocumentKind::Image` and `DocContent::Image` across the crates

The kind, the content, the loader, the push script and every exhaustive match land together so both crates compile; the page does not render images yet.

**Files:**
- Modify: `crates/noriba-viewer/src/resolve.rs` (enum, `document_kind`, `IMAGE_EXTENSIONS` use, tests `source_and_unknown_files_are_code_and_images_are_not`, `document_kind_comes_from_the_extension`)
- Modify: `crates/noriba-viewer/src/link.rs:336-341` (`ExternalKind`), `:396-420` (classify branch 5), tests at `:611`, `:816`
- Modify: `crates/noriba-gui/src/viewer/state.rs` (`DocContent`, `PartialEq`, `is_pdf`, new `ImageView`, `ViewerState.image_view`, `open()`)
- Modify: `crates/noriba-gui/src/viewer/watch.rs:270`, `:401-449` (load arms), `:488`
- Modify: `crates/noriba-gui/src/viewer/surface.rs:32-38` (`PdfBytes::bytes`), `:56-60` (`ViewerSurfaceSpec.image_view`), `:120-131` (`status_text`)
- Modify: `crates/noriba-gui/src/viewer/resource.rs:30-38` (`ServedBytes::as_slice`)
- Modify: `crates/noriba-gui/src/viewer/page_script.rs` (new `set_image_document`), `crates/noriba-gui/src/viewer/page_sync.rs:32-38` (`IMAGE_START`), `:62-90` (plan arm), test helper `pdf_spec`-like `image_spec`
- Modify: `crates/noriba-gui/src/app/viewer.rs:164-169` (delete the image refusal), `:351-353`, `:639`
- Modify: `crates/noriba-gui/src/app/viewer_nav.rs:72-85` (`kind_name`), `:88-94` (`source_text`), `:115-124` (`check_unit`), `:508-512` (outline), `:540-545` (status `None` arm)
- Modify: `crates/noriba-gui/src/app/links.rs:136`
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:48-57`
- Modify: `crates/noriba-gui/src/state/modal/open_external.rs:27`, `crates/noriba-gui/src/state/modal/tests.rs:124-127`, `crates/noriba-gui/src/app/tests/open_external.rs:77`
- Modify tests: `crates/noriba-gui/src/app/tests/viewer_requests.rs:34-73`, `:76-116`; `crates/noriba-gui/tests/viewer_watch.rs`; `crates/noriba-gui/src/app/tests/links.rs`

**Interfaces:**
- Produces (`noriba-viewer::resolve`):
  - `pub enum DocumentKind { Markdown, Pdf, Code, Image }`
  - `pub fn document_kind(path: &Path) -> DocumentKind` (no `Option`; `.svg` is `Image` like the other five)
  - `impl DocumentKind { pub fn max_bytes(self) -> u64; pub fn has_lines(self) -> bool /* Markdown | Code */; pub fn has_pages(self) -> bool /* Pdf */; pub fn label(self, path: &Path) -> &'static str }` — `label`: `Markdown`, `PDF`, `code::language_for(path).name`, and for `Image` by extension (case-insensitive) `PNG` / `JPEG` (jpg and jpeg) / `GIF` / `WebP` / `SVG`.
- Produces (`noriba-viewer::link`): `ExternalKind { Url, Folder, File }` (no `Image`); `classify` returns `LinkAction::Viewer { path, line: None }` for an `Image` whatever `binary` and `line` are.
- Produces (`noriba-gui::viewer::state`):
  - `DocContent::Image { bytes: Vec<u8>, mime: &'static str, digest: u64 }`; `PartialEq` compares `digest` and `bytes.len()` only; `pub fn has_bytes(&self) -> bool` (Pdf or Image); `is_pdf` unchanged.
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct ImageView { pub width: u32, pub height: u32, pub zoom: Option<f32>, pub x_ratio: f32, pub y_ratio: f32 }` with `pub fn sanitized(self) -> ImageView` (zoom through `sanitize_zoom`, ratios through `sanitize_ratio(_, 0.0)`).
  - `ViewerState.image_view: Option<ImageView>` (`None` on `open`).
- Produces (`noriba-gui::viewer::surface`): `ViewerSurfaceSpec.image_view: Option<ImageView>`.
- Produces (`noriba-gui::viewer::page_script`): `pub fn set_image_document(version: u64, mime: &str, position: Option<ImageView>) -> String` building, with `json!`, `window.noriba.setDocument({"kind":"image","mime":…,"position":{"x_ratio":…,"y_ratio":…,"zoom":…}|null,"scroll":null,"version":…});`.
- Produces (`page_sync`): `const IMAGE_START: ImageView = ImageView { width: 0, height: 0, zoom: None, x_ratio: 0.0, y_ratio: 0.0 }`; the plan arm pushes `set_image_document(spec.doc_version, mime, restore.then(|| spec.image_view.unwrap_or(IMAGE_START)))`.
- Produces (`viewer_nav`): `const IMAGE_NO_PLACE: &str = "an image has no lines or pages to address";` `check_unit` refuses any `Location` for an image with it, keeps `PDF_BY_PAGE` / `TEXT_BY_LINE` otherwise.

- [ ] **Step 1: Write the failing `noriba-viewer` tests**

In `resolve.rs` tests, replace `source_and_unknown_files_are_code_and_images_are_not` with:

```rust
#[test]
fn source_and_unknown_files_are_code_and_images_are_images() {
    for p in ["a.rs", "Cargo.toml", ".gitignore", "Makefile", "a.xyz"] {
        assert_eq!(document_kind(Path::new(p)), DocumentKind::Code, "{p}");
    }
    for p in ["a.png", "a.PNG", "a.jpg", "a.JPEG", "a.gif", "a.webp", "a.svg", "a.SVG"] {
        assert_eq!(document_kind(Path::new(p)), DocumentKind::Image, "{p}");
    }
    assert_eq!(DocumentKind::Image.max_bytes(), MAX_FILE_BYTES);
}

#[test]
fn image_kinds_have_no_lines_or_pages_and_a_label() {
    assert!(!DocumentKind::Image.has_lines() && !DocumentKind::Image.has_pages());
    assert!(DocumentKind::Markdown.has_lines() && DocumentKind::Code.has_lines());
    assert!(DocumentKind::Pdf.has_pages() && !DocumentKind::Pdf.has_lines());
    for (p, label) in [("a.png", "PNG"), ("a.jpg", "JPEG"), ("a.JPEG", "JPEG"), ("a.gif", "GIF"), ("a.webp", "WebP"), ("a.svg", "SVG"), ("a.md", "Markdown"), ("a.pdf", "PDF"), ("a.rs", "Rust")] {
        assert_eq!(document_kind(Path::new(p)).label(Path::new(p)), label, "{p}");
    }
}
```

Update `document_kind_comes_from_the_extension` to the non-`Option` return. In `link.rs` tests replace `classify_svg_is_text_for_the_viewer_not_an_image` and `classify_image_asks_to_open` with:

```rust
#[test]
fn classify_images_open_in_the_viewer_without_a_line() {
    for (name, binary) in [("a.png", true), ("a.svg", false), ("a.SVG", true), ("a.webp", true)] {
        assert_eq!(
            classify(Path::new(name), &Probe::File { binary }, Some(3)),
            LinkAction::Viewer { path: PathBuf::from(name), line: None },
            "{name}"
        );
    }
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test -p noriba-viewer resolve::tests link::tests::classify_images`
Expected: compile errors (`DocumentKind::Image`, `has_lines`, `label` missing).

- [ ] **Step 3: Implement the `noriba-viewer` side**

`resolve.rs`: the enum variant, `document_kind` returning `DocumentKind` (image extensions → `Image`, drop the `.svg` exception and rewrite the doc comment), `max_bytes`, `has_lines`, `has_pages`, `label`. `link.rs`: drop `ExternalKind::Image`, branch 5 → `LinkAction::Viewer { path: path.to_path_buf(), line: None }` with a one-line comment that an image has no lines; update the `match document_kind(path)` arms to the non-`Option` enum and the `classify` doc comment table.

- [ ] **Step 4: Run the `noriba-viewer` tests**

Run: `cargo test -p noriba-viewer`
Expected: PASS.

- [ ] **Step 5: Write the failing `noriba-gui` tests**

`page_script.rs` tests:

```rust
#[test]
fn image_document_call_is_json() {
    let v = ImageView { width: 0, height: 0, zoom: None, x_ratio: 0.0, y_ratio: 0.0 };
    assert_eq!(
        set_image_document(7, "image/png", Some(v)),
        "window.noriba.setDocument({\"kind\":\"image\",\"mime\":\"image/png\",\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null},\"scroll\":null,\"version\":7});"
    );
    assert_eq!(
        set_image_document(7, "image/svg+xml", None),
        "window.noriba.setDocument({\"kind\":\"image\",\"mime\":\"image/svg+xml\",\"position\":null,\"scroll\":null,\"version\":7});"
    );
}
```

`page_sync.rs` tests: add `fn image_spec(t: TerminalId, version: u64) -> ViewerSurfaceSpec` (like `pdf_spec`, content `DocContent::Image { bytes: b"\x89PNG".to_vec(), mime: "image/png", digest: version }`, `image_view: None`) and:

```rust
#[test]
fn an_image_is_pushed_with_a_start_view_on_a_switch_and_null_on_a_reload() {
    let (a, b) = (TerminalId::new(), TerminalId::new());
    let mut s = PageSync::default();
    let first = s.plan(&image_spec(a, 1));
    assert!(doc_call(&first).contains("\"kind\":\"image\"") && doc_call(&first).contains("\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null}"));
    let reload = s.plan(&image_spec(a, 2));
    assert!(doc_call(&reload).contains("\"position\":null"));
    let mut b_spec = image_spec(b, 3);
    b_spec.image_view = Some(ImageView { width: 10, height: 5, zoom: Some(2.0), x_ratio: 0.5, y_ratio: 0.25 });
    assert!(doc_call(&s.plan(&b_spec)).contains("\"position\":{\"x_ratio\":0.5,\"y_ratio\":0.25,\"zoom\":2.0}"));
    let back = s.plan(&image_spec(a, 2));
    assert!(doc_call(&back).contains("\"position\":{\"x_ratio\":0.0,\"y_ratio\":0.0,\"zoom\":null}"), "A gets its own start view, not B's");
}
```

Extend `switching_markdown_code_and_pdf_never_leaves_the_previous_document` with an image step (one document call per switch). `surface.rs` tests: `status_text(&DocStatus::TooLarge(DocumentKind::Image))` is `Too large (max 10 MB)`. `state.rs` / `tests/viewer_state.rs`: an `image_content_equality_is_by_digest_not_by_bytes` twin of `pdf_content_equality_is_by_digest_not_by_bytes`, and `ImageView { zoom: Some(f32::NAN), x_ratio: 2.0, y_ratio: -1.0, .. }.sanitized()` gives `zoom None`, ratios `1.0` / `0.0`.

`tests/viewer_watch.rs`:

```rust
#[test]
fn an_image_is_loaded_as_bytes_with_its_mime_and_the_same_bytes_are_not_pushed_again() {
    // like initial_load_renders_markdown_and_wakes, with a.png holding b"\x89PNG\r\n\x1a\nx"
    // assert LoadEvent::Loaded with DocContent::Image { bytes == those, mime == "image/png", .. }
    // rewrite the same bytes: next(&l, Duration::from_millis(800)) is None
    // write b"\x89PNG\r\n\x1a\ny": a new Loaded whose bytes end with b"y"
}
```

`src/app/tests/viewer_requests.rs`: rename `open_rejects_unknown_terminals_missing_files_and_images` to `open_rejects_unknown_terminals_and_missing_files_and_opens_images`: the `a.png` request is now `ok` and the viewer's path ends with `a.png`. In `a_markdown_link_to_a_source_file_inside_the_folder_opens_it_as_code`, the `x.png` link now opens: assert the path ends with `x.png` (rename to `..._opens_it_as_code_and_an_image_link_opens_the_image`). Add:

```rust
#[test]
fn an_image_refuses_a_line_or_page_and_has_no_outline() {
    // open <tmp>/a.png (bytes "x") through IpcRequest::Open with at: Some(Location::Lines { first: 12, last: 12 })
    // -> error == "an image has no lines or pages to address"; the same for Location::Pages
    // open it with at: None, then IpcRequest::Goto { .. Lines 1 } -> the same error (mirror how viewer_nav tests send goto)
    // IpcRequest::Outline -> ok, data == "no outline (image)"
}
```

`src/app/tests/links.rs`:

```rust
#[test]
fn clicking_an_image_path_opens_the_viewer_without_asking_and_drops_the_line() {
    // like clicking_a_markdown_path_opens_the_viewer_at_its_line with "a.png" (bytes "\x89PNG") and line Some(12)
    // -> open_external_count(&app) == 0, no modal, viewer path == canonical(a.png), viewer.get(tid).jump.is_none()
}
```

`open_external.rs:77` / `modal/tests.rs:124`: remove the `ExternalKind::Image` rows.

- [ ] **Step 6: Run them to verify they fail**

Run: `cargo test -p noriba-gui --lib viewer_requests links page_sync page_script`
Expected: compile errors in `noriba-gui` (the enum changed shape).

- [ ] **Step 7: Implement the `noriba-gui` side**

Mechanical: every `document_kind(..)` site listed in spec §2.1 loses its `unwrap_or` / `Some(..)`; `app/viewer.rs:164-169` block deleted; `app/viewer.rs:639` drops `document_kind(&target).is_some() &&`; `app/links.rs:136` becomes `Some(n) if document_kind(&path).has_lines() =>`; `build.rs` keeps `kind: Option<DocumentKind>` as `Some(kind)` and sets `language` to `Some(kind.label(&s.path).to_string())` for `Code` and `Image` (Task 3 adds the zoom). `kind_name` in `viewer_nav.rs` returns `kind.label(path)` for every kind; `source_text` returns `None` for `Image`; `check_unit` per the Interfaces block; `outline` answers `no outline (image)` for `(_, Some(DocContent::Image { .. })) | (DocumentKind::Image, None)`; `view_status`'s `None` arm matches the content first: `DocContent::Image { .. } => format!("{path} ({}; not shown yet)", kind_name(..))` (Task 3 completes it), PDF as before. `watch.rs` load arm for `Image`: `fnv1a64` digest, skip when `digest` and `len` match the last `Image`, `mime: crate::viewer::resource::image_mime(&e.path)`. `state.rs`, `surface.rs`, `resource.rs`, `page_script.rs`, `page_sync.rs` per the Interfaces block (`as_slice` and `PdfBytes::bytes` return the `Image` bytes too). `open_external.rs:27`: `ExternalKind::File => OpenTarget::File`.

- [ ] **Step 8: Run everything**

Run: `cargo check-win && cargo test -p noriba-viewer && cargo test -p noriba-gui` (on Windows; `cargo check-mac` on the Mac or via `cargo check --target aarch64-apple-darwin` if set up)
Expected: PASS, zero warnings.

- [ ] **Step 9: Commit**

```bash
git add -A crates/noriba-viewer crates/noriba-gui
git commit -m "feat(viewer): add the Image document kind, load image bytes and push them to the page (#47)"
```

---

### Task 2: Serve `image/<version>` and release hidden images

**Files:**
- Modify: `crates/noriba-gui/src/viewer/resource.rs:11-18` (`PageResource::ImageBytes`), `:57-73` (`classify`), new `serve_image`, tests
- Modify: `crates/noriba-gui/src/app/viewer.rs:762` (`viewer_surface` filter)
- Modify: `crates/noriba-gui/src/viewer/page_sync.rs:20-25` (`pdf_shown` → `bytes_shown`), `:84`, `:161-176` (`release`), tests `release_empties_a_pdf_page_once_and_the_next_plan_pushes_it_again`, `release_leaves_a_markdown_page_alone`
- Modify: `crates/noriba-gui/src/platform/windows/viewer/resources.rs:120-125`, `crates/noriba-gui/src/platform/macos/viewer/scheme.rs:171-178`
- Test: `crates/noriba-gui/src/app/tests/viewer_requests.rs`

**Interfaces:**
- Consumes: `DocContent::Image`, `DocContent::has_bytes`, `PdfBytes` (Task 1).
- Produces: `PageResource::ImageBytes(u64)` for `image/<version>`; `pub fn serve_image(declared: Option<&PdfBytes>, version: u64) -> Result<Served, u16>` (declared version and `DocContent::Image` only, `mime` from the content, body `ServedBytes::Pdf(arc)` without a copy, else 404); `ViewerSurfaceSpec.pdf` is `Some` for PDF and Image content; `PageSync::release()` empties the page after a PDF or an image.

- [ ] **Step 1: Write the failing tests**

`resource.rs` tests: `classify_image_versions` (`image/12` → `ImageBytes(12)`, `image/` and `image/x` → `Unknown`) and `the_declared_image_version_is_served_with_its_mime_and_others_are_refused` (content `DocContent::Image { bytes: b"<svg/>".to_vec(), mime: "image/svg+xml", digest: 1 }`, version 4 → `(b"<svg/>", "image/svg+xml")` and `Arc::ptr_eq`, version 5 → 404, `None` → 404, and a `DocContent::Pdf` declared → `serve_image` 404 while `serve_pdf` on an `Image` → 404).

`page_sync.rs` tests: `release_empties_an_image_page_once_and_the_next_plan_pushes_it_again` (twin of the PDF one with `image_spec`).

`viewer_requests.rs`:

```rust
#[test]
fn viewer_surface_declares_the_bytes_of_an_image() {
    // open <tmp>/a.png (b"\x89PNG") through IpcRequest::Open, app.resize(1600, 900), then pump
    // the loader the way a_markdown_link_... waits for content (loop on app.render() / the
    // loader drain until viewer.get(tid).content.is_some(), 5 s cap)
    // let spec = app.viewer_surface().unwrap();
    // assert_eq!(spec.pdf.as_ref().map(|b| (b.version, b.bytes())), Some((spec.doc_version, &b"\x89PNG"[..])));
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test -p noriba-gui --lib resource page_sync viewer_requests::viewer_surface`
Expected: FAIL (`ImageBytes` / `serve_image` missing; `spec.pdf` is `None`).

- [ ] **Step 3: Implement**

`resource.rs`: the variant, the `image/` prefix in `classify` (same shape as `pdf/`), `serve_image`. `app/viewer.rs:762`: `.filter(|c| c.has_bytes())`. `page_sync.rs`: rename `pdf_shown` to `bytes_shown = c.has_bytes()`; `release()` doc comment mentions an image; the `None` arm sets it false. Platform arms: `PageResource::ImageBytes(version) => respond(.., serve_image(<same map lookup as PdfBytes>, version))` on Windows and the `match r { Ok => respond, Err => refuse }` twin on macOS.

- [ ] **Step 4: Run the tests and both checks**

Run: `cargo check-win && cargo check-mac && cargo test -p noriba-gui`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add -A crates/noriba-gui
git commit -m "feat(viewer): serve image bytes by version and release a hidden image like a PDF (#47)"
```

---

### Task 3: Page messages, `image_view` state, header and `view status`

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs:229-290` (`PageMessage`), tests near `:530`
- Modify: `crates/noriba-gui/src/app/viewer.rs:538-600` (handlers)
- Modify: `crates/noriba-gui/src/viewer/state.rs` (`DocStatus::NotImage`), `crates/noriba-gui/src/viewer/surface.rs:120-131` (`status_text`)
- Modify: `crates/noriba-gui/src/app/viewer_nav.rs:530-553` (`view_status`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:48-57` (header language string)
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs:59-77` (height), `:690-706` (scene)
- Test: `crates/noriba-gui/src/app/tests/viewer_header.rs`, `crates/noriba-gui/src/app/tests/viewer_requests.rs`

**Interfaces:**
- Consumes: `ImageView`, `ViewerState.image_view` (Task 1).
- Produces (`noriba-viewer::protocol::PageMessage`, kebab-case tags):
  - `ImageInfo { version: u64, width: u32, height: u32 }` (`image-info`)
  - `ImageView { version: u64, #[serde(default)] zoom: Option<f32>, x_ratio: f32, y_ratio: f32 }` (`image-view`)
  - `ImageError { version: u64 }` (`image-error`)
- Produces: `DocStatus::NotImage` with `status_text` `Cannot decode this image`; `ViewerState.image_view` updated from `ImageInfo` (width / height, zoom kept) and `ImageView` (zoom / ratios, sanitized), both dropped when `version != s.version`; `ImageError` sets `DocStatus::NotImage` for the matching version.
- Produces: header `language` for an image = `label` alone while `image_view.zoom` is `None`, else `format!("{label} {}%", (zoom * 100.0).round())` (`PNG 75%`); `view status` replies per Global Constraints (`{w}×{h}` with U+00D7, `75%` or `fit`, `not shown yet` while `image_view` is `None`, `cannot be decoded` when `status == NotImage`).

- [ ] **Step 1: Write the failing tests**

`protocol.rs` tests, next to `pdf_messages_decode_and_copy_unit_defaults_to_line`:

```rust
#[test]
fn image_messages_decode() {
    assert_eq!(decode_page_message(r#"{"kind":"image-info","version":7,"width":1200,"height":800}"#).unwrap(),
        PageMessage::ImageInfo { version: 7, width: 1200, height: 800 });
    assert_eq!(decode_page_message(r#"{"kind":"image-view","version":7,"zoom":0.75,"x_ratio":0.5,"y_ratio":0.25}"#).unwrap(),
        PageMessage::ImageView { version: 7, zoom: Some(0.75), x_ratio: 0.5, y_ratio: 0.25 });
    assert!(matches!(decode_page_message(r#"{"kind":"image-view","version":7,"x_ratio":0,"y_ratio":0}"#).unwrap(),
        PageMessage::ImageView { zoom: None, .. }));
    assert_eq!(decode_page_message(r#"{"kind":"image-error","version":7}"#).unwrap(), PageMessage::ImageError { version: 7 });
}
```

`viewer_requests.rs`:

```rust
#[test]
fn image_messages_update_the_view_and_the_status_for_the_shown_version_only() {
    // open <tmp>/a.png, let v = viewer.get(tid).version
    // app.on_viewer_message(&format!(r#"{{"kind":"image-info","version":{v},"width":1200,"height":800}}"#));
    // status reply (IpcRequest::Status) ends with "a.png (PNG 1200×800, fit)"
    // image-view with zoom 0.75, x 0.5, y 0.25 -> image_view == Some(ImageView { 1200, 800, Some(0.75), 0.5, 0.25 }); status ends with "(PNG 1200×800, 75%)"
    // image-view with version v+1 -> unchanged
    // image-error with version v -> status == DocStatus::NotImage, status_text == "Cannot decode this image", status reply ends with "(PNG; cannot be decoded)"
}

#[test]
fn an_image_not_yet_shown_reports_not_shown_yet() {
    // open a.png, Status -> ends with "a.png (PNG; not shown yet)"
}
```

`viewer_header.rs`:

```rust
#[test]
fn an_image_header_shows_the_label_and_the_zoom_instead_of_the_mode_segments() {
    let (mut app, tid) = app_with_viewer_on("/w/diagram.png");
    assert!(app.test_widget_rect(&WidgetId::ViewerModeSegment(tid, 0)).is_none());
    let view = app.test_viewer_header_view(tid).expect("header");
    assert_eq!((view.kind, view.language.as_deref()), (Some(DocumentKind::Image), Some("PNG")));
    app.test_state_mut().viewer.get_mut(tid).unwrap().image_view = Some(ImageView { width: 10, height: 5, zoom: Some(0.75), x_ratio: 0.0, y_ratio: 0.0 });
    app.render().expect("render");
    assert_eq!(app.test_viewer_header_view(tid).unwrap().language.as_deref(), Some("PNG 75%"));
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test -p noriba-viewer protocol && cargo test -p noriba-gui --lib viewer_requests viewer_header`
Expected: FAIL (variants missing; status texts differ).

- [ ] **Step 3: Implement**

The three variants with doc comments (`v0.5.23`); `app/viewer.rs` arms modelled on `PdfPosition` / `PdfInfo` / `PdfError` (`mark_dirty` is not needed: nothing is persisted; `invalidate()` for the header); `DocStatus::NotImage` + `status_text`; `view_status` `None` arm for `DocContent::Image`; `build.rs` language string; gallery: a fourth `ViewerContainer` row captioned `ViewerContainer — image: label and zoom (v0.5.23)` with `.with_language(Some("PNG 75%".into()))` on `diagram.png`, and one more `CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer (image)` in `calculate_total_height`.

- [ ] **Step 4: Run the tests, then bless the Windows pixel baseline**

Run: `cargo check-win && cargo test -p noriba-viewer && cargo test -p noriba-gui && cargo xtask qa bless`
Expected: PASS; the widgets-page baseline is re-recorded (the Mac blesses in Task 6).

- [ ] **Step 5: Commit**

```bash
git add -A crates/noriba-viewer crates/noriba-gui crates/noriba-gallery docs/qa
git commit -m "feat(viewer): keep the image view per terminal and show the label, zoom and status of an image (#47)"
```

---

### Task 4: The page: `image-view.js`, `viewer.js`, `viewer.css`

**Files:**
- Create: `crates/noriba-viewer/assets/image-view.js`
- Modify: `crates/noriba-viewer/assets/viewer.js` (`setDocument`, `setMode`, `lineOf`, `postScroll`, new `setImageDocument`), `crates/noriba-viewer/assets/viewer.css`, `crates/noriba-viewer/assets/index.html`, `crates/noriba-viewer/src/shell.rs:11`, `:57`, tests near `:149`

**Interfaces:**
- Consumes: `setDocument({ kind: 'image', version, mime, position, scroll: null })` (Task 1); the host answers `image/<version>` (Task 2) and reads `image-info` / `image-view` / `image-error` (Task 3).
- Produces (`window.noribaImage`): `open({ version, position, host, post })`, `close()`, `shown()`; after `open` the DOM holds `<div id="image"><img src="image/<version>"></div>` inside `#doc`; `img.onload` posts `image-info` and applies `position` (non-null) or keeps the previous zoom / offsets (null); `post({ kind: 'image-view', version, zoom, x_ratio, y_ratio })` on zoom changes and scrolls (150 ms debounce); `img.onerror` replaces `#image` with `<div id="image-error">Cannot decode this image</div>` and posts `image-error`.
- Behaviour pinned for the tests of Tasks 5 / 6: `img.style.width` is `natural * (zoom ?? fit)` px; `fit = min(paneW / w, paneH / h)` with `min(1, …)` for every mime except `image/svg+xml`; a 0×0 natural size uses the pane width; Ctrl / ⌘ + `=` / `+` and `-` multiply by 1.25 / divide by 1.25; Ctrl / ⌘ + `0` sets fit (`zoom: null`); Ctrl / ⌘ + wheel ×1.1 around the pointer; `gesturestart` / `gesturechange` as pdf-view.js; left-drag pans with `scrollBy` and toggles the `panning` class on `#image`; `ResizeObserver` on `document.documentElement` recomputes fit and re-applies it when `zoom` is null.

- [ ] **Step 1: Write the failing `shell.rs` test**

```rust
#[test]
fn image_view_js_is_served_as_a_script() {
    assert_eq!(shell_asset("image-view.js", WINDOWS_ORIGIN).unwrap().1, "text/javascript; charset=utf-8");
    assert!(shell_asset("index.html", WINDOWS_ORIGIN).map(|(b, _)| String::from_utf8(b).unwrap()).unwrap().contains("<script src=\"image-view.js\">"));
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test -p noriba-viewer shell`
Expected: FAIL (`None`).

- [ ] **Step 3: Write the page**

`image-view.js` as an IIFE exposing `window.noribaImage` (same style as `code-view.js`); `viewer.js`: `setDocument` → `if (args.kind === 'image') { this.setImageDocument(args); return; }` before the Markdown path, `if (window.noribaImage.shown()) noribaImage.close()` wherever `pdf.close()` runs, `inImage()` next to `inCode()`, `setMode` and `selection` return early for an image, `postScroll` sends `first_line` / `last_line` `null` for an image (as for a PDF); `viewer.css` rules from spec §3.2 (`#image img { max-width:none; … }`, `#image-error` styled like `#status`); `index.html` script tag after `code-view.js`; `shell.rs` constant and table row.

- [ ] **Step 4: Run the `noriba-viewer` tests and try it by hand**

Run: `cargo test -p noriba-viewer` then `cargo run -p noriba-gui`, in its terminal `noriba-cli view open <a png>` and `<an svg>`: the image shows fitted, Ctrl + wheel / `+` / `-` / `0` and dragging work, the header reads `PNG` then `PNG 125%`.
Expected: PASS and the hand check as written (note anything off for Task 5).

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-viewer
git commit -m "feat(viewer): show an image in the page with fit, zoom and pan (#47)"
```

---

### Task 5: Windows WebView tests

**Files:**
- Create: `crates/noriba-gui/tests/viewer_image_windows.rs` (`#![cfg(target_os = "windows")]`, `#[path = "support/webview_fixture.rs"] mod fixture;`, like `viewer_code_windows.rs`)
- Create: `crates/noriba-gui/tests/support/image_fixtures.rs` (the byte constants below; included with `#[path]` from the Windows test and from the macOS chapter in Task 6). No `Cargo.toml` entry: `viewer_code_windows.rs` is auto-discovered and this binary is too.

**Interfaces:**
- Consumes: `Fixture::open_file(name, bytes)`, `ready_page`, `eval`, `until_eval`, `until`, `app()`, `dir`, `tid`; `ViewerState.image_view`; `App::open_viewer`; the `WEBVIEW_LOCK` the fixture holds; `second_pdf_terminal` in `viewer_pdf_windows.rs` as the model for a second terminal.
- Produces (`tests/support/image_fixtures.rs`), valid RGBA PNGs generated with zlib (opaque black pixels):

```rust
pub const PNG_1X1: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x60, 0x60, 0x60, 0xf8, 0x0f, 0x00, 0x01, 0x04, 0x01, 0x00, 0x80, 0xbb, 0xd1, 0x5b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
pub const PNG_2X1: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0xf4, 0x22, 0x7f, 0x8a, 0x00, 0x00, 0x00, 0x0e, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x60, 0x60, 0x60, 0xf8, 0x0f, 0xc2, 0x00, 0x06, 0x03, 0x01, 0xff, 0xd2, 0xef, 0x88, 0x06, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
/// 4000 x 1: wider than any test pane, so fit shrinks it and a zoom past fit overflows the body.
pub const PNG_WIDE: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x0f, 0xa0, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0xca, 0x77, 0x51, 0xa0, 0x00, 0x00, 0x00, 0x26, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0xed, 0xc3, 0x01, 0x0d, 0x00, 0x00, 0x00, 0xc2, 0xa0, 0xf7, 0x2f, 0xad, 0x45, 0x60, 0xa3, 0x6a, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0x7a, 0xe6, 0x75, 0x91, 0x42, 0x23, 0x15, 0xbc, 0x72, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
pub const SVG_SCRIPTED: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><script>document.title='pwned'</script><image href="https://example.invalid/x.png"/><rect width="40" height="20"/></svg>"#;
```

- [ ] **Step 1: Write the tests**

```rust
const IMG_W: &str = "document.querySelector('#image img')?.style.width";

#[test]
fn a_png_opens_fitted_without_upscaling_and_reports_its_size() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval("document.querySelector('#image img')?.naturalWidth", "1");
    f.until_eval(IMG_W, "\"1px\"");
    let tid = f.tid;
    f.until("info", |f| f.app().state().viewer.get(tid).unwrap().image_view.is_some_and(|v| (v.width, v.height, v.zoom) == (1, 1, None)));
}

const CTRL_KEY: &str = "dispatchEvent(new KeyboardEvent('keydown', {key:'KEY', ctrlKey:true})); 1"; // replace KEY

#[test]
fn zooming_past_fit_makes_the_image_wider_than_the_pane() {
    let mut f = Fixture::open_file("wide.png", PNG_WIDE);
    f.ready_page();
    f.until_eval("document.querySelector('#image img')?.naturalWidth", "4000");
    f.until("fit shrinks it", |f| f.eval("document.querySelector('#image img').getBoundingClientRect().width < innerWidth") == "true");
    assert_eq!(f.eval("document.documentElement.scrollWidth > innerWidth"), "false");
    for _ in 0..4 { f.eval(&CTRL_KEY.replace("KEY", "+")); }
    let tid = f.tid;
    f.until("zoom saved", |f| f.app().state().viewer.get(tid).unwrap().image_view.is_some_and(|v| v.zoom.is_some()));
    f.until("overflow", |f| f.eval("document.documentElement.scrollWidth > innerWidth") == "true");
    assert_eq!(f.eval("getComputedStyle(document.querySelector('#image img')).maxWidth"), "\"none\"");
    f.eval(&CTRL_KEY.replace("KEY", "0"));
    f.until("fit again", |f| f.app().state().viewer.get(tid).unwrap().image_view.is_some_and(|v| v.zoom.is_none()));
    f.until("no overflow", |f| f.eval("document.documentElement.scrollWidth > innerWidth") == "false");
}

#[test]
fn saving_the_image_keeps_the_zoom_and_shows_the_new_version() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_W, "\"1px\"");
    f.eval(&CTRL_KEY.replace("KEY", "+"));
    f.until_eval(IMG_W, "\"1.25px\"");
    let before = f.eval("document.querySelector('#image img').src");
    std::fs::write(f.dir.path().join("doc").join("a.png"), PNG_2X1).unwrap();
    f.until_eval("document.querySelector('#image img')?.naturalWidth", "2");
    f.until_eval(IMG_W, "\"2.5px\"");
    assert_ne!(f.eval("document.querySelector('#image img').src"), before, "a new version url");
}

#[test]
fn switching_between_image_terminals_restores_each_view() {
    let mut f = Fixture::open_file("a.png", PNG_1X1);
    f.ready_page();
    f.until_eval(IMG_W, "\"1px\"");
    let a = f.tid;
    // like second_pdf_terminal: seed a terminal, open_viewer(b, <dir>/doc/b.png) with PNG_2X1, wait for naturalWidth 2
    let b = /* … */;
    f.eval(&CTRL_KEY.replace("KEY", "+"));
    f.until_eval(IMG_W, "\"2.5px\"");
    f.app().set_active_terminal(a); // whatever the PDF switch test calls to activate a terminal
    f.until_eval(IMG_W, "\"1px\"");
    assert_eq!(f.app().state().viewer.get(a).unwrap().image_view.unwrap().zoom, None, "A's own view, not B's");
    f.app().set_active_terminal(b);
    f.until_eval(IMG_W, "\"2.5px\"");
}

#[test]
fn an_svg_with_a_script_is_shown_inert() {
    let mut f = Fixture::open_file("s.svg", SVG_SCRIPTED.as_bytes());
    f.ready_page();
    f.until_eval("document.querySelector('#image img')?.naturalWidth", "40");
    assert_eq!(f.eval("document.title"), "\"\"");
    assert_eq!(f.eval("performance.getEntriesByType('resource').some(e => e.name.includes('example.invalid'))"), "false");
}

#[test]
fn a_file_that_is_not_an_image_shows_the_decode_notice() {
    let mut f = Fixture::open_file("bad.png", b"not a png");
    f.ready_page();
    f.until_eval("document.getElementById('image-error')?.textContent", "\"Cannot decode this image\"");
    f.until("status", |f| f.app().test_viewer_header_status().as_deref() == Some("Cannot decode this image"));
}

#[test]
fn switching_from_an_image_to_markdown_and_back_restores_each_view() {
    // like switching_a_terminal_from_code_to_markdown_and_back_restores_each_view: #image disappears, the Raw toggle works, back shows #image again
}
```

The terminal switch in `switching_between_image_terminals_restores_each_view` uses the same call `each_terminal_opens_its_pdf_at_its_own_page_and_zoom` (`viewer_pdf_windows.rs:356`) uses to activate a terminal.

- [ ] **Step 2: Run them**

Run: `cargo test -p noriba-gui --test viewer_image_windows -- --test-threads=1`
Expected: PASS. If a test exposes a page bug, fix `image-view.js` / `viewer.js` here (same commit).

- [ ] **Step 3: Commit**

```bash
git add crates/noriba-gui/tests/viewer_image_windows.rs crates/noriba-gui/tests/support/image_fixtures.rs crates/noriba-viewer/assets
git commit -m "test(viewer): cover image fit, zoom, reload, terminal switch, inert SVG and decode errors in WebView2 (#47)"
```

---

### Task 6: macOS WebView tests and pixel bless (on the Mac)

**Files:**
- Create: `crates/noriba-gui/tests/macos_events/viewer_image.rs`
- Modify: `crates/noriba-gui/tests/macos_events/main.rs` (`mod viewer_image;` and the registration rows like `viewer_code::view052_*`)
- Bless: `docs/qa/...` pixel baselines via `cargo xtask qa bless`

**Interfaces:**
- Consumes: `MacHarness`, `HarnessDir`, `boot_with_viewer`, `with_app`, `page_eval`, `pump_until`, and `super::viewer::{ready, until_eval, wait_page}`; `viewer_code::open_viewer_file(name, bytes)` (already `pub`).
- Produces: `pub fn view066_*` functions mirroring Task 5's seven tests (same assertions; the constants come from `#[path = "../support/image_fixtures.rs"] mod image_fixtures;`).

- [ ] **Step 1: Write the chapter and register it**

Names: `view066_a_png_opens_fitted_and_reports_its_size`, `view066_zooming_past_fit_widens_the_image`, `view066_saving_the_image_keeps_the_zoom`, `view066_switching_between_image_terminals_restores_each_view`, `view066_an_svg_with_a_script_is_shown_inert`, `view066_a_file_that_is_not_an_image_shows_the_decode_notice`, `view066_switching_from_an_image_to_markdown_restores_the_raw_toggle`. Keyboard: drive zoom through `page_eval("dispatchEvent(new KeyboardEvent('keydown', {key:'+', metaKey:true})); 1")`.

- [ ] **Step 2: Run them**

Run: `cargo test -p noriba-gui --test macos_events -- viewer_image`
Expected: PASS.

- [ ] **Step 3: Bless the gallery baseline and check**

Run: `cargo check-mac && cargo xtask qa bless`
Expected: the widgets-page baseline is re-recorded for macOS.

- [ ] **Step 4: Commit**

```bash
git add crates/noriba-gui/tests/macos_events docs/qa
git commit -m "test(viewer): cover the image viewer in WKWebView and bless the gallery baseline (#47)"
```

---

### Task 7: Skill, QA manifests, history, version

**Files:**
- Modify: `skills/noriba-viewer/SKILL.md` (frontmatter `description` and `argument-hint` mention images; the "The viewer shows…" paragraph; the error table rows at `:131`; the status examples); copy to `~/.dotfiles/claude/skills/noriba-viewer/SKILL.md` and `diff` them
- Modify: `docs/qa/viewer.toml` (VIEW-052 test names; new VIEW-066 … VIEW-069), `docs/qa/links.toml` (LINK-003 test name `classify_images_open_in_the_viewer_without_a_line` + the new `links::clicking_an_image_path_opens_the_viewer_without_asking_and_drops_the_line`; LINK-007 step 3 and title: an image opens in the viewer, folder / `.docx` ask; LINK-012 title and both test lists drop `classify_svg_is_text_for_the_viewer_not_an_image`)
- Modify: `docs/history.md` (a `## v0.5.23 image files in the viewer (issue #47) (2026-10-26)` section in the v0.5.22 style), `CLAUDE.md:7` (version line), `crates/noriba-gui/Cargo.toml`, `crates/noriba-messaging/Cargo.toml`, `crates/noriba-viewer/Cargo.toml` (`0.5.23`), `Cargo.lock`

**Interfaces:**
- Consumes: every test name of Tasks 1–6.
- Produces QA items (`kind = "auto"`, `os = ["windows", "macos"]`, `introduced = "v0.5.23"`):
  - VIEW-066 kinds / links / loader / resource / sync / protocol (the pure and OS-common tests of Tasks 1–3)
  - VIEW-067 Windows WebView (`tests_windows` = Task 5 names as `noriba-gui[viewer_image_windows]::…`) and macOS (`tests_macos` = `noriba-gui[macos_events]::viewer_image::view066_…`), mirroring how VIEW-052's neighbours list the code viewer's WebView tests
  - VIEW-068 `kind = "manual"`, `reason = "other"`, `recheck = "when-touched"`, `paths` = the three assets: pinch, drag-pan, pointer-anchored Ctrl + wheel, a transparent PNG readable on the white paper in a dark theme, fit after a restart
  - VIEW-069 (pixel): the gallery row, if the manifest lists pixel scenes per item (follow the code-card row's item)

- [ ] **Step 1: Update the skill and sync it**

Run: `cp skills/noriba-viewer/SKILL.md ~/.dotfiles/claude/skills/noriba-viewer/SKILL.md && diff skills/noriba-viewer/SKILL.md ~/.dotfiles/claude/skills/noriba-viewer/SKILL.md`
Expected: no diff.

- [ ] **Step 2: Update the manifests and lint them**

Run: `cargo xtask qa lint`
Expected: `ok` (every listed test exists).

- [ ] **Step 3: History, version, CLAUDE.md**

Run: `cargo check-win` (the lock file updates) and `grep -rn "0.5.22" CLAUDE.md crates/*/Cargo.toml`
Expected: no hit.

- [ ] **Step 4: Commit**

```bash
git add skills docs/qa docs/history.md CLAUDE.md Cargo.lock crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml
git commit -m "docs: v0.5.23 image viewer skill, QA manifests, history and version (#47)"
```

---

### Task 8: Gate 1 (both OSes) and Gate 2

- [ ] **Step 1: Windows Gate 1** — check free space on `C:` first (`df -h /c`); then `cargo xtask qa run --record v0.5.23` on a clean tree; commit the record (`qa: record v0.5.23 windows gate 1 (#47)`).
- [ ] **Step 2: macOS Gate 1** — ask the Mac terminal through `noriba-cli msg` (or run there): `cargo xtask qa run --record v0.5.23`, commit, and `cargo xtask qa merge v0.5.23 && cargo xtask qa status v0.5.23` → 0 problems.
- [ ] **Step 3: Gate 2** — whole-branch review with `superpowers:requesting-code-review` into `docs/superpowers/reviews/2026-10-26-noriba-v0.5.23-image-viewer-review.md`; fix should-fix items; re-run Gate 1 if code changed.
- [ ] **Step 4: Finish** — `superpowers:finishing-a-development-branch` (PR / merge / tag only on 洋一郎さん's instruction).
