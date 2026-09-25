# macOS Technology PoC (v0.5.0-mac.0) Findings

**実施日:** 2026-09-25 〜 (実施中)
**環境:** macOS 26.3.1 (Apple Silicon)、Rust 1.98.1
**Spec:** [../specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md](../specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md)
**Decision:** [../decisions/2026-09-25-macos-poc-gate-decision.md](../decisions/2026-09-25-macos-poc-gate-decision.md) (Task 5 / Task 9 で作成)

## Executive Summary
- Mini-gate 判定: ⏳ 未実施 (Task 5)
- Full-gate 判定: ⏳ 未実施 (Task 9)
- 主要な学び (3 個): TBD (全 spike 完了後)
- Phase 1 (mac.1) 設計への反映事項: TBD (全 spike 完了後)

---

## spike-01: NSWindow + イベントループ

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | 800×600 window 表示 | ✅ | "spike-01 NSWindow" タイトル、center 配置、resize 可能 |
| 2 | close ボタンで NSApp.terminate: | ✅ | `windowWillClose:` 経由で `NSApplication::terminate(None)` 発火、プロセス終了 |
| 3 | resize event 受信 | ✅ | `[spike-01] windowDidResize: {w}x{h}` console 出力 |

### 学習 target findings
- **objc2 boilerplate 量**: 168 行 (main.rs 全体、うち 39 行 = API adaptation 説明コメント、96 行 = 実 code)
- **crate versions (実測 2026-09-25)**: objc2 = **0.6.4** (plan skeleton は ~0.5 前提だった)、objc2-foundation = 0.3.2、objc2-app-kit = 0.3.2
- **main thread 制約**: `MainThreadMarker::new().expect(...)` を `main` 冒頭で取得、以降のすべての Cocoa 呼び出しに渡す。`AllocAnyThread` / `MainThreadOnly` トレイトで型システムレベル制約
- **Retain lifecycle**: window は delegate の ivar (`OnceCell<Retained<NSWindow>>`) で保持。plan の `Box::leak` パターンより安全、正しい lifetime 管理

### objc2 0.6.4 の `define_class!` API 適応 (重要 finding)
- **plan skeleton の記法** (inline struct fields with delegate protocol traits) は **objc2 0.6.4 では compile 通らない** (`no rules expected \`{\`` エラー)
- **正しい 0.6.4 契約**: ivars を **separate struct** として宣言、`#[ivars = IvarsStruct]` attribute で参照、class struct 自体は semicolon-terminated (`struct Delegate;`)、ivar アクセスは `self.ivars()` 経由
- 判読元: crate 同梱の `~/.cargo/registry/src/.../objc2-0.6.4/src/macros/define_class.rs` bundled doc-example (GitHub main-branch examples も古い記法だった)
- **v0.5.0-mac.1 Foundation 設計への示唆**: objc2 の API 変遷は速い、docs.rs / crates.io release notes を crate-bundled example と cross-check する運用が必要

### AppDelegate + WindowDelegate 統合の判断 (設計判断)
- plan では 2 class (`AppDelegate` + `WindowDelegate`) だったが、**1 combined class に統合**
- 根拠: objc2 upstream の `hello_world_app.rs` example が同 idiom、シンプル、Rust 側の retain 関係が明確
- **spike-02/03/05 への影響**: 各 spike は独自 delegate 要求 (Metal draw / CoreText / NSTextInputClient) — 統合/split どちらでも良い、統合の方がシンプル
- **v0.5.0-mac.1 での方針**: production 用の delegate 設計は要件次第で split も可能、spike は upstream idiom 準拠で進める

### その他の細部
- `.gitignore` を spike-01-nswindow/ に追加 (parent repo `/target` rule が nested crate に届かないため、plan brief 外だが必須)
- `Cargo.toml` に empty `[workspace]` table 追加 (parent noriba workspace への吸収防止)
- 不要 `unsafe {}` block を clippy 指摘に従い削除 (`app.terminate(None)` / `window.setDelegate(...)` は 0.6.4 で non-unsafe)
- `.unwrap()` 完全排除、全て `.expect("<meaningful message>")` 使用
- English comments only 遵守

### PIVOT trigger 発動状況
- **なし** (0.5→0.6.4 の API 適応は 1 パスで解決、winit fallback 不要)

### Evidence
![spike-01 window](assets/mac-poc-spike-01-window.png)

### 判定
- ✅ **Pass** (必達 pass 条件 3 個全部満たす、PIVOT trigger 未発動、build 完全 clean)

## spike-02: CAMetalLayer + Metal 矩形描画

⏳ 未実施 (Task 2)

## spike-03: CoreText グリフ描画

⏳ 未実施 (Task 3)

## spike-04: portable-pty unix backend + zsh 対話

⏳ 未実施 (Task 6)

## spike-05: NSTextInputClient + IME

⏳ 未実施 (Task 4)

## spike-06: Metal partial redraw (Q5 検証)

⏳ 未実施 (Task 7)

## spike-07: .app bundle + ad-hoc codesign

⏳ 未実施 (Task 8)

---

## Cross-cutting findings (spike 横断)

TBD (全 spike 完了後、Task 9 で埋める)

## 次 phase (mac.1 Foundation) への TODO

TBD (Task 9 で埋める)
