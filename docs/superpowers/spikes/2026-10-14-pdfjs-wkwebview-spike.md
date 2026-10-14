# pdf.js ファイルビューア Spike (macOS WKWebView + Windows WebView2)

**実施日:** 2026-10-14 (Windows の S11 は同日、macOS の S1〜S10 は mac ロールが実施)
**ブランチ:** `spike/pdfjs-wkwebview` (`main` の `d229268d` から。コードは merge しない)
**手順書:** [`2026-10-14-pdfjs-wkwebview-spike-plan.md`](2026-10-14-pdfjs-wkwebview-spike-plan.md)
**関連:** v0.5.0 のビューア設計 [`../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)、未確認事項の一覧 [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §7、Windows で pdf.js 4.10 を動かした記録 [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md)

## Executive Summary

> **(mac ロールが S1〜S10 のあとに書く)** 手順書 §5 の条件に照らして: 案 A (今の殻に pdf.js) で v0.5.8 を進めてよいか、macOS 14.0 のままでよいか。

- **Windows (S11): pdf.js 6.4.299 は modern / legacy のどちらの build でも、今のビューアの殻 + `WebResourceRequested` + 緩めた CSP で動いた。** 本物の Worker が起動し (fake worker の警告なし)、Worker からの `pdf.worker.mjs` / `.bcmap` / `.wasm` の要求もフィルタが拾った。日本語 (非埋め込みフォント)、JPEG 2000 (wasm と JS fallback)、注釈 (PyMuPDF / pypdf)、ファイルの差し替え、30 MB / 100 MB まで通った。
- macOS: 未実施。

## 1. 環境

| | Windows (S11) | macOS (S1) |
|---|---|---|
| OS | Windows 11 Pro 10.0.26300 | (mac ロールが記入) |
| WebView | WebView2 Runtime Evergreen、UA `Chrome/155.0.0.0 Edg/155.0.0.0` | WebKit のバージョン、Safari のバージョン、`navigator.userAgent` |
| noriba | debug build、`NORIBA_NO_SINGLE_INSTANCE=1`、`NORIBA_TRACE_LOG` で記録 | |
| pdf.js | 6.4.299 (GitHub Releases の dist / legacy-dist zip) | 同じ |
| 表示スケール | 150% (`devicePixelRatio` 1.5、2 枚目のモニタ 3840×2160) | |

## 2. macOS の結果 (S2〜S10)

> mac ロールが記入する。各行: 結果 (✅ / ❌ / 記録) / 確認方法 / 数値 / コンソールのエラー文。

| # | 項目 | 結果 | 確認方法・数値 |
|---|---|---|---|
| S2 | legacy build + Worker | | |
| S3 | modern build | | |
| S4 | バイトの受け渡し (1 / 30 / 100 MB、`{url}` vs `{data}`、fetch / XHR、Range) | | |
| S5 | wasm (JPX)、`useWasm: false` | | |
| S6 | 日本語 (非埋め込み) | | |
| S7 | 選択 → ページ番号 | | |
| S8 | 注釈 (PyMuPDF / pypdf) | | |
| S9 | 差し替え 10 回 (位置・ズーム・リーク) | | |
| S10 | 同梱サイズ | | |

メモリ (`footprint`): (mac ロールが記入)

## 3. Windows の結果 (S11、win ロール)

テスト PDF は [`assets/2026-10-14-pdfjs-spike-make-pdfs.py`](assets/2026-10-14-pdfjs-spike-make-pdfs.py) で生成 (PyMuPDF 1.28.2 / pypdf 6.20.1 / Pillow)。`noriba-cli view open` を spike インスタンスの IPC に向けて送り、ページのログを `NORIBA_TRACE_LOG` で読んだ。スクリーンショットは `PrintWindow` (`PW_RENDERFULLCONTENT`) で撮った。

### 3.1 通ったこと

| 項目 | 結果 | 確認方法 |
|---|---|---|
| modern build の `import()` と本物の Worker | ✅ | `pdf.js 6.4.299 (build) imported in 39 ms`、`sameOrigin=true`、「Setting up fake worker」の警告なし。`pdf.worker.mjs` の要求は `WebResourceRequested` に `ResourceContext = 16` (Other) で 2 回届いた |
| legacy build | ✅ | 同じ系列をすべて通過 (`NORIBA_SPIKE_PDFJS_DIR` を legacy の展開先にして実行) |
| Worker からの fetch | ✅ | `web/cmaps/UniJIS-UTF16-H.bcmap`、`Adobe-Japan1-UCS2.bcmap`、`web/wasm/openjpeg.wasm`、`qcms_bg.wasm` が `ResourceContext = 7` (Fetch) でフィルタに届いた。`standard_fonts/` は要求されなかった (`useSystemFonts` の既定で system font → ブラウザの fallback) |
| `getDocument({url})` (pdf.js 自身の fetch) | ✅ | `pdf/<name>?v=<digest>` が `ResourceContext = 7` で 1 回 (版ごと) 要求された |
| `getDocument({data})` (`fetch()` → `arrayBuffer`) | ✅ | `connect-src {origin}` で動く。30 MB を 322 ms、100 MB を 919 ms で取得 |
| 日本語 (非埋め込み `japan` フォント) | ✅ | 全行描画 ([画像](assets/2026-10-14-pdfjs-win-jp.png))。`console.warn: Cannot load system font: Gothic` が 2 回出て、ブラウザの日本語フォントで描かれた |
| JPEG 2000 (wasm) | ✅ | `'wasm-unsafe-eval'` 付きで `openjpeg.wasm` が fetch され、画像が描けた ([画像](assets/2026-10-14-pdfjs-win-jpx.png))。1 ページ 60 ms |
| JPEG 2000 (`useWasm: false`) | ✅ | 同じ画像が JS fallback で描けた。1 ページ 443 ms (wasm の約 7 倍) |
| 注釈 (PyMuPDF、appearance stream あり) | ✅ | `getAnnotations()` 7 件: Text (付箋、`popupRef` あり、`titleObj.str` = 著者、`contentsObj.str` = 本文)、Highlight、FreeText、Square、2 ページ目の Text、Popup ×2。アイコン・黄色のハイライト・FreeText・赤枠がページに描けた ([画像](assets/2026-10-14-pdfjs-win-annots-pymupdf.png))。ポップアップのホバーは未確認 (合成イベントなし) |
| 注釈 (pypdf、appearance stream なし) | 記録 | `getAnnotations()` 2 件、`hasAppearance: false`。付箋アイコンは描かれた。**Highlight は `/C` の色 (赤) の不透明な帯として描かれ、文字を隠す** ([画像](assets/2026-10-14-pdfjs-win-annots-pypdf.png))。本文が空 (pypdf の `Highlight` は `contents` を取らない) |
| 選択 → ページ番号 | ✅ (コードで確認) | `.page[data-page]` から `start_line` / `end_line` にページ番号が入り、既存の `copy` → `format_copy` で `reload.pdf:1-2 "…"` の形になる。実際のドラッグ選択は Windows では未実施 (macOS の S7 で確認する) |
| ファイルの差し替え (同じ名前、別の内容) | ✅ | `reload.pdf` を `jp.pdf` で上書き → ローダーがダイジェストの変化を検知 → 新しい版が押され、`loadingTask.destroy()` → 再読み込み (121 ms) → `scrollY` とスケールを戻した |
| ホストの二重押し | 記録 | `open` 直後に `setDocument` が 2 回 (18 ms 差) 押されるので、同じ版の読み込みが 2 本走り、1 本は世代番号で捨てた (`superseded load discarded`)。本番は版で重複を落とす |

### 3.2 数値 (modern build、スケール 1.5、devicePixelRatio 1.5、全ページ描画)

| PDF | ページ | `{url}`: 開く → 1 ページ目 / 全ページ | `{data}` + JS fallback: fetch / 開く → 1 ページ目 / 全ページ |
|---|---|---|---|
| sample.pdf (23 KB) | 4 | 216 ms / 311 ms (2 回目以降 85 / 138 ms) | 3 ms / 195 ms / 277 ms |
| jp.pdf (11 KB) | 3 | 154 ms / 181 ms | 2 ms / 110 ms / 139 ms |
| jpx.pdf (87 KB) | 1 | 120 ms / 125 ms (wasm) | 4 ms / 508 ms / 511 ms (JS fallback) |
| annots-pymupdf.pdf | 2 | 85 ms / 103 ms | 2 ms / 95 ms / 113 ms |
| big-30mb.pdf (31.9 MB) | 25 | 463 ms / 3,062 ms | 322 ms / 408 ms / 825 ms |
| big-100mb.pdf (105.9 MB) | 83 | 1,160 ms / 10,046 ms | 919 ms / 1,058 ms / 2,426 ms |

- `{data}` の方が大きなファイルで速い (30 MB の全ページ: 825 ms vs 3,062 ms)。`{url}` では pdf.js が Range なしのストリームとして読むため、ページの要求がチャンクの到着を待つと思われる (未検証)。
- WebView2 の全プロセスの working set (このマシンの 2 インスタンス分、目安): `{url}` の系列で 1,113 → 1,248 (30 MB のあと) → 1,282 MB (100 MB のあと)。`{data}` + 全ページのキャンバスで 731 → 1,227 → 1,403 MB。**83 ページ × (918 × 1188 × 1.5²) px のキャンバスが支配的** (約 10 MB / ページ) なので、本番は見えているページだけ描く仮想化が要る。

### 3.3 ハマったところ

- `PDFDocumentProxy.destroy()` は 6.x にない。`getDocument()` が返す `PDFDocumentLoadingTask` の `destroy()` を使う。
- GitHub Releases の legacy zip は `build/` 直下に展開される (npm の `pdfjs-dist` の `legacy/build/` とは違う)。
- `PrintWindow` でウィンドウを撮るときは撮影プロセスを Per-Monitor DPI 対応にする (そうしないと 150% のモニタでは右と下が切れる)。
- `pdfjs/web/viewer.css` を読むと `.pdfViewer .page` の `--scale-factor` / `--total-scale-factor` がそろう。`TextLayer` と `AnnotationLayer` はこの変数を見る。

## 4. 実装で効いた知見

- `AnnotationLayer` は `linkService` を要る。使うメソッドは `eventBus` / `getAnchorUrl` / `getAttachmentContent` / `goToDestination` / `getDestinationHash` / `executeSetOCGState` / `executeNamedAction` / `addLinkAttributes` で、stub で足りる。
- Popup 注釈は `popupRef` で親に結び付き、`commentManager` がないときは親要素の `popup` として描かれる (親のホバー / クリックで出る)。
- pdf.js は `window.location` と `workerSrc` の origin が違う (`origin === "null"` を含む) と、自動で `blob:` の module wrapper (`await import("<url>")`) から Worker を作る (`PDFWorker._isSameOrigin` / `_createCDNWrapper`)。**macOS のカスタムスキームでは最初からこの経路になる見込み** (S2 で `sameOrigin=false` と出るはず)。その場合は `worker-src blob:` が要る。
- pdf.js は URL の protocol が `http:` / `https:` でないと `fetch` ではなく XHR (`PDFNetworkStream`) で読む (`isValidFetchUrl`)。macOS の `noriba-viewer://` では `getDocument({url})` が XHR になる (S4 で確かめる)。

## 5. 設計への示唆 (Windows の分、macOS のあとに更新)

- **CSP:** `script-src {origin} 'wasm-unsafe-eval'; worker-src {origin} (+ blob:); connect-src {origin}` で足りた。`img-src blob:` は使われなかった (`style-src 'unsafe-inline'` は今までどおり)。
- **バイトの渡し方:** `{data}` (ホストから 1 回の fetch) の方が単純で速い。本番はローダーのスナップショットを `pdf/<version>` で返し、ページが `fetch` → `getDocument({data})` にする案が有力。上限は 10 MB のままでは足りない (30 MB は 1 秒以内、100 MB は約 2.4 秒で描ける) ので、PDF だけ上限を上げる (50 MB 案) か上限を設けない。
- **同梱するもの (modern):** `pdf.mjs` 844 KB + `pdf.worker.mjs` 2.2 MB + `web/cmaps/` 1.5 MB + `web/standard_fonts/` 820 KB + `web/wasm/` 1.6 MB + `web/iccs/` 20 KB + `web/images/` の注釈アイコン ≈ 7 MB (非圧縮)。legacy は `pdf.mjs` 1.1 MB + worker 2.4 MB。text layer / annotation layer の CSS は `web/viewer.css` から必要な部分だけ切り出す。
- **仮想化:** 全ページの canvas を持つと 100 MB の PDF で +670 MB。見えているページ ±1 だけ描き、外れたページは canvas を捨てる。
- **注釈:** pypdf のように appearance stream を書かないライブラリの Highlight は不透明に描かれて文字を隠す。エージェントに勧めるのは PyMuPDF (AP を書く)。一覧パネルは `getAnnotations()` の `titleObj.str` / `contentsObj.str` / `modificationDate` / `popupRef` で作れる。
- **二重押し:** ホストは `open` 直後に同じ版を 2 回押す。ページは版で重複を落とす (または `PageSync` 側を直す)。

## 6. 未確認・残課題

- macOS 全般 (S1〜S10)。
- ポップアップのホバー表示、実際のドラッグ選択の文字列 (ページ境界の改行) — macOS の S7 / S8 で。
- `{url}` が遅い理由 (Range / チャンク) の確認。
