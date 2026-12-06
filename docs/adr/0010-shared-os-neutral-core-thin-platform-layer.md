# ADR 0010: Split the code into a shared OS-neutral core and a thin OS layer (`Canvas` trait, shared `App` + `InputRouter`)

**Status:** Accepted
**Date:** 2026-09-26 (rendering, mac.1b; sharing of `App` and input came with mac.3 Rev.2 on 2026-09-28)
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** [ADR 0001](0001-ui-framework-not-adopted.md) (in part): of "the same Direct2D rendering path as the terminal" in its Decision, the part that says there is exactly one Direct2D path. There is still one rendering path; its target became a per-OS backend

## Context

When v0.5.0 started macOS support (mac.0 to mac.5), the code was tied to Windows.

- The rendering code in `noriba-gallery` and `noriba-gui` took an `ID2D1DeviceContext` as an argument (mac.1b §1.1).
- In v0.4.5 the Win32 APIs were hidden behind `platform/` and `Window` (v0.4.5 §3). Even so, input routing stayed locked inside the private `Runner` in the bin-side `main_windows.rs` (mac.3 §0 Rev.2).
- In the first version of mac.3, the Cocoa View re-implemented input handling on its own. As a result it bypassed the guards in `App`. The dead-session guard, DECCKM and `scroll_to_live` were missing, `insertText:` leaked to the shell while a modal TextField was shown, and the IME preedit overlay was not drawn (mac.3 §0 Rev.2 defect 2).
- The constraint was not to change the Windows rendering output by even 1 px (mac.1b §1.1).

## Decision

**The OS-neutral core (rendering code, `App`, input routing) is one shared copy for both OSes. The OS layer only translates OS events and services.**

- **Rendering**: `noriba-render` holds the immediate-mode `Canvas` trait (`&mut dyn Canvas`), `FontLoader`, and `RenderBackend` / `RenderFrame` (mac.1b D3 / D4). Direct2D and Metal / CoreText are backends behind it. `Canvas` methods do not return failures; the first error is returned from `end_frame` (D5). Tests use `RecordingCanvas`.
- **One `App`**: the backend is chosen by the type alias `PlatformBackend` (`D2dBackend` on Windows, `MetalBackend` on macOS; mac.3 D1 / D3). Construction is gathered in `App::from_parts`, and the per-OS constructors are thin wrappers that only create the backend, `Window` and `WakeFn` (D20).
- **Input**: the OS-neutral part of `Runner` is pulled out into `InputRouter` in `app/input/router.rs`, and both OSes drive `App` through the same path (D7, Yoichiro's ruling). The OS layer only translates into virtual keys (Win32 VK) + `MOD_*` and physical pixel coordinates. macOS has a pure-function kVK -> VK table (D13).
- **The macOS Cmd key**: `performKeyEquivalent:` hands it to the router first (`MOD_CMD`). The NSMenu shows the key equivalents, but it calls `App` only when an item is clicked (mac.4 Q10 option 1).
- **The OS-layer `Window`**: its public method signatures match on both OSes. No stubs that silently succeed (mac.3 D17).

## Alternatives considered

- **Display-list approach** (mac.1b D3 option B): immediate mode lets us replace the existing `ctx` argument almost mechanically, with the lowest regression risk. Testability matches a display list through `RecordingCanvas`. The virtual call cost is a few thousand calls per frame, which is negligible.
- **Generic backend (`Canvas<B>`)** (D3 option C): the type parameter would spread across all of gallery / gui.
- **Bottom-up migration (`D2dCanvas::wrap(&ctx)`)** (D15): a wrapped canvas cannot reach the font table, shadows or brush cache. There is also no way to get the ctx back from a `dyn Canvas` (adversarial review C1). So the migration went top-down with a temporary escape hatch, and every hatch was removed before merge.
- **`App<B>` generics / `Box<dyn RenderBackend>`** (mac.3 D3): generics would spread into `ModalOnComplete` and the tests. `dyn` is impossible because of the GAT `Frame<'_>`.
- **Re-implement input per OS** (first version of mac.3): as described in Context, guards went missing or were doubled (§0 Rev.2, D7).
- **A new intermediate representation `noriba-input::Key`** (proposed in the mac.3 row of roadmap §4; changed in D13): `dispatch_key_maybe_modal` / `key_to_shortcut` / `record_key_down` / `vk_to_key_event` are all written in terms of VK. Making VK the common language lets the existing tests be used as they are.
- **Make NSMenu the only entry point** (mac.4 Q10 option 2): the shortcut table would be doubled. Disabling during a modal would have to be rewritten in `validateMenuItem:`, which conflicts with the principle "the platform layer does not re-implement shortcuts". Option 3 (option 1 minus the key equivalents in the menu) was not taken because it is unnatural for a Mac app.

## Consequences

- **Good**: one fix works on both OSes. The Windows side needed only behavior-neutral moves, confirmed with pixel snapshots (tolerance 0) (mac.1b D2).
- **Relation to [ADR 0001](0001-ui-framework-not-adopted.md)**: no UI framework, hand-written widgets, `taffy` for layout, and one rendering path all still hold. Only "one Direct2D path" changed; now per-OS backends sit behind `Canvas`. Partial frames exist only on Metal ([ADR 0007](0007-render-on-demand-on-ui-thread.md)).
- **Building on both OSes became mandatory**: backend inherent methods such as `size()` / `dpi_scale()` / `set_dpi()` are not guaranteed by the trait. This is covered by compiling `App` with both `cargo check-win` and `cargo check-mac` (mac.3 §2.2 / D18, CLAUDE.md Directive 5). Promoting them to the trait is still in the Backlog; they are still inherent methods.
- **What "thin" means**: the OS layer is not small (WebView hosting, notifications, tray and so on). "Thin" means it holds no app decisions such as routing, modal focus traps or shortcut tables (`.agents/rules/architecture.md`, "Platform layers must never re-implement routing logic, modal focus traps, or shortcut tables").
- "`app/` is 100% OS-neutral" in v0.4.5 §3.2 is not literally true. `app/` still has `#[cfg(target_os)]` (for example, `HWND` used by the Windows constructor in `app/lifecycle/mod.rs`). Code that actually calls OS APIs lives in `platform/`.

## References

- [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) §3
- [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) §1.1, D2 / D3 / D4 / D5 / D11 / D15
- [`2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) §0 Rev.2, §2.2, D1 / D3 / D7 / D13 / D17 / D18 / D20
- [`2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md) §1.2 (Q10)
- [ADR 0001](0001-ui-framework-not-adopted.md), [ADR 0007](0007-render-on-demand-on-ui-thread.md)
- `.agents/rules/architecture.md` (Input routing, platform layers)
