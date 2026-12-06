# ADR 0009: On macOS, use AppKit directly through objc2 and draw with Metal + CoreText (no winit / wgpu; Apple Silicon + macOS 14 or later)

**Status:** Accepted
**Date:** 2026-09-25
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The first design spec [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §3.1, "Windows-only native. Cross-platform support is explicitly out of scope for now". Also "single Direct2D rendering" in [ADR 0001](0001-ui-framework-not-adopted.md) (in part; the render abstraction is [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md))

## Context

noriba started as Windows-only (first design spec §1 / §3.1). macOS support entered the roadmap Backlog (§5.4) on 2026-09-17, and the overall design [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) was written on 2026-09-23. On 2026-09-25 it moved up into the mid-term plan, to be done in stages from `v0.5.0-mac.0` to `mac.6`.

The Windows build uses Direct2D / DirectWrite / IMM32 directly to get rendering performance, power efficiency, good-looking text and good Japanese input. To reach the same quality on macOS, we first had to decide which layers to use directly from the OS. The biggest unknown was whether `NSTextInputClient` gives full control over the IME.

So before deciding, we set a PoC (mac.0) as a decision gate. For 7 spikes (NSWindow, Metal, CoreText, portable-pty, NSTextInputClient, partial redraw, `.app`), we decided up front which outcome in which spike would make us switch to a fallback (mac.0 spec §5.3).

## Decision

**The macOS platform layer uses AppKit directly through `objc2`, draws with Metal, and renders text with CoreText. No cross-platform abstraction library is used. Targets are Apple Silicon (`aarch64-apple-darwin`) and macOS 14 or later.**

- **Windows and events**: handle `NSApplication` / `NSWindow` / `NSView` directly with `objc2` / `objc2-app-kit`. No winit (mac.0 spec §2 A3).
- **Rendering**: draw with Metal (`objc2-metal`) into an `NSView` + `CAMetalLayer`. No `MTKView` (macos-support §2.1).
- **Text**: use CoreText through the objc2 family (`objc2-core-text` / `objc2-core-foundation` / `objc2-core-graphics`) (mac.1b D14).
- **Targets**: Apple Silicon only. `LSMinimumSystemVersion` is 14.0 (macos-support §1.2 item 2, §2.2, §3.1, §6).
- **Gate result**: on 2026-09-25 both the Mini-gate and the Full-gate were GO. All 7 spikes passed and none of the fallback conditions were hit ([gate record](../superpowers/spikes/2026-09-25-macos-poc-gate-decision.md)).

## Alternatives considered

- **Put winit in between**: rejected. We need full control of `NSTextInputClient`. We want noriba's own event loop in the same shape as the Windows `wnd_proc`. Experience with using `windows-rs` directly carries over to `objc2` (mac.0 §2 A3, macos-support §5.1). It was kept as the fallback if spike-01 / spike-05 got stuck, but was not needed (§5.3).
- **Abstraction libraries such as wgpu / Skia, or `metal-rs`**: rejected. As with specializing in Direct2D / DirectWrite on Windows, the goal is to get the most out of the OS-optimized parts (macos-support §1.2 item 1). It was the fallback if spike-02 got stuck (§5.3), but was not needed.
- **`MTKView`**: rejected, to keep top-level control in our hands and keep freedom in implementing `NSTextInputClient` (macos-support §2.1).
- **The servo-family `core-text` crate**: rejected. It worked in the PoC (spike-03), but its ownership model for CF types does not match the objc2 0.6 family and `objc2-metal` brought in by mac.1a. Passing from `CGBitmapContext` to `MTLTexture` in the glyph atlas would need pointer conversions (mac.1b D14).
- **Intel Mac / Universal binary**: rejected, considering where future macOS support is heading, binary size, build time, and verification and maintenance cost (macos-support §1.2 item 2). To be reconsidered if 3 or more requests come in (§6).
- **`CVDisplayLink` (to also support macOS 13 and earlier)**: rejected. It was deprecated in macOS 14. We limit to macOS 14 or later and assume `CAMetalDisplayLink` (macos-support §2.2, §6).
- **A hand-written POSIX PTY (`nix` + `openpty`)**: this was the fallback for spike-04. It was not needed because the portable-pty Unix backend was stable (mac.0 §5.3).

## Consequences

- **Good**: the IME works with every IME as long as we follow the `NSTextInputClient` contract. spike-05 found wiring that Apple does not document, "nothing happens unless `keyDown:` passes the event to `-interpretKeyEvents:`", and it was built in from the start. With Metal, partial redraw turned out to be possible, and mac.5b used it.
- **Twice the per-OS code**: OS-specific code is confined to `crates/noriba-gui/src/platform/{windows,macos}/` and the per-OS backends of `noriba-render`. Both OSes are type-checked from either host with `cargo check-mac` / `cargo check-win` (`.agents/rules/cross-platform.md`). Rendering sits behind the OS-neutral `Canvas` trait ([ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md)).
- **The reason for macOS 14 or later changed**: the minimum version was set to 14 because of `CAMetalDisplayLink`. But in mac.5b ([`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) §1.3), `CAMetalDisplayLink` was moved to the Backlog, and ticks now come from the same stoppable thread as v0.4.7. `LSMinimumSystemVersion` is still 14.0 (`xtask/src/bundle/plist.rs`).
- "Make SF Mono the default" in the same macos-support spec was dropped, because SF Mono is not registered in the system. The default stays Menlo (mac.5b §1.3).
- "Windows-only" in the first design spec is now "Windows and macOS". On other OSes only the pure Rust crates build (`cross-platform.md`).

## References

- Overall macOS design: [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §1.2 / §2.1 / §2.2 / §5.1 / §6
- PoC design: [`2026-09-25-noriba-v0.5.0-mac.0-poc-design.md`](../superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md) §2 A3 / §5.3
- PoC results: [`2026-09-25-macos-tech-poc-findings.md`](../superpowers/spikes/2026-09-25-macos-tech-poc-findings.md), [`2026-09-25-macos-poc-gate-decision.md`](../superpowers/spikes/2026-09-25-macos-poc-gate-decision.md)
- Render abstraction: [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) D14
- Later change: [`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) §1.3
- roadmap: [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.4
