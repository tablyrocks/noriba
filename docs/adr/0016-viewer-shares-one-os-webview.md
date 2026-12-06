# ADR 0016: The file viewer shows content in one shared OS WebView, built by the pure-Rust `noriba-viewer` and bundled JS (no network, strict CSP, no raw HTML)

**Status:** Accepted
**Date:** 2026-10-04
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (the 2026-10-04 brainstorm), Claude Code (the spikes and the v0.5.0 design spec)
**Supersedes:** The rendering method (own `Canvas` drawing, option B) and the PDF engine (PDFium) in the roadmap [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.5 "① ファイルビューアの決定事項 (2026-10-02)" (1. File viewer decisions). Alternative 6 "WebView2 rejected" in [ADR 0001](0001-ui-framework-not-adopted.md) (in part; the chrome and the terminal are still drawn natively)

## Context

The goal was to view files that an agent created or changed right next to the MainTerminal, while giving instructions, without opening another app (roadmap §5.5 ①, v0.5.0 design spec §0). The targets are Markdown, code, PDF and images (discussion memo §2.7).

The roadmap §5.5 ① of 2026-10-02 had decided to draw everything on noriba's own `Canvas` and to use PDFium for PDF from the start. There were two reasons for rejecting WebView. A WebView sits on top as a separate native window, so noriba's modals and toasts are hidden under it (Airspace). The focus / IME / shortcut paths also split, which does not fit the policy of writing them once in `InputRouter`.

This obstacle was removed first. In v0.4.19 / v0.4.20, modals became separate OS windows ([ADR 0011](0011-modals-are-separate-os-windows.md)). The Windows spike of 2026-10-03 showed that with WebView2 visual hosting, toasts can be stacked on a visual above the WebView, and mouse input also goes through the host's `wnd_proc`, so `InputRouter` can be the entry point (spike §1, §5). Based on this, the 2026-10-04 brainstorm re-decided on WebView (option A) (discussion memo §3, roadmap note of 2026-10-06). For macOS, the 2026-10-06 spike confirmed that a WKWebView can be placed as a sibling of `TerminalView` and that the ⌘ key can be received before WebKit; only then did this become a premise of the design spec (v0.5.0 §0).

## Decision

**The file viewer body is shown in the OS WebView (WebView2 visual hosting on Windows, WKWebView on macOS). One WebView is reused across the whole app. The content is built by the pure-Rust `noriba-viewer` and bundled JS (pdf.js / highlight.js / mermaid), and nothing is fetched from the network.**

- **Placement**: on Windows, `CreateCoreWebView2CompositionController` places it in the DComp tree, and what noriba draws is stacked on a separate visual above it (toasts at the time; toasts were removed in #213, [ADR 0020](0020-os-notifications-no-in-app-toasts.md)). On macOS, `TerminalView` / WKWebView / OverlayView are stacked from bottom to top inside the ContainerView (v0.5.0 §5.1 / §5.2). noriba draws the header with `Canvas`, and the WebView handles only the body (v0.5.0 §2).
- **One reused WebView**: state is kept per terminal, but there is one WebView, and its content is swapped when the active terminal changes (discussion memo §2.2). It is created on first show, and on close it is hidden, not destroyed (v0.5.0 §3.4). `App` only declares a `ViewerSurfaceSpec`; the platform creates, moves and closes it at a point where it is not borrowing `App` (v0.5.0 §2, D7).
- **Content**: `noriba-viewer` (no `windows-rs` / `objc2`) turns Markdown into HTML with comrak and feeds it into a shell shared by both OSes (`index.html` / `viewer.js`) (D7). The shell and assets are embedded with `include_bytes!` and served from memory through `WebResourceRequested` on Windows and `WKURLSchemeHandler` on macOS (v0.5.0 §5). Rich formats are left to bundled JS inside the same shell: code highlighting by highlight.js (v0.5.0 D5; coloring on the page side since v0.5.13 D7), PDF by the pdf.js modern build, branching on `DocumentKind` while keeping one page and one WebView (v0.5.8 D3 / D6 / D12), and Mermaid by the bundled `mermaid.min.js`, loaded only when needed (#138).
- **Protection**: raw HTML is not emitted (`render.unsafe_ = false`). The shell carries a CSP, and outbound connections and images from external URLs are forbidden (v0.5.0 §7.1). The shell serves only the shell files and images under the document's folder (§7.2). Navigation away from the shell, new windows, downloads and drops are blocked (§7.3). PDF JavaScript, forms, attachments and external links do not run (v0.5.8 §7.1).

## Alternatives considered

- **Own `Canvas` drawing + PDFium (roadmap §5.5 ①, 2026-10-02)**: decided once, then reversed. The Airspace reason for rejection disappeared with [ADR 0011](0011-modals-are-separate-os-windows.md) and visual hosting (spike 2026-10-03 Executive Summary). Using pdf.js also removes the open issues of how to ship the PDFium DLL / dylib, how to isolate crashes on broken PDFs, and how to handle PDFium not being thread-safe (same, §5). Turning Markdown into HTML also gives tables and highlighting for much less than drawing them ourselves (same, §5). The OS PDF APIs (Windows `Windows.Data.Pdf` cannot extract text) and MuPDF (AGPL), rejected in the same section, were not reconsidered in the viewer design spec because pdf.js was chosen.
- **WebView2 windowed hosting (`CreateCoreWebView2Controller`)**: rejected. It becomes a child HWND, and the toasts noriba draws with Direct2D are hidden under it (spike 2026-10-03 §1).
- **`wry` (Tauri's WebView layer)**: passed over. It needs a raw-window-handle implementation for our own `Window`, and it assumes windowed hosting (a child HWND) (spike 2026-10-03 §1).
- **CEF (`cef-rs`) offscreen rendering**: Airspace disappears completely, but bundling around +200MB and the heavy startup conflict with the policy of [ADR 0001](0001-ui-framework-not-adopted.md) (spike 2026-10-03 §1). Servo is immature, and Ultralight has its own license that does not fit well with publishing as OSS (same, §1).
- **One WebView per terminal**: rejected. Memory grows, so there is one rendering instance for the whole app (discussion memo §2.2).
- **A second shell just for PDF (option B), an iframe of the full pdf.js viewer (option C)**: not adopted (v0.5.8 D3). The design spec does not give the reason.

## Consequences

- **Memory**: showing the viewer adds about 195 MB private with WebView2 on Windows (6 processes, spike 2026-10-03, debug build), and about +62 MB with WKWebView on macOS (spike 2026-10-06, release build) (v0.5.0 §0). The "about 195MB" in discussion memo §2.2 is the Windows value. So that people who only use the terminal pay nothing, it is not created until it is first shown. On macOS, destroying it does not give the memory back, so it is hidden and reused (v0.5.0 §3.4).
- **Alternative 6 of [ADR 0001](0001-ui-framework-not-adopted.md) was narrowed**: the chrome and the terminal are still drawn with Direct2D / Metal, and WebView is used only for the body display surface. The "Later changes" section of [ADR 0001](0001-ui-framework-not-adopted.md) has a note.
- **Rules**: WebView creation and lifetime, `PageSync`, focus, and the single reload after a process crash are in `.agents/rules/invariants.md` §7; jump and find are in §8; the pdf.js asset table and the CSP are in §9.
- **The CSP was widened in v0.5.8**: for the pdf.js worker and image decoders, `'wasm-unsafe-eval'` and `worker-src` / `connect-src` (all limited to the shell's origin) were added. The current form is `noriba_viewer::shell::csp`, and `blob:` is not used (v0.5.8 §2.4, invariants §9).
- **The binary grows**: bundling pdf.js took `noriba.exe` from 22.6 MB to about 30 MB (v0.5.8 §2.3). PDF does not open on old WebKit (below roughly Safari 17.4), and an update notice is shown (v0.5.8 D6).
- **Pixel tests do not capture WebView content**: the body is checked through the DOM (v0.5.0 §9.4, R7).
- `noriba-cli view open` and the IPC are split out into [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md). The in-app browser (v0.6.0, #169) uses the same WebView embedding, but it is a separate subsystem with one WebView per terminal, described in [ADR 0018](0018-in-app-browser-separate-subsystem.md).

## References

- Discussion memo: [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) §2.2 / §2.7 / §3
- v0.5.0: [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) D2 / D5 / D7, §0 / §2 / §3.4 / §5 / §7
- PDF: [`2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md) D3 / D6 / D7 / D12, §2.3 / §2.4 / §7.1
- Code: [`2026-10-19-noriba-v0.5.13-code-viewer-design.md`](../superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md) D6 / D7
- Mermaid: [`2026-11-02-noriba-mermaid-viewer-design.md`](../superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md) §2.2 / §2.3 / §3.2
- Spikes: [`2026-10-03-webview-file-viewer-spike.md`](../superpowers/spikes/2026-10-03-webview-file-viewer-spike.md), [`2026-10-06-wkwebview-file-viewer-spike.md`](../superpowers/spikes/2026-10-06-wkwebview-file-viewer-spike.md)
- Reversed decisions: [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.5 "① ファイルビューアの決定事項" (1. File viewer decisions), [ADR 0001](0001-ui-framework-not-adopted.md) Alternative 6
- Premise: [ADR 0011](0011-modals-are-separate-os-windows.md)
- Rules: `.agents/rules/invariants.md` §7 / §8 / §9
