# 設計仕様書: ビューアのウェブブラウザ (localhost の確認とクラウドサービスの表示)

- **Issue**: [#169: Viewer: in-app web browser for local server preview and web browsing](https://github.com/tablyrocks/noriba/issues/169)
- **ステータス**: ドラフト（レビュー中）。セキュリティレビュー (2026-11-13、再レビューを含む) の指摘を反映済み
- **日付**: 2026-11-13
- **作成者**: Claude (Opus) & 洋一郎さん
- **対象エリア**: `area:viewer`, `area:ui`
- **ブランチ**: `feature/issue-169-in-app-web-browser`
- **Spike**: [`../spikes/2026-11-13-in-app-web-browser-spike.md`](../spikes/2026-11-13-in-app-web-browser-spike.md)

---

## 1. 背景と課題

noriba のビューアは、ローカルのファイル (Markdown / PDF / 画像 / Mermaid / ソースコード) しか開けない。http / https のリンクは、ターミナルからは確認の画面のあとで OS のブラウザへ、Markdown からは確認なしで OS のブラウザへ出ていく。ブラウザの窓に切り替えると、ターミナルの隣で見ながら作業するという noriba の強みが途切れる。

洋一郎さんが挙げた使い方は次の 3 つ。

1. **手元の開発サーバーの確認**: `http://localhost:3000` などで動かしているアプリを、ターミナルの隣で見ながら直す。
2. **クラウドサービスの表示**: Google Docs / Slides などをブラウザで表示しながら、ターミナルの AI エージェントに修正を指示する。
3. **WebMCP**: WebMCP に対応したページのツールを、ターミナルの AI エージェントに扱わせる。

2026-11-13 の spike で、次のことを確かめた。

- noriba と同じ WebView の組み込み方で、両 OS とも Google にそのままログインでき、Docs の編集もできた。
- WebMCP は、窓口を差し込む方式なら両 OS で動いた。本物の WebMCP は WebView2 にだけある (実験フラグ付き)。

この spec は 1 と 2 を対象にする。3 は別の Issue にするが、その土台になる作りにしておく (§2.2、§5.14)。

このブラウザは、**ログイン済みのクラウドサービスを扱う場所**になる。そのため、文書ビューアよりも強い守りが要る。ここで守る相手は次の 3 つ。

- 悪意のあるウェブページ。
- 表示と行き先が違うリンク (信用できないプログラムの出力、Markdown、PDF)。
- 同じユーザーで動くほかのプロセス (プロンプトインジェクションを受けた AI エージェントを含む)。

## 2. ゴールと非ゴール

### 2.1 ゴール

1. **URL を開く**: `noriba-cli view open <URL>` で、そのターミナルのビューアの場所に http / https のページを開く。
2. **ファイルとウェブを同時に持つ**: 1 つのターミナルが、ファイルの枠とウェブの枠の 2 つを持てる。
   - 新しく開いたほうが前に出る。
   - ヘッダーの切り替え (📄 / 🌐) で、どちらを見るか選ぶ。
3. **ターミナルごとの WebView**: ブラウザを開いたターミナルごとに WebView を 1 つ持つ。
   - ターミナルを切り替えると隠すだけで、ページの状態は残る。
   - ターミナルを閉じたら片付ける。
4. **ログイン状態を残す**: 全部のブラウザで 1 つの保存先を共有し、noriba を起動し直してもログイン状態が残る。
   - 文書ビューアとは、保存先も WebView も分ける。
   - デバッグビルドとも分ける (§5.7)。
5. **ヘッダー**: 戻る／進む、再読み込み (読み込み中は止める)、URL の表示、OS のブラウザで開く、閉じる。
   - URL は表示だけで、編集はできない。
   - 本当のドメインを省略せずに目立たせ、https かどうかがわかるようにする (§5.4)。
   - クリックすると URL をコピーする。
   - ブラウザ専用のキー操作は作らない (§5.5)。
6. **リンクの行き先**: ターミナルの URL リンクと Markdown / PDF の http(s) リンクは、noriba のブラウザで開く。
   - 表示と行き先が同じリンクは、確認なしで開く。違うリンクは、行き先のホスト名を見せる確認を出してから開く (§5.3)。
   - Ctrl (Cmd) + Shift + クリックでは、OS のブラウザで開く (確認あり)。
   - 設定 `[browser] open_links_in = "noriba" | "system"` で、OS のブラウザを基本にも戻せる。
   - これで、Markdown のリンクが確認なしで外へ出る今の食い違い (invariants §14) も直る。
7. **ブラウザの機能**: §5.8 の表のとおり、使い方の 1 と 2 に要るものは使えるようにし、要らないものは安全側に倒す。
8. **起動し直したときの復元**: ターミナルごとに、今の URL (クエリとフラグメントを除く) と、前に出ていた枠を戻す。WebView は、そのターミナルを表示したときに作る。

### 2.2 非ゴール

- **WebMCP の橋渡し**: 別の Issue で扱う。この spec では、次の土台だけ用意する (§5.14)。
  - ブラウザの WebView を、文書ビューアと分けた独立の仕組みにすること。
  - ホストからスクリプトを実行する経路を持つこと。
  - ページの移動ごとに増える番号と、ページの origin を持つこと。
- 編集できる URL 欄、ブックマーク、履歴の画面。
- 1 つのターミナルの中で複数のページを持つ「タブ」。本物のポップアップの窓 (§5.13 の既知の制限)。
- ブラウザ専用のキー操作。足すときは、決まり (invariants §4) どおり `Ctrl+Shift+○` / `⌘○` から選ぶ。
- 拡張機能、リリース版での DevTools。
- カメラ・マイク・位置情報・通知などの許可、Basic 認証とクライアント証明書、証明書のエラーを越えて進むこと。
- リモート端末の表示へのブラウザの中身の配信 (送るのはターミナルの画面だけ)。
- ウェブページの中の検索 (`view find`)、見出し (`view outline`)、行への移動 (`view goto`)。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 評価 |
|---|---|---|
| 1. 今のビューアに足す | `ViewerState` にウェブの枠を足し、`ViewerHost` が文書とブラウザの WebView をまとめて持つ | 今の仕組みを使い回せるが、信用度の違う 2 種類のページが同じ管理部分に混ざる。殻のページ前提の処理 (`page_ready`、`PageSync`、資源の配信) が、うっかりブラウザに効く危険がある |
| **2. ブラウザを別の仕組みにする (採用)** | OS に依存しない `BrowserHub` と、OS ごとの `platform/{windows,macos}/browser/` を新しく作る。通信口と資源の配信は最初から持たない。共通の部品だけを今のビューアから取り出して共有する | 安全の境目がコードの境目と一致する。invariants §7 / §8 を崩さない。最初の作業 (共通部品の取り出し) は増える |
| 3. 1 つの WebView で殻とウェブを行き来する | ターミナルごとの WebView の中で、殻とウェブページを移動して切り替える | 不採用。spike で、通信口と資源の配信がウェブページから届くことがわかった |

**決定事項** (2026-11-13 のブレインストーミングとセキュリティレビュー)

| # | 決めたこと |
|---|---|
| D1 | 対象は使い方の 1 と 2。WebMCP は別の Issue |
| D2 | WebView はブラウザを開いたターミナルごとに 1 つ。切り替えは隠すだけ |
| D3 | ファイルの枠とウェブの枠を両方持つ。新しく開いたほうが前に出る。ヘッダーで切り替える |
| D4 | リンクは noriba のブラウザを基本にする。Ctrl+Shift+クリックで OS のブラウザ (確認あり)。設定で戻せる |
| D5 | URL は表示だけ。編集できる欄は必要になったら足す |
| D6 | ブラウザの機能は §5.8 の表のとおり |
| D7 | 起動し直したら、URL と前に出ていた枠を戻す。WebView は表示したときに作る |
| D8 | リモート端末の表示には、ブラウザの中身を送らない。ページのタイトルと URL も、noriba のほかの表示には出さない (§5.12) |
| D9 | 作り方は案 2 (別の仕組み) |
| D10 | 表示と行き先が違うリンクは、ホスト名を見せる確認を出してから noriba のブラウザに開く。表示と行き先が同じリンクは確認なし (セキュリティレビュー C1)。loopback を特別に確認なしにはしない。表示を偽って `127.0.0.1` の手元のサービスを叩くリンクを防ぐため (再レビュー N2)。手元の開発サーバーの URL は、ターミナルに URL の文字として出るので、確認なしで開ける |
| D11 | ブラウザ専用のキー操作は作らない。ヘッダーのボタンだけにする (レビュー I8) |
| D12 | 実行できる種類のファイルだけ、ダウンロードの前に「保存する／捨てる」を聞く (レビュー I5) |
| D13 | ポップアップで認証する仕組み (opener を使うもの) が動かないことは、既知の制限として書く (レビュー M4) |
| D14 | 行き先のホストに国際化ドメイン (`xn--` のラベル) が含まれるときは、リンクの出どころ (ターミナルの URL の文字、OSC 8、Markdown、PDF) と、表示と行き先が同じかに関係なく、いつも確認を出す。見た目の似た文字 (キリル文字、`∕` など) で作った URL は、表示の文字を正規化すると行き先と「同じ」になり、確認が出ないため (Task 6 のコード品質レビュー N1、2026-11-13 洋一郎さんが採用) |

## 4. セキュリティ影響度判定

**Security Review: Required** (Areas: WebView2 / WKWebView で外部のウェブページを開くこと、IPC の新しい要求、ターミナル・Markdown・PDF のリンク、ログイン情報の保存先、ダウンロードとアップロード、ダイアログ、フォーカス)

2026-11-13 にセキュリティレビューを行い、その指摘 (C1、I1〜I8、M1〜M6) をこの spec に反映した。Gate 2 のレビューには、次の監査の基準を渡す。

| 確認すること | 監査の基準 |
|---|---|
| ページから noriba への通信口 | ブラウザの WebView には通信口を作らない。Windows は `WebMessageReceived` を登録せず、`SetAreHostObjectsAllowed(false)` にする。macOS は script message handler を登録しない。ページの `chrome.webview` / `webkit.messageHandlers` から noriba には何も届かないことをテストで確かめる |
| 文書ビューアの資源 | ブラウザの WebView は別の環境・別の保存先で作り、`https://noriba.viewer/*` の資源ハンドラーも `noriba-viewer://` のスキームハンドラーも持たない。文書ビューアの資源にウェブページから届かないことをテストで確かめる |
| 移動できる URL | 一番外側の移動 (リダイレクトを含む) は `http` / `https` / `about:blank` だけ (一番外側の `blob:` / `data:` も取り消す)。iframe の移動は、これに `about:srcdoc` / `blob:` / `data:` を足したものだけ (`blob:` の origin の制限はエンジンが守る)。それ以外 (`file:`、`javascript:`、独自スキーム、`edge://` などのブラウザ内部のページ) は取り消す。`target=_blank` / `window.open` の URL も、開く前に同じ確認をする |
| OS のアプリの呼び出し | ページから OS のアプリ (`mailto:`、`ms-...:`、`search-ms:` など) を呼ぶことは、どの経路でも許さない。Windows は `LaunchingExternalUriScheme` を必ず取り消す。macOS は外部スキームへの移動を取り消す |
| 開く URL の確認 | 入り口 (CLI、IPC、ターミナル、Markdown、PDF、復元) は全部、`noriba-viewer` の 1 つの WHATWG パーサー (`WebUrl::parse`) を通す。クリックされたリンクの `validate_link_url` は、`WebUrl::parse` にホスト名の長さの上限を足したものにする (パーサーは 1 つ、関門は 2 つ)。http / https だけ、パースしたあとで userinfo が無いこと、2,048 文字まで、制御文字と bidi 文字なし。ホストは IDNA で正規化し、数字だけのホスト (`0x7f.1` など) と末尾の点も正規化してから判断する |
| リンクの確認 (§14) | 表示と行き先が違うリンク (OSC 8、Markdown、PDF、表示の文字が無いリンク) は、行き先が loopback でも、noriba のブラウザに開く前に、行き先のホスト名を見せる確認を出す。Markdown / PDF のリンクは、出どころと表示の文字をページから受け取り (§5.1)、受け取れないときは「違う」として扱う。OS のブラウザへ出すときは、今までどおり `OpenExternal` の確認を通す |
| フォーカス | ページにキーボードのフォーカスが移るのは、ユーザーのクリックか、noriba のフォーカス切り替えの操作のときだけ。`OpenUrl`、ページの移動、ページのスクリプトではフォーカスを動かさない。仕組みは「ユーザーの操作」の一回限りの印で、ページへ渡したマウスの押し下げか、フォーカス切り替えの操作が立て、次の `GotFocus` が消費する。印の無い `GotFocus` はターミナルに返す。テストで確かめる |
| ダイアログ | alert / confirm / prompt は、表示中で前に出ているウェブの枠 (そのターミナルが選ばれていて、ウェブの枠が前で、窓が最小化されていない) のものだけを出す。隠れているページのものは自動で閉じる (alert は OK、confirm は false、prompt は null、beforeunload は離れる)。題名にはページの登録可能ドメインを省略せずに出す (「google.com says」。長すぎるときは「This page says」と、本文にホストを折り返して出す。オリジンのないフレームは「An embedded page on <トップのドメイン> says」)。同じページが 10 秒の間に 3 回目を出したら、ダイアログに「このページのダイアログを止める」の選択を足す。止めたら、次に新しいドキュメントがコミットされるまで、そのダイアログを出した文書について自動で閉じる。ダイアログは表示直後と、上のモーダルが閉じて前に出たときに、答えのボタンを一定時間無視する。WebView を閉じる前に、待っているダイアログを終わらせる |
| 右クリックのメニュー・ドラッグ | 右クリックのメニューは、カット・コピー・貼り付け・すべて選択・リンクのコピー・画像のコピー・戻る・進む・再読み込みだけに絞る (「名前を付けて保存」「印刷」「新しい窓で開く」「検証」などは出さない)。ファイルをページへドラッグして渡すことはできない |
| URL の表示 | 本当のドメイン (eTLD+1、Public Suffix List の private の節も含めて決める。IP アドレス、`localhost`、1 語だけのホストはホスト全体) は省略しない。ホストは左から、パスは右から省略する。ASCII 以外のホストは punycode で出す。bidi 文字は取り除く。鍵の印は、証明書のエラーが無い https のときだけ |
| ログイン情報の保存先 | リリースビルドは Windows が `%LOCALAPPDATA%\noriba\browser`、macOS が固定 UUID の `dataStoreForIdentifier:`。デバッグビルドは別のフォルダと別の UUID を使う (DevTools が有効なビルドで、ふだんのログイン状態に触れないため)。設定画面の「ブラウザのデータを消す」で全部消せる。テストは一時フォルダを使い、macOS は `removeDataStoreForIdentifier` で消す |
| ダウンロード | OS の「ダウンロード」フォルダの中にだけ保存し、自動では開かない。ファイル名から、パスの区切り、先頭の点、末尾の点と空白、制御文字、bidi 文字を取り除き、Windows の予約名 (`CON`、`NUL` など) を避ける。重複したら番号を足す。Windows は Mark-of-the-Web と SmartScreen を残し、macOS は quarantine の属性を付ける。実行できる種類 (整えたあとの拡張子を、大文字小文字を区別せずに、コードの定数の一覧と比べる) は、保存する前に確かめる。「フォルダを開く」は、そのファイルを選んだ状態でフォルダを開くだけで、ファイルを開かない |
| アップロード | OS のファイル選択画面だけ。ページがパスを指定することはできない |
| 権限・証明書・認証 | 権限の要求は、種類を問わず全部断る (カメラ・マイク・位置情報・通知・クリップボードの読み取り・ファイルシステム・複数の自動ダウンロード・MIDI・ローカルフォント・窓の管理など)。macOS の WKWebView には複数の自動ダウンロードの権限が無いので、`browser::download_flood` がページごとに数える: ページの最初の 1 つは保存し、それ以降は表示中のページを 5 秒以内に押したものだけ。数え直すのは、noriba が始めた読み込み (開く、ヘッダーの Reload / Back / Forward) の文書と、押して始まった文書だけ。noriba が始めた読み込みの分は、その読み込み自身のダウンロードにしか使えない。ページが自分で読み直したとき、クラッシュのあとの自動の読み直し、消去のあとの読み直しでは数え直さない (消去のときにまだ途中だった noriba の読み込みは、送り直して、その分を残す)。画面共有も止める。証明書のエラーは止める (越えられない)。Basic / Digest / NTLM 認証とクライアント証明書はキャンセルする。SmartScreen (Windows) と詐欺サイトの警告 (macOS) は有効のまま |
| 秘密の情報 | `workspace.toml` には URL の origin とパスだけを保存する (クエリとフラグメントは保存しない)。ログには scheme と host だけを書く。`WebUrl` の `Debug` はクエリを伏せる |
| ほかの表示への漏れ | ページのタイトルと URL は、サイドバーの行、窓のタイトル、トレイ／メニューバー、OS の通知、リモート端末の一覧には出さない |
| リモート端末の表示 | ブラウザの中身は配信しない (送るのはターミナルのグリッドだけ。今と同じ) |
| IPC | 新しい要求も、今の IPC の決まり (current-user のみ、64 KB、5 秒) に従う。`OpenUrl` の `terminal` は、今の `Open` と同じく、存在するローカルのターミナルでなければ拒否する。呼び出し元のプロジェクトへの限定 (§17) は足さない。`NORIBA_TERMINAL_ID` は同じユーザーのプロセスなら誰でも名乗れるので、守りにならないため |
| WebView2 の版 | §5.7 の守りに要るインターフェースが、入っている WebView2 Runtime に 1 つでも無ければ、ブラウザを作らず「WebView2 Runtime を更新してください」と出す (守りを欠いたまま開かない) |

### 4.1 変わる決まり (invariants)

| 決まり | 変え方 |
|---|---|
| §14 External Confirmation Dialog | 「noriba の外に出るもの」に、noriba のブラウザは含まない、と書き足す。代わりに、表示と行き先が違うリンクは noriba のブラウザに開くときも確認を出す、を足す |
| §7 COM | 「COM は viewer host だけが初期化する」を、「viewer host と browser host が、同じ `ensure_com` を通して初期化する」に変える |
| §7 macOS の WKWebView の寿命 | 「作り直さずに使い回す」は文書ビューアだけの決まりとして範囲を絞る。ブラウザの寿命は §5.7 に従う |
| §7 Page Synchronization | 「`Window::open_url` は http / https だけ」はそのまま。ブラウザは `open_url` を使わない |
| §8 Page Focus | 「ページはフォーカスを取らない」は文書ビューアだけの決まりとして範囲を絞る。ブラウザは上のフォーカスの基準に従う |
| §4 Shortcut Scheme | 変えない (D11) |

新しく「## 18. In-app Browser (#169)」の節を足し、この §4 の基準を決まりとして書く。

## 5. 詳細設計

### 5.1 crate ごとの分担

| crate | 足すもの |
|---|---|
| `noriba-viewer` (OS に依存しない) | `web` モジュール: `WebUrl` (`parse`、表示用の分割 (§5.4)、保存用の `persisted()` (origin + パス)、ログ用の `redacted()`)。`IpcRequest::OpenUrl { terminal, url }` (op `openurl`)。`Close` / `ViewStatus` に `#[serde(default)] slot: Option<Slot>` (`file` / `web`、無ければ前に出ているほう)。古い `noriba-cli` とも互換。`PageMessage::Link` に `#[serde(default)] text: Option<String>` と `source: Option<LinkSource>` (`markdown` / `pdf`) を足す。文書ビューアのページ (`viewer.js` / `pdf-view.js`) が、リンクの見えている文字を正規化して入れる。画像だけのリンクなど、見えている文字が無いものは `text: None`。どちらかが無いメッセージ (古いページ) は「違う」として扱う。依存は `url` (WHATWG パーサー、IDNA を含む) と `psl` (Public Suffix List) を足す。ライセンス (MIT / Apache-2.0) はプランで確かめる |
| `noriba-config` (OS に依存しない) | `settings.toml` の `[browser]` (`BrowserSettings { open_links_in: OpenLinksIn }`、既定は `noriba`。わからない値はその項目だけ既定に戻す)。`workspace.toml` のターミナルごとの `browser: Option<PersistedBrowser { url }>` と `front: PersistedFront` (`file` / `web`、既定 `file`) |
| `noriba-gui` (OS に依存しない部分) | `browser/` モジュール: `BrowserHub` (ターミナルごとの `BrowserState`)、`BrowserSurfaceSpec`、ブラウザへの命令 (`Back` / `Forward` / `Reload` / `Stop` / `CopyUrl` / `OpenExternal`)、OS からの知らせ (`BrowserEvent`)、`PaneFront` (ターミナルごとに `File` / `Web`)、リンクの行き先の判断 (`link_route`) |
| `noriba-gui` (OS ごと) | `platform/windows/browser/`、`platform/macos/browser/`。共通部品を今のビューアから取り出したもの (§5.6) |
| `noriba-gallery` | ヘッダーのブラウザ用の部品 (戻る／進む、再読み込み／止める、URL の表示、切り替え) と、そのギャラリー見本 |

### 5.2 状態のモデル (`noriba-gui/src/browser/`)

```rust
pub struct BrowserState {
    pub url: WebUrl,            // what the page shows now (updated on every navigation)
    pub title: String,          // shown only in the browser header (§5.12)
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub security: Security,     // Https / Http / Other
    pub notice: Option<BrowserNotice>, // blocked link, download saved, crashed, ...
    pub generation: u64,        // bumped on each OpenUrl; stale events are dropped
    pub document_seq: u64,      // bumped when a new document commits (§5.14)
}

pub struct BrowserHub {
    states: HashMap<TerminalId, BrowserState>,
    platform_error: Option<String>, // WebView2 runtime missing etc.
}

pub enum PaneFront { File, Web }
```

- 状態は `AppState.browser` に置き、`TerminalSpec` には置かない (`ViewerHub` と同じ決まり)。
- どちらの枠が前に出ているかは、`AppState` のターミナルごとの `PaneFront` で持つ。
  - ファイルを開くと `File` が、URL を開くと `Web` が前に出る。
  - 前に出ている枠を閉じたとき、もう一方の枠があればそれが前に出る。無ければビューアの場所が閉じる。
- OS からの知らせ (`BrowserEvent`): `Navigated { url, can_go_back, can_go_forward, security }`、`TitleChanged`、`LoadingChanged`、`Blocked { what }`、`DownloadSaved { file_name, folder }`、`DownloadConfirm { file_name }`、`Dialog { kind, domain, message }`、`Crashed`、`Focus(bool)`。
  - コールバックは知らせを積むだけで、UI スレッドを `WakeFn` / 窓のメッセージで起こす。
  - `generation` が古い知らせは捨てる。

### 5.3 開く経路とリンクの確認

1. **CLI**: `noriba-cli view open <arg>` は、`arg` が `http://` / `https://` で始まれば URL、それ以外は今までどおりファイルとして扱う。
   - URL は `WebUrl::parse` で確かめて、`IpcRequest::OpenUrl` を送る。`resolve::absolutize` は通さない。
   - `view close` / `view status` には `--web` / `--file` を足す。無ければ、前に出ているほうが対象になる。
   - `view status` は、ウェブなら `<origin><path> (Web, "<title>")` を返す。
   - `view goto` / `find` / `outline` は、ウェブが前に出ているときは「ウェブページには使えない」を返す。
   - `OpenUrl` はフォーカスを動かさない (§5.5)。
2. **リンクの行き先の判断** (`link_route`)
   - 入力は 4 つ: リンクの出どころ、表示と行き先が同じか、Shift の有無、`open_links_in`。
     - 出どころ: ターミナルが見つけた URL の文字 / OSC 8 / Markdown / PDF。
     - 表示と行き先が同じか: `WebUrl` で正規化したうえで比べる。
   - 行き先: `open_links_in = "noriba"` なら、普通のクリックは noriba のブラウザ、Shift 付きは OS のブラウザ。`"system"` なら逆になる。
   - 確認
     - **noriba のブラウザに開くとき**: 表示と行き先が違うリンクは、行き先のホスト名を大きく見せる確認を出す (行き先が loopback でも出す)。行き先のホストに `xn--` のラベルがあるときも、いつも確認を出す (D14)。それ以外で表示と行き先が同じリンクは確認なし。ターミナルが見つけた URL の文字は、いつも「同じ」。PDF のリンクと、見えている文字が無いリンクは、いつも「違う」として扱う。
     - **OS のブラウザに出すとき**: いつも `OpenExternal` の確認を出す (今と同じ)。
   - 確認の画面は、今の `OpenExternal` の作りを使い回し、行き先 (noriba のブラウザ / OS のブラウザ) を文言で分ける。
3. **ターミナルのリンク**: URL のリンクの Ctrl (Cmd) + クリックは、2 の判断で開く。
   - `validate_link_url` と、ホバー・プローブの決まり (§14) は今のまま。
   - リモート端末にリンクが無いのも今のまま。
4. **Markdown / PDF のリンク**: `PageMessage::Link` の http(s) は、`source` と `text` (§5.1) を使って、2 の判断で開く。
   - 今の「確認なしで `open_url`」の経路はやめる。
   - Markdown の href も `validate_link_url` を通す (今は userinfo を確かめていない)。
   - ファイルへの相対リンクは今のまま。
5. **ブラウザの中のリンク**: そのまま同じ WebView で移動する。
   - `target=_blank` と `window.open` も、URL を確かめてから同じ WebView で開く (新しい窓は作らない)。
   - 移動できるスキームは §4 のとおり。取り消したときは、ヘッダーの下の帯 (§5.4) に短く知らせる。

### 5.4 ヘッダー

ヘッダーは今の `ViewerHeaderView` (noriba が自分で描く widget tree) を、前に出ている枠に合わせて組み立てる。ウェブが前のときの並びは次のとおり。

```
[◀][▶][⟳] 🔒 …session.example.net/verify/…   [↗] [📄|🌐] [✕]
```

- **戻る／進む**: `can_go_back` / `can_go_forward` が偽なら無効の表示にする。
- **再読み込み**: 読み込み中は「止める」(四角の形) に変わる。✕ の形にすると、すぐ右の閉じるボタンと見分けにくいため (Task 9 で決定)。
- **URL の表示** (偽装を防ぐ)
  - 本当のドメイン (eTLD+1、Public Suffix List で決める。例: `accounts.google.com.verify-session.example.net` なら `example.net`) は、通常の色で描いて、**絶対に省略しない**。
    - private の節も使う (`x.github.io` は `x.github.io` 全体が本当のドメイン)。
    - IP アドレス、`localhost`、1 語だけのホストは、ホスト全体を本当のドメインとして扱う。
  - そのほかのサブドメイン、スキーム、パスは薄い色で描く。幅が足りなければ、サブドメインは左から、パスは右から省略する (`…session.example.net/verify/…`)。
  - ASCII 以外のホストは punycode (`xn--…`) で出す。bidi 文字は取り除く。
  - `https://` で証明書のエラーが無いときだけ、鍵の印を出す。`http://` は「Not secure」と分かる印にする (localhost も同じ。事実を出す)。
  - クリックで URL 全体をコピーし、URL の欄を一瞬だけ強調する (「Copied」の文字は出さない。下の「知らせ」を参照)。
- **📄 / 🌐**: 両方の枠があるときだけ出す切り替え。ファイルのヘッダーと同じ位置 (閉じるボタンのすぐ左) に置くので、↗ はその左になる (Task 9 で決定)。ギャラリーとヘッダーでは、色付きの絵文字ではなく単色のアイコン (#158 の決まり) で描く。
- **↗**: OS のブラウザで開く (確認あり)。
- **✕**: 前に出ている枠を閉じる。
- **知らせ** (`BrowserNotice`): ヘッダーには出さず、**ヘッダーのすぐ下の帯** (知らせのある間だけ出る、高さ約 28 DIP、ビューアの幅いっぱい) に出す。帯の分だけページの表示が下がる。ヘッダーの URL の表示とボタンの並びは動かない (2026-11-13、Task 9 の見た目の確認で洋一郎さんが決定。ビューアの幅ではヘッダーに知らせを詰められないため)。
  - 帯の中身: 知らせの文字 (#213 の状態の表示と同じ色分け)、操作 (あれば)、閉じる ✕。
  - 「Saved <名前>」+「Show in folder」: 約 8 秒で消える。「Blocked a link to another app」: 約 5 秒で消える。✕ ですぐ消せる。
  - 「Page crashed」: 帯は出さず、本文の「Page crashed」と Reload のボタン (§5.10) だけにする。
  - 「Copied」: 文字は出さず、URL の欄を一瞬だけ強調する (ユーザー自身のクリックへの反応なので)。
  - リンクにマウスを乗せたときに行き先を出すステータスバーは、この Issue では作らない (別の Issue。macOS ではページからの通信口が要るため)。
  - ファイル名は、ダウンロードと同じく bidi 文字と制御文字を取り除いてから出す。
- ファイルが前のときのヘッダーは今のまま。ウェブの枠もあれば 📄 / 🌐 が加わる。

### 5.5 キー操作とフォーカス

- **ブラウザ専用のキー操作は作らない** (D11)。
  - ページにフォーカスがある間、noriba の和音 (`Ctrl+Shift+○` / `⌘○`) 以外のキーは、全部ページに渡す (Docs の `Ctrl+L` などがそのまま使える)。
  - noriba の和音は、今の振り分けでページから取り返す。Windows は `AcceleratorKeyPressed`、macOS は `page_owns_key` / `asks_router`。
  - Esc もページに渡す。ターミナルへ戻るのは、今のフォーカス切り替え (`Ctrl+Shift+E` / `⌘E`)。
- **フォーカスの基準**
  - ページにキーボードのフォーカスが移るのは、ユーザーがページをクリックしたときか、フォーカス切り替えの操作をしたときだけ。
  - `OpenUrl`、ページの移動、ページのスクリプト (`focus()` など) では、Win32 / AppKit のフォーカスを動かさない。
  - 「ユーザーの操作」の一回限りの印を持つ。ページへ渡したマウスの押し下げか、フォーカス切り替えの操作で立て、次の `GotFocus` で消費する。印の無い `GotFocus` はターミナルに返す。今の `on_got_focus` の判断に、この印を条件として加えて使う。
  - フォーカスの渡し方は文書ビューアと同じ決まりに従う: `viewer_focusable()` の間だけ渡す。ページにフォーカスがある間は、ターミナルのカーソルを中抜きにする。
- **macOS のメニュー経路** (spike の発見 1): ブラウザのページがフォーカスを持つ間は、Edit メニューのコピー・ペースト・カット・すべて選択・取り消し・やり直しを first responder (WKWebView) に送る。今の Edit メニューの項目は noriba 自身のコマンドで key equivalent を持つため、そのままでは WKWebView に届かない。

### 5.6 共通部品の取り出し

今のビューアから、ふるまいを変えずに取り出して、文書ビューアとブラウザで共有する。

| OS | 取り出すもの (移動先の目安) |
|---|---|
| Windows | `platform/windows/webview_common/`: DComp の visual へのつなぎ (`attach` の visual の部分)、位置と角丸のクリップ (`set_bounds`)、背景色、表示の切り替え、マウスの受け渡し (`input::send`)、キーの振り分け (`accelerator_decision`)、フォーカスの判断 (`on_got_focus`)、`ensure_com` |
| macOS | `platform/macos/webview_common/`: コンテナビューへの載せ方、キーの振り分け、フォーカスの通知、コピー／ペーストのメニュー経路 |

取り出しは、ブラウザを足す前の独立したタスクにして、今のビューアのテストが全部通ることを確かめる。

### 5.7 OS ごとの設計

**Windows (`platform/windows/browser/`)**

- 環境は 1 つだけ作る。
  - `CreateCoreWebView2EnvironmentWithOptions` を、最初にブラウザを開いたときに呼ぶ。
  - 保存先は、リリースビルドが `%LOCALAPPDATA%\noriba\browser`、デバッグビルドが `%LOCALAPPDATA%\noriba\browser-debug`。
  - 1 つの保存先には、いつも同じ環境のオプションで作る。WebView2 は、同じ保存先を違うオプションで開けない。将来 WebMCP で起動引数が要るときは、保存先ごと分けるかを、その Issue で決める (§5.14)。
- ブラウザを開いたターミナルごとに `CreateCoreWebView2CompositionController` で WebView を作り、同じ窓の DComp のルートの下に置く。表示するのは、前に出ているターミナルの 1 つだけ。
- **守りに要るインターフェース**: `LaunchingExternalUriScheme`、`ContextMenuRequested`、`FrameNavigationStarting`、`ScreenCaptureStarting`、`SaveAsUIShowing`、`ServerCertificateErrorDetected`、`ClientCertificateRequested`、`BasicAuthenticationRequested`、`PermissionRequested`、`DownloadStarting`、`ScriptDialogOpening`、`Profile2` (`ClearBrowsingDataAll`)。`cast` が 1 つでも失敗したら、その WebView を閉じて、ブラウザの本文に「WebView2 Runtime を更新してください」と出す。
- **設定**: すべて明示的に決める。
  - 右クリックのメニューは有効にして、`ContextMenuRequested` で §4 の項目だけに絞る。
  - DevTools はデバッグビルドだけ。`SetAreHostObjectsAllowed(false)`。
  - ブラウザの和音は無効にする (noriba が振り分ける)。ステータスバー、スワイプでの移動、ズームの操作も無効。
  - 自動入力とパスワードの保存は無効 (今のビューアと同じ)。`SetAllowExternalDrop(false)`。
  - `IsReputationCheckingRequired` (SmartScreen) は有効。
- **登録するイベント**
  - 移動
    - `NavigationStarting`: 一番外側の移動とリダイレクトのスキームを確かめる。
    - `FrameNavigationStarting`: iframe のスキームを確かめる。
    - `LaunchingExternalUriScheme`: 必ず取り消して、知らせる。
    - `NewWindowRequested`: ユーザーの操作 (`IsUserInitiated`) で、頼んだフレームがページ自身のオリジンのときだけ、URI を確かめてから同じ WebView で開く。それ以外は通知を出して断る。
  - 表示の更新
    - `SourceChanged` / `HistoryChanged`: URL、戻る／進むを更新する (`document_seq` は新しいドキュメントのコミットでだけ増える。§5.14)。
    - `DocumentTitleChanged`、`ContentLoading`、`NavigationCompleted`: タイトルと読み込み中の表示を更新する。
  - ダウンロード
    - `DownloadStarting`: 保存先を、ダウンロードフォルダの中の整えた名前にする。名前はサーバーのものをそのまま使わない。既定の表示は隠し、実行できる種類は確かめる (deferral を使う)。
    - `SaveAsUIShowing`: 取り消す。
  - 権限・認証
    - `PermissionRequested`: 種類を問わず断る。
    - `ScreenCaptureStarting`: 取り消す。
    - `ServerCertificateErrorDetected`: 止める。
    - `ClientCertificateRequested`、`BasicAuthenticationRequested`: キャンセルする。
  - `ScriptDialogOpening`: §4 のダイアログの基準で扱う。`SetAreDefaultScriptDialogsEnabled(false)` にして、deferral を使う。
  - そのほか: `CursorChanged`、`AcceleratorKeyPressed`、`GotFocus` / `LostFocus`、`ProcessFailed`。
  - 登録しないもの: `WebMessageReceived`、`WebResourceRequested`。
- ファイルのアップロードは WebView2 の標準のファイル選択画面を使う (visual hosting で出ることを、最初のタスクで確かめる)。
- 片付け: ターミナルを閉じたら、待っているダイアログとダウンロードの deferral を終わらせてから、その controller の `Close()` を呼ぶ。終了時は、今のビューアの `shutdown_viewers()` と同じ時点で全部閉じる (spike 2 の「`main` より先に COM を放す」決まり)。

**macOS (`platform/macos/browser/`)**

- ブラウザを開いたターミナルごとに WKWebView を作る。
- **設定** (`WKWebViewConfiguration`)
  - `websiteDataStore`: `dataStoreForIdentifier:` を全部のブラウザで共有する。macOS 14+ で、`LSMinimumSystemVersion` 14.0 と合う。
    - UUID は、リリースビルド用とデバッグビルド用の 2 つを新しく決める。spike の UUID は使わない。
    - この保存先は `~/Library/WebKit/<プロセス名>/` の下にでき、同じ名前のプロセス (`cargo run` の noriba と `.app`) は同じ場所を使う。だから UUID で分ける。
  - script message handler とスキームハンドラーは登録しない。
  - `allowsLinkPreview` は切る。`fraudulentWebsiteWarningEnabled` は有効。`inspectable` はデバッグビルドだけ。
- **名乗り**: 標準の名乗りに `Version/<Safari の版> Safari/605.1.15` を足す。版は、その Mac の Safari の `CFBundleShortVersionString` から作り、読めなければ足さない。Docs の「サポート終了」バナーを消すため (spike)。
- **`WKNavigationDelegate`**
  - `decidePolicyForNavigationAction`: 一番外側と iframe の両方のスキームを、§4 の基準で確かめる。外部スキームは取り消して知らせる。
  - `didReceiveAuthenticationChallenge`: サーバーの信頼は既定の扱い (証明書のエラーは止まる)。Basic / Digest / NTLM / クライアント証明書はキャンセルする。
  - ダウンロードになる応答は `WKDownload` に回す。WebContent が落ちたら知らせる。
- **`WKDownloadDelegate`**: `decideDestinationUsingResponse:suggestedFilename:` で、保存先を noriba が決める。
  - `suggestedFilename` を整える (パスの区切り、先頭の点、制御文字、bidi 文字を取り除く)。
  - 重複したら番号を足す。WKDownload は自動では付けない。
  - 実行できる種類は確かめる。
  - 保存したら `NSURLQuarantinePropertiesKey` で quarantine の属性を付ける。
- **`WKUIDelegate`**
  - `createWebViewWithConfiguration`: クリックで頼まれ、メインフレームかページ自身のオリジンのフレームのときだけ、URL を確かめてから同じ WKWebView で開き、`nil` を返す (`javaScriptCanOpenWindowsAutomatically` は切る)。
  - `runJavaScriptAlert` / `Confirm` / `TextInputPanel`: §4 のダイアログの基準で、noriba のシートを出す。
  - `runOpenPanel`: `NSOpenPanel`。
  - `requestMediaCapturePermission`: 断る。
- **右クリックのメニュー**: `willOpenMenu:withEvent:` (WKWebView のサブクラス) で、「新しいウインドウでリンクを開く」「リンク先のファイルをダウンロード」「イメージをダウンロード」などを取り除く。
- **状態の監視**: KVO で `URL` / `title` / `canGoBack` / `canGoForward` / `isLoading` / `hasOnlySecureContent` を見る。
- **片付け**: 今の文書ビューアは WKWebView を作り直さずに使い回している (壊してもメモリが戻らないため。spike)。ブラウザは、ターミナルを閉じたときに `removeFromSuperview` して放す。メモリの戻り方は最初のタスクで計測し、戻らないなら「閉じた WebView を、次のブラウザに使い回す (`about:blank` にしてから)」に切り替える。

**計測結果 (2026-11-13、Task 1)**

| 計測 | 結果 |
|---|---|
| Windows: 同じ環境のブラウザ WebView のメモリ (WebView2 157.0.4341.46、別々のサイト、`PrivateUsage` の合計、2 回) | 1 つ目 約 140 MB (ブラウザ本体 34 / ページ 25 / GPU 62 / そのほか 20)。2 つ目以降は 1 つあたり **+26〜30 MB** (ページのプロセス約 24 MB + ブラウザ本体の増分約 4.5 MB)。GPU とそのほかは増えない。違うサイトのページは別々のプロセスになる |
| Windows: visual hosting でのファイル選択画面 | **出る**。選んだファイルがページに渡る (洋一郎さんが確認) |
| Windows: `LaunchingExternalUriScheme` を登録しないときの標準の動き | `mailto:` は OS のアプリ選択画面が出る。`ms-settings:` は**確認なしで設定アプリが開く**。iframe の中の `ms-settings:` も**確認なしで開く**。→ §4 のとおり、必ず取り消す必要があることを確かめた |
| macOS: WKWebView を閉じたときのメモリ (macOS 27.0.1、WebKit 22625、M1 Pro、5 回) | 閉じて放すと、WebContent のプロセス (約 64 MB) は 5 秒以内に終わり、メモリが戻る。ハーネス自身は最初より約 10 MB 多いが、回数を重ねても増えない |
| macOS: `about:blank` にして使い回す場合 (5 回) | 同じプロセスが残り、`about:blank` にしても戻らない (53 → 139 MB と増えた。原因は未計測。back/forward cache の可能性) |

**結論**
- Windows: 案 B (ブラウザを開いたターミナルごとに WebView) のままでよい。5 つのターミナルで開いても、1 つ目のあとの増分は約 +110〜120 MB。
- Windows: ファイルのアップロードは、WebView2 の標準のファイル選択画面を使う。
- macOS: ブラウザの寿命は **A (ターミナルを閉じたら放す)**。WKWebView を本当に解放するため、delegate、KVO、ブロック、autorelease の参照を全部外す (残るとプロセスが終わらない)。macOS の計測のハーネスでは、autorelease pool の外で放したときにプロセスが残り、保存先の削除が「in use」で失敗した。

### 5.8 ブラウザの機能

| 機能 | 扱い |
|---|---|
| alert / confirm / prompt | 使える。表示中で前に出ているページのものだけ、noriba のダイアログ (Windows はモーダル窓、macOS はシート) で出す。題名にページのドメインを出す。隠れているページのものは自動で閉じる。続けて出すページは止められる |
| ファイルのアップロード | 使える (OS のファイル選択画面) |
| ダウンロード | 使える。OS の「ダウンロード」フォルダの中に、整えた名前で保存する。ヘッダーに「Saved <名前> (Show in folder)」を出す。自動では開かない。実行できる種類 (`.exe` `.msi` `.msix` `.bat` `.cmd` `.ps1` `.vbs` `.js` `.hta` `.lnk` `.scr` `.app` `.pkg` `.dmg` `.command` `.terminal` など) は、保存する前に「保存する／捨てる」を聞く |
| 右クリックのメニュー | カット・コピー・貼り付け・すべて選択・リンクのコピー・画像のコピー・戻る・進む・再読み込みだけ |
| ファイルをページへドラッグ | できない |
| 権限の要求 | 種類を問わず断る。画面共有も止める |
| 証明書のエラー | 止める (エラーのページ、越えられない) |
| Basic / Digest / NTLM 認証、クライアント証明書 | キャンセルする |
| `target=_blank` / `window.open` | URL を確かめてから、同じ WebView で開く |
| 許可していないスキームへの移動、OS のアプリの呼び出し | 取り消して、ヘッダーの下の帯に知らせる |
| ブラウザのデータを消す | 設定画面のボタン。Windows は、ブラウザの WebView があれば、その Profile の `ICoreWebView2Profile2::ClearBrowsingDataAll`。1 つも無ければ (環境を作る前なら) 保存先のフォルダを消す。macOS は `removeDataOfTypes:modifiedSince:completionHandler:` を `WKWebsiteDataStore.allWebsiteDataTypes` と `NSDate.distantPast` で呼ぶ |

### 5.9 起動し直したときの復元

- `workspace.toml` のターミナルごとに、`browser.url` (`WebUrl::persisted()` = origin + パス。クエリとフラグメントは保存しない) と `front` を保存する。履歴は保存しない。
- 起動時は `BrowserState` だけ作る。WebView は、そのターミナルが表示されて、ウェブの枠が前に出たときに作る (D7)。
- 保存してある URL も、開くときに `WebUrl::parse` で確かめ直す。

### 5.10 落ちたときと、WebView2 が無いとき

- ページのプロセスが落ちたら、1 回だけ読み込み直す。`CRASH_STABLE` (30 秒) の間にもう一度落ちたら、本文に「Page crashed」と再読み込みのボタンを出す (今の `viewer::crash` の判断を使う)。
- WebView2 のブラウザのプロセスが終わったら、そのブラウザの WebView を全部捨てる。次に開いたときに作り直す。
- WebView2 Runtime が無いときは、今のビューアと同じ本文の表示にする。

### 5.11 ファイルの大きさ

次のファイルには足さない: `app/viewer.rs` (759 行)、`widget_tree/build.rs` (663 行)、`platform/macos/viewer/mod.rs` (619 行)。

- ブラウザの App 側の処理は `app/browser.rs` に置く。
- ヘッダーの組み立ては `widget_tree/build/browser.rs` に置く。
- どのファイルも 1,000 行の目安 (#77) を超えないように、プランで置き場所を決める。

### 5.12 noriba のほかの表示

ページのタイトルと URL は、ブラウザのヘッダーにだけ出す。次のものには出さない。

- サイドバーの行
- 窓のタイトル
- トレイ／メニューバーのポップアップ
- OS の通知
- リモート端末の一覧と画面

ログには scheme と host だけを書く (`WebUrl::redacted()`)。今の `open_url` のログ (URL 全体を書いている) も同じ形に直す。

### 5.13 既知の制限

- **ポップアップで認証する仕組み**: `window.opener` を使うもの (ほかのサイトの「Google でログイン」のポップアップなど) は、ポップアップを同じ WebView で開くので動かないことがある。困ったら「OS のブラウザで開く」(↗) を使う。本物のポップアップの窓は、必要になったら別の Issue で足す。
- **印刷**: ページのスクリプトが `window.print()` を呼ぶと、OS の印刷の画面が出る。WebView2 にはそれを止めるイベントが無い。印刷するかはユーザーが画面で選ぶので、受け入れる。
- **一番外側の `blob:` / `data:`**: 一番外側の移動としては開けない (iframe の中は開ける)。
- **自己署名の証明書**: 手元の開発サーバーの、自己署名の https は開けない (証明書のエラーを越えられないため)。http で開くか、信頼された証明書を使う。
- **隠れているページ**: ターミナルを切り替えて隠れたページも、音、タイマー、CPU を使い続ける。表示の印は、最初の版では出さない。
- **ログイン情報**: 同じユーザーで動くほかのプロセス (ターミナルの中の AI エージェントを含む) は、保存先のファイルを読める。Windows は DPAPI で暗号化されているが、同じユーザーなら解ける。macOS はファイルのアクセス権だけで守られる。これは OS の一般のブラウザと同じ。
- **複数行の貼り付け**: ページからコピーして、隣のターミナルに貼る使い方が増える。bracketed paste が無効のときの複数行の貼り付けの扱いを、プランで確かめる (直すのはこの Issue の範囲外)。

### 5.14 WebMCP への土台

WebMCP の Issue で、次のことが守れるようにしておく。

- `document_seq` は新しいドキュメントがコミットされたときだけ増やす (Windows は非エラーページの `ContentLoading`、macOS は `didCommitNavigation`)。ダウンロード、204、中断した移動、同じドキュメント内の変更 (`pushState`、フラグメント) では増やさない。`open` が渡した URL はコミットされるまで「保留中」で、ヘッダーは本当に表示しているページのアドレスを、鍵なしで出す。ホストからページに何かを呼ぶときは、`document_seq` と origin を毎回確かめ直す。あるページで集めたツールの一覧を、リダイレクトのあとの別のページで実行しないため。
- WebView2 の `ExecuteScript` は、ページと同じ世界で動く (isolated world が無い)。だから、ページから返ってきた値は、全部信用しない前提で扱う。
- ログイン情報の保存先は、全部のプロジェクトで共有される。だから、サイトごとの許可は、プロジェクトごと (またはターミナルごと) にも分ける必要がある。
- 本物の WebMCP を使うための起動引数は、保存先ごとに決まる (§5.7)。保存先を分けるかどうかを決めてから、橋渡しを作る。

## 6. 検証戦略

1. **最初のタスク (計測)**:
   - Windows: 2 つ目以降のブラウザ WebView が増やすメモリ (同じ環境のとき)。
   - macOS: WKWebView を閉じたときのメモリの戻り方。
   - Windows: visual hosting でファイル選択画面が出るか。`LaunchingExternalUriScheme` を登録しないときの標準の動き。
   - 結果は spec の §5.7 に書き足す。
2. **単体テスト (OS に依存しない)**
   - `WebUrl::parse` の受け入れと拒否: スキーム、パース後の userinfo、長さ、制御文字と bidi 文字、IDNA、数字だけのホスト、末尾の点。
   - 表示用の分割: eTLD+1 を省略しない、左右からの省略、punycode、bidi 文字の除去。
   - `persisted()` と `redacted()`: クエリとフラグメントを残さない。
   - `IpcRequest::OpenUrl` と `slot` の serde (古い形との互換)。
   - `BrowserSettings` / `PersistedBrowser` / `PersistedFront` の往復と、わからない値の扱い。
   - `BrowserHub` と `PaneFront` の遷移 (開く、閉じる、切り替え、古い `generation` の知らせを捨てる)。
   - `link_route` の判断表: 出どころ × 表示と行き先が同じか × Shift の有無 × 設定。OSC 8 と Markdown で表示と行き先が違うときは、行き先が `127.0.0.1` でも確認が出ること。`PageMessage::Link` の `text` / `source` が無いときは「違う」になること。
   - ダウンロードのファイル名の整え方: 区切り、先頭の点、末尾の点と空白 (`a.exe.`)、Windows の予約名、制御文字、RLO などの bidi 文字、重複の番号、実行できる種類の判断 (大文字小文字)。
   - URL の表示の本当のドメイン: private の節 (`x.github.io`)、IP アドレス、`localhost`、1 語だけのホスト。
   - ダイアログの回数の制限 (10 秒に 3 回目で「止める」の選択が出る、止めたら次の移動まで自動で閉じる)。
   - CLI の `view open <URL>` / `--web` / `--file` の解析。
3. **OS のテスト**: 今の `viewer_exit_windows` や `macos_events` と同じ形で、テスト用の http サーバーを `127.0.0.1` に立てる。
   - 開く、移動、戻る／進む、タイトルと URL の知らせ、`target=_blank` を同じ WebView で開く。
   - 一番外側、リダイレクト、iframe の `file:` / 独自スキームが取り消される。OS のアプリの呼び出しが取り消される。
   - ページから `chrome.webview.postMessage` / `webkit.messageHandlers` を使っても、App に何も届かない。
   - `https://noriba.viewer/` の資源にブラウザから届かない。
   - `OpenUrl` とページの `focus()` でフォーカスが動かない。
   - 隠れているページのダイアログが自動で閉じる。
   - 実行できる種類のダウンロードで「保存する／捨てる」が出て、捨てたら何も残らない。
   - ファイルをページへドラッグしても渡らない。
   - デバッグビルドとリリースビルドで保存先が分かれている (保存先のパス / UUID を確かめる)。
   - 守りに要るインターフェースが無いときは、ブラウザを作らずに更新の案内を出す (テスト用の差し込み口で、`cast` の失敗を作る)。
   - 右クリックのメニューに、許可した項目しか無い。
   - 権限の要求が断られる。
   - ダウンロードの保存先がフォルダの外に出ない。quarantine / Mark-of-the-Web が付く。
   - ターミナルを閉じたら WebView が片付く。終了時の後始末。
   - テストの保存先は一時フォルダにする。macOS はテスト専用の UUID を使い、終わったら `removeDataStoreForIdentifier` で消す。
4. **ギャラリー先行**: ブラウザ用のヘッダーの全部の状態をギャラリーに足し、洋一郎さんが見た目を確かめてから GUI に組み込む。pixel の基準画像も足す。
   - 状態: 読み込み中、戻れない、http、長い URL と偽装を狙った長いサブドメイン、punycode、知らせ、📄 / 🌐。
   - リンクの確認の画面 (noriba のブラウザへ / OS のブラウザへ) の見本も足す。
5. **QA マニフェスト**: 新しい `docs/qa/browser.toml` に、ゴールの各項目と §4 の各基準を登録する。リンクの扱いが変わるので、`links.toml` の §14 関係の項目も見直す (OSC 8 と Markdown で表示と行き先が違うリンクの行を足す)。
6. **Gate 1 / Gate 2**: 両 OS の `qa run` と、リリース全体のレビュー。Gate 2 のレビューには §4 の監査の基準を渡す。

## 7. レビューと承認ゲート

- この spec を洋一郎さんがレビューし、承認してからコミットして、`noriba-plan` に進む。
- 承認のあと、WebMCP の Issue を Backlog に起票する (下書きを見てもらってから)。§5.14 の注意点も、その Issue に書く。
- invariants は、実装の PR で §4.1 のとおりに変え、「## 18. In-app Browser (#169)」を足す。
- 実装中にこの spec と違う判断が要るときは、spec を直してから進める。

## 8. プラン作成時の補足 (2026-11-13、洋一郎さん承認)

プラン ([`../plans/2026-11-13-noriba-issue169-in-app-web-browser.md`](../plans/2026-11-13-noriba-issue169-in-app-web-browser.md)) を書く途中で見つかった書き漏れと、その決め方。詳しい形はプランの該当タスクにある。

1. **`noriba-terminal` も変わる**: OSC 8 のリンクの「表示と行き先が同じか」を比べるため、`LinkHit` にリンクの見えている文字を持たせる (§5.1 の表に足す)。
2. **`validate_link_url`**: 今の場所 (`noriba-gui/src/viewer/url.rs`) のまま、中で `WebUrl::parse` を使う。確認の画面と URL の表示は WHATWG の形 (ASCII 以外のホストは punycode、パスは percent-encoding) で出す。
3. **`BrowserEvent` の追加**: ダイアログとダウンロードの確認に、答えを返すための番号 (`request`) を持たせる。`Created` / `Unavailable` / `NavigationStarting` / `BrowserProcessExited` を足す。
4. **`WebUrl` で表せない移動先** (`about:blank`、エンジンのエラーのページ): `BrowserState.url` は最後の URL のまま、`security` を `Other` にする。
5. **「ブラウザのデータを消す」**: 設定画面に、既存の「Terminal」「Appearance」「Notifications」に続く 4 つ目のタブ「Web Browser」を足し、その中に「Clear browser data」のボタンを置く (2026-11-14 洋一郎さんの決定。最初の実装の Terminal タブの「Browser」の行から移す)。同じタブに、リンクを開く先 (`[browser] open_links_in`: noriba のブラウザ / OS のブラウザ) の切り替えも置き、Save で `settings.toml` に書く。押したら「Clear browser data? You will be signed out of every site.」の確認を出す。
6. **ページタイトルの整え方**: 制御文字と bidi 文字を除き、空白をまとめ、200 文字までにする (`clean_title`)。ヘッダーと `view status` の出力の両方に使う。
7. **ブラウザにフォーカスがある間の noriba のコピー／貼り付けの和音** (Windows `Ctrl+Shift+C/V`): 取り返して、何もしない。ページのコピーと貼り付けは、ページの操作 (`Ctrl+C/V`、右クリックのメニュー) で行う。
8. **macOS のカット・すべて選択・取り消し・やり直し**: Edit メニューの項目は足さず、キーの経路で first responder (WKWebView) に送る。
9. **`noriba-cli open <URL>`** (トップレベルの別名) も URL として扱う。URL に `--at` を付けたら使い方のエラーにする。
10. **表示中のページの `beforeunload`**: 「Leave this page?」の Leave / Stay の確認を出す。隠れているページは §4 のとおり、自動で離れる。
11. **COM の後始末の順番**: `shutdown_webviews()` で、ブラウザ → 文書ビューア → `CoUninitialize` の順にする。
12. **決まりの文書の誤り**: `architecture.md` §7 の `DispatchOp` の場所を、`platform/windows/dispatcher.rs` に正す。
13. **知らせの場所**: #213 と同じ色分けで、ヘッダーのすぐ下の帯に出す (Task 9 の見た目の確認で変更。§5.4)。
14. **Markdown のリンクの見えている文字**: `textContent` の前後の空白を除き、空白の連続を 1 つにまとめ、2,048 文字までにする。空なら `text` を送らない (= 「違う」)。
15. **QA の既存の行**: `links.toml` に加えて、`viewer.toml` の Markdown の http(s) リンクの行と、macOS のリンクの行も、経路の変更に合わせて直す。
16. **ファイルの大きさ**: §5.11 の 3 ファイルのほかに、`noriba-viewer/src/protocol.rs` (984 行)、`noriba-config/src/settings.rs` (1,019 行)、`platform/windows/mod.rs` (1,640 行)、`app/modal_ops.rs` (1,000 行) にも足さない。必要なら、ふるまいを変えない分割を先にする。
