# 設計仕様書: README スクリーンショットの撮影キット

- **Issue**: #405: Tooling: a re-runnable kit to stage and capture the README screenshot
- **ステータス**: 承認済み (2026-12-22)
- **日付**: 2026-12-22
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:tooling, area:docs

## 1. 背景と課題

README (`README.md` / `README.ja.md`) には画像が 1 枚もない。初めて訪れた人は、インストールする前に noriba がどんな画面なのかを知ることができない。OSS 公開 (#361) を控えて、README の最初の 1 枚が noriba の第一印象になる。

ほしいのは、見た人が「私も noriba を使ってみよう」と思える 1 枚である。題材は、サイドバーにタスクの一覧が出ていて、複数のターミナルで AI エージェントが手分けして実装を進めている途中の場面。noriba の見た目はリリースのたびに変わるので、同じ構図で何度でも撮り直せることも求める。

## 2. ゴールと非ゴール

### ゴール

1. **本物で撮る**: 画面に映るのは、本物の Claude Code が `noriba-subagent-driven-development` スキル (以下 SDD) で本当に実装している様子である。サイドバーの一覧も、SDD の controller が `sdd plan` / `sdd progress` で出したものを使う。作り物の出力は流さない。
2. **構図 (洋一郎さんが選んだ案 A「全部入り」)**: 1 つのウィンドウに次を収める。
   - サイドバー: プロジェクト `todo-app` のターミナル一覧と状態のドット (作業中の青い回転、入力待ちの黄色など、その時の本物の状態)。下部に SDD の進み具合の一覧 (`✅` / `🔄` / `⬜`)。
   - プレビュー: 実装役・レビュー役・テストの watch など、ほかのターミナル。
   - メインのターミナル: controller の Claude Code。
   - ビューア: 実装計画書の Markdown。
3. **テーマ**: アプリのテーマは Dark Pro (`pro-dark`)。
4. **題材**: 小さな TypeScript の TODO アプリに「タグ機能」を実装する。
5. **撮り直せるキット**: サンプルアプリ・計画書・撮影用の noriba 環境・撮影用の Claude Code 設定を 1 つのコマンドで用意し、撮影用の noriba を起動できる。キットはリポジトリに置く。
6. **プライバシー**: 洋一郎さんの普段のプロジェクト名・ホスト名 (Windows)・ユーザー名・メールアドレス・パスコードが画像に映らない。エージェントは洋一郎さんの普段の Claude Code 設定 (`~/.claude` のグローバル指示・メモリ・ステータスライン) ではなく、撮影専用の Claude Code 設定で動く (洋一郎さんが選んだ案)。画面のやり取りは英語になる。
7. **README への掲載**: 撮った画像を `README.md` と `README.ja.md` の冒頭に載せる。

### 非ゴール

- シャッターの自動化 (状態がそろった瞬間の検知と自動撮影)。撮る瞬間は人が選ぶ (洋一郎さんが選んだ進め方)。
- macOS で撮った画像。キットは両 OS で動くが、今回の撮影は Windows で行う。macOS ではホスト名を隠せない (5.6)。
- 機能ごとの画像を何枚も並べた README の作り直し。今回は冒頭の 1 枚だけ。
- noriba 本体 (product crates) の変更。
- SDD の最後まで (Finish) を走らせること。撮影が済んだら、その実行は途中で止めてよい。

### アンチゴール (技術的には動いても失敗とみなすもの)

- ターミナルの中身が台本どおりの作り物になっている。実在の製品 (Claude Code) の画面を作り物で見せることになる。
- 画像に洋一郎さんのユーザー名、メールアドレス、社内のプロジェクト名、ホスト名、パスコード、日本語の応答や顔文字 (普段の Claude Code の設定から来るもの) が映っている。
- キットを走らせると、洋一郎さんがインストールして使っている noriba の設定・ワークスペース・パスコード、または普段の `~/.claude` が読まれたり書き換えられたりする。

## 3. アーキテクチャとアプローチ検討

### 3.1 何を見せるか (洋一郎さんが選んだもの)

| 論点 | 検討した案 | 選んだ案 |
| :--- | :--- | :--- |
| 中身 | A. 本物のエージェント / B. 台本どおりのシーン | A。B は実在の製品の画面を作り物で見せることになる |
| 構図 | A. 全部入り / B. エージェントが主役 (ビューアなし) / C. 計画書と並べる (プレビューなし) | A。noriba ならではの要素を 1 枚で伝える |
| テーマ | Light Sky / Dark Pro / Dark Ocean / Dark Cool | Dark Pro |
| 題材 | a. TS の TODO アプリにタグ機能 / b. Rust の CLI / c. noriba 自身の Issue | a。誰が見ても何をしているかわかる |
| Claude Code の設定 | a. 撮影専用の設定 (`CLAUDE_CONFIG_DIR`、初回にログイン 1 回) / b. 普段の `~/.claude` のまま | a。グローバル指示 (日本語・顔文字・呼び名) が画像に出る心配をなくす |

### 3.2 どう仕立てるか

| 案 | 内容 | 得失 |
| :--- | :--- | :--- |
| 1. 一回きりの手作り | 一時フォルダーで手で用意して撮る | 速いが、撮り直すたびに一から作り直す |
| **2. 撮り直せるキット (選択)** | 用意と起動をコマンドにしてリポジトリに置く。SDD の開始とシャッターは人 | 撮り直しが「準備 → 起動 → SDD 開始 → 撮影」で済む |
| 3. シャッターまで自動 | 2 に加えて、そろった瞬間を検知して撮る | 本物のエージェントは毎回動きが違い、判定が難しい。結局は人が選び直す |

### 3.3 キットの実装方式 (Claude の判断)

| 案 | 得失 |
| :--- | :--- |
| **`cargo xtask screenshot` (推奨・採用)** | リポジトリの開発用コマンドは xtask にまとまっている (`qa` / `bundle`)。Rust なので両 OS でそのまま動き、単体テストが書ける。設定ファイルは `noriba-config` の型と `save_atomic` で書くので、本体と形式がずれない |
| PowerShell / sh のスクリプト 2 本 | 手軽だが OS ごとに 2 本保守することになり、`settings.toml` / `workspace.toml` を手書きすると本体のスキーマが変わったときに気づけない |

xtask は今は product crate に依存していない。`noriba-config` (pure Rust、最下層) への path 依存を足す。依存の向きは下向きのままで、product crate から xtask への依存は生じない (`.agents/rules/architecture.md` の「xtask は product graph の外」は保たれる)。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: 開発用プロファイルの資格情報、撮影用 Claude Code 設定のログイン情報、プロセス起動と環境変数)`

本体のコードには触れないが、キットは次のことをするので確認する。

1. **noriba のパスコード**: SDD はメッセージングを使うので、プロジェクト `todo-app` にパスコードが要る。キットは実行ごとに本体の生成器 (`passcode_policy::generate_passcode`、ハイフンを含む 23 文字) でパスコードを作り (`passcode_policy` を満たすことをテストで確かめる)、撮影用プロファイルの `workspace.toml` に平文で書く。noriba は起動時にそれを資格情報ストアへ移す (v0.13.0 の移行)。開発用プロファイルの資格情報は `noriba-dev/passcode/<uuid>` (Windows) / 開発用の keychain item (macOS) に分けて保存されるので、インストール版の noriba のパスコードには触れない。
   - 監査: キットがインストール版の設定フォルダー (`%APPDATA%\noriba` など) と普段の `~/.claude` を一切読み書きしないこと。パスコードを標準出力やログに出さないこと。
2. **撮影用 Claude Code 設定のログイン情報**: 撮影用の設定フォルダーには、初回ログインで Claude Code がログイン情報を保存する (Windows ではフォルダー内のファイル)。そのため、設定フォルダーはユーザーごとのフォルダー (5.2 の `<state>`) に置く。`C:\` 直下には置かない。`C:\` 直下に新しく作ったフォルダーは、ほかのローカルユーザーも読めるため。
3. **プロセス起動**: `launch` は先に `cargo build -p noriba-gui --bins` で `noriba` と `noriba-cli` をビルドし、そのあと `target/debug` の `noriba` を直接起動する。環境変数は次のようにする。
   - `NORIBA_DEV_PROFILE=<state>\profile`
   - `CLAUDE_CONFIG_DIR=<state>\claude`
   - `CLAUDE_ENV_FILE=<state>\claude\noriba-env.sh`: `prepare` が書くスクリプトで、Claude Code が Bash ツールのコマンドの前に読み込み、`PATH` の先頭に `target/debug` を足す。エージェントが呼ぶ `noriba-cli` はこれで同じビルドのものになる。
   - `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` (Windows のみ): PowerShell ツールは上のスクリプトを読み込まないので、切っておく。
   - `PATH`: 先頭に `target/debug` を足す。このフォルダーは xtask 自身のビルド先 (`target/xtask`) ではない。これがシェルに届くのは macOS だけである。Windows では portable-pty がシェルの `PATH` をレジストリから組み立て直すので、`PATH` を足すだけでは届かない。
   - `COMPUTERNAME=demo-pc` (Windows のみ)
   - 起動元から引き継いだ `CLAUDE*`、`ANTHROPIC*`、`NORIBA_TERMINAL_ID`、`NORIBA_IPC` は取り除く。起動元の Claude Code のセッション情報や API キー、外側の noriba との結び付きを持ち込まないため。
   - Windows で `CLAUDE_CONFIG_DIR` がユーザー環境変数としてレジストリに保存されていたら、起動せずに止まる。シェルで撮影用の値が置き換わってしまうため。

   引数は固定で、利用者の入力をシェル経由で渡さない (`std::process::Command` に直接渡す)。
   - 監査: シェルを介さずに起動していること。`NORIBA_DEV_PROFILE` に絶対パスを渡していること (相対パスだと debug ビルドでも無視され、インストール版のデータを使ってしまう)。noriba が起動するシェルとエージェントに上の環境が引き継がれること (Windows の `PATH` を除く)。
4. **リリースビルドでは開発用プロファイルが効かない**: `NORIBA_DEV_PROFILE` は debug ビルドだけが読む。`launch` は必ず debug ビルドを起動する。
5. **共有のデモフォルダー (受け入れるリスク)**: `<dir>` (`C:\noriba-demo` / `/tmp/noriba-demo`) は共有の場所で、権限を本人だけに絞らず、持ち主も確かめない。中のサンプルとスキル (`<dir>/todo-app/.claude/skills/`) はエージェントが従う指示なので、ほかのローカルアカウントが先にフォルダーを作ると書き換えられうる。noriba の利用者は 1 人 1 台の PC なので受け入れ、手順書は 1 人で使う PC を前提にする。git のフックは働かず、リンクのフォルダーは拒む。

## 5. 詳細設計

### 5.1 キットの置き場所 (リポジトリ内)

```
xtask/src/screenshot/        # cargo xtask screenshot のコード (mod.rs, prepare.rs, launch.rs など)
xtask/screenshot-kit/        # コピー元の素材 (ビルドには含めない)
  todo-app/                  # サンプルの TODO アプリ (下記 5.3)
docs/assets/readme-screenshot.png   # 撮った画像
docs/readme-screenshot.md    # 撮り直しの手順書 (英語)
```

### 5.2 コマンドとフォルダー

`cargo xtask screenshot <prepare|launch|clean> [--dir <絶対パス>] [--force] [--all]`

フォルダーは 2 か所に分ける。

- **`<dir>` (画面に映るサンプルのリポジトリの親)**: 既定は Windows が `C:\noriba-demo`、macOS が `/tmp/noriba-demo`。Claude Code やシェルのプロンプトは作業フォルダーの絶対パスを表示するので、ユーザー名を含まない場所にする (`%TEMP%` は `C:\Users\<ユーザー名>\...` なので使わない)。中身はサンプルのリポジトリだけで、秘密は置かない。macOS の `/tmp` は `/private/tmp` の別名で、ユーザー名は入らない。
- **`<state>` (撮影用の設定。パスにはユーザー名が入る)**: Windows は `%LOCALAPPDATA%\noriba-screenshot`、macOS は `~/Library/Application Support/noriba-screenshot`。中身は `profile/` (noriba の開発用プロファイル) と `claude/` (撮影用の Claude Code 設定)。

どのコマンドも、`<dir>` と `<state>` が同じか、片方がもう片方の中にある場合と、どちらかがリンク (シンボリックリンクやジャンクションなど) の場合は止まる。`prepare` と `launch` は、`<state>/claude` がリンクの場合も、何も消したり書いたりする前に止まる (リンク先の利用者自身の Claude Code 設定を壊さず、使わないため)。

各コマンドの動き:

- **`prepare`**:
  1. `<dir>` が空でなければ止まる。`--force` を付けると消してから作り直すが、消すのは `<dir>` に目印ファイル `.noriba-screenshot-kit` があるときだけ。目印がなければ `--force` でも消さない。
  2. `xtask/screenshot-kit/todo-app` を `<dir>/todo-app` にコピーする。`git init` して最初のコミットを作り、`feature/tags` ブランチに切り替える。作者は固定の `noriba demo <demo@example.invalid>` で、洋一郎さんの git 設定の名前やメールは使わない。エージェントがあとでコミットするので、この名前と `commit.gpgsign=false` はリポジトリのローカル設定にも書く。`prepare` が動かす git は、システムとユーザーの git 設定も git フックも使わない (`GIT_CONFIG` などの引き継いだ変数も取り除く)。
  3. `<state>/profile` を作り直す (前回の noriba のプロファイルは消す)。前回のプロファイルがあれば、何かを消す前に、その `todo-app` のパスコードの資格情報の案内を `clean` と同じ形で表示する。
  4. `<state>/profile/config/noriba/settings.toml` を書く。
     - `[appearance] theme = "pro"`、`mode = "dark"`。
     - ターミナルの配色は既定の `noriba-dark` (Pro 専用の配色はない)。
     - ウィンドウの位置と大きさ。目安は 1600 × 1000 で、`WindowGeometry` は Windows では物理ピクセル、macOS ではポイント。
     - ほかは既定値。
  5. `<state>/profile/config/noriba/workspace.toml` を書く。
     - **`todo-app`**: アクティブなプロジェクト。パスコード付きで、プレビューを表示する。ターミナルは 2 つで、どちらも作業フォルダーは `<dir>/todo-app`。
       - `controller`: ビューアに計画書 `docs/plan/tags.md` を開いた状態。
       - `tests`
     - **`blog` と `api-server`**: プロジェクトのレールにタイルが並ぶように足す。飾りではなく実在するプロジェクトで、それぞれシェルが 1 つ、作業フォルダーは `<dir>`。
     - **General** (既定のプロジェクト) は本体の決まりどおりに置く。
     - シェルは Windows が PowerShell 7 (なければ 5)、macOS がログインシェル。
  6. `<dir>/todo-app/.claude/skills/` (プロジェクトのスキル) に、リポジトリの `skills/` にある noriba のスキル (`noriba-subagent-driven-development`、`noriba-list`、`noriba-terminal`、`noriba-messaging` など全部) を毎回コピーする。最初のコミットのあとにコピーし、`.git/info/exclude` に `.claude/` を足して、エージェントがコミットしないようにする。SDD の作業フォルダー `.superpowers/` も同じファイルで除外し、SDD がその扱いを聞かないようにする。以前の `prepare` が残した `<state>/claude/skills/` は消す。これで、スキルと同じビルドの `noriba-cli` の版がそろう。`<state>/claude` のログイン情報は残すので、ログインは最初の 1 回だけで済む (macOS のログイン情報は Keychain にあるので、`clean --all` の前に撮影用の Claude Code で `/logout` する)。あわせて `<state>/claude/noriba-env.sh` (4.3) を書く。
  7. 次にやることを表示する (`launch` のコマンドと手順書のパス)。パスコードは表示しない。
- **`launch`**: 4.3 のとおり、ビルドしてから環境変数を付けて起動する。引き継いだ `GIT_AUTHOR_NAME` / `GIT_AUTHOR_EMAIL` / `GIT_COMMITTER_NAME` / `GIT_COMMITTER_EMAIL` は取り除く (デモのリポジトリの作者より優先されるため)。ビルドでは `CARGO_TARGET_DIR` に加えて `CARGO_BUILD_TARGET` と `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS` も取り除く。前面で待ち、noriba を閉じると終わる。`prepare` 済み (目印ファイル、`<state>/profile`、`noriba-env.sh` がある) でなければ止まる。
- **`clean`**: 目印ファイルがある `<dir>` と、`<state>/profile` を消す。`<state>/claude` (ログイン情報) は残す。`--all` を付けると `<state>` も丸ごと消す。目印がなくても空の `<dir>` は消す (撮影用 noriba のシェルがつかんでいて、空のフォルダーだけが残ることがあるため)。目印ファイルは中身をすべて消したあと最後に消すので、削除が途中で失敗しても、キットは自分のフォルダーとして扱い続けられる。中身があって目印のない `<dir>` なら、何も消さずに止まる。資格情報ストアに残る `noriba-dev/passcode/<uuid>` は消さず、その名前を表示して手で消す方法を知らせる。macOS の開発用 keychain item は、ほかの開発用プロファイルのパスコードも入っているので、キットからは触らない。

### 5.3 サンプルの TODO アプリ

- **依存パッケージなし**: Node.js 23.6 以降 (型注釈をそのまま実行できる版。手元は v24.18.0) の `node --test` でテストする。`npm install` もネットワークも要らない。
- **中身の目安** (それぞれ数十行):
  - `src/todo.ts`: Todo の型と、追加・完了・削除。
  - `src/store.ts`: JSON ファイルへの保存。
  - `src/cli.ts`: `todo add` / `todo list` / `todo done`。
  - `test/*.test.ts`
- **`CLAUDE.md` (英語)**: SDD の Project Profile はここから作られる。SDD の Phase 0 で質問が出ないよう、次のことを先に書いておく。
  - 検証コマンド (`npm test` = `node --test`)。
  - 規約。
  - 作業はすべて英語で行うこと。
  - 秘密のない公開サンプルであること (Non-Work の宣言)。
  - ブランチは `feature/tags`、ベースは `main`。
  - リモートも PR もないこと。
- **`docs/plan/tags.md`**: `superpowers:writing-plans` の形の実装計画書 (英語)。タスクは 5 つ前後で、タスク名は進み具合の一覧に収まるよう短くする。
  1. タグのモデル
  2. タグの追加と削除
  3. タグでの絞り込み
  4. `todo list` でのタグ表示
  5. README の更新
- **タグ機能の実装は入れない**: キットにはタグ機能を実装したコードを入れず、エージェントが毎回本当に実装する。

### 5.4 撮影の手順 (`docs/readme-screenshot.md`)

1. `cargo xtask screenshot prepare` を実行し、続けて `cargo xtask screenshot launch` を実行する。
2. 初めてのときだけ: `controller` ターミナルで `claude` を起動し、撮影用の設定でログインする。
3. `tests` ターミナルで `node --test --watch` を動かす。
4. `controller` ターミナルで `claude` を起動し、`docs/plan/tags.md` で SDD を始める。残りの質問が出たら答える。
5. 次の 3 つがそろう瞬間を待つ。
   - 一覧に `✅` が 2 つほど並んでいる。
   - `🔄` の行がある。
   - プレビューに実装役とレビュー役が映っている。
6. ウィンドウを撮る (Windows は `Win+Shift+S` のウィンドウ切り取り、macOS は `⌘⇧4` のあと Space)。
7. **公開前の確認**: 次のものが映っていないこと。
   - ユーザー名、メールアドレス、組織名、ホスト名、パスコード
   - 社内のプロジェクト名
   - 日本語の応答や顔文字

   Claude Code の起動時の表示 (アカウントの情報) は、作業が進んでスクロールで消えてから撮る。
8. `docs/assets/readme-screenshot.png` を差し替える。撮り終えたら SDD を止め、noriba を閉じて `cargo xtask screenshot clean` を実行する。

### 5.5 README への掲載

- `README.md` と `README.ja.md` の冒頭の紹介文のすぐ下に画像を置く。
- 代替テキストは場面の説明にする。英語版は英語、日本語版は日本語。
- `docs/README.md` (docs の地図) に手順書を足す。
- `CLAUDE.md` のコマンド早見表に `cargo xtask screenshot` を足す。

### 5.6 Win / Mac の差

- 次の点が違い、コードは `cfg` で分ける。
  - 既定のフォルダー
  - シェル
  - 撮影のキー操作
  - `COMPUTERNAME` の上書き (Windows のみ)
  - `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` と、保存された `CLAUDE_CONFIG_DIR` の確認 (Windows のみ)
  - `prepare` と `clean` が表示する資格情報の案内 (Windows は `cmdkey` のコマンド、macOS は開発用 keychain item に触れない旨)
- **ホスト名**: noriba が届けるメッセージの見出し `[noriba msg from <role>@<host> <id>]` にはホスト名が入る。
  - Windows: ホスト名を環境変数 `COMPUTERNAME` から読むので、`launch` が `demo-pc` に上書きすれば隠せる。
  - macOS: `gethostname` から読むので、本体を変えずには隠せない。手順書に「macOS で撮るとホスト名が映る」と書く。

### 5.7 実装中の変更

承認後、実装とレビューの中で次のように変えた。

| 変更 | 理由 |
| :--- | :--- |
| `noriba-cli` は `CLAUDE_ENV_FILE` のスクリプトでエージェントに渡す | Windows では portable-pty がシェルの `PATH` をレジストリから組み立て直すので、`PATH` の先頭に足すだけではインストール版が使われる |
| Windows では `CLAUDE_CODE_USE_POWERSHELL_TOOL=0` | PowerShell ツールは上のスクリプトを読み込まない |
| 引き継いだ `CLAUDE*` と `ANTHROPIC*` を取り除く | 起動元のセッション情報を撮影用に漏らさない。API キーや接続先が撮影用のログインを置き換えないようにする |
| 保存された `CLAUDE_CONFIG_DIR` があれば起動しない | シェルで撮影用の設定フォルダーが置き換わる |
| デモのリポジトリに作者と `commit.gpgsign=false` を書く | エージェントのコミットに利用者の名前やメールが入らず、署名もされないようにする |
| `prepare` の git はフックとユーザーの git 設定を使わない | 利用者の環境の処理や設定が撮影用のリポジトリに入らないようにする |
| スキルは `<state>/claude` ではなく `<dir>/todo-app/.claude/skills/` に置く | SDD がワーカーに渡すメッセージにはスキルのパスが入る。`<state>` のパスにはユーザー名があり、撮影の画面に映る |
| リンクのフォルダーと、重なる `<dir>` / `<state>` を拒む | 意図しない場所を書き換えたり消したりしない |
| パスコードは本体の生成器の 23 文字 (ハイフンを含む) | 本体と同じ生成器を使い、ポリシーを満たす |
| 目印ファイルは最後に消し、目印のない空の `<dir>` は消す | 削除が途中で失敗しても、もう一度 `clean` できる |
| `prepare` と `launch` はリンクの `<state>/claude` を拒む | リンク先 (`~/.claude` など) のスキルを消したり、その設定でデモを動かしたりしない |
| デモのリポジトリで `.superpowers/` も除外する | SDD が Phase 0 でその扱いを聞かないようにする |
| `prepare` の git は `GIT_CONFIG` も取り除く | `git config` がそのファイル (利用者のもの) に書いてしまう |
| `launch` は `GIT_AUTHOR_*` / `GIT_COMMITTER_*` を取り除く | エージェントのコミットに利用者の名前やメールが入る |
| ビルドで `CARGO_BUILD_TARGET` と `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS` を取り除く | 古い `noriba` が起動したり、開発用プロファイルが効かずインストール版のデータを使ったりする |
| `prepare` も、置き換えるプロファイルの資格情報の案内を、何かを消す前に表示する | `prepare` を繰り返すと、案内のないまま資格情報が残る |

## 6. 検証戦略

- **xtask の単体テスト** (TDD、temp ディレクトリで hermetic。`<dir>` と `<state>` は引数で差し替える):
  - `prepare` について:
    - 決まったファイルを作る。
    - `settings.toml` / `workspace.toml` を `noriba-config` の `load` で読み戻すと、テーマが `pro-dark`、アクティブなプロジェクトが `todo-app`、そのパスコードが `passcode_policy` を満たす。
    - 空でない `<dir>` で止まる。目印のない `<dir>` は `--force` でも消さない。
    - `<state>/claude` のログイン情報を残し、スキルは `<dir>/todo-app/.claude/skills/` に入れて git に含めない。
    - 作ったリポジトリのコミットの作者が固定の名前で、ブランチが `feature/tags` になっている。
  - 既定の `<dir>` にホームのパスやユーザー名が含まれない。
  - `launch` は、プロセスを起動せずに組み立てた `Command` の値を確かめる。
    - `NORIBA_DEV_PROFILE` と `CLAUDE_CONFIG_DIR` が `<state>` の下の絶対パスになっている。
    - `PATH` の先頭が `target/debug` (`target/xtask` ではない) になっている。
    - Windows では `COMPUTERNAME=demo-pc` が入っている。
- **サンプルアプリ**: キットの素材のままで `node --test` が通る。Node がない環境ではスキップする。
- **型検査**: `cargo check-win` / `cargo check-mac`、`cargo fmt --all --check`。
- **実地**: Windows で手順書どおりに撮影まで通す。撮れた画像を洋一郎さんが見て、次のことを確かめる。
  - 構図 A・Dark Pro になっている。
  - 5.4 の 7 の確認を満たしている。
  - エージェントのやり取りが英語になっている。
- **QA マニフェスト**: 追加しない。開発用のツールで、製品の振る舞いを変えないため。

## 7. ADR の要否

なし。xtask に `noriba-config` への依存を足すのは開発用ツールの中の判断で、依存の向き・境界・保存形式・セキュリティモデルは変わらない。

## 8. レビューと承認ゲート

- この仕様書を洋一郎さんがレビューし、承認してからコミットし、`noriba-plan` に進む。
- 撮れた画像は、README に載せる前に洋一郎さんが確認する。
