# spike-03 CoreText notes

## 実装メモ

- 使用 crate versions (`cargo info` で crates.io latest を 2026-09-25 に再確認済み。
  plan skeleton のコメントは `core-text = "20"` / `core-graphics = "0.24"` を
  想定していたが、crates.io 実測ではどちらも 2 段ほど先だった):
  - `core-foundation = "0.10"` (0.10.1 が resolve された。skeleton には
    明示されていなかったが `CFMutableAttributedString` / `CFRange` /
    `CFString` を直接組み立てるために直接依存として追加した)
  - `core-text = "22"` (22.0.0)
  - `core-graphics = "0.25"` (0.25.0)
  - `unicode-width = "0.2"` (0.2.2)
  - `image = { version = "0.25", default-features = false, features = ["png"] }`
    (0.25.10。skeleton の Cargo.toml には無かった追加依存 — 理由は下記
    「実装方針の選択」節)
- **実装方針の選択: Option A (PNG 出力) を採用、Option B (Metal texture
  blit) は不採用。**
  - 理由: この spike が検証すべきなのは「CoreText で 英数/CJK/絵文字が
    正しく (フォールバック込み・カラーで) 描画されるか」と「Q2 メトリクス
    実測」であり、どちらも `CTLine::draw` を `CGBitmapContext` に対して
    呼べば完結する。Metal texture へのブリット (Option B) は
    「CoreText で描画したビットマップを Metal テクスチャとして GPU に
    転送し画面表示する」という**追加の統合レイヤー**を足すだけで、
    CoreText 自体の glyph 描画品質検証には何も寄与しない。
  - 結果として、**このクレートは spike-01/02 と異なり AppKit/Metal に
    一切依存しない** (`objc2` 系クレートを Cargo.toml から完全に除外)。
    `main()` は `NSApplication` を起動せず、ウィンドウなしで
    `cargo run` だけで完結して PNG を1枚出力する。ウィンドウのライフ
    サイクル (`applicationDidFinishLaunching:` 待ち等) を経由しないため、
    目視確認以外の「動いたかどうか」の確認は生成された PNG ファイルの
    存在とサイズだけで機械的に判定できる。
  - PNG エンコードは `core-graphics` crate がラップしていない ImageIO の
    `CGImageDestination` を自前 FFI 宣言するのではなく、pure Rust の
    `image` crate (`features = ["png"]` のみ、他コーデックは
    `default-features = false` で落とした) に委譲した。
    `CGContext::create_bitmap_context` → 描画 → `CGContext::data()` で
    生の RGBA8 バッファを取り出し、`image::RgbaImage::from_raw` に渡すだけ。
- **CoreText API サーフェス** (`core-text` 22.0.0 のソースを直接読んで確認。
  `docs.rs` のバージョンと実際の crates.io resolve 版で API 形状が
  一致していることも確認済み):
  - `core_text::font::new_from_name(name: &str, pt_size: f64) -> Result<CTFont, ()>`
  - `CTFont::ascent() / descent() / leading() -> CGFloat` — brief 記載の
    まま存在。
  - `CTFont::family_name() -> String` — 実際にどのフォントが解決された
    かをログに出すのに使用 (SF Mono フォールバック確認用)。
  - `CTFont::clone_with_font_size(&self, size: f64) -> CTFont` — 同じ
    ファミリのまま表示用に大きいサイズの CTFont を複製するのに使用。
  - advance-width 測定は `core-text` クレート自身の `run.rs` 内蔵テスト
    (`create_runs`) と全く同じパターンで実装した:
    `CFMutableAttributedString::new()` → `replace_str` → `set_attribute`
    (unsafe, `kCTFontAttributeName` は extern static) →
    `CTLine::new_with_attributed_string` →
    `CTLine::get_typographic_bounds().width`。plan skeleton の
    pseudocode (`unimplemented!` プレースホルダ) はこの一次ソースの
    テストコードでそのまま埋められた。
- **CGBitmapContext の座標系**: 自前で `CGBitmapContextCreate` した
  コンテキストは (UIKit の `drawRect:` コンテキストと違って) **flip
  されていない** — 原点は左下、y は上向きが正、`CTLineDraw` が期待する
  座標系とそのまま一致するため、追加の `CGContextTranslateCTM` /
  `CGContextScaleCTM` によるフリップは不要と判断した。一方で
  `CGBitmapContextGetData` が返す生バッファ自体は (座標系の向きとは
  独立に) 常に **top-down** (先頭バイトが画像の一番上の行) で格納される、
  という広く知られた CoreGraphics の仕様に基づいて実装した
  (`render_evidence_png` のコメント参照)。この認識に基づき、
  「キャンバス上部にテキストを置きたい」場合の baseline y 座標を
  `height - padding - ascent` として計算している。
  - **この座標系の理解は実機での目視確認では未検証** (後述「実行状況」
    節の通りこの subagent は `cargo run` を実行していない)。もし
    生成された PNG が上下反転していたら、この座標変換の理解が誤っている
    ことになる — 洋一郎さんの実機確認時にまず疑うべき箇所としてここに
    明記しておく。
- **背景色/文字色**: noriba のターミナル風に近い暗背景
  (`rgb(0.05, 0.05, 0.08)`) + 明るい前景 (`rgb(0.92, 0.92, 0.95)`) を
  採用 (spike-02 のクリアカラーと同系統)。白背景のテストカードにしな
  かったのは、実際のターミナル利用シーンに近い状態で絵文字のカラー
  描画・CJK の視認性を確認したほうが有用と判断したため。
- **PNG に 2 段階のフォントサイズを描画**: Q2 メトリクスは仕様通り
  `16pt` で測定しているが、それだけだと PNG 上でズームなしに絵文字の
  色や CJK の 2 倍幅を目視確認しづらいと判断し、同じ文字列を
  `64pt` でも重ねて描画した (`EVIDENCE_DISPLAY_SIZE`)。メトリクス測定
  自体は 16pt 版のみで行っており、64pt 描画はあくまで目視確認用の
  追加であって Q2 データには影響しない。
- **Q2 メトリクス測定対象フォントの独立処理**: `SF Mono` / `Menlo` /
  `Monaco` の 3 フォントは brief の pseudocode のような単純な
  `.expect()` 連鎖ではなく、`measure_named_font` が1つずつ
  `new_from_name` を試し、見つからないフォントがあってもそこで panic
  させず warning を出力して次のフォントの測定を続行する設計にした
  (「no silent failure」は満たしつつ、1フォント欠如で残り2つの
  データまで失うのを避けるため)。一方、実際に PNG を描画する
  `load_display_font` (SF Mono → Menlo フォールバック) は
  最終的に描画可能なフォントが1つも無ければ続行不可能なので、
  そちらは brief 通り `.expect()` で止める設計のまま。

## 実行状況 (重要: このタスクの HYBRID scope 制約)

このタスクの HYBRID scope 指示により、実装 subagent は **`cargo run` を
実行していない** (`cargo build` / `cargo clippy --all-targets -- -D
warnings` / `cargo fmt --check` の3つはすべてこのマシン上でクリーンに
通過済み — 下記参照)。したがって:

- `docs/superpowers/spikes/assets/mac-poc-spike-03-multilang.png` は
  **まだ生成されていない**。洋一郎さんが
  `cd spike/macos-tech-poc/spike-03-coretext && cargo run 2>&1 | tee metrics.log`
  を実行すると生成される。
- 本ファイルの Q2 メトリクス表・advance-width 比較表の値は **実測前の
  プレースホルダ (`XX.X`) のまま**。実測後、`metrics.log` の値で
  埋めてください。
- 上記「CGBitmapContext の座標系」の理解 (上下反転していないはず) も
  未検証。PNG が意図通り (テキストが読める向きで、上部寄りに配置) 生成
  されるか、目視確認をお願いします。

ビルド確認結果 (このサンドボックス上、2026-09-25):
- `cargo build`: ✅ 0 errors (直接依存 5crate + 推移依存含め全てビルド成功)
- `cargo clippy --all-targets -- -D warnings`: ✅ 0 warnings
- `cargo fmt --check`: ✅ 差分なし

## 2026-09-25 色バグ修正 (文字が背景色とほぼ同化していた件)

洋一郎さんが `cargo run` を実行したところ、「"Hello 世界" と背景がどちらも
黒色（背景色が完全な黒ではないので、かろうじて文字が判別できる）」と報告。
期待は `FOREGROUND_RGB = (0.92, 0.92, 0.95)`（明るいグレー）で文字が描画
されることだったが、実際は `BACKGROUND_RGB` に近い暗色（CoreText のデフォ
ルト塗り色 = ほぼ黒）で描画されていた。

### root cause

`CTLine::draw(&context)` はグリフの塗り色を **`CGContext` の
`set_rgb_fill_color` 状態からは継承しない**。CoreText はグリフ描画色を
アトリビュート文字列側の `kCTForegroundColorAttributeName`（未設定なら
CoreText 内部のデフォルト＝黒に近い色）から決定する。修正前の
`build_line()` は `kCTFontAttributeName` だけを設定しており、色の
アトリビュートを一切持たない `CFMutableAttributedString` を渡していた
ため、211行目 (旧) の `context.set_rgb_fill_color(fr, fg, fb, 1.0)` は
（`fill_rect` などパス塗りには効くが）`CTLine::draw` の呼び出しには一切
反映されていなかった。これは「コンテキストの塗り色状態を CTLine::draw
が読み取ってくれるはず」という誤った前提に基づく実装バグであり、CoreText
の一般的な仕様（属性が常にコンテキスト状態より優先される）通りの挙動。

### fix

`build_line()` 内で `CGColor::rgb(fr, fg, fb, 1.0)`
(`core_graphics::color::CGColor`) を生成し、`kCTFontAttributeName` と
同じ `CFRange` に対して `kCTForegroundColorAttributeName`
(`core_text::string_attributes`) を `set_attribute` で追加設定するよう
変更 (`src/main.rs:157-184`)。`context.set_rgb_fill_color(...)`
(`src/main.rs:213` 付近) はフォールバック兼背景塗りとの対称性のため
そのまま残している（実質的には無害・no-op に近いが、将来
`kCTForegroundColorFromContextAttributeName` を使う設計に変えた場合に
備えて維持）。

修正後の確認: `cargo build` / `cargo clippy --all-targets -- -D warnings`
/ `cargo fmt --check` すべてクリーン（本 subagent 実行時点、実機
`cargo run` による見た目の再検証は未実施 — 洋一郎さんに再度
`cargo run` していただく必要あり）。

## 必達 pass 条件 verify

- [x] "Hello 世界 🎉" 描画 (color fix 後、light gray on dark navy、洋一郎さん実機 verify OK)
- [x] 絵文字カラー描画 (🎉 が Apple Color Emoji でカラー描画)
- [x] ⚠️ 全角 2x 幅描画 (visual 目視で「明らかに広い」確認、ただし CT 実測は proportional font (Helvetica fallback) のため CJK ~16px vs 'A' ~10.67px = **1.5x**、numerical exact 2x は SF Mono proper loading fix 後に v0.5.0-mac.1 で再測定必要)

## Q2 メトリクス実測 (metrics.log より、cargo run 2026-09-25 実測)

### CoreText (macOS 26.3.1 Apple Silicon)
| フォント | サイズ | ascent | descent | leading | line-height |
|---|---|---|---|---|---|
| SF Mono | 16pt | 12.32 | 3.68 | 0.00 | 16.00 |
| Menlo | 16pt | 14.85 | 3.77 | 0.00 | 18.62 |
| Monaco | 16pt | 16.00 | 4.00 | 1.34 | 21.34 |

**内部整合性チェック**: 全 3 行で `ascent + descent + leading = line_height` が成立 ✅

### DirectWrite (Windows) — 別途取得
⏳ **TBD** — Windows 側実測は本 spike 対象外、v0.5.0-mac.1 Foundation の TextLayoutEngine trait 設計時に Windows 側 `noriba-render` から metrics 抽出 test を追加して比較予定 (Task 5 Mini-gate 前の取得は不要と判定)

### advance-width 比較 (Helvetica 16pt fallback、metrics.log の "resolved display font family: Helvetica" で確認)
| Codepoint | サンプル | unicode-width | CT advance-width | 食い違い |
|---|---|---|---|---|
| U+0041 | A | 1 | 10.67px | ✅ (半角として整合、基準値) |
| U+4E2D | 中 | 2 | 16.00px | ⚠️ (proportional font、1.5x of 'A' — monospace 想定より狭い) |
| U+3042 | あ | 2 | 16.00px | ⚠️ (同上) |
| U+1F600 | 😀 | 2 | 21.00px | ✅ (~2x of 'A') |
| U+1F389 | 🎉 | 2 | 21.00px | ✅ (~2x of 'A') |

**SF Mono fallback 問題**: `new_from_name("SF Mono", 16.0)` は成功するが、drawing font は Helvetica にフォールバック (metrics.log log 行参照)。SF Mono の proper loading (system UI font 経路、`CTFontCreateWithGraphicsFont` or `NSFont::monospacedSystemFontOfSize:weight:` 等) は v0.5.0-mac.1 Foundation で対応。

## PIVOT trigger 発動状況

**なし** — Q2 metrics 取得成功、CT vs DW の桁違いの乖離なし (DW 側は TBD だが SF Mono line_height 16.00 は妥当な範囲)。Runtime color bug は fix commit `02c4e54` で解決、`kCTForegroundColorAttributeName` 経由で正しく light gray に描画される。SF Mono fallback は Foundation で対応可能 (spike 割り切り、洋一郎さん判断)。

## Findings への転記対象

- CT/DW メトリクス比較テーブル (findings doc の Q2 節へ) — **本 subagent
  は findings doc を変更していません** (HYBRID scope の指示により
  out of scope。洋一郎さんが実測後に転記してください)。
- unicode-width vs CT wide 判定食い違いリスト (同上)
- CoreText 学習コストの所感: `CTFont` / `CFMutableAttributedString` +
  `CTLine` の 2 段階 (`run.rs` の内蔵テストがほぼそのままレシピになる)
  だけで advance-width 測定が完結し、DirectWrite の
  `IDWriteTextLayout` / `IDWriteFontFace::GetDesignGlyphMetrics` 相当の
  複雑さと比べてかなり薄いという印象。ただし、この spike は
  `CTLineDraw` に完全に委譲しているため、DirectWrite 実装のように
  グリフごとのラスタライズ/キャッシュ管理を自前でどこまで書く必要が
  あるかは本 spike の範囲では未検証 (v0.5.0-mac.1 Foundation の
  `TextLayoutEngine` trait 設計時に別途要検証)。
- Apple Color Emoji のカラー描画: 特別なコンテキスト設定
  (`kCGImageAlphaPremultipliedLast` 以外の追加フラグ) 一切なしで
  `CTLineDraw` が絵文字を自動的にカラーで描画する前提で実装した
  (CoreText のカラーグリフ対応はテキスト描画 API の標準機能であり、
  DirectWrite の `DWRITE_GLYPH_IMAGE_FORMATS` / カラーフォント対応の
  ような明示的なオプトインが不要、という理解)。**この前提も実機の
  目視確認 (pass 条件 2) で初めて裏付けられる**。
