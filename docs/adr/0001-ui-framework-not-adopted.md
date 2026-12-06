# ADR 0001: Adopt no UI framework; build on a single Direct2D render path and our own widget layer

**Status:** Accepted (partly narrowed by [ADR 0009](0009-macos-native-objc2-metal-coretext.md) / 0010 / 0011 / 0016 / 0018; see "Later changes" below)
**Date:** 2026-09-11
**Deciders:** Yoichiro
**Consulted:** Claude Code (technical review + fork agent adversarial verification)
**Supersedes:** —

## Context

While we ran the UI framework selection PoC (PoC-A) for v0.3.0 (multi-terminal workspace), we found two structural constraints and one external condition:

1. **Airspace problem:** With HWND-based child window embedding, rounded corners, shadows and overlays on top of the terminal cannot be done (DComp interop makes it technically possible, but the total cost is higher than our own widget layer)
2. **Risk of a doubled IME path:** The current, mature IMM32 in-place composition (ATOK supported, `IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` supported) would collide inside the same HWND with the immature IMM32 implementation of the winit-based frameworks (shared by iced/egui/Slint)
3. **MSRV constraint:** In the PoC-A Phase 0 matrix findings, **3 of the 5 candidates (Slint / iced / egui) failed hard against the Rust 1.80.0 workspace pin**. The remaining winit+wgpu+glyphon passed only on the condition that wgpu/glyphon are pinned to their 2024 versions

The original PoC-A Phase 2 criteria ("can we build the layout", "can we build the widgets", "can we reproduce the look") did not include the two axes of airspace and the doubled IME path, so as they were they could not be used for this decision. Once those two axes are added, "adopt no framework" is the only candidate that passes.

## Decision

**Adopt no UI framework. Implement the chrome (sidebar, header, card row, dialogs and so on) ourselves on the same Direct2D render path as the terminal. Take layout alone from `taffy` (a hybrid of a retained tree + an immediate surface layer).**

PoC-A ends with this decision.

For the detailed architecture and implementation order, see spec v2:
- [`../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md)

## Consequences

### Positive consequences

- The airspace problem is avoided entirely (drawing into a single DC)
- The IME path stays single, so the mature IMM32 implementation + ATOK support keep working as they are
- We avoid the memory / startup penalty of WebView2 (binary of a few MB, startup in tens of ms, no extra runtime)
- It stays consistent with the product identity (lightweight native + quality of Japanese input)
- The cost of the TSF migration planned for v1.0.0 is kept low (because we lay down a widget-level IME abstraction now by extending `DispatchOp`)
- The existing `noriba-render` assets (Direct2D / DirectWrite / DirectComposition) stay in full use

### Negative consequences (accepted)

- Design iteration is much slower than with CSS -> we move to fixing the design first in Figma or similar
- Accessibility (UIA) must be implemented entirely by ourselves -> we leave a hole in the abstraction and handle it in a later phase
- Our own widgets cost an estimated 1500-3000 LOC
- If an unexpected standard component is needed, we decide case by case whether to build it
- The single DC + single swap chain "1 Present per WM_PAINT" pattern may conflict with high-frequency terminal output (YAGNI for now; if observed, move up to the AtlasEngine approach)

### Neutral effects

- The current IMM32 implementation (`composition.rs`, the WM_IME_* handlers in `window.rs`, `IMR_QUERYCHARPOSITION` / `IMR_DOCUMENTFEED`) is reused as is, with no rewrite
- The current `DispatchOp` enum + monomorphised `DispatchFn` pattern is also extended as is

## Alternatives considered

### Alternative 1: Slint 1.17.1

- **Verdict:** Rejected; failed hard in Phase 0 (M1 MSRV)
- **Reason:** `rust-version = "1.92"`, far from the workspace pin 1.80.0
- **Other axes:** Windows support: yes. License (GPL-3.0 family, acceptable under the noriba OSS policy): yes. Actively maintained: yes
- **Known bug:** UI freeze when switching to Microsoft Pinyin IME ([slint #8716](https://github.com/slint-ui/slint/issues/8716))
- **Why we would not adopt it even if the MSRV were relaxed:** the airspace + doubled IME problems still occur. The benefit of a declarative DSL does not help with the main complexity of this app (terminal render + PTY)

### Alternative 2: iced 0.14.0

- **Verdict:** Rejected; failed hard in Phase 0 (M1 MSRV)
- **Reason:** `rust-version = "1.88"` + `edition = "2024"`, a direct conflict with the CLAUDE.md policy that forbids edition2024 (the same judgment as not adopting clap because of `clap_lex`)
- **Other axes:** Windows Tier 1 support: yes. License MIT: yes. Preedit IME improvements in progress: yes (0.14.0 added variable text size for the preedit IME window)
- **Why we would not adopt it even if the MSRV were relaxed:** it shares winit's IMM32 implementation, so it inherits winit's known bugs (preedit position offset, [winit #3893](https://github.com/rust-windowing/winit/issues/3893)). There is no benefit in throwing away noriba's existing mature IMM32 assets

### Alternative 3: egui + eframe 0.36.2

- **Verdict:** Rejected; failed hard in Phase 0 (M1 MSRV)
- **Reason:** `rust-version = "1.95"` + `edition = "2024"` (the same reason as iced)
- **Other axes:** Windows support: yes. License MIT/Apache: yes. Very active (releases almost weekly)
- **Known bugs:** cannot switch IME on Windows 11 ([egui #2317](https://github.com/emilk/egui/issues/2317)), IME tracking issue still open ([egui #248](https://github.com/emilk/egui/issues/248))
- **Why we would not adopt it even if the MSRV were relaxed:** its immediate mode approach is shared with ours, but egui's linear placement layout is too weak for a Flexbox-like multi-pane workspace. If we only want the IM approach, taking taffy alone is enough

### Alternative 4: winit + wgpu + glyphon (our own GPU renderer)

- **Verdict:** Conditionally passed Phase 0 -> finally dropped by the policy decision
- **Phase 0 pass condition:** winit 0.30.13 has `rust-version = "1.70"` and passes M1 alone, but the latest wgpu (30.0.1, `rust-version 1.87`) does not; wgpu must be pinned back to the 2024 version v22.0.0 (`rust-version = "1.74"`)
- **Reasons for rejection:**
  - Technical debt of pinning wgpu/glyphon to their 2024 versions (we would not keep getting bug fixes, new features or security fixes)
  - Poor ROI of throwing away the existing Direct2D assets and the ability to refer to the Windows Terminal AtlasEngine implementation
  - winit IME APIs such as `Window::set_ime_allowed` are in transition, so preedit position calculation needs constant fixes
- **Future consideration:** if we observe cases where single DC drawing cannot keep 60fps, consider moving up not to winit but to the Windows Terminal AtlasEngine approach (waitable swap chain + dedicated render thread, keeping Direct2D) (see spec v2 §3-2, §6)

### Alternative 5: DComp interop (HWND-based chrome + composition swap chain terminal)

- **Verdict:** Technically possible, but the total cost is higher than our own widget layer
- **Technical feasibility (in favor):**
  - `IDCompositionDesktopDevice::CreateTargetForHwnd` + `CreateSurfaceFromHwnd` can composite a layered child window as a composition surface
  - WinUI 3 ContentIsland (Windows App SDK 2024-2025) can composite a D3D surface into a XAML tree
  - Chromium and Windows Terminal use `CreateSwapChainForComposition` in practice
  - The implementation itself is a few hundred lines
- **Reasons for rejection (total cost):**
  - The secondary complexity caused by interop (two drawing systems (chrome / terminal) + two input routing systems + two DPI systems + a split A11y tree) stays as an ongoing maintenance cost
  - On the framework chrome side, the same doubled IME problem as Alternatives 1-3 remains (DComp does not solve it)
  - The wording "impossible" in Yoichiro's first draft §1-1 was downgraded to "not worth it" to reflect this alternative (see spec v2 §1-1)

### Alternative 6: WebView2 (Tauri / Wry)

- **Verdict:** Rejected; directly contradicts the product's value (lightweight native)
- **Reason:** more processes, RAM +100-200MB, startup delay, an IPC design is needed
- **Terminal drawing on an HTML canvas:** cannot reach DirectWrite in input latency and text render quality
- **Speed of implementing the design:** overwhelmingly better, and this is its only merit. But it does not fit noriba's positioning ("light, fast, native" against competitors such as Warp)

### Alternative 7: Current setup (D2D + Win32) — baseline (adopted)

- **Verdict:** Adopted
- **Assets we already have:**
  - Direct2D / DirectWrite / DirectComposition renderer (`crates/noriba-render`)
  - IMM32 in-place composition (`composition.rs` + `window.rs`, ATOK supported, `IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` implemented)
  - PTY management (`noriba-pty`) + terminal state (`noriba-terminal`) + input encoding (`noriba-input`)
  - A safe dispatch pattern with the `DispatchOp` enum + monomorphised `DispatchFn`
  - `SetTimer` silent failure workaround (`WM_NORIBA_BLINK`, a dedicated thread + a PostMessage detour, `window.rs:154-158`)
- **What needs to be extended:** the widget layer (estimated 1500-3000 LOC) + taffy layout integration + focus / event routing + an animation tick thread + a panic hook

## Corrections applied to draft v1

To Yoichiro's first draft (2026-09-11), the technical review by Claude Code applied the following 5 corrections. The corrections are backed by an adversarial cross-check from an independent fork agent + a check against the existing noriba code.

### 1. §1-1 airspace wording: "impossible" -> "not worth it"

- **Draft wording:** "a structural constraint that ingenuity cannot solve", "impossible"
- **Correction:** acknowledge that DComp interop (Alternative 5) exists, and state that it is rejected on a total cost comparison
- **Basis:** `IDCompositionDesktopDevice::CreateTargetForHwnd` + WinUI 3 ContentIsland + implementations in Chromium / Windows Terminal exist
- **Effect:** the decision is not reversed, but the ADR becomes technically sounder, and a future review can rest on the correct basis

### 2. §1-2 IME basis replaced: "own TSF" -> "shared winit IMM32 + immature"

- **Draft wording:** "egui / iced / Slint family -> each framework's own IME implementation"
- **Fact (fork verify):** iced / egui / Slint share winit's IMM32 implementation (`WindowEvent::Ime`, IMM32-based). It is not their own TSF
- **Correction:** replace the basis with the contrast between "the known bugs and immaturity of winit IMM32" and "the maturity of the existing noriba IMM32 implementation (`IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` + ATOK `《...》` hint support)"
- **Basis issues:** [winit #3893](https://github.com/rust-windowing/winit/issues/3893), [slint #1644](https://github.com/slint-ui/slint/issues/1644), [egui #248](https://github.com/emilk/egui/issues/248), [egui #2317](https://github.com/emilk/egui/issues/2317), [slint #8716](https://github.com/slint-ui/slint/issues/8716)

### 3. §3-2 animation driver: SetTimer -> PostMessage detour

- **Draft wording:** drive animation with `SetTimer(hwnd, ANIM_TIMER, 16, None)`
- **Existing noriba code:** the `WM_NORIBA_BLINK` doc comment in `crates/noriba-gui/src/window.rs:154-158` records that `SetTimer` fails silently, so a PostMessage detour is used
- **Correction:** the animation tick also uses the same "dedicated thread + `PostMessageW(hwnd, WM_NORIBA_ANIM_TICK)`" pattern as the existing blink tick
- **Additional verification (fork):** the effective precision of the system timer (`USER_TIMER_MINIMUM = 10ms`, 15.6ms steps by default) is not enough for 60fps animation; unless `timeBeginPeriod(1)` is called, a 16ms target misses
- **Future path to move up:** if a conflict between a single swap chain + high-frequency terminal output is observed, move to the Windows Terminal AtlasEngine approach (waitable swap chain + dedicated render thread + `Present(1, 0)`) (spec v2 §6)

### 4. §3-4 code size estimate: 200-300 lines -> 1500-3000 lines

- **Draft wording:** "the core is expected to be about 200-300 lines", and in §6 "reconsider if it exceeds 1000 lines"
- **Facts (fork verify):**
  - taffy's API fundamentally assumes a retained tree (`LayoutPartialTree` / `CacheTree`); integrating it with IM needs a diff/rebuild layer
  - The integration patterns of Blitz (Dioxus) / Bevy UI are also a hybrid of a retained substrate + an IM surface layer
  - Including focus management, keyboard navigation, hit testing, text selection, drag&drop, hover/active state, a theme adapter and A11y hooks, 200-300 lines is impossible
- **Correction:** raise the code size estimate to 1500-3000 lines, and change the reconsideration line in §6 from 1000 -> 6000 lines
- **Breakdown:** see the breakdown table in spec v2 §3-4

### 5. §1-3 widget inventory: 9 kinds -> 15-18 kinds

- **Draft wording:** a table of 9 components
- **Missed (fork verify):** tab bar (noriba product core!) / split pane splitter / context menu / tooltip / the modal overlay itself / drag ghost / toast / kinetic list / breadcrumb
- **Correction:** extend the widget table to 15-18 components and re-evaluate
- **Effect on the conclusion:** the larger number of components changes the numbers behind "lightweight", but still:
  - Many components can be built by reusing common primitives
  - The standard complexity of forms (validation, date pickers, rich text editors, OS-integrated drag&drop) is not needed
  - Many components would need rewriting in our own style even with a framework (tab bar, splitter, context menu)
- The conclusion (adopt no framework) holds

### Additional minor points (reflected in spec v2)

- **§3-5 TextInputTarget API:** the draft's `Option<&mut dyn TextInputTarget>` conflicts with the Rust borrow checker (it competes with borrows of other parts of App while walking the widget tree in IM). Changed to an indirection through widget_id + event queue, by extending the existing `DispatchOp` enum
- **§3-6 modal compositing order:** even if an OS dialog opens on top during the open/close animation of an in-app modal (scrim), it is a separate HWND, so DWM composites it in front (the order itself is fine). For background blur we settle for the scrim only
- **§3-7 `ID2D1SvgDocument`:** available on Windows 10 1703+, but SVG 1.1 filters and complex animation are not supported (fine for icons)
- **§5 implementation order:** make the taffy retained substrate an explicit step, and also make the panic hook + animation tick thread explicit steps

## Later changes (added 2026-12-06, Issue #349)

Three points still hold: "use no UI framework", "build the chrome and widgets ourselves" and "layout is `taffy`" (`noriba-gallery`, `crates/noriba-gui/src/widget_tree/`). The following 3 points were narrowed or reversed by later decisions.

- **"A single Direct2D render path"**: with macOS support, drawing now sits behind the OS-neutral `Canvas` / `FontLoader` / `RenderBackend` traits of `noriba-render`; Windows draws with Direct2D and macOS with Metal + CoreText. The principle "draw the chrome and the terminal with one renderer of our own per OS" remains ([ADR 0009](0009-macos-native-objc2-metal-coretext.md), [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md)).
- **"In-app modals are our own overlay, not a separate HWND" (spec v2 §3-6)**: in v0.4.19 / v0.4.20, modals became separate OS windows (an owned window on Windows, a sheet on macOS). Drawing inside the window is only the fallback when one cannot be created ([ADR 0011](0011-modals-are-separate-os-windows.md)).
- **Alternative 6 "WebView2 rejected"**: it is still not used for the chrome and the terminal, but the file viewer (v0.5.0) and the in-app browser (v0.6.0) use WebView2 / WKWebView. The memory (about 195 MB for WebView2 on Windows, about 62 MB for WKWebView) was accepted by creating it only when the viewer opens ([ADR 0016](0016-viewer-shares-one-os-webview.md), [ADR 0018](0018-in-app-browser-separate-subsystem.md)).

## References

- **Spec covered by this ADR:** [`../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md)
- **Superseded PoC-A spec:** [`../superpowers/specs/2026-09-10-noriba-poc-a-ui-framework-design.md`](../superpowers/specs/2026-09-10-noriba-poc-a-ui-framework-design.md)
- **Phase 0 findings (MSRV evaluation of 5 candidates):** [`../superpowers/spikes/2026-09-10-poc-a-phase0-matrix.md`](../superpowers/spikes/2026-09-10-poc-a-phase0-matrix.md)
- **Parent design doc:** [`../superpowers/specs/2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md)
- **Existing IMM32 implementation:** `crates/noriba-gui/src/composition.rs`, `crates/noriba-gui/src/window.rs:811-919`
- **Existing SetTimer workaround:** `crates/noriba-gui/src/window.rs:154-158` (`WM_NORIBA_BLINK` doc comment)
- **Existing WakeFn pattern:** `crates/noriba-gui/src/app.rs:296-305`, `crates/noriba-gui/src/window.rs:151-158`
- **Existing DispatchOp:** `crates/noriba-gui/src/window.rs:387-426`

### External references

- **taffy:** [github.com/DioxusLabs/taffy](https://github.com/DioxusLabs/taffy)
- **Windows Terminal AtlasEngine:** [github.com/microsoft/terminal](https://github.com/microsoft/terminal) (`src/renderer/atlas/`)
- **IDCompositionDesktopDevice::CreateTargetForHwnd:** [Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondesktopdevice-createtargetforhwnd)
- **WinUI 3 ContentIsland:** [Microsoft Learn](https://learn.microsoft.com/en-us/windows/apps/develop/composition/content-island)
- **High-Performance Window Layering (Kenny Kerr, MSDN 2014):** [Microsoft Learn](https://learn.microsoft.com/en-us/archive/msdn-magazine/2014/june/windows-with-c-high-performance-window-layering-using-the-windows-composition-engine)
