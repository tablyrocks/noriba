# ADR 0016: ファイルビューアは OS の WebView を 1 つ共有して表示し、中身は純 Rust の `noriba-viewer` と同梱の JS で作る (ネットワークなし、strict CSP、生の HTML なし)

**Status:** Accepted
**Date:** 2026-10-04
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (2026-10-04 のブレスト)、Claude Code (spike と v0.5.0 設計書)
**Supersedes:** ロードマップ [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.5「① ファイルビューアの決定事項 (2026-10-02)」の描画方式 (自前の `Canvas` 描画、B 案) と PDF エンジン (PDFium)。[ADR 0001](0001-ui-framework-not-adopted.md) の Alternative 6「WebView2 は却下」(一部。chrome と端末は今もネイティブで描く)

## Context

エージェントが作ったり直したりしたファイルを、別のアプリを開かずに MainTerminal の右隣で見ながら指示を出したい (ロードマップ §5.5 ①、v0.5.0 設計書 §0)。対象は Markdown、コード、PDF、画像である (議論メモ §2.7)。

2026-10-02 のロードマップ §5.5 ① は、すべてを自前の `Canvas` に描き、PDF は最初から PDFium を使うと決めていた。WebView を退けた理由は 2 つあった。WebView は別のネイティブのウィンドウとして上に重なり、noriba のモーダルやトーストがその下に隠れる (Airspace)。フォーカス / IME / ショートカットの経路も分かれ、`InputRouter` に一度だけ書く方針に合わない。

この障害は先に取り除かれた。v0.4.19 / v0.4.20 でモーダルは別の OS ウィンドウになった ([ADR 0011](0011-modals-are-separate-os-windows.md))。2026-10-03 の Windows の spike では、WebView2 のビジュアル方式ならトーストを WebView の上のビジュアルに重ねられ、マウスもホストの `wnd_proc` を通るので `InputRouter` を入口にできると分かった (spike §1、§5)。これを受けて 2026-10-04 のブレストで WebView (A 案) に決め直した (議論メモ §3、ロードマップ 2026-10-06 の注記)。macOS は、2026-10-06 の spike で WKWebView を `TerminalView` の兄弟に置き、⌘ キーを WebKit より先に受け取れることを確かめてから、設計書の前提にした (v0.5.0 §0)。

## Decision

**ファイルビューアの本文は OS の WebView (Windows は WebView2 のビジュアル方式、macOS は WKWebView) に表示する。WebView はアプリ全体で 1 つを使い回す。中身は純 Rust の `noriba-viewer` と、同梱した JS (pdf.js / highlight.js / mermaid) で作り、ネットワークからは何も取らない。**

- **置き方**: Windows は `CreateCoreWebView2CompositionController` で DComp のツリーに置き、noriba が描くものはその上の別のビジュアルに重ねる (当時はトースト。トーストは #213 で廃止した、[ADR 0020](0020-os-notifications-no-in-app-toasts.md))。macOS は ContainerView の中に `TerminalView` / WKWebView / OverlayView を下から重ねる (v0.5.0 §5.1 / §5.2)。ヘッダーは noriba が `Canvas` で描き、WebView は本文だけを受け持つ (v0.5.0 §2)。
- **1 つを使い回す**: 状態はターミナルごとに持つが、WebView は 1 つで、アクティブなターミナルが変わったら中身を差し替える (議論メモ §2.2)。初めて表示するときに作り、閉じても壊さず隠す (v0.5.0 §3.4)。`App` は `ViewerSurfaceSpec` を宣言するだけで、作る・動かす・閉じるのは platform が `App` を借りていないところで行う (v0.5.0 §2、D7)。
- **中身**: `noriba-viewer` (`windows-rs` / `objc2` なし) が Markdown を comrak で HTML にし、両 OS 共通の殻 (`index.html` / `viewer.js`) に流す (D7)。殻と資産は `include_bytes!` で埋め込み、Windows は `WebResourceRequested`、macOS は `WKURLSchemeHandler` でメモリから返す (v0.5.0 §5)。リッチな形式は同じ殻の中で同梱の JS に任せる: コードのハイライトは highlight.js (v0.5.0 D5、ページ側で色をつけるのは v0.5.13 D7)、PDF は pdf.js の modern build を 1 ページ・1 WebView のまま `DocumentKind` で分岐 (v0.5.8 D3 / D6 / D12)、Mermaid は同梱の `mermaid.min.js` を必要なときだけ読む (#138)。
- **守り**: 生の HTML は出さない (`render.unsafe_ = false`)。殻に CSP を付け、外への通信と外部 URL の画像は禁止する (v0.5.0 §7.1)。殻が返すのは殻のファイルと文書のフォルダの下の画像だけ (§7.2)。殻以外への移動、新しいウィンドウ、ダウンロード、ドロップは止める (§7.3)。PDF の JavaScript、フォーム、添付、外部リンクは動かさない (v0.5.8 §7.1)。

## Alternatives considered

- **自前の `Canvas` 描画 + PDFium (ロードマップ §5.5 ①、2026-10-02)**: 一度決めたが覆した。退けた理由の Airspace は [ADR 0011](0011-modals-are-separate-os-windows.md) とビジュアル方式で消えた (spike 2026-10-03 Executive Summary)。pdf.js にすると、PDFium の DLL / dylib の配り方、壊れた PDF でのクラッシュの隔離、PDFium がスレッドセーフでないことへの対応、という未決の論点も消える (同 §5)。Markdown も HTML にすれば表やハイライトがそろい、自前の描画よりずっと安い (同 §5)。同じ節で退けていた OS の PDF API (Windows の `Windows.Data.Pdf` はテキストを取り出せない) と MuPDF (AGPL) は、pdf.js にしたので viewer の設計書では検討し直していない。
- **WebView2 のウィンドウ方式 (`CreateCoreWebView2Controller`)**: 退けた。子 HWND になり、noriba が Direct2D で描いたトーストがその下に隠れる (spike 2026-10-03 §1)。
- **`wry` (Tauri の WebView 層)**: 見送った。自前の `Window` に raw-window-handle の実装が要り、ウィンドウ方式 (子 HWND) が前提である (spike 2026-10-03 §1)。
- **CEF (`cef-rs`) のオフスクリーン描画**: Airspace は完全になくなるが、+200MB 前後の同梱と起動の重さが [ADR 0001](0001-ui-framework-not-adopted.md) の方針とぶつかる (spike 2026-10-03 §1)。Servo は未成熟、Ultralight は独自ライセンスで OSS 公開と両立しにくい (同 §1)。
- **ターミナルごとに WebView を持つ**: 退けた。メモリが膨らむので、描画のインスタンスはアプリ全体で 1 つにする (議論メモ §2.2)。
- **PDF 専用の 2 枚目の殻 (案 B)、pdf.js の完成版ビューアの iframe (案 C)**: 不採用 (v0.5.8 D3)。理由は設計書に書かれていない。

## Consequences

- **メモリ**: ビューアを出すと、Windows の WebView2 で private 約 195 MB (6 プロセス、spike 2026-10-03、デバッグビルド)、macOS の WKWebView で +約 62 MB (spike 2026-10-06、リリースビルド) 増える (v0.5.0 §0)。議論メモ §2.2 の「約 195MB」は Windows の値である。ターミナルしか使わない人には増えないよう、最初に表示するときまで作らない。macOS では壊してもメモリが戻らないので、隠して使い回す (v0.5.0 §3.4)。
- **[ADR 0001](0001-ui-framework-not-adopted.md) の Alternative 6 は狭まった**: chrome と端末は今も Direct2D / Metal で描き、WebView を使うのは本文の表示面だけである。[ADR 0001](0001-ui-framework-not-adopted.md) の「その後の変更」に注記がある。
- **規則**: WebView の生成と寿命、`PageSync`、フォーカス、プロセスが落ちたときの 1 回だけの読み直しは `.agents/rules/invariants.md` §7、ジャンプと検索は §8、pdf.js の資産表と CSP は §9 にある。
- **CSP は v0.5.8 で広げた**: pdf.js の worker と画像デコーダのために `'wasm-unsafe-eval'`、`worker-src` / `connect-src` (どれも殻の宛先だけ) を足した。今の形は `noriba_viewer::shell::csp` で、`blob:` は使わない (v0.5.8 §2.4、invariants §9)。
- **バイナリが大きくなる**: pdf.js の同梱で `noriba.exe` は 22.6 MB から約 30 MB になった (v0.5.8 §2.3)。PDF は古い WebKit (Safari 17.4 相当未満) では開かず、更新の案内を出す (v0.5.8 D6)。
- **画素のテストに WebView の中身は写らない**: 本文は DOM で確かめる (v0.5.0 §9.4、R7)。
- `noriba-cli view open` と IPC は [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md) に分けた。内蔵ブラウザ (v0.6.0、#169) は、同じ WebView の組み込み方を使うが、ターミナルごとに WebView を持つ別のサブシステムで、[ADR 0018](0018-in-app-browser-separate-subsystem.md) に書いた。

## References

- 議論メモ: [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) §2.2 / §2.7 / §3
- v0.5.0: [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) D2 / D5 / D7、§0 / §2 / §3.4 / §5 / §7
- PDF: [`2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md) D3 / D6 / D7 / D12、§2.3 / §2.4 / §7.1
- コード: [`2026-10-19-noriba-v0.5.13-code-viewer-design.md`](../superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md) D6 / D7
- Mermaid: [`2026-11-02-noriba-mermaid-viewer-design.md`](../superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md) §2.2 / §2.3 / §3.2
- spike: [`2026-10-03-webview-file-viewer-spike.md`](../superpowers/spikes/2026-10-03-webview-file-viewer-spike.md)、[`2026-10-06-wkwebview-file-viewer-spike.md`](../superpowers/spikes/2026-10-06-wkwebview-file-viewer-spike.md)
- 覆した決定: [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.5「① ファイルビューアの決定事項」、[ADR 0001](0001-ui-framework-not-adopted.md) Alternative 6
- 前提: [ADR 0011](0011-modals-are-separate-os-windows.md)
- 規則: `.agents/rules/invariants.md` §7 / §8 / §9
