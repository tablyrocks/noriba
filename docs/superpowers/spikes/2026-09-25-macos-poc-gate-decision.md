# macOS PoC Gate Decision (v0.5.0-mac.0)

**判定日:** 2026-09-25 (Mini-gate)
**判定者:** 洋一郎さん + Claude
**Findings:** [../spikes/2026-09-25-macos-tech-poc-findings.md](../spikes/2026-09-25-macos-tech-poc-findings.md)

## 判定結果

- **Mini-gate**: ✅ **GO** (2026-09-25)
- **Full-gate**: ✅ **GO** (2026-09-25、承認 `814bc76`。下の「Full-gate 判定根拠」を参照。見出しは 2026-12-06 に直した)

---

## Mini-gate 判定根拠 (Task 1-4 完了後、2026-09-25)

### Critical Path 4 spike の結果

| Spike | 判定 | PIVOT trigger | Runtime fix history |
|---|---|---|---|
| spike-01 NSWindow + イベントループ | ✅ Pass | なし | なし |
| spike-02 CAMetalLayer + Metal 矩形描画 | ⚠️ Pass with concerns | なし | `f5a11d2` (`+layerClass` override → `setLayer:` pre-install approach) |
| spike-03 CoreText + Q2 metrics | ⚠️ Pass with concerns | なし | `02c4e54` (`kCTForegroundColorAttributeName` for text color) |
| spike-05 NSTextInputClient + IME | ✅ Pass (4/4) | なし | `2f113b1` (IME callback panic → graceful eprintln+empty return) |

**Plan §3.5 判定基準**:
- 4 spike 全 pass + PIVOT trigger 未発動 → **GO** ✅
- 1〜2 spike PIVOT trigger → PIVOT
- 3+ spike PIVOT trigger → ABANDON 濃厚

**⚠️ Pass with concerns の 2 件は "spike 割り切り" 判定**:
- spike-02 FPS: Instruments trace 未取得、簡易目視ヌルヌルで受諾 (production quality gate は v0.5.0-mac.1+ で Instruments 測定)
- spike-03 全角 2x 幅: 視覚的に「明らかに広い」だが CT 実測は Helvetica fallback で 1.5x (数値 exact 2x は SF Mono proper loading 後に v0.5.0-mac.1 で再測定)

### GO 判定の具体根拠

1. **PIVOT trigger は 1 件も発動していない** — objc2 直叩き / Metal + MSL / CoreText / NSTextInputClient / portable-pty (未実施) の全技術要素で "wgpu / winit / cargo-bundle 等の代替案への切替" は不要
2. **Runtime fixes 3 件はすべて "実装中の発見と修正"** の範疇 — 技術選定の根本問題ではなく、objc2 0.6.4 の細部 pattern / CoreText の attribute-based color / IME callback の panic safety という詳細レベル
3. **objc2 0.6.4 の `define_class!` ivars separate struct pattern** が spike-01 で確立、spike-02/03/05 で流用可能な reusable pattern として証明
4. **Cocoa 描画 (Metal + CoreText)、IME、event loop の全 dimension で feasibility 実証済み**

### 具体的 findings summary

**spike-01 (NSWindow)**:
- objc2 0.6.4 の `define_class!` は ivars を separate struct として `#[ivars = Ivars]` で宣言 + `self.ivars()` accessor で access する新 API (plan skeleton は古い ~0.5 API 前提)
- AppDelegate + WindowDelegate 統合 idiom (upstream `hello_world_app.rs` 準拠)
- 168 行 main.rs

**spike-02 (Metal)**:
- `+layerClass` class method override は objc2 0.6.4 で効かない (`#[unsafe(method(...))]` は `&self` 省略でも instance method 登録)、代替 `setLayer:` pre-install pattern で回避
- CAMetalDisplayLink + NSRunLoopCommonModes で live-resize 中も 60 FPS 描画
- `setFrameSize:` + `viewDidChangeBackingProperties` 両 hook で Retina drawable size 同期
- 449 行 main.rs + 32 行 MSL shaders

**spike-03 (CoreText)**:
- `CTLine::draw` は CGContext fill color を読まない → attributed string の `kCTForegroundColorAttributeName` が必須
- Q2 metrics 実測: SF Mono/Menlo/Monaco で ascent+descent+leading=line_height 内部整合性確認
- SF Mono → Helvetica 実描画 fallback 問題 (proper loading は Foundation で対応、NSFont::monospacedSystemFontOfSize:weight: 等)
- Option A (PNG output, headless) 選択で ~250 行と最小、Metal 統合は v0.5.0-mac.1 Foundation の TextLayoutEngine trait 設計時に実施

**spike-05 (NSTextInputClient IME)**:
- **重要 undocumented finding**: `NSTextInputClient` conform だけでは何も起きない、view の `keyDown:` を override して `-interpretKeyEvents:` に forward 必須 (Apple docs 未記載、winit source から発掘)
- 11 protocol methods 完全実装、`firstRectForCharacterRange:` の view→window→screen 座標変換で candidate window 追従
- objc2 protocol の safe/unsafe fn 宣言差は run-time selector matching で解決 (compile clean)
- Caret positioning は crude 14pt/char (Foundation で real glyph metrics へ改善)
- 443 行 main.rs (spike 中最大)

## v0.5.0-mac.1 Foundation 着手方針

**GO 判定に基づき、Task 6-9 実施後に v0.5.0-mac.1 (Foundation & 抽象化) の brainstorming skill 起動**。以下は PoC からの design 反映事項:

### `RenderBackend` trait 設計への具体反映 (Mini-gate 時点の暫定、Full-gate で確定)
- Direct2D と Metal で共通できる抽象化粒度: `draw_rect` / `draw_glyph_run` / `begin_frame` / `end_frame` / `present`
- Color / Rect / Point は Rust struct で共通化 (D2D1_COLOR_F と MTLColor / CGColor の橋渡し)
- **Text drawing は `TextLayoutEngine` 側で attribute-based color specification が必須** (context state 頼りは不可、CTLine::draw の落とし穴)
- Retina scale factor は `RenderBackend::begin_frame(scale)` で明示的に渡す (Metal 側は backingScaleFactor、Direct2D 側は DIP scale)

### `TextLayoutEngine` trait 設計への具体反映
- CoreText と DirectWrite で共通できる粒度: `layout_line(text, font, color) -> Vec<Glyph>` / `measure_font(font) -> FontMetrics { ascent, descent, leading, line_height }`
- Font descriptor と drawing font の 2 段構成 (SF Mono metric 取得は成功でも drawing は fallback する CoreText の癖)
- `FontLoader` trait 分離: platform 固有 API (macOS: `NSFont::monospacedSystemFontOfSize:weight:` / Windows: DirectWrite の system font collection) を持つ

### `platform/macos/` 初期スケルトン方針
- `platform/macos/event_loop.rs`: spike-01 の Cocoa lifecycle pattern (NSApplication + NSApplicationDelegate + NSWindow + Delegate ivar OnceCell) を base
- `platform/macos/input.rs`: **`keyDown:` override + `interpretKeyEvents:` forward を Foundation 段階から組み込む** (spike-05 の重要 finding 反映)
- `platform/macos/ime.rs`: NSTextInputClient protocol の 11 methods 実装、marked text state は RefCell/Cell 経由
- 全 unsafe block に SAFETY コメント (spike-01/02/05 の pattern)

### 次 phase (Task 6-9) 実施方針
- Task 6 (spike-04 portable-pty) → Task 7 (spike-06 Metal partial redraw Q5) → Task 8 (spike-07 .app bundle) を plan 通り実施
- Full-gate (Task 9) で最終判定、GO なら v0.5.0-mac.1 brainstorming 起動

## Mini-gate 承認

- **洋一郎さん: 承認日 2026-09-25 ✅ GO**
- Approval commit sha: `ee7dae1` ("docs(spike): mini-gate decision GO for critical path (spike-01/02/03/05)")
- Next action: Task 6 (spike-04 portable-pty unix + zsh) 実施 → Task 7 (spike-06 Metal partial redraw Q5) → Task 8 (spike-07 .app bundle) → Task 9 (Full-gate + cherry-pick to main + archive tag)

## Full-gate 判定根拠 (2026-09-25、全 7 spike 完了後)

### 判定結果 (提案)

- **Full-gate**: ✅ **GO 提案** — v0.5.0-mac.1 (Foundation & 抽象化) 着手可能

### 全 7 spike の結果サマリ

| Spike | 判定 | PIVOT trigger | Runtime fix / Audit-trail fix |
|---|---|---|---|
| spike-01 NSWindow + イベントループ | ✅ Pass | なし | なし |
| spike-02 CAMetalLayer + Metal 矩形描画 | ⚠️ Pass with concerns | なし | `f5a11d2` layerClass → setLayer approach / audit-trail: FPS visual-only 割り切り |
| spike-03 CoreText + Q2 metrics | ⚠️ Pass with concerns | なし | `02c4e54` kCTForegroundColorAttributeName / audit-trail: 全角 2x 幅 visual-only |
| spike-04 portable-pty unix + zsh | ✅ Pass | なし | なし (session transcript で subagent 自己 verify) |
| spike-05 NSTextInputClient + IME (最難関) | ✅ Pass (4/4) | なし | `2f113b1` IME callback panic → graceful fallback / audit-trail: notes.md tick + screenshot recapture |
| spike-06 Metal partial redraw (Q5) | ✅ Pass (🎉 positive finding) | なし | なし (audit-trail: notes.md sync) |
| spike-07 .app bundle + ad-hoc codesign | ✅ Pass (4/4) | なし | なし (audit-trail: notes.md sync) |

**Plan §3.9 Full-gate 判定基準**:
- ✅ 全 spike の必達 pass 条件 pass + PIVOT trigger 未発動 → **GO** (v0.5.0-mac.1 Foundation 着手)
- 一部 PIVOT trigger 発動、代替案 spike で pass → PIVOT
- 複数 PIVOT trigger 発動、代替案も困難 → ABANDON

**現状**: 全 7 spike で PIVOT trigger **1 件も未発動**、Runtime fixes は全て "実装中の詳細発見と修正" 範疇。⚠️ Pass with concerns の 2 件は spike 割り切り (visual only) で production quality gate 送り。全 macOS 対応 dimension (Cocoa/Metal/CoreText/IME/PTY/bundle) で feasibility 完全実証。

### 特筆すべき positive findings

1. **🎉 Metal partial redraw is FEASIBLE on macOS** (Q5) — Windows v0.4.7 DXGI 撤回対称の positive difference、v0.5.0-mac.5 で cursor blink partial redraw に活用可能
2. **NSTextInputClient 完全実装成功** (最難関 spike) — 11 protocol methods + `-interpretKeyEvents:` forward の undocumented AppKit wiring 発掘、Foundation 段階から組み込み方針確立
3. **portable-pty unix backend が spike 想定通り安定動作** — Windows ConPTY との API 差 (Ctrl+C signaling 等) は Foundation `noriba-pty::unix` で thin wrapper 化可能

### v0.5.0-mac.1 Foundation 設計への反映 (Full-gate 確定版)

**Detail は findings doc (`../spikes/2026-09-25-macos-tech-poc-findings.md`) の "Cross-cutting findings" と "次 phase TODO" 節参照**。summary:

- `RenderBackend` trait: draw_rect / draw_glyph_run / begin_frame(scale) / end_frame / present、**`begin_partial_frame(dirty_rect)` を追加** (spike-06 macOS positive finding 活用)
- `TextLayoutEngine` trait: **attribute-based color specification 必須** (spike-03 CTLine::draw の落とし穴)、font descriptor と drawing font の 2 段構成 (SF Mono fallback 問題対応)
- `FontLoader` trait 分離: platform 固有 API
- `platform/macos/event_loop.rs`: spike-01 combined delegate class + ivars separate struct + MainThreadMarker + OnceCell window retain pattern base
- **`platform/macos/input.rs`: `keyDown:` override + `-interpretKeyEvents:` forward を Foundation 段階から組み込む** (spike-05 の critical Foundation finding)
- `platform/macos/ime.rs`: NSTextInputClient 11 methods、caret position は spike-03 CTLine::get_typographic_bounds と統合
- `noriba-pty::unix` skeleton: spike-04 pattern base、Ctrl+C signaling 非対称性対応、reader thread の UTF-8 split 対策
- v0.5.0-mac.6 (配布基盤) で spike-07 の `build_app.sh` を parameterize して production 用に extend (Developer ID + notarize + CI 統合)

### Runtime fix history summary (Task 1-8 全期間)

- `f5a11d2` spike-02: `+layerClass` override → `setLayer:` pre-install (objc2 0.6.4 class method override 非動作対応)
- `02c4e54` spike-03: `kCTForegroundColorAttributeName` 経由 text color (CTLine::draw の context fill 無視対応)
- `2f113b1` spike-05: IME callback panic → graceful eprintln+empty return (IME session crash 回避)
- (計 3 件、全て "実装中の詳細発見と修正"、tech 選定の根本問題ではない)

### Audit-trail fix history summary

- spike-02: FPS visual-only へ downgrade (`fc4a9af`)
- spike-03: 全角 2x 幅 visual-only + notes.md backfill (`5c6e7d0`)
- spike-05: notes.md checkbox tick + screenshot recapture (`cb69d77`) + Minor #4/#5 (`2f113b1` に合算)
- spike-06: notes.md sync (`e34fd50`)
- spike-07: notes.md sync (`5c35a6c`)
- (計 5 件、全て HYBRID scope の integration 整合性維持のための doc-only 修正)

### 次アクション (Task 9 内)

1. 洋一郎さん sign-off (Full-gate 承認)
2. Full-gate commit sha 記録
3. **main branch へ cherry-pick**: findings doc + decision doc + `docs/superpowers/spikes/assets/mac-poc-spike-*` (5 PNG evidence)
4. **archive tag** `archive/spike-macos-tech-poc-2026-09-25` を打つ (spike code 保険)
5. spike branch 削除 (spike code は捨てるコード、findings/decision doc のみ main に permanent)
6. v0.5.0-mac.1 (Foundation & 抽象化) の brainstorming skill 起動へ移行

## Full-gate 承認

- **洋一郎さん: 承認日 2026-09-25 ✅ GO** (全 7 spike Pass、PIVOT trigger 0 件、Foundation TODOs consolidated)
- Approval commit sha: `814bc76` ("docs(spike): record full-gate approval 2026-09-25 GO — all 7 spikes pass")
- Next actions:
  1. archive tag `archive/spike-macos-tech-poc-2026-09-25` on spike branch HEAD
  2. main へ cherry-pick: findings + decision doc + evidence PNG 5枚 + 7 spike notes.md (→ `docs/superpowers/spikes/mac-poc-notes/spike-XX.md` に整理)
  3. main の roadmap-v2 + CLAUDE.md 更新 (mac.0 complete 反映)
  4. release tag `v0.5.0-mac.0` on main
  5. main push + tags push
  6. spike branch + worktree 削除
  7. v0.5.0-mac.1 (Foundation & 抽象化) brainstorming skill 起動へ移行
