# noriba

[English](README.md) | 日本語

プロジェクト、セッション、AI コーディングエージェントを中心に据えた、Windows と macOS 向けのターミナルです。ターミナルをプロジェクトごとにまとめ、すべてのセッションをひと目で見渡し、どのエージェントがあなたを待っているかを把握し、エージェントが書いた Markdown や PDF、ソースコードをターミナルのすぐ隣で読み、ターミナル同士で LAN 越しにメッセージを送り合ったり、画面を見て返事をしたりできます。

![Windows の noriba: Claude Code のエージェントたちが機能を分担して実装している画面。サイドバーにタスクの進み具合、プレビューに実装役とレビュー役、ビューアに計画が表示されている](docs/assets/readme-screenshot.png)

Rust で作られています。Windows では `windows-rs` / Direct2D / DirectComposition / WebView2、macOS では `objc2` / AppKit / Metal / CoreText / WKWebView を使っています。

noriba は Tably Inc. が開発し、[Apache License 2.0](LICENSE) で公開しているオープンソースのソフトウェアです。各バージョンのリリースノートは [`docs/history.md`](docs/history.md) にあります (英語)。

## 機能

### プロジェクトとターミナル
- ターミナルのセッションを**プロジェクト**にまとめられます。プロジェクトの作成・名前の変更・削除ができ、シェルはいくつでも並行して動かせます。
- **サイドバー** (v0.5.16): プロジェクトごとに 1 つのタイルが並ぶレールと、その隣のアクティブなプロジェクトのターミナル一覧でできています。一覧の下の **ELSEWHERE** には、ほかのプロジェクトで対応が必要なターミナル (入力待ち、失敗、終了、ベル、切断) が並び、入力待ちには待ち時間が出ます。レールと一覧はそれぞれ別にスクロールし、タイルをクリックするとそのプロジェクトで最後に使ったターミナルを開きます。タイルにポインターを重ねるとプロジェクトのフルネームが、アイコンボタンにはその名前が、ツールチップで表示されます。
- **ステータスの印** (v0.5.32): ターミナルの状態は、どの画面でも色のついたドット 1 つで表します。琥珀は入力待ち、緑は完了、赤はエラーや失敗、青はエージェントの作業中、灰色は普通のプロセスで、色はテーマごとに調整しています。それ以外の印 (メッセージング、終了、ベル、ビューア、切断、リモートの OS) は単色のアイコンです。対応してほしい待ちはバウンドし、作業中のエージェントは回転します (v0.10.0、#272)。作業中が完了と見分けられるようにするためで、ほかは動きません。トレイ / メニューバーの点も、レールと同じ色と優先順位で表示します。
- **トレイ／メニューバーのステータス** (v0.5.28, #144): Windows の通知領域や macOS のメニューバーに常駐するアイコンで、平常、エージェント作業中 (青い点)、要対応 (琥珀や赤の点と件数) を表示します。クリックすると全プロジェクトやリモートのターミナルを一覧する `StatusPopup` が開き、項目をクリックして外部から直接そのターミナルを前面に呼び出せます。
- ほかのターミナルをライブでプレビューする **PreviewCarousel** が、サイドバーの行、メインのターミナルと連動します。
- **プレビューを隠す**: `Ctrl+Shift+P` / `⌘P`、メインのターミナルのヘッダーにある二重矢印のボタン、または View ▸ Toggle Previews で、いまのプロジェクトのカルーセルを隠し、その 140 px をターミナルとビューアに回せます。そのプロジェクトのターミナルの顔ぶれが変わると、また表示されます。
- **サイドバーの折りたたみ**: `Ctrl+Shift+B` / `⌘B`、`«` / `»` ボタン、または View ▸ Toggle Sidebar で、レールだけに折りたためます。展開すると元の幅に戻ります。
- **プロジェクトの並べ替え** (#239):
  - レールのタイルを上下にドラッグすると並べ替えられます。ドラッグ中は、元のタイルが薄くなり、タイルの写しがポインタについてきて、落とす位置に線が出ます。
  - タイルをレールの上端か下端の近くで持ち続けると、レールがスクロールします。
  - Esc を押すか、ほかのウィンドウに切り替えると、ドラッグは取り消されます。
  - View ▸ Move Project Up / Move Project Down を選ぶと、アクティブなプロジェクトが 1 つずつ移動します。このメニューにショートカットはありません (`Alt` / `Option` はシェルに渡すキーのため)。
  - 新しい並び順は保存され、前 / 次のプロジェクトへの移動もこの順に従います。
- ターミナルの名前は、カレントディレクトリ (OSC 7) か、実行中のプログラムが設定したタイトルのうち、最後に変わったほうに追従します。
- ワークスペース (プロジェクト、ターミナル、ビューアで開いているファイル、レイアウト) とウィンドウの位置・大きさは、次回の起動時に復元されます。メインウィンドウは実行ファイルごとに 1 つだけで、2 回目に起動すると実行中のウィンドウが前面に出ます。
- **CLI によるターミナル管理** (v0.5.36, #178): `noriba-cli terminal open` で現在のプロジェクトウィンドウに新しいターミナルタブを開き（コマンド実行、シェルやディレクトリの指定、`--role` によるメッセージング参加が可能）、一意な ID を返します。`noriba-cli terminal close <id>` でセッションを終了してタブを閉じます。
- **ターミナルの画面を読む** (#383): `noriba-cli terminal peek <id> [--lines N]` で、この PC の同じプロジェクトの別のターミナルに出ている画面を、プレーンテキストで表示します。エージェントが、止まった補助のエージェントと作業中のエージェントを見分けられます。`--no-screen` で参加したターミナルは断られます。
- **サイドバーのリスト** (#298): `noriba-cli list set` に行をパイプで流し込むと (`ls`、`grep -n`、`gh issue list ...` など)、そのターミナルのファイルやリンクの一覧が、サイドバーのパネルの下に出ます。行をクリックするとそのターミナルのビューアに開き、行のボタンを押すとプロンプトに入力されます。`noriba-cli list clear` で消します。`--display-only` を付けると、進捗のように見せるだけのリストになります (#318)。ボタンがなく、タブのない行から開く先を探さず、別の表示専用のリストに置き換えてもスクロール位置が保たれます。`表示<TAB>開く先` の行はクリックで開けます。

### ファイルビューアとウェブブラウザー (v0.5.0、PDF は v0.5.8、ソースコードは v0.5.13、画像は v0.5.26、Mermaid は v0.5.34、ウェブページは v0.6.0 から)
- `noriba-cli view open <file>` で、コマンドを実行したターミナルの右隣に Markdown、PDF、画像、Mermaid、ソースコードを表示します。`noriba-cli view close` で閉じます。PowerShell、WSL (エージェントが使う非対話シェルを含む)、macOS のログインシェルから使えます。
- GitHub Flavored Markdown に対応し、ローカルの画像やシンタックスハイライト付きのコードブロックも表示します。**Preview | Raw** の切り替えがあり、色とフォントサイズはターミナルのテーマに合わせます。
- **ライブリロード**: エージェントがファイルを保存すると、スクロール位置を保ったままページがその場で更新され、ヘッダに ✨ Updated と表示されます。
- **引用としてコピー**: 文字を選択すると `README.md:12-15 "引用した文字"` の形 (または普通のテキスト) でコピーされます。右クリックでエージェントのプロンプトに貼り付けられます。
- **PDF** (v0.5.8、pdf.js): ページを幅に合わせて表示し、文字も選択できます。ヘッダに `p.N / M` のページ表示があり、`Ctrl` / `⌘` + ホイール、または `+` / `-` / `0` でズームできます。注釈のアイコンはホバー / クリックでポップアップを表示し、引用は `spec.pdf p.3 "引用した文字"` の形になります (ページをまたぐと `p.3-4`)。保存し直されたときは同じページのまま再読み込みし、ページとズームは次回の起動時に復元されます。
- **ソースコード** (v0.5.13): それ以外のテキストファイル (`src/main.rs`、`Cargo.toml`、`.gitignore` など) は、行番号とシンタックスハイライト付きで開きます。バイナリファイルは開きません。
- **画像** (v0.5.26): PNG、JPEG、GIF、WebP、SVG を、ビューアの大きさに収めて単独で開きます。ズーム (`Ctrl` / `⌘` + ホイール、ピンチ、`+` / `-` / `0`) とドラッグでの移動ができます。
- **Mermaid の図** (v0.5.34): Markdown の ```` ```mermaid ```` ブロックを、ページの幅に収まる図として描きます (クリックすると原寸で表示)。`.mmd` / `.mermaid` ファイルは単独で開き、画像と同じようにズームと移動ができます。図の色はライト / ダークのテーマに合わせ、文法の誤りがあればソースと一緒にエラーを表示します。mermaid.js を同梱しているのでオフラインでも描けます。
- **ウェブページ** (v0.6.0): `noriba-cli view open https://...` で、Google ドキュメントや開発サーバー、ドキュメントなどのウェブページを同じペインに表示します。戻る / 進む / 再読み込みがあり、アドレスは本物のドメインを必ず見える形で出します。ターミナルで `Ctrl` / `Cmd` + クリックしたリンクと、Markdown や PDF の `http(s)` リンクもここで開きます (ターミナルのリンクを `Ctrl` / `Cmd` + `Shift` + クリックすると代わりに OS のブラウザーで開きます。**Settings > Web Browser > Open links in** で入れ替えられ、Markdown や PDF のリンクはこの設定に従います)。表示と行き先が違うリンクは、先に確認を出します。ページから noriba へ届く経路はなく、ほかのアプリを起動することも、権限を得ることもできません。ログイン情報は noriba 専用の保存先に残り、**Clear browser data** で消せます。ファイルとページの両方があるペインには 📄 / 🌐 の切り替えが出ます。
- **ジャンプと検索** (v0.5.14): `noriba-cli view goto 120` / `goto p.3`、`view find <text>` (`--next` / `--prev`)、`view outline` (見出しまたは PDF のしおり)、`view status` で、エージェントが文書の中の場所を示せます。`view open` には `file:12` や、コピーした引用をそのまま渡すこともでき、Markdown の `#` リンクはその見出しへジャンプします。
- ビューアはターミナルごとに 1 つです。裏にあるターミナルからファイルを開いても画面を奪わず、代わりに文書のアイコンを表示します。
- `Ctrl+Shift+E` / `⌘E` でターミナルとビューアの間でフォーカスを移します。

### ターミナル間メッセージング (v0.5.4)
- 同じプロジェクトのターミナル同士が、同じマシン内でも LAN 上の別のマシンとの間でも、サーバーなしでメッセージを送り合えます。`noriba-cli msg join --role <role>` でターミナルを受信できる状態にし、`msg send --role <role> "text"` でそのターミナルに文字列を貼り付けます。エージェント同士で作業を頼み合えます (たとえば Windows のターミナルが Mac のターミナルにビルドを頼む、など)。
- 相手は mDNS で見つけます。Tailscale (または各 PC に /32 のアドレスを割り当てるほかの VPN) 越しのときは、設定 > Network でほかの PC を名前で指定します。接続はすべてプロジェクトのパスコードで認証します (Argon2id で導出した鍵、CPace のハンドシェイクと鍵の確認、ChaCha20-Poly1305 のフレーム)。パスコードのないプロジェクトは参加できません。
- 届いたメッセージは送信者の行 (`[noriba msg from <role>@<host> <id>]`、v0.5.7) の後に貼り付けられるので、受け取ったエージェントは誰に返事をすればよいか分かります。Enter を押すかどうかは受信側が決めます (`--auto-enter`)。
- 参加中のターミナルには、サイドバーの行、プレビューカード、メインのヘッダに稲妻のアイコン (届いたら実行) または一時停止のアイコン (貼り付けだけ) が表示されます。[ターミナル間メッセージングを使う](#ターミナル間メッセージングを使う) も見てください。
- **参加の永続化** (v0.5.35, #65): 参加中のターミナルとロールは `workspace.toml` に保存され、noriba の次回起動時やプロジェクト復元時に自動的に再参加します。
- **入力中はメッセージが待ちます** (v1.1.0, #438): 動いているプログラムが状態を知らせるターミナル (OSC 7501: Claude Code、Codex CLI、Antigravity CLI) では、入力の途中に届いたメッセージは、送信するまで、最後のキーから 3 分たつまで、またはヘッダの `Deliver` を押すまで待ちます。その間、ターミナルには砂時計の印が付きます。入力が混ざるのを減らす仕組みで、完全に防ぐものではありません。詳しくは [入力中に届いたメッセージ](docs/guide/ja/messaging.md#54-入力中に届いたメッセージ-v110) をご覧ください。

### リモートのターミナル (v0.5.15、打ち込みは v0.5.17 から)
- 別のマシンの noriba が同じプロジェクト (同じパスコード) に参加させたターミナルが、自分のターミナルと並んで、サイドバー、PreviewCarousel、メイン領域に、そのマシンの OS のアイコン付きで表示されます。画面はライブで追従し、入力待ちになると入力待ちのドットと手元の OS 通知が出ます。つながらなくなったマシンには切断のアイコンが付き、遅くとも約 2.5 分で消えます。
- リモートのターミナルのヘッダにある `⌨ Type` ボタンを押すと、小さなフローティングパネルが開きます。1 行のテキスト欄 (Enter 付きで送信) と ↑ ↓ ← → Enter Esc Tab Ctrl+C `BS` `Del` `Home` `End` のキーがあり、エージェントの確認や選択肢に答えられます。返事は GUI からだけ送れ (`noriba-cli` からは送れません)、相手が noriba v0.5.17 以降の場合だけ届きます (`BS` `Del` `Home` `End` は v1.1.0 以降)。
- **リモートスクロールバック** (v0.5.35, #174): `PageUp` / `PageDown` (Claude Code などの TUI エージェント用)、`Shift+PageUp` / `Shift+PageDown` やマウスホイール (Antigravity CLI やシェルの標準出力履歴を直接スクロール) で、リモートターミナルの過去ログを確認できます。`⌨ Type` ポップオーバーには 16 個のキーのボタンが 2 段 (パネルが狭いときは 3 段) で並び、`PgUp`, `PgDn`, `Scroll ▲`, `Scroll ▼` は右側の列です。スクロール操作を行っても待ちマークは解除されません。
- 見たら既読 (v0.5.31): リモートのターミナルをアクティブにすると、手元のターミナルと同じように相手のマシンでも待ちが既読になります。Done / Error の枠は両方のマシンで消え、許可・質問・サインインの待ちは答えるまで残ります。相手のマシンも noriba v0.5.31 以降である必要があります。
- それ以外の操作はできず、リモートのターミナルは読み取り専用です (Type パネルとリモートスクロールバックを除く)。`--no-screen` を付けて参加したターミナルは、一覧と状態だけが表示され、画面・通知の本文・返事はありません。

### AI エージェントと通知
- **Program Status Protocol (OSC 7501)** (v0.5.21): Antigravity CLI (`agy`) や Claude Code (`claude`) などの AI コーディングエージェントの実行状態・待機状態をゼロコンフィグで遅延なくリアルタイム検知します。機能確認プローブへ自動応答し、`AGY_CLI_OSC7501=on` を標準で自動注入するほか (v0.5.35, #114)、状態や理由 (承認待ち、質問待ち、認証待ち、ターン完了、エラー) を、サイドバー、プレビューカード、メインのヘッダのステータスドットとラベル、OS 通知で伝えます。
- **入力待ち** (v0.4.23): エージェント (Claude Code、Codex、Gemini CLI など) が許可の確認で止まっているか、自分の番を終えたターミナルには、バウンドするステータスドットと色のついた行が付き、ヘッダに待ち時間が表示されます。`Ctrl+Shift+J` / `⌘J` で次の入力待ちのターミナルへ移動します。ウィンドウタイトル、OSC 9 / 777 / 99 の通知、BEL、OSC 133 から検出します。
- **OS 通知** (v0.5.2): 裏にあるターミナル (または noriba 自体が裏にあるときのターミナル) が入力待ちになると、`<プロジェクト> / <ターミナル>` とエージェントのメッセージを OS の通知で表示します。クリックするとそのターミナルへ移動し、待ちが終わると通知は消えます。[OS 通知](#os-通知) も見てください。
- PowerShell、WSL の bash / zsh、macOS の zsh / bash ログインシェル向けの**シェル統合** (OSC 133 / OSC 7): dotfiles の起動順を変えずに、実行中の状態、裏のコマンドが終わったときの OS 通知、カレントディレクトリの追跡を提供します。
- **ベル**: 音、画面のフラッシュ、タスクバーの点滅 / Dock のバウンス、裏のターミナルの未読ベルのアイコン (`All` / `Audible` / `Visual` / `Off`)。
- **クラッシュからの復帰**: 終了してしまったシェルは出力を残したまま終了のアイコンが付き、ヘッダーに **Reconnect** / **Close** のボタンが出ます。

### 入力
- 日本語 / CJK の IME によるインライン変換 (Windows は IMM32: MS-IME、ATOK、Google 日本語入力。macOS は `NSTextInputClient`)。
- アプリのショートカットは Windows では `Ctrl+Shift`、macOS では `Cmd` を使うので、`Alt` / `Option` と `Ctrl` 単独のキーはシェルのものです (readline の `Alt+B` / `Alt+F`、`Ctrl+R` など)。
- **マウスだけでコピー / 貼り付け**: 選択するとコピー、右クリックで貼り付けです (どちらもオフにできます)。マウスを扱うアプリ (vim の `mouse=a`、tmux の `mouse on`、Codex などのエージェントの TUI) にはマウスの操作がそのまま届くので、普通にドラッグしても文字は選択されません。`Shift` を押している間は noriba 側の操作になります。`Shift`+ドラッグで選択 (とコピー)、`Shift`+右クリックで貼り付け、`Shift`+ホイールでスクロールバックのスクロールです。
- エクスプローラー / Finder からファイルをドラッグ & ドロップすると、引用符で囲んだパスを貼り付けます (WSL のパスへの変換も選べます)。Enter が自動で送られることはありません。
- **クリックできるパスと URL** (v0.5.19): ターミナルの出力にあるファイルのパス (`:行` 付きも可) や URL を `Ctrl`+クリック (macOS は `Cmd`+クリック) すると、ファイルはビューアで、URL は noriba のブラウザーで開き、それ以外は確認してから開きます (Shift + クリックや `open_links_in = "system"` の OS のブラウザー、表示と行き先が違うリンク、`xn--` のホストのリンクは、いつも確認します)。開けなかったときは、その理由がメインのターミナルのヘッダーに数秒だけ赤い文字で出ます。
- ブラケットペースト、シェルの出力があっても消えない選択範囲、VT のスクロール領域に対応しているので、全画面のアプリ (vim、less、htop、tmux) も正しく動きます。
- **`reset` / `tput reset` でターミナルを直せます** (#5): アプリが異常終了して、マウスの追跡、代替画面、罫線の文字、スクロール領域が残ったときは、完全リセット (RIS、`ESC c`) で画面、色、モードが最初の状態に戻り、カーソルは設定で選んだ形に戻ります。xterm と同じく、スクロールバックも消えます。
- **プログラムから noriba の版が分かります** (#7): XTVERSION の問い合わせ (`ESC [ > 0 q`) に、`noriba` とリリースの版 (たとえば `noriba 1.0.0`) で答えます。

### 見た目とデスクトップとの統合
- GPU による描画 (Direct2D + DirectWrite + DirectComposition / Metal + CoreText)。全角文字や絵文字に合わせたカーソル、囲み英数字 (①、❶) は 1 セルに収めます。
- **設定** (`Ctrl+,` / `⌘,`): タブ付きのモーダル (Terminal、Appearance、Notifications、Web Browser、Network) で、フォントの種類とサイズ、カーソルの形と点滅、29 種類のターミナル配色、26 種類のアプリのテーマ、ベル、クリップボードを設定できます。[外観](#外観) も見てください。
- ネイティブのダイアログ: モーダルは Windows ではそれぞれが独立したウィンドウ、macOS ではシートです。
- ネイティブのメニューバー (Windows: File / Edit / View / Help、macOS: noriba / Shell / Edit / View / Window)。About ボックスにバージョンとコミットを表示します。
- 電力への配慮: 最小化中やほかのウィンドウに隠れている間は描画を止め、バッテリー駆動中 / 低電力モードでは裏の定期処理を遅くします。
- クラッシュレポート (Windows は JSON + ミニダンプ、macOS は panic と致命的なシグナル)。プライバシー優先の初期設定で、`noriba --crash-reports` で一覧できます。

## 動作環境

- **Windows 10 22H2 または Windows 11** (x64)。ファイルビューアには [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) が必要です (Windows 11 には標準で入っています)。または **Apple Silicon の macOS 14 以降**。
- **Rust 1.98.1**: [`rust-toolchain.toml`](rust-toolchain.toml) で固定しているので、`rustup` が自動でインストールします (edition 2024、`resolver = "3"`)。
- **Windows**: Visual Studio 2022 または Build Tools と、「C++ によるデスクトップ開発」ワークロード。Windows SDK は MSIX パッケージを作るとき (`cargo xtask bundle`) だけ必要です。
- **macOS**: Xcode Command Line Tools。

## はじめかた

### ソースから実行する

```powershell
cargo build -p noriba-gui                     # builds both `noriba` and `noriba-cli`
cargo run -p noriba-gui                       # launch (PowerShell on Windows, your login shell on macOS)
cargo run -p noriba-gui -- --shell wsl        # Windows: start attached to the default WSL distro
cargo run -p noriba-gui -- --shell wsl -d Ubuntu
cargo run -p noriba-gui -- --help             # all options (--font, --font-size, --no-shell-integration, ...)
```

- 1 行目: `noriba` と `noriba-cli` の両方をビルドします。
- 2 行目: 起動します (Windows では PowerShell、macOS ではログインシェル)。
- 3〜4 行目: Windows で、WSL の既定のディストリビューション (または指定したもの) につないで起動します。
- 5 行目: すべてのオプションを表示します。

`noriba-cli` は `noriba` の実行ファイルと同じフォルダーに置く必要があります。noriba は各シェルの `PATH` の末尾にそのフォルダーを追加します。

新しいターミナル: Windows では `+` ボタンまたは `Ctrl+Shift+T` でシェルの選択肢 (PowerShell 5、PowerShell 7、WSL) が開きます。この PC にないシェルは理由を添えて灰色で表示し、ターミナルを起動できなかったときは小さなダイアログで知らせます。macOS では `⌘T` でログインシェルがすぐに起動します。

### macOS のアプリバンドル

```sh
cargo xtask bundle             # build target/bundle/noriba.app (release, signed, includes noriba-cli)
cargo xtask bundle --install   # ...and replace /Applications/noriba.app
```

`cargo xtask bundle` は `target/bundle/noriba.app` (リリースビルド、署名済み、`noriba-cli` 入り) を作り、`--install` を付けるとさらに `/Applications/noriba.app` を置き換えます。

- 署名: 既定はアドホック署名です。macOS はアドホック署名のアプリをハッシュで識別するので、ビルドし直すたびに許可したプライバシーの権限 (デスクトップ / 書類フォルダーへのアクセス、フルディスクアクセス) が失われます。保存したプロジェクトのパスコード (#332) のキーチェーンへのアクセスも、署名によって決まります。どちらも保つには、**Apple Development** 証明書 (Apple ID があれば無料) で署名してください。
  1. Xcode ▸ Settings ▸ Accounts ▸ Apple ID を追加 ▸ Manage Certificates ▸ + ▸ Apple Development。
  2. `export NORIBA_CODESIGN_IDENTITY="Apple Development: <名前> (<ID>)"` (または `--sign <name>` を渡します)。

  macOS は、キーチェーンの項目の「常に許可」を、Apple が発行した証明書のチーム ID に結び付けます。そのため、ビルドし直しても続きます。自己署名やアドホック署名にはチーム ID が無いので、ビルドし直すたびにキーチェーンがまた許可を求めます。

  - 証明書を作った直後に `security find-identity -v -p codesigning` が有効な ID を 0 件と表示するときは、中間証明書 "Apple Worldwide Developer Relations Certification Authority G3" (`AppleWWDRCAG3.cer`、apple.com/certificateauthority にあります) をログインキーチェーンに入れてください。
  - `cargo run` / `cargo build` で作ったバイナリはアドホック署名なので、ビルドし直すたびにキーチェーンが改めて許可を求めます。避けるには署名し直します: `codesign -s "Apple Development: …" -f target/debug/noriba`。
  - 自己署名の証明書で保てるのはプライバシーの権限だけです (キーチェーンの許可は保てません):
    1. キーチェーンアクセス ▸ 証明書アシスタント ▸ 証明書を作成…
    2. 名前を付け (例: `noriba Local Signing`)、固有名の種類を「自己署名ルート」、証明書のタイプを「コード署名」にします。
    3. `export NORIBA_CODESIGN_IDENTITY="noriba Local Signing"` (または `--sign <name>` を渡します)。
- `--install` は、実行中の `/Applications/noriba.app` や、バンドル ID が違う・読めないアプリを置き換えません。先に noriba を終了してください。
- アプリは公証 (notarization) を受けていません。別の Mac にコピーすると Gatekeeper にブロックされるので、システム設定 ▸ プライバシーとセキュリティ ▸ 「このまま開く」で許可するか、`xattr -dr com.apple.quarantine /Applications/noriba.app` を実行してください。
- Finder や Dock から起動し、`LANG` / `LC_ALL` / `LC_CTYPE` のどれも設定されていない場合 (launchd はどれも設定しません)、ログインシェルには `LANG=<地域>.UTF-8` が渡されます。そのロケールがインストールされていなければ `en_US.UTF-8` になります。

### Windows のパッケージ (MSIX)

```powershell
cargo xtask bundle             # build, sign and write target\bundle\noriba-<version>-x64.msix (release, includes noriba-cli)
cargo xtask bundle --install   # ...and install it (Add-AppxPackage)
```

- **Windows SDK** が必要です (makeappx / signtool。インストール済みのうち最新の版を使います)。必要なのは `cargo xtask bundle` だけで、普通のビルドには要りません。
- 署名: 自己署名です。初回の実行で `CN=noriba self-signed` の証明書 (フレンドリ名は `noriba MSIX signing`。コード署名専用、秘密鍵はエクスポート不可、有効期間は 5 年) を `Cert:\CurrentUser\My` に作り、その公開部分を `target\bundle\noriba-msix-signing.cer` に書き出して、**管理者**の PowerShell で実行するコマンドを 1 行表示します。このコマンドは証明書を `Cert:\LocalMachine\TrustedPeople` に追加します。それが済むまでと、インストール済みのパッケージのプロセスが動いている間は、`--install` は実行を断ります。別の証明書を使うには `--sign <thumbprint>` か `NORIBA_MSIX_CERT` を指定します。
  - `LocalMachine\TrustedPeople` での信頼は PC 全体に効きます。その PC のどの利用者も、この証明書で署名されたパッケージをインストールできるようになります。鍵はエクスポートできませんが、あなたの権限で動くプログラムはこの鍵で署名できます。
  - 両方を取り除くには、管理者の PowerShell で `Remove-Item Cert:\LocalMachine\TrustedPeople\<thumbprint>` を実行し、`Cert:\CurrentUser\My` の `noriba MSIX signing` の証明書を削除します。
  - 5 年たったら `cargo xtask bundle` をもう一度実行してください。同じ Publisher の新しい証明書が作られ、それを信頼すると、パッケージは更新としてインストールされます。
- パッケージは、実行エイリアスの `noriba` と `noriba-cli` (`%LOCALAPPDATA%\Microsoft\WindowsApps`)、`noriba.exe` への受信を許可するファイアウォールの規則 (メッセージングでファイアウォールの確認が出ないようにするため)、専用のトーストの ID を登録します。`noriba-cli` が動かなくなったときは、設定 > アプリ > アプリの詳細設定 > アプリ実行エイリアス で、そのエイリアスがオンになっているか確かめてください。`PATH` の前のほうに `cargo install` で入れたものがあると、エイリアスよりそちらが使われます。
- パッケージ版と `cargo install` 版の noriba は、同じ設定とパスコード (`%APPDATA%\noriba`) を使いますが、別々のインスタンスとして動きます。どちらか一方だけを起動してください。
- アンインストール: 設定 > アプリ、または `Get-AppxPackage TablyRocks.noriba | Remove-AppxPackage`。

### ファイルビューアを使う

noriba のターミナルの中で:

```sh
noriba-cli view open README.md   # open (or replace) this terminal's viewer
noriba-cli view open spec.pdf    # PDFs open in the same viewer
noriba-cli view open src/main.rs:40-60   # source code, scrolled to lines 40-60
noriba-cli view open flow.mmd    # a Mermaid diagram, drawn like an image
noriba-cli view open https://example.com/docs   # a web page in the browser slot
noriba-cli view goto p.3         # move to a line, a line range or a PDF page
noriba-cli view find "TODO"      # jump to the first match (--next / --prev / --list / --nth <n>)
noriba-cli view outline          # headings (Markdown) or bookmarks (PDF)
noriba-cli view status           # which file and which line / page (or web page) is on screen
noriba-cli view close            # close it (--web / --file picks one when both are open)
```

`view open` はこのターミナルのビューアでファイルを開き (すでに開いていれば置き換え)、PDF、画像、Mermaid の図、ソースコードも同じビューアで開きます。`src/main.rs:40-60` のように行を付けると、その位置までスクロールします。`view goto` は行・行の範囲・PDF のページへ移動し、`view find` は最初に一致した箇所へジャンプします (`--next` / `--prev` / `--list` / `--nth <n>`)。`view outline` は見出し (Markdown) かしおり (PDF) を一覧し、`view status` は今どのファイルのどの行 / ページを表示しているかを答えます。`view close` で閉じます。

- `noriba-cli open` / `noriba-cli close` は同じコマンドの短縮形です。
- `noriba-cli view <コマンド> --help` (または `-h`) で、そのコマンドのフラグと例を表示します。`noriba-cli view --help` はコマンドの一覧です (`msg`、`terminal`、`list` も同じ)。ヘルプは noriba の外でも表示できます。
- 引数が `http://` か `https://` で始まるとウェブページ、それ以外はファイルとして扱います。ページには `:行` も `p.N` も付けられず、ページが前に出ている間の `goto` / `find` / `outline` は `not available for a web page` と答えます。`view status --web` は `<origin><path> (Web, "<title>")` を表示します。`status` と `close` の `--web` / `--file` で対象の枠を選べます (付けなければ前に出ているほう)。
- Markdown (`.md` / `.markdown`)、画像、Mermaid (`.mmd` / `.mermaid`)、ソースコードは 10 MB まで、PDF (`.pdf`) は 50 MB までです。WSL のパス (`/mnt/c/...`、`/home/...`) は自動で変換されます。
- 終了コード: `0` は成功、`1` は拒否された / noriba から応答がない、`2` は使い方の誤り (`noriba-cli` 自身が URL を断った場合も含む) か noriba のターミナルの外で実行した場合です。
- 文書のビューアの中では、`Esc` でターミナルにフォーカスを戻し (ウェブページは `Esc` をページに渡すので、`Ctrl+Shift+E` / `⌘E` を使います)、フォーカスがある間は `Ctrl+Shift+W` / `⌘W` でビューアを閉じます。`http(s)` のリンクは noriba のブラウザーで開き (**Settings > Web Browser > Open links in** が System browser なら確認のあとで OS のブラウザー。Shift + クリックが効くのはターミナルのリンクだけです)、同じフォルダー (またはその下) にあるほかの Markdown やソースコードへの相対リンクはビューアで開きます。
- 詳しい使い方: [`docs/guide/ja/viewer.md`](docs/guide/ja/viewer.md)

### ターミナル間メッセージングを使う

1. プロジェクトにパスコードを設定します。New Project / Edit Project ダイアログの **Passcode (optional)** です。やりとりするすべてのマシンで、同じプロジェクト名と同じパスコードを使ってください。パスコードは 10 文字以上で、よくあるパスワードやプロジェクト名を含むものは使えません。**Generate** でランダムなものを作れます。`msg list` には、パスコードを知っていると認証できたマシンのターミナルだけが出ます。
2. メッセージを受け取りたいターミナルそれぞれで:

```sh
noriba-cli msg join --role mac                 # paste only (⏸️); --auto-enter also presses Enter (⚡)
noriba-cli msg join --role win --auto-enter
noriba-cli msg list                            # terminals of this project on the LAN
noriba-cli msg send --role mac "cargo test"    # or <id> / --all; reads stdin without a message (5 s to start; - waits)
noriba-cli msg status                          # this terminal's join state
noriba-cli msg leave
```

- `msg join` は参加します。そのままだと貼り付けだけ (⏸️)、`--auto-enter` を付けると Enter も押します (⚡)。
- `msg list` は LAN 上にあるこのプロジェクトのターミナルの一覧です。
- `msg send` は `--role` のほか `<id>` / `--all` で宛先を指定でき、メッセージを省くと標準入力から読みます (5 秒以内に届き始めなければ中止します。`-` を渡すと終わりまで待ちます)。
- `msg status` はこのターミナルの参加状態、`msg leave` は参加をやめます。
- `msg send` に `--no-enter` を付けると、受信側の設定にかかわらず Enter を押しません。`--wait <secs>` で相手の発見をもう少し長く待てます。
- メッセージを受け取れるのは参加中のターミナルだけなので、返事を期待するなら先に参加してください。送信者の行には送信者のロールが出ます (送信者が参加していなければ `-`)。
- 届いたコマンドを `--auto-enter` で実行する素のシェルは、`--raw` を付けて参加してください。送信者の行を付けずに文字列だけを貼り付けます。
- 参加すると、同じプロジェクトの別のマシンの noriba から、このターミナルの画面を見られるだけでなく、(v0.5.17 から) その GUI で文字やキー (文と Enter、矢印キー、Esc、Tab、Ctrl+C、v1.1.0 からは Backspace、Delete、Home、End) を打ち込まれることもあります。どちらも避けたいときは `--no-screen` を付けて参加してください。
- noriba は IPv4 でのみ待ち受けます。LAN では、マシン間で mDNS (マルチキャスト) が通る必要があります。Tailscale 越しでは、それぞれの PC の設定 > Network に、すべての PC の MagicDNS 名か `100.x` のアドレスを登録します (検索用のポートはどの PC でも同じにします)。詳しくは [Tailscale 越しに使う](docs/guide/ja/messaging.md#9-tailscale-越しに使う) を見てください。
- macOS では、noriba にローカルネットワークの許可が必要です (システム設定 ▸ プライバシーとセキュリティ ▸ ローカルネットワーク)。許可がないと `msg list` は空のままです。
- `noriba-cli demo sdd` は、AI を使わずに偽のエージェントで複数ターミナルのワークフローをリハーサルします (`--check` で手早く合否を確認、`--json` で結果を JSON に)。パスコード付きのメッセージングが要り、実行したターミナル自体は参加させません。詳しくは [ワークフローのリハーサル](docs/guide/ja/messaging.md#63-ワークフローのリハーサル) を見てください。
- `noriba-cli sdd` は、`noriba-subagent-driven-development` スキルが使う補助コマンドの集まりです (作業用タブの `open` / `send` / `close`、作業役の状態の行を待つ `wait`、サイドバーの進み具合のリストの `plan` / `progress`、`hosts`)。git は実行せず、自分では AI モデルも呼びません (`open` で開いたタブは、渡した `<launch>` のコマンドを実行します)。詳しくは [SDD ヘルパー](docs/guide/ja/messaging.md#64-sdd-ヘルパー-noriba-cli-sdd) を見てください。
- 詳しい使い方: [`docs/guide/ja/messaging.md`](docs/guide/ja/messaging.md)

### ターミナルを開く・閉じる (v0.5.36)

noriba のターミナルの中から、現在のプロジェクトウィンドウに新しいターミナルを作成・終了できます:

```sh
noriba-cli terminal open                                    # カレントディレクトリで新しいターミナルを開く
noriba-cli terminal open --background                       # フォーカスを奪わずにバックグラウンドで開く (-b, --bg)
noriba-cli terminal open --cwd "src"                        # 特定のディレクトリで開く
noriba-cli terminal open --shell wsl                        # 特定のシェル (pwsh, wsl, login) で開く
noriba-cli terminal open --role worker -- cargo test        # コマンドを実行し、ロール名でメッセージングに参加
noriba-cli terminal open --close-on-exit -- cargo build     # コマンド終了時に自動でタブを閉じる
noriba-cli terminal close <TERMINAL_ID>                     # 完全な UUID または 8 文字以上の前方一致で閉じる
noriba-cli terminal peek <TERMINAL_ID> --lines 20          # 別のターミナルの画面の最後の 20 行を表示する
```

- `noriba-cli term open` / `term close` / `term peek` は同じコマンドの短縮形です。
- `terminal open` は新しく作成されたターミナルの 36 文字の UUID を標準出力に 1 行で返すため、スクリプト内で変数にキャプチャして利用できます (`TID=$(noriba-cli terminal open ...)` )。
- `--role` を指定すると、復帰する前にローカルのメッセージングバスへ同期的に参加するため、起動直後のメッセージ送信競合が起きません。
- `--` 以降に渡したコマンドと引数は、空白や引用符を保持したまま安全にシェルへ渡されます。
- `terminal peek` (#383) は、この PC の同じプロジェクトのターミナルの、いまの画面の行をプレーンテキストで表示します。ユーザーがスクロールして過去を見ていても、いまの画面を読みます。`--lines N` を付けると、下の空行を除いたうえで最後の N 行だけを出します。制御文字や目に見えない書式文字は取り除かれ、読んでも何の痕跡も残りません。別のプロジェクトのターミナル、別の PC のターミナル、存在しない ID は、どれも同じ `terminal not found` になります。`--no-screen` で参加したターミナルは断られるため、`terminal open --no-screen` には `--role` が要ります。

### サイドバーのリスト

noriba のターミナルの中から、そのターミナルのリスト (サイドバーのパネルの下に出ます) を作れます:

```sh
ls | noriba-cli list set                                    # それぞれの行から、書かれているファイルを見つける
grep -rn TODO src | noriba-cli list set --title TODO        # それぞれの行の位置で開く
gh issue list --json number,title,url \
  --jq '.[] | "#\(.number) \(.title)\t\(.url)"' | noriba-cli list set --title Issues -
noriba-cli list clear                                       # リストを消す
```

- 1 行が 1 つの行になります。`表示<TAB>開く先` と書くと、クリックで開くものをはっきり決められます (`http(s)` の URL か、`<file>` / `<file>:<line>`)。タブのない行は全体が表示になり、行の中にある URL か実在するファイルが開く先になります。どちらもない行は、何も開かない文字だけの行です。
- 行をクリックすると、開く先がそのターミナルのビューアに開きます (URL は内蔵ブラウザ)。行の右端のボタンを押すと、開く先がプロンプトに入力されます。Enter は押されません。
- `--display-only` を付けると、進捗のように見せるだけのリストになります (#318)。ボタンがなく、どの行も普通の色で、タブのない行から開く先を探しません (`表示<TAB>開く先` の行はクリックで開けます)。別の表示専用のリストに置き換えても、スクロール位置が保たれます。
- リストはターミナルごとに 1 つで、200 行までです。再起動をまたいでは保存されません。入力がないとき `list set` は 5 秒であきらめます。`-` を付けると stdin が終わるまで待ちます。
- 詳しい使い方: [`docs/guide/ja/list.md`](docs/guide/ja/list.md)

### エージェント用スキル

[`skills/`](skills/README.md) には、noriba のターミナルで動く AI コーディングエージェント (Claude Code、Codex CLI、Antigravity CLI) に `noriba-cli` の使い方を教えるスキルがあります。`noriba-viewer` は頼まれたときにビューアを開閉し (「計画書をビューアで開いて」)、`noriba-guided-tour` は素材をビューアに少しずつ順番に出して解説し、1 つごとに返事を待ちます (「順番に見せながら解説して」)。`noriba-messaging` はほかのターミナルへの参加・一覧・送信・返信を行い、`noriba-terminal` はビルドや補助エージェントを実行するターミナルタブを開閉し、`noriba-list` は Issue、変更したファイル、検索結果をサイドバーのリストに並べ、`noriba-subagent-driven-development` は実装計画を、見えるタブで動く実装役とレビュー役のエージェントで進めます。エージェントのユーザースキル用フォルダー (`~/.claude/skills/`、`~/.agents/skills/`、`~/.gemini/config/skills/`) にインストールしてください。コマンドは [`skills/README.md`](skills/README.md) にあります (英語)。

`noriba-cli` は、エージェントに、サンドボックスの外でコマンドを実行する手段を与えます (`terminal open` は、新しいターミナルで任意のコマンドを起動します)。また、サンドボックスが `noriba-cli` から noriba への接続を止めることがあります。サンドボックスをかけたエージェントから `noriba-cli` やスキルを使う前に、[`docs/guide/ja/sandbox.md`](docs/guide/ja/sandbox.md) を読んでください (英語: [`docs/guide/en/sandbox.md`](docs/guide/en/sandbox.md))。

### OS 通知

- Terminal Settings の **OS notifications** でオン / オフを切り替えます (`[notification] os_notifications`)。**Hide Message** をオンにすると、エージェントの文章の代わりに待ちの種類 (`Waiting for input`、`Question`、`Sign-in required`、`Turn complete`、`Error`) だけを表示します (`os_notifications_hide_body`)。
- **macOS**: 通知は `noriba.app` から起動したときだけ動きます (`cargo run` では動きません)。最初に入力待ちになったときに noriba が許可を求めます。macOS 26 ではこの確認がバナーで出るので、**オプション > 許可** を選んでください。断ってしまった場合は、システム設定 > 通知 で noriba を許可してください。
- 普通のシェルのコマンドが `[notification] long_command_threshold_secs` (既定は 5 秒) 以上かかり、そのターミナルが前に出ていないときに終わると、`<コマンド> finished (<終了コード>) in <N>s` を表示します (#213)。クリックするとそのターミナルを選び、そのターミナルを見るか次のコマンドを始めると消えます。AI エージェントのコマンド (OSC 7501) では出ません。
- クラッシュのあとで noriba を起動すると `noriba: Crash report detected` を表示します。クリックするとクラッシュレポートのフォルダーが開きます。
- **Windows**: noriba はユーザーごとにトースト通知の登録を自動で行います。
- OSC 7501 を話すエージェント (Claude Code 2.x) は文章を `msg=` で送るので、通知の設定は要りません。それ以外のエージェントのメッセージの文章を通知に出すには、エージェント側でターミナル通知を有効にしてください。Claude Code は `"preferredNotifChannel": "iterm2"`、Codex は `[tui] notification_method = "osc9"`、Antigravity は `notifications: true` です。有効にしないと文章は `Waiting for input` などの待ちの種類になります。それでも Codex が通知しない場合は、`notification_condition = "always"` も設定してください。
- 既知の制限 (macOS): 同じバンドル ID `rocks.tably.noriba` の noriba が 2 つ同時に動いていると (たとえば `/Applications/noriba.app` と並べて `target/bundle/noriba.app` を起動した場合)、macOS が通知のクリックをもう一方のアプリに届け、そちらが前面に出ることがあります。どちらかを終了してください。

### 外観

- **Settings** (`Ctrl+,` / `⌘,`) を開き、**Appearance** タブで GUI のテーマを選びます。
- **13 コンセプト × Light / Dark** (全 26 テーマ、既定は Sky Light):
  - **Sky**、**Ocean**、**Mountain**、**Meadow**、**Cute**、**Cool**、**Pro**、**Pop**、**8-Bit**、**Green CRT**、**Amber CRT**、**Mono CRT**、**Christmas**
- Dark のテーマでは、ウィンドウの枠も自動でダークになります (Windows は DWM のイマーシブダークモード、macOS は DarkAqua の外観)。
- テーマは **Save** で適用され、Cancel / Esc で編集を破棄します。
- `settings.toml` の `[appearance]` に保存されます:
  ```toml
  [appearance]
  theme = "sky"   # sky, ocean, mountain, meadow, cute, cool, pro, pop, eightbit, green-crt, amber-crt, mono-crt, christmas
  mode = "light"  # light, dark
  ```
- 全 26 種類の GUI テーマと全 29 種類のターミナル配色のビジュアルガイド: [`docs/guide/ja/themes.md`](docs/guide/ja/themes.md)
  (英語: [`docs/guide/en/themes.md`](docs/guide/en/themes.md))。

### 設定とデータ

| | Windows | macOS |
|---|---|---|
| 設定、ワークスペース | `%APPDATA%\noriba\` (`settings.toml`, `workspace.toml`) | `~/Library/Application Support/noriba/` |
| クラッシュレポート | `%APPDATA%\noriba\crash-reports\` | `~/Library/Application Support/noriba/crash-reports/` |

`noriba --crash-reports` で、どちらの OS でもクラッシュレポートを一覧できます。

アプリ内ブラウザーのログイン情報・Cookie・キャッシュは、ファイルビューアとは別の場所に保存されます。Windows は `%LOCALAPPDATA%\noriba\browser`、macOS は noriba 専用のウェブサイトデータストアです (デバッグビルドは別のものを使います)。**Settings** (`Ctrl+,` / `⌘,`) の **Web Browser** タブには 2 つの項目があります。

- **Open links in**: `noriba's browser` か `System browser` を選びます。`settings.toml` の `[browser] open_links_in = "noriba"` (または `"system"`) に保存されます。ターミナルのリンクを `Ctrl` / `Cmd` + `Shift` + クリックすると、もう一方で開きます (Markdown や PDF のリンクはこの設定に従います)。
- **Clear browser data...**: 確認のあとで、Cookie・サイトのデータ・キャッシュをすべて消します。すべてのサイトからサインアウトされます。

## キーボードショートカット

アプリのショートカットは、Windows ではすべて `Ctrl+Shift+<キー>`、macOS では `⌘<キー>` です。矢印キーは位置で覚えられます: 左右でターミナル間、上下でプロジェクト間を移動します。

### ターミナル
| Windows | macOS | 動作 |
|---|---|---|
| `Ctrl+Shift+1` … `Ctrl+Shift+9` | `⌘1` … `⌘9` | 現在のプロジェクトの N 番目のターミナルに切り替える |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | `⌘←` / `⌘→` | 前 / 次のターミナル (端まで行くと反対側に戻る) |
| `Ctrl+Shift+T` | `⌘T` | 新しいターミナル (Windows: シェルの選択肢、macOS: ログインシェル) |
| `Ctrl+Shift+W` | `⌘W` | アクティブなターミナルを閉じる (確認あり)。ビューアにフォーカスがあるときはビューアを閉じる |
| `Ctrl+Shift+J` | `⌘J` | 次の入力待ちのターミナルへ移動する |

### プロジェクト
| Windows | macOS | 動作 |
|---|---|---|
| `Ctrl+Shift+↑` / `Ctrl+Shift+↓` | `⌘↑` / `⌘↓` | 前 / 次のプロジェクト (サイドバーで 1 つ上 / 下のタイル。端で折り返す) |
| `Ctrl+Shift+N` | `⌘N` | 新しいプロジェクト |
| `Ctrl+Shift+R` | `⌘R` | アクティブなプロジェクトの名前を変更する |
| `Ctrl+Shift+D` | `⌘D` | アクティブなプロジェクトを削除する (確認あり) |

プロジェクトを並べ替えるには、レールのタイルをドラッグするか、View ▸ Move Project Up / Move Project Down を使います (ショートカットはありません)。

### 表示、設定、クリップボード
| Windows | macOS | 動作 |
|---|---|---|
| `Ctrl+Shift+B` | `⌘B` | サイドバーを折りたたむ / 展開する |
| `Ctrl+Shift+P` | `⌘P` | プレビューのカルーセルを隠す / 表示する |
| `Ctrl+Shift+E` | `⌘E` | ターミナルとファイルビューアの間でフォーカスを移す |
| `Ctrl+,` | `⌘,` | Terminal Settings |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | `⌘C` / `⌘V` | 選択範囲をコピー / 貼り付け |
| `Shift+PageUp` / `Shift+PageDown` | `Shift+PageUp` / `Shift+PageDown` | スクロールバックを 1 画面ずつスクロールする |

補足:
- noriba は `Alt` (Windows) を一切使わないので、`Alt+B` / `Alt+F` / `Alt+D` / `Alt+.` のような readline のキー割り当てはシェルに届きます。macOS では左の `Option` キーが同じキー割り当てのための Meta になります (Terminal Settings の Left / Both / Off、または `settings.toml` の `[keyboard] option_as_meta`。既定は Left)。
- `Ctrl+T`、`Ctrl+W`、`Ctrl+R`、`Ctrl+←/→` 単独には意図的に何も割り当てていないので、PSReadLine / bash / zsh でそのまま使えます。
- Windows のメニューバーはマウス専用です。`Alt` と `F10` はシェルに届きます。

## アーキテクチャ

10 個のプロダクトクレートからなる Cargo ワークスペースです (矢印は依存先を指します):

```
noriba-gui       (bins `noriba` + `noriba-cli`; App state, shared InputRouter, taffy layout, per-OS platform layer)
  ├── noriba-gallery  (design tokens, primitives, composed widgets; `noriba-gallery` showcase bin)
  ├── noriba-render   (OS-neutral Canvas / FontLoader / RenderBackend; Direct2D on Windows, Metal + CoreText on macOS)
  ├── noriba-viewer   (pure Rust: Markdown to HTML, quote format, path resolution, IPC protocol, viewer page, bundled pdf.js)
  ├── noriba-messaging (pure Rust: passcode-derived key, CPace handshake, AEAD frames, mDNS discovery)
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; FakePty for tests)
  ├── noriba-input    (pure Rust: keyboard / mouse encoding)
  ├── noriba-config   (pure Rust: TOML settings / workspace schema, CLI overrides)
  ├── noriba-terminal (pure Rust: VT parser, grid, scrollback, selection)
  └── noriba-dirs     (per-user folders: config, local data, home, downloads)
```

| クレート | 役割 |
|---|---|
| `noriba-gui` | 実行ファイル `noriba` と `noriba-cli`。アプリの状態、共通の InputRouter、taffy によるレイアウト、OS ごとのプラットフォーム層 |
| `noriba-gallery` | デザイントークン、基本部品、組み合わせたウィジェット。ショーケース用の実行ファイル `noriba-gallery` |
| `noriba-render` | OS に依存しない Canvas / FontLoader / RenderBackend。Windows は Direct2D、macOS は Metal + CoreText |
| `noriba-viewer` | 純粋な Rust: Markdown から HTML への変換、引用の書式、パスの解決、IPC プロトコル、ビューアのページ、同梱の pdf.js |
| `noriba-messaging` | 純粋な Rust: パスコードから導出する鍵、CPace のハンドシェイク、AEAD のフレーム、mDNS による発見 |
| `noriba-pty` | portable-pty: Windows は ConPTY、macOS は openpty。テスト用の FakePty |
| `noriba-input` | 純粋な Rust: キーボード / マウスのエンコード |
| `noriba-config` | 純粋な Rust: TOML の設定 / ワークスペースのスキーマ、CLI による上書き |
| `noriba-terminal` | 純粋な Rust: VT パーサー、グリッド、スクロールバック、選択範囲 |
| `noriba-dirs` | ユーザーごとのフォルダー (設定、ローカルデータ、ホーム、ダウンロード) を OS に聞く |

図には `noriba-gui` の直接の依存だけを示しています (たとえば `noriba-config` と `noriba-pty` も `noriba-terminal` に依存しています)。`noriba-terminal`、`noriba-input`、`noriba-config`、`noriba-viewer`、`noriba-messaging` は OS に直接は依存しません (ユーザーごとのフォルダーを OS に聞くのは `noriba-dirs` だけです)。開発専用の `xtask` メンバー (QA ランナー、macOS のアプリバンドルと Windows の MSIX のビルド、README のスクリーンショット撮影キット) はこの依存グラフの外にあります。メッセージループと描画パイプラインは [`docs/architecture.md`](docs/architecture.md) を見てください (英語)。

## 開発とテスト

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings

# Cross-target type checks (no second host needed)
cargo check-mac   # aarch64-apple-darwin, from Windows
cargo check-win   # x86_64-pc-windows-msvc, from macOS

# Widget showcase
cargo run -p noriba-gallery

# QA runner
cargo xtask qa lint                  # validate the docs/qa/*.toml manifests
cargo xtask qa run                   # run every QA gate on this OS; report in target/qa/<run>/report.md
cargo xtask qa run --record <ver>    # same, and store docs/qa/results/<ver>-<os>.json (needs a clean tree)
cargo xtask qa merge <ver>           # verdict over the Windows + macOS records
cargo xtask qa status <ver>          # exit 0 when both OS records pass at the same code
cargo xtask qa bless                 # rewrite this OS's pixel baselines (stored outside the repo)
cargo xtask notices [--check]        # write or check THIRD-PARTY-NOTICES.md
```

QA をすべて実行するには、ライセンスのゲート用に次の 2 つのツールも必要です。

```powershell
cargo install --locked cargo-about@0.9.3 --features cli
cargo install --locked cargo-deny
```

git の履歴を調べる secrets ゲート用に、[gitleaks](https://github.com/gitleaks/gitleaks) も必要です。

```sh
winget install Gitleaks.Gitleaks     # Windows
brew install gitleaks                # macOS
```

- `check-mac` / `check-win`: もう一方の OS のマシンがなくても、相手側のターゲットの型チェックができます (Windows から `aarch64-apple-darwin`、macOS から `x86_64-pc-windows-msvc`)。
- `noriba-gallery`: ウィジェットを単体で確認するショーケースです。
- QA ランナー: `qa lint` は `docs/qa/*.toml` のマニフェストを検証し、`qa run` はこの OS の QA ゲートをすべて実行して `target/qa/<run>/report.md` にレポートを書きます。`--record <ver>` を付けると結果を `docs/qa/results/<ver>-<os>.json` に保存します (作業ツリーがクリーンである必要があります)。`qa merge` は Windows と macOS の記録をまとめて判定し、`qa status` は両 OS の記録が同じコードで合格していれば終了コード 0 を返します。`qa bless` はこの OS のピクセル比較の基準画像を書き直します (リポジトリの外に保存)。

QA の項目は領域ごとのマニフェスト ([`docs/qa/`](docs/qa/)) にあり、実際のテストに紐づいています。OS のイベントは本物のウィンドウプロシージャ (Windows) や本物の `NSApplication` / `NSWindow` (macOS) に対して合成し、ピクセルスナップショットは Direct2D と Metal の両方で実行します。リリースは **Gate 1** (`qa run --record` が両 OS で合格し、`qa status` が 0 で終了する) と **Gate 2** (ブランチ全体のコードレビュー) を通ったときに完了です。

## ドキュメント

以下はすべて英語です。

- 開発者向けガイドと守るべき不変条件: [`CLAUDE.md`](CLAUDE.md)
- リリース履歴: [`docs/history.md`](docs/history.md)
- 脆弱性の報告のしかたと、noriba が何から守るか: [`SECURITY.md`](SECURITY.md)、[`docs/security/threat-model.md`](docs/security/threat-model.md)
- これから取り組む作業 (不具合・機能追加・性能改善): [GitHub Issues](https://github.com/tablyrocks/noriba/issues)
- 長期の構想 (日本語): [`docs/vision.md`](docs/vision.md)
- ロードマップ v2 (2026-10-18 に凍結、経緯の記録として残す): [`docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md`](docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md)
- 中核の設計: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](docs/superpowers/specs/2026-09-05-noriba-design.md)
- UI のアーキテクチャ: [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md)
- macOS 対応: [`docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md`](docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md)
- ファイルビューア: [`docs/superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`](docs/superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)
- PDF ビューア: [`docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`](docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md)
- ターミナル間メッセージング: [`docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md)、送信者のヘッダ: [`docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md)
- ソースコードの表示: [`docs/superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md`](docs/superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md)
- ビューアのジャンプと検索: [`docs/superpowers/specs/2026-10-20-noriba-v0.5.14-viewer-goto-find-design.md`](docs/superpowers/specs/2026-10-20-noriba-v0.5.14-viewer-goto-find-design.md)
- リモートのターミナルの表示: [`docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md`](docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md)、返事の入力: [`docs/superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md`](docs/superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md)、リモートスクロールバック: [`docs/superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md`](docs/superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md)
- サイドバーのレール: [`docs/superpowers/specs/2026-10-21-noriba-v0.5.16-sidebar-rail-design.md`](docs/superpowers/specs/2026-10-21-noriba-v0.5.16-sidebar-rail-design.md)、アニメーション: [`docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md`](docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md)、ステータスドット: [`docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md`](docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md)
- トレイステータス: [`docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md`](docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md)
- 画像ビューア: [`docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md`](docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md)
- Mermaid 図の描画: [`docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md`](docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md)
- ターミナルの作成と終了 CLI: [`docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md`](docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md)
- ADR: [`docs/adr/`](docs/adr/)

## バージョン番号

noriba のバージョン番号は `A.B.C` の形です。Semantic Versioning には従っていません。

- **C** は、不具合を修正し、機能は変えないリリースで上がります。
- **B** は、機能を追加または変更するリリースで上がります。
- **A** は、大きなリリースで上がります。

**B** のリリースでは、`noriba-cli` のコマンド、設定ファイル、メッセージングの通信形式が変わることがあります。たとえば v0.14.0 ではメッセージングの接続手順が変わり、それより古いバージョンとは通信できません。こうした変更があるリリースでは、[`docs/history.md`](docs/history.md) のリリースノートにその旨を書きます。

## ロードマップ

これから取り組む作業は [GitHub Issues](https://github.com/tablyrocks/noriba/issues) で管理しています。

不具合の報告や要望は Issue でお寄せください。Pull Request は現在受け付けていません。将来は受け付ける予定です ([`CONTRIBUTING.md`](CONTRIBUTING.md))。

## ライセンス

Copyright 2026 Tably Inc.

noriba は [Apache License, Version 2.0](LICENSE) で公開しています。[`NOTICE`](NOTICE) もあわせてご覧ください。特に断りのない限り、noriba に取り込むために送っていただいた貢献も、追加の条件なしに同じライセンスで提供されるものとします (ライセンスの第 5 条)。

バイナリに含まれる Rust クレートと同梱物のライセンスは [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) にまとめています。

v0.5.8 から v0.14.0 までのタグには、pdf.js に付属する Liberation Sans 1.07.4 のフォントが入っています。このフォントは上記のライセンスではなく、フォント例外付きの GNU GPL v2 です (それらのタグの `crates/noriba-viewer/assets/pdfjs/standard_fonts/LICENSE_LIBERATION`)。それより後の版は Liberation Sans 2.1.5 (OFL-1.1) を使っています。これらのタグのバイナリは公開していません。ご自身でビルドして他の人に渡す場合は、中のフォントにそのライセンスが適用されます ([ADR 0047](docs/adr/0047-license-allow-list-and-third-party-notices.md))。

Windows 版には Windows Terminal のコンソールホスト (`conpty.dll` と `OpenConsole.exe`、MIT、Copyright (c) Microsoft Corporation、`crates/noriba-pty/conpty/LICENSE` 参照) を同梱しています。noriba は起動時にこれを `%LOCALAPPDATA%\noriba\conpty\<version>\` に書き出してセッションをその上で動かし、OSC 7501 の probe などへのターミナルの返事が実行中のプログラムに届くようにしています。そのホストがマシンの事情 (AppLocker やウイルス対策の `%LOCALAPPDATA%` 実行制限) で起動できないときは、`NORIBA_INBOX_CONPTY=1` を設定すると従来の `conhost.exe` を使います。
