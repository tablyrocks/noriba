# noriba v0.3.0-rc.0 (Phase 0: 土台整備) 手動 QA

Phase 0 完了時点の manual QA チェックリスト。

**Phase 0 の deliverable (spec §7.1 P0):**
- WM_PAINT 一本化 (`self.render()` → `self.invalidate()` 化)
- アニメ tick thread + `WM_NORIBA_ANIM_TICK` scaffold
- panic hook + `MessageBoxW`
- `WidgetId` + `App::focused_widget` + `DispatchOp::WidgetImeComposition` routing
- taffy 依存追加 + `LayoutEngine` scaffold

**Acceptance (spec §7.1):**
- 現行 UI が引き続き動作
- IME regression なし (ATOK / MS-IME / Google 日本語入力)
- 全 test 緑 (`cargo test --workspace`)

---

## QA-P0.1: 起動 & 基本操作 regression

**手順:**
1. `cargo run -p noriba-gui`
2. PowerShell プロンプトが表示される
3. 何か文字を打ってエコーが出る
4. Enter でコマンド実行
5. `dir` (or `ls`) の出力が描画される
6. ウィンドウを D&D でリサイズ、レイアウトが追随
7. ✕ でアプリ終了

**期待:** すべて v0.2.1 と同じ動作 (regression なし)

**結果:** 2026-09-11 / 緑 (LGTM)

---

## QA-P0.2: WSL 起動 regression

**手順:**
1. `cargo run -p noriba-gui -- --shell wsl`
2. bash / zsh のプロンプトが表示される
3. `ls -la` を実行して描画
4. `htop` (or `top`) で Alt Screen TUI 動作確認
5. `q` で htop 終了、Alt Screen から primary へ復帰確認
6. `exit` で shell 終了、ウィンドウが閉じる

**期待:** すべて v0.2.1 と同じ動作

**結果:** 2026-09-11 / 緑 (LGTM)

---

## QA-P0.3: IME regression (P0 で最も重要)

### QA-P0.3.a: ATOK

**手順:**
1. `cargo run -p noriba-gui`
2. IME を ATOK に切替
3. `よういちろう` と入力
4. 変換中に `《...》` の hint 表示があるか確認
5. Space で変換候補を出す
6. `洋一郎` を選択 → Enter で確定
7. 確定した `洋一郎` がプロンプトに入力される

**期待:** 変換中 hint 表示 + 確定 OK

**結果:** 2026-09-11 / 緑 (LGTM)

### QA-P0.3.b: ATOK 推測変換 (`IMR_DOCUMENTFEED`)

**手順:**
1. `cargo run -p noriba-gui`
2. IME を ATOK、推測変換を ON
3. プロンプトに `私は` と入力・確定
4. 続けて `よ` と打つ
5. ATOK が「洋一郎」等の推測を出すか確認

**期待:** 過去に確定した文脈を ATOK が受け取って推測候補を出す

**結果:** 2026-09-11 / 緑 (LGTM)

### QA-P0.3.c: ATOK 候補ウィンドウ位置 (`IMR_QUERYCHARPOSITION`)

**手順:**
1. `cargo run -p noriba-gui`
2. プロンプトの先頭にカーソルを置く
3. `あいうえおかきくけこ` くらい打って変換候補を出す
4. 候補ウィンドウが cursor 位置に張り付いているか確認
5. 十分行を送ってから同じ操作、下部 cursor でも同じことを確認

**期待:** 候補ウィンドウが cursor に追従

**結果:** 2026-09-11 / 緑 (LGTM)

### QA-P0.3.d: Microsoft IME

**手順:** QA-P0.3.a と同じ手順、IME だけ MS-IME に

**期待:** 変換・確定は OK (推測変換や hint 表示は ATOK 固有機能なのでスキップ)

**結果:** 2026-09-11 / 緑 (LGTM)

### QA-P0.3.e: Google 日本語入力 (available なら)

**手順:** QA-P0.3.a と同じ手順、IME だけ Google 日本語入力に

**期待:** 変換・確定は OK

**結果:** 2026-09-11 / N/A (Google 日本語入力未インストールのためスキップ; ATOK + MS-IME で IME regression カバー済み)

---

## QA-P0.4: panic hook

**手順:**
1. Task 3 Step 4 で使った一時 panic 行を再度アンコメント
2. `cargo run -p noriba-gui`
3. `MessageBoxW` ダイアログが表示される
4. ダイアログのタイトルが "noriba - fatal error"
5. 本文に "Location: ..." と "Details: intentional panic for QA" が含まれる
6. OK ボタンを押すとプロセスが exit(1) で終了
7. panic 行を削除してコミット (実装コードには含めない)

**期待:** panic 時に MessageBoxW でユーザー通知

**結果:** 2026-09-11 / 緑 (LGTM)

---

## QA-P0.5: アニメ tick thread が休眠中

**手順:**
1. `cargo run -p noriba-gui`
2. Windows Task Manager でこのプロセスを開く
3. "Details" タブで CPU 使用率を観察 (30 秒くらい)
4. アイドル状態で CPU 使用率が 1% 未満

**期待:** anim tick thread は condvar で sleep しており、無駄 CPU 消費なし

**結果:** 2026-09-11 / 緑 (LGTM)

---

## QA-P0.6: WM_PAINT 一本化 (視覚的 smoke test)

**手順:**
1. `cargo run -p noriba-gui`
2. 何かコマンドを実行して 20 行くらい出力
3. Ctrl+Shift+PgUp でスクロールバック
4. Ctrl+Shift+PgDn で live へ復帰
5. Shift+drag で選択を作る
6. Ctrl+Shift+C でコピー
7. Ctrl+Shift+V でペースト

**期待:** すべて v0.2.1 と同じ挙動 (WM_PAINT 経由でも視覚的な遅延なし)

**結果:** 2026-09-11 / 緑 (LGTM)

---

## 完了判定

- [x] QA-P0.1 〜 P0.6 すべて緑 (P0.3.e Google 日本語入力は未インストールのため skip、ATOK + MS-IME で IME regression カバー)
- [x] `cargo test --workspace` 緑 (Task 5 実装時、386 tests passing)
- [x] `cargo fmt --all --check` 緑
- [x] `cargo clippy --workspace -- -D warnings` 緑

**Phase 0 完了 (2026-09-11) — v0.3.0-rc.0 として main へ merge 準備完了。次: Phase 1 (Gallery + Primitives)。**
