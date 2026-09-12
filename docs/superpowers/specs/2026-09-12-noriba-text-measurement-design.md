# noriba テキスト計測・省略設計 — gallery の幅モデル確定

**作成日:** 2026-09-12
**対象バージョン:** v0.3.0-rc.3
**Status:** Draft (洋一郎さんレビュー待ち)

**関連ドキュメント:**
- 上位 spec: [UI リセット設計](2026-09-11-noriba-ui-reset-design.md) — 本 spec は §3.2 #9 と §3.3 を**部分的に改訂**する (本文 §7)
- 発見元: [manual QA v0.3.0-rc.2](../../manual-qa-v0.3.0-rc.2.md) — P2 の目視 QA
- 継承する ADR: [ADR 0001](../../adr/0001-ui-framework-not-adopted.md) (単一 D2D + 自作ウィジェット層)

**由来:**
P2 (13 composed widgets) の実装は 15 タスクすべてがレビューを通過し、全 4 検証コマンドが緑だった。
にもかかわらず、洋一郎さんが `cargo run -p noriba-gallery` を実行した最初の 1 回で、
**レビューが 1 件も検出できなかった描画バグが 2 つ**見つかった。

見逃された理由は明確である。**gallery は Win32 メッセージループのアプリで、
実装エージェントもレビューエージェントも起動できない。** サブエージェントのシェルから
起動するとウィンドウが閉じられるまでブロックし、そもそもピクセルを見る手段がない。
そのため全レビューは静的解析と算術検証に限られ、「実際に描いたらどう見えるか」は
誰も確認していなかった。本 spec はその 2 つのバグのうち 1 つ (テキストの折り返し) を
根本から解消し、あわせて**幅の契約を明文化する**。

もう 1 つ (DPI) は §8 のとおり P2.5 に送る。

---

## 1. 背景 — 発見された 2 つのバグ

### 1.1 バグ A: テキストが折り返して矩形の外に描かれる

`crates/noriba-gallery/src/primitives/text.rs` の `Text::draw` は:

- `SetWordWrapping` を**一度も呼んでいない** → DirectWrite の既定 `DWRITE_WORD_WRAPPING_WRAP` が適用される
- `DrawText` に `D2D1_DRAW_TEXT_OPTIONS_CLIP` を**渡していない** → はみ出した分が矩形外に描画される

矩形の高さは 1 行分しか与えていないため、折り返した 2 行目が**下にはみ出す**。

これに「幅の見積もりがゼロマージン」が重なった。実測値:

| 箇所 | 与えられた幅 | 必要な幅 | 結果 |
|---|---|---|---|
| gallery の `PillButton` "New Project" | 132.0 (ハードコード) | `preferred_width()` = 138.08 | 6px 不足 → 折り返し |
| `ProjectHeader` の `+ PS7` | 79.6 (= `preferred_width()`) | テキスト矩形 21.6 に対し見積もり 21.6 | **スラック 0.0** |
| `ProjectHeader` のプロジェクト名 | `approx_text_width` の推定 168.5 | 実測はそれより広い | 折り返し |
| ターミナル本文のラン | `CELL_W_PX = 7.8` × 文字数 | 実測はわずかに広い | 次行と重なる |

**ゼロマージンである決定的な証拠:** `+ PS5` は収まるのに `+ PS7` と `+ WSL` は折り返す。
3 つとも JetBrains Mono (等幅) の 3 文字で、`preferred_width()` は同一の 79.6 である。
違うのは x 座標のサブピクセル位置だけ (629.2 / 716.8 / 804.4)。
**余裕が文字通り 0 なので、小数点以下の配置で結果が変わっている。**

### 1.2 根本原因

`widgets/mod.rs` の `approx_text_width` は、文字数にフォントファミリ別の固定比率
(JetBrains Mono 0.60 / Plus Jakarta Sans 0.52 / Material Symbols 1.0) を掛けて幅を推定する。
毎フレーム `IDWriteTextLayout` を作ることを避ける判断自体は妥当だったが、
**「推定が外れたときに何が起きるか」が設計されていなかった。**
`Text` が折り返す設定だったため、数 px の過小評価が「ボタンから文字が飛び出す」まで増幅された。

### 1.3 バグ B: DPI (本 spec のスコープ外)

`viewer/window.rs` は `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` を宣言しながら、
`GetDpiForWindow` を呼ばず、`dpi_scale` フィールドも `WM_DPICHANGED` ハンドラも持たず、
17 箇所すべてでリテラル `1.0` を渡している。150% 環境で全体が 1/1.5 のサイズになる。
§8 のとおり P2.5 で扱う。

---

## 2. 決定 — 幅モデル

**taffy が矩形を決める。widget は自分でサイズを変えない。入りきらないテキストは中央省略する。**

これは新規の決定ではなく、**上位 spec §4.1 が既にそう書いていたものの明文化**である。
§4.1 のレイアウトツリーは全ノードが `fixed w` か `flex-grow` で、
**内容でサイズが決まるノードは 1 つも存在しない。**

この結論を採る決め手は 3 つ:

1. **spec §4.1 が既にそうなっている** — content-sized なノードが無い
2. **mockup もそうしている** — サイドバーの名前に CSS の `truncate` が指定されている
3. **名前はユーザーデータで長さに上限がない** — ターミナル名は spec §1.2 のとおり
   OSC 0/2 でシェルから自動更新される。内容可変幅にすると、長い名前のターミナルが
   1 つ生まれた瞬間に `[+ PS5][+ PS7][+ WSL]` が画面外へ押し出される

### 2.1 帰結 — 2 方向に分かれる

| 方向 | 対象 | 必要なもの |
|---|---|---|
| **widget が内容に合わせる** (有界・短い) | `PillButton::preferred_width` (`PS5`)、`Badge` (`999`)、name pill | **正確な実測**。見積もりが外れると自分のラベルを省略してしまう |
| **内容が widget に合わせる** (無界・ユーザーデータ) | ProjectHeader のプロジェクト名、サイドバーのターミナル名 | **中央省略**。計測精度は不要 |

### 2.2 省略位置は「中央」

末尾省略ではなく中央省略を採る。ターミナル名は `Next.js (:3000)` のように
**識別情報 (ポート番号) が末尾にある**ため、末尾を落とすと似た名前が区別できなくなる。

```
末尾省略: Payment Webhook (:4…     ← ポートが読めない
中央省略: Payment Web… (:4242)     ← 両端が残る
```

DirectWrite の `DWRITE_TRIMMING` は末尾省略しか持たないため、中央省略は自前実装する (§4)。

---

## 3. テキスト計測層

### 3.1 API

`crates/noriba-gallery/src/fonts.rs` の `FontLoader` に追加する。
`FontLoader` は既に DirectWrite factory とカスタムフォントコレクションを所有し、
**全 widget の `draw` が既に `&FontLoader` を受け取っている**ため、新たな引数の経路が要らない。

```rust
/// The one thing widgets need from the font stack in order to lay out.
///
/// A trait, not a concrete `&FontLoader`, so pure-data geometry code and
/// its tests never have to reach DirectWrite — see §3.2.
pub trait TextMeasure {
    /// Advance width of `text` in `style`, in DIPs at 96 DPI.
    fn measure(&self, style: TextStyle, text: &str) -> f32;
}

impl TextMeasure for FontLoader { /* CreateTextLayout -> GetMetrics().width */ }
```

### 3.2 決定: 計測は具象型ではなくトレイトで受け取る

`preferred_width` などが `&FontLoader` を直接受け取ると、**pure-data のジオメトリ計算と
そのテストが DirectWrite に依存する**。`FontLoader` は COM オブジェクトを所有するため
テスト用にモックできず、`ProjectNode` の badge 配置テストのような
現在 全 target で走っているテストが Windows 限定に落ちる。

これはクレートが `lib.rs` で自ら宣言している
「pure-data モジュールはどの target でもコンパイルでき、Windows ホスト無しで
テストが走る」という性質を壊す。

したがって計測は `TextMeasure` トレイト越しに渡す。テストは
「1 grapheme = 1.0」のような偽実装を渡せばよく、**ジオメトリのテストは全 target で
走り続ける**。§4.2 で `middle_truncate` に用いるのと同じ原則を、
計測を必要とする全経路に一貫して適用する。

### 3.3 決定: 戻り値は `Result` にしない

`preferred_width()` はレイアウト算術の内側で使われるため、`?` が全経路に伝播すると
呼び出し側が壊滅的に読みにくくなる。**計測の失敗は「幅が少しズレる」であるべきで、
「UI が出ない」であってはならない。**

DirectWrite が失敗した場合のフォールバックは
`style.size_px() * 0.75 * grapheme 数` とし、`tracing::warn!` を出す。
比率 0.75 は**意図的に過大**である。intrinsic sizing において
過大評価は「ボタンが少し広い」で済むが、過小評価は
「自分のラベルを自分で省略する」というバグ A そのものを再現するためである。

### 3.4 決定: 等幅の高速パスを持たない

「JetBrains Mono の advance を 1 回測って文字数を掛ける」案は検討し、却下した。
セッション名は OSC 0/2 でシェルから来るため**日本語が入りうる**。全角は 2 セル幅なので
文字数 × advance は壊れる。「掛け算で済ませる」がバグ A の発端であり、
等幅だけそれを残すのは筋が悪い。**全て実測し、キャッシュで速くする。**

### 3.5 決定: 計測は常に DIP 空間

`dpi_scale = 1.0` 相当で計測する。幅モデル (§2) が「taffy が DIP で矩形を決める」である以上、
計測も DIP でなければ噛み合わない。

**これは P2.5 への意図的な継ぎ目である。** P2.5 で D2D 側に DPI を持たせれば、
この層は一切変更不要になる。

### 3.6 キャッシュ

```rust
RefCell<HashMap<TextStyle, HashMap<String, f32>>>
```

- **`RefCell`**: `&FontLoader` 経由で使うため内部可変性が必要。gallery も P3
  (上位 spec §4.2 の WM_PAINT 一本化) もシングルスレッドなので `RefCell` が正しい。
  理由をコード内コメントに残す
- **2 段にする理由**: `HashMap<(TextStyle, String), f32>` では `&str` で引くたびに
  `String` を確保することになる。内側を `HashMap<String, f32>` にすれば
  `Borrow<str>` により**確保なしで引ける**
- **追い出しなし**: キーの異なり数は gallery で約 40、P3 でもプロジェクト数 +
  ターミナル数に有界。上限が構造的に存在するためエビクションは不要。根拠をコメントに残す

### 3.7 テスト

`measure_text` 自体は DirectWrite を要するため Windows 限定の統合テストとする
(`crates/noriba-render/tests/device_smoke.rs` と同形)。検証するのは不変条件:

- 空文字列は `0.0`
- 同じ文字列を 2 回測ると同じ値 (キャッシュが値を変えない)
- 長い文字列は短い文字列より広い
- **等幅では `"MMM"` と `"iii"` が同幅、プロポーショナルでは異なる幅**
  — これがまさに `approx_text_width` に表現できなかった性質である

---

## 4. `Text` の中央省略

### 4.1 `Text::draw` の変更 3 点

1. `SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)` を設定する
2. `DrawText` に `D2D1_DRAW_TEXT_OPTIONS_CLIP` を追加する (省略との二重の保険)
3. 描画前に、入りきらなければ中央省略した文字列に差し替える

### 4.2 決定: 省略ロジックは計測関数を受け取る純粋関数にする

```rust
pub fn middle_truncate(
    text: &str,
    max_w: f32,
    measure: impl Fn(&str) -> f32,
) -> String
```

**本 spec で最も重要な設計判断である。** 計測を引数で受け取ることで、
このロジックだけは**全 target で単体テストできる**。偽の計測関数
(「1 grapheme = 1.0」) を渡せば、DirectWrite なしで境界条件を網羅できる。

バグ A が 15 レビューを通過した理由は「gallery を誰も実行できなかった」ことだった。
**同じ形の再発を防ぐ手段は、面白いロジックを D2D の向こう側に置かないことである。**
`Text::draw` は計測関数を束ねて渡すだけの薄い層になる。

### 4.3 アルゴリズム

```
1. measure(text) <= max_w なら text をそのまま返す      // 大半のケース、キャッシュ 1 回
2. measure("…") > max_w なら 空文字を返す               // 箱が省略記号より狭い退化ケース
3. grapheme 単位に分割し、残す総数 k を二分探索する
     head = 前から ceil(k/2)、tail = 後ろから floor(k/2)
     measure(head + "…" + tail) <= max_w を満たす最大の k
```

計測回数は 30 grapheme で 5 回程度、2 フレーム目以降はキャッシュヒット。

**grapheme 単位にする理由**: セッション名には絵文字や結合文字が入りうる。
char 境界で切ると結合列が壊れる。`noriba-terminal` が既に `cluster_cell_width` /
`char_cell_width` でクラスタを丁寧に扱っている以上、**UI 層だけ雑にするのは一貫しない。**
`unicode-segmentation` は既に workspace 依存 (`noriba-terminal` が使用中) のため、
`noriba-gallery` の `Cargo.toml` に 1 行追加するのみ。

### 4.4 決定: モードを持たない

`Text` は**常に中央省略する**。§5 で偽ターミナルが背景になるため、
「無言でクリップしたい」ケースが消える。分岐を持たないことを選ぶ。

`Icon` は 1 グリフなので折り返しようがないが、クラスごと潰すため `NO_WRAP` を入れる。

### 4.5 `dpi_scale` との整合

現在 `Text::draw` は `dpi_scale` を受け取り、フォントを `size_px * dpi_scale` で作る。
一方 計測は DIP 固定 (§3.5) である。**P2 の間は全呼び出しが `1.0` なので一致するが、
両者がズレると省略判定が狂う。**

P2.5 で D2D 側に DPI を持たせた時点でこの引数は不要になり削除される。
その意図をコード内コメントに残し、P2.5 が拾えるようにする。

### 4.6 テスト (偽計測関数、全 target で走る)

- 入りきる → 文字列がバイト単位で不変
- 1 grapheme ぶん超過 → 中央が落ち、結果は必ず `max_w` 以下
- 可能な限り先頭と末尾の grapheme が残る
- `max_w` が `…` より狭い → 空文字
- 空文字入力 → 空文字
- **結合文字・絵文字クラスタが分割されない**

---

## 5. 偽ターミナルの縮小

### 5.1 なぜ縮めるのか

P2 の `ScaledTerminalRenderer` (345 行) は、上位 spec §3.2 #9 が
「既存 `Renderer::draw_grid` を `SetTransform(scale)` で縮小描画」と指定したものである。
しかし `noriba_render::Renderer::draw()` は自前の `GraphicsDevice` と `RenderSurface` を
所有し、関数内で `begin_draw` (renderer.rs:373) → `end_draw` (:480) → `present` (:481) まで
完結している。**フレームを丸ごと所有しているため gallery のフレームに入れ子にできない。**

その結果できたのは**劣化した複製**である:

| | P2 の複製 | 本物 (`noriba-render`) |
|---|---|---|
| セル幅 | `CELL_W_PX = 7.8` のハードコード | `TextEngine::cell_size()` = DirectWrite の実測 |
| カーソル | なし | あり |
| 選択範囲 | なし | あり |
| SGR 属性 | 無視 | 対応 |

**ターミナル本文の行重なりは、この複製のハードコード 7.8 が原因である。**

gallery におけるターミナル中身の役割は、`PreviewCard` と `MainTerminalContainer` の
**枠を評価するための背景**であり、判定対象はヘッダ帯・✕ボタン・グラデーションバー・
枠線・グロー・角丸である。背景を出すために 345 行のセルループは過剰である。

### 5.2 置き換え

```rust
pub struct TerminalBackdrop { pub rect: Rect, pub style: TextStyle }
```

暗色で塗り、あらかじめ用意した数行を描き、クリップする。
**セルループも `SetTransform` も持たない。**

**縮尺パラメータを廃止する。** `PreviewCard` は `LabelSm` (11px)、
`MainTerminalContainer` は `CodeBody` (13px) を渡す。スケール変換ではなく
フォントサイズで大小を表現する。帰結:

- **gallery から `SetTransform` が完全に消える** → 将来 DPI のグローバル変換を
  入れたときの合成事故のリスクが構造的に無くなる
- **`CELL_W_PX` が消えるため、行重なりバグが原因ごと消える**
- **Task 9 で追加した依存のうち `noriba-terminal` (`Row`/`Cell`/`Color` 用) が不要になる**。
  複製のために足した依存が、複製の削除で戻る。P2.5 が本物のレンダラーを繋ぐ際に
  再度必要になる見込みだが、**使っていない依存を残すよりは実態に合わせる**。
  なお `windows-numerics` は**残る** — 当初は `Matrix3x2` 用として一緒に消せると
  書いていたが、これは誤りだった。`Vector2` を `PreviewCard` のグラデーションバーが
  使っており、ターミナルレンダラーとは無関係に必要である。消えるのは
  `Matrix3x2` の利用のみ

---

## 6. 呼び出し側の是正

### 6.1 実測への切り替え

計測が必要な関数はすべて `&dyn TextMeasure` を受け取る (§3.2)。
`&FontLoader` ではないため、**これらの関数のテストは全 target で走り続ける**。

| 対象 | 変更 |
|---|---|
| `PillButton::preferred_width` | `(&self, m: &dyn TextMeasure) -> f32` |
| `Badge::preferred_width` | `(count: u32, m: &dyn TextMeasure) -> f32`。`16.0 + digits * 7.0` を実測へ |
| `MainTerminalContainer::name_pill_rect` | `(&self, m: &dyn TextMeasure) -> Rect` |
| `ProjectNode::badge` | `(&self, m: &dyn TextMeasure) -> Badge` |
| `ProjectHeader::{name_rect, shell_button, shell_group_width}` | `m: &dyn TextMeasure` を受け取る |
| gallery の PillButton セクション | ハードコード `132.0` → `preferred_width()` |
| `widgets::approx_text_width` | **削除** (テストごと) |

`draw` 系は既に `&FontLoader` を持っているため、`&*fonts` をそのまま渡せる。

### 6.2 `ProjectHeader::name_rect` を「空き幅から」に変える

内容から幅を決めるのをやめ、空き幅 (左インセットから shell グループ左端まで、
rename/delete の 2 ボタン分を除く) から決める。名前が長ければ中央省略され、
アクションボタンはその境界に収まる。

これは幅モデル (§2) の徹底であり、副産物として
**P2 の最終レビューが M6 として挙げた「長いプロジェクト名が rename/delete を
shell pill に押し込む」問題が構造的に起きなくなる。**

### 6.3 `hit_test` への波及範囲

全 widget を確認した結果、`&FontLoader` が必要になるのは **`ProjectHeader::hit_test` だけ**である。

| widget | `hit_test` が使うもの | fonts |
|---|---|---|
| `ProjectHeader` | `shell_button()` | **要** |
| `ProjectNode` | `delete_button` / `chevron_rect` / `positioned_item` (badge は使わない) | 不要 |
| `MainTerminalContainer` / `PreviewCard` | `close_button()` (固定サイズ) | 不要 |
| `Sidebar` / `SidebarHeader` | `add_button()` (固定サイズ) | 不要 |

`ProjectNode` と `TerminalListItem` の名前テキストは既に兄弟要素で境界が決まっているため、
省略が入れば追加変更なしで正しくなる。

**P3 の正しい形は「フレーム頭で layout を 1 回計算し、`draw` と `hit_test` が同じ結果を読む」**
である (taffy のモデルそのもの)。本 spec ではそこまで踏み込まず
`ProjectHeader::hit_test(point, fonts)` に留める。方向性のみ記録する。

---

## 7. 上位 spec の改訂

本 spec は [UI リセット設計](2026-09-11-noriba-ui-reset-design.md) を 2 点改訂する。

### 7.1 §3.2 #9 `ScaledTerminalRenderer` を P2.5 へ移動

#9 は「既存 `Renderer::draw_grid` を再利用」と定義されており、
**P2.5 でレンダラーからフレーム所有を分離するまで実装不能**である (§5.1)。

したがって **P2 の成果物は 13 widget ではなく 12 widget + 背景プレースホルダ**とする。

### 7.2 §3.3 から ScaledTerminalRenderer の showcase を削除

「ScaledTerminalRenderer (0.4x / 0.5x / 0.6x)」セクションを削除する。
このセクションが答えるはずだった問い —「0.45x のプレビューは読めるか」— は
**偽物では答えられない**。本物のレンダラーで実サイズを見て初めて判定できるため、
P2.5 に持っていく。

---

## 8. スコープ外 — P2.5 に送るもの

**追記 (2026-09-12):** P2.5「レンダー層の準備」は実装済みである。以下の 4 項目はすべて完了した。
詳細は [レンダー層準備設計](2026-09-12-noriba-render-layer-prep-design.md) を、上位 spec の
phase 表は [UI リセット設計](2026-09-11-noriba-ui-reset-design.md) §7.1 を参照。

以下は本 spec では扱わず、**P2 と P3 の間に置く独立フェーズ P2.5「レンダー層の準備」**で扱う。

| 作業 | 受け入れ条件 |
|---|---|
| `Renderer` から begin/end/present の所有を分離し、借りたコンテキストに描ける形にする (上位 spec §4.2 の「1 フレーム 1 Present」が要求) | **本体アプリの描画が完全に同一** — 既存 QA doc 2 本で確認 |
| DPI の正しい適用 (`RenderSurface` + 本体の二重スケール解消 + gallery) | **意図的に変わる** — 150% で本体も gallery も正しいサイズになる |
| **`Text::draw` / `Icon::draw` から `dpi_scale` 引数を削除する** — 現在この引数は全呼び出しがリテラル `1.0` で、計測 (常に DIP) と描画フォーマット (`size_px * dpi_scale`) が一致することを `debug_assert` だけが守っている。**リリースビルドでは消えるため、1.0 以外を渡した瞬間に「測ったサイズと描くサイズが違う」状態が無言で成立する。** D2D 側に DPI を持たせれば引数自体が不要になり、この危険が構造的に消える | 引数と `debug_assert` の両方が消えていること |
| `ScaledTerminalRenderer` (本 spec §7.1 で移動) | 本物のレンダラーで 0.4〜0.5x が読めるかを判定 |

**P2.5 を P3 に含めない理由:** このリファクタの正しさを確かめる唯一の方法は
「前後で本体の描画が変わらないこと」であり、**比較対象となる既知の正常状態が
存在する間しか検証できない**。上位 spec §7.1 は P3 を
「現行 UI 破棄 + 新 UI 全面移行、唯一の後戻り不可ライン」と定義しているため、
P3 に含めると比較対象そのものが消え、不具合が出たときに
レンダラー分割と UI 合成のどちらが原因か永久に切り分けられなくなる。

### 8.1 簿記 — P2 の受け入れは条件付きになる

DPI が P2.5 に行くため、P2 の目視 QA で判定できるのは
**比率・色・状態遷移・レイアウト**までである。
**絶対サイズと文字の可読性は P2.5 完了後に持ち越す。**
QA doc にこの旨を明記する。

---

## 9. 受け入れ条件

- [ ] `cargo test --workspace` / `cargo fmt --all --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo build --workspace` が緑
- [ ] `middle_truncate` の単体テストが**非 Windows でも走る** (偽計測関数を使用)
- [ ] `widgets::approx_text_width` がコードベースから消えている
- [ ] `ScaledTerminalRenderer` と `CELL_W_PX` が消えている
- [ ] `noriba-gallery` の `Cargo.toml` から `noriba-terminal` が消えている (`windows-numerics` は `Vector2` のため残る)
- [ ] gallery に `SetTransform` の呼び出しが 1 つも無い
- [ ] **`cargo run -p noriba-gallery` を洋一郎さんが実行し、以下を確認**
  - [ ] `PillButton` のラベルがボタンからはみ出していない
  - [ ] `+ PS5` `+ PS7` `+ WSL` の 3 つとも 1 行で収まっている
  - [ ] `ProjectHeader` のプロジェクト名が 1 行で、rename/delete が shell pill に重なっていない
  - [ ] ターミナル背景の行が重なっていない
  - [ ] 長い名前を与えたとき、**中央省略されて両端が読める**
- [ ] 本体アプリ (`cargo run -p noriba-gui`) が従来どおり動く (本 spec は本体に触れない)

---

## 10. 参考

- 発見元: [manual QA v0.3.0-rc.2](../../manual-qa-v0.3.0-rc.2.md)
- 改訂対象: [UI リセット設計 §3.2 #9 / §3.3](2026-09-11-noriba-ui-reset-design.md)
- 実装が不可能だった理由の出所: `crates/noriba-render/src/renderer.rs:359-481`
- 本物のセルメトリクス: `crates/noriba-render/src/text.rs:105` (`TextEngine::cell_size`)
