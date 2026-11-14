# Fix wave brief (whole-branch + security review round 1) — Issue #169

Sources: final-review-findings.md (ids W-*, M-*, S-*, D-*) and security-review-findings.md (ids I1-I6, M1-M9, N1-N11) in this folder. Read both fully. Rulings below are the controller's; where a finding is not listed it is accepted as is (see "Accepted").

The work is split in three parts that run in parallel:
- Part W (Windows worker, this checkout): shared layer + Windows host + docs/rules/QA.
- Part M (Mac terminal, its own checkout): macOS host only.
- Part D (docs) is done by the Windows worker after Part W code; outward docs (README*, docs/guide/**, skills/**) stay UNCOMMITTED for the human spot-review.

To avoid conflicts: Part M touches only `crates/noriba-gui/src/platform/macos/**`, `crates/noriba-gui/tests/macos_events/**`, and the NEW shared file `crates/noriba-gui/src/browser/download_flood.rs` (+ its `mod` line in `browser/mod.rs`). Part W must not edit those.

## Part W — shared layer (both OSes)

W1 (sec I1). `BrowserHub::open` must not present the target as the committed page: start `security = Other` and mark the address pending (reuse the existing muted / no-lock look — no new visual state) until the first `Navigated` of that generation; reset `dialogs` / `downloads` only on a document commit (`NavigationStarting`), keep `document_seq` monotonic per terminal across generations; `Blocked { Certificate }` forces `Security::Other`. Windows: report the real Source from `NavigationCompleted` when the navigation did not commit, so a cancelled / 204 / download / Stop navigation restores the real address. Tests: open -> BeforeUnload at the new generation -> Stay -> header has no lock and does not show the new host as the page; dialogs mute / DownloadGate of the old document survive an uncommitted open.
W2 (sec I2 + wb S-I1). Add a reporting parse (same WHATWG parse, userinfo stripped, no 2,048 cap) for display. For any http(s) Source that `WebUrl::parse` refuses, the header shows the new host from the reporting parse (never the previous host); Copy URL and ↗ use the reporting-parsed URL (userinfo stripped); persistence keeps origin + path with the existing too-long fallback; `view status` prints the reporting-parsed origin + path. Keep "last URL" only for `about:blank` / engine error pages. Use the same reporting parse for the Windows dialog domain (`platform/windows/browser/dialogs.rs`). Update `browser/tests.rs:356-371` to assert the new host.
W3 (wb S-I2). `BrowserProcessExited` in the shared hub: `loading = false` and the crashed body ("Page crashed" + Reload; Reload already clears the host suppression). App-level test.
W4 (sec I5 + wb S-M3). Page-dialog title: built from the registrable domain (never cut, never through the 200-char `clean_title` cap; use the wrapped-host view like the link confirmation if it does not fit). Empty / unparsable frame origin -> "An embedded page on <top registrable domain> says". Tests for a long spoof host and a data: frame.
W5 (sec I6). Page dialogs get the same ~500 ms key/click guard as downloads (reuse `opened_at` / restart logic). When the page did not hold the keyboard at arrival, a prompt opens with focus on Cancel (field unfocused). Test: keys within the guard after a prompt appears do not reach the answer; Enter right after arrival does not submit the prompt.
W6 (sec M3). Page dialogs and download confirmations show only when the page is actually on screen: also require `browser_declared == Some(tid)` (as `browser_focusable`). Otherwise the hidden-page automatic answer applies.
W7 (sec M4). Restart the download Save guards whenever the top of `modal_stack` changes (`pop_modal`, `remove_modal_at`, end of the closing animation), so the inline-fallback path has the same protection. Test.
W8 (sec M5). `ModalForm::BrowserDialog` records the `document_seq`; on a commit, older-document dialogs are answered automatically; "Stop dialogs" mutes the recorded seq. Test.
W9 (sec M6 + wb S-M2). No re-check of an already-serialized URL against the input cap: carry the parsed `WebUrl` from the first parse (CLI -> IPC: send the typed text, or parse without the cap on the GUI side for an already-serialized URL; terminal / viewer links: return the `WebUrl` from `validate_link_url`). Test with 2,000 CJK characters.
W10 (wb S-M1). ↗ (open in system browser): percent-encode `| { } ^` and backtick outside the host before `push_open_external`, so a confirmed open never silently fails. Test.
W11 (sec M1). Extend `is_executable` with the Windows Attachment Manager high-risk list and Chromium's dangerous types (the reviewer's list: .msc .chm .iso .img .vhd .vhdx .appref-ms .settingcontent-ms .library-ms .searchConnector-ms .search-ms .xll .application .scf .inf .msp .mst .gadget .diagcab .xbap .wsc .sct .ws .hlp .website; macOS .inetloc .fileloc .afploc .ftploc .scpt .scptd .applescript .mobileconfig .shortcut). Unit cases.
W12 (wb S-M4). One pure function for the lock rule in `browser/` used by both hosts (Windows `events.rs` ~130 and macOS `page_security`); for macOS only expose the function, Part M switches to it. (If Part M lands first, coordinate through the controller.)
W13 (sec M7). After a successful Clear browser data, reload every ready view (Windows here; macOS in Part M). Test.
W14 (sec N9). Download file names in the confirmation and the Saved notice: keep head…tail with the extension when over the limit.
W15 (sec N10). When `OpenUrl` replaces a page that holds the keyboard, drop page focus (hand focus back to the terminal).
W16 (sec N11 + wb nits). Fix stale comments: `browser/state.rs:172-176`, `platform/windows/browser/api.rs:73-74`, `webview_common/mod.rs:4` (both OSes — Windows file only here; Part M fixes the macOS one), `platform/windows/browser/view.rs:19-20`. Mark `platform/windows/mod.rs:1605` `shutdown_browsers` `#[doc(hidden)]` (or pub(crate) if tests allow); `BrowserHub::terminals()` the same.

## Part W — Windows host

W17 (wb W-I1). `BrowserCommand::Close` also suppresses `(tid, generation)` for a `Creating` slot. Test: close during creation -> no view and no `Created`.
W18 (wb W-I2). `RENDER_PROCESS_UNRESPONSIVE` is not a crash: ignore it for reload (as the viewer does); unit test pinning the mapping; add it to §18 Known Limits and the guide (a hung page is not reloaded automatically; use Reload).
W19 (wb W-M1). `ClearPlan::DeleteFolder`: rename to a tombstone synchronously, delete on a worker thread, report failure through the existing notification.
W20 (wb W-M2). The "no channel to noriba" source scan reads every `.rs` under `platform/windows/browser/` and `platform/windows/webview_common/`.
W21 (wb W-M3 + sec N1). Fail closed when `SetHandled` fails in `NewWindowRequested` and the context menu (log and continue to the cancel / no-window path).
W22 (sec M2). `NewWindowRequested`: refuse when `IsUserInitiated` is false and refuse popups from a cross-origin subframe, with a Blocked notice. Test.
W23 (sec N2). The throwaway clear controller gets the same `configure()` and guards.
W24 (sec N5). Remove inherited `WEBVIEW2_*` environment variables from the process before creating the browser environment (state in a comment why; keep the viewer unaffected or equally protected).
W25 (sec M9). Probe `showSaveFilePicker` and drag-out with `DownloadURL` under visual hosting in a test; if either writes a file, block it (fail closed) and keep the test.

## Part M — macOS host (sent to the Mac inline)

M1 (wb M-I1). Cmd+A / X / Z / Shift+Z reach the page first; send the native edit action only on WebKit's second pass (same event back unhandled). Test with a page that preventDefault()s Cmd+A and records the keydown: it sees it, no native selectAll.
M2 (wb M-I2 + sec I3). `setJavaScriptCanOpenWindowsAutomatically(false)`; honour `createWebView…` only for the main frame or a same-origin frame. Test: a page timer and a cross-origin iframe calling window.open without a gesture do not navigate.
M3 (wb M-I3 + sec I4). Per-document automatic-download flood gate in the new shared file `browser/download_flood.rs` (pure, unit-tested) used by the macOS host: the first download of a document is allowed; later ones need the page shown and a user press within the last few seconds, otherwise cancel with `Blocked { Download }`; a hidden page's downloads after its first are always cancelled; reset in didCommitNavigation. Test with a timer-driven download loop.
M4 (wb M-M1 + sec N7). Quarantine origin captured in `started()` and kept in `Active`.
M5 (sec N6). No unquarantined window on the copy fallback (`copyfile(COPYFILE_ALL|COPYFILE_EXCL)` from the quarantined staged file, or quarantine a hidden temp name then `renamex_np(RENAME_EXCL)`).
M6 (sec M7). After a successful clear, reload every ready page.
M7 (wb nit). DownloadConfirm shows the numbered name like Windows.
M8. Switch `page_security` to the shared lock function from W12 once it is on the branch; fix the macOS `webview_common/mod.rs:4-5` stale comment.

## Part D — docs, rules, QA (Windows worker, after Part W code)

- D-I1: Shift applies to terminal links only (Ctrl/Cmd+Shift+click); Markdown / PDF links follow "Open links in" — guide en/ja, README en/ja (all places the reviewer listed), invariants §18 Link Routing.
- D-I2: BROWSER-018 / 019 and LINK-015: drop PDF from the "same" clause; "a PDF link always asks".
- D-M1 MEV-038 reworded; D-M2 narrow BROWSER-033 (drop = flag on the real view) and BROWSER-019; D-M3 add a Windows unit test cert_error -> security Other and register it (or add the lock expectation to BROWSER-046); D-M4 exit codes and new messages in README / guide §11; D-M5 docs/architecture.md (event delivery per OS, IPC diagram with OpenUrl, noriba_viewer::web, url/psl), noriba-viewer role text in .agents/rules/architecture.md, docs/crate-structure.md, CLAUDE.md crate list line; D-M6 spec §5.2 / §5.14 document_seq wording (commit of a new document).
- Doc nits from both reviews (BROWSER-024 wording, §18 One Parser / Clear Browser Data "Windows:" prefix, §6/§7 hosting bullets with browser equivalents and show_in_folder ensure_com, guide §12.1 render process, add the "<domain> says" title to BROWSER-023).
- §18 Known Limits: add W18 (hung page not auto-reloaded), sec M8 (a page can reset its own per-document gates by reloading — by design).
- New QA rows / refs for every new test in Part W and Part M.

## Accepted (no change)
- sec M8 (per-document gates by design; documented), sec N3 (fails safe), sec N4 (a running download continues after close, like a normal browser), sec N8 (test seams in release builds: same pattern as the viewer; follow-up under #77 for a `test-seams` feature), wb duplicates nit (follow-up under #77), wb lenient deserializer nit (follow-up), wb CLAUDE.md "16 subsystems" (release time).

## Rules for both parts
TDD where a behaviour changes (red first); mutation-check each guard you add and report CAUGHT / NOT CAUGHT with a reason. English single-line commits ending " (#169)", English comments, no #[allow(dead_code)], ~1,000 lines per file. Never use git checkout / reset / rebase of pushed commits / stash in this shared checkout. WebView tests never run concurrently with another WebView run. Look at test results before committing. Never touch the user's running noriba.exe, real config / browser profile / Downloads.
