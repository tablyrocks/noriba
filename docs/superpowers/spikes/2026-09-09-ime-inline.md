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

| IME | バージョン | 推測変換設定 | 備考 |
|---|---|---|---|
| MS-IME | (未検証) | - | Priority 2: F1 dedicated plan の実装後に手動 QA でカバー |
| **ATOK** | 洋一郎さん常用の ATOK (バージョン確認は F1 実装時に取得) | 有効 (推測変換動作をログで確認済) | **本 spike のメインターゲット** ✅ 2026-09-09 検証 |
| Google 日本語入力 | (未検証) | - | Priority 2: MS-IME と同時に手動 QA でカバー |

**判断根拠:** ATOK は 3 種の中で最も守備範囲が広く (IMR_DOCUMENTFEED を使う、attr 3 = ATTR_TARGET_NOTCONVERTED でインラインヒント《》を出す)、ここで動く dedicated plan を書けば MS-IME / Google 日本語入力は subset として自動的にカバーできる見込み。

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

## Findings (2026-09-09, ATOK)

### Q1. GCS_COMPSTR / GCS_COMPATTR / GCS_CURSORPOS の到着パターン (ATOK)

**GCS_COMPSTR:**
- 打鍵ごとに **全文** が届く (差分ではない)。実装は「毎回置き換え」で OK
- ローマ字入力の未確定部分は半角カナで届く (`かｎ` / `にほんｇ` / `わたｓ`)
- 変換確定時の候補は全角 (`感じ` / `日本語` / `私`)
- UTF-16 → `String::from_utf16_lossy` で全ケース (漢字・かな・半角ローマ字・記号・kaomoji `σ(^_^)` / bracket 《》) が正しくデコードできた

**GCS_COMPATTR 値の意味 (ATOK 観測):**

| 値 | 定数名 | 観測状況 | 描画方針 (dedicated plan 案) |
|---|---|---|---|
| 0 | `ATTR_INPUT` | 打鍵中 (未変換) | 下線 (通常の IME preview) |
| 1 | `ATTR_TARGET_CONVERTED` | Space 変換後 / 候補選択後の対象セグメント | 反転 or ハイライト背景 |
| 3 | `ATTR_TARGET_NOTCONVERTED` | ATOK **推測変換**のインラインヒント (`I《私》` の `《私》` 部分) | 淡色 or italic (ATOK 独自の annotation) |

- 2 (`ATTR_CONVERTED`) / 4 (`ATTR_INPUT_ERROR`) / 5 (`ATTR_FIXEDCONVERTED`) は本 spike では観測されず (別 IME や特殊状況で出る可能性あり — dedicated plan では unknown attr は attr 0 相当で fallback 描画)

**GCS_CURSORPOS:**
- 打鍵中 (全 attr=0): 常に **文字列末尾**  (`raw=0x1 wchar_offset=1` for 「あ」、`raw=0x4 wchar_offset=4` for 「にほんご」)
- 変換確定後 (attr=1 or 3 混在): 常に **0** (対象セグメント先頭)
- 実装は `raw & 0xFFFF` で低位 word を wchar 単位のオフセットとして取れば OK (高位 word は複数行 IME 用で本アプリでは常に 0)

**WM_IME_COMPOSITION flags デコード:**
- `0x1b8` (打鍵時): `GCS_DELTASTART(0x100) | GCS_CURSORPOS(0x80) | GCS_COMPCLAUSE(0x20) | GCS_COMPATTR(0x10) | GCS_COMPSTR(0x8)`
- `0x1b9` (変換候補確定後): 上記 + `GCS_COMPREADSTR(0x1)`
- `0x1e00` (最終確定 / Enter): `GCS_RESULTCLAUSE(0x1000) | GCS_RESULTREADSTR(0x200) | GCS_RESULTREADCLAUSE(0x400) | GCS_RESULTSTR(0x800)`
- **判定ロジック**: `flags & GCS_RESULTSTR != 0` が commit、そうでなければ preview 更新。COMPSTR と RESULTSTR は排他

**特記事項 (ATOK 推測変換):**
- 「わたし」変換中に Space を数回押すと、候補が「私 → 渡し → 渡 → 渡司 → 渡士 → I《私》 → me《私》 → Me《私》 → ME《私》 → σ(^_^) → σ(^_^;) → σ(＾＾) → σ(･_･)」と巡回
- `I《私》` [attr: `[1, 3, 3, 3]`] のパターンは、`I` が本命候補 (attr 1) で `《私》` は「元の変換候補『私』を横に注釈として見せる」ATOK の親切機能
- **実装示唆**: attr 3 は「候補選択の見た目にはあるが、確定時には全部そのまま `GCS_RESULTSTR` に入る」ため、描画は attr 別に色を変えるだけで OK (テキストストリームを分ける必要はない)

### Q2. IMR_DOCUMENTFEED / IMR_QUERYCHARPOSITION / IMR_RECONVERTSTRING の到着タイミング (ATOK)

**IMR_DOCUMENTFEED:**
- セッション初期化時 (最初のウィンドウフォーカス直後) に **1 回だけ** `lparam=0x0` (サイズ問い合わせ) で飛んでくる
- 打鍵中には飛ばない (DefWindowProc に 0 を返してるので ATOK が「このアプリは対応してない」と判断してる可能性大)
- **仮説**: ここで surrounding text を返せば ATOK の 推測変換の質が上がる可能性あり。dedicated plan で `RECONVERTSTRING` 構造体に PTY 直近出力の 1〜数行を詰めて返す実装を試す価値あり (優先度 2)

**IMR_QUERYCHARPOSITION:**
- **非常に頻繁** (打鍵ごとに数回、mode 1 の 12 分セッションでは合計 100 回超)
- lparam は `IMECHARPOSITION` 構造体へのポインタ。要求された文字位置のピクセル座標を返すのが役目
- **現状 (DefWindowProc に流してる)**: ATOK が返り値を 0 と解釈 → 候補リストの位置決めが Grid の絶対座標基準になり、変換中の文字近くに出ない可能性
- **必須実装**: dedicated plan で `IMECHARPOSITION.dwCharPos` (composition string 内のオフセット) を受け取り、`cursor_pixel + cell_width * char_pos` を返す。cell 幅は既存の renderer から取得可

**IMR_RECONVERTSTRING:**
- 本 spike セッションでは **観測されず**
- ATOK は「確定済みテキストの再変換」機能を持つが、noriba では確定テキストは PTY に流れる (ターミナルのバッファに残るがカーソルは追いつけない) ため、再変換 UI がユーザーから見えにくい
- **判断**: dedicated plan では対応見送り (Priority 3 / Backlog)。ターミナル特有の制約として spec §11.2 に置く

### Q3. Direct2D + IME composition window の z-order

**Mode 1 (default, 標準 composition window を出す):**
- 洋一郎さんの実機テストではクラッシュ・表示破綻なし
- 標準 composition window / candidate list とも問題なく Direct2D レイヤーの上に描画される
- IMN_OPENCANDIDATE (0x5) / IMN_CHANGECANDIDATE (0x3) / IMN_CLOSECANDIDATE (0x4) が正しく飛んできて Windows OS 側が candidate popup をハンドリング

**Mode 2 (SUPPRESS_START=1, 標準 composition window を吸う):**
- 未確定文字列は画面から消えるが、**IME 内部状態は完全に維持**
  - 「にほんご」→ Space → 「日本語」 → Enter で `GCS_RESULTSTR="日本語"` が届いた
  - 「わたし」→ Space 連打で「私 → 渡し → 渡 → ... → σ(･_･) → 私」の候補巡回もログで確認
- ATOK の candidate list popup は依然として表示された (別ウィンドウなので DefWindowProc 制御外)
- **結論**: **in-place composition は技術的に実現可能**。dedicated plan で「STARTCOMPOSITION suppress + 独自 overlay 描画 + IMR_QUERYCHARPOSITION 応答」の 3 点セットで成立する

### Q4. 追加の観測事項

- **IMN_PRIVATE (0xf) の flood**: ATOK は同 lparam で秒間数十回 `WM_IME_NOTIFY wparam=0xf` を送ってくる (mode 1 12 分で数千回)。ATOK 内部のシグナリング用途で本アプリからは何もしない。DefWindowProc で捌けば OK。dedicated plan では `[ime-spike]` ログを外すので気にならなくなる
- **IMN_SETCOMPOSITIONWINDOW (0xb)**: composition window 位置の再設定要求。現状 WM_IME_COMPOSITION 毎に `set_ime_composition_pos` を呼んでるので追加ハンドリング不要
- **ATOK の推測変換 popup (別ウィンドウ)**: `IMN_OPENCANDIDATE (0x5)` で発火。noriba のウィンドウ位置とは独立に描画される。IMR_QUERYCHARPOSITION の応答があればより正確な位置に出るはず
- **Mode 1 の末尾に大量に流れる `IMR_QUERYCHARPOSITION lparam=0xf0974fa1a0`**: 「日本語」確定後の待機中に ATOK が定期問い合わせを続けている。Mode 2 では激減 (標準 composition window が閉じているため)。dedicated plan での in-place 実装ではこの負荷が下がる副次効果あり

---

## Dedicated plan への反映事項

### 必須実装 (Priority 1 — dedicated plan の core scope)

1. **WM_IME_STARTCOMPOSITION の DefWindowProc 抑止** — Mode 2 で技術的成立が確認済。標準 composition window が出なくなり、独自描画に切り替わる
2. **WM_IME_COMPOSITION の分岐:**
   - `flags & GCS_RESULTSTR != 0`: 確定 → 既存のテキスト入力パス (WM_CHAR と同じ経路) に注入
   - それ以外: preview 更新 → composition state (App 内) を上書き
3. **App レベルに composition state を持つ:**
   ```rust
   struct CompositionState {
       text: String,               // GCS_COMPSTR
       attrs: Vec<u8>,             // GCS_COMPATTR (0/1/3 のいずれか)
       cursor_wchar: usize,        // GCS_CURSORPOS の低位 word
   }
   ```
   composition が active な間だけ Some、END で None
4. **Renderer に composition overlay パス追加:**
   - Grid の cell は変更しない (確定するまで PTY にも流れない)
   - cursor 位置から composition_text を wchar 単位で描画
   - attr 別スタイル: `0` → 下線 / `1` → ハイライト背景 / `3` → 淡色 / 未知 → attr 0 fallback
   - wide-char は既存の cell 幅計算で 2 cell 分描画
5. **IMR_QUERYCHARPOSITION 応答:** IME からの `IMECHARPOSITION.dwCharPos` (composition string 内オフセット) に対して、pixel 座標 (`cursor_pixel_x + cell_width * dwCharPos`, `cursor_pixel_y`) を返す。これで ATOK の candidate popup 位置が composition 文字直下に来る

### Priority 2 (dedicated plan 内で time-boxed で試す、失敗しても core scope は成立)

1. **IMR_DOCUMENTFEED 応答:** `RECONVERTSTRING` 構造体に PTY 直近出力 (現在行 + 前後 数行) を詰めて返す。ATOK の 推測変換の質が上がるか検証
   - 必要な副産物: **`noriba-terminal` に caret 周辺テキスト抽出 API** を追加 `fn extract_line_around_caret(before_chars: usize, after_chars: usize) -> String`
   - Windows 依存は無いので `noriba-terminal` (OS 非依存 crate) に置ける
2. **`unknown attr` fallback:** dedicated plan で attr 2 / 4 / 5 が MS-IME / Google IME で観測されたときの描画方針。まずは attr 0 相当で描画、必要なら手動 QA 結果を見て調整

### Priority 3 / Backlog (spec §11.2 に置く、または v0.3.x 以降で検討)

1. **IMR_RECONVERTSTRING (確定済みテキストの再変換):** ターミナルという媒体では確定済みテキストが PTY に流れて戻せない構造上の制約があるので v0.3.x で検討
2. **IME 状態 (ひらがな/カタカナ/半角英数) の UI 表示:** タブバーやステータスラインが必要 → v0.3.0 の複数セッション UI と一緒に検討
3. **手書き入力 / 音声入力:** IMM32 の範囲外
4. **TSF (Text Services Framework) 移行:** IMM32 は Legacy だが、ATOK 対応の実績があるので MVP は IMM32 で。TSF は v1.0.0 以降

### 検討事項 (dedicated plan §未確定 に載せて、実装時に判断)

1. **cursor blink の扱い:** composition 中はカーソル点滅を止めるか、composition text 側にカーソル (縦線) を描くか
2. **composition が grid 幅を超えたとき:** wrap するか、はみ出す部分を省略描画するか
3. **attr 1 (target) と attr 3 (hint) の色決め:** テーマトークン化して config で調整可能にするか、hardcode するか
4. **composition string 内の wide-char 幅計算:** 既存の `noriba-terminal` の cluster 幅計算をそのまま流用できるか、renderer 側で改めて計算するか
5. **IMR_QUERYCHARPOSITION で返す座標の DPI 考慮:** Per-Monitor DPI の場合、physical vs. logical pixel の変換が必要か

### スコープ確定 (dedicated plan で必ずやる技術タスク)

- `noriba-gui/src/window.rs`: WM_IME_STARTCOMPOSITION suppress、WM_IME_COMPOSITION 分岐、WM_IME_ENDCOMPOSITION cleanup、IMR_QUERYCHARPOSITION 応答 (+ Priority 2: IMR_DOCUMENTFEED 応答)
- `noriba-gui/src/app.rs`: `CompositionState` フィールド追加、`on_ime_composition` / `on_ime_end` / `on_ime_query_char_pos` handler 追加
- `noriba-render/src/renderer.rs`: `draw_composition_overlay(&CompositionState, cursor_pixel)` メソッド追加、attr 別スタイル
- `noriba-terminal/src/terminal.rs` or `grid.rs`: `extract_line_around_caret` API 追加 (Priority 2 用、OS 非依存)
- `[ime-spike]` logging は全て除去 (grep `[ime-spike]` で洗い出し)

### 判断: dedicated plan 執筆へ進む

**Spike の Q1〜Q4 に全て答えが出た。in-place composition の技術的成立を Mode 2 で実証済み。dedicated plan (`docs/superpowers/plans/2026-09-XX-noriba-ime-inline.md`) の執筆に進む条件が整った。** ✅

---

## 次のアクション

- [x] spike stub を実装 (`crates/noriba-gui/src/window.rs`) — commit `27f2274`
- [x] `cargo build -p noriba-gui` 緑
- [x] `cargo clippy --workspace -- -D warnings` 緑
- [x] `cargo test --workspace` 緑 (388 tests passed)
- [x] 実機で ATOK の Sequence A / C (+ 派生の推測変換 / kaomoji / 候補巡回) を実施 (2026-09-09)
- [x] Findings と Dedicated plan への反映事項を記入
- [ ] MS-IME / Google 日本語入力での検証は dedicated plan 実装後の手動 QA で実施 (Priority 2)
- [ ] `docs/superpowers/plans/2026-09-XX-noriba-ime-inline.md` (dedicated plan) を執筆
- [ ] dedicated plan 実装フェーズで `[ime-spike]` の logging を除去
