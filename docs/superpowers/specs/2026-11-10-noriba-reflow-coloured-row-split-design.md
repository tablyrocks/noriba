# 設計仕様書: ターミナル幅縮小時の色付き行分割防止と Line-Fill リフロー

- **Issue**: [#79](https://github.com/tablyrocks/noriba/issues/79): Narrowing the terminal splits full-width coloured rows into a text row and a solid-colour row
- **ステータス**: 承認済み (Approved)
- **日付**: 2026-11-10
- **作成者**: Antigravity & 洋一郎
- **対象エリア**: `area:terminal`

---

## 1. 背景と課題

### 1.1 背景
noriba は v0.5.12 において BCE（Background Color Erase, `ESC[K` による行消去時の背景色適用）をサポートした。これにより、Claude Code などの AI コーディングツールが表示する diff 行やステータスラインが、行末まで均一な背景色で美しく描画されるようになった。

### 1.2 現状の課題
現状の論理行リフロー処理（`crates/noriba-terminal/src/terminal/ops.rs` の `reflow_screen_to_cols`）は、行末のトリミング時に `Cell::default()`（背景色が `Color::Default` の空白セル）のみを削除している。

そのため、BCE によって行末まで背景色が塗られた行（または macOS 等で空白文字 ` ` を明示的に背景色付きで敷き詰めた行）は、行末の空白群がすべて「実コンテンツセル」として論理行に残ってしまう。

この状態でターミナル幅を狭める（例: ファイルビューアを開く、サイドバーを広げる、ウィンドウをリサイズする）と、以下の問題が発生する：
1. **行の不自然な 2 行分割**:
   例えば 80 列幅で「20 文字のテキスト + 60 列の青背景空白」だった行を 60 列幅に狭めると、論理行長 80 が 60 列と 20 列の 2 つのチャンクに分割される。
   結果として、1 行目がテキスト行（`wrapped = false`）、2 行目が「20 列分だけ青色で残りがデフォルト色の空行（`wrapped = true`）」として下に出現する。
2. **スクロールバックの汚染**:
   画面を広げ直すと論理行が再結合されるが、画面外のスクロールバックバッファに押し出された行はこの不要な分割行を保持し続けてしまう。

この挙動は v0.5.12 の Gate 2 レビュー（`docs/superpowers/reviews/2026-10-19-noriba-v0.5.12-bce-review.md`）において指摘（Important: I1）として記録され、本 Issue #79 として起票された。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール
1. **色付き行の分割防止**:
   ターミナル幅を狭めた際、行末の背景色塗り（Line Fill）によって生じる余分な空行分割を防止し、1 行の論理行は 1 行のまま適切に折り返されること。
2. **新幅での行末塗り再延伸 (Line Fill Preservation)**:
   ターミナル幅を狭めたときも広げたときも、行末の背景色（Line Fill）を新しい幅の右端まで均一に再適用（パディング）すること。
3. **完全な色付き空行の単一行維持**:
   文字が 1 文字もなく行全体が色付き空白である行（例: `ESC[44m ESC[2K` で引かれた水平カラーバンド）についても、リフロー後に新しい幅で「1 行の均一な色付き空行」として維持されること。
4. **クロスプラットフォームの一致**:
   Windows（ConPTY の `ESC[K`）および macOS（空白文字によるパディング）の双方で同一の論理行挙動を保証すること。
5. **コード品質ガイドラインの維持**:
   Directive 4（約 1,000 行ガイドライン）を遵守し、既存のカーソル位置追跡やワイド文字の折り返し境界インバリアントを一切破壊しないこと。

### 非ゴール
- 異なる複数の背景色が複雑にモザイク状に配置された空白列の任意パターンの圧縮（対象はあくまで行末の均一な連続背景色塗り）。
- OSC 8 ハイパーリンクや装飾属性（下線、ボールド等）を持つ空白セルを行末余白とみなすこと（これらは装飾付きコンテンツとして保持する）。

---

## 3. アーキテクチャとアプローチ検討

### アプローチ比較

| 項目 | 【案 A】Line-Fill 検出と新幅パディング (推奨) | 【案 B】単純トリム (塗りは破棄) | 【案 C】Row に BCE 属性フラグ追加 |
| :--- | :--- | :--- | :--- |
| **概要** | 行末の連続背景色空白を Line Fill として検出し、リフロー後の最終チャンク余白にその背景色を再適用する。 | 行末の背景色空白を単に切り捨て、新幅では常にデフォルト背景で埋める。 | `Row` やセル構造体に BCE 専用フラグを持たせ、ハードコード制御する。 |
| **視覚体験** | **最良**。幅を変えても diff 行やカラーバーの帯が常に右端まで美しく維持される。 | **劣化**。幅を変えた瞬間に行末の背景色が失われ、右端が黒く抜ける。 | 良好だが macOS 等の汎用スペースパディングに対応できない。 |
| **データ構造変更** | なし（リフロー関数内の一時的な論理行メタデータで完結）。 | なし。 | `Row` 構造体変更、シリアライズ変更など影響大。 |
| **保守性・影響度** | `crates/noriba-terminal` 内の純粋ロジックで安全に完結。 | 最小だが要件を満たさない。 | 構造体のフットプリント増大・過剰設計。 |

### 決定理由
**【案 A】を採用する**。
データ構造の永続的な変更を一切伴わず、リフローのパイプライン（`collect_logical_lines` → トリム → `reflow_lines`）の中で完結するため最も健全であり、Issue #79 の提案内容と完全に一致する。

> [!NOTE] 追記 (Q1 Ruling - 2026-11-10)
> 実装過程におけるコード品質レビュー (Q1) の指摘に基づき、テキスト長と列数が一致した際（exact-fit, `text_len % cols == 0`）の往復リサイズで Line Fill が消滅するのを防止するため、洋一郎さんの承認を経て `Row` 構造体に `pub fill_bg: Color` を追加した。また、インプレース書き換え時のゴースト色（phantom band）を防止するため、セル書き換え箇所で `Row::clear_fill_hint()` を呼び出す。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- IPC (Named Pipes / Unix Domain Sockets) への影響: **なし**
- PTY / シェル起動 / 引数・環境変数への影響: **なし**
- 暗号化・認証・P2P への影響: **なし**
- WebView / 外部リソース読み込みへの影響: **なし**
- ターミナルリンク / パス解決への影響: **なし**

**判定: Security Review: Not Required**

---

## 5. 詳細設計

### 5.1 Line Fill セルの定義
あるセル `c` が行末の Line Fill（余白塗り）候補となる条件は以下のすべてを満たす場合とする：
```rust
fn is_fill_blank(cell: &Cell, expected_bg: Color) -> bool {
    cell.ch == ' '
        && cell.text.is_none()
        && cell.link.is_none()
        && cell.attrs == Attributes::default()
        && cell.bg == expected_bg
}
```
※ `expected_bg != Color::Default` であること。

### 5.2 論理行の構造と Line-Fill 抽出

リフロー処理中の論理行メタデータとして `LogicalLine` を導入する：
```rust
struct LogicalLine {
    cells: Vec<Cell>,
    fill_bg: Color,
}
```

#### トリム手順:
1. まず末尾の `Cell::default()`（標準色空白）をポップする。
2. 残った末尾セルが `ch == ' ' && text.is_none() && link.is_none() && attrs == Attributes::default() && bg != Color::Default` を満たす場合、その `bg` を `fill_bg` として取得する。
3. 同一の `fill_bg` を持つ空白セルを末尾からすべてポップする。
4. ポップ後の `cells` を実コンテンツ、取得した背景色を `fill_bg`（なければ `Color::Default`）として記録する。

#### 特殊ケースの動作:
- **実テキスト + Line Fill**:
  - 80 列: テキスト 20 文字 + 青背景空白 60 列
  - トリム後: `cells.len() == 20`, `fill_bg == Color::Indexed(4)`
  - 60 列への縮小: 1 チャンク目（0..20: テキスト, 20..60: 青パディング）。2 チャンク目は生成されず、**1 行に収まる**！
- **完全な色付き空行**:
  - 80 列: 青背景空白 80 列
  - トリム後: `cells.len() == 0`, `fill_bg == Color::Indexed(4)`
  - 新幅 60 列: 空のチャンクに対して 60 列すべてを `fill_bg` で満たした 1 行の `Row` を生成する。**余分な行分割なし**！
- **行途中にある空白**:
  - テキスト内のスペース（例: `"hello   world"`）は行末ではないためポップされず、そのまま保持される。

### 5.3 新幅でのパディング (`reflow_lines`)

`reflow_lines` において、各チャンクから `Row` を生成する際：
```rust
let fill_bg = line.fill_bg;
let mut cells: Vec<Cell> = if fill_bg != Color::Default {
    std::iter::repeat_with(|| Cell {
        bg: fill_bg,
        ..Cell::default()
    })
    .take(cols as usize)
    .collect()
} else {
    std::iter::repeat_with(Cell::default)
        .take(cols as usize)
        .collect()
};
```
- 複数行に折り返される長い行の場合、先頭〜途中のチャンクは `cols` 列すべてが実セルで上書きされるため影響なし。
- 最終チャンク（または空行）の右側余白 `col..cols` に、自動的に `fill_bg` が敷き詰められる。

### 5.4 カーソル追跡の整合性
- 空行（`cells.is_empty()`）にカーソルが位置していた場合（`cursor_pos == Some((line_idx, off))`）：
  - 既存の不変条件通り `off.min(cols - 1)` の位置にカーソルが維持される。
- 実コンテンツ行の末尾にカーソルが位置していた場合：
  - 実コンテンツ長内に正しくマッピングされる。

### 5.5 ファイルサイズ管理 (#77)
- 現在の `crates/noriba-terminal/src/terminal/ops.rs` は 893 行。
- 今回の変更は ~40 行程度の修正・関数リファクタリングであり、変更後も ~930 行程度に収まるため 1,000 行ガイドラインを問題なく満たす。

---

## 6. 検証戦略

### 6.1 単体テスト (`crates/noriba-terminal/src/terminal/tests/`)
1. **縮小リフローテスト (`reflow_shrinking_coloured_line_does_not_split`)**:
   - 幅 80 列で `\x1b[44m` + テキスト 20 文字 + `\x1b[K`（行末クリア）を実行。
   - 幅 60 列に縮小リフロー。
   - 検証: 出力行数が 1 行であり、`wrapped == false` であること。0..20 がテキスト、20..60 が青背景空白であること。
2. **完全色付き空行の縮小・拡大テスト (`reflow_full_width_coloured_blank_row`)**:
   - 幅 20 列で `\x1b[44m\x1b[2K\x1b[0m`。
   - 幅 10 列に縮小 → 1 行（青背景 10 列）であること。
   - 幅 30 列に拡大 → 1 行（青背景 30 列）であること。
3. **複数チャンク行の最終チャンク Line Fill テスト**:
   - 幅 10 列で 15 文字テキスト + 青背景行末。
   - 幅 8 列に縮小 → 1 チャンク目（8 文字）、2 チャンク目（7 文字 + 1 列青背景、`wrapped == true`）。
4. **既存テスト互換性**:
   - `bce.rs` の既存テスト `reflow_keeps_coloured_blanks` について、新しい Line Fill 仕様（新幅全体へのパディング延伸）に合わせてアサーションを更新。

### 6.2 クロスプラットフォーム検証
- `cargo check-win` (Windows x86_64)
- `cargo check-mac` (macOS Apple Silicon aarch64)
- `cargo test -p noriba-terminal`

---

## 7. レビューと承認ゲート

### 7.1 レビュー情報
- **レビュー担当者**: 洋一郎 (Yoichiro Tanaka)
- **現在のステータス**: 承認済み (Approved)
- **承認確認日**: 2026-11-10 (洋一郎さん LGTM)

### 7.2 承認基準 (Acceptance Criteria)
本設計仕様書は、以下の基準をすべて満たしていることを確認して承認されます：
1. **問題の同定**: v0.5.12 BCE レビュー指摘（I1）に起因する色付き行の 2 行分裂メカニズムが正確に分析されていること。
2. **設計の健全性**: 【案 A】（Line-Fill 抽出と新幅での再パディング）が `Row` などのデータ構造破壊を伴わず、純粋なリフロー関数内で完結していること。
3. **エッジケース網羅**: テキスト + Line Fill、完全色付き空行、テキスト内空白のそれぞれの挙動が明確に定義されていること。
4. **品質・規約準拠**: セキュリティ影響度判定、約 1,000 行ガイドライン（#77）、テスト戦略が網羅されていること。

### 7.3 承認後の次ステップ
洋一郎さんより明示的な承認（LGTM）を取得後、以下のステップへ移行します：
1. 本設計仕様書を Git コミット（`docs: add design spec for reflow coloured row split (#79)`）。
2. Phase 4: 実装計画策定（`noriba-plan`）を開始し、`docs/superpowers/plans/` 配下に bite-sized な TDD 実装計画を策定。
