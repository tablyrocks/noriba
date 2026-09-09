# Spike: IMM32 in-place composition (v0.2.1 Feature 1)

**日付:** 2026-09-09
**ブランチ:** `spike/ime-inline`
**関連 plan:** `docs/superpowers/plans/2026-09-09-noriba-v0.2.1.md` §Wave 3 Feature 1
**目的:** dedicated plan (`docs/superpowers/plans/YYYY-MM-DD-noriba-ime-inline.md`) を書く前に、実 IME (MS-IME / ATOK / Google 日本語入力) の WM_IME_* メッセージパターンを計測してリスクを潰す

---

## Spike stub の仕様

`crates/noriba-gui/src/window.rs` の `wnd_proc` に IME 系メッセージの詳細ログを追加。既存の composition window UX は維持 (全メッセージで DefWindowProc に流す) して、観測のみを目的とする。

- **ログ prefix:** `[ime-spike]` (stderr に eprintln!)
- **観測対象メッセージ:**
  - `WM_IME_STARTCOMPOSITION` (269)
  - `WM_IME_COMPOSITION` (271) — lparam の GCS_* フラグ + `ImmGetCompositionStringW` 経由の GCS_COMPSTR / GCS_COMPATTR / GCS_CURSORPOS / GCS_RESULTSTR ダンプ
  - `WM_IME_ENDCOMPOSITION` (270)
  - `WM_IME_REQUEST` (648) — wparam の IMR_* (COMPOSITIONWINDOW/CANDIDATEWINDOW/COMPOSITIONFONT/RECONVERTSTRING/CONFIRMRECONVERTSTRING/QUERYCHARPOSITION/DOCUMENTFEED)
  - `WM_IME_NOTIFY` (642) — wparam の IMN_*
- **env var toggle:** `NORIBA_IME_SPIKE_SUPPRESS_START=1` を設定すると `WM_IME_STARTCOMPOSITION` で DefWindowProc を skip し、Windows 標準の composition window を出さないモードで観測できる (in-place 描画時の挙動を先取り確認)

**注:** spike 完了後、この logging は dedicated plan の実装で除去する (`grep -n '\[ime-spike\]' crates/noriba-gui/src/window.rs` で洗い出し)。

---

## 環境

洋一郎さんが実機で埋める:

| IME | バージョン | 推測変換設定 | 備考 |
|---|---|---|---|
| MS-IME | (Windows 11 版) | (有効/無効) | |
| ATOK | (バージョン) | (有効/無効) | |
| Google 日本語入力 | (バージョン) | (該当機能あれば) | |

---

## 観測プロトコル

各 IME で以下を順に実施し、stderr の `[ime-spike]` 行を確認する。

```powershell
# noriba を起動 (spike/ime-inline ブランチで cargo run)
cargo run -p noriba-gui 2>&1 | Select-String -Pattern "ime-spike"

# 別セッションで観測モード (default 挙動を維持 = 標準 composition window は出る)
$env:NORIBA_IME_SPIKE_SUPPRESS_START=$null; cargo run -p noriba-gui

# 標準 composition window 抑止モード (未確定文字列が画面から消える体験)
$env:NORIBA_IME_SPIKE_SUPPRESS_START="1"; cargo run -p noriba-gui
```

### Sequence A: 短い日本語入力
1. 「あ」→ Enter (確定)
2. 「かんじ」→ 変換 (Space) → 候補「漢字」を選択 → Enter
3. 「にほんご」→ 変換 → 予測候補が出るか観察

### Sequence B: ATOK 推測変換の観測 (ATOK のみ)
1. 何もない状態で「わたし」と入力
2. ATOK が「私は」「私が」等の推測候補を popup で出すか観察
3. `WM_IME_REQUEST` で IMR_DOCUMENTFEED が飛んでくるかログで確認

### Sequence C: 標準 composition window 抑止モード
1. `NORIBA_IME_SPIKE_SUPPRESS_START=1` で起動
2. 「あいう」と入力 (未確定)
3. 画面には何も見えないはずだが、`GCS_COMPSTR` に「あいう」がログされることを確認
4. Enter で確定 → GCS_RESULTSTR に「あいう」がログ + WM_CHAR で文字が cell に載る

### Sequence D: Direct2D layer との z-order (default モード)
1. noriba を起動 (env var なし)
2. 「かんじ」と入力 → 変換候補リストがポップアップ
3. 候補リストが noriba のウィンドウの前面に描画されるか (Direct2D の裏に隠れないか) を目視確認

---

## Findings

### Q1. GCS_COMPSTR / GCS_COMPATTR / GCS_CURSORPOS の到着パターン

各 IME で 1 打鍵ごとに WM_IME_COMPOSITION がどう飛ぶか、lparam の flag bits が何か。

**MS-IME:**
- (実測結果を記入)

**ATOK:**
- (実測結果を記入)

**Google 日本語入力:**
- (実測結果を記入)

**GCS_COMPATTR の値パターン:** (`ATTR_INPUT=0x00` / `ATTR_TARGET_CONVERTED=0x01` / `ATTR_CONVERTED=0x02` / `ATTR_TARGET_NOTCONVERTED=0x03` / `ATTR_INPUT_ERROR=0x04` / `ATTR_FIXEDCONVERTED=0x05` の分布)

- (実測結果を記入)

### Q2. IMR_DOCUMENTFEED / IMR_QUERYCHARPOSITION / IMR_RECONVERTSTRING の到着タイミング

**MS-IME:**
- (どの IMR_* が、どのタイミングで飛んでくるか)

**ATOK (推測変換有効時):**
- (IMR_DOCUMENTFEED が飛んでくるか? 飛ぶなら 1 タイプごと / 変換確定時 / それ以外?)

**Google 日本語入力:**
- (実測結果を記入)

### Q3. Direct2D + IME composition window の z-order

- 現状 (fall through to DefWindowProc): 標準 composition window は Direct2D レイヤーの上に浮くか?
- 変換候補リスト popup は? (これは別ウィンドウなので基本的に前面に出るはず)
- 変換候補 popup 中に noriba を re-paint すると点滅するか?

**結果:**
- (実測結果を記入)

### Q4. NORIBA_IME_SPIKE_SUPPRESS_START=1 モードでの挙動

- 未確定文字列が画面から消えても、IME 内部の状態は保持されるか (= 確定時に GCS_RESULTSTR が正しく届くか)?
- Space 押下の変換候補リスト popup は問題なく出るか?
- 各 IME で挙動差があるか?

**MS-IME:**
- (実測結果を記入)

**ATOK:**
- (実測結果を記入)

**Google 日本語入力:**
- (実測結果を記入)

---

## Dedicated plan への反映事項

spike 完了後にここを埋めて、dedicated plan の判断根拠にする。

### 必須実装
- (例: `WM_IME_STARTCOMPOSITION` を必ず吸う / `WM_IME_COMPOSITION` で GCS_COMPSTR + GCS_COMPATTR + GCS_CURSORPOS を毎回全部取る / …)

### 条件付き実装 (IME 依存)
- (例: ATOK でしか使わない IMR_DOCUMENTFEED は Priority 2 で追加 / …)

### 検討事項 (dedicated plan §未確定 に載せる)
- (例: composition string の描画は cell 単位 or 独立 overlay layer / underline の色 / target segment の反転色 / …)

### スコープアウト (dedicated plan で見送り、v0.3.x 以降検討)
- (例: 手書き入力 / IME 状態 (ひらがな/カタカナ/半角英数) の UI 表示 / …)

---

## 次のアクション

- [ ] spike stub を実装 (`crates/noriba-gui/src/window.rs`)
- [ ] `cargo build -p noriba-gui` 緑
- [ ] `cargo clippy --workspace -- -D warnings` 緑
- [ ] 実機で MS-IME / ATOK / Google 日本語入力の各 Sequence を実施
- [ ] 上記 Findings と Dedicated plan への反映事項を記入
- [ ] `docs/superpowers/plans/2026-09-XX-noriba-ime-inline.md` (dedicated plan) を執筆
