# pdf.js ファイルビューア Spike 手順書 (macOS WKWebView + Windows WebView2 の再確認)

**作成日:** 2026-10-14 (Windows 側のエージェントが作成。macOS での実施は mac ロールのターミナル)
**目的:** v0.5.8 (ファイルビューアの PDF 対応) の設計を書く前に、macOS の WKWebView で pdf.js 6.x が成り立つかを確かめる。2026-10-14 に洋一郎さんが「spec の前に spike」と決めた。
**関連:**
- 合意済みの要件: [`../specs/2026-10-01-noriba-file-viewer-discussion.md`](../specs/2026-10-01-noriba-file-viewer-discussion.md) §2.6 / §2.7 (PDF: pdf.js による表示・注釈読み出し・ページ番号付き引用コピー)、ロードマップ §5.5 ① の要件 A〜D ([`../specs/2026-09-16-noriba-roadmap-v2.md`](../specs/2026-09-16-noriba-roadmap-v2.md))
- 今のビューアの設計: [`../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) (§5 OS ごとの実装、§7 エラーとセキュリティ)
- 未確認事項の一覧 (この spike の出発点): [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §7
- Windows (WebView2) で pdf.js 4.10 を動かした記録: [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md) ⑤ (worker / fetch / `p.1 "…"` / `getAnnotations()` が動いた)
- macOS の WKWebView spike (スキームハンドラの作り、ハーネスでのページ読み込み): [`2026-10-06-wkwebview-file-viewer-spike.md`](2026-10-06-wkwebview-file-viewer-spike.md)

## 0. 2026-10-14 に決まったこと (spike の前提)

- **v0.5.8 = ファイルビューアの PDF 対応。** 範囲は要件 A (ページ番号付き Quote) + B (注釈の本文: 一覧パネル + ページ上のポップアップ) + C (変更時の自動反映、ページ・スクロール・ズームを保つ)。D (新着注釈の強調) は次の版。
- **方式は案 A:** 今の殻 (`index.html` / `viewer.js`) に pdf.js を載せ、1 ページ・1 WebView のまま `DocumentKind` で分岐する。PDF のバイトはローダーが読んだスナップショットを、既存のリソース配信 (Windows `resources.rs` / macOS `scheme.rs`) で `{origin}pdf/<version>` として返す。pdf.js は最初の PDF で動的 import する。
- **macOS の最低バージョンは 14.0 のまま。** Safari 18 相当の WebKit に更新済みの 14.x で動けば `LSMinimumSystemVersion` は変えず、「PDF には Safari 18 相当の WebKit が必要」を文書とページの案内に書く。更新済みの 14.x でも動かなければ、最低を 15 に上げるか pdf.js を古い系に固定するかを洋一郎さんが決め直す。
- pdf.js の版は **6.4.299** (2026-10-03 公開、2026-10-14 時点の最新)。公式の対応表は legacy build で Safari 18+ "Mostly"。

この spike で macOS が成り立たないと分かった場合は、設計に入らず洋一郎さんと方式を決め直す。

## 1. 進め方のルール

- **ブランチ:** `main` から使い捨ての `spike/pdfjs-wkwebview` を切る。コードは merge しない。終わったら結果の文書だけを残し、ブランチは消す。文書のコミットは洋一郎さんの指示を待つ。
- **分担:** Windows 側 (このターミナル、ロール `win`) が §2 のハックを作って S11 (Windows の再確認) を済ませ、洋一郎さんの承認のあとブランチを `origin` に push する。mac ロールはそのブランチを fetch して S1〜S10 を実施し、結果を §4 の形で書く。結果の文書 `2026-10-14-pdfjs-wkwebview-spike.md` は Windows 側が S11 まで書いた骨組みを置いてあるので、mac ロールは S1〜S10 の表と結論を埋める。
- **ユーザーのデータに触らない:** noriba 本体を動かすときは `HOME` を一時ディレクトリに向け、`NORIBA_NO_SINGLE_INSTANCE=1` を付ける。洋一郎さんがふだん使っている noriba (`/Applications/noriba.app`、`~/.cargo/bin`) は止めない・触らない。
- **pdf.js は CDN から読まない。** GitHub Releases の `pdfjs-6.4.299-dist.zip` (modern) と `pdfjs-6.4.299-legacy-dist.zip` を別々のフォルダに展開する (どちらも `build/pdf.mjs`・`build/pdf.worker.mjs`・`web/cmaps/`・`web/standard_fonts/`・`web/wasm/`・`web/iccs/`・`web/viewer.css`・`web/images/` の形)。spike では `include_bytes!` にせず、環境変数 `NORIBA_SPIKE_PDFJS_DIR` に展開先のフォルダを指定してスキームハンドラが読む (本番の同梱の形は設計で決める)。**modern / legacy の切り替えはこの環境変数の指すフォルダで行う** (`NORIBA_SPIKE_PDFJS_BUILD` は npm の `pdfjs-dist` のように `legacy/build/` を同じフォルダに持つ場合だけ使う)。

  ```sh
  mkdir -p target/spike && cd target/spike
  curl -sSL -o dist.zip https://github.com/mozilla/pdf.js/releases/download/v6.4.299/pdfjs-6.4.299-dist.zip
  curl -sSL -o legacy.zip https://github.com/mozilla/pdf.js/releases/download/v6.4.299/pdfjs-6.4.299-legacy-dist.zip
  mkdir -p pdfjs-modern pdfjs-legacy && unzip -q dist.zip -d pdfjs-modern && unzip -q legacy.zip -d pdfjs-legacy
  ```

- **大きな PDF と生成した PDF はリポジトリに入れない** (`target/spike/` に置く)。生成には PyMuPDF (`python3 -m venv` を一時フォルダに作って `pip install pymupdf`) を使う。手で作れないもの (JPEG 2000 の画像を含む PDF など) は pdf.js のリポジトリの `test/pdfs/` から取ってよい (出所を記録する)。
- 未確認の項目は「未確認」と書く。推測で ✅ を付けない。数値は実測値だけを書く。

## 2. spike 用のハック (Windows 側が作った、使い捨て。ブランチ `spike/pdfjs-wkwebview`)

本番の設計を先取りしない最小の変更で、**本物のスキームハンドラ / `WebResourceRequested` と本物の CSP** を通して pdf.js を動かす。確かめたいのがその経路だから、単体アプリではなく noriba 本体で行う。`SPIKE` のコメントが付いた箇所がすべて。

1. `crates/noriba-viewer/src/resolve.rs`: `is_pdf` / `is_viewable` を足し、`answer_ipc_request` (`app/viewer.rs`) の受付を `is_viewable` にした。`MAX_FILE_BYTES` は 200 MB、`IMAGE_EXTENSIONS` に `pdf` を足した (`pdf/<name>.pdf` を文書のフォルダから返すため)。
2. `crates/noriba-gui/src/viewer/watch.rs::load`: 拡張子が `.pdf` なら comrak を通さず、`<div id="pdf" data-name="<percent-encoded name>" data-ver="<FNV-1a of bytes>">` を `html` に、ダイジェストを `raw` に入れて返す (ファイルが変わると `raw` が変わり新しい版として押される)。バイトは `ViewerState` に持たず、**スキームハンドラがファイルを直接読む** (本番はローダーのスナップショットを返す。この差は設計で扱う)。
3. `crates/noriba-gui/src/viewer/resource.rs`: `classify` が `pdf/<rel>` を `doc/<rel>` と同じ `DocAsset` にし、`pdfjs/<path>` を新しい `PageResource::SpikePdfjs` にする。`serve_spike_pdfjs` が `NORIBA_SPIKE_PDFJS_DIR` の下のファイルを同期で返す (`.mjs` → `text/javascript`、`.wasm` → `application/wasm`、`.css`、`.svg`、それ以外は `application/octet-stream`)。Windows `resources.rs` と macOS `scheme.rs` の両方で分岐を足し、**すべての要求を `tracing::info!` でログに出す** (Windows は `ResourceContext` の値も)。
4. `crates/noriba-viewer/src/shell.rs::csp`: `default-src 'none'; script-src {origin} 'wasm-unsafe-eval'; worker-src {origin} blob:; connect-src {origin}; style-src {origin} 'unsafe-inline'; img-src {origin} data: blob:`。殻に `spike-config.js` を足し、要求のたびに環境変数から `window.NORIBA_SPIKE = { build, data, nowasm, blobWorker, noWorker }` を生成する (macOS でコンソールなしに切り替えるため):
   - `NORIBA_SPIKE_PDF_DATA=1`: `fetch()` でバイトを取って `getDocument({data})` に渡す (既定は `getDocument({url})`)
   - `NORIBA_SPIKE_NO_WASM=1`: `useWasm: false`
   - `NORIBA_SPIKE_BLOB_WORKER=1`: `blob:` の module wrapper (`import "<workerSrc>"`) で Worker を作って `GlobalWorkerOptions.workerPort` に渡す (S2 の代案 (a))
   - `NORIBA_SPIKE_NO_WORKER=1`: `import()` の前に `window.Worker` を消して fake worker (メインスレッド) を強制する (S2 の代案 (b))
   - `NORIBA_SPIKE_PDFJS_BUILD=legacy`: `legacy/build/` を使う (npm の `pdfjs-dist` を指すときだけ)
5. `crates/noriba-viewer/assets/viewer.js`: `setDocument` が `#pdf` を見つけると `spikeLoadPdf` を呼ぶ。`import()` で `pdfjs/build/pdf.mjs` を読み、`workerSrc` を同じオリジンにし、`getDocument({url | data, cMapUrl, cMapPacked, standardFontDataUrl, wasmUrl, iccUrl})` で開いて、全ページを `canvas` (devicePixelRatio 倍) + `TextLayer` + `AnnotationLayer` (stub の `linkService`) で描く (仮想化なし、スケール 1.5 固定、`+` / `-` キーでズーム)。`page.getAnnotations()` の結果 (`subtype` / `contentsObj.str` / `titleObj.str` / `rect` / `popupRef` / `hasAppearance`) をログと本文の末尾に出す。選択の `mouseup` で、範囲が入っているページ番号 (`.page[data-page]`) と文字列をログに出し、既存の `copy` メッセージには `start_line` / `end_line` にページ番号を入れて送る。同じファイルの新しい版が来たら `loadingTask.destroy()` → 再読み込み → 前の `scrollY` とスケールに戻す。
6. ページの `console.log` / `console.warn` / `console.error` / `error` / `unhandledrejection` は `{kind:"log"}` メッセージでホストに送り、`PageMessage::Log` → `tracing::warn!("spike page: …")` で **`NORIBA_TRACE_LOG=<path>` のファイルに出る**。macOS でも同じ。
7. `pdf.js` の `web/viewer.css` を動的に `<link>` で読む (text layer / annotation layer / popup の CSS)。殻の `csp` のテスト 2 件 (`csp_allows_no_network_connections` など) は spike では失敗したままでよい。

## 3. 確認項目

### 3.1 macOS (mac ロール)

| # | 確認項目 | 手順 | 合格の条件 / 記録するもの |
|---|---|---|---|
| S1 | **環境** | `sw_vers`、Safari のバージョン (`/Applications/Safari.app/Contents/Info.plist` の `CFBundleShortVersionString`)、WebKit のバージョン (`/System/Library/Frameworks/WebKit.framework/Versions/A/Resources/version.plist`)、ページの `navigator.userAgent` | 記録のみ。macOS 14.x か 15.x か、WebKit が Safari 18 相当かを書く。14.x で Safari 18 が入っているなら「更新済みの 14.x」と明記する |
| S2 | **legacy build が読み込め、worker が起動するか** (危なさ: 高) | `legacy/build/pdf.mjs` を `noriba-viewer://app/pdfjs/…` から `import()` し、`workerSrc` を同じスキームにして PDF を開く。pdf.js が worker を作れないと「Setting up fake worker」を `console.warn` に出すので、それが出ないことを見る | 本物の Worker で 1 ページ目が描ける。駄目なら順に (a) `worker-src blob:` + `new Worker(URL.createObjectURL(new Blob([\`import "noriba-viewer://app/pdfjs/legacy/build/pdf.worker.mjs"\`], {type:"text/javascript"})), {type:"module"})` を `GlobalWorkerOptions.workerPort` に渡す、(b) fake worker (メインスレッド) で動かし、30 MB の PDF の描画時間を本物の Worker と比べる。どの形で動いたか、コンソールのエラー文をそのまま記録する |
| S3 | **modern build も動くか** | `build/pdf.mjs` (legacy でない方) に差し替えて S2 と同じ | 記録のみ。動けば同梱は modern だけで済む (legacy より小さい)。動かなければ最初の例外の文 (`Promise.withResolvers` など) を記録する |
| S4 | **バイトの受け渡し** (危なさ: 中) | 1 MB / 30 MB / 100 MB の PDF (PyMuPDF で画像を貼って作る) を `getDocument({url})` で開く。pdf.js が `fetch` / XHR のどちらを使ったか、Range リクエストが来たか (`scheme.rs` は Range を見ないので全体を返す) をスキームハンドラのログで見る。`getDocument({data: await (await fetch(url)).arrayBuffer()})` も比べる | 30 MB まで開けて 1 ページ目が描ける。それぞれの「開く → 1 ページ目描画」の時間と、WebContent / GPU / ホストの `footprint` を表にする。100 MB は結果を記録 (合否なし) |
| S5 | **wasm のデコーダ** (危なさ: 中) | JPEG 2000 (JPX) の画像を含む PDF (pdf.js の `test/pdfs/` から) を `wasmUrl` 付きで開く。次に `useWasm: false` で開く | `'wasm-unsafe-eval'` 付きの CSP で画像が描ける。描けない場合はコンソールのエラー文。JS fallback の描画時間も記録する |
| S6 | **日本語 (フォント非埋め込み)** | PyMuPDF で `fontname="japan"` (非埋め込みの CJK フォント) の日本語を入れた PDF。`cMapUrl` と `standardFontDataUrl` をスキームから配る | 文字が描け、text layer の選択で正しい文字列が取れる。`useSystemFonts` の既定 (true) のままで描けたかも記録する |
| S7 | **選択 → ページ番号 + 文字列** (要件 A) | 2 ページにまたがる選択と 1 ページ内の選択で `mouseup` | `sample.pdf p.3 "…"` と `p.3-4` に要る情報 (範囲が入っているページの番号の集合と文字列) が取れる。ページをまたぐとき、文字列にページ境界の余分な改行が入るかを記録する |
| S8 | **注釈** (要件 B) | PyMuPDF で Text (付箋、`add_text_annot`)・Highlight (`add_highlight_annot`)・FreeText・Square を書いた PDF と、見た目データ (appearance stream) を作らない pypdf で Text / Highlight を書いた PDF。`page.getAnnotations()` と `AnnotationLayer` で表示 | `subtype`・`contentsObj.str`・`titleObj.str` (著者)・`modificationDate`・`rect`・`popupRef` が読める。ページ上のアイコンとポップアップ (ホバー / クリック) が出る。appearance stream のない Highlight を pdf.js が描くか描かないかを記録する (本番の「エージェントに勧めるライブラリ」の判断に使う) |
| S9 | **差し替え (要件 C)** | 3 ページ目・ズーム 150% で表示中に、別の内容の PDF で上書き保存する (ファイル監視が走る)。`pdf.destroy()` → 再 `getDocument` → 同じページ・スクロール・ズームに戻す。10 回繰り返す | 位置とズームが戻る。1 回の差し替えの時間と、10 回後の WebContent の `footprint` が増え続けないこと (リーク) を記録する |
| S10 | **同梱サイズ** | 使ったファイルの合計サイズ (legacy / modern 別に、`pdf.mjs` + `pdf.worker.mjs` + `cmaps/` + `standard_fonts/` + `wasm/` + `iccs/`) | 記録のみ。設計で「どれを同梱するか」を決める材料 |

### 3.2 Windows (win ロール、ハックを作ったあと)

| # | 確認項目 | 合格の条件 |
|---|---|---|
| S11 | **6.4.299 modern build が WebView2 でも動くか** | §2 の CSP で worker・fetch・wasm (S5 の PDF)・日本語 (S6 の PDF)・注釈 (S8 の PDF) が動く。2026-10-03 の 4.10 との差があれば記録する。`WebResourceRequested` のフィルタ `https://noriba.viewer/*` が worker からの要求 (`pdf.worker.mjs`、`.bcmap`、`.wasm`) も拾うかを確かめる (`COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL` だが、worker のコンテキストは別扱いの可能性がある) |

## 4. 結果の記録

`docs/superpowers/spikes/<実施日>-pdfjs-wkwebview-spike.md` に、2026-10-06 の spike と同じ形で書く:

1. Executive Summary (結論を最初に。案 A で v0.5.8 を進めてよいか、macOS 14.0 のままでよいか)
2. 環境 (S1)
3. S2〜S10 の表 (結果 / 確認方法 / 数値)。Windows の S11 は win ロールが同じ文書に追記する
4. 実装で効いた知見 (pdf.js 6.x の API、スキームハンドラとの相性、ハマったところ、コンソールのエラー文)
5. 設計への示唆。特に次の 4 つ:
   - 最終的な CSP の文字列 (何を足せば足りたか、足さずに済んだもの)
   - バイトの渡し方 (`getDocument({url})` と `{data}` のどちらか、Range の要否、上限を何 MB にするか)
   - 同梱するもの (legacy か modern か、cmaps / standard_fonts / wasm のうち何を入れるか、サイズ)
   - worker の形 (本物 / blob / fake) と、それに伴う CSP
6. 未確認・残課題

スクリーンショットは `docs/superpowers/spikes/assets/` に置く (生成した PDF は置かない)。

## 5. 設計を再開してよい条件

- **必須:** S2 (本物の Worker か、(a) (b) のいずれかで動く)、S4 (30 MB まで)、S6、S7、S8 (本文が読める) が ✅。
- それ以外 (S3、S5、S9、S10、S11) は結果を記録すれば足りる。S5 で wasm が駄目なら `useWasm: false` を既定にする (設計で決める)。S9 でリークがあれば設計の論点として持ち越す。
- 必須の項目が 1 つでも ❌ のときは、代案 (S2 の (a) (b)、S3 の modern / legacy の入れ替え、`getDocument({data})`) を試した結果まで書き、macOS の最低バージョンを上げるか pdf.js を古い系に固定するかを洋一郎さんに判断してもらう。

## 6. mac ロールへの依頼文 (noriba のメッセージングでそのまま送れる形)

> noriba の v0.5.8 (ファイルビューアの PDF 対応) に向けて、macOS の WKWebView で pdf.js 6.4 が成り立つかを確かめる spike をお願いします。手順書は `docs/superpowers/spikes/2026-10-14-pdfjs-wkwebview-spike-plan.md` (ブランチ `spike/pdfjs-wkwebview`、`origin` から fetch してください) です。spike 用のハックは Windows 側で作ってあり、`NORIBA_SPIKE_PDFJS_DIR` に pdf.js の dist フォルダを指定すれば動きます。
>
> - 手順書 §3.1 の S1〜S10 を実施し、§4 の形で `docs/superpowers/spikes/<実施日>-pdfjs-wkwebview-spike.md` に書いてください。結論 (§5 の条件に照らして設計を再開してよいか、macOS 14.0 のままでよいか) を最初に書いてください。
> - noriba 本体を動かすときは `HOME` を一時ディレクトリにし、`NORIBA_NO_SINGLE_INSTANCE=1` を付けてください。ふだん使っている noriba には触らないでください。
> - コードは merge せず、文書のコミットは洋一郎さんの指示を待ってください。
> - 終わったら、結論と必須項目 (S2 / S4 / S6 / S7 / S8) の結果をロール `win` に返信してください。
