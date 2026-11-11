# 設計仕様書: 消去シーケンス (EL / ED / ECH) における Row Wrap リンクの整合性保証

- **Issue**: [#81](https://github.com/tablyrocks/noriba/issues/81): Ink-based CLI apps (Claude Code, Antigravity CLI) suffer duplicate rows and redraw desync on width changes or row-boundary wrap
- **ステータス**: 承認済み (Approved)
- **日付**: 2026-11-11
- **作成者**: Antigravity & 洋一郎
- **対象エリア**: `area:terminal`

---

## 1. 背景と課題

### 1.1 背景
noriba は高速かつネイティブなターミナルエミュレータとして、ウィンドウ幅の変更やサイドバー・ファイルビューアの開閉時に、端末バッファの論理行構造を忠実に再計算するリフロー機能（`reflow_screen_to_cols`）を備えている。
また、マウスのトリプルクリックによる「論理行全体の選択」機能も提供しており、これらはすべて `Row.wrapped` フラグ（その行が直前の行からのソフトラップ継続行であるかを示すフラグ）を Single Source of Truth（唯一の真実のソース）として動作している。

### 1.2 現状の課題
Issue #81 の調査過程において、VT パーサーの消去系 CSI シーケンス（EL: 行消去、ED: 画面消去、ECH: 文字消去）において、**消去された行の `Row.wrapped` フラグが一切クリアされていない** という重大な不整合が確認された。

具体的には以下の不具合が発生する：
1. **幅拡大リフロー時の無関係な行の誤結合 (Faulty Row Join)**:
   - 例えば 3 列幅で `"abcdef"` を出力すると、Row 0 に `"abc"`、Row 1 に `"def"`（`wrapped = true`）が格納される。
   - その後、Row 1 が `\e[2K\e[G`（EL 2: 行全体消去＋行頭復帰）され、新たに `"XY"` が書き込まれたとする。
   - この時点で Row 1 は独立した行（`"XY"`）であるべきだが、`Row.wrapped` が `true` のまま残っている。
   - ターミナル幅を 6 列に広げると、リフロー処理は Row 0 と Row 1 を「1 つの論理行」とみなして結合し、`"abcXY"` という破損した行を生成してしまう。
2. **トリプルクリック選択の範囲汚染**:
   - トリプルクリックによる行選択は、`Row.wrapped` が `true` である限り上下の行へと選択範囲を広げる。
   - 消去されて独立したはずの行が、前後の無関係な行と一緒に選択されてしまう。
3. **右端消去時の下行リンク残存**:
   - 行の右端（`cols - 1`）が `\e[0K`（EL 0: カーソルから行末まで消去）された場合、その行は右端まで満たされていないため、次行（Row + 1）がこの行の「継続」であることは論理的にあり得ない。
   - にもかかわらず次行の `wrapped` が `true` のまま残るため、リフロー時に不適切な結合が発生する。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール
1. **端セル不変条件（Edge-Cell Invariant）の厳格な維持**:
   - 行間のソフトラップ結合は、「上行の右端セル（`cols - 1`）と下行の左端セル（`0`）の双方に有効な印字内容が存在する」場合にのみ存続する。
2. **消去シーケンスにおける wrap リンクの自動解除**:
   - **EL (Erase in Line)**:
     - Mode 0（カーソル〜行末）: 右端セルが消去されるため、直下行へのリンクを解除（`unlink_right`）。
     - Mode 1（行頭〜カーソル）: 左端セルが消去されるため、直上行からのリンクを解除（`unlink_left`）。
     - Mode 2（行全体）: 左端・右端の双方が消去されるため、上下両方のリンクを解除（`unlink_row`）。
   - **ECH (Erase Character)**:
     - 消去範囲が `col == 0` を含む場合、直上行からのリンクを解除（`unlink_left`）。
     - 消去範囲が `cols - 1`（行末）に達する場合、直下行へのリンクを解除（`unlink_right`）。
     - 行全体に及ぶ場合は双方を解除。
   - **ED (Erase in Display)**:
     - 消去対象となったすべての行の `wrapped` を解除し、消去境界に隣接する行とのリンクも適切に解除。
3. **リフローおよび選択の整合性保証**:
   - 行消去後に幅を変更しても、無関係な行同士が結合しないこと。
   - トリプルクリック選択が消去された行の境界で正確に停止すること。
4. **クロスプラットフォーム一致**:
   - `crates/noriba-terminal` 内の純粋 Rust ロジックで完結し、Windows / macOS 双方で完全に同一の挙動を示すこと。

### 非ゴール
- **Ink upstream (vadimdemedes/ink#907) 自身の `\n` カウント設計の修正**:
  - Ink がターミナルのソフトラップを認識せず `\n` の数だけで `eraseLines` を発行する問題は、conhost / Ink 側のバッファで生じる制限であり、noriba 側で勝手に行数を推測して辻褄を合わせるようなハックは行わない（Directive 2: Invariant integrity に反するため）。

---

## 3. アーキテクチャとアプローチ検討

### アプローチ比較

| 項目 | 【案 1】`csi.rs` 各所での直接フラグ操作 | 【案 2】`Screen` にドメイン操作を集約 (採用 ⭐) | 【案 3】リフロー・選択時の遅延判定 |
| :--- | :--- | :--- | :--- |
| **概要** | `csi.rs` 内の各 match 腕で直接 `screen.buffer[r].wrapped = false` 等をベタ書きする。 | `Screen` に `unlink_row`, `unlink_left`, `unlink_right` 等のセマンティクスメソッドを用意し、`csi.rs` から呼ぶ。 | 消去時には何もせず、リフローや選択の際に端セルが空白かを動的に判定する。 |
| **整合性・安全性** | 境界条件のチェック漏れが発生しやすい。 | **最良**。`Screen` の既存メソッド（`unlink_row_below`）と調和し、不変条件が 1 箇所に集約される。 | **危険**。意図的に空白 `' '` を印字してラップした正常テキストと区別がつかない。 |
| **保守性** | 低（あちこちにインデックス境界操作が散らばる）。 | **高**（メソッドのドキュメントと責務が明確）。 | 低（判定が複雑化しバグを誘発）。 |

### 決定理由
**【案 2】を採用する**。
すでに `crates/noriba-terminal/src/screen.rs` には部分スクロール領域用の `unlink_row_below` が存在しており、これを発展させて wrap 境界管理のプリミティブを `Screen` に集約するのが noriba のアーキテクチャとして最も自然で堅牢である。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- **IPC / ソケット通信**: 変更なし
- **PTY / シェルプロセス起動**: 変更なし
- **暗号処理 / 乱数 / 認証**: 変更なし
- **WebView / ローカルファイル公開**: 変更なし
- **ターミナルリンク / パス解決**: 変更なし

**判定: Security Review: Not Required (セキュリティレビュー不要)**
変更は `crates/noriba-terminal` 内の純粋なメモリ上グリッド表現（`Screen`, `Row`）と VT パーサーの消去ハンドラに完全に限定される。

---

## 5. 詳細設計

### 5.1 `Screen` のドメインメソッド拡充 (`crates/noriba-terminal/src/screen.rs`)

`Screen` 構造体に以下のメソッドを追加・整備する：

```rust
impl Screen {
    /// 自身の直上行からの wrap リンクを解除する (行頭セルが消去された場合)。
    pub(crate) fn unlink_left(&mut self, row: usize) {
        if let Some(r) = self.buffer.get_mut(row) {
            r.wrapped = false;
        }
    }

    /// 自身の直下行への wrap リンクを解除する (行末セルが消去された場合)。
    /// 既存の unlink_row_below(row) をそのまま利用、またはエイリアス。
    pub(crate) fn unlink_right(&mut self, row: usize) {
        self.unlink_row_below(row);
    }

    /// 自身の上方向および下方向の両方の wrap リンクを解除する (行全体が消去された場合)。
    pub(crate) fn unlink_row(&mut self, row: usize) {
        self.unlink_left(row);
        self.unlink_right(row);
    }

    /// 指定した行範囲 (top..=bottom) のすべての行の wrap を解除し、
    /// さらに bottom の直下行への wrap リンクも解除する (画面消去 ED 用)。
    pub(crate) fn unlink_range(&mut self, top: usize, bottom: usize) {
        let max_idx = self.buffer.len();
        let end = (bottom + 1).min(max_idx);
        for r in top..=bottom.min(max_idx.saturating_sub(1)) {
            self.buffer[r].wrapped = false;
        }
        self.unlink_row_below(bottom);
    }
}
```

### 5.2 CSI 消去ハンドラとの連携 (`crates/noriba-terminal/src/terminal/vt/csi.rs`)

#### 1. `erase_in_line` (EL: `CSI K`)
- **Mode 0 (`\e[0K`, カーソル〜行末)**:
  `cursor_col` から `cols` まで消去されるため、右端セルが含まれる。
  -> `screen.unlink_right(cursor_row)` を実行。
  ※もし `cursor_col == 0` であれば行全体消去と等価なため `screen.unlink_row(cursor_row)` を実行。
- **Mode 1 (`\e[1K`, 行頭〜カーソル)**:
  `0` から `cursor_col` まで消去されるため、左端セルが含まれる。
  -> `screen.unlink_left(cursor_row)` を実行。
  ※もし `cursor_col >= cols - 1` であれば `screen.unlink_row(cursor_row)` を実行。
- **Mode 2 (`\e[2K`, 行全体)**:
  行全体（`0..cols`）が消去される。
  -> `screen.unlink_row(cursor_row)` を実行。

#### 2. `erase_characters` (ECH: `CSI X`)
- 消去開始列 `cursor_col`、消去終了列 `end = (cursor_col + n).min(cols)`。
- `cursor_col == 0` の場合: `screen.unlink_left(cursor_row)` を実行。
- `end == cols` の場合: `screen.unlink_right(cursor_row)` を実行。

#### 3. `erase_in_display` (ED: `CSI J`)
- **Mode 0 (`\e[0J`, カーソル〜画面末尾)**:
  - `cursor_row` は `erase_in_line(0)` により `unlink_right`（または `unlink_row`）が適用される。
  - `(cursor_row + 1)..=live_bottom` の範囲は `screen.unlink_range(cursor_row + 1, live_bottom)` により全消去＆直下行とのリンク解除。
- **Mode 1 (`\e[1J`, 画面先頭〜カーソル)**:
  - `live_top..cursor_row` の範囲は全行の `wrapped` を解除。
  - `cursor_row` は `0..=cursor_col` が消去されるため `screen.unlink_left(cursor_row)` を適用。
- **Mode 2 / 3 (`\e[2J` / `\e[3J`, 画面全体)**:
  - `screen.unlink_range(live_top, live_bottom)` により、表示領域全体の `wrapped` 解除および直下行とのリンク解除。

#### 4. `delete_chars` (DCH: `CSI P`) (`crates/noriba-terminal/src/terminal/edit.rs`)
- DCH は文字を左に詰め、右端に `blank` セルを挿入する。
- したがって、右端（`cols - 1`）は必ず消去セルとなるため、次行への wrap リンクは破壊される。
- -> `screen.unlink_right(row_idx)` を実行。

---

## 6. 検証戦略 (Verification Strategy)

### 6.1 単体テスト (`crates/noriba-terminal/src/terminal/tests/`)
1. **EL / 幅拡大リフロー結合防止テスト**:
   - 3 列幅で `"abcdef"` を出力（Row 0: `"abc"`, Row 1: `"def"` with `wrapped = true`）。
   - Row 1 で `\e[2K\e[GXY` を実行（Row 1 が `"XY"` に書き換わる）。
   - 幅を 6 列に拡大リサイズ（`resize(6, 10)`）。
   - **検証**: Row 0 が `"abc"`, Row 1 が `"XY"` として独立しており、結合して `"abcXY"` にならないこと！
2. **EL 0 (行末消去) による次行リンク解除テスト**:
   - 3 列幅で `"abcdef"` を出力。
   - Row 0 の末尾で `\e[0K` を実行。
   - 拡大リサイズ後に Row 0 と Row 1 が結合しないこと。
3. **EL 1 (行頭消去) による自前 wrap 解除テスト**:
   - 3 列幅で `"abcdef"` を出力。
   - Row 1 で `\e[1K` を実行。
   - 拡大リサイズ後に Row 0 と Row 1 が結合しないこと。
4. **ED (画面消去) による一括リンク解除テスト**:
   - 複数行にまたがる wrap 行を作成後、`\e[2J` を実行。
   - 全行の `wrapped` が `false` になっていること。
5. **ECH (文字消去) テスト**:
   - 先頭消去で `unlink_left`、末尾消去で `unlink_right`、中間消去（例: col 1..2）では wrap リンクが維持されること。
6. **トリプルクリック選択テスト**:
   - 消去によって wrap が切れた行でトリプルクリックした際、直前・直後の行が選択範囲に含まれないこと。

### 6.2 QA マニフェスト登録
- `docs/qa/terminal-vt.toml` に新しい項目 `VT-025` を登録予定：
  - タイトル: "Erase sequences (EL, ED, ECH) and DCH break soft-wrap links when erasing edge cells, preventing faulty row concatenation during widening reflow and bounding triple-click selection"
  - OS: `["windows", "macos"]`

---

## 7. レビューと承認ゲート

### 7.1 レビュー情報
- **レビュー担当者**: 洋一郎 (Yoichiro Tanaka)
- **現在のステータス**: 承認済み (Approved)
- **承認確認日**: 2026-11-11 (洋一郎さん LGTM)

### 7.2 承認基準 (Acceptance Criteria)
本設計仕様書は、以下の基準をすべて満たしていることを確認して承認されます：
1. **問題の同定**: Issue #81 調査で判明した消去シーケンス（EL, ED, ECH）における `Row.wrapped` の消し忘れと、それに起因する幅拡大時の誤結合メカニズムが正確に分析されていること。
2. **設計の健全性**: 【案 2】（`Screen` に wrap 解除ドメインメソッドを集約）が既存の `unlink_row_below` と整合し、`Screen` の不変条件として自然に統合されていること。
3. **エッジケース網羅**: EL（Mode 0, 1, 2）、ED（Mode 0, 1, 2, 3）、ECH（行頭、行末、行全体、中間）の各消去パターンに対する wrap リンクの解除ルール（端セル不変条件）が過不足なく網羅されていること。
4. **品質・規約準拠**: セキュリティ影響度判定（Not Required）、クロスプラットフォーム検証、TDD テスト戦略、QA マニフェスト（VT-025）登録計画が定義されていること。

### 7.3 承認後の次ステップ
洋一郎さんより明示的な承認（LGTM）を取得後、以下のステップへ移行します：
1. 本設計仕様書を Git コミット（`docs: add design spec for erase wrap link integrity (#81)`）。
2. Phase 4: 実装計画策定（`noriba-plan`）を開始し、`docs/superpowers/plans/` 配下に bite-sized な TDD 実装計画を策定。

> [!IMPORTANT]
> 本設計仕様書の内容（背景、ゴール、アプローチ案 2 の採用、詳細設計、検証戦略）について洋一郎さんの確認と承認を求めます。

