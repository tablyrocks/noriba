# PoC-D: 同一ウィンドウ内 multi-session Implementation & Findings

> **後続 PoC:** 判定 GO なら PoC-C (thumbnail 描画) → PoC-A (UI framework 選定) の順で v0.3.0 multi-terminal workspace に向かう (2026-09-10 洋一郎さんの roadmap 準拠)。

**Goal:** 現行の noriba GUI (Direct2D + DirectWrite + DirectComposition + Win32 message loop) の枠内で、1 window 内に n (n≥2) セッションを配置して「動くか」を feasibility check する。**framework 変更 (Slint / iced / winit) を検討する前に、現構成で multi-session multi-terminal UI が成立するかを先に確かめる**のが本 spike の狙い。

**Architecture:** `App` を `session: Session` → `sessions: Vec<Session> + active_idx + layout` に refactor。Layout enum は Tabs (切替式) / SplitH(n) (横並び同時表示) / Grid(rows, cols) (2D grid 同時表示) の 3 モード。CLI に `--sessions N` と `--layout tabs|split-h|grid` を追加。Renderer に `draw_grid_layout(panes, grid_rows, grid_cols, active_idx)` を新設し、Tabs は既存 single-pane `draw()` を、SplitH / Grid は `draw_grid_layout` を経由。IME composition overlay に pane offset を追加、`cursor_pixel_pos` にも active pane offset を追加して IME 候補ウィンドウが正しい pane 上に開くよう修正。

**Spec:** 元 design doc (`docs/superpowers/specs/2026-09-05-noriba-design.md`) の v0.2 (tabs) と v0.3 (pane split) に対応する UI 挙動を spike 品質で先取り確認。

---

## 判定 3 軸

Probe plan (2026-09-10 対話) で洋一郎さんと合意した判定基準:

1. **render 正しさ**: n 個の Terminal が正しく描画される (モード A では active が全画面、モード B では n 分割それぞれ正しく)
2. **input routing**: active session でのみ入力が届き、非 active は静か
3. **pty output 保持**: 非表示 session の PTY reader thread が回り続け、Terminal buffer に accumulate される (切替時に scrollback で見える)

Out of scope (spec 上明示):
- Window resize 時の cols/rows 再計算
- Performance 定量計測 (fps / input latency)
- Config ファイル対応、テーマ、キーバインドカスタマイズ
- 動的 split (実行中の pane 追加/削除)
- タブバー UI (視覚 UI は PoC-C thumbnail と併せて設計)
- Split/Grid モードでの text selection (pane-relative pixel_to_cell 未実装、Tabs のみ)

---

## Implementation summary

**Branch:** `spike/poc-d-multi-session-window` (main から分岐、PR 化しない前提)

| Task | Commit | 内容 |
|---|---|---|
| Task 1 | `494eab3` | App refactor: `Vec<Session>` + `active_idx` + `Layout` enum、`active()`/`active_mut()` helper、CLI `--sessions N`/`--layout` |
| Task 2 | `14c24b7` | `render()` で全 session に対して `pump()` + `drain_terminal_out()` を実行 (非表示 session の buffering) |
| Task 3 | `ffba6bf` | Tabs mode: Ctrl+Tab / Ctrl+Shift+Tab / Alt+1..9 keybinding、active-only render |
| Task 4 | `35263fc` | SplitH mode: `Renderer::draw_split_h` + `PaneView` struct、click-to-focus (`try_focus_pane_at_pixel`) |
| Task 4 fix | `39bef0b` | Active-pane focus indicator (default_fg 3px 横棒)、cursor active-only 化、IME composition overlay in split |
| Task 5 | `39052d2` | Grid 2x2: `draw_split_h` を `draw_grid_layout` に一般化、click-to-focus を 2D 対応 |
| Task 5 fix | `c0ad1b1` | `cursor_pixel_pos` に active pane offset 追加 → IME 候補ウィンドウが正しい pane 上に開く |

**総変更:** 8 commits、~800 行 (app.rs / cli.rs / main.rs / renderer.rs / lib.rs)

---

## Findings

### 実行環境

| 項目 | 値 |
|---|---|
| 実施日 | 2026-09-10 |
| Host | DANDY |
| OS | Microsoft Windows 11 Pro 10.0.26200 |
| CPU | AMD Ryzen 7 5800X 8-Core Processor (8 cores / 16 logical) |
| RAM | 63.9 GB |
| noriba commit | c0ad1b1 (HEAD of spike/poc-d-multi-session-window) |

**QA 方法:** 洋一郎さん実機で release build を対話的に手動確認。各モード起動 → 3 判定軸を目視 + キー入力 / マウス操作で検証。

### モード A: Tabs (`--sessions 10 --layout tabs`)

**QA 結果 (2026-09-10 洋一郎さん実施):** ✅ **3 判定軸すべて pass**

- ✅ render 正しさ: 起動時 session-00 全画面、Ctrl+Tab / Alt+N で切替時 active session が全画面 render
- ✅ input routing: active session でのみ echo される、非 active は静か
- ✅ pty output 保持: 非表示 session (session-01 で `1..30 | ... Start-Sleep 1` loop) の出力が Terminal buffer に accumulate、切替時に scrollback で全 30 行見える

**発見された制約:** なし。Tabs mode は現行構成でそのまま v0.2 実装の base として使える品質。

### モード B: SplitH (`--sessions 2 --layout split-h`)

**QA 結果 (2026-09-10 洋一郎さん実施、Task 4 fix 後):** ✅ **3 判定軸すべて pass**

- ✅ render 正しさ: 左右 2 分割、pane 間に selection_bg 色の細い縦 seam、active pane 上端に 3px default_fg 色 focus indicator
- ✅ input routing: active pane にのみキー入力が届く、click で focus 遷移、Ctrl+Tab / Alt+1..2 も動作
- ✅ pty output 保持: (Tabs と共通の pump ロジック経由)
- ✅ 日本語 IME 未確定文字が active pane の caret 位置に preedit として表示 (下線 + target converted の反転背景)

**初回 QA で見つかった問題 (Task 4 fix commit で解消):**
1. `Ctrl+Tab` で active_idx は切り替わるが視覚的変化なし (両 pane cursor が同時 blink していたため)
2. 非 active pane にもカーソルが blink していた
3. Split mode で IME 未確定文字が表示されない (draw_split_h で composition を意図的に skip していた)

修正:
1+2: draw_grid_layout で active pane のみ cursor 描画 + active pane 上端に focus indicator strip
3: `paint_composition_overlay` に `pane_col_offset` を追加、active pane の composition のみ描画

### モード B: Grid 2x2 (`--sessions 4 --layout grid`)

**QA 結果 (2026-09-10 洋一郎さん実施、Task 5 fix 後):** ✅ **3 判定軸すべて pass**

- ✅ render 正しさ: 4 pane が 2x2 grid で render、pane 間に十字 seam、active pane に focus indicator
- ✅ input routing: マウスクリックで 4 pane 間 focus 遷移、Ctrl+Tab で 0→1→2→3→0 巡回、Alt+1..4 index 指定
- ✅ pty output 保持: (Tabs / SplitH と共通)
- ✅ 全 4 pane で日本語 IME 動作

**初回 QA で見つかった問題 (Task 5 fix commit で解消):**
- 下段の pane (session-02, 03) で日本語変換候補ウィンドウの表示位置がずれていた
- 原因: `cursor_pixel_pos()` が active session の cursor coord (pane-local) だけで pixel を計算、pane の grid offset を考慮していなかった
- 修正: `active_pane_cell_offset()` helper を追加、Tabs → (0,0)、SplitH → (gc × per_pane_cols, 0)、Grid → (gc × per_pane_cols, gr × per_pane_rows)、`cursor_pixel_pos` で合成

---

## 判定

- [x] **✅ 現行 Direct2D + DirectWrite + Win32 構成で multi-session (Tabs / SplitH / Grid) UI が成立**
- [ ] ⚠️ 一部懸念あり
- [ ] ❌ 現構成では multi-session UI 困難、framework 変更 (PoC-A) を先に実施

**判定根拠:**
1. 3 モードすべてで判定 3 軸 (render / input routing / pty output 保持) が pass
2. Refactor による regression なし (単一 session 動作は Tabs mode で維持、既存 88 tests pass)
3. IME 対応も Split / Grid で動作、候補ウィンドウ位置も正しい
4. Renderer への追加 (`draw_grid_layout` + `PaneView`) は既存 `draw()` に非破壊
5. Click-to-focus、キーボード切替、visual focus indicator の基本 UI が揃った
6. Layout enum で今後 SplitV や動的 split を追加する余地がある (拡張性 OK)

**次のステップ (roadmap 順):**
1. **PoC-C**: thumbnail 描画 — 非 active pane の縮小プレビューを sidebar / gallery に出す UI。現 draw_grid_layout の render 単位を "実サイズ" だけでなく "縮小 offscreen" にも展開する必要
2. **PoC-A**: UI framework 選定 — PoC-B/C/D の findings を踏まえ、現構成継続 vs Slint / iced / winit + wgpu 等への移行を判断
3. **v0.3.0 spec**: PoC 3 本を統合、multi-terminal workspace の詳細設計

---

## 発見された制約と v0.3 本実装への持ち込み事項

### Spike scope として意図的に out of scope

**1. Window resize での pane cols/rows 再計算 (未対応):**
- 現状: 起動時に `App::new_multi` が `per_pane_cols = total_cols / grid_cols`、`per_pane_rows = total_rows / grid_rows` で各 session を spawn し固定
- Resize すると window client area は変わるが session の cols/rows は不変 → cell が余白 or はみ出し
- v0.3: `App::resize` で active layout を見て全 session の resize() を呼ぶ、pane 間分配を再計算

**2. Split/Grid モードでの text selection (Tabs のみ):**
- 現状: `try_focus_pane_at_pixel` で非 active pane クリック → focus 切替のみ、selection は begin しない
- Active pane 内 click は selection begin するが、`pixel_to_cell` が window global 座標のまま (pane offset を引かない) → col が pane cols を超える wrong 値
- v0.3: `pixel_to_cell` に active pane offset を導入 + non-active pane click でも selection 開始できるようにする (focus 切替 + pane-relative pixel_to_cell)

**3. 動的 pane 追加/削除 (未対応):**
- 現状: `App::new_multi` で N を確定、以降 sessions.len() は不変
- v0.3: "Split current pane vertically/horizontally" キーバインド、pane close、layout tree (nested split) の導入

**4. Split の n が 2 以外 (未検証):**
- 実装上 `SplitH(n)` で n 可変だが、QA は n=2 のみ
- Grid も 2x2 のみ、任意 rows × cols への拡張は未検証

**5. Composition overlay in Split/Grid は active pane のみ (仕様として妥当):**
- Non-active pane で IME 入力するシナリオはないので、active のみで正しい

### Spike 実装中に発見した副次的知見

**1. Session が最初から Vec<Session> for tabs を想定した設計だった:**
- `noriba-gui/src/session.rs` doc に "Keeping it Win32-free lets `noriba-gui` grow a `Vec<Session>` for tabs without further churn" と記載あり
- 実際に refactor してみて、Session 側の変更ゼロで Vec 化できた (App 側の 43 箇所の `self.session.*` → `self.active_mut().*` 置換のみ)
- 設計時の見通しが正しかった

**2. Rust の disjoint-field borrow が method chain で失われる問題:**
- `let rows = self.active_mut().visible_rows(); ...; self.renderer.draw(...)` は E0499 (`self` を二重借用)
- 修正: `let s = &self.sessions[self.active_idx]; ...` と field 直接アクセスに変えると Rust が disjoint field borrow を認識
- 教訓: multi-field 借用が想定される場面では accessor method を避けて field を直接借りる方が safer (production code の render 経路で応用可能)

**3. `#[cfg(target_os = "windows")]` の tests が例外的に main.rs で ok:**
- `main.rs` は `#![cfg(target_os = "windows")]` gate 内なので、その中の `#[cfg(test)]` mod も Windows でのみ compile/run
- session_shortcut_tests 8 個を追加、96 test pass (元 88 + 追加 8)

**4. `Ctrl+Tab` を app-level で intercept する必然性:**
- TAB キーは PSReadLine 等が line completion に使う → shell に届く前に app が swallow する必要
- 実装した `is_next_session_shortcut` / `is_prev_session_shortcut` / `alt_number_session_index` は pure fn で unit test 可能 → v0.3 本実装でそのまま流用可能

**5. Renderer::draw_grid_layout の generalization は clean だった:**
- SplitH(n) は `draw_grid_layout(panes, 1, n, active_idx)` の特殊ケース
- Task 4 で `draw_split_h` を単独実装、Task 5 で `draw_grid_layout` に一般化する形にした
- `draw_split_h` は wrapper として残し、後方互換性を維持

**6. Focus indicator の設計:**
- 当初「active pane 全周 border」も検討したが、cell content を隠す量が多い
- 採用: **3-pixel 高の horizontal top strip** in default_fg 色 → 目立つが cell content の欠損は 3 px 分だけ
- v0.3 では theme に "active_border" 色を追加、border の位置 (top / bottom / full frame) を config 化する余地あり

### Production 側で気になった点

**1. `cursor_pixel_pos` を pane-aware にした influence:**
- 単一 pane (Tabs) では従来通り (0, 0) offset なので regression なし
- Split / Grid でも正しい pixel を報告 → IME 候補ウィンドウがどの pane でも入力位置に正しく開く
- 副次: `composition_char_pixel_pos` は `cursor_pixel_pos` を base にしているので自動的に正しくなる

**2. Non-visible sessions の pty pump は毎 frame 全 N 走る:**
- N=10 (Tabs) でも各 session が high output でない限りコスト小さい
- PoC-B の bench で「N=10 normal load でも fps 影響なし」を確認済み
- v0.3 で N=15+ / 高負荷 session が並ぶ状況なら optimization 検討 (idle detection、skip pumping if no wake) — 現時点で不要

**3. `paint_composition_overlay` の too_many_arguments (9 args):**
- clippy default 7 を超えたので `#[allow(clippy::too_many_arguments)]` を付けた
- 「pane_col_offset + pane_row_offset の追加分」で肥大化した
- v0.3 で PaneView と同様に CompositionSpec 構造体化するとよい

**4. 日本語入力の候補ウィンドウ位置 bug (Task 5 で発見):**
- Regression source: 元の `cursor_pixel_pos` は single-pane 前提で pane offset を無視していた
- Task 4 (Split) では pane_col_offset のみだが row=0 (SplitH) だったため下の pane がなく発覚しづらかった
- Grid の下段 pane で初めて `pane_row_offset` の欠落が可視化された
- 教訓: **座標変換は最初から N-D で設計しておく**方が bug 混入余地少ない

---

## Self-Review (writing-plans skill 準拠)

**1. Spec coverage:** 判定 3 軸 (render / input routing / pty output 保持) すべてに対し、Tabs / SplitH / Grid の 3 モードで実装と QA 完了。各モードで洋一郎さんの実機 QA で pass 確認済み。

**2. Placeholder scan:** すべての commit がテスト green、fmt clean、clippy `-D warnings` clean。TBD / TODO 残なし。

**3. Type consistency:** `PaneView<'a>`, `Layout`, `LayoutArg` の名前 / フィールドは全 crate で一貫。`draw_grid_layout(panes, grid_rows, grid_cols, active_idx)` の signature は Renderer / App / main で整合。`active_pane_cell_offset() -> (u16, u16)` は cursor_pixel_pos で使用。

**4. Global Constraints 遵守:**
- production コード変更あり (Task 1 の refactor は必然、noriba-render に `PaneView` + `draw_grid_layout` を追加、noriba-gui の `App` を Vec 化) — spike branch に保管、main への merge は洋一郎さんの判断待ち
- windows-rs =0.58.0 pin 遵守
- Windows only ✅
- clippy warnings zero ✅
- Conventional Commits (`feat(gui):` / `fix(gui):`) ✅

問題なし。spike GO 判定で PoC-C に進める状態。

---

## PR 化判断

- PR 化しない (spike branch のまま保管、洋一郎さん指示通り)
- v0.3.0 本実装で必要になったら spike branch から cherry-pick or 参考実装として活用
- findings は本 doc に保管、v0.3 spec 執筆時に参照
