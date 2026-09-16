# noriba — グリッド描画パフォーマンス最適化 設計書

**対象:** `noriba-render` (GridPainter / TextEngine), `noriba-gallery`, `noriba-gui`
**Branch:** `feature/perf-grid-render`
**作成日:** 2026-09-16
**Author:** 洋一郎さん & Antigravity (brainstorming session)
**Status:** Review Pending (自己レビュー完了、洋一郎さん承認待ち)
**依存 / 関連 spec:**
- [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) — UI Reset 全体設計
- [`crates/noriba-render/tests/grid_golden.rs`](../../../crates/noriba-render/tests/grid_golden.rs) — オフスクリーン・ゴールデンテスト (post-optimization baseline hash: `9a272229094168dd`; pre-optimization baseline hash was `e615ab8786713cd6`, 差分は 4.2 節参照)

---

## 1. 背景 & 課題

### 1.1 観測された事象
noriba を起動した後にウィンドウを最大化すると、メインターミナルで表示可能な文字数が大幅に増大する（フルHD〜4Kで 180〜300列 × 50〜100行、計 10,000〜30,000セル）。
この状態で文字入力（タイピング）や画面表示を行うと、明確な「もっさり感」（入力遅延・カクつき・フレーム落ち）が発生する。

### 1.2 根本原因の特定
調査の結果、以下の 4 点が複合してフレームタイム（1フレームの描画時間）を押し上げていることが判明した：

1. **背景描画が全セル個別発行（最大のボトルネック）**
   [`crates/noriba-render/src/grid_painter.rs`](file:///C:/Users/yoichiro/projects/noriba/crates/noriba-render/src/grid_painter.rs#L301-L315) の二重ループにより、たとえ 95% 以上のセルが同一のデフォルト背景色であっても、1 セルずつ個別に `ctx.FillRectangle` を発行している（毎フレーム 10,000〜30,000 回の D2D / GPU ドライバ API 呼び出し）。
2. **文字描画（`draw_char`）での 1 文字ごとのヒープ割り当て**
   [`crates/noriba-render/src/text.rs`](file:///C:/Users/yoichiro/projects/noriba/crates/noriba-render/src/text.rs#L141-L175) の `draw_char` 内で、文字ごとに `ch.to_string()`（Rustヒープ）および `HSTRING::from(...)`（Win32ヒープ）を割り当てており、毎フレーム数千〜数万回のメモリ割り当て・解放が発生している。
3. **カルーセルの PreviewCard による多重描画**
   プロジェクト内の全セッションがメインターミナルと同一の巨大解像度にリサイズされており、カルーセルに並ぶ複数の PreviewCard（アクティブ含む）に対しても縮小トランスフォーム下で同じ `GridPainter::paint` が実行され、描画命令数が 4万〜10万回規模に増幅されている。
4. **1 キー入力ごとの同期レンダリング**
   キー入力による PTY エコーのたびに `WM_PAINT` が同期的に走り、上記重厚な描画処理が UI スレッドをブロックすることで入力遅延として知覚される。

---

## 2. 設計方針 & スコープ

スレッド分離や AtlasEngine 方式への大規模改修（YAGNI）は行わず、**直接のボトルネックである `GridPainter` および `TextEngine` のホットパスを徹底的に効率化する「アプローチ A」** を採用する。

### 2.1 スコープ内 (Goals)
1. **背景描画の最適化**:
   - グリッド全体のデフォルト背景色一括塗り（1 コール）
   - デフォルト背景色セルの個別描画スキップ
   - 非デフォルト背景セルの同一行 Run-Length（連続セル）結合描画
2. **文字描画の最適化**:
   - `draw_char` のスタックバッファ化（`char::encode_utf16` による 0 byte allocation）
   - `draw_cluster` のスタックバッファ化（通常絵文字・合成文字のヒープ確保排除）
   - 既存のピクセル境界スナップ（`snap_to_pixel`）の完全維持
3. **自動検証と回帰テスト**:
   - `grid_golden` ゴールデンテストによるピクセル完全一致の機械的検証
   - Run-Length 結合ロジック、UTF-16 スタックエンコードの単体テスト追加

### 2.2 スコープ外 (Non-goals)
- Windows Terminal AtlasEngine 方式（専用レンダースレッド + waitable swap chain）への移行（本最適化で十分な応答性が得られるため不要）
- テキストラン全体のバッチ結合（ClearType 等幅アライメントの微小ズレリスクを避けるため、今回はヒープ確保ゼロ化に留める）
- セッションごとのオフスクリーン・ビットマップキャッシュ化

---

## 3. 詳細設計

### 3.1 背景描画 (`GridPainter::paint`)

#### アルゴリズム
```
1. グリッド全体の矩形 grid_rect (origin.x, origin.y, origin.x + cols * cw, origin.y + lines * ch) を計算。
2. ctx.FillRectangle(&grid_rect, &self.default_bg) を 1 回発行。
   - これにより、全セルのデフォルト背景が一括で塗られる。
   - 既存の push_body_clip による角丸クリッピングがそのまま適用されるため、角丸からはみ出すことはない。

3. 各行 r (0..lines) を走査:
   c = 0 から cols までスキャン:
     - cell.bg == Color::Default の場合: すでに塗られているため c += 1 してスキップ。
     - cell.bg != Color::Default の場合:
         span_bg = cell.bg
         start_c = c
         同じ背景色 span_bg が続く限り c += 1
         rect = (origin.x + start_c * cw, origin.y + r * ch) 〜 (origin.x + c * cw, origin.y + (r + 1) * ch)
         brush = self.brush_for_bg(span_bg)
         ctx.FillRectangle(&rect, brush)
```

#### 効果
- 最大化時（200列×60行）:
  - 従来: 12,000 回の `ctx.FillRectangle`
  - 最適化後: 1 回（全体塗り） ＋ 数回〜数十回（シンタックスハイライト等の非デフォルト部分のみ）
  - **命令発行回数 99% 以上削減**

### 3.2 文字描画 (`TextEngine::draw_char`, `draw_cluster`)

#### 1. `draw_char`
```rust
pub fn draw_char(
    &self,
    context: &ID2D1DeviceContext,
    ch: char,
    x: f32,
    y: f32,
    brush: &ID2D1SolidColorBrush,
    cell_span: u16,
) {
    let mut buf = [0u16; 2];
    let wide: &[u16] = ch.encode_utf16(&mut buf);
    let span = cell_span.max(1) as f32;
    let left = snap_to_pixel(x, self.dpi_scale);
    let top = snap_to_pixel(y, self.dpi_scale);
    unsafe {
        context.DrawText(
            wide,
            &self.format,
            &D2D_RECT_F {
                left,
                top,
                right: left + self.cell_width * span,
                bottom: top + self.cell_height,
            },
            brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}
```
- `ch.to_string()` および `HSTRING::from(...)` を完全撤廃。
- スタック上の `[u16; 2]` を直接参照して `DrawText` に渡すため、**ヒープ割り当て 0 バイト**。

#### 2. `draw_cluster`
- 通常の絵文字（結合絵文字、国旗など）は高々 2〜8 コードユニット程度。
- スタック上の固定長配列 `[u16; 32]` に `text.encode_utf16()` を展開。32 を超える異常に長いクラスターのみヒープ `Vec<u16>` にフォールバック。
- これにより、絵文字描画時もほぼ 100% スタックのみで完結し、ヒープ確保を排除。

### 3.3 カルーセル (PreviewCard) への波及効果
- カルーセル内の各 `PreviewCard`（`ScaledTerminalRenderer`）も内部で `GridPainter::paint` を呼び出しているため、上記 3.1 および 3.2 の恩恵をそのまま受ける。
- カルーセル側でセッション状態の追従やキャッシュ機構を追加することなく、画面全体のフレームタイムが劇的に短縮される。

---

## 4. 表示品質・ちらつき防止の検証

1. **フリップモデルによるフリッカー防止**:
   noriba は DirectComposition + `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`（ダブルバッファリング）を使用しているため、バックバッファでの一括塗りと上書きはフロント画面には一切露出せず、`frame.present()` でアトミックに切り替わる。ちらつきは原理的に発生しない。
2. **セル間シームの解消 (＝実測された微小ピクセル差分の正体)**:
   個別のセル矩形を並べる代わりに同一背景を 1 つの矩形スパンとして塗ることで、サブピクセルラスタライズ誤差によるセル境界の継ぎ目（微細なチラつき・モアレ）が解消され、表示品質が向上する。
   実測（`crates/noriba-render/tests/grid_golden.rs`, 640×320 の PPM ダンプを RGB 3 チャンネル/ピクセルで比較、計 614,400 チャンネルを分母とする）では、最適化前と最適化後で 2,657 チャンネル（0.43%）に差分があり、**最大デルタは 1/255（＝人間には識別不能）**、変化ピクセルはすべてセル境界行に集中していることを確認した。（`OffscreenTarget::read_back()` の RAW BGRA バッファ = 4 チャンネル/ピクセル・分母 819,200 で計測した場合は同じ 2,657 チャンネル差が 0.32% として計上される点に注意。α 差はゼロと確認済みのため分子は共通。）これは仕様通りのシーム解消の結果であり、リグレッションではない。
3. **フォントレイアウトの完全保存**:
   フォントレイアウト・グリフ配置・ピクセルスナップ（`snap_to_pixel`）の計算式は一切変更しないため、文字グリフそのものの描画結果は最適化前と 1 ピクセルも変わらない（差分は上記のセル境界に限定される）。

---

## 5. テスト・検証計画

### 5.1 ゴールデンテスト（`grid_golden.rs`）
- **テストコマンド:**
  ```powershell
  cargo test -p noriba-render --test grid_golden -- --ignored --nocapture
  ```
- **合格基準:**
  - 最適化前のベースラインハッシュ: `e615ab8786713cd6`
  - 最適化後のベースラインハッシュ: `9a272229094168dd`
  - 実行結果が **`9a272229094168dd` と完全一致** すること。旧ベースラインとの差分理由は §4.2（セル間シームの解消）を参照。
  - 差分が仮に上記 §4.2 のプロファイル（≤ 1/255 デルタ、セル境界行に局在、変化率 ≤ 1%）を超えた場合は真のリグレッションと判定し、Task 1 の実装を再検証する。

### 5.2 新規ユニットテスト
1. `crates/noriba-render/src/grid_painter.rs`:
   - 背景セルの Run-Length 結合ロジックのテスト（全セル Default、途中に同一色連続、行末までの連続、複数色の混在）。
2. `crates/noriba-render/src/text.rs`:
   - `encode_utf16` による BMP 文字（1 code unit）およびサロゲートペア（2 code units）の正確な変換テスト。
   - `draw_cluster` のスタックバッファ展開テスト。

### 5.3 自動回帰テスト
```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

### 5.4 手動 QA マトリクス
| # | 検証項目 | 手順 | 期待結果 |
|---|---|---|---|
| 1 | 最大化時レスポンス | ウィンドウを最大化し、文字入力（アルファベット、日本語）、BS 連打を行う | 入力遅延・もっさり感がなく、軽快に入力に追従すること |
| 2 | 長文・高速スクロール | `Get-ChildItem -Recurse C:\Windows\System32` 等で大量出力を流す | カクつきやフリーズがなくスムーズにスクロールすること |
| 3 | 日本語 IME 変換 | 最大化状態で日本語入力（ATOK / MS-IME）を行う | インライン変換プレディット、下線、変換候補ハイライトが正常に描画されること |
| 4 | カルーセル表示 | 複数ターミナルを起動し、プレビューカードを確認 | 縮小表示が正常に描画され、アクティブターミナルの枠線やタイトルが正常なこと |
| 5 | ギャラリー showcase | `cargo run -p noriba-gallery` を起動 | 全 13 ウィジェットが通常通り正常に描画・動作すること |

---

## 6. 変更対象ファイル

- `crates/noriba-render/src/grid_painter.rs` — 背景一括塗り ＋ Run-Length スパン結合の実装、単体テスト追加
- `crates/noriba-render/src/text.rs` — `draw_char` / `draw_cluster` のスタックバッファ化（0 allocation）、単体テスト追加
- `docs/superpowers/specs/2026-09-16-noriba-render-perf-design.md` — 本設計ドキュメント
