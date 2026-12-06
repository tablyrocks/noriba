# ADR 0018: 内蔵ブラウザは document viewer とは別のサブシステムにする (信頼の境界 = コードの境界)

**Status:** Accepted
**Date:** 2026-11-13
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** — (ADR ではないが、`.agents/rules/invariants.md` §7 の COM と macOS の WKWebView の使い回し、§8 の「ページはフォーカスを取らない」、§14 の「noriba の外に出るもの」を文書ビューアだけの決まりに狭めた。[ADR 0001](0001-ui-framework-not-adopted.md) の Alternative 6 も、[ADR 0016](0016-viewer-shares-one-os-webview.md) とともに狭めた)

## Context

noriba のビューアは、ローカルのファイル (Markdown / PDF / 画像 / Mermaid / ソースコード) しか開けなかった。洋一郎さんは、手元の開発サーバー (`http://localhost:3000` など) と、Google Docs / Slides などのクラウドサービスを、ターミナルの隣で見ながらエージェントに指示したかった (設計書 [`2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) §1)。

2026-11-13 の spike で、noriba と同じ組み込み方 (WebView2 の visual hosting / WKWebView) のまま、両 OS で Google にログインでき、Docs も編集できた。同時に、文書ビューアの WebView でウェブページを開くと、noriba への通信口がページから見えることも分かった (macOS の `window.webkit.messageHandlers.noriba`、Windows の `chrome.webview.postMessage`) ([spike](../superpowers/spikes/2026-11-13-in-app-web-browser-spike.md) §3.3)。

文書ビューアのページは noriba 自身の「殻」で、信用できる。ウェブページは信用できず、しかもブラウザは**ログイン済みのクラウドサービスを扱う場所**になる。守る相手は、悪意のあるページ、表示と行き先が違うリンク、同じユーザーで動くほかのプロセス (プロンプトインジェクションを受けたエージェントを含む) の 3 つである (§1)。

## Decision

**ブラウザは、OS に依存しない `BrowserHub` (`noriba-gui/src/browser/`) と OS ごとの `platform/{windows,macos}/browser/` からなる、文書ビューアとは別の仕組みにする。共有するのは、ふるまいを変えずに取り出した部品 (`webview_common/`) だけにする** (設計書 §3 案 2、D9、§5.1、§5.6)。

- **通信口と資源の配信を最初から持たない (§4)**: Windows は `WebMessageReceived` を登録せず `SetAreHostObjectsAllowed(false)`、macOS は script message handler を登録しない。別の環境・別の保存先で作り、`https://noriba.viewer/*` も `noriba-viewer://` も持たない。
- **WebView はターミナルごとに 1 つ (D2)**: 切り替えは隠すだけで、ページの状態は残る。ログイン状態は全部のブラウザで 1 つの保存先を共有し、デバッグビルドとは分ける (§5.7)。
- **URL は 1 つのパーサーで読む (§4、§5.1)**: どの入口も `noriba-viewer` の `WebUrl::parse` (WHATWG) を通す。依存に `url` と `psl` (Public Suffix List) を足した。
- **ページはフォーカスを勝手に取らない (§4)**: キーボードが移るのはユーザーのクリックか noriba のフォーカス切り替えだけ。一回限りの印で判断する。

## Alternatives considered

- **今のビューアに足す** (`ViewerState` にウェブの枠、`ViewerHost` が 2 種類の WebView を持つ): 信用度の違う 2 種類のページが同じ管理部分に混ざる。殻のページを前提にした処理 (`page_ready`、`PageSync`、資源の配信) が、うっかりブラウザに効く危険がある (§3 案 1)。
- **1 つの WebView で殻とウェブページを行き来する**: spike で、通信口と資源の配信がウェブページから届くことが分かった (§3 案 3)。spike は、切り替えるたびにページの状態が失われることも挙げている (spike §4-2)。

## Consequences

- **良い点**: 安全の境目がコードの境目と一致する。文書ビューアの決まり (invariants §7 / §8) を崩さずに、ブラウザだけに強い守りを足せる (§3)。
- **決まりを狭めた (§4.1)**: §7 の COM は「viewer host と browser host が同じ `ensure_com` で初期化する」に、macOS の「WKWebView は作り直さず使い回す」は文書ビューアだけに、§8 の「ページはフォーカスを取らない」は文書ビューアだけにした。§14 は「noriba の外に出るもの」に noriba のブラウザを含めず、表示と行き先が違うリンクはブラウザに開くときも確認する、と足した。ブラウザの決まりは invariants §18 にまとめた。
- **費用**: WebView 1 つの目安は Windows (WebView2) で約 195 MB、macOS (WKWebView) で約 62 MB (spike §4-2 が過去の spike から引いた値)。ブラウザを開いたターミナルの数だけ増える。共通部品の取り出しを先に別タスクでやる手間も増えた (§3、§5.6)。
- **WebMCP の土台 (§5.14)**: 独立した WebView、ホストからのスクリプト実行、新しい文書のコミットでだけ増える `document_seq` と origin を用意した。WebMCP 自体 (#217) は別の Issue で、2026-12-06 の時点で Backlog にある。
- **その後の変更**: v0.9.1 (#264、spec なしのバグ修正) で、Windows でクリックしたページがキーボードを保つよう、host が App の新しい宣言を待ってからフォーカスを返す (`focus_settled`) ようにした。v0.10.0 (#270) で、Windows は背景の無いページを白の下地に置くようにした (`DefaultBackgroundColor` は view を作るときに 1 回だけ白にする)。どちらも別の仕組みという決定は変えていない。
- 文書ビューア自体の WebView の決定は [ADR 0016](0016-viewer-shares-one-os-webview.md)、リンクの確認の決定は [ADR 0019](0019-links-deny-by-default.md)。`Close` / `ViewStatus` に `#[serde(default)]` で `slot` を足した育て方は [ADR 0025](0025-protocols-grow-additively.md)。

## References

- 設計書 [`2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) (§1、§3、§4、§4.1、§5.1、§5.6、§5.7、§5.14、§8)
- spike [`2026-11-13-in-app-web-browser-spike.md`](../superpowers/spikes/2026-11-13-in-app-web-browser-spike.md) (§3.3、§4)
- `.agents/rules/invariants.md` §7、§8、§14、§18
- `docs/history.md` の v0.6.0 (#169)、v0.9.1 (#264)、v0.10.0 (#270)
