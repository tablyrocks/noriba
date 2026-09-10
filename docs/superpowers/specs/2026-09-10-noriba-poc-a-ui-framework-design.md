# noriba PoC-A: v0.3.0 multi-terminal workspace 向け UI framework 選定 設計書

> **⚠️ SUPERSEDED (2026-09-11):** 本 PoC は Phase 0 完了後に中止された。UI フレームワークは採用しない方針で確定。
>
> - **後継 spec:** [`2026-09-11-noriba-ui-architecture-decision.md`](2026-09-11-noriba-ui-architecture-decision.md) (単一 D2D + 自作ウィジェット層 + taffy)
> - **決定の formal record:** [`../../adr/0001-ui-framework-not-adopted.md`](../../adr/0001-ui-framework-not-adopted.md)
> - **Phase 0 findings (5 候補中 3 が MSRV ハード落選):** [`../spikes/2026-09-10-poc-a-phase0-matrix.md`](../spikes/2026-09-10-poc-a-phase0-matrix.md)
>
> 本 doc は歴史的経緯として残す。以降の記述 (Phase 1/2/3 の計画) は実行されない。

**作成日:** 2026-09-10
**対象バージョン:** v0.3.0 前段 spike (PoC-A)
**Status:** ~~Draft (brainstorming 完了、implementation plan 待ち)~~ → **SUPERSEDED (2026-09-11)**

**関連ドキュメント:**
- 上位 design doc: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)
- 先行 spike findings:
  - [`docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md`](../spikes/2026-09-10-poc-b-multi-conpty.md) — N 並行 ConPTY セッションが normal load で fps 影響なし
  - [`docs/superpowers/spikes/2026-09-10-poc-d-multi-session-window.md`](../spikes/2026-09-10-poc-d-multi-session-window.md) — 現構成で 2 pane multi-session の GO 判定
  - [`docs/superpowers/spikes/2026-09-10-poc-c-phase-a-zoom.md`](../spikes/2026-09-10-poc-c-phase-a-zoom.md) — SetTransform zoom による thumbnail が 0.5x floor で PARTIAL 判定

---

## 1. Goal

**v0.3.0 で導入する multi-terminal workspace を最も自然に実装できる Rust 製 UI framework を選定する。**

「最も自然」の判定は以下 2 軸で行う:

- **実装コスト** — 同じ target UI を実装するのに必要な LOC / 期間 / 学習コスト
- **副産物としての "terminal pane component" 実装形の妥当性** — v0.3+ で追加される tab / split / workspace 機能に耐える component 分解ができているか

副産物: 各 framework での "terminal pane component" の実装コスト / 形 / 抽象化が可視化され、v0.3.0 spec 執筆時の判断材料となる。

## 2. Non-goals

以下は本 PoC の**対象外**:

- **v0.3.0 の UI 全機能の実装** — target UI shape (§7) に限定した Vertical Slice のみ実装
- **本番品質の完成度** — spike 実装は throwaway、findings と学習が deliverable
- **Tier 2 候補 (GPUI / Xilem / Makepad / Dioxus) の評価** — MSRV / dep churn / doc の spike リスクが framework 選定の spike より重くなるため意図的に除外 (§5.2)
- **Web/webview 系候補 (Tauri 等) の評価** — HTML canvas での terminal 描画は入力レイテンシで確実に負けるため意図的に除外
- **クリップボード / DPI 変更 / スクロールバック perf** — framework 差が小さい前提で Vertical Slice の必須要件から外す
- **`noriba-render` を残した状態での framework 導入 (混在構成)** — 選定後の実装計画で判断する事項
- **選定結果に基づく実装 (v0.3.0 GUI 書き直し)** — PoC-A 完了後、v0.3.0 spec 執筆 → v0.3.0 plan → 実装の順で別プロセス

## 3. Background

### 3.1 v0.3.0 に向けた PoC 群の位置づけ

v0.3.0 は **multi-terminal workspace** (同一ウィンドウ内に複数のターミナルを配置、tab / split / thumbnail による navigation) を目指す。この意思決定を支えるため以下の 4 spike を実施:

| PoC | 問い | 結論 |
|---|---|---|
| PoC-B | N 並行 ConPTY セッションはリソース / perf 的に成立するか | ✅ GO (N=10 normal load で fps 影響なし) |
| PoC-D | 現構成で同一ウィンドウ内 multi-session が実装可能か | ✅ GO (prototype 成立、UI framework 変更前提ではない) |
| PoC-C Phase A | thumbnail 描画は現構成 (Direct2D + SetTransform) で成立するか | ⚠️ PARTIAL (0.5x floor、判読 required なら成立) |
| **PoC-A (本 spec)** | v0.3.0 実装で使う UI framework は何が適切か | ← 本 spike で答える |

PoC-B/D は「現構成でも v0.3.0 は成立する」と示した一方、PoC-C Phase A findings は「Bitmap cache による判読性向上を望むなら Slint / iced の GPU アクセラレータ利用の方が実装コスト低の可能性」を指摘しており、PoC-A で framework 比較すべき判断根拠を残している。

### 3.2 現状の "部品化" ギャップ (PoC-A を driving する要因)

`main` branch の GUI 層は **単一 Terminal / 単一 Session 前提の singleton 構造**であり、UI 部品としての "TerminalPane" 抽象は存在しない。具体的には:

- `Session` (`crates/noriba-gui/src/session.rs`) は data-only (pty + terminal buffer + cols/rows のみ、position / focus 未管理)
- `Renderer` (`crates/noriba-render/src/renderer.rs`) は **window 単位のシングルトン**、`Renderer::draw` は画面全体に 1 grid を描画
- `session.rs:16-17` の doc comment に "one window = one renderer, shared across future tabs" と明記されており、**タブ (時分割切替) は想定されているがペイン (同時配置) は完全に想定外**
- `App` は 1 renderer × 1 session の singleton (`app.rs`)
- `noriba-terminal` / `noriba-input` / `noriba-pty` / `noriba-config` は pure Rust で multi-instance 可能 (再利用可)

つまり **framework 移行 = UI 層 (`noriba-render` + `noriba-gui`) の書き直し**であり、その書き直しの際に "TerminalPane" component の抽象化が発生する。PoC-A はこの抽象化を **framework ごとに native な流儀で行った結果**を比較する。

事前に `main` で framework-agnostic な TerminalPane trait を切る選択肢もあるが、各 framework の component model 差 (Slint DSL element / egui immediate widget / iced Element) が大きく、中間解になる懸念があるため採用しない。詳細は §11。

## 4. High-level approach

**Hybrid Full: 3 phase 構造**で 5 候補を段階的に絞り込む。

```
Phase 0: Matrix (paper, 0.5 day)
  ├─ hard constraint filter (MSRV / Windows / IME doc / license)
  └─ 生存候補 → Phase 1

Phase 1: Smoke (0.5 day × 生存者)
  ├─ 最小動作確認 (window / 日本語描画 / IME 確定 / background repaint)
  └─ 生存候補 → Phase 2

Phase 2: Vertical Slice (2-4 day × 生存者)
  ├─ target UI shape (§7) を各 framework の native な流儀で実装
  ├─ 定量 / 定性 の計測
  └─ Phase 3 決定へ

Phase 3: 決定 + findings 集約 (1 day)
  └─ v0.3.0 spec 執筆に引き継ぐ
```

**総期間見積: 3-4 週** (Phase 2 生存者 3-4 候補前提)

## 5. Framework 候補

### 5.1 Tier 1 (本 spike の評価対象)

| # | 候補 | 描画 model | 描画 backend | Text | IME (Win) | License | 立ち位置 |
|---|---|---|---|---|---|---|---|
| 0 | 現構成 (Direct2D + DirectWrite + DirectComposition + Win32) | 自作 retained | D2D | DirectWrite | 実装済 (`WM_IME_*` 手書き) | 自由 | **baseline** |
| 1 | Slint | 宣言的 DSL (.slint) | Skia / femtoVG / SW | 独自 | あり (要検証) | GPL / 商用 dual | 宣言的レイアウト、workspace 系に強い |
| 2 | iced | Elm-like retained | wgpu | cosmic-text | あり | MIT | System76 Cosmic DE で production 運用 |
| 3 | egui + eframe | Immediate mode | wgpu / glow | epaint | あり (0.24+ 改善) | MIT / Apache | prototype 最速、PTY-driven repaint と相性◎ |
| 4 | winit + wgpu + glyphon | 自作 retained | wgpu | glyphon (cosmic-text) | winit の Ime API | MIT / Apache | 現構成の "GPU 版"、full control |

### 5.2 Tier 2 (意図的に除外)

| 候補 | 除外理由 |
|---|---|
| GPUI (Zed) | terminal 用途に理論上最適だが、Rust 1.80 MSRV 適合が未検証 / dep churn / doc 薄 / 3rd-party 利用実績少。framework 選定の spike ではなく GPUI 単体の feasibility spike になってしまう |
| Xilem (Linebender) | 0.x preview、Vello ベース、production 適用は 2026 中では厳しい判断 |
| Makepad | DSL + GPU 描画で技術的には有力だが、ドキュメント / コミュニティ / terminal 系実績が薄く spike リスクが高い |
| Dioxus (Desktop) | React-like で app UI 寄り、Blitz レンダラ移行中で text render 品質が未知 |

### 5.3 Tier 3 (アーキテクチャ理由で除外)

| 候補 | 除外理由 |
|---|---|
| Tauri (webview) | HTML canvas / DOM での terminal 描画は入力レイテンシと text render 品質で不利 |
| fltk-rs | GPU なし、IME 弱、DPI / ClearType 品質で DirectWrite に届かない |
| GTK / relm4 | Linux 前提、Windows は second-class |
| Druid | 開発停止 (Xilem へ移行) |
| Flutter (FFI) / Qt (cxx-qt) | Rust 単一言語方針と非親和、ビルドチェーン重い |

## 6. Phase 0: Matrix (paper analysis)

### 6.1 目的

Hard constraint に基づく早期落選判定を **コードを書く前に紙上で行う**ことで、Phase 1/2 の投資対象を絞る。

### 6.2 判定軸 (hard constraint)

| # | 軸 | Pass 条件 | 出典確認方法 |
|---|---|---|---|
| M1 | MSRV | Rust 1.80.0 で `cargo build` が通る (直近 stable release で確認) | crate `Cargo.toml` の `rust-version` / `edition`、CI badge |
| M2 | Windows target | Windows 10 22H2 / Windows 11 で公式サポート | crate README / examples の Windows 動作報告 |
| M3 | IME doc | Windows IME 抽象 (合成イベント / 位置設定) がドキュメント化されている | crate doc / API reference / GitHub issue |
| M4 | License | GPL / Apache / MIT / MPL のいずれか (noriba は OSS 予定、GPL 系も可) | crate `Cargo.toml` `license` |
| M5 | 生存 | 直近 6 ヶ月以内に commit があり、release がある | GitHub / crates.io |

### 6.3 判定表 (Phase 0 で埋める)

| 候補 | M1 MSRV | M2 Win | M3 IME | M4 License | M5 生存 | Phase 1 進出 |
|---|---|---|---|---|---|---|
| 0 現構成 | ✅ (自明) | ✅ | ✅ (実装済) | 自由 | ✅ | ✅ (baseline) |
| 1 Slint | ? | ? | ? | ? | ? | ? |
| 2 iced | ? | ? | ? | ? | ? | ? |
| 3 egui | ? | ? | ? | ? | ? | ? |
| 4 winit+wgpu | ? | ? | ? | ? | ? | ? |

### 6.4 Deliverable

`docs/superpowers/spikes/2026-09-1x-poc-a-phase0-matrix.md` に判定表と根拠を記録。Phase 1 進出候補を確定。

## 7. Phase 1: Smoke test (最小動作確認)

### 7.1 目的

Matrix を通過した候補で、noriba に必要な最小の描画 / 入力 / スレッド連携が **framework 側で実現可能か**を最小コスト (0.5 day / 候補) で確認する。

### 7.2 Smoke test 内容 (全候補共通)

各候補で以下の 4 点を実装:

1. **S1**: framework の window を開く (title = "noriba PoC-A smoke: `<candidate name>`")
2. **S2**: 中央に日本語 1 行「洋一郎」を DirectWrite 相当品質で描画 (font: Cascadia Mono + Yu Gothic / Meiryo fallback)
3. **S3**: 画面のどこか (TextField 等) で IME 入力「よういちろう」→「洋一郎」に確定できる。合成中の文字が入力ターゲット位置 (cursor 相当) に inline 表示される (OS 既定の合成ウィンドウが画面隅にポップアップする挙動は不可)
4. **S4**: background thread を 1 本立ち上げ、100ms 周期で counter++ しつつ画面を repaint できる (counter を表示)

### 7.3 判定

| 結果 | 意味 | Phase 2 進出 |
|---|---|---|
| PASS | S1-S4 全て動作 | ✅ |
| PARTIAL | S1-S2 は動作、S3 or S4 に難あり (workaround で対応可) | ⚠️ 判断 (findings に workaround 記録) |
| FAIL | S1-S2 も困難、または S3/S4 が根本的に framework 内で解決不能 | ❌ 落選 |

### 7.4 Deliverable

`docs/superpowers/spikes/2026-09-1x-poc-a-phase1-smoke.md` に各候補の PASS/PARTIAL/FAIL 判定、実装 branch へのリンク、workaround の findings を記録。

## 8. Phase 2: Vertical Slice (target UI shape 実装)

### 8.1 Target UI shape

**全 framework で "同じ target UI" を実装する**。実装抽象化は各 framework の native な流儀に任せる。

```
┌─────────────────┬─────────────────┐
│ Pane A (focus)  │ Pane B          │
│ PowerShell      │ WSL             │
│ ─────────────── │ ─────────────── │
│ > ls            │  bash-5.1$      │
│ file1  file2    │  building...    │  ← PTY 出力で live update
│ > 洋一郎 [IME]  │                 │
│                 │                 │
│         ┌─────┐ │         ┌─────┐ │
│         │0.5x │ │         │0.5x │ │  ← thumbnail (PoC-C 追試)
│         └─────┘ │         └─────┘ │
└─────────────────┴─────────────────┘
  ↑ focused = A     ↑ non-focused
  input → A         PTY 出力は続く
                    → repaint 発生
```

### 8.2 必須要件

| # | 要件 | 判定方法 |
|---|---|---|
| V1 | 2 pane vertical split (境界線あり) | 目視 + window resize で pane 幅が追従 |
| V2 | 各 pane は独立 Session (別 PTY / 別 grid / 別 scrollback) | Pane A で `ls`、Pane B で `pwd` が独立に動く |
| V3 | Ctrl+B → →/← で pane focus 切替 | focus 移動時に境界線の視覚 hint が変わる |
| V4 | 非 focus pane も PTY 出力で live repaint | Pane B で `for i in 1..10; sleep 0.5; echo $i` が focus 中でも進行 |
| V5 | IME は focus pane 内で inline 合成、位置は cursor cell 固定 | Pane A focus 中に「よういちろう」入力、cursor 位置に合成表示 |
| V6 | 各 pane 隅 (右下) に 0.5x thumbnail (自身の grid を縮小描画) | 目視、日本語判読可 (PoC-C 基準) |

### 8.3 実装ガイド (framework 共通)

各 framework 実装は以下の共通データ層を利用:

- `noriba-terminal::Terminal` — grid state、そのまま使う (multi-instance OK)
- `noriba-pty::WindowsPty` — PTY、そのまま使う (Session ごとに 1 個 spawn)
- `noriba-input::encode` — key event → bytes、そのまま使う
- `noriba-config::{FontConfig, ThemeConfig}` — 設定型、そのまま使う

各 framework 実装は以下を **framework native に書き直す**:

- window / event loop
- Renderer (grid → 画面 pixel)
- IME handling (合成イベント / 位置)
- 入力 dispatch (focus pane に routing)
- Pane component (composition の単位)
- Thumbnail (縮小描画)

`noriba-render` は本 spike の **非 baseline 候補では参考にしつつも直接依存しない** (Direct2D は Windows 特化、他 framework とは互換なし)。baseline 候補 (`spike/poc-a-baseline-d2d`) のみ `noriba-render` を継続利用し、multi-pane 対応の追加改修を行う。

### 8.4 成功判定 (計測項目)

各候補で以下を記録:

| 軸 | 記録内容 | 測定方法 |
|---|---|---|
| Q1 実装 LOC | pane component 相当の実装 LOC | `tokei` で crate 別 |
| Q2 build time | `cargo build --release` on cold cache | `cargo clean && time cargo build --release` |
| Q3 bin size | release binary size | `ls -l target/release/*.exe` |
| Q4 起動時間 | window 出現までの ms | 手動計測 (5 回平均) |
| Q5 frame time | 60fps アニメ (counter++) 中の平均 / p95 frame time | 各 framework の built-in profiler or `Instant::elapsed` in-app |
| Q6 memory | 起動直後 / 5 分後の working set | Task Manager 目視 (5 回平均) |
| Q7 IME 実装コスト | IME 関連の LOC + 得られる合成位置の正確さ | LOC は `git diff --stat`、正確さは目視 |
| Q8 Thumbnail 品質 | 0.5x での日本語判読 | PoC-C 基準の 3 段階 (READABLE / PARTIAL / UNREADABLE) |
| Q9 DX 主観 | build error の分かりやすさ / doc 品質 / community 反応速度 | ★1-5 の主観評価 + コメント |

### 8.5 Deliverable

- 各候補: `spike/poc-a-<framework>` branch に実装 commit
- `docs/superpowers/spikes/2026-09-1x-poc-a-phase2-<framework>.md` に candidate 単位の findings
- `docs/superpowers/spikes/2026-09-1x-poc-a-phase2-comparison.md` に全候補の Q1-Q9 比較表

## 9. Phase 3: 決定 + findings 集約

### 9.1 決定手順

1. Phase 2 comparison 表を再確認
2. **Weighted score** (下記重み) で候補を順位付け
3. 上位 1-2 候補について「v0.3.0 実装で採用した場合の 3 ヶ月 roadmap」を試算
4. 洋一郎さん最終判断 (PoC-A の deliverable 選定は洋一郎さんの権限)

### 9.2 Weighted score (spike の判定基準、洋一郎さんが調整可)

| 軸 | 重み | 理由 |
|---|---|---|
| Q1 LOC | 15% | 保守性の代理指標 |
| Q5 frame time | 20% | terminal UX の核 |
| Q6 memory | 5% | 現状 noriba は軽量、劇的差でなければ低優先 |
| Q7 IME | 25% | 洋一郎さん日常利用の核、v0.2.1 で最も苦しんだ点 |
| Q8 Thumbnail | 15% | v0.3.0 UX の要 |
| Q9 DX | 20% | v0.3+ での実装速度に効く |
| Q2/Q3/Q4 | (参考) | 決定には含めず findings 記録のみ |

### 9.3 Deliverable

- `docs/superpowers/spikes/2026-09-1x-poc-a-decision.md` に決定と根拠
- v0.3.0 spec 執筆へ引き継ぎ

## 10. Branch / commit 戦略

### 10.1 Branch naming (feedback memory: spike workflow に準拠)

```
main
  ├── spike/poc-a-phase0-matrix     (Phase 0 findings doc のみ)
  ├── spike/poc-a-phase1-smoke      (Phase 1 findings doc + 各候補 smoke code)
  ├── spike/poc-a-slint             (Phase 2 Slint 実装)
  ├── spike/poc-a-iced              (Phase 2 iced 実装)
  ├── spike/poc-a-egui              (Phase 2 egui 実装)
  ├── spike/poc-a-winit-wgpu        (Phase 2 winit+wgpu 実装)
  └── spike/poc-a-baseline-d2d      (Phase 2 現構成での multi-pane 実装)
```

Phase 1 の smoke code は 5 候補分を 1 branch に相乗り (workspace 別 crate) してもよい。Phase 2 は候補ごとに独立 branch。

### 10.2 Findings doc の main 反映

PoC-B/C/D と同じく、**実装 commit は spike branch に保管、findings doc のみ main に cherry-pick** する運用。実装 code は v0.3.0 実装時の参考として branch で reference する。

### 10.3 v0.3.0 実装への引き継ぎ

Phase 3 の決定に基づき、勝者 framework の Phase 2 実装を v0.3.0 実装の**参考実装**として扱う。v0.3.0 実装は spec 執筆 → plan → 実装のプロセスで新規に起こす (spike code の直接昇格はしない)。

## 11. Alternatives Considered

### 11.1 事前 refactor 案: framework-agnostic な TerminalPane trait を先に切る

**却下**。理由:

- 各 framework の component model が本質的に違う (Slint DSL element / egui immediate widget / iced Element `Message` 駆動 / winit+wgpu の自作 struct) ため、共通 trait が中間解になる懸念大
- 抽象化を先に固めると「現状の思考モデルに合う framework」を選ぶバイアスが発生し、PoC-A の目的 (framework 差を honest に見る) と衝突
- 先 refactor に 1-2 週投資しても選定 framework で書き直しになるため投資対効果が悪い

### 11.2 Full UI × 5 branch 案 (洋一郎さんの元アイデア)

**却下**。理由:

- 5 候補 × 数日〜1 週で総 4-8 週の spike になり、v0.3.0 実装期間そのものと変わらない
- Phase 0/1 で早期落選できる候補にも full UI 投資が必要でコスト過大
- Vertical Slice で hard 3 点 (multi-pane / IME / thumbnail) を押さえれば framework の天井は判断可能

Full UI 案の valuable な点 (統合摩擦の可視化、v0.3.0 実装の土台化) は **勝者 framework の Vertical Slice を v0.3.0 実装の参考実装として扱う** (§10.3) ことで一部代替。

### 11.3 Elimination Tournament 案

**部分採用**。Phase 0 Matrix + Phase 1 Smoke が Elimination の役割を担う。Phase 2 は生存者に集中投資。

### 11.4 Matrix only (paper decision) 案

**却下**。license / ecosystem / doc の paper score だけでは、noriba 固有の要件 (IME 品質 / thumbnail 描画 / PTY-driven repaint) が測れず信号が弱い。

### 11.5 Slint と egui だけの二極比較案

**却下**。宣言的 retained と immediate の対極だけを見ることで多様性は落ち、iced / winit+wgpu / 現構成 baseline の情報が失われる。5 候補は Phase 0/1 で機械的に絞れるため、候補数を先に絞る意義は薄い。

## 12. Open questions

- **OQ1**: Phase 2 で shell を実際に spawn するか、それとも FakePty で bytes を注入するか。→ 提案: **実 shell を spawn** (IME + 実 PTY 出力の相互作用まで見たいため)。ただし CI では FakePty のみ。
- **OQ2**: Font fallback の実装は各 framework native に任せるか、共通の fallback chain を持つか。→ 提案: **native に任せる** (framework の text lib 差を測ることも目的の一部)。
- **OQ3**: Phase 2 の thumbnail は各 pane の "自分自身" を縮小描画するか、"他 pane" を描画するか。→ 提案: **自分自身** (実装が最小、PoC-C 追試という目的に沿う)。他 pane 描画は v0.3.0 spec で判断。
- **OQ4**: `spike/poc-a-baseline-d2d` (現構成での multi-pane 実装) は本 spike に含めるか。→ 提案: **含める** (比較の baseline がないと framework 移行の "value" が測れないため)。

## 13. Success criteria (spike 完了条件)

PoC-A は以下を全て満たした時点で完了とする:

- [ ] Phase 0 Matrix 判定表が埋まっている (Tier 1 の 5 候補全て)
- [ ] Phase 1 Smoke で PASS / PARTIAL / FAIL 判定が全生存候補で確定
- [ ] Phase 2 Vertical Slice で 3 候補以上に Q1-Q9 の測定値がある
- [ ] Phase 3 で 1 候補が weighted score で最上位に決定されている (同点の場合は Q7 IME を tiebreaker)
- [ ] 決定 doc が `main` にマージされている
- [ ] 洋一郎さんの最終承認済み

## 14. Timeline 見積

| Phase | 期間 | 累積 |
|---|---|---|
| Phase 0 Matrix | 0.5 day | 0.5 day |
| Phase 1 Smoke × 5 candidates | 2.5 days | 3 days |
| Phase 2 Vertical Slice × 生存者 3-4 (推定) | 12-16 days | 15-19 days |
| Phase 3 決定 + findings doc | 1 day | 16-20 days |
| **合計** | **約 3-4 週** | |

Phase 2 が生存者 2 の場合は 1.5-2 週まで短縮、5 の場合は 5 週超に伸びる可能性あり。

## 15. Deliverables

PoC-A 完了時に main branch に存在するもの:

| # | Deliverable | 場所 |
|---|---|---|
| D1 | 本 spec doc | `docs/superpowers/specs/2026-09-10-noriba-poc-a-ui-framework-design.md` |
| D2 | Phase 0 Matrix findings | `docs/superpowers/spikes/2026-09-1x-poc-a-phase0-matrix.md` |
| D3 | Phase 1 Smoke findings | `docs/superpowers/spikes/2026-09-1x-poc-a-phase1-smoke.md` |
| D4 | Phase 2 candidate findings × N | `docs/superpowers/spikes/2026-09-1x-poc-a-phase2-<framework>.md` |
| D5 | Phase 2 comparison | `docs/superpowers/spikes/2026-09-1x-poc-a-phase2-comparison.md` |
| D6 | Phase 3 decision | `docs/superpowers/spikes/2026-09-1x-poc-a-decision.md` |

spike branch に残るもの (main には commit しない):

- 各候補の Phase 1 smoke code
- 各候補の Phase 2 vertical slice code
