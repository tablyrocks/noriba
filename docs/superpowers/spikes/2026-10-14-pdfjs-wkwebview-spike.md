# pdf.js ファイルビューア Spike (macOS WKWebView + Windows WebView2)

**実施日:** 2026-10-14 (Windows の S11 は同日、macOS の S1〜S10 は mac ロールが同日に実施)
**ブランチ:** `spike/pdfjs-wkwebview` (`main` の `d229268d` から。コードは merge しない)
**手順書:** [`2026-10-14-pdfjs-wkwebview-spike-plan.md`](2026-10-14-pdfjs-wkwebview-spike-plan.md)
**関連:** v0.5.0 のビューア設計 [`../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)、未確認事項の一覧 [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §7、Windows で pdf.js 4.10 を動かした記録 [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md)

## Executive Summary

- **案 A (今の殻に pdf.js) で v0.5.8 の設計を再開してよい。** 手順書 §5 の必須項目 S2 / S4 / S6 / S7 / S8 は macOS (WKWebView) で全部 ✅。legacy / modern のどちらの build でも、今の殻 + 本物の `WKURLSchemeHandler` + 緩めた CSP で**本物の Worker が同じスキームから起動し** (fake worker の警告なし、blob の wrapper も不要)、30 MB は 2.5 秒 (全 25 ページ描画、1 ページ目は 0.18 秒)、100 MB も 8 秒で開けた。日本語 (非埋め込みフォント)、選択 → `p.3-4` のページ番号付き引用、注釈 (本文 / 著者 / ポップアップのホバーとクリック) が動いた。
- **macOS 14.0 のままでよいかは、この機では確かめられなかった** (実施機は macOS 26.3.1 / Safari 26.3.1 / WebKit 21623)。結果の中に Safari 18 より新しい機能に依存したものはなく、legacy build も同じ経路で動いたので、「`LSMinimumSystemVersion` は 14.0 のまま、PDF には Safari 18 相当の WebKit が要ると案内する」は否定されていない。ただし modern build は `Promise.withResolvers` (Safari 17.4+) を使うので、**更新していない 14.0〜14.3 (Safari 17.0〜17.3) では modern は動かない**。14.x の実機 (または VM) での 1 回の確認を残課題にし、それまでは legacy を同梱するか modern + 「WebKit が古い」案内にするかを洋一郎さんが決める (§5 同梱の項)。
- 設計に効く macOS の発見 (詳細は §4 / §5): ① pdf.js 6.4.299 の `openjpeg.wasm` は **relaxed SIMD を使っていて JavaScriptCore (WebKit 26 でも) がコンパイルを拒む**。CSP の問題ではなく、pdf.js は自動で `openjpeg_nowasm_fallback.js` に落ちて JPEG 2000 は描ける (600×400 で約 0.3 秒)。`jbig2.wasm` / `qcms_bg.wasm` / `quickjs-eval.wasm` はコンパイルできるので `'wasm-unsafe-eval'` は残す。② `getDocument({url})` と `{data}` の速さは同じ (スキームハンドラがファイルを一括で返すため)。Range 要求は来ない。③ 全ページを canvas に描くと WebContent は 30 MB で 0.8 GB、100 MB で 2.0 GB (Retina、`devicePixelRatio` 2)。差し替えを 20 回繰り返すと 1.2 GB まで増えてから GC で 0.27 GB に戻る鋸歯状 (リークではない)。本番の仮想化は必須。④ spike のページコードに「差し替え時の `scrollY` を `innerHTML` の差し替え後に読む」バグがあり (復元先が 56 px になる)、直してから S9 を通した (Windows の S9 相当の確認もこのバグの上で行われていたので、位置復元の ✅ は macOS 側の結果を正とする)。
- **Windows (S11): pdf.js 6.4.299 は modern / legacy のどちらの build でも、今のビューアの殻 + `WebResourceRequested` + 緩めた CSP で動いた。** 本物の Worker が起動し (fake worker の警告なし)、Worker からの `pdf.worker.mjs` / `.bcmap` / `.wasm` の要求もフィルタが拾った。日本語 (非埋め込みフォント)、JPEG 2000 (wasm と JS fallback)、注釈 (PyMuPDF / pypdf)、ファイルの差し替え、30 MB / 100 MB まで通った。

## 1. 環境

| | Windows (S11) | macOS (S1) |
|---|---|---|
| OS | Windows 11 Pro 10.0.26300 | macOS 26.3.1 (25D2128)、Apple Silicon。**14.x ではない** (14.x の確認は残課題) |
| WebView | WebView2 Runtime Evergreen、UA `Chrome/155.0.0.0 Edg/155.0.0.0` | WebKit 21623.2.7.11.7 (`/System/Library/Frameworks/WebKit.framework` の `version.plist`)、Safari 26.3.1、UA `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)` (WKWebView の UA は固定文字列で、WebKit の版は出ない) |
| noriba | debug build、`NORIBA_NO_SINGLE_INSTANCE=1`、`NORIBA_TRACE_LOG` で記録 | debug build、`HOME` を `target/spike/home` に向け `NORIBA_NO_SINGLE_INSTANCE=1`、`NORIBA_TRACE_LOG` で記録。`noriba-cli view open` は `NORIBA_IPC` / `NORIBA_TERMINAL_ID` を spike インスタンスに向けて実行。S5 の診断・S6 の選択・S7・S8 のホバー・S9 は `macos_events` ハーネス (`tests/macos_events/spike_pdfjs.rs`、使い捨て、`--ignored`) の `page_eval` で確認 |
| pdf.js | 6.4.299 (GitHub Releases の dist / legacy-dist zip) | 同じ |
| 表示スケール | 150% (`devicePixelRatio` 1.5、2 枚目のモニタ 3840×2160) | Retina (`devicePixelRatio` 2)。pdf.js のスケールは 1.5 固定 (手順書の「ズーム 150%」) |
| テスト PDF | PyMuPDF 1.28.2 / pypdf 6.20.1 / Pillow | 同じスクリプト、PyMuPDF 1.26.5 / pypdf 6.20.1 / Pillow 11.3.0 (システムの Python 3.9.6 の venv) |

## 2. macOS の結果 (S2〜S10)

| # | 項目 | 結果 | 確認方法・数値 |
|---|---|---|---|
| S2 | legacy build + Worker | ✅ | `legacy/build/pdf.mjs` を `noriba-viewer://app/pdfjs/build/pdf.mjs` から `import()` (41 ms)。**`sameOrigin=true`** (`window.location` と `workerSrc` が同じ `noriba-viewer://app` オリジン) なので pdf.js は `blob:` の wrapper を作らず、`new Worker("noriba-viewer://app/pdfjs/build/pdf.worker.mjs", {type: "module"})` をそのまま作った。`pdf.worker.mjs` の要求はスキームハンドラに届き (ヘッダは `User-Agent` と `Accept: */*` だけ)、「Setting up fake worker」なし。sample.pdf (4 ページ): 開く 134 ms → 1 ページ目 166 ms → 全ページ 253 ms。手順書の代案 (a) `blob:` wrapper / (b) fake worker は**不要だったので未実施**。30 MB も同じ経路で 2,467 ms (全 25 ページ) |
| S3 | modern build | ✅ | `build/pdf.mjs` に差し替えて S2 と同じ系列 (import 19〜20 ms)。例外なし。以下の数値は modern |
| S4 | バイトの受け渡し (1 / 30 / 100 MB、`{url}` vs `{data}`、fetch / XHR、Range) | ✅ (30 MB まで)、100 MB は記録 | 数値は §2.1 の表。`{url}`: pdf.js は `noriba-viewer:` が http(s) でないので `fetch` ではなく **XHR** (`PDFNetworkStream`) で読む (ハーネスで `XMLHttpRequest.prototype.open` を数えて確認: PDF 本体と `.bcmap` が XHR、`fetch` は 0 回)。要求は版ごとに 1 回、**Range ヘッダなし** (ヘッダは `User-Agent` / `Accept` のみ)。`{data}`: ページの `fetch()` → `arrayBuffer` は 30 MB 18 ms、100 MB 69 ms (ホストのメモリから一括)。**macOS では `{url}` と `{data}` の速さが同じ** (Windows と違う: スキームハンドラは全体を一度に渡すので pdf.js がチャンクを待たない) |
| S5 | wasm (JPX)、`useWasm: false` | 記録 (描ける。wasm は WebKit が拒む) | `wasmUrl` 付きで jpx.pdf を開くと、スキームハンドラに `openjpeg.wasm` (251,131 B、XHR status 200) と **`openjpeg_nowasm_fallback.js` の両方**の要求が来て、画像は描けた (中央の画素 112,112,112、[画像](assets/2026-10-14-pdfjs-mac-jpx.png))。原因をハーネスで切り分け: `WebAssembly.compile(openjpeg.wasm)` は**メインスレッド / `blob:` の module worker / 同一オリジンの module worker のどれでも** `CompileError: WebAssembly.Module doesn't parse at byte 2254: relaxed simd instructions not supported, in function at index 137`。システムの `jsc` でも同じ (`openjpeg.wasm` ✗、`jbig2.wasm` / `qcms_bg.wasm` / `quickjs-eval.wasm` ✓)。つまり CSP ではなく **JavaScriptCore が relaxed SIMD 未対応**で、pdf.js の worker が `#instantiateWasm` の catch から `#getJsModule` (JS fallback) に落ちている (worker 側の `warn` はページから見えない)。時間: `useWasm` 既定 293 ms / `useWasm: false` 287 ms (1 ページ目まで。どちらも実体は JS fallback なので同じ)。legacy でも同じ要求が出た |
| S6 | 日本語 (非埋め込み) | ✅ | jp.pdf (3 ページ) 全ページ 157〜160 ms。`web/cmaps/UniJIS-UTF16-H.bcmap` と `Adobe-Japan1-UCS2.bcmap` がスキームから配られた (メインスレッドの XHR: 非 http オリジンでは `useWorkerFetch` が false になり、worker は `FetchBinaryData` でメインスレッドに頼む)。`console.warn: Cannot load system font: Gothic` (Windows と同じ) が出て WebKit の fallback の CJK フォントで全行描けた ([画像](assets/2026-10-14-pdfjs-mac-jp.png))。`useSystemFonts` は既定 (true) のまま、`standard_fonts/` は要求されなかった。text layer: 1 ページ目は 39 span / 468 文字 / 13 行で、`吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。` が 12 回そのまま取れ、copy は `jp.pdf:1 "日本語のページ 1 1-1 吾輩は猫である。…"` になった |
| S7 | 選択 → ページ番号 | ✅ (合成イベント) | ハーネスで Range を p.3 の 19 行目から p.4 の 1 行目まで張り `mouseup` を dispatch (実際のドラッグは Accessibility 権限がなく合成できない、§6)。spike のログ `selection p.3-4 "p3 line 19: …"`、既存の `copy` → `format_copy` でクリップボードは `<path>/reload.pdf:3-4 "p3 line 19: The quick brown fox … Sample page 4 p4 line 1: T"` (ハーネスは cwd がないので絶対パス。製品では cwd からの相対)。1 ページ内 (p.2 の 2 行) は `reload.pdf:2 "p2 line 1: … p2 line 2: …"`。**ページ境界の改行**: `Selection.toString()` では p.3 の最終行と p.4 の見出しの間が `\n` 1 つ (行間と同じ) で、余分な空行は入らない。`format_copy` は空白を畳むのでどのみち影響しない |
| S8 | 注釈 (PyMuPDF / pypdf) | ✅ (本文が読める) | PyMuPDF: `getAnnotations()` 7 件 — Text 8R (`titleObj.str` = agent-claude、`contentsObj.str` = 本文、`popupRef` 9R、`hasAppearance` true)、Highlight 11R (agent-codex、本文あり、`popupRef` null)、FreeText 13R、Square 15R (agent-antigravity)、2 ページ目の Text 20R (`popupRef` 21R)、Popup 9R / 21R。**`modificationDate` は全件 null** (PyMuPDF の `update()` が `/M` を書いていない。設計で扱う)。`AnnotationLayer` の DOM: `section.textAnnotation.popupTriggerArea` と `section.popupAnnotation` (初期 `hidden`)。Text に `pointerenter` を dispatch → 9R が `hidden=false` / `display: block`、本文「agent-claude / Sticky note: please rewrite the intro.」が出る ([画像](assets/2026-10-14-pdfjs-mac-annots-pymupdf-hover.png))。`pointerleave` で隠れ、`click` で固定 (leave しても残る)。Popup を持たない Highlight にも pdf.js が `popup_11R` を合成し、ホバーで出る ([画像](assets/2026-10-14-pdfjs-mac-annots-pymupdf-highlight-hover.png))。黄色のハイライト・FreeText・赤枠はページに描けた。pypdf (AP なし): Text 98R は layer が `annotation-note.svg` のアイコンを描き、`popup_98R` を合成 (本文「pypdf sticky note (no AP)」)。**Highlight 99R は canvas が `/C` の赤の不透明な帯として描き、文字を隠す** ([画像](assets/2026-10-14-pdfjs-mac-annots-pypdf.png)、Windows と同じ)。ホバー / クリックは合成イベント (`dispatchEvent`) で、実際のポインタは未確認 |
| S9 | 差し替え 20 回 (位置・ズーム・リーク) | ✅ (位置・ズームは戻る。メモリは GC の鋸歯で、リークではない) | reload.pdf (= sample.pdf) をスケール 1.5 (150%) で 3 ページ目を表示 (`scrollY` 2602) し、annots-pypdf.pdf / sample.pdf (どちらも 4 ページ) で交互に 20 回上書き。毎回ファイル監視 → ローダー (ダイジェスト変化) → 新しい版 → `loadingTask.destroy()` → 再読み込み → `scrollY` 2602 / `--scale-factor` 1.5 に戻り、注釈数が 2 / 0 と交互に変わった (新しい内容が出ている)。時間: 再描画 0.38〜0.70 s (初回 1.6 s)、書き込み → 描画完了 0.85〜1.1 s (監視の遅延込み)。`+` で 1.875 にしたあとの 2 回も 1.875 / 2602 のまま。WebContent の `phys_footprint`: 394 → 480 → … → 1,228 MB (#12) → **GC で 441 → 270 MB (#14)** → 684 MB (#20)、12 秒アイドルで変化なし。古い canvas を `width = 0` で明示的に捨てても増え方は同じ (試して戻した)。**spike のバグ**: `scrollY` を `#doc` の `innerHTML` 差し替え後に読んでいたので復元先が 56 px になっていた (差し替えで文書が潰れる)。`setDocument` の先頭で読むよう直した (`viewer.js`、`__spikePrevScroll`) |
| S10 | 同梱サイズ | 記録 | modern: `pdf.mjs` 860,818 B + `pdf.worker.mjs` 2,229,713 B + `web/cmaps/` 1,656 KB + `web/standard_fonts/` 816 KB + `web/wasm/` 1,540 KB + `web/iccs/` 20 KB ≈ **7.1 MB** (+ `web/images/` 332 KB、`web/viewer.css` 215 KB)。legacy: `pdf.mjs` 1,069,549 B + `pdf.worker.mjs` 2,418,244 B で ≈ **7.5 MB**。macOS で実際に要求されたのは cmaps 2 ファイル (日本語)、`wasm/openjpeg.wasm` + `openjpeg_nowasm_fallback.js` (動くのは後者)、`images/annotation-note.svg`。`standard_fonts/` と `iccs/` は要求なし |

### 2.1 数値 (modern build、スケール 1.5、`devicePixelRatio` 2、全ページ描画、実機インスタンス)

| PDF | ページ | `{url}` (XHR): 開く → 1 ページ目 / 全ページ | `{data}` (`fetch` → `arrayBuffer`): fetch / 開く → 1 ページ目 / 全ページ |
|---|---|---|---|
| sample.pdf (23 KB) | 4 | 81 ms → 115 ms / 185 ms | 1 ms / 78 ms → 101 ms / 171 ms |
| big-1mb.pdf (1.3 MB) | 1 | 62 ms → 166 ms / 170 ms | 2 ms / 62 ms → 167 ms / 170 ms |
| big-30mb.pdf (31.9 MB) | 25 | 79 ms → 183 ms / 2,481 ms | 18 ms / 77 ms → 184 ms / 2,468 ms |
| big-100mb.pdf (105.9 MB) | 83 | 131 ms → 236 ms / 8,013 ms | 69 ms / 130 ms → 235 ms / 8,048 ms |

legacy build (`{url}`): sample 134 → 166 / 253 ms (初回、import 込み)、big-30mb 87 → 193 / 2,467 ms。

メモリ (`footprint` の `phys_footprint`、実機インスタンス、各 PDF の全ページ描画後):

| 状態 | WebContent | GPU | noriba (ホスト) |
|---|---|---|---|
| sample.pdf | 220 MB | 24 MB | 141 MB |
| big-1mb.pdf | 280 MB | 26 MB | 143 MB |
| big-30mb.pdf | 811 MB (`{data}` 765 MB; legacy 746 MB、ピーク 967 MB) | 26 MB | 202 MB |
| big-100mb.pdf | 2,003 MB (`{data}` 1,987 MB) | 28 MB | 404 MB |

- WebContent の増分はほぼ canvas (83 ページ × 918 × 1188 × 2² px × 4 B ≈ 1.4 GB)。ホストはローダーが読んだバイト + スキームハンドラが読み直したバイトを持つ (100 MB で +260 MB)。
- 起動時の復元: spike インスタンスは終了時に `viewer` を `workspace.toml` に残し、次の起動で最後の PDF (big-30mb.pdf) をそのまま復元した (PDF でも既存の仕組みが働く)。
- macOS の実機では、Windows で見えた「`open` 直後の `setDocument` 二重押し」は**観測されなかった** (全ログで `superseded load discarded` 0 件。ハーネスで 1 件出たのは rAF が止まった初回の読み込みを後から上書きしたとき)。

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

### 4.1 両 OS 共通

- `AnnotationLayer` は `linkService` を要る。使うメソッドは `eventBus` / `getAnchorUrl` / `getAttachmentContent` / `goToDestination` / `getDestinationHash` / `executeSetOCGState` / `executeNamedAction` / `addLinkAttributes` で、stub で足りる。
- Popup 注釈は `popupRef` で親に結び付き、`commentManager` がないときは親要素の `popup` として描かれる (親のホバー / クリックで出る)。macOS の S8 で DOM を確かめた: 親の `section` に `popupTriggerArea` が付き、`pointerenter` / `pointerleave` / `click` のリスナで `section.popupAnnotation` の `hidden` を切り替える。Popup オブジェクトのない注釈 (本文あり) には `popup_<id>` が合成される。
- pdf.js は `window.location` と `workerSrc` の origin が違う (`origin === "null"` を含む) と、自動で `blob:` の module wrapper (`await import("<url>")`) から Worker を作る (`PDFWorker._isSameOrigin` / `_createCDNWrapper`)。**Windows (`https://noriba.viewer`) でも macOS (`noriba-viewer://app`) でも `sameOrigin=true` で、この経路は使われなかった** (macOS で `false` になる見込みは外れた)。
- pdf.js は URL の protocol が `http:` / `https:` でないと `fetch` ではなく XHR (`PDFNetworkStream`) で読む (`isValidFetchUrl`)。macOS の `noriba-viewer://` では `getDocument({url})` が XHR になる (S4 で確認)。同じ理由で `useWorkerFetch` が false になり、cmaps / wasm は worker が `FetchBinaryData` でメインスレッドに頼み、メインスレッドが XHR で取って転送する。

### 4.2 macOS (WKWebView) で分かったこと

- **`WKURLSchemeHandler` は module worker のスクリプト読み込みも、ページ / worker 起点の XHR も、すべて同じハンドラで受ける。** 要求ヘッダは `User-Agent` と `Accept: */*` だけで Range は来ない。1 ファイルの要求に 1 回 `startURLSchemeTask:` が来て、本体を一括で渡す (ストリーミングしない) ので、pdf.js から見ると `{url}` も `{data}` も「全部そろってから」になり速さが同じ。
- **`openjpeg.wasm` (6.4.299) は relaxed SIMD を含み、JavaScriptCore はコンパイルを拒む** (WebKit 26 でも)。pdf.js は `#instantiateWasm` の catch で `openjpeg_nowasm_fallback.js` を `import()` して動き続けるので、利用者からは「JPEG 2000 は描けるが wasm より遅い」に見える。`jbig2.wasm` / `qcms_bg.wasm` / `quickjs-eval.wasm` はコンパイルできる。`'wasm-unsafe-eval'` 自体は効いている (メインスレッドと worker の両方で `WebAssembly.compile` は CSP では拒まれず、relaxed SIMD で失敗する)。
- pdf.js の worker 側の `warn()` (fallback に落ちた理由など) は worker のコンソールに出るだけで、ページの `console.warn` フックには来ない。本番で原因を拾いたければ worker の `console` を `MessageChannel` で転送する必要がある。
- **`macos_events` ハーネスの非表示ウィンドウではアニメーションフレームが止まる**ので、pdf.js の表示用レンダリング (`InternalRenderTask` は `requestAnimationFrame` で続きを回す) が `loaded` のあと止まる。ハーネスでは `requestAnimationFrame` を `setTimeout` で polyfill して通した。時間の数値はハーネスではなく実機インスタンスで取る。同じ理由で、本番の PDF 経路の `macos_events` テストも polyfill が要る。
- ハーネスのページの `takeSnapshotWithConfiguration:completionHandler:` は非表示ウィンドウでも実際の描画 (canvas + annotation layer + popup) を返す (`NSImage` → `TIFFRepresentation` → `sips` で PNG)。今回の macOS の画像はこれで撮った (ハーネスの viewport は 329×372 DIP なので一部分)。
- spike のページコードは差し替え時に `scrollY` を `innerHTML` 差し替え後に読んでいた (→ 56 px)。`setDocument` の先頭で読むように直した。本番の実装でも「位置を読む → 内容を替える」の順を守る。
- 実機では `screencapture -l` に画面収録の権限が要り (なかった)、合成マウス入力 (CGEvent / System Events) には Accessibility の権限が要る (なかった)。そのため実際のドラッグ / ホバーは未確認で、合成イベントで代用した。

## 5. 設計への示唆 (Windows + macOS)

- **CSP:** 両 OS とも `script-src {origin} 'wasm-unsafe-eval'; worker-src {origin}; connect-src {origin}; img-src {origin} data:` で足りる。`worker-src blob:` はどちらの OS でも使われなかった (同一オリジン) ので足さない。`img-src blob:` も不要。`img-src {origin}` は注釈アイコン (`web/images/*.svg`) に要る。`style-src 'unsafe-inline'` は今までどおり。`'wasm-unsafe-eval'` は macOS で `openjpeg.wasm` が動かなくても `qcms` / `jbig2` のために残す。
- **バイトの渡し方:** `{data}` (ホストから 1 回の `fetch` → `arrayBuffer`) でよい。macOS では `{url}` と同速 (30 MB 18 ms / 100 MB 69 ms で取得)、Windows では速い。Range 対応は不要。本番はローダーのスナップショットを `pdf/<version>` で返し、ページが `fetch` → `getDocument({data})`。上限: 30 MB は両 OS で 1 ページ目 0.2 秒以内、100 MB も 8 秒 (全ページ) で開けるが、ホストが 100 MB で +260 MB、WebContent が 2 GB (全ページ canvas) になるので、**PDF の上限は 50 MB 案が妥当** (仮想化すれば WebContent は抑えられるが、ホストのスナップショット 2 部は残る → 1 部にする工夫も設計で)。
- **同梱するもの:** modern ≈ 7.1 MB、legacy ≈ 7.5 MB (非圧縮)。cmaps (日本語に必須)、`wasm/` (`openjpeg_nowasm_fallback.js` は macOS で必須、`.wasm` は Windows で効く)、`images/` の注釈アイコン、`viewer.css` の text / annotation layer 部分。`standard_fonts/` と `iccs/` は今回どちらの OS でも要求されなかったが、`useSystemFonts` が外れる PDF で要るので入れる (0.8 MB)。**legacy か modern か:** WebKit 26 ではどちらも動く。modern は `Promise.withResolvers` (Safari 17.4+、macOS 14.4+ 相当) を使うので、14.0〜14.3 のままの Mac では動かない。macOS 14.0 を最低に保つなら、(i) legacy を同梱 (+0.4 MB、全 14.x をカバーする可能性が高いが 14.x 実機で未確認)、(ii) modern を同梱し、`import()` の失敗を「PDF には Safari 18 相当の WebKit が必要」の案内に変える、のどちらか。洋一郎さんの判断。
  **決定 (2026-10-14、洋一郎さん): modern build を同梱し、Safari 17.4 相当未満の WebKit では PDF を開かず、ページに「WebKit の更新が必要」と出す。**
- **worker の形:** 本物の Worker、同一オリジン、追加の CSP なし (両 OS)。fake worker / blob wrapper の実装は要らない。
- **仮想化:** 全ページの canvas を持つと 100 MB の PDF で WebContent が 2 GB (macOS、dpr 2)。見えているページ ±1 だけ描き、外れたページは canvas を捨てる。macOS では捨てた canvas のメモリは GC まで戻らない (鋸歯、最大 1.2 GB) ので、差し替えの多い使い方では「描くページを減らす」ことが効き、`canvas.width = 0` は効かない。
- **注釈:** pypdf のように appearance stream を書かないライブラリの Highlight は不透明に描かれて文字を隠す (両 OS)。エージェントに勧めるのは PyMuPDF (AP を書く)。一覧パネルは `getAnnotations()` の `titleObj.str` / `contentsObj.str` / `popupRef` で作れるが、**PyMuPDF の既定では `modificationDate` が null** なので、「新着」判定 (要件 D) には `/M` を書かせる案内か別の手段が要る。ページ上のポップアップは pdf.js の `AnnotationLayer` のものをそのまま使える (ホバーで表示、クリックで固定)。
- **二重押し:** Windows では `open` 直後に同じ版が 2 回押される (macOS では観測されず)。ページは版で重複を落とす (または `PageSync` 側を直す)。
- **JPEG 2000 (macOS):** relaxed SIMD の件は pdf.js / WebKit の更新で変わりうる。設計では「wasm が動かなければ pdf.js が JS fallback に落ちる」前提にし、`useWasm` の切り替えは不要。
- **テスト:** PDF 経路の `macos_events` テストは `requestAnimationFrame` の polyfill (またはそれに相当するレンダリング完了の待ち方) が要る。スクリーンショットは `takeSnapshotWithConfiguration:` で撮れる。

## 6. 未確認・残課題

- **macOS 14.x (Safari 18 相当の WebKit) の実機確認** — 今回は 26.3.1 で実施。14.0 のままにする判断の根拠を 1 回の実機 (または VM) 確認で固める。
- 実際のポインタ操作 (ドラッグ選択、ホバー、クリック) — 両 OS とも合成イベント / コードで確認。製品の QA では manual 行。
- `openjpeg.wasm` の relaxed SIMD: WebKit が対応するか、pdf.js が非 relaxed のビルドを出すかを追う (今は JS fallback で描ける)。
- pdf.js の worker 側の警告が見えない (worker のコンソール) — 本番で診断が要るなら転送の仕組みを設計に含める。
- `{url}` が Windows で遅い理由 (Range / チャンク) の確認 — macOS では差がないので優先度は低い。
- Windows の S9 (位置復元) は spike の `scrollY` バグの上で ✅ になっていた可能性が高い。本番の実装で改めて両 OS で確認する。
- spike の殻の `csp` テスト 2 件は失敗のまま (計画どおり)。ブランチは文書とスクリーンショットだけを残して消す。
