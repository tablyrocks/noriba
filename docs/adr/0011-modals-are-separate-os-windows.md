# ADR 0011: Modals are separate OS windows (an owned window on Windows, a sheet on macOS), created later, outside the `&mut App` borrow

**Status:** Accepted
**Date:** 2026-10-02
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** In the table of §3-6 of the [ADR 0001](0001-ui-framework-not-adopted.md) spec v2 [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md), the "in-app modal" row: "own overlay; not a separate HWND (the reasons in §1-1 and §1-2 apply as they are)" (in part; the rows that leave things to OS standard dialogs are unchanged)

## Context

Up to v0.4.18, modals (New / Rename / Delete Project, Close Terminal, Exit App, ShellPicker, Terminal Settings) were drawn inside the main window with a scrim, on the same Direct2D surface as the terminal (spec v2 §3-6).

Then came a plan to place child windows such as WebView2 in the file viewer. The parent's Direct2D drawing is behind child HWNDs, so modals and the scrim would be hidden under the WebView (the Airspace problem; [`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](../superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md) §1 / §2). The same thing happens with WKWebView on macOS ([`2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md) §1).

One reason spec v2 §3-6 rejected a separate HWND was that the IMM32 input context is per HWND, which would double the IME path (§1-2).

## Decision

**Modals are shown in an OS window separate from the main window: an owned window owned by the main window on Windows, and a sheet attached to the main window on macOS. `App` only declares them; the windows are created and destroyed later, after the `&mut App` borrow has ended.**

- **Windows (v0.4.19)**: an owned window with `WS_CAPTION | WS_SYSMENU`, with no scrim. While it is open, `EnableWindow(FALSE)` makes the OS block input to the owner (v0.4.19 §1, Q2).
- **macOS (v0.4.20)**: a sheet via `beginSheet:completionHandler:`, with a `ModalView` and a `MetalBackend` per sheet (v0.4.20 Q1 / Q2).
- **One input path**: the modal window does not interpret input itself. Input goes to `InputRouter` through the main `wnd_proc` (Windows) or the `TerminalView` path (macOS). So IME, focus trap and shortcuts are the same as with inline modals. The §1-2 concern, "doubled IME", does not happen (v0.4.19 §4.1, v0.4.20 §4.1).
- **Declare, then apply later**: `App::push_modal` / `pop_modal` only pass a list of `ModalSurfaceSpec` to `Window::set_modal_surfaces`. The actual creation and destruction happen in `modal::flush_all` after the outermost handler returns on Windows, and in `apply_sheets` on a separate turn of the main queue on macOS (v0.4.19 §3.2, v0.4.20 §3.2).
- **One loop**: no nested modal loop (v0.4.19 Q4).
- `App` stays the single owner of the modal state. The OS side holds only the display surface, and no Win32 / AppKit types go into `App`. If a window cannot be created, modals are drawn inline until the stack is empty (v0.4.19 §6.1, v0.4.20 §6.1).

## Alternatives considered

- **Keep drawing inside the window**: rejected. Modals would be hidden under WebView child windows or views (v0.4.19 §1). It is now kept only as the fallback when a window cannot be created.
- **Nested modal loop / `runModalForWindow:`**: rejected. It does not fit the "one loop" policy that ties the existing `run_event_loop` to `AppState.modal_stack` (v0.4.19 Q4, v0.4.20 Q1).
- **`NSPanel` on macOS**: rejected. It would match Windows visually, but AppKit has nothing like `EnableWindow(FALSE)`. We would have to build modal behavior ourselves: blocking the parent, the alert sound, keeping the window order (v0.4.20 Q1).
- **Reuse `TerminalView` on macOS with a role flag (option 2)**: rejected. Branches would spread through `view.rs` and push it over 1,000 lines (v0.4.20 Q2).
- **Share the Metal device and pipeline (option 3)**: rejected. The change to `noriba-render` is large. Measurement showed the time to open a sheet is almost all inside `beginSheet:` (median about 310 ms), while creating Metal takes about 1.4 ms (v0.4.20 Q2, §10 Q8).
- **Create synchronously inside the handler**: rejected. `CreateWindowExW` / `ShowWindow` / `DestroyWindow` and `beginSheet:` / `endSheet:` send notifications synchronously. So a re-entered `wnd_proc` / delegate would create two `&mut App` (undefined behavior; v0.4.19 §3.2 / §8, v0.4.20 §3.2). The whole-branch review found this in the v0.4.19 Rev.1 implementation, and Rev.2 fixed it (§8).

## Consequences

- **Good**: modals appear above the WebView of the viewer (v0.5.0) and the in-app browser (v0.6.0) as well ([ADR 0016](0016-viewer-shares-one-os-webview.md), [ADR 0018](0018-in-app-browser-separate-subsystem.md)). The OS takes care of the DWM shadow, moving by drag and blocking the parent.
- **More re-entrancy rules**: the rule that creation and destruction happen only in `modal::flush_all` at `dispatch_depth() == 0`, or in `Window::apply_sheets`, is written in `.agents/rules/invariants.md` §5. The same section covers the close order (re-enable the owner first, then `DestroyWindow`) and not treating activation moves between our own windows as focus changes.
- **Cost**: on Windows each modal creates its own D3D / D2D device (tens of ms per open; v0.4.19 §7). On both OSes the font loader is shared with the main window, so text shapes match the main window.
- The fade on open is gone. macOS sheets have no title bar and no close button (close with Esc / Cancel).
- The inline drawing path remains as the fallback when a window cannot be created, and for tests (`Window::headless`, `App::test_force_inline_modals`).

## References

- Windows: [`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](../superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md) §1 / §3.2 / §4.1 / §6.1 / §8
- macOS: [`2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md) §1.1 / §3.2 / §4.1 / §10
- Reversed decision: [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md) §3-6, [ADR 0001](0001-ui-framework-not-adopted.md)
- Rules: `.agents/rules/invariants.md` §5 (Modal Windows and Sheets)
