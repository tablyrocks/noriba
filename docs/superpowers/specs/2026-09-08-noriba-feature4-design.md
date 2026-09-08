# noriba 絵文字 cell 幅整合 (Grapheme Cluster + DSR/CPR) 設計書

**作成日:** 2026-09-08
**対象バージョン:** v0.2.0 Feature 4
**Status:** Draft (brainstorming 完了、implementation plan 待ち)

**関連ドキュメント:**
- 上位 design doc: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11
- v0.2.0 plan: [`docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`](../plans/2026-09-07-noriba-v0.2.0.md)
- 材料集めメモ (Phase A-D): scratchpad `feature4-materials.md` (session-local、内容は本 doc に集約済み)

---

## 1. Goal

**Claude Code の出力 (絵文字大量) を含む TUI テキストを noriba 上で正しく表示できるようにする。**

具体的には、以下の症状を noriba 内部の grid + render 整合の見直しで解消する:

- **(b)** BMP presentation emoji (`✨` `❤` 等) の glyph が隣接 cell に spill
- **(c)** ZWJ sequence (家族絵文字 `👨‍👩‍👧‍👦`)、skin tone modifier (`👋🏽`)、regional indicator (`🇯🇵`) が構成要素ごとに独立 cell に爆散
- **(d)** VS16 (`\u{FE0F}`) / VS15 (`\u{FE0E}`) が独立 cell を占有して不可視/空白として描画
- **(f)** `\E[6n` (Cursor Position Report) 未応答による WSL bash readline の redraw 混乱

現状の noriba は `unicode-width` crate + scalar 単位の Cell モデルで動作しており、絵文字 sequence をまとめて扱えない。本 Feature で **Cell 型に grapheme cluster を保持できる構造を導入**し、あわせて **Terminal → PTY 応答インフラを整備**して `\E[6n` に応答する。

## 2. Non-goals

以下は本 Feature の**対象外** (Q1 で「noriba マスター (Unicode 準拠)」を選んだ結果として shell 側での吸収を期待する症状、または v0.3+ 送り):

- **(a)** カーソル位置ドリフト (shell が絵文字を width=1 と数え、noriba が width=2 と数える不一致) — Q1 の哲学上、noriba は Unicode 準拠を貫く。shell 側で吸収されない場合は既知の残課題
- **(e)** shell 別の挙動差 (PS5 vs PS7 vs WSL bash の width 解釈差) — 同上
- **(g)** flag 等での cursor prompt 越境 — 同上
- **shell との整合を目的とした `\E[6n` 応答内容の "shell 妥協" 変換** — CSI 仕様通り grid の 1-based 座標をそのまま返す
- **DirectWrite advance-based 動的 width 判定** — 未知の絵文字が natural width > 2 cell の場合に spill する可能性は既知だが、発生源が稀のため v0.3+ で対応検討
- **`\E[?6n` (DECXCPR) や primary/secondary DA (`\E[c`, `\E[>c`)** — 他の DSR/DA バリアントは v0.3+ で個別対応
- **CJK ambiguous width (`※` 等)** — `unicode-width` の既定判定に従う、config 化は v0.3+
- **Font fallback の chain 拡充** — Feature 8 で対応済みの `SetLineSpacing UNIFORM` を維持、Segoe UI Emoji で描けない絵文字は notdef 表示
- **`noriba-config` / `noriba-input` / `noriba-pty` への変更** — 変更範囲は `noriba-terminal` / `noriba-render` / `noriba-gui` の 3 crate に限定

## 3. Background

Feature 4 の必要性は v0.1.0 Feature 8 (font rendering polish) の manual QA 中 (2026-09-06) に発見。詳細:

- **症状 (a)(b)** は v0.1.0 plan `docs/superpowers/plans/2026-09-05-noriba-v0.1.0.md:570-579` に pre-existing bug として記載
- 2026-09-08 に材料集め (Phase A-D) を実施:
  - **Phase A (静的調査)**: `unicode-width = 0.1.14` pinned、3 crate 8 サイトで width 判定、テスト 0 件、`handle_print_byte` が Unicode scalar 単位で Cell 割当していることを確認
  - **Phase B (動的調査)**: emoji-test.txt 9 group × 3 shell (PS7/PS5/WSL) で実測、症状 (a)-(g) 全 7 種類を確認
  - **Phase C (プロトコル層)**: `\E[6n` は `handle_csi` の `_ => {}` に落ちて silent drop、Terminal → PTY 応答パス自体が存在しないことを確認
  - **Phase D (参照調査)**: `unicode-width` 0.1.14 → 0.2.0 の差分は `\n` の扱いのみ (emoji 挙動は同一)、Windows Terminal 側も同種問題を長期未解決 (issue #8970 / #14702 / #16852)

### 3.1 症状カタログ (Phase B 実測結果より)

| # | 症状 | 根本原因レイヤ | 影響 shell |
|---|---|---|---|
| (a) | カーソル位置ドリフト | shell と grid の width 判定不一致 | 全 shell (パターン差あり) |
| (b) | glyph が隣接 cell に spill | BMP presentation emoji の unicode-width=1、glyph 実幅 ~2 cell | 全 shell |
| (c) | ZWJ/複合絵文字爆散 | scalar 単位 Cell 割当、grapheme cluster 無視 | 主に WSL (PS7 は視覚偶然で隠蔽) |
| (d) | VS16/VS15 単独描画 | `.max(1)` で VS が width=1 化 → 独立 cell 占有 | 全 shell |
| (e) | shell 別の挙動差 | PS5/PS7/WSL で幅解釈が違う | PS5 vs PS7 (G1 で顕著) |
| (f) | readline redraw 重複 | `\E[6n` 未応答 → readline 誤動作 | WSL bash readline 特有 |
| (g) | プロンプト越境 | width 不一致 + shell 側 stopper 想定崩れ | G7 (flag) で顕著 |

**利用シーン重要事実**: 洋一郎さんは絵文字を自分では入力せず、**Claude Code の出力に含まれる絵文字を読む** ユースケースが主。従って優先度は (b) 🔥最優先 > (c) 🔥高 > (d) 高 > (f) 中 > (a)(g) 低。

## 4. 設計判断サマリ

brainstorming で確定した論点と結論を並記 (詳細は §5-10)。

| # | 論点 | 結論 |
|---|---|---|
| 4.1 | Truth source 哲学 | **noriba マスター (Unicode 準拠)** — shell との不一致は shell 側での吸収を期待 |
| 4.2 | Grapheme cluster 導入 | **Full 対応** — `unicode-segmentation` 導入、Cell 型に cluster leader `text` フィールド追加 |
| 4.3 | `\E[6n` 応答インフラ | **Feature 4 に同梱** — Terminal→PTY 応答パスは今後の VT 応答系 (DA/DECRQM/XTGETTCAP) の共通基盤 |
| 4.4 | 実装アーキテクチャ | **Approach 2: Layered incremental** — 4 stage 独立 commit、各 stage で `cargo test/clippy` + 手動 QA を回す |

## 5. スコープ

Q1-Q4 の決定から論理的に導かれる scope:

**Feature 4 で解決する症状**: (b) glyph spill、(c) sequence 爆散、(d) VS 単独描画、(f) readline redraw 重複
**Feature 4 で解決しない症状**: (a) cursor drift、(e) shell 差、(g) prompt 越境 — Q1 の哲学上、shell 側での吸収期待

## 6. アーキテクチャ

3 crate 横断で以下の責務配分:

```
┌─────────────────────────────────────────────────────────────┐
│ noriba-terminal (OS 非依存)                                   │
│  ・Cell 型拡張: text: Option<Arc<str>> を追加、!Copy 化       │
│  ・handle_print_byte: chars() → graphemes(true) に変更        │
│  ・print_cluster(&str): NEW cluster 単位 print API            │
│  ・cluster_cell_width(&str) -> u16: NEW 幅判定 helper         │
│    (VS15/VS16/emoji_presentation/regional/fallback の 5 段階)  │
│  ・handle_csi 拡張: b'n' 節追加 (DSR/CPR 応答)                 │
│  ・out_buffer: Vec<u8> + drain_out() -> Vec<u8> API 追加       │
│  ・UTF-8 buffer 拡張: 末尾 cluster 未完 (ZWJ/RI) は継続        │
└─────────────────────────────────────────────────────────────┘
                          ↑ (read state)          ↓ (drain)
┌─────────────────────────────────────────────────────────────┐
│ noriba-gui                                                    │
│  ・Session::drain_terminal_out() -> Vec<u8> API 追加          │
│  ・App::pump_pty の末尾で drain → pty.write に橋渡し          │
└─────────────────────────────────────────────────────────────┘
                          ↑ (read Cell)
┌─────────────────────────────────────────────────────────────┐
│ noriba-render (Windows-only)                                  │
│  ・TextEngine::draw_cluster(text: &str, ..., span): NEW method │
│  ・Renderer::draw の fg pass / cursor pass で分岐:            │
│    cell.text.is_some() → draw_cluster、else → draw_char       │
│  ・continuation cell (ch=' ', text=None) は既存通り skip       │
└─────────────────────────────────────────────────────────────┘
```

### 6.1 データフロー (絵文字 print)

```
PTY bytes → Parser::Print(b)
  → Terminal::handle_print_byte → UTF-8 buffer 溜め
  → str::from_utf8 成功時、graphemes(true) で cluster 分解
  → 末尾 cluster が「まだ伸びうる」なら buffer 継続、それ以外は確定
  → 各 cluster を Terminal::print_cluster(&str) に投げる
  → cluster_cell_width で 1 or 2 cell を決定
  → leader cell に Cell { ch: cluster.先頭, text: Some(cluster.into()), ... }
  → width == 2 なら次 cell を Cell::default() (continuation)
  → cursor_col += width
```

### 6.2 データフロー (CPR 応答)

```
PTY bytes → Parser::Csi { params=[6], final=b'n' }
  → Terminal::handle_csi マッチ b'n'
  → param == 6 → write_cpr() (b"\x1b[<row+1>;<col+1>R" を out_buffer に push)
  → param == 5 → out_buffer.extend(b"\x1b[0n") (device status OK)
  → 次の App::pump_pty で session.drain_terminal_out() → pty.write(bytes)
```

### 6.3 データフロー (描画)

```
Renderer::draw の per-cell loop
  → cell.text.is_some() → TextEngine::draw_cluster(&text, x, y, brush, span)
  → cell.text.is_none() && cell.ch != ' ' → TextEngine::draw_char(ch, x, y, brush, span)
  → continuation cell (ch=' ') → skip
```

## 7. データモデル: Cell 型拡張

### 7.1 変更前

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}
```

### 7.2 変更後

```rust
#[derive(Clone, Debug, PartialEq, Eq)]  // Copy を削除
pub struct Cell {
    /// Leading Unicode scalar for the cluster. For single-scalar cells
    /// (ASCII / CJK / continuation) this is the only content; for multi-
    /// scalar clusters `text` holds the full sequence and this field
    /// keeps the first scalar for compatibility with cursor / SGR /
    /// selection paths that only need one character to reason about.
    pub ch: char,

    /// Full grapheme cluster text when the cell holds more than one
    /// scalar (VS16/VS15, ZWJ sequence, skin tone modifier, regional
    /// indicator pair). `None` for single-scalar cells and continuation
    /// cells to save allocation on the common path. Shared via `Arc`
    /// because the grid is cloned on reflow / resize.
    pub text: Option<Arc<str>>,

    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}
```

### 7.3 選択理由

- **`Arc<str>`**: reflow / resize で全 cell を clone するため、cluster 保持セルの clone がゼロコストになる (`Rc<str>` は Terminal を跨いだ send を想定して避け、`String` / `Box<str>` は clone 時 allocation 発生、`SmallString<32>` は crate 追加コスト大)
- **`Option`**: 単一 scalar cluster (`A`, `あ`, `🌈` など) では `None` にして allocation 回避、`Some` は本当に 2 scalar 以上が必要な場合のみ
- **`!Copy`**: Cell 値渡し箇所 10〜20 サイトを借用に置き換え。mechanical な機械変換で対応可能

### 7.4 Cluster 幅判定

```rust
/// Cell width for a grapheme cluster. Cascades through:
///   1. VS15 (U+FE0E) forces text presentation → 1 cell
///   2. VS16 (U+FE0F) forces emoji presentation → 2 cells
///   3. First scalar has emoji_presentation=Yes (per unicode-properties `UnicodeEmoji::emoji_status`) → 2 cells
///   4. Cluster is a regional indicator pair (flag) → 2 cells
///   5. Fallback to unicode-width on the first scalar
fn cluster_cell_width(cluster: &str) -> u16 {
    let mut chars = cluster.chars();
    let first = chars.next().unwrap_or(' ');
    let rest: String = chars.collect();
    if rest.contains('\u{FE0E}') { return 1; }
    if rest.contains('\u{FE0F}') { return 2; }
    if matches!(first.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent) { return 2; }
    if is_regional_indicator_pair(cluster) { return 2; }
    char_cell_width(first) // existing helper: unicode-width + .max(1)
}
```

## 8. 実装 Stage 別プラン

### Stage 1: Terminal→PTY 応答インフラ + `\E[6n` 応答

**Deliverable**: shell からの `\E[6n` に正しく応答。既存絵文字挙動は不変。

**Files**:
- `crates/noriba-terminal/src/terminal.rs`
  - `Terminal` に `out_buffer: Vec<u8>` フィールド追加
  - `Terminal::drain_out(&mut self) -> Vec<u8>` API (mem::take)
  - `Terminal::write_cpr(&mut self)` private helper
  - `handle_csi` の match に `b'n'` 節追加 (param=6 → CPR、param=5 → `\x1b[0n`)
- `crates/noriba-gui/src/session.rs`
  - `Session::drain_terminal_out(&mut self) -> Vec<u8>` (委譲)
- `crates/noriba-gui/src/app.rs`
  - `App::pump_pty` 末尾で drain → 空でなければ `pty.write(bytes)`

**Tests** (詳細は §9):
- L1 CPR unit tests (origin / after H / after print / DSR 5 / empty drain)

**Success gate**: `cargo test -p noriba-terminal` 緑 + `clippy` 緑 + WSL 起動時 bash プロンプトが崩れなくなる (症状 (f) 目視解消)

**Commit**: `feat(terminal,gui): implement DSR/CPR (\E[5n / \E[6n) with terminal-to-pty response pipe`

### Stage 2: unicode-segmentation 導入 + Cell 型拡張

**Deliverable**: Cell が `!Copy` になり `text: Option<Arc<str>>` を保持。cluster 情報は grid にあるが renderer 未使用なので **視覚挙動は Stage 1 と同一**。

**Files**:
- `Cargo.toml` (workspace)
  - `unicode-segmentation = "1.11"`, `unicode-properties = { version = "0.1", features = ["emoji"] }` を `[workspace.dependencies]` に追加
- `crates/noriba-terminal/Cargo.toml`: 上記 2 crate を pull
- `crates/noriba-terminal/src/cell.rs`: `Copy` を削除、`text: Option<Arc<str>>` 追加
- `crates/noriba-terminal/src/terminal.rs`:
  - `Terminal::print_cluster(&mut self, cluster: &str)` 追加
  - `handle_print_byte`: `graphemes(true)` に切り替え + 末尾 cluster 未完判定 (§10.1)
  - `cluster_cell_width` + `is_regional_indicator_pair` helper 追加
  - Cell 値渡し → 借用への機械変換 (10〜20 サイト)
- `crates/noriba-terminal/src/grid.rs`, `screen.rs`: Cell clone の明示化
- `crates/noriba-render/src/renderer.rs`: Cell 借用置き換えのみ (~5 サイト、cluster 描画未実装)
- `crates/noriba-terminal/src/selection.rs`: `extract_row_slice` を cluster-aware に (leader の `text` 優先)

**Tests**:
- L1 cluster width table tests (ASCII/CJK/EAW=W emoji/BMP presentation/VS16/VS15/ZWJ/skin tone/regional/control/empty)
- L2 integration tests: family / VS16 / regional / ASCII を feed → snapshot 検査

**Success gate**: `cargo test --workspace` 全緑 + `clippy` 緑 + noriba 起動時に絵文字が **Stage 1 と同じ挙動** (視覚 regression なし)

**Commit**: `refactor(terminal): store grapheme clusters in Cell.text via unicode-segmentation`

### Stage 3: Renderer cluster-aware 化

**Deliverable**: renderer が leader cell を検出して `text` を描画。**ここで視覚的に (b)(c)(d) 解消**。

**Files**:
- `crates/noriba-render/src/text.rs`
  - `TextEngine::draw_cluster(&self, ctx, text: &str, x, y, brush, cell_span)` 追加
  - 内部で `HSTRING::from(text)` + `DrawText` (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`)
- `crates/noriba-render/src/renderer.rs`:
  - fg pass の per-cell loop で cluster / char 分岐
  - cursor pass の re-stamp 側も同分岐
  - `UnicodeWidthChar::width` 再計算を廃止、`cell.text.as_ref().map(cluster_cell_width).unwrap_or_else(|| char_cell_width(cell.ch))` で span 計算

**Tests**:
- L3 Windows smoke test: `draw_cluster` が family emoji で panic しない

**Success gate**: 全 test 緑 + noriba GUI で emoji-test.txt G2/G3/G5/G6/G7 が正しく描画

**Commit**: `feat(render): draw grapheme clusters via TextEngine::draw_cluster`

### Stage 4: Testing + Manual QA polish

**Deliverable**: docs 更新、regression test 追加、emoji-test.txt を docs 配下に取り込み、v0.2.0 plan の Feature 4 状態を「✅ 完了」に更新。

**Files**:
- `docs/manual-qa-v0.2.0.md`: Feature 4 セクション追加 (9 group × 3 shell = 27 セル、+ regression QA)
- `docs/emoji-test.txt`: scratchpad から repo docs 配下に移動
- `crates/noriba-terminal/tests/emoji_cluster.rs`: 主要 group の integration test 7 ケース
- `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`: Feature 4 の状態を「✅ 完了」に更新

**Success gate**: 洋一郎さんが emoji-test.txt を全 shell で流して全 group 緑報告、CI 全緑

**Commit**: `docs: mark v0.2.0 Feature 4 (emoji cluster width) complete`

### 8.1 中間状態の「悪化しない」保証

| Stage | 中間状態の視覚挙動 | 保証 |
|---|---|---|
| Stage 1 完了 | 絵文字挙動 = Stage 0 と同一 | 追加のみ、既存パス touch なし |
| Stage 2 完了 | 絵文字挙動 = Stage 1 と同一 (renderer 未更新) | cluster 情報 grid にあるが renderer 未使用、既存 ch パスで描画継続 |
| Stage 3 完了 | 症状 (b)(c)(d) 解消、視覚的大幅改善 | Stage 2 の cluster 情報を使うのみ、regression なし |
| Stage 4 完了 | 変化なし (docs + tests のみ) | — |

## 9. テスト戦略

4 レイヤ構成:

### 9.1 L1: Pure logic unit tests (in-source)

**場所**: `crates/noriba-terminal/src/terminal.rs` の `mod cluster_tests` (Stage 2 で追加) と `mod cpr_tests` (Stage 1 で追加)

**Cluster width table** (Stage 2、各カテゴリ最低 1 ケース):
- `"a"` → 1 (ASCII), `"あ"` → 2 (CJK Wide), `"🌈"` → 2 (EAW=W emoji)
- `"✨"` → 2 (BMP presentation via `unicode-properties` `EmojiStatus`)
- `"❤\u{FE0F}"` → 2 (VS16 強制 wide), `"❤\u{FE0E}"` → 1 (VS15 強制 text)
- `"👨\u{200D}👩\u{200D}👧"` → 2 (ZWJ family)
- `"👋\u{1F3FD}"` → 2 (skin tone), `"🇯🇵"` → 2 (regional)
- `"\u{0007}"` → 1 (control fallback), `""` → 1 (defensive)

**CPR** (Stage 1):
- `\E[6n` at origin → `b"\x1b[1;1R"`
- `\E[10;20H\E[6n` → `b"\x1b[10;20R"`
- `hello\E[6n` → `b"\x1b[1;6R"`
- `\E[5n` → `b"\x1b[0n"`
- 応答無しなら `drain_out().is_empty() == true`

### 9.2 L2: Terminal integration tests

**場所**: `crates/noriba-terminal/tests/emoji_cluster.rs` (NEW、Stage 2 で追加)

**戦略**: byte を feed → grid の cell を直接検査。renderer は絡めない。

**新規 test 用 API**: `Terminal::cell_at(row: u16, col: u16) -> &Cell` を `pub(crate)` or `#[cfg(test)]` gate で追加

**テストケース**: family ZWJ / VS16 / VS15 / ASCII / regional / skin tone / CJK の 7 ケース

### 9.3 L3: Windows-only smoke tests

**場所**: `crates/noriba-render/tests/device_smoke.rs` (既存、Stage 3 で追加)

**戦略**: `draw_cluster` を実際の DirectWrite で呼び panic しないことを確認 (視覚検証は Manual QA 側)

### 9.4 L4: Manual QA

**場所**: `docs/manual-qa-v0.2.0.md` に Feature 4 セクション追加 (Stage 4 で完成)

**構成**:
- **絵文字 QA**: 9 group × 3 shell (PS7/PS5/WSL) = 27 セル
- **Regression QA**: Feature 1 (固定 grid CJK 8×1 layout)、Feature 2 (DECTCEM cursor 切替)、Feature 3 (vim/less TUI 動作)、Feature 5 (PS7/PS5 起動)

### 9.5 依存 crate の pinning

- `unicode-segmentation = "1.11"` — 1.x の major stability 保証、minor upgrade OK
- `unicode-properties = { version = "0.1", features = ["emoji"] }` — 0.x で API 安定、`emoji` feature を有効にして `UnicodeEmoji` trait + `EmojiStatus` enum + free predicates を利用可能に
- `unicode-width = "0.1"` — 既存維持 (ASCII/CJK/制御文字判定に依然使用)

## 10. Edge cases & error handling

### 10.1 UTF-8 buffer cluster 早期分割 (Critical)

**問題**: `handle_print_byte` が UTF-8 完成時点で `graphemes(true)` すると、次バイトが現在の cluster を伸ばす場合 (ZWJ / 対の regional indicator) に早期分割されてしまう。

**対策**: `graphemes(true).collect()` の末尾 cluster が「まだ伸びうる」場合は buffer に残す:

```rust
fn is_cluster_potentially_incomplete(cluster: &str) -> bool {
    let last_char = cluster.chars().last().unwrap_or(' ');
    if last_char == '\u{200D}' { return true; }       // ZWJ 継続待ち
    if is_regional_indicator(last_char) && cluster.chars().count() == 1 {
        return true;                                    // RI 単独 → 対待ち
    }
    false
}
```

**UTF-8 buf の cap**: 現状 4 → 32 に拡張 (family + skin tone で ~20 byte になるため)

**限界**: VS16 待ちのタイムアウト概念はないので、shell が emoji 単独を送信して停止した場合 cluster が確定しない可能性がある。実運用では shell は 1 chunk で emoji + VS16 を纏めて送るため許容。

### 10.2 その他 edge case とハンドリング

| # | 状況 | 挙動 | ログ |
|---|---|---|---|
| 10.2.1 | cluster width > cols (病理サイズ) | width = cols で clip、無限ループ防止 | `debug!` |
| 10.2.2 | VS が emoji 以外に付く (`A\u{FE0F}` 等) | grid 予約 2 cell、描画は DirectWrite が判断 (実質 1 cell + 空白) | none (稀ケース、Known limitations 記載) |
| 10.2.3 | `\E[6n` を pty closed 状態で受信 | `pty.write` 失敗 → drop response、noriba は panic せず | `warn!` |
| 10.2.4 | out_buffer 無制限成長 (4KB 超) | 新規 write を drop | `warn!` (1 度) |
| 10.2.5 | UTF-8 buf 32 byte 超で未完 | buf clear、次バイトから再開 | `debug!` |
| 10.2.6 | 未知 DSR/DA バリアント (`\E[?6n`, `\E[c` 等) | silent drop | `debug!` |
| 10.2.7 | Malformed grapheme / 単独 ZWJ・VS | `.max(1)` フォールバックで 1 cell 化 | none |
| 10.2.8 | CPR 応答時の座標 | 常に 1-based (`cursor_row + 1`, `cursor_col + 1`) | — |
| 10.2.9 | scrollback 内 cursor での CPR | live viewport 相対で返す (追加ロジック不要) | — |
| 10.2.10 | Alt screen 時の CPR | `active_screen()` を経由するので自動対応 | — |
| 10.2.11 | Bracketed paste の絵文字 | 描画は shell が echo した bytes 経由、既存挙動不変 | — |

## 11. Known Limitations

Feature 4 完了時点で残る未解決事項 (v0.3+ で対応検討):

1. **Non-emoji + VS16 path**: `A\u{FE0F}` などで grid 予約 2 cell、DirectWrite 描画 1 cell の gap (稀ケース)
2. **VS16 待ちタイムアウトなし**: shell が emoji 単独送信して停止した場合、cluster 確定せず描画遅延
3. **DirectWrite advance-based 動的 width**: 未導入、未知の絵文字で natural width > 2 cell の場合 spill する可能性
4. **CJK ambiguous width (`※` 等)**: `unicode-width` の既定判定に従う、config 化は v0.3+
5. **shell との width 認識不一致 (症状 (a)(e)(g)) — bash readline redraw duplication under WSL**: shell (WSL 上の bash、glibc wcwidth 準拠) と noriba が cluster 幅の判定で食い違うと、bash の readline 再描画により入力先頭の N cluster が視覚的に重複表示される。2026-09-08 manual QA (`docs/manual-qa-v0.2.0.md` Feature 4 QA table) での実測:
   - ZWJ family: bash は 8 cell (2+0+2+0+2+0+2) と数えるが noriba は 2 cell → 6 cell の gap → 重複描画が発生
   - VS16 emoji: bash は 1 cell (base+VS16) と数えるが noriba は 2 cell → cluster ごとに 1 cell の gap
   - VS15 emoji: VS16 と同様の食い違いパターンが起こりうる (VS15 自体は wide を強制しないため noriba は正しく 1 cell と判定するが、bash 側の誤カウントは残る)
   - Flag (RI pair): bash は 4 cell と数えるが noriba は 2 cell → 2 cell の gap
   - Skin tone: bash は 2 cell (base + modifier を width 0 として) と数え、noriba も 2 cell → **両者一致、重複描画は観測されず**
   根本原因は Q1 (noriba がマスターとして幅を判定する) の設計方針: noriba は Unicode/emoji-aware ルールで幅を判定するが、shell の wcwidth は legacy な判定ロジックであるため乖離が生じる。Q1 を覆さない限り Feature 4 のスコープ内では修正不可能、shell 側で吸収されない場合は既知残課題として扱う。
6. **DA / DECRQM / XTGETTCAP 等の他 CSI 応答**: v0.3+ で個別対応
7. **Bare BMP emoji without VS16 (`EmojiOther` codepoints) の glyph spill**: 例として ❤ (U+2764)、★ (U+2605)、☂ (U+2602)、✂ (U+2702) が該当。`cluster_cell_width` は `unicode_properties::EmojiStatus` を参照し `EmojiPresentation*` 系 variant のみを width=2 として扱うが、これらの BMP codepoint は `EmojiStatus::EmojiOther` (Emoji=Yes, Emoji_Presentation=No) に分類されるため `char_cell_width` にフォールバックし width=1 と判定される。一方 Segoe UI Emoji は実際には ~2-cell 幅のグリフとして描画するため、grid 幅 (1 cell) と実描画幅 (~2 cell) が食い違い spill する。2026-09-08 manual QA (PS7, G2) で ✨ (EmojiPresentation) は正しく 2 cell だが ❤★☂✂ (EmojiOther) は spill することを確認。対応には (a) より多くの `EmojiStatus` variant を width=2 扱いにする、(b) `is_extended_pictographic` を使う、(c) 特定 codepoint range を whitelist する、のいずれかの設計判断が必要で、それぞれテキスト寄りの絵文字を過剰に wide 化するトレードオフがある。v0.3+ 以降のブレインストーミングに委ねる。
8. **Flag emoji の分解描画 (環境依存)**: Regional Indicator pair (例: `🇯🇵`) が合成された旗グリフではなく `🇯` `🇵` の 2 文字として個別描画される場合がある。これは Windows 機にインストールされている Segoe UI Emoji のバージョンに依存する挙動で、バージョンによって合成される/されないが分かれる。noriba 側のコードは RI pair を正しく 1 cluster・width=2 として識別し、full text を DirectWrite に渡しており、合成の可否を決めているのは DirectWrite のフォントシェーパー層である。Windows Terminal も同種の問題を抱えている (microsoft/terminal issue tracker に未解決の関連 issue あり)。noriba のコード側では対応不可能。
9. **地域旗 (tag character sequence) 未対応**: 例として 🏴󠁧󠁢󠁥󠁮󠁧󠁿 (England)、🏴󠁧󠁢󠁳󠁣󠁴󠁿 (Scotland) が該当。これらは base emoji + tag characters (U+E0020..=U+E007F) + tag terminator (U+E007F) の組み合わせで構成される cluster で、`is_cluster_potentially_incomplete` および `handle_print_byte` の reconstruction predicate (`starts_with_continuation`) のいずれにも対象として含まれていない。PTY チャンク境界で byte-split されて届くと個別グリフとして分解描画され、単一の `feed()` 呼び出し内で一括到達した場合のみ 1 グリフとして描画される。shell 出力での出現頻度は現実的には極めて低いため、顕在化した場合に v0.3+ で対応を検討する。

## 12. References

- Phase A-D 材料: scratchpad の `feature4-materials.md` (内容は本 doc §3 に集約済み)
- 発見の原点: `docs/superpowers/plans/2026-09-05-noriba-v0.1.0.md:570-579`
- v0.2.0 全体 plan: `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`
- Windows Terminal 参考 issue:
  - [#8970 emoji width wrong with U+FE0F/U+FE0E](https://github.com/microsoft/terminal/issues/8970)
  - [#14702 East Asian Ambiguous Width broken](https://github.com/microsoft/terminal/issues/14702)
  - [#16852 Emoji spacing (closed not planned)](https://github.com/microsoft/terminal/issues/16852)
- Crate ドキュメント:
  - [unicode-segmentation](https://docs.rs/unicode-segmentation) (UAX #29 grapheme cluster iteration)
  - [unicode-properties](https://docs.rs/unicode-properties) (Unicode TR #51 emoji properties, via `emoji` feature)
  - [unicode-width](https://docs.rs/unicode-width) (UAX #11 East Asian Width)
