# noriba レンダー層準備設計 — フレーム所有の分離と DIP モデル

**作成日:** 2026-09-12
**対象バージョン:** v0.3.0-rc.3
**対象フェーズ:** P2.5「レンダー層の準備」(P2 と P3 の間の独立フェーズ)
**Status:** Draft (洋一郎さんレビュー待ち)

**関連ドキュメント:**
- 上位 spec: [UI リセット設計](2026-09-11-noriba-ui-reset-design.md) — 本 spec は §7.1 の Phase テーブルに **P2.5 の行を追加**する (本文 §11)
- 発注元: [テキスト計測・省略設計 §8](2026-09-12-noriba-text-measurement-design.md) — P2.5 のスコープを定義した節
- 保留項目の回収元: [manual QA v0.3.0-rc.2](../../manual-qa-v0.3.0-rc.2.md) — 「絶対サイズと文字の可読性は P2.5 完了後に持ち越す」
- 継承する ADR: [ADR 0001](../../adr/0001-ui-framework-not-adopted.md) (単一 D2D + 自作ウィジェット層)

**由来:**
テキスト計測・省略設計 §8 は、P2 では扱えない 4 項目を P2.5 に送った。本 spec はその 4 項目を
実装可能な設計に落とす。P2.5 を独立フェーズとして P3 から切り離す理由は §8 が述べたとおりで、
**このリファクタの正しさを確かめる唯一の方法が「前後で本体の描画が変わらないこと」であり、
比較対象となる既知の正常状態が存在する間しか検証できない**ためである。P3 は
「現行 UI 破棄 + 新 UI 全面移行、唯一の後戻り不可ライン」と定義されているので、
P3 に含めると比較対象そのものが消える。

---

## 1. 背景 — 現状の 3 つの構造的問題

### 1.1 `Renderer` がデバイスと swapchain を所有している

`crates/noriba-render/src/renderer.rs` の `Renderer` は `device: GraphicsDevice` と
`surface: RenderSurface` を自分で持ち、`draw()` が `begin_draw` (`renderer.rs:373`) から
`present` (`renderer.rs:481`) までを内包する。

これは 2 つの意味で入れ子描画を不可能にする:

1. **フレームを所有している** — 他人のフレームの内側で呼ぶと二重 `BeginDraw` になる
2. **デバイスを所有している** — そもそも他人のデバイスコンテキストに描けない

`noriba-gallery` は自前の `GraphicsDevice` を作っている (`crates/noriba-gallery/src/viewer/window.rs:47`)
ため、(2) だけでも widget #9 は成立しない。上位 spec §4.2 が要求する
「1 フレーム 1 Present」も (1) のままでは満たせない。

### 1.2 DPI がフォントサイズに焼き込まれている

`RenderSurface` の target bitmap は `dpiX/dpiY: 96.0` をハードコードしている。しかも
**create 経路 (`swapchain.rs:118`) と resize 経路 (`swapchain.rs:177`) が別々のリテラルを持つ。**
その結果 D2D 座標系は実質「物理ピクセル」になっている。

DPI 対応は代わりに DirectWrite のフォントサイズへ焼き込むことで実現されている:

```rust
// renderer.rs:200
let effective_size = (font.size * dpi_scale.max(0.1)).max(1.0);
```

これにより `cell_size()` は物理ピクセルを返し、`noriba-gui` の全変換サイトが
**DPI を「タダで」手に入れている**。実際 `noriba-gui` は `dpi_scale` をどこにも保持していない —
`main.rs:554` で算出し `App::new` (`app.rs:269`) に渡すが、`App` のフィールドにすらならず
`Renderer::new` (`app.rs:299`) へ素通りする。`Renderer::dpi_scale()` (`renderer.rs:305`) の
呼び出し元は `noriba-gui` に 1 つもない。

gallery 側は DPI を一切適用していないため、**150% 環境では本来の 1/1.5 の大きさで表示される。**

### 1.3 `dpi_scale` 引数が `debug_assert` だけで守られている

`Text::draw` / `Icon::draw` は `dpi_scale` を受け取り、フォントを `size_px * dpi_scale` で作る。
一方で計測は常に DIP である (テキスト計測・省略設計 §3.5)。現在は全呼び出しがリテラル `1.0` で、
両者が一致することを `debug_assert` だけが守っている。
**リリースビルドでは消えるため、1.0 以外を渡した瞬間に「測ったサイズと描くサイズが違う」状態が
無言で成立する。**

---

## 2. スコープ

テキスト計測・省略設計 §8 の 4 項目をすべて扱う。

| # | 作業 | 受け入れ条件 |
|---|---|---|
| 1 | `Renderer` からフレーム所有 (device + surface + begin/end/present) を分離し、借りたコンテキストに描ける形にする | 本体アプリの描画が完全に同一 |
| 2 | DPI の正しい適用 (`RenderSurface` + 本体の二重スケール解消 + gallery) | 意図的に変わる — 150% で本体も gallery も正しいサイズになる |
| 3 | `Text::draw` / `Icon::draw` から `dpi_scale` 引数を削除する | 引数と `debug_assert` の両方が消えていること |
| 4 | widget #9 `ScaledTerminalRenderer` の実装 | 本物のレンダラーで 0.4〜0.5x が読めるかを判定 |

**スコープ外:** P3 の UI 合成、taffy レイアウトツリーの本実装、永続化。

---

## 3. アーキテクチャ

### 3.1 crate 構造

`Renderer` という型は**消える**。責務ごとに割る。

```
noriba-render
├── GraphicsDevice   既存・無変更   D3D11 / D2D factory / DWrite factory / d2d_context
├── RenderSurface    変更           swapchain + target bitmap + DPI を保持
│    └── Frame<'a>   新規           BeginDraw〜EndDraw の RAII ガード
├── GridPainter      新規 (旧 Renderer)  借りた ctx にグリッドを描くだけ
└── TextEngine       変更           font_size が物理 px → DIP になる
```

`GraphicsDevice` + `RenderSurface` + `GridPainter` の所有者は
`noriba-gui::App` と `noriba-gallery::Viewer` のそれぞれになる。
**両者が構造的に対等になる**ことが、gallery が本物のレンダラーを入れ子にできる条件である。

### 3.2 `Frame<'a>` — RAII ガード

```rust
impl RenderSurface {
    pub fn begin_frame<'a>(&'a self, device: &'a GraphicsDevice) -> Frame<'a>;
}

impl<'a> Frame<'a> {
    pub fn context(&self) -> &ID2D1DeviceContext;
    /// end_draw + Present。self を消費する。
    /// 内部で `ended` を立ててから戻るので、直後に走る Drop は何もしない。
    pub fn present(mut self) -> Result<(), RenderError>;
}

impl Drop for Frame<'_> {
    /// present されずに落ちた場合 (早期 return / panic) のみ end_draw を呼ぶ。
    fn drop(&mut self);
}
```

`Drop` を実装した型からはフィールドをムーブアウトできないため、`present` は
`self` を消費しつつ**内部フラグ `ended: bool` で Drop を無効化する**形にする。
`present` を「消費する」形にすることで、present 後にまだ描けるという状態が型で消える。

**決定: `Drop` を持つ。** これは飾りではなく構造的に必要である。

現在の `Renderer::draw` は `BeginDraw` と `EndDraw` の間が一本道なので事故らない。しかし
移管後の呼び出し側は「widget を `?` で何十回も描く」形になる。途中で 1 回でも早期 return すると
**D2D コンテキストが描画中のまま残り、次の `BeginDraw` が `D2DERR_WRONG_STATE` で失敗して
アプリが二度と絵を出せなくなる。** `?` を安全に使えるようにするためのガードであり、
P0 で導入した panic hook と目的が噛み合う。

`present()` が `self` を消費するので「present した後にまだ描ける」という状態は型で消える。

### 3.3 `GridPainter`

```rust
pub struct GridPainter { /* TextEngine, palette, brushes, bg_clear ... */ }

impl GridPainter {
    pub fn new(device: &GraphicsDevice, font: &FontConfig, theme: &ThemeConfig)
        -> Result<Self, RenderError>;
    /// DIP 単位。DPI にも zoom にも依存しない。
    pub fn cell_size(&self) -> (f32, f32);
    pub fn background(&self) -> D2D1_COLOR_F;
    pub fn paint(
        &mut self,
        ctx: &ID2D1DeviceContext,
        origin: (f32, f32),
        rows: &[&Row],
        cols: u16,
        lines: u16,
        cursor: Option<(u16, u16, CursorStyle)>,
        selection_spans: &[(u16, u16, u16)],
        composition: Option<(&str, &[u8], usize, u16, u16)>,
    ) -> Result<(), RenderError>;
}
```

旧 `Renderer` との差分が 3 つある。

### 3.4 決定: `dpi_scale` と `zoom_factor` を持たない

どちらも「このグリッドをどう見せるか」の情報であって、グリッドの中身の情報ではない。
呼び出し側が ctx の DPI と `SetTransform` で決める。
これにより `rebuild_text_engine_for_dpi` (`renderer.rs:320-334`) と
`set_zoom` / `zoom_factor` が `GridPainter` から消える。

### 3.5 決定: `origin: (f32, f32)` を受け取る

入れ子描画では原点が `(0,0)` ではない。preview card の中の 0.45x グリッドがまさにそれである。
本体は `(0,0)` を渡す。

### 3.6 決定: `Clear` は呼び出し側が行う

画面全体を塗るのはフレームの責務であってグリッドの責務ではない。`GridPainter` は
`background()` で色だけ公開し、`Clear` は呼び出し側が行う。

**これは本体の描画に影響しうる唯一の変更である。** 現在の `draw()` は
`SetTransform` の直後に `ctx.Clear(bg_clear)` を呼ぶが、`Clear` は transform の影響を受けないため、
呼び出し側が同じ色を同じタイミングで呼べば完全に等価になる。§8 のジオメトリテストで守る。

---

## 4. DPI — DIP モデル

### 4.1 実装

```rust
RenderSurface::new(device, hwnd, width_px, height_px, dpi_scale: f32)
RenderSurface::set_dpi(&mut self, device: &GraphicsDevice, dpi_scale: f32)
    -> Result<(), RenderError>
```

- target bitmap の props を `dpiX = dpiY = 96.0 * dpi_scale` にする
- **`fn bitmap_props(dpi_scale: f32) -> D2D1_BITMAP_PROPERTIES1` ヘルパ 1 本に集約する。**
  create (`swapchain.rs:118`) と resize (`swapchain.rs:177`) が別々のリテラルを持つ現状は、
  create だけ直すと最初の DPI 変更で無言で 96 に戻る事故を招く。
  resize は `on_dpi_changed` → `set_client_size` → WM_SIZE で**同期的に**走るため、
  この事故は必ず起きる
- `RenderSurface` が `dpi_scale` をフィールドで保持するので、resize が DPI を取りこぼすことが
  **型の上で不可能**になる
- swapchain のバッファサイズは**常に物理ピクセル**。ここは変更しない
- `TextEngine` は `font.size` をそのまま DIP で使う。`rebuild_text_engine_for_dpi` は削除。
  **DPI が変わってもフォントを作り直す必要がなくなる**

### 4.1.1 訂正: `SetTarget` は DPI を伝播しない — `SetDpi` が必須

**本 spec の初版は「`ID2D1DeviceContext` の DPI は `SetTarget` 時に対象ビットマップの DPI から
設定されるため、props を正しくすれば context 側の明示的な `SetDpi` は不要である」と記していた。
これは誤りである。** Task 8 の実装時に実測で否定された:

```
bitmap own dpi = (144, 144)
ctx dpi  before SetTarget = (96, 96)   after SetTarget = (96, 96)   size_in_dips = 320x240
ctx dpi  after explicit SetDpi         →                            size_in_dips = 213.33x160
```

ビットマップ側の DPI を 144 にしても **context は 96 のまま**で、1 DIP = 1 物理ピクセルのまま描画される。
`size_in_dips` が動くのは `ID2D1DeviceContext::SetDpi` を明示的に呼んだときだけである。

したがって `create_target_bitmap` の `SetTarget` 直後に
`ctx.SetDpi(96.0 * dpi_scale, 96.0 * dpi_scale)` を呼ぶ。**`new` / `resize` / `set_dpi` の
3 経路すべてが `create_target_bitmap` を通る**ため、ここが唯一の絞り込み点になる
(§4.1 の `bitmap_props` を 1 本に集約したのと同じ構造的理由)。

ビットマップ props 側の DPI も引き続き正しい値を入れる。両者が食い違う状態を作らないため。

**この誤りが放置された場合の症状:** DPI を上げても描画サイズが変わらず、150% 環境で
100% と同じ大きさのまま表示される — *修正しようとしていた不具合と正反対の結果*になる。
Task 8 の `grid_geometry` dpi=1.5 ケースがこれを検出した。

### 4.2 スケールの合成

```
物理ピクセル = DIP × zoom × dpi_scale
                     ↑              ↑
              SetTransform      ctx の DPI
```

zoom と DPI が**別レイヤーで直交**する。

### 4.2.1 `snap_to_pixel` は DPI を受け取る必要がある

`crates/noriba-render/src/text.rs:31` に以下がある:

```rust
pub(crate) fn snap_to_pixel(v: f32) -> f32 { v.floor() }
```

`TextEngine::draw_char` / `draw_cluster` がグリフの描画矩形をこれで丸めている。
**現在は D2D 座標が物理ピクセルなので、これは「物理ピクセル境界へのスナップ」として正しく機能している。**

DIP モデルに切り替えると `floor()` は **DIP 境界**へのスナップになり、150% では
1 DIP = 1.5 物理ピクセルなのでグリフ原点が半ピクセル位置に落ちてにじむ。したがって:

```rust
pub(crate) fn snap_to_pixel(v: f32, dpi_scale: f32) -> f32 {
    (v * dpi_scale).floor() / dpi_scale
}
```

純粋関数なので**全 target で単体テストできる** — `dpi_scale = 1.0` で現行と完全一致、
`dpi_scale = 1.5` で 1/1.5 刻みに落ちること。`TextEngine` は `dpi_scale` をフィールドで保持し、
`GridPainter` が `RenderSurface` から受け取って渡す。

### 4.3 決定: zoom は D2D の DPI に合成しない

`SetDpi(96 × dpi × zoom)` として 1 本化する案は検討し、却下した。
P2.5 の受け入れ条件は「本体の描画が完全に同一」であり、zoom の描画機構を変えると
検証すべき変数が 1 つ増える。zoom は現状 `Renderer::set_zoom` の呼び出し元が
`noriba-gui` に存在せず**起動時にしか決まらない**ため、実行時の再レイアウト経路で
誤りを検出する機会もない。分離したまま据え置く。

---

## 5. `noriba-gui` への波及

### 5.1 `present_scale()` に一本化する

`App` は `device` / `surface` / `painter` / `dpi_scale` / `zoom` を持つ。そのうえで:

```rust
impl App {
    /// DIP → 物理クライアントピクセルの唯一の換算係数。
    fn present_scale(&self) -> f32 { self.zoom * self.dpi_scale }
}
```

**決定: DPI を別因子として足すのではなく、zoom と合成した 1 つの因子にする。**
変換サイト 4 箇所は**すでに全部 `* zoom` を掛けている**ため、合成すれば
差分が「`self.renderer.zoom_factor()` を `self.present_scale()` に置換」の 4 箇所で済む。

### 5.2 変換サイト 4 箇所

| 箇所 | 役割 | 修正 | 外した場合の症状 |
|---|---|---|---|
| `app.rs:353` `desired_client_size` | ウィンドウサイズ決定 | `cw * z` → `cw * present_scale()` | 150% でウィンドウが 2/3 の大きさで開く |
| `app.rs:610` `pixel_to_cell` | マウス → セル | `pixel_to_cell_math(.., present_scale(), ..)` | 150% で列 10 のクリックが列 15 になる |
| `app.rs:592` `cursor_pixel_pos` | IMM32 `CFS_POINT` (`window.rs:762-779`) | `cw * present_scale()` | 変換候補窓が左上へズレる。**原点付近では正しく見えるので見逃しやすい** |
| `app.rs:810` `composition_char_pixel_pos` | `IMR_QUERYCHARPOSITION` (`window.rs:1003-1019`) | `cell_w/cell_h` に `present_scale()` | **最高リスク** — `ClientToScreen` を挟むため単純なスケールズレにならない |

**`pixel_to_cell_math` (`app.rs:844-868`) のシグネチャは変更しない。** 純粋関数のまま、
既存テスト (`app.rs:1107-1144`) も生かし、DPI 次元のケースを追加する。

### 5.3 `rescale` と順序

`App::rescale` は `dpi_scale` を更新して `surface.set_dpi()` を呼ぶだけになる (フォント再構築なし)。
呼び出し順序は**すでに正しい** — `main.rs:373` の `rescale` が `main.rs:375` の
`set_client_size` より先に走るため、WM_SIZE 起因の `surface.resize` は新しい DPI を見る。

### 5.4 ドキュメントコメントの修正

以下は現在「クライアント領域ピクセル」としか書いておらず、DIP との区別がない。
**「物理」を明示する**:

- `app.rs:839-843` — `pixel_to_cell_math` の契約 (現状の記述はこの変更で偽になる)
- `window.rs:62-67` — `on_ime_query_pos`
- `window.rs:150-159` — `on_ime_query_char_pos`

### 5.5 決定: `window.rs:379` のハードコード 96 は触らない

`Window::create` 内の `adjust_client_to_outer(client_w, client_h, 96)` は同じクラスの
近似だが、`CreateWindowExW` の**前**なので `hwnd` がまだ存在せず DPI を引く先がない。
この窓は 200×200 のプレースホルダで、直後に実 DPI 込みの `set_client_size` に上書きされる。
実害がないため P2.5 では触らない。

---

## 6. `noriba-gallery` への波及

### 6.1 DPI 対応

- `Viewer` が `dpi_scale` を保持し、`GetDpiForWindow` で初期化する
- **`WM_DPICHANGED` ハンドラを新設する。** gallery は `SetProcessDpiAwarenessContext` で
  PMv2 を宣言しているのに DPI 変更に一切反応していない (`viewer/window.rs`)。
  モニタ間ドラッグで破綻するため P2.5 で塞ぐ

### 6.2 `dpi_scale` 引数の削除

- `Text::draw(ctx, fonts, dpi_scale)` → `Text::draw(ctx, fonts)`、`debug_assert` ごと削除
- `Icon::draw` も同様
- `FontLoader::text_format(style, dpi_scale)` → `text_format(style)`

### 6.3 決定: `TerminalBackdrop` は残す

`TerminalBackdrop` は `MainTerminalContainer::backdrop()` (`main_terminal_container.rs:93`) と
`PreviewCard::backdrop()` (`preview_card.rs:110`) の 2 箇所が使っている実在の部品であり、
P3 では「ターミナルが 0 本の空状態」の背景として役目が残る。

widget #9 は gallery の showcase に**追加**し、両者を並べて見られるようにする。
偽物と本物を同じ縮小率で並置することが、そのまま「0.45x の可読性」の判定材料になる。
どちらを `MainTerminalContainer` / `PreviewCard` が実際に使うかの配線は P3 で決める。

### 6.4 `Cargo.toml`

`noriba-terminal` を再追加する。テキスト計測・省略設計 §9 でいったん外したものだが、
同 spec が「P2.5 で本物のレンダラーを繋ぐ際に再び必要になる見込み」と明記しており想定内である。

---

## 7. widget #9 `ScaledTerminalRenderer`

```rust
pub struct ScaledTerminalRenderer<'a> {
    pub rect: Rect,          // DIP。カード内の配置先
    pub scale: f32,          // 0.4 / 0.45 / 0.5 / 0.6
    pub rows: &'a [&'a Row], // 描く行。GridPainter::paint と同じ形
    pub cols: u16,
    pub lines: u16,
}
```

**`Grid` 型は存在しない。** `noriba-terminal` の `grid.rs` は「単一バッファ + スライドするビューポート」へ書き換えた際に
`Grid` 構造体を削除しており、残っているのは `Row` / `Cursor` の値型だけである。
行の取り出しは `Terminal::visible_row(screen_row) -> Option<&Row>` を 1 行ずつ回して
`Vec<&Row>` を組む (`visible_rows()` は `noriba-gui::Session` 側のヘルパであって
`noriba-terminal` の API ではない)。

描画手順:

1. `PushAxisAlignedClip(rect)` — はみ出しを構造的に禁止する
2. `SetTransform(Scale(s) * Translate(rect.x, rect.y))`
3. `painter.paint(ctx, (0.0, 0.0), ..)` — 配置は行列が担うので origin は 0
4. `SetTransform(identity)` / `PopAxisAlignedClip`

### 7.1 決定: `SetTransform` の禁を意図的に解く

テキスト計測・省略設計 §9 の受け入れ条件は「gallery に `SetTransform` の呼び出しが 1 つも無い」
であった。本 widget はこれを**意図的に破る唯一の場所**になる。

理由は明確である。**transform でスケールしたときにグリフがどう潰れるかこそが
「0.45x は読めるか」の問いそのもの**であり、transform を避けたら検証対象が消える。
P3 の preview card も同じ機構で縮小するため、ここで測るものが本番と一致する。

### 7.2 決定: サンプルは埋め込み ANSI バイト列

リポジトリ内の固定バイト列を `Terminal::feed` に流して `Grid` を作る。
SGR カラー・日本語全角・罫線・絵文字クラスタを意図的に混ぜた「最悪ケース」を仕込む。

ConPTY を立てる案は却下した。忠実度は上がるが、gallery に `noriba-pty` 依存と WakeFn 相当の
配線が必要になり、かつ**毎回描画内容が違うので目視の回帰検査が成立しない**。

---

## 8. テスト戦略

### 8.1 制約: グリフを含む golden 画像はマシン固有になる

gallery のフォントは `include_bytes!` でバンドルされている (`gallery/src/fonts.rs`) が、
`GridPainter` が使う本体のターミナルフォントは **system-installed の `Cascadia Mono`**
(`noriba-config/src/schema.rs:82`) である。さらに `apply_text_rendering_params` が
ClearType のガンマ / コントラスト / cleartype level を**ユーザーのシステム設定から継承**する。

したがって**グリフを含む golden 画像はマシン固有**であり、fixture としてリポジトリに
コミットしても他の環境で即座に壊れる。

そこで 2 段に割る。

### 8.2 ① `grid_geometry.rs` — コミットする本命の回帰テスト (グリフを描かない)

背景パス・選択パス・カーソル塗りはすべて `FillRectangle` であり、
**ラスタライズ非依存＝完全に決定的**である。そして P2.5 が変えるのは
**まさにジオメトリ** (DPI・原点・transform 合成) であって、ラスタライズではない。

- オフスクリーン `ID2D1Bitmap1` (`D2D1_BITMAP_OPTIONS_TARGET`) にセルごとに別色の背景を持つ
  グリッドを描く
- staging bitmap 経由で読み戻し、**計算した位置のピクセル色を厳密一致で assert** する
- **ハッシュではなくサンプル点方式にする。** 期待位置を `painter.cell_size()` から導出すれば、
  環境のフォント advance が違っても壊れない
- ケース:
  - dpi = 1.0 / 1.5 / 2.0
  - origin = (0,0) / (37,19)
  - transform = identity / 0.45x
  - グリッド外が clear 色であること (§3.6 の `Clear` 移動を守る)

**dpi ≠ 1.0 のケースは Step 2 の時点では書けない** (DIP モデルがまだ入っていないため)。
Step 2 では dpi = 1.0 / origin 2 種 / transform 2 種を書き、Step 3 で dpi = 1.5 / 2.0 を追加する。
**Step 2 で書いたケースが Step 3 の前後で不変であること**が、DIP モデル導入の合格判定になる。

Windows 限定の統合テストとし、既存の `noriba-render/tests/device_smoke.rs` と同じ扱いに揃える。

### 8.3 ② `grid_golden` — `#[ignore]`、fixture をコミットしない (グリフ込み)

フル内容 (SGR・日本語・絵文字・カーソル 3 種・選択・IME オーバーレイ) を PNG に吐き、
ハッシュを表示するだけのテスト。**同一マシン・同一セッション内で** before/after を
突き合わせるための道具である。採った値は plan doc に記録する。

### 8.4 chicken-and-egg — タスク順序で解く

現在の `Renderer` はオフスクリーンに描けないため、リファクタ前に baseline を採れない。
これは順序で解く (§9)。**Step 1 でフレーム所有分離だけを行い**、テストを書ける体にしてから
Step 2 で baseline を固定し、Step 3 の DPI 変更をそれで守る。

**Step 1 は「誰が `BeginDraw` を呼ぶか」だけの機械的変更で、描画コールを 1 行も変えない。**
diff レビューと目視 QA で守る。意味を変える変更 (Step 3) だけが自動テストで守られる、という配分。

Step 1 は所有権が大移動するため行数的には最大の変更になる。**commit を細かく割り、
1 commit ごとにビルドと起動確認を挟む**運用とする。

---

## 9. タスク順序

| # | やること | 何が守るか |
|---|---|---|
| 1 | `Frame` RAII + `GridPainter` 抽出、device/surface を gui/gallery へ移管。**DPI は触らない。描画コールを変えない** | diff レビュー + 目視 QA |
| 2 | `grid_geometry.rs` (dpi=1.0 のみ) を新設。`grid_golden` を走らせ、この時点のハッシュを plan doc に記録 | — |
| 3 | DIP モデル導入 (bitmap DPI / font baking 撤廃 / `present_scale()` / `rebuild_text_engine_for_dpi` 削除) | dpi=1.0 で ① が不変 + dpi=1.5/2.0 の新ケース |
| 4 | `Text::draw` / `Icon::draw` / `FontLoader` から `dpi_scale` 引数と `debug_assert` を削除 | コンパイル + gallery 目視 |
| 5 | gallery に `WM_DPICHANGED` を実装 | 150% モニタへのドラッグで追随 |
| 6 | widget #9 `ScaledTerminalRenderer` 新設 | 「0.45x は読めるか」への回答 |
| 7 | docs: 上位 spec §7.1 に P2.5 行を追加、QA doc 執筆 | — |

---

## 10. 受け入れ条件

- [ ] `cargo test --workspace` / `cargo fmt --all --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo build --workspace` が緑
- [ ] `Renderer` 型がコードベースから消えている
- [ ] `rebuild_text_engine_for_dpi` が消えている
- [ ] `swapchain.rs` に `96.0` のリテラルが 1 箇所 (`bitmap_props` の基準値) しか残っていない
- [ ] `Text::draw` / `Icon::draw` / `FontLoader::text_format` から `dpi_scale` 引数と `debug_assert` が消えている
- [ ] `grid_geometry.rs` が dpi 1.0 / 1.5 / 2.0 で緑
- [ ] `snap_to_pixel` の単体テストが**非 Windows でも走る** (§4.2.1)
- [ ] **本体 (100% DPI):** 既存 QA doc 2 本 ([rc.0](../../manual-qa-v0.3.0-rc.0.md) / [rc.1](../../manual-qa-v0.3.0-rc.1.md)) を再走し、描画が前後で同一
- [ ] **本体 (150% DPI):** ウィンドウサイズ / マウス選択の当たり / IME 変換候補窓の位置が、画面**右下**のセルで正しい
- [ ] **本体:** 100% モニタと 150% モニタの間でウィンドウをドラッグしても破綻しない
- [ ] **gallery (150% DPI):** 全 widget が本来のサイズで表示される (rc.2 で保留した「絶対サイズと文字の可読性」の回収)
- [ ] **gallery:** `cargo run -p noriba-gallery` を洋一郎さんが実行し、widget #9 の 0.4 / 0.45 / 0.5 / 0.6x を見て
      「プレビューとして読めるか」を判定できている

---

## 11. 上位 spec の改訂

[UI リセット設計](2026-09-11-noriba-ui-reset-design.md) §7.1 の Phase タイムライン表に
**P2 と P3 の間へ P2.5 の行を追加**する:

| Phase | 対象 | Branch | Deliverable | Acceptance | Version |
|---|---|---|---|---|---|
| **P2.5** | レンダー層の準備 | `feature/ui-reset-p2.5-render-prep` | フレーム所有分離 / DIP モデル / `dpi_scale` 引数削除 / widget #9 | 本体の描画が 100% DPI で同一、150% で本体も gallery も正しいサイズ | v0.3.0-rc.3 |

あわせて同 §7.1 の「実装状況」表にも P2.5 行を追加する。

---

## 12. 再検討条件

- **Step 1 完了時点で本体の描画に差分が出た** → `Clear` の移動 (§3.6) をいったん戻し、
  `GridPainter::paint` の中に残したまま P3 へ送る
- **`grid_geometry.rs` が環境差で不安定だった** (GPU / WARP / ドライバ) → サンプル点方式の
  厳密一致を諦め、許容誤差付きの比較に緩める。テスト自体は捨てない
- **§4.2.1 の `snap_to_pixel` 修正を入れてなお 150% でグリフがぼやけた** → セル**原点**
  (`col * cell_w`) 自体の物理ピクセル境界へのスナップまで踏み込む。現状はグリフ矩形しか
  スナップしていないため、セル原点の端数は残る
- **widget #9 で 0.45x が読めないと判定された** → preview card の縮小率そのものを見直す。
  これは UI リセット設計 §4.3 Preview Carousel のパラメータ変更になるため、上位 spec を改訂する

  **注**: 実際には §4.3 に該当パラメータは存在しなかった。0.45x NG / 0.50x OK と判定され
  (2026-09-12)、§4.3 に「縮小率 0.50 以上」の測定制約を追加する形で反映した。

---

## 13. 参考

- [UI リセット設計](2026-09-11-noriba-ui-reset-design.md) §3.2 (Widget カタログ #9) / §4.2 (WM_PAINT 描画パイプライン) / §7.1 (Phase タイムライン)
- [テキスト計測・省略設計](2026-09-12-noriba-text-measurement-design.md) §3.5 (計測は常に DIP) / §4.5 (`dpi_scale` との整合) / §7 / §8
- [manual QA v0.3.0-rc.2](../../manual-qa-v0.3.0-rc.2.md) — P2.5 へ持ち越した保留項目
- [ADR 0001](../../adr/0001-ui-framework-not-adopted.md) — 単一 D2D + 自作ウィジェット層
- [ADR 0002](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md) — Rust 1.98.1 / `windows` `=0.62.2`
