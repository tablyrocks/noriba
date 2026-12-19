# Manual QA — Grid Render Performance Optimization

参照: [grid render 性能最適化 設計書](../../superpowers/specs/2026-09-16-noriba-render-perf-design.md) (以下「spec」)、
[grid render 性能最適化 実装計画](../../superpowers/plans/2026-09-16-noriba-render-perf.md) (以下「plan」)。

Branch: `feature/perf-grid-render` / QA を実施した working tree の parent commit: `a0c4c47` / 本 QA doc 自体は `35f935b` で commit / 作成日: 2026-09-16 / QA 実施日: 2026-09-16

v0.3.2 の上に載せる non-feature な性能改善パッチの QA。可視プロダクト仕様は v0.3.2
と同一 (spec §1)。本 doc は plan Task 4 の 5 sections を実測することで、`GridPainter`
背景描画の RLE-span 化 (Task 1) と `TextEngine::draw_char/draw_cluster` のスタック
UTF-16 化 (Task 2) が実運用で退行を起こしていないこと、および最大化ウィンドウでの
入力遅延・スクロール停滞が体感で解消されていることを確認する。

差分プロファイル (grid_golden.rs 実測): pre-optimization hash `e615ab8786713cd6` →
post-optimization hash `9a272229094168dd`、変化チャンネル 2,657/614,400 (0.43%)、
最大デルタ 1/255、変化ピクセルはセル境界行に局在 (spec §4.2)。この差分は
Task 1 で意図的に解消したサブピクセル・シームの結果であり、リグレッションではない。

対象コマンド:

```powershell
cargo run -p noriba-gui        # PS5 (default shell)
cargo run -p noriba-gallery    # 13 composed widgets showcase
```

---

## 1. 最大化ウィンドウでの応答性 (plan Task 4 Step 1)

**手順:** `cargo run -p noriba-gui` で起動 → ウィンドウを最大化 → 高速タイピングで
入力遅延の有無を体感確認。

| Check | Pass/Fail | Notes |
|---|---|---|
| カーソルが打鍵に即座に追随する (体感遅延ゼロ) | [x] | |
| 文字表示がもっさりせずリアルタイム | [x] | |
| BackSpace 連打で文字消去に遅延がない | [x] | |
| キー長押しでのリピート出力に停滞がない | [x] | |

- **観測: 洋一郎さんによる報告 = pass**

---

## 2. 高頻度ターミナル出力 (plan Task 4 Step 2)

**手順:** 最大化状態のターミナル内で `Get-ChildItem -Recurse C:\Windows\System32 -ErrorAction SilentlyContinue`
を走らせ、スクロール停滞やフレーム落ちの有無を確認。

| Check | Pass/Fail | Notes |
|---|---|---|
| スクロールがカクつかず滑らか | [x] | |
| 途中でフリーズしない | [x] | |
| 出力途中でも入力受付が生きている (Ctrl+C で停止できる) | [x] | |

- **観測: 洋一郎さんによる報告 = pass**

---

## 3. 日本語 IME インライン変換 (plan Task 4 Step 3)

**手順:** 最大化状態のターミナル内で ATOK / MS-IME に切替 → `henkankouho` をタイプ
→ Space で変換 → preedit overlay / target highlight / 候補ウィンドウ位置を確認
(spec §3.2 の `draw_cluster` スタックバッファ化が cluster 描画パス上にあるため、
IME preedit の cluster 描画に退行が出ていないか特に注視)。

| Check | Pass/Fail | Notes |
|---|---|---|
| preedit の下線が正しい caret 位置に表示される | [x] | |
| 変換対象文節の強調ハイライトが正確 | [x] | |
| 候補ウィンドウが caret 近傍に出る | [x] | |
| 変換確定後の文字表示に欠けやズレなし | [x] | |

- **観測: 洋一郎さんによる報告 = pass**

---

## 4. PreviewCarousel サムネイル (plan Task 4 Step 4)

**手順:** サイドバー内のプロジェクトを選択 → `+ PS5` または `+ WSL` ピルで
追加ターミナル 2 つを spawn → カルーセル 3 枚状態で active card 切替。
spec §3.3 に記載の通り、PreviewCard 内の `ScaledTerminalRenderer` も
GridPainter を経由するため、縮小トランスフォーム下でも背景 span 化と
テキストスタックエンコーディングが正しく動作しているか確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| 各 PreviewCard が縮小ミニ・ターミナル表示になっている | [x] | |
| アクティブ card のハイライト (border / gradient) が明瞭 | [x] | |
| card 切替時のトランジションが滑らか | [x] | |
| 3 枚同時 spawn 状態でも入力応答性が Step 1 と同等 | [x] | |

- **観測: 洋一郎さんによる報告 = pass**

---

## 5. Widget showcase 監査 (plan Task 4 Step 5)

**手順:** `cargo run -p noriba-gallery` で 13 個の合成 widget を一括描画し、
どれかが真っ白 / クラッシュ / 明らかな描画欠損を起こしていないかを確認する。
gallery は grid painter を直接使わないため perf の直接的影響はほぼないが、
共用の `RoundedRect` / `Text` / `Icon` primitives が draw_char / draw_cluster を
呼ぶ経路に退行がないかの回帰確認として位置づける。

| Check | Pass/Fail | Notes |
|---|---|---|
| 13 個の合成 widget が全部見える | [x] | |
| 真っ白 / クラッシュした widget がない | [x] | |
| hover / active 状態が期待通り反応する | [x] | |

- **観測: 洋一郎さんによる報告 = pass**

---

## Perf QA completion checklist

- [x] All 5 sections green (plan Task 4 Step 1-5)
- [x] `cargo test --workspace` green (plan Task 3 Step 1)
- [x] `cargo fmt --all --check` green, `cargo clippy --workspace --all-targets -- -D warnings` green (plan Task 3 Step 2)
- [x] `grid_golden.rs` hash `9a272229094168dd` に一致 (plan Task 3 Step 3、spec §5.1)
- [x] pre/post PPM 差分プロファイル (≤ 1/255 delta, ≤ 1% channels, セル境界に局在) を spec §4.2 の許容範囲内で確認済み
- [x] v0.3.2 の既存機能 (Cold-start / 3-way sync / IME / DPI 等) に regression なし (Task 4 Step 1-5 に内包)

---

## Merge procedure — 3-way merge の罠に注意

本 QA sign-off は `feature/perf-grid-render` のコード内容 (背景 RLE-span 化 + UTF-16 スタックエンコーディング) を前提とする。ただし現在の `main` は revert commits `95e9b5c` / `03ae749` を含むため、`main` 側で naïve に `git merge feature/perf-grid-render` を走らせると:

- Merge base: `e21c01a` (perf 適用済み)
- main 側: perf を revert 済み
- feature 側: perf をそのまま、doc を追加
- 3-way merge の結果: **perf が消えて doc だけ残る** 破綻状態 (本 QA doc の sign-off promise がコードと矛盾する tree)

これを避けるため、必ず **revert-of-revert 方式** で main に取り込むこと:

```powershell
git checkout main
git revert --no-edit 95e9b5c   # revert2 (text.rs) を undo → perf2 復元
git revert --no-edit 03ae749   # revert1 (grid_painter.rs) を undo → perf1 復元
# feature branch の doc commits を上に cherry-pick
git cherry-pick $(git log feature/perf-grid-render --format=%H ^e21c01a --reverse)
```

merge 後は `cargo test -p noriba-render --test grid_golden -- --ignored --nocapture` で hash が `9a272229094168dd` に戻ることを確認する。

---

## Signoff

Signed off by 洋一郎 on 2026-09-16 (all 5 steps pass verbally reported to coordinator).
