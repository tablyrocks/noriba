# Manual QA — v0.3.0 (UI Reset Phase 3: Composition)

参照: [UI Reset 設計 (P1-P3)](../../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) (以下「spec」)、
[P3 (Composition) 実装計画](../../superpowers/plans/2026-09-14-noriba-ui-reset-p3-composition.md) (以下「plan」)。

P3 は `AppState` + `LayoutEngine::build_widget_tree` + widget-tree 描画パイプラインへの
全面切替 (Task 5 "FIRST LIGHT")、3-way active sync、Splitter drag、PreviewCarousel、
hover fade / gradient bar アニメーション、IME/keyboard/mouse の `active_terminal` への
一本化、fixed-grid 旧実装の削除 (Task 16) までを含む。Task 5〜16 の各実装 subagent は
いずれも「manual smoke not run — deferred to T17」と報告しており、本 QA doc はその
繰延分をすべて回収するチェックリストである。**本 doc は draft のみ — pass/fail の記入と
実機での walk は 洋一郎さんが行う。**

対象コマンド:

```powershell
cargo run -p noriba-gui                       # PS5 (default shell)
cargo run -p noriba-gui -- --shell wsl        # WSL default distro
```

---

## 1. Cold-start pixel check

**手順:** `cargo run -p noriba-gui` で起動し、Win+PrintScreen でスクリーンショットを
撮る。`~/Desktop/noriba-stitch/screen.png` と目視で diff する。

| Check | Pass/Fail | Notes |
|---|---|---|
| Canvas 背景色が `#F4FAF8` (mint) である | [x] | |
| Sidebar に shadow (Level 1, teal ambient) が付いている | [x] | |
| PillButton の形状 (角丸 pill) がモックアップと一致する | [x] | |
| Terminal card (PreviewCard / MainTerminalContainer) の角丸が 20px である | [x] | |
| MainTerminalContainer に glow が付いている | [x] | |
| "General" project ラベルが Sidebar に表示され、直下に auto-terminal が 1 個ある | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 2. 3-way active sync walk

**手順:** Sidebar のリスト項目、PreviewCard、MainTerminalContainer 本体の 3 か所を
順にクリックし、active state が 3 ゾーンすべてで同期するか確認する (spec §5.2)。

| Check | Pass/Fail | Notes |
|---|---|---|
| Sidebar のリスト項目をクリック → Sidebar 強調 / Preview gradient bar / Main 描画差し替えの 3 つが同期する | [x] | |
| PreviewCard をクリック → 同上 3 つが同期する | [x] | |
| MainTerminalContainer 本体をクリック → active は変わらない (既にそれが active のはず)。フォーカスは `WidgetId::MainTerminal` に固定されたまま (spec §5.4、Sidebar に入力欄が無いため常に main 固定) | [x] | |
| いずれの操作後も `focused_widget` が Main 以外に切り替わらないこと (キー入力が正しい terminal に届くかで間接確認) | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 3. Terminal CRUD

**手順:** PS5 を 1 個、PS7 を 1 個、WSL を 1 個 spawn する。3 個ともシェルの
プロンプトが表示されることを確認する。それぞれを PreviewCard の `✕` で 1 個、
シェルの `exit` で 1 個、という組み合わせで close する (計 8 通り = 3 shell ×
{spawn 確認, `✕` close, `exit` close} - 重複を除いた組み合わせ。plan の「8 通り
全部 green」の意図を汲み、以下の粒度でチェックする)。

| Check | Pass/Fail | Notes |
|---|---|---|
| PS5 spawn → プロンプト表示 | [x] | |
| PS7 spawn → プロンプト表示 | [x] | |
| WSL spawn → プロンプト表示 | [x] | |
| PS5 を PreviewCard `✕` で close → session 消滅、隣接 terminal に active 移譲 (spec §5.5) | [x] | |
| PS7 を shell `exit` で close → 同上、child-waiter thread が child.wait() 完了を検知して alive=false + wake、reap ループで反映 | [x] | ConPTY が EOF を master pipe に流さない挙動を回避するため noriba-pty に waiter thread を追加 (2026-09-15) |
| WSL を PreviewCard `✕` で close | [x] | |
| 新規に PS5 + PS7 を spawn → 片方を `exit`、もう片方を `✕` で close (close 順序を変えても active 移譲が壊れない) | [x] | |
| 全 terminal を close → empty state に落ちる (§12 と連動) | [x] | `✕` で全 close した場合は OK |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 4. Project MRU

**手順:** P3 時点では default ("General") project のみがサポートされる
(複数 project 追加は post-P3 機能、spec §8 Open Item #5 は "General" に確定済み)。
複数 project での MRU 並べ替えは v0.4.0 以降 (project-add 機能) まで検証できないため、
ここでは単一 project でのクラッシュ/誤動作有無のみを確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| "General" project 行をクリック → クラッシュしない | [x] | |
| 1 project しか無い状態で並べ替え (reorder) が発生しない、または発生しても見た目上の異常がない | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

**Note:** 3 project での MRU 先頭並べ替えの本格検証は project-add 機能が入る
P5 まで **deferred**。

---

## 5. Splitter drag

**手順:** Splitter を左に 200px まで、右に 500px までドラッグし、clamp を確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| Splitter 上にマウスを乗せるとカーソルが col-resize になる | [x] | |
| 左方向にドラッグ → 200px で clamp する (それ以上狭くならない) | [x] | |
| 右方向にドラッグ → 500px で clamp する (それ以上広くならない) | [x] | |
| ドラッグ中、Preview 領域と Main 領域がリアルタイムに reflow する (ドラッグ終了を待たない) | [x] | |
| ドラッグ終了後、位置が保持される (次のフレームで戻らない) | [x] | |
| Main terminal container のヘッダーピル (`C:\WINDOWS\...powershell.exe` など長いパス) が container 幅を超えず、close ボタンを覆わない (中央 ellipsize される) | [x] | 修正: `MainTerminalContainer::name_pill_rect` に width clamp を追加、Text の elide に委ねる (2026-09-15) |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 6. PreviewCarousel

**手順:** Terminal を 8 個以上 spawn し、carousel の挙動を確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| `visible_count` が現在のウィンドウ幅について spec §4.3 の式と一致する枚数になっている | [x] | |
| `>` クリックで 1 カード分スクロールする | [x] | |
| `<` クリックで 1 カード分逆方向にスクロールする | [x] | |
| 左端 (scroll_offset = 0) で `<` が disable される | [x] | |
| 右端 (これ以上スクロールできない) で `>` が disable される | [x] | |
| 画面外の Preview に対応する Sidebar リスト項目をクリック → carousel が自動スクロールしてそのカードを可視範囲に入れる (spec §5.2 `ensure_preview_visible`) | [x] | |
| terminal 数がちょうど `visible_count` と一致する (スクロール不要) とき、`<` `>` の両方が disable される | [x] | |
| カードが可視範囲の**ちょうど端**に来る境界ケース (端の 1 枚が半端に切れない) | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 7. Hover fade + gradient bar

**手順:** PillButton / IconButton にマウスを乗せる・外す、active preview を切り替える。

| Check | Pass/Fail | Notes |
|---|---|---|
| PillButton hover → 約 100ms で fade in する | [x] | |
| PillButton から外す → 約 100ms で fade out する | [x] | |
| IconButton hover → 同上 fade in | [x] | |
| IconButton から外す → 同上 fade out | [x] | |
| active preview を切り替える → gradient bar が新しい active カードへ約 200ms かけてスムーズに transfer する | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 8. IME regression (ATOK / MS-IME / Google 日本語入力)

**手順:** PS5 / PS7 / WSL のそれぞれで日本語入力を行う。

| Check | Pass/Fail | Notes |
|---|---|---|
| ATOK: preedit がカーソル位置に表示される (PS5) | [x] | |
| ATOK: 変換確定が正しく terminal に入力される (PS5) | [x] | |
| ATOK: 候補ウィンドウがカーソル位置に anchor される (`IMR_QUERYCHARPOSITION`) (PS5) | [x] | |
| ATOK: 推測変換 (`IMR_DOCUMENTFEED`) が確定済み文脈から妥当な候補を出す (PS5) | [x] | |
| ATOK: 上記 4 項目 (PS7) | [x] | |
| ATOK: 上記 4 項目 (WSL) | [x] | |
| MS-IME: preedit 表示 + 確定 (PS5 / PS7 / WSL) | [x] | |
| Google 日本語入力: preedit 表示 + 確定 (PS5 / PS7 / WSL、インストールされていれば) | N/A | Google 日本語入力は環境未インストールのため QA 対象外 (2026-09-15) |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 9. Keyboard

**手順:** active terminal に対してキーボード操作を確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| Ctrl+Shift+V でペーストできる | [x] | |
| Ctrl+Shift+C でコピーできる | [x] | |
| Shift+PageUp でスクロールバックを遡れる | [x] | |
| Shift+PageDown でスクロールバックを戻れる (live へ復帰) | [x] | |
| 上記すべて、active_terminal を切り替えた直後でも正しい terminal に効く (spec Task 14: 全入力が `active_terminal` 経由) | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 10. Mouse selection

**手順:** active terminal 上でクリック回数によるテキスト選択を確認する。

| Check | Pass/Fail | Notes |
|---|---|---|
| 1 クリック + drag → 文字単位選択 | [x] | |
| 2 クリック (word click) → 単語単位選択 | [x] | |
| 3 クリック (triple click) → 行単位選択 | [x] | |
| 選択後 Ctrl+Shift+C でコピーでき、貼り付け先に正しい文字列が入る | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 11. DPI

**手順:** 100% と 150% の モニタ間でウィンドウをドラッグする。
(旧 `--zoom` 機能はシングルターミナル時代の名残として 2026-09-15 に削除、
P3 のマルチターミナル構成では不要と判断。詳細は該当 commit を参照。)

| Check | Pass/Fail | Notes |
|---|---|---|
| 100% → 150% モニタへドラッグ → スムーズに追随、描画artefact なし (P2.5 の成果、rc.3 §3 の回帰確認) | [x] | |
| 150% → 100% モニタへドラッグ (縮小方向) → 同上、描画 artefact なし | [x] | 修正: `App::rescale` の `desired_client_size` / `Window::set_client_size` 経路を廃止、OS suggested rect に一任 (2026-09-15) |
| 150% DPI で `hit_test_at` のマウス当たり判定がずれない (Task 13 review で指摘: 物理ピクセルで判定しており DIP 変換していない疑い — 画面右下のセルで特に確認) | [x] | |
| 150% DPI で IME 候補ウィンドウが画面右下のセルでもキャレット位置に正しく出る | [x] | |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 12. Empty state

**手順:** "General" project 内の全 terminal を close する。

| Check | Pass/Fail | Notes |
|---|---|---|
| 右側が empty state になる (canvas 背景のみ、MainTerminalContainer が無い) | [x] | |
| empty state でキー入力してもクラッシュしない | [x] | |
| empty state で Ctrl+Shift+V (paste) してもクラッシュしない | [x] | |
| empty state で IME を開始してもクラッシュしない | [x] | |
| empty state でも ProjectHeaderBar と `+ PS5 / + PS7 / + WSL` shell 起動 pill button が残り、新規 terminal を追加できる | [x] | 修正: `build_widget_tree` が空状態でも `ProjectHeaderBar` を必ず emit、`Empty` はその下領域のみ覆う (2026-09-15) |

- **スクリーンショット:** _(fail 時は該当画像パスを貼るか添付)_

---

## 既知の問題 (degrade gracefully になっているか確認)

P3 の途中レビューで指摘済みだが、fix 対象は P3 スコープ外、または既に fix 済みの
ものを含む。ここでは「クラッシュしない」「致命的に壊れない」レベルでの確認に
留める。

| 項目 | 出典 | 確認内容 |
|---|---|---|
| `WM_MOUSELEAVE` 未ハンドリング — ポインタが client area 外に出ると hover wash が alpha 1 で貼り付いたままになる | Task 13 review | [ ] マウスを PillButton/IconButton から window 外へ出す → wash が貼り付いたままでもクラッシュはしない。将来 fix 候補として記録に留める |
| `hit_test_at` が物理ピクセルで判定しており DIP 変換していない疑い | Task 13 review | [ ] 150% DPI でクリック判定がずれても致命的な誤動作 (誤ったセッションに click が飛ぶ等) にならないか。ずれ自体は §11 で確認済みのはず |
| P0 の tick-thread 潜在バグ (T13 で修正済み) | T13 fix | [ ] `cargo run` 後 Task Manager でアイドル CPU 使用率を確認、sleep が効いていて 1% 未満であること (rc.0 §QA-P0.5 の再確認) |

---

## Known deferrals

以下は本 P3 QA の対象外として明示的に deferred する:

- **複数 project の MRU 並べ替え**: project-add 機能が無いため検証不能。P5 で
  project 追加機能が入った時点で再検証する (spec §8 Open Item #5 は名称 "General"
  として確定済み、追加/rename UI 自体は Phase 5、spec §5.4 注記)。
- **spec §11.2 Backlog** ([2026-09-05-noriba-design.md](../../superpowers/specs/2026-09-05-noriba-design.md) §11.2):
  Read Only モード等、UI 依存要件が未確定な機能アイデア群。対象バージョン未定のまま。
- **Open Item #7 — Preview 数が多い時 (10+) の performance**
  ([2026-09-11-noriba-ui-reset-design.md](../../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §8):
  「P3 完了時に profile 実測 → 必要なら spec v2 §6 の Windows Terminal AtlasEngine
  方式へ昇格」が決着方式。本 QA では §6 PreviewCarousel の機能確認のみを行い、
  N > 10 のパフォーマンス profile は別途実施する。

---

## Signoff

Signed off by ______ on ______
