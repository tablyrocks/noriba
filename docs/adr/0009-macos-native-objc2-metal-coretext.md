# ADR 0009: macOS は objc2 で AppKit を直接使い、Metal + CoreText で描く (winit / wgpu は使わない。Apple Silicon + macOS 14 以上)

**Status:** Accepted
**Date:** 2026-09-25
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** 最初の設計書 [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §3.1 の「Windows 専用ネイティブ。クロスプラットフォーム対応は現段階では明示的に非スコープ」。あわせて [ADR 0001](0001-ui-framework-not-adopted.md) の「単一 Direct2D レンダリング」(一部。描画の抽象は [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md))

## Context

noriba は Windows 専用として始まった (最初の設計書 §1 / §3.1)。macOS 対応は 2026-09-17 に roadmap の Backlog (§5.4) に入り、2026-09-23 に全体設計 [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) が書かれた。2026-09-25 に中期の計画へ上がり、`v0.5.0-mac.0` から `mac.6` の段階で進めることになった。

Windows 版は Direct2D / DirectWrite / IMM32 を直接使って、描画の性能、省電力、文字の美しさ、日本語入力の質を出してきた。macOS でも同じ質を出すには、どの層を OS から直接使うかを先に決める必要があった。中でも `NSTextInputClient` で IME を完全に制御できるかが、最大の不確かさだった。

そこで、決める前に PoC (mac.0) を意思決定のゲートとして置いた。7 つの spike (NSWindow、Metal、CoreText、portable-pty、NSTextInputClient、部分再描画、`.app`) について、どの spike で何が起きたら代案に切り替えるかを先に決めた (mac.0 spec §5.3)。

## Decision

**macOS の platform 層は `objc2` で AppKit を直接使い、描画は Metal、文字は CoreText で行う。クロスプラットフォームの抽象ライブラリは使わない。対象は Apple Silicon (`aarch64-apple-darwin`) と macOS 14 以上**

- **ウィンドウとイベント**: `objc2` / `objc2-app-kit` で `NSApplication` / `NSWindow` / `NSView` を直接扱う。winit は使わない (mac.0 spec §2 A3)。
- **描画**: `NSView` + `CAMetalLayer` に Metal (`objc2-metal`) で描く。`MTKView` は使わない (macos-support §2.1)。
- **文字**: CoreText を objc2 系 (`objc2-core-text` / `objc2-core-foundation` / `objc2-core-graphics`) で使う (mac.1b D14)。
- **対象**: Apple Silicon だけ。`LSMinimumSystemVersion` は 14.0 (macos-support §1.2 の 2、§2.2、§3.1、§6)。
- **ゲートの結果**: 2026-09-25 に Mini-gate と Full-gate の両方が GO。7 つの spike がすべて通り、代案に切り替える条件は 1 つも当たらなかった ([gate の記録](../superpowers/spikes/2026-09-25-macos-poc-gate-decision.md))。

## Alternatives considered

- **winit を挟む**: 退けた。`NSTextInputClient` を完全に制御する必要がある。noriba 独自のイベントループを Windows の `wnd_proc` と同じ形で持ちたい。`windows-rs` を直接使う経験が `objc2` にもそのまま活きる (mac.0 §2 A3、macos-support §5.1)。spike-01 / spike-05 が詰まったときの代案として残したが、使わずに済んだ (§5.3)。
- **wgpu / Skia などの抽象ライブラリ、`metal-rs`**: 退けた。Windows で Direct2D / DirectWrite に特化したのと同じく、OS に最適化された部分の恩恵を最大にするため (macos-support §1.2 の 1)。spike-02 が詰まったときの代案 (§5.3) だったが、使わずに済んだ。
- **`MTKView`**: 退けた。トップレベルの制御を手元に置き、`NSTextInputClient` の実装の自由度を保つため (macos-support §2.1)。
- **servo 系の `core-text` クレート**: 退けた。PoC (spike-03) では動いたが、mac.1a で入れた objc2 0.6 系や `objc2-metal` と CF 型の所有権モデルがそろわない。glyph atlas で `CGBitmapContext` から `MTLTexture` へ渡すときにポインタの変換が要る (mac.1b D14)。
- **Intel Mac / Universal binary**: 退けた。将来の macOS のサポートの動き、バイナリの大きさ、ビルド時間、検証と保守のコストを考えた (macos-support §1.2 の 2)。要望が 3 件以上来たら考え直す (§6)。
- **`CVDisplayLink` (macOS 13 以前も支える)**: 退けた。macOS 14 で deprecated になった。macOS 14 以上に絞って `CAMetalDisplayLink` を前提にする (macos-support §2.2、§6)。
- **PTY を POSIX で自作する (`nix` + `openpty`)**: spike-04 の代案だった。portable-pty の Unix backend が安定していたので不要になった (mac.0 §5.3)。

## Consequences

- **良い点**: IME は `NSTextInputClient` の契約に従えばすべての IME で動く。spike-05 では「`keyDown:` で `-interpretKeyEvents:` に渡さないと何も起きない」という、Apple の文書にない配線が見つかり、最初から組み込んだ。Metal では部分再描画ができると分かり、mac.5b で使った。
- **OS ごとのコードが倍になる**: OS 依存のコードは `crates/noriba-gui/src/platform/{windows,macos}/` と `noriba-render` の OS ごとの backend に閉じ込める。両 OS とも、どちらのホストからでも `cargo check-mac` / `cargo check-win` で型検査する (`.agents/rules/cross-platform.md`)。描画は OS 共通の `Canvas` トレイトの向こうに置く ([ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md))。
- **macOS 14 以上の理由が変わった**: 最低バージョンを 14 にした理由は `CAMetalDisplayLink` だった。しかし mac.5b ([`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) §1.3) で `CAMetalDisplayLink` は Backlog に送られ、今は v0.4.7 と同じ止まるスレッドで tick を出している。`LSMinimumSystemVersion` は 14.0 のまま残っている (`xtask/src/bundle/plist.rs`)。
- 同じ macos-support spec の「SF Mono を既定にする」は、システムに SF Mono が登録されていないため取りやめた。既定は Menlo のまま (mac.5b §1.3)。
- 最初の設計書の「Windows 専用」は、今は「Windows と macOS」になった。それ以外の OS では pure Rust のクレートだけがビルドされる (`cross-platform.md`)。

## References

- macOS 全体設計: [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §1.2 / §2.1 / §2.2 / §5.1 / §6
- PoC の設計: [`2026-09-25-noriba-v0.5.0-mac.0-poc-design.md`](../superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md) §2 A3 / §5.3
- PoC の結果: [`2026-09-25-macos-tech-poc-findings.md`](../superpowers/spikes/2026-09-25-macos-tech-poc-findings.md)、[`2026-09-25-macos-poc-gate-decision.md`](../superpowers/spikes/2026-09-25-macos-poc-gate-decision.md)
- 描画の抽象: [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) D14
- 後の変更: [`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) §1.3
- roadmap: [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.4
