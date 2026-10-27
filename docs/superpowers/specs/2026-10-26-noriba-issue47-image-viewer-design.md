# noriba v0.5.26 設計: ファイルビューアの画像表示 (Issue #47)

**作成日:** 2026-10-26
**状態:** 2026-10-26 の brainstorming (洋一郎さん) の決定を反映。builder check (subagent) の指摘 (事実誤認 6 件、判断 3 件) を反映済み。洋一郎さんのレビュー待ち。
**Issue:** [#47 Viewer: open image files (PNG / JPG / SVG) on their own](https://github.com/tablyrocks/noriba/issues/47)
**前提となる文書:**
- 今のビューアの設計 (v0.5.0): [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](2026-10-06-noriba-v0.5.0-file-viewer-design.md)。本書はその差分で、書いていないことは今のまま。
- PDF の設計 (v0.5.8): [`2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`](2026-10-14-noriba-v0.5.8-pdf-viewer-design.md)。「種類で分岐する 1 ページ・1 WebView」の枠組み (`DocumentKind` / `DocContent` / `PageSync`) と、文書のバイト列を `pdf/<version>` で配信する仕組みはこの版のもの。本書は同じ仕組みで 4 つ目の種類を足す。
- ソースコードの設計 (v0.5.13): [`2026-10-19-noriba-v0.5.13-code-viewer-design.md`](2026-10-19-noriba-v0.5.13-code-viewer-design.md)。ヘッダーの「言語名の場所」と classic script の `code-view.js` の置き方はこの版のもの。
- クリックできるリンク (v0.5.19): [`2026-10-23-noriba-issue3-clickable-links-design.md`](2026-10-23-noriba-issue3-clickable-links-design.md)。リンクの分類表 (`classify`) の「5. 画像」の枝を本書が変える。
- 合意済みの要件 (2026-10-04): [`2026-10-01-noriba-file-viewer-discussion.md`](2026-10-01-noriba-file-viewer-discussion.md) §2.7 「4. 画像: PNG, JPG, SVG などのプレビュー表示」。

## 0. 目的と前提

**目的**: Claude Code が説明のために描いた図 (drawio の書き出しなど、ほとんど PNG か SVG) を、会話の隣でその場で眺められるようにする (洋一郎さん、2026-10-26)。今は Explorer / Finder で探して別のアプリで開く手間があり、それが閲覧のコストになっている。`noriba-cli view open diagram.svg` 一発で隣に出て、しかもエージェント自身がそれを呼べるようになれば、コストはほぼゼロになる。図は細かい文字を読むことが多いので、**ズームとスクロールは必須** (洋一郎さん)。

**この版の範囲**: 画像ファイル (PNG / JPG / JPEG / GIF / WebP / SVG) を `Image` として開き、ペインに収めて表示し、ズーム / スクロールできるようにする。ターミナル上の画像パスのクリックと、Markdown 内の画像へのリンクも、ビューアで開くようにする。ビューアは読み取り専用のまま。

**成功の基準**:
1. ターミナルで `noriba-cli view open docs/arch.png` を実行すると、右隣に図がペインに収まる大きさで出る。`arch.svg` も同じに見える (テキストにはならない)。
2. Ctrl (macOS は ⌘) + ホイール、Ctrl + `+` / `-`、トラックパッドのピンチで図に寄れて、はみ出した分はホイールとドラッグで動かせる。Ctrl + `0` で収まる大きさに戻る。
3. エージェントが図を描き直すと、同じ倍率・同じ位置のまま新しい図が出て、✨ Updated が光る。
4. ターミナルに出た `docs/arch.png` を Ctrl / ⌘ + クリックすると、確認なしにビューアで開く。
5. `noriba-cli view status` が `docs/arch.png (PNG 1200×800, 75%)` のように、何がどの倍率で見えているかを返す。
6. SVG の中の `<script>` や外部参照は何も実行 / 取得されない。
7. Markdown / PDF / ソースコードの表示、終了、モーダル、トースト、ショートカットは今までどおり。

## 1. 決定事項 (2026-10-26、洋一郎さんとの brainstorming)

| # | 論点 | 決定 | 誰の決定 |
|---|---|---|---|
| D1 | 使う瞬間 | Claude が描いた図 (PNG / SVG がほとんど) を会話の隣で見る。ズームとスクロールは必須 | 洋一郎さん |
| D2 | ターミナル上の画像パスのクリック | 今の「外部アプリで開く？」の確認をやめ、そのままビューアで開く | 洋一郎さん |
| D3 | SVG | 画像として見られれば十分。Markdown のような `Preview \| Raw` の切り替え (ソース表示) はしない。ソースが要るならエージェントが `cat` する | 洋一郎さん |
| D4 | 対象の拡張子 | 今 Markdown の画像として配信できる 6 つ (`png jpg jpeg gif webp svg`、`IMAGE_EXTENSIONS`) をそのまま `Image` にする。追加はしない | 私の判断 |
| D5 | 最初の大きさ (fit) | ペインに**縦横とも**収める。ラスタ (PNG / JPG / GIF / WebP) は等倍より大きくしない (小さな PNG を無理に拡大してぼかさない)。SVG はベクタなので等倍を超えて収めてよい | 私の判断 |
| D6 | ズームの操作 | キーは PDF と同じ: Ctrl / ⌘ + ホイール (×1.1 刻み)、Ctrl / ⌘ + `+` `=` `-` (×1.25 刻み)、ピンチ、Ctrl / ⌘ + `0` で fit。範囲も PDF と同じ 0.25〜5.0 (`PDF_ZOOM_MIN` / `MAX` を共用)。ホイールとピンチでは**ポインタの下の点を動かさない** (これは PDF にはない画像だけの振る舞い。PDF はビューポート上端のページと比率を保つ) | 私の判断 |
| D7 | スクロール | はみ出した分はページの通常スクロール (縦はホイール、横は Shift + ホイール) に加えて、**左ドラッグでパン**できる (画像には選べる文字がないので、ドラッグを選択に使う必要がない) | 私の判断 |
| D8 | 背景 | PDF のページと同じ「白い紙 + 影」の上に画像を置く。drawio が透過 PNG を書き出したとき、暗いテーマで黒い線が消えないようにするため (チェッカーボードは図の閲覧には目障り) | 私の判断 |
| D9 | サイズ上限 | Markdown と同じ 10 MB (`MAX_FILE_BYTES`) | 私の判断 |
| D10 | 寸法の取得 | Rust 側で画像を解読しない (画像クレートを足さない)。ページが `naturalWidth` / `naturalHeight` を報告し、ホストはそれを状態に持つ | 私の判断 |
| D11 | ヘッダー | PDF のページ表示 / コードの言語名の場所に、種類と倍率 (`PNG 75%`) を出す。倍率はページの報告で更新 | 私の判断 |
| D12 | 行 / ページの指定 | 画像には行もページもない。`view open x.png:12`、`goto`、`find` は断り、`outline` は `no outline (image)` | 私の判断 |
| D13 | 配信の仕方 | ファイルを `doc/<name>` の資産経路ではなく、PDF と同じ**版つきのバイト列** (`image/<version>`) で配信する。ページに出るのが読み込んだバイト列そのものになり、再読み込みのたびに URL が変わってキャッシュの問題がない | 私の判断 |
| D14 | リリース | **v0.5.26** (v0.5.25 の次。他の Issue と枠が重なれば plan で見直す) | 私の仮置き |
| D15 | スキル | `skills/noriba-viewer/SKILL.md` を同じリリースで更新し、`~/.dotfiles/claude/skills/` にもコピーする | 既定のルール |
| D16 | 再起動後の復元 | 画像の倍率と位置は `workspace.toml` に**保存しない**。再起動後は fit で開く。端末の切り替えでは (メモリ上の `ImageView` で) 倍率と位置が戻る。PDF がページを保存するのは「本を読み続ける」ためで、図にはその必要が薄い。`PersistedViewer` (`noriba-config/src/workspace.rs`) は触らない | 私の判断 (builder check の指摘) |
| D17 | 閉じたあとのメモリ | ビューアを閉じて隠れたページに大きな画像を残さない。`PageSync::release()` の `pdf_shown` を「バイト列の文書を出している」に一般化し、画像も空にする | 私の判断 (builder check の指摘) |

**反対の立場からの補足 (私の客観的な意見)**: D2 でクリックが確認なしにビューアへ行くのは、v0.5.19 が「画像は外部アプリ」と決めた理由 (当時は表示できなかった) が消えるので筋が通る。一方 D8 の白い紙は、暗いテーマ用に白い線で描かれた透過 PNG を見えなくする。どちらかは必ず負けるので、drawio の既定 (白背景 or 黒い線) に寄せた。要望が出たら背景の切り替えを足す (§10 R1)。

## 2. 全体の構成

### 2.1 文書の種類 (`noriba-viewer`、純粋な Rust)

```rust
// crates/noriba-viewer/src/resolve.rs
pub enum DocumentKind { Markdown, Pdf, Code, Image }
pub fn document_kind(path: &Path) -> DocumentKind      // Option をやめる: 開けない拡張子はもうない
//   md / markdown -> Markdown、pdf -> Pdf (今までどおり、大文字小文字を区別しない)
//   IMAGE_EXTENSIONS (png jpg jpeg gif webp svg) -> Image   (`.svg` の特別扱いを消す)
//   それ以外 (拡張子なしを含む) -> Code
impl DocumentKind {
    pub fn max_bytes(self) -> u64            // Image は MAX_FILE_BYTES (10 MB)
    pub fn has_lines(self) -> bool           // Markdown / Code だけ true (行で指す)
    pub fn has_pages(self) -> bool           // Pdf だけ true
    pub fn label(self, path) -> &'static str // ヘッダー / status の名前: `PNG` `JPEG` `GIF` `WebP` `SVG` (Image)、他は今までどおり
}
```

- `Option` を外すのは、`None` (= 画像) の意味がなくなるから。呼び出し側 (11 か所、6 ファイル: `app/links.rs:136`、`app/viewer.rs:164 / 351 / 639`、`app/viewer_nav.rs:78 / 117 / 508`、`viewer/watch.rs:270 / 488`、`widget_tree/build.rs:48`、`noriba-viewer/src/link.rs:396`) の `unwrap_or(...)` / `== Some(...)` は機械的に直る。動作は変えない。
- 型の変更が波及する場所: `ViewerHeaderView.kind: Option<DocumentKind>` (`widget_tree/node.rs:122`、`draw/viewer.rs:24`、`app/tests/viewer_header.rs:121`) は `Option` のまま (「文書なし」の意味で使っている) でも、`DocumentKind` に揃えてもよい (builder の判断)。
- `DocumentKind` / `DocContent` を網羅的に `match` していて `Image` の枝が要る場所: `surface.rs` の `status_text` (`TooLarge(kind)`) と `PdfBytes::bytes`、`resource.rs` の `ServedBytes::as_slice`、`state.rs` の `PartialEq`、`viewer_nav.rs` の `kind_name` / `source_text` / `outline`、`page_sync.rs` の `plan`、`watch.rs` の `load`。コンパイラが漏れを指す。
- `IMAGE_EXTENSIONS` と `resolve_asset` (Markdown 内の画像の配信) はそのまま。`image_mime` (`resource.rs`) も使い回す。
- `answer_ipc_request` の「not a viewable file (images are not supported yet)」のエラーと、それに対応する `viewer_requests.rs` のテスト / `SKILL.md` の行は消える。

### 2.2 内容 (`noriba-gui/src/viewer/state.rs`)

```rust
pub enum DocContent {
    Markdown { .. }, Pdf { .. }, Code { .. },
    /// v0.5.26: an image file's bytes, served to the page as `image/<version>`.
    Image { bytes: Vec<u8>, mime: &'static str, digest: u64 },
}
/// v0.5.26: how the page shows the image (spec §3.2); `None` zoom = fit.
pub struct ImageView { pub width: u32, pub height: u32, pub zoom: Option<f32>, pub x_ratio: f32, pub y_ratio: f32 }
pub struct ViewerState { .., pub image_view: Option<ImageView>, .. }
```

- `PartialEq` は PDF と同じく `digest` と長さだけで比べる (macOS ホストが毎フレーム比較するため)。
- `ImageView` の `sanitized()` は `PdfView` と同じ流儀 (非有限 / 範囲外の倍率は fit、比率は 0..=1)。`sanitize_zoom` を共用する。
- `ServedBytes::Pdf(Arc<DocContent>)` は `Image` も返せるように `as_slice` の枝を足す (名前は builder の判断で `Bytes` に一般化してよい)。

### 2.3 ローダー (`viewer/watch.rs`)

- `DocumentKind::Image` の枝: `meta.len() > 10 MB` で `TooLarge` (既存の共通判定)、バイト列を読んで `fnv1a64`、前回と `digest` と長さが同じなら押し直さない (PDF と同じ)。`looks_binary` は見ない (画像はバイナリ)。
- `mime` は `resource::image_mime(&path)` (`noriba-viewer` に移してもよい)。
- `watch.rs:270` / `:488` の `document_kind(...).unwrap_or(Markdown)` は `document_kind(...)` になる。

### 2.4 配信 (`viewer/resource.rs` と両 OS の platform 層)

- `PageResource::ImageBytes(u64)` を足し、`classify` が `image/<version>` を解く (`pdf/<version>` と同じ書き方)。
- `serve_image(declared, version) -> Result<Served, u16>`: `serve_pdf` と同じく、宣言された版と一致するときだけバイト列を `mime` で返し、それ以外は 404。
- `ViewerSurfaceSpec.pdf: Option<PdfBytes>` は「文書のバイト列」として `Image` も載せる (PDF と Image が同時にあることはない)。そのために **`App::viewer_surface()` (`app/viewer.rs:762`) の `.filter(|c| c.is_pdf())` を「PDF か画像」に広げ、`PdfBytes::bytes()` (`surface.rs:32`) に `Image` の枝を足す**。これを忘れると画像は宣言されず `image/<version>` が 404 になる (コンパイルは通ってしまうので §9.2 のテストで押さえる)。両 OS の platform 層 (`platform/windows/viewer/resources.rs`、`platform/macos/viewer/scheme.rs`) は `PdfBytes` の枝に `ImageBytes` の枝を並べるだけで、新しい仕組みは要らない。
- `PageSync::release()` (`page_sync.rs:161`) は `pdf_shown` のときだけ隠れたページを空にする。これを「バイト列の文書 (PDF か画像) を出している」に一般化する (D17)。呼び出し側 (`platform/windows/viewer/host.rs`、`platform/macos/viewer/mod.rs`) は変わらない。
- CSP は変えない。`img-src {origin} data:` が `image/<version>` を許す。

### 2.5 ページへ押す (`page_sync.rs` / `page_script.rs`)

```js
window.noriba.setDocument({ kind: "image", version, mime, position, scroll: null })
```

- `position` は PDF と同じ約束 (`page_sync.rs` の `plan` と `pdf-view.js` の `const reload = !opts.position`): **`null` は「同じ文書の再読み込み」** で、ページは今の倍率と位置を保つ。端末の切り替え / 表示の復元 / 別の文書を開いたときは必ず非 `null` を渡す。保存した `ImageView` がなければ `IMAGE_START = { zoom: null, x_ratio: 0, y_ratio: 0 }` (PDF の `PDF_START` と同じ役割)。ページは非 `null` のとき前の状態を捨ててそれを適用する。`st.version` はページ側で「同じ版の二重押し」を捨てるだけに使う (PDF と同じ)。
- 縦位置の正は `ImageView.y_ratio`。`viewer.js` の汎用の `scroll` メッセージは画像でも届くが (`s.scroll` が更新される)、画像の復元には使わない (D16 のとおり `scroll` も保存しない)。
- `PageSync::plan` の tests に `kind: "image"` の経路を足す (切り替えで `IMAGE_START` / 保存した `ImageView`、再読み込みで `null`)。

### 2.6 変更しないこと

- Markdown / PDF / Code の表示、`view goto` / `find` / `outline` の Markdown / PDF / Code の動き、引用コピーの書式。
- Markdown のプレビューに埋め込まれた画像の表示 (配信路は今のまま)。埋め込み画像をクリックして単体で開く機能は**入れない** (戻る操作がないため。要望が出たら別 Issue)。
- リモート端末の表示 (v0.5.15) はビューアを写さないので無関係。

## 3. ページ (殻の中)

### 3.1 `image-view.js` (新規、classic script) と `viewer.js`

- `code-view.js` と同じ置き方: `index.html` の `<script src="image-view.js">`、`shell.rs` の `shell_asset` の表に `text/javascript` で足す。pdf.js のように遅延 `import()` にする理由 (大きさ) がない。
- `viewer.js` の `setDocument`: `kind === 'image'` なら `setImageDocument(args)` へ。`#doc` を `<div id="image"><img src="image/<version>"></div>` に置き換え、`#raw` を空に、`setMode` はコードと同じく無視 (`inCode()` と並べて `inImage()`)。`lineOf` / `selection` / `postScroll` の `first_line` / `last_line` は画像では `null`。
- `window.noribaImage.open({ version, mime, position, host, post })`:
  - `img.onload` で `naturalWidth` / `naturalHeight` を読み、`fit` を計算して `post({ kind: 'image-info', version, width, height })`。
  - fit = `min(paneW / w, paneH / h)` で、ラスタは `min(1, …)` (D5)。SVG の fit は最大倍率 (5.0) で頭打ちにする (ズームキーが fit より小さい倍率へ動かないようにするため)。SVG で `naturalWidth` が 0 (寸法のない SVG) のときはペインの幅いっぱいに置く (倍率の表示は fit のまま)。
  - 倍率の状態は `st.zoom` (`null` = fit) と `st.fit`。表示幅は `w * zoomFactor()`。ペインのリサイズは `ResizeObserver` で `fit` を計算し直し、`st.zoom == null` のときだけ描き直す (pdf-view.js:457 と同じ)。
  - 操作 (D6 / D7): `wheel` + Ctrl / ⌘ で ×1.1 (ポインタの下の点を固定して `scrollTo` を合わせる)、`keydown` の Ctrl / ⌘ + `+` `=` `-` `0`、`gesturestart` / `gesturechange` (macOS)、左ボタンの `mousedown` → `mousemove` で `scrollBy` (カーソルは `grab` / `grabbing`)。`+` と `-` は PDF と同じ ×1.25。倍率は `PDF_ZOOM_MIN` / `MAX` と同じ 0.25〜5.0 に丸める。
  - 報告: スクロール (150 ms のデバウンス、`viewer.js` の `scroll` と同じ) と倍率の変化で `post({ kind: 'image-view', version, zoom, x_ratio, y_ratio })`。デバウンスするのはスクロールの報告だけで、倍率の報告はすぐ送る。`x_ratio` / `y_ratio` はスクロール量 / スクロール可能量 (0..=1)。
  - `img.onerror` (解読できない: 中身がテキストの `.png` など) → `post({ kind: 'image-error', version })` と本文に `Cannot decode this image` の表示 (`#status` と同じ見た目)。
  - `close()`: 別の種類の文書が押されたときに `#image` とオブザーバを片付ける (`pdf.close()` と同じ役割)。
- `viewer.js` の `keydown` (Escape → `focus-terminal`)、`contextmenu` / `dragover` / `drop` の抑止、`mouseup` → `select-done` は今のまま (画像で `select-done` が来ても選択がないので何も起きない)。

### 3.2 `viewer.css`

```css
#image { display:flex; align-items:flex-start; min-height:calc(100vh - 56px); }
#image img { display:block; flex:none; margin:0 auto; max-width:none; background:#fff; box-shadow:0 0 4px rgba(0,0,0,.4); image-orientation:from-image; cursor:grab; user-select:none; -webkit-user-drag:none; }
#image.panning img { cursor:grabbing; }
#image-error { color:var(--muted); padding:24px 0; }
#doc:has(#image-error) ~ #status { display:none; }
```

- 出荷した規則 (`viewer.css`): 初案の `justify-content:center` を `flex:none` + `margin:0 auto` に変えた。`flex-shrink` が拡大した画像をペインの幅に縮めて切り取り、flex の中央寄せは幅を超えた画像の左側にスクロールで届かなくしたため。解読できないときは、ホストが同じ文言を `#status` にも押すので、`#doc:has(#image-error) ~ #status` で重複を隠す。
- 横は中央寄せ、縦は上寄せ (PDF のページと同じ)。`body` の `padding` は今のまま。倍率が 1 を超えて横にはみ出したら `body` が横スクロールする。**`viewer.css:15` の `img { max-width:100%; }` (Markdown 用) が効くと幅がペインに丸められて寄れなくなるので、`#image img` で `max-width:none` に戻す**。

### 3.3 セキュリティ (SVG)

- SVG は必ず `<img>` で表示する。ブラウザは `<img>` の中の SVG のスクリプトを実行せず、外部参照 (`<image href>`、`<use href>`、`@import`) も取得しない。`default-src 'none'` の CSP はそのまま。
- `<object>` / `<iframe>` / `<embed>` / inline `<svg>` は使わない (使うと上の保証が消える)。`image-view.js` は `innerHTML` にファイルの中身を入れない。
- テストで確かめる (§9.3): `<script>` 入りの SVG を開いても、スクリプトが残す印 (`document.title` の変更、`postMessage`) が出ない。

## 4. 画面と操作

### 4.1 ヘッダー (`noriba-gallery` の `ViewerContainer`)

- `Preview | Raw` のセグメントは出さず、言語名の場所 (`with_language`) に `PNG 75%` を出す (D11)。倍率は `ImageView.zoom` から (`None` のときは `PNG` だけ。`fit` の実倍率はページが報告する `zoom` ではなく fit なので、ヘッダーには出さない)。`ViewerHeaderView.language` に文字列を渡す今の仕組みを使い、gallery / `ViewerContainer` は変えない。
- gallery のシーンに画像のヘッダー (`PNG 75%`) を 1 つ足す (pixel baseline を両 OS で `qa bless`)。

### 4.2 本文、コピー、スクロール、フォーカス

- コピー: 画像に選べる文字はない。`📋 Quote | Plain` のセグメントは今のまま残す (操作しても何も起きない)。隠すのは別の変更にする。
- フォーカス: 今までどおり (クリックでページへ、Escape でターミナルへ)。
- ドラッグでパンするとき `select-done` が飛ぶが、選択がないのでホストは何もしない。

## 5. OS ごとの実装

- 両 OS とも platform 層の変更は §2.4 の「`ImageBytes` の枝を足す」だけ。WebView2 / WKWebView の両方が PNG / JPEG / GIF / WebP / SVG を `<img>` で表示できる。
- macOS の `gesturechange` は PDF と同じコードで動く。

## 6. CLI と IPC

- `noriba-cli view open <image>`: 今までどおり (拡張子で `Image` になるだけ)。`<image>:12` / `p.3` → `noriba-cli: an image has no lines or pages to address` (exit 1)。
- `view goto` / `view find`: 同じ文で断る。`check_unit` を `has_lines` / `has_pages` で書き直す (PDF の `PDF_BY_PAGE` / `TEXT_BY_LINE` の文は残す)。
- `view outline`: stdout `no outline (image)` (exit 0)。
- `view status`: `docs/arch.png (PNG 1200×800, 75%)`。fit のとき `75%` の代わりに `fit`。寸法がまだ届いていないとき `docs/arch.png (PNG; not shown yet)` (PDF と同じ文の形)。解読できないとき `docs/arch.png (PNG; cannot be decoded)`。
- `PageMessage::ImageInfo { version, width, height }` / `ImageView { version, zoom, x_ratio, y_ratio }` / `ImageError { version }` を **`noriba-viewer/src/protocol.rs:229` の `PageMessage`** (serde、純粋な Rust。`noriba-gui/src/viewer/ipc.rs` は `noriba-cli` の IPC サーバで別物) に足し、`app/viewer.rs:538〜` の `PdfPosition` / `PdfInfo` / `PdfError` と同じ流儀で `image_view` / `status` を更新する。版が違えば捨てる。

## 7. リンク (`noriba-viewer/src/link.rs`、`app/links.rs`)

- `classify` の枝 5 (ラスタ画像 → `Confirm { Image }`) を **`Viewer { path, line: None }`** に変える (D2)。`.svg` も `Image` なので同じ枝に入る (「SVG はテキスト」の例外と、そのテスト `classify_svg_is_text_for_the_viewer_not_an_image` は消す)。
- `ExternalKind::Image` は使われなくなるので消す (`open_external.rs` / `modal/tests.rs` / `modal/open_external.rs` の該当箇所も)。
- `finish_link_job`: `line` があっても `document_kind(&path).has_lines()` でないときは `open_viewer` (PDF の今の例外を一般化)。`arch.png:12` のようなリンクは行を捨てて開く。
- `viewer_follow_link` (Markdown 内の相対リンク): `document_kind(...).is_some()` の判定が消え、`[図](arch.png)` のリンク先が画像ならビューアで開く (望ましい副作用。文書フォルダの下という制限は変えない)。

## 8. 変更するファイル (目安)

| 場所 | 変更 |
|---|---|
| `noriba-viewer/src/resolve.rs` | `DocumentKind::Image`、`document_kind` の `Option` を外す、`has_lines` / `has_pages` / `label` |
| `noriba-viewer/src/link.rs` | 枝 5 を `Viewer` に、`ExternalKind::Image` を消す、テスト |
| `noriba-viewer/assets/image-view.js` (新規)、`viewer.js`、`viewer.css`、`index.html`、`src/shell.rs` | ページ |
| `noriba-gui/src/viewer/state.rs` | `DocContent::Image`、`ImageView`、`ViewerState.image_view` |
| `noriba-gui/src/viewer/watch.rs` | ローダーの枝 |
| `noriba-gui/src/viewer/resource.rs`、`surface.rs` | `ImageBytes`、`serve_image`、`ServedBytes` |
| `noriba-gui/src/viewer/page_script.rs`、`page_sync.rs` | `set_image_document`、plan |
| `noriba-viewer/src/protocol.rs`、`noriba-gui/src/app/viewer.rs` | ページからの 3 つのメッセージ (decode のテストは protocol.rs)、`viewer_surface()` の宣言 |
| `noriba-gui/src/app/viewer_nav.rs`、`app/viewer.rs` | `check_unit`、`outline`、`view_status`、`kind_name` |
| `noriba-gui/src/app/links.rs`、`state/modal/*` | クリック → ビューア、`ExternalKind::Image` の削除 |
| `noriba-gui/src/widget_tree/build.rs` ほか | ヘッダーの文字列 |
| `noriba-gui/src/platform/windows/viewer/resources.rs`、`platform/macos/viewer/scheme.rs` | `ImageBytes` の枝 |
| `noriba-gallery` | ヘッダーのシーン |
| `skills/noriba-viewer/SKILL.md` (+ dotfiles)、`docs/qa/viewer.toml`、`docs/qa/links.toml`、`docs/history.md`、`CLAUDE.md`、`Cargo.toml` の版 | 文書と QA |

## 9. テストと QA

### 9.1 `noriba-viewer` (純粋な Rust、両 OS)
- `document_kind`: `.png` / `.PNG` / `.jpg` / `.jpeg` / `.gif` / `.webp` / `.svg` → `Image`、`.md` / `.pdf` / `.rs` / 拡張子なしは今までどおり、`Image.max_bytes() == MAX_FILE_BYTES`、`has_lines` / `has_pages` の表、`label` (`PNG` `JPEG` `GIF` `WebP` `SVG`)。
- `link::classify`: `.png` / `.svg` (テキストでもバイナリでも) → `Viewer { line: None }`。既存の `classify_image_asks_to_open` を `classify_images_open_in_the_viewer` に書き換える。
- `shell`: `image-view.js` が `text/javascript` で返る。

### 9.2 `noriba-gui` の OS 共通 (`App::new_test_app` + `FakePty`、WebView なし)
- ローダー (`viewer_watch.rs`): `.png` が `Image { mime: "image/png" }` で届く、同じバイト列で押し直さない、1 バイト変わると新しい版、10 MB 超で `TooLarge`。
- `resource.rs`: `classify("…/image/7")` → `ImageBytes(7)`、`serve_image` が宣言した版だけ返し他は 404、`mime` が `image/svg+xml` になる。
- `PageSync::plan` (`page_sync.rs`): `kind: "image"` に `mime` / `version` / `position` が乗る、端末切り替えで保存した `ImageView` (なければ `IMAGE_START`)、再読み込みで `null`、Markdown → 画像 → PDF と切り替えても前の文書が残らない、`release()` が画像のページを空にし次の `plan` で押し直す (既存の PDF のテストと対)。
- `viewer_surface()`: 画像を開いた端末の spec に `pdf` (バイト列) が載り、`PdfBytes::bytes()` が画像のバイト列を返す (404 の穴を塞ぐ)。
- `protocol.rs`: 3 つの `PageMessage` の decode。
- `app/viewer.rs`: `ImageInfo` / `ImageView` / `ImageError` が `image_view` / `status` を更新し、古い版は捨てる。
- `viewer_ipc.rs` / `viewer_requests.rs`: `.png` が開ける、`.png:12` / `goto` / `find` が「an image has no lines or pages to address」、`outline` が `no outline (image)`、`status` の 3 つの文。
- リンク (`link_click_router.rs` / `open_external.rs`): `.png` のクリックでモーダルが出ず `open_viewer` が呼ばれる、`.png:12` は行を捨てて開く。
- ヘッダー (`viewer_header.rs`): `kind == Image` で言語の場所に `PNG` / `PNG 75%`。

### 9.3 本物の WebView
- Windows (`viewer_code_windows.rs` と同じ `Fixture` + `WEBVIEW_LOCK` + DOM、新しい `viewer_image_windows.rs`): 1×1 の PNG (テストに埋め込んだバイト列) を開くと `#image img` があり `naturalWidth == 1`、幅が 1 px (等倍より大きくしない)、`image-info` が届いて `view status` が `(PNG 1×1, fit)`、Ctrl + `+` で幅が 1.25 倍になり `image-view` の `zoom` が届く、ファイルを書き換えると倍率を保ったまま新しい版の `src` になる、`<script>` 入りの SVG を開いてもスクリプトの印 (`document.title` の変更) が出ない、画像 → Markdown に切り替えると `#image` が消え Raw トグルが戻る、中身がテキストの `.png` で `Cannot decode this image`。
- macOS (`macos_events/viewer_image.rs`、`boot_with_viewer` + `page_eval`): 同じ確認。
- 既存の VIEW-022 (終了でクラッシュレポートなし) / VIEW-023 (閉じても破棄しない) に画像の経路は足さない (platform 層の変更が枝 1 つなので。Gate 2 で見直す)。

### 9.4 pixel / 手動
- pixel: gallery の画像のヘッダーのシーンを足し、両 OS で `qa bless`。
- `manual` (`reason` 付き): ピンチ、ドラッグのパン、Ctrl + ホイールでポインタの下の点が動かないこと (画像だけの振る舞い)、透過 PNG が白い紙の上で読めること、再起動後に fit で開くこと (ポインタ操作 / 見た目)。

### 9.5 ゲート
Gate 1 (両 OS の `qa run --record v0.5.26` + `qa merge` / `qa status`) + Gate 2 (ブランチ全体レビュー)。

## 10. リスクと既知の制限

| # | リスク / 制限 | 対応 |
|---|---|---|
| R1 | 暗いテーマ用に白い線で描かれた透過 PNG は白い紙の上で見えない | drawio の既定に寄せた (D8)。要望が出たら背景の切り替え (紙 / テーマ色 / チェッカー) を足す |
| R2 | 10 MB の PNG は展開すると数百 MB になりうる (WebView のメモリ) | 上限 10 MB で受け入れる。PDF と同じく 1 端末に 1 文書 |
| R3 | 寸法のない SVG (`width` / `height` も `viewBox` もない) は `naturalWidth` が 0 | ペインの幅いっぱいに置く (§3.1)。drawio の書き出しは寸法を持つ |
| R4 | `document_kind` の `Option` を外す変更が多くのファイルに触る | 機械的で動作は変わらない。`cargo check-win` / `check-mac` が漏れを見つける |
| R5 | GIF のアニメーションは止められない | 制限として受け入れる (図の閲覧が目的) |
| R6 | 倍率が大きいとき横スクロールが `body` 全体で起きる | 今の `#doc` と同じ振る舞いで、Markdown の広い表と同じ。許容 |
| R7 | ヘッダーの `PNG 75%` は fit のとき実倍率を出さない | `view status` も `fit` と答える。実倍率が要るならページの `image-view` に `fit` を足せば済む |
| R8 | 再起動すると倍率と位置が消える (D16) | 図の閲覧では困らないと判断。要望が出たら `PersistedViewer` に `image_zoom` を足す (TOML の「viewer は最後のフィールド」の制約に注意) |

## 11. 実装の順番 (plan への引き継ぎ)

1. **土台 (純粋な Rust、両 OS)**: `DocumentKind::Image` と `document_kind` の `Option` 外し (呼び出し側の機械的な直し)、`has_lines` / `has_pages` / `label`、`link::classify` の枝 5 と `ExternalKind::Image` の削除、`DocContent::Image` / `ImageView`、ローダーの枝、`resource.rs` の `ImageBytes` / `serve_image`、`viewer_surface()` の宣言と `PdfBytes::bytes()`、`set_image_document` と `PageSync::plan` / `release()`、`protocol.rs` の 3 メッセージ、`check_unit` / `outline` / `view_status`、ヘッダーの文字列。テストは §9.1 / §9.2。
2. **ページ**: `image-view.js`、`viewer.js` の `setDocument` / `setMode` / `lineOf` / `postScroll`、`viewer.css`、`index.html`、`shell.rs` の配信。
3. **platform 層**: Windows / macOS の `ImageBytes` の枝。
4. **Windows**: `viewer_image_windows.rs`。
5. **macOS**: `macos_events/viewer_image.rs`、gallery のシーンと `qa bless`。
6. **スキルと QA と文書**: `SKILL.md` (+ dotfiles へコピー)、`docs/qa/viewer.toml` (VIEW-066〜) と `links.toml` (LINK-003 / 007 / 012 の画像の行)、`history.md`、`CLAUDE.md`、版を 0.5.26 に。Gate 1 / Gate 2。
