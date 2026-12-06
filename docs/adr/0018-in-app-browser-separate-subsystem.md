# ADR 0018: The in-app browser is a subsystem separate from the document viewer (trust boundary = code boundary)

**Status:** Accepted
**Date:** 2026-11-13
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** — (not an ADR, but this narrowed the COM and macOS WKWebView reuse rules in `.agents/rules/invariants.md` §7, "the page never takes focus" in §8, and "what goes outside noriba" in §14 to rules for the document viewer only. Together with [ADR 0016](0016-viewer-shares-one-os-webview.md), it also narrowed Alternative 6 of [ADR 0001](0001-ui-framework-not-adopted.md))

## Context

The noriba viewer could only open local files (Markdown / PDF / images / Mermaid / source code). Yoichiro wanted to view a local dev server (such as `http://localhost:3000`) and cloud services such as Google Docs / Slides next to the terminal while giving instructions to an agent (design spec [`2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) §1).

The 2026-11-13 spike showed that with the same embedding as noriba (WebView2 visual hosting / WKWebView), Google login works on both OSes, and Docs can be edited. It also showed that if a web page is opened in the document viewer's WebView, the channel to noriba is visible to the page (`window.webkit.messageHandlers.noriba` on macOS, `chrome.webview.postMessage` on Windows) ([spike](../superpowers/spikes/2026-11-13-in-app-web-browser-spike.md) §3.3).

The document viewer's page is noriba's own "shell" and can be trusted. A web page cannot be trusted, and on top of that the browser becomes **the place that handles logged-in cloud services**. There are three adversaries: malicious pages, links whose shown text differs from their destination, and other processes running as the same user (including an agent hit by prompt injection) (§1).

## Decision

**The browser is a mechanism separate from the document viewer, made of an OS-independent `BrowserHub` (`noriba-gui/src/browser/`) and per-OS `platform/{windows,macos}/browser/`. The only shared parts are components extracted without changing behavior (`webview_common/`)** (design spec §3 option 2, D9, §5.1, §5.6).

- **No channel and no resource serving from the start (§4)**: on Windows, `WebMessageReceived` is not registered and `SetAreHostObjectsAllowed(false)` is set; on macOS, no script message handler is registered. It is created with a separate environment and a separate storage location, and it has neither `https://noriba.viewer/*` nor `noriba-viewer://`.
- **One WebView per terminal (D2)**: switching only hides it, so the page state is kept. Login state is shared by all browsers in one storage location, separate from debug builds (§5.7).
- **URLs are read by one parser (§4, §5.1)**: every entry point goes through `WebUrl::parse` (WHATWG) in `noriba-viewer`. `url` and `psl` (Public Suffix List) were added as dependencies.
- **The page does not take focus on its own (§4)**: the keyboard moves only on a user click or a noriba focus change. This is decided with a one-shot marker.

## Alternatives considered

- **Add it to the current viewer** (a web slot in `ViewerState`, `ViewerHost` holding two kinds of WebView): two kinds of pages with different trust levels would mix in the same management code. Processing that assumes the shell page (`page_ready`, `PageSync`, resource serving) could accidentally apply to the browser (§3 option 1).
- **Switch one WebView between the shell and web pages**: the spike showed that the channel and the resource serving can be reached from a web page (§3 option 3). The spike also notes that the page state is lost on every switch (spike §4-2).

## Consequences

- **Good**: the safety boundary matches the code boundary. Stronger protection can be added to the browser alone without breaking the document viewer rules (invariants §7 / §8) (§3).
- **Rules were narrowed (§4.1)**: the COM rule in §7 became "the viewer host and the browser host initialize with the same `ensure_com`", the macOS "WKWebView is reused, not recreated" became document viewer only, and "the page never takes focus" in §8 became document viewer only. §14 does not count noriba's browser as "what goes outside noriba", and adds that a link whose shown text differs from its destination is confirmed even when it opens in the browser. The browser rules are collected in invariants §18.
- **Cost**: one WebView is roughly 195 MB on Windows (WebView2) and roughly 62 MB on macOS (WKWebView) (values spike §4-2 took from earlier spikes). This grows with the number of terminals that have opened the browser. It also added the work of extracting the shared components first, as a separate task (§3, §5.6).
- **Groundwork for WebMCP (§5.14)**: an independent WebView, script execution from the host, and a `document_seq` that increments only on a new document commit, plus the origin, were prepared. WebMCP itself (#217) is a separate Issue and is in the Backlog as of 2026-12-06.
- **Later changes**: in v0.9.1 (#264, a bug fix without a spec), so that a clicked page keeps the keyboard on Windows, the host now waits for a new declaration from the App before handing focus back (`focus_settled`). In v0.10.0 (#270), Windows puts a page with no background on a white base (`DefaultBackgroundColor` is set to white once, when the view is created). Neither changes the decision to keep a separate mechanism.
- The decision on the document viewer's own WebView is [ADR 0016](0016-viewer-shares-one-os-webview.md), and the decision on link confirmation is [ADR 0019](0019-links-deny-by-default.md). Adding `slot` to `Close` / `ViewStatus` with `#[serde(default)]` follows [ADR 0025](0025-protocols-grow-additively.md).

## References

- Design spec [`2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) (§1, §3, §4, §4.1, §5.1, §5.6, §5.7, §5.14, §8)
- Spike [`2026-11-13-in-app-web-browser-spike.md`](../superpowers/spikes/2026-11-13-in-app-web-browser-spike.md) (§3.3, §4)
- `.agents/rules/invariants.md` §7, §8, §14, §18
- `docs/history.md` v0.6.0 (#169), v0.9.1 (#264), v0.10.0 (#270)
