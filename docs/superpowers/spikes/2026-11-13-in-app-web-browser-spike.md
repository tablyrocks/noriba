# Spike: ビューアのウェブブラウザ化 (Google ログイン / WebMCP)

- **Date**: 2026-11-13 (Windows は win ロール、macOS は mac ロールが同日に実施)
- **Related Issue**: #169 (Viewer: in-app web browser for local server preview and web browsing)
- **Branch**: `spike/issue-169-webview-browser` (`main` の `5e0d9b27` から。コードは merge しない)。コミットは `0f312369` (Windows)、`a9ea5538` / `aa1f363c` (macOS)
- **Status**: Completed (Feasible)

## Executive Summary

- **(a) Google ログインは両 OS とも、何も対策しない状態で通った。** noriba と同じ組み込み方 (Windows: `webview2-com` + DirectComposition の visual hosting、macOS: `objc2-web-kit` の WKWebView) で、ブラウザの名乗り (User-Agent) は標準のまま、`disallowed_useragent` も「安全でない可能性があるブラウザ」も出なかった。洋一郎さん本人がログインし、Docs の編集、コピー＆ペースト、共有ダイアログ、日本語入力を確かめた。ログイン状態は、試作を開き直しても残った (Windows 1 回、macOS 3 回)。
- **(b) WebMCP は、ページを読む前に差し込む「窓口」スクリプトで両 OS とも動いた。** ツールの一覧、呼び出し、非同期のツール、存在しないツールのエラーが、同じ JS、同じコマンドのまま両 OS で同じ結果になった。**本物の WebMCP は WebView2 (Edge 157) にだけある**。標準ではなく、`--enable-experimental-web-platform-features --enable-features=WebMCP,WebMCPTesting` を付けると `document.modelContext` が現れ、`getTools()` / `executeTool(tool, input)` がホスト側のスクリプトから使えた。WebKit 22625 (macOS 27.0.1) には無く、有効にする手段も無い。
- **設計に持ち込むこと** (§4): 文書ビューアとは別の WebView と保存先、noriba への通信口を Web ページに見せないこと、macOS のコピー／ペーストのメニュー経路、Docs の「サポート終了」バナー (macOS の標準の名乗り)、ダイアログ／アップロード／ダウンロードの扱い、WebMCP の窓口をページから守る仕組み。

## 1. Hypothesis & Objective

#169 の 3 つの使い方 (① localhost の開発サーバー、② Google Docs / Slides などのクラウドサービス、③ WebMCP 対応ページをターミナルの AI エージェントに扱わせる) のうち、②と③は実現できるかどうか自体が分からなかった。

- **(a)** Google は埋め込みブラウザからのログインを止めることで知られる (`403 disallowed_useragent`)。noriba の WebView2 / WKWebView で Google にログインし、Docs を編集できるか。止められたら、どの対策で通るか。ログイン状態は再起動後も残るか。
- **(b)** ページが WebMCP (`navigator.modelContext` / `document.modelContext`) に登録したツールを、noriba のホスト側から一覧にして呼び出し、結果を受け取れるか。ページはそれを WebMCP と同じ API で使えるか。

## 2. Experiment & Methodology

`wry` などのライブラリは使わず、**noriba の今のビューアの WebView を、spike のときだけブラウザとして動かした** (洋一郎さんの指示: できるだけ noriba と同じ条件で)。作り方、表示のしかた、設定、キーとフォーカスの扱いは本番のまま。

**有効にする方法**
- `NORIBA_SPIKE_BROWSER=1` と `NORIBA_SPIKE_DIR` で有効になる。
- 起動は `NORIBA_NO_SINGLE_INSTANCE=1` を付ける。`NORIBA_SPIKE_CONFIG_DIR` で設定フォルダを分けたので、ふだん使いの noriba とは別の設定で動く。

**本番から変えたところ**
- 保存先: Windows は `$NORIBA_SPIKE_DIR/webview2`。macOS は `WKWebsiteDataStore dataStoreForIdentifier:` (固定の UUID) を使った。
- 開くページ: 殻 (`index.html`) の代わりに `NORIBA_SPIKE_URL` を開き、`page_ready` を立てた。ページへの `PageSync` の送信 (`window.noriba.*`) は止めた。
- 移動: どこへでも移動できるようにして、移動先をログに残した。
- ポップアップ: Windows は WebView2 の標準の窓に任せ、macOS は同じ WKWebView で開いた。
- 通信口: ページからのメッセージは App に渡さずに捨てた (ただし macOS は通信口を登録したまま。§3.3)。
- WebView2 だけ: 既定のダイアログを有効にした。
- 調整用の環境変数: `NORIBA_SPIKE_UA` (名乗りの上書き)、`NORIBA_SPIKE_ARGS` (WebView2 の起動引数)、`NORIBA_SPIKE_POLYFILL=0` (窓口を差し込まない)。

**WebMCP の窓口**
- ページを読む前に、窓口スクリプトを差し込んだ。差し込み方は Windows が `AddScriptToExecuteOnDocumentCreated`、macOS が document start の `WKUserScript`。
- 窓口は `registerTool` / `unregisterTool` / `provideContext` / `clearContext` を `navigator.modelContext` と `document.modelContext` に置く。エンジンが本物を持っていれば上書きしない。
- ホストからは `window.__noribaSpikeWebMcp` (`list` / `call` / `result`) を使って操作する。

**操作の経路**
- `$NORIBA_SPIKE_DIR/cmd.txt` を 300 ms ごとに見て、書き換えるたびに 1 コマンドを UI スレッドで実行した。コマンドは `go <url>` / `js <expr>` / `tools` / `call <name> <json>` / `result <id>`。
- 結果は `out.txt` に追記した。実行は Windows が `ExecuteScript`、macOS が `evaluateJavaScript`。

**試験用のページ**
- `127.0.0.1:8169` に置いた。`add({a,b})` と、500 ms 待ってページを書き換える `set_note({text})` を登録する。

**環境**

| OS | エンジン |
|---|---|
| Windows 11 Pro 26300 | WebView2 Runtime (Edge 157) |
| macOS 27.0.1 (26A434) | WebKit 22625.1.29.11.28 (Safari 27.0.1) |

## 3. Findings & Raw Evidence

### 3.1 (a) Google ログインと Docs

| 項目 | Windows (WebView2) | macOS (WKWebView) |
|---|---|---|
| 標準の名乗り | `... Chrome/157.0.0.0 Safari/537.36 Edg/157.0.0.0` | `... AppleWebKit/605.1.15 (KHTML, like Gecko)` (`Version/... Safari/...` が付かない) |
| 標準の名乗りでのログイン | ✅ | ✅ |
| Docs を開いて入力 | ✅ | ✅ |
| コピー＆ペースト | ✅ (そのままで動いた) | ⚠️ 最初は Cmd+C / Cmd+V が効かなかった → `aa1f363c` で ✅ (§3.3) |
| 共有ダイアログ | ✅ | ✅ (問題の報告なし) |
| 日本語入力 | 問題の報告なし | 問題の報告なし |
| 開き直したあとのログイン状態 | ✅ 残った (1 回) | ✅ 残った (3 回。名乗りを変えたあとも) |
| ポップアップ | 0 回 (ログインも同じ WebView の中で進んだ) | 1 回 (アカウントへのリンク、`target=_blank`)。同じ WKWebView に開いた |
| その他 | — | 標準の名乗りだと Docs の上に「このブラウザバージョンのサポートは終了しました…」のバナーが出る。Safari の名乗り (`... Version/27.0 Safari/605.1.15`) にすると消えた (ページ本文の検索で確認) |

- Windows でログイン中に通った移動先: `accounts.google.com/v3/signin/identifier`、`.../speedbump/passkeyenrollment`、`CheckCookie`、各ドメインの `SetSID` / `SetOSID`、`myaccount.google.com/verification/selfie/precollection`、`docs.google.com/document/u/0/create` など。
- ログイン状態が残ったかどうかは、`docs.google.com/document/u/0/` を開いたときに `accounts.google.com/ServiceLogin` へ移されず、title が「Google ドキュメント」になることで判定した。

### 3.2 (b) WebMCP

**窓口を差し込む方式** (両 OS で同じ結果)

```
[tools] [{"name":"add",...},{"name":"set_note",...}]
[call #1 add] 1          -> [result 1] {"ok":{"content":[{"type":"text","text":"42"}]}}
[call #2 set_note] 2     -> [result 2] {"ok":{"content":[{"type":"text","text":"note set"}]}}
[call #3 nope] 3         -> [result 3] {"error":"no such tool: nope"}
page: #note = "hello from the terminal", #count = 1
```

**本物の WebMCP** (`NORIBA_SPIKE_POLYFILL=0`)

| | Windows (Edge 157) | macOS (WebKit 22625) |
|---|---|---|
| 標準 | `navigator` / `document` とも無し | 無し |
| 実験フラグ付き | `document.modelContext` だけ現れる (`navigator` には無い)。`[object ModelContext]` で、`getTools` / `executeTool` / `registerTool` と、`ontoolchange` / `ontoolactivated` / `ontoolcancel` を持つ | 有効にする手段が無い |

- `getTools()` は `RegisteredTool` の配列を返す。中身は `name` / `title` / `description` / `inputSchema` / `origin` (`http://127.0.0.1:8169`) / `window` で、`window` があるため、そのままでは JSON にできない。
- `executeTool(registeredTool, {a:2,b:40})` は文字列 `'{"content":[{"type":"text","text":"42"}]}'` を返した。名前の文字列や JSON 文字列を渡すと TypeError になる。
- `set_note` も本物の経路で動き、ページが書き換わった。
- 最初の `getTools()` が一度だけ解決しないように見えた。二度目からは解決したので、原因は追っていない。

### 3.3 設計に効く発見

1. **macOS のコピー／ペースト**: noriba の Edit メニューの Copy / Paste は noriba 自身のコマンドで、Cmd+C / Cmd+V の key equivalent を持つ。そのため AppKit は WKWebView に `copy:` / `paste:` を送らない。今のビューアでは殻の JS がキーを処理しているから困らないが、Web ページは自分では処理しない。spike の `aa1f363c` では、ページがフォーカスを持つときに `copy:` / `paste:` を first responder に送り、メニューの項目を有効のままにした。Cut / Undo / Redo のメニュー項目は無く、試していない。
2. **ページから見える通信口**: macOS の spike では `noriba` の script message handler を登録したままだった。そのため Web ページから `window.webkit.messageHandlers.noriba` が見える (`typeof` = `object`)。Windows も `chrome.webview.postMessage` は常にページから使える。spike では届いたメッセージをホストが捨てたが、本番ではブラウザの WebView に通信口を作らない (Windows は `WebMessageReceived` を登録しない) べき。
3. **保存先の場所 (macOS)**: `dataStoreForIdentifier:` の保存先は `~/Library/WebKit/noriba/WebsiteDataStore/<UUID>` で、プロセス名と UUID で決まる。設定フォルダの上書きでは分けられない。Windows はフォルダを自由に指定できる (`CreateCoreWebView2EnvironmentWithOptions` の data dir)。
4. **未実装のブラウザ機能**: macOS は `WKUIDelegate` のダイアログ (alert / confirm / prompt) とファイル選択のパネルが無く、何も起きない。Windows はダウンロードを今のビューアのまま取り消している。どちらも、今回の操作では必要にならなかった。
5. **ビューアの表示の条件**: ビューアの場所は `noriba-cli view open <file>` のあとにしか出ない。spike では README を開いて代用した。本番では「URL を開く」が直接ビューアを出す経路になる。
6. **WebMCP の窓口の守り**: spike の `window.__noribaSpikeWebMcp` はページのスクリプトからも呼べる (中身はそのページ自身のツールなので、害は小さい)。WebView2 の `ExecuteScript` には isolated world が無く、ホストのスクリプトとページのスクリプトは同じ世界で動く。WKWebView には `WKContentWorld` がある。

## 4. Architecture Recommendation

1. **② (Google Docs 等) は #169 の範囲に入れてよい。** 名乗りの対策もポップアップの窓もいらずにログインできた。ただし macOS では、Docs の「サポート終了」バナーを消すために、**名乗りに `Version/<n> Safari/605.1.15` を足す**のがよい。足す値は、その Mac の Safari のバージョンから作る。Windows は標準の名乗りのままでよい。Google の方針は変わりうるので、spec には「ログインが止められたときの見え方と逃げ道 (OS のブラウザで開く)」も書く。
2. **ブラウザの WebView は文書ビューアの WebView と分ける。** 理由は次の 3 つ。
   - 通信口 (クリップボード、`open_url`、`noriba-cli` への返事) と、`https://noriba.viewer/*` の資源を Web ページから切り離すため。
   - ログイン状態を残す保存先 (Windows: 別の data dir、macOS: `dataStoreForIdentifier:`) を、今の使い捨ての保存先 (macOS は `nonPersistentDataStore`) と混ぜないため。
   - spike のように 1 つの WebView を切り替えると、ターミナルを切り替えるたびにページの状態が失われるため。
   - 費用 (Windows で 1 つ約 195 MB、macOS で約 62 MB。過去の spike) とターミナルごとに持つかどうかは、spec で決める。
3. **ブラウザの WebView には noriba への通信口を作らない。** WebMCP の橋渡しには、ホストのスクリプト実行 (`ExecuteScript` / `evaluateJavaScript`) を使う。ページからホストに知らせる必要が出たら、Windows は送り元の確認付きの通信口、macOS は `WKContentWorld` を分けた通信口を作る。
4. **macOS のメニュー経路**: ブラウザのページがフォーカスを持つ間は、Copy / Paste (と Cut / Select All / Undo / Redo) を first responder に送る。Windows は今の `AcceleratorKeyPressed` の振り分けで足りた。
5. **③ WebMCP は別の Issue にして、窓口を 2 段構えにする。**
   - WebView2 は、本物 (実験フラグ付き、`document.modelContext.getTools` / `executeTool`) を使える。
   - WKWebView は差し込む窓口しか無い。
   - 規格の入口の名前 (`navigator` / `document`) はまだ動いているので、両方に置く窓口が安全。
   - 実験フラグは WebView2 の環境 (data dir) ごとに決まるので、ブラウザの WebView にだけ付けられる。
   - ログイン済みのサービスを AI が操作することになるので、サイトごとの許可と、呼び出しの確認を spec で決める。
6. **spec に入れる未決事項**: ダウンロード (保存先と確認)、alert / confirm / prompt とファイル選択 (macOS の `WKUIDelegate`)、`target=_blank` と `window.open` (同じ WebView か、新しいタブ的な扱いか)、権限の要求 (カメラ、位置)、TLS の証明書エラー、Basic 認証。

## 5. Clean Up

- spike のコードは `spike/issue-169-webview-browser` に残し、merge しない。
- **ログイン済みの保存先が残っている。** 洋一郎さんの Google のログイン状態が入っている。spec で再確認に使うかどうかを決めたうえで消す。
  - Windows: win のスクラッチパッド `spike169/webview2`
  - macOS: `~/Library/WebKit/noriba/WebsiteDataStore/6e0a1b69-0169-4c1d-9a57-5b1ce0169a01`
- 試作の noriba と試験用のサーバーは、両 OS とも止めた。
