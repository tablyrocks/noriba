# 設計仕様書: 依存と同梱物のライセンス監査、サードパーティの表記 (#363)

- **Issue**: #363: Tooling: audit dependency and bundled-asset licenses and ship third-party notices with the binaries (親: #361)
- **ステータス**: 承認済み (2026-12-22)
- **日付**: 2026-12-22
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:tooling (xtask, bundle, QA), noriba-config / noriba-gui のフォルダー解決 (新クレート `noriba-dirs`)

## 1. 背景と課題

noriba は Apache-2.0 単独で公開する ([ADR 0045](../../adr/0045-apache-2-0-alone-copyright-tably.md), #362)。配るバイナリには、外部クレート約 200 個と、手で入れた同梱物 (フォント、pdf.js、Mermaid、highlight.js、ConPTY、WebView2Loader、パスコードの禁止リスト) が入っている。2026-12-22 に調べた今の状態:

- **依存クレートのライセンスを確かめる仕組みがない。** `deny.toml` がないので、`cargo deny check licenses` は全部を「許可されていない」と判定する。中身はほとんどが MIT / Apache-2.0 / BSD / Zlib / Unicode / CC0 / Unlicense で、GPL 系はない。許可リストに合わないのは `option-ext` 0.2.0 (MPL-2.0) の 1 つだけで、`dirs` 6 → `dirs-sys` 0.5 を経由して入っている。
- **配布物に表記がない。** MSIX (`xtask/src/bundle/msix/mod.rs` の `build_layout`) に入るのは、`noriba.exe`、`noriba-cli.exe`、ロゴ、`AppxManifest.xml` だけ。macOS の `.app` (`xtask/src/bundle/mod.rs`) も、バイナリ 2 つとアイコンだけ。どちらにも `LICENSE` も `NOTICE` も表記も入っていない。
- **同梱物の表記が足りない。**
  - `crates/noriba-viewer/assets/mermaid.min.js` (Mermaid 11.17.2) は esbuild で d3、DOMPurify、KaTeX、cytoscape などをまとめた 1 ファイルなのに、`LICENSE-mermaid` は Mermaid 本体の分しかない。
  - `noriba.exe` には `webview2-com-sys` 0.39.1 の `WebView2LoaderStatic.lib` (Microsoft WebView2 SDK) が静的リンクで入るが、クレートの `license = "MIT"` は SDK のライセンスを表していない。
- **Issue の項目 3 (`NoribaBrandGlyphs.ttf` の出どころ) は済んでいる。** #90 で `crates/noriba-gallery/assets/NOTICES.md` に書かれていた。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. **例外なしの許可リスト。** `deny.toml` の `[licenses]` を Apache-2.0 と両立するライセンスだけで書き、`exceptions` は一つも置かない (洋一郎さんの選択)。
2. **`dirs` をやめる。** 唯一の MPL-2.0 (`option-ext`) は `dirs` から来ているので、同じ処理を新クレート `noriba-dirs` で自前で実装する (洋一郎さんの選択、§3.2)。
3. **表記を生成してコミットする。** 依存クレートの表記は cargo-about で作り (洋一郎さんの選択、§3.3)、同梱物の表記は xtask が手書きの一覧から付け足して、ルートの `THIRD-PARTY-NOTICES.md` にする。ソースからビルドした人はリポジトリで読める。
4. **配布物に入れる。** `cargo xtask bundle` が、MSIX のルートと `.app/Contents/Resources/` に `LICENSE`、`NOTICE`、`THIRD-PARTY-NOTICES.md` を入れる (洋一郎さんの選択、§3.1)。
5. **リリースのたびに確かめる。** `cargo xtask qa` に新しいゲート `licenses` を足す。中身は `cargo deny check licenses` と、コミットされた表記が最新かどうかの確認。

### 非ゴール

- アプリの中から表記を開く機能 (メニュー、`noriba-cli`)。ストア配布を始めるときに別の Issue にする (§3.1)。
- `cargo deny` の `advisories` / `bans` / `sources` のチェック。#363 はライセンスだけを扱う。
- `noriba-gallery` のショーケースのバイナリと `xtask` の表記。どちらも配布しない (ただし許可リストの確認には含める、§5.3)。
- CI。#361 で範囲外にしてある。

### アンチゴール (技術的には動いても失敗とみなすもの)

- `dirs` を外したせいで、設定、ローカルデータ、ダウンロードのフォルダーが 1 つでも今と違う場所になること。既存のユーザーの設定が読めなくなる。
- 表記に漏れがあるのに `licenses` ゲートが通ること (たとえば静的リンクの WebView2Loader や、Mermaid に入っているライブラリ)。
- ソースからビルドするだけの人に、cargo-about や cargo-deny のインストールを求めること。

## 3. アーキテクチャとアプローチ検討

### 3.1 表記をどこで見られるようにするか (洋一郎さんが選んだもの: 1)

| 案 | 内容 | 判断 |
|---|---|---|
| **1. 配布物にファイルで入れる** | MSIX と `.app` に表記のファイルを入れ、リポジトリにもコミットする | **採用**。今の配布手段は MSIX と `.app` だけなので、そこで「バイナリと一緒に表記を渡す」条件を満たせる |
| 2. 1 + アプリの中から開く | 表記をバイナリに埋め込み、メニューか `noriba-cli` からビューアで開く | 見送り。UI の作業が増える。ストア配布のときに別の Issue にする |
| 3. リポジトリに置くだけ | 配布物には入れない | 不採用。配布物に表記が付かず、ライセンスの条件を満たしにくい |

### 3.2 `option-ext` (MPL-2.0) をどうするか (洋一郎さんが選んだもの: `dirs` を外し、新クレート `noriba-dirs`)

| 案 | 内容 | 判断 |
|---|---|---|
| 例外として受け入れる | `deny.toml` で `option-ext` だけを MPL-2.0 で許可する | 不採用。例外を作りたくない (洋一郎さん) |
| MPL-2.0 を許可リストに入れる | 一番簡単 | 不採用。これから入る MPL のクレートも黙って通ってしまう |
| `dirs` を外し、環境変数と標準ライブラリだけで書く | `%APPDATA%`、`%LOCALAPPDATA%`、`std::env::home_dir()`、ダウンロードは「ホーム\Downloads」 | 不採用。Windows でダウンロードフォルダーを移している人の場所がずれる |
| `dirs` を外し、ダウンロードだけ `noriba-gui` で OS の API を使う | 設定とデータは環境変数、ダウンロードは `SHGetKnownFolderPath` | 不採用。`dirs` と同じ値を返す保証が 4 つのうち 1 つにしかない |
| **`dirs` を外し、新クレート `noriba-dirs` に OS の呼び出しを閉じ込める** | `dirs-sys` と同じ形の一番下のクレート。Windows は 4 つとも Known Folder、macOS は `std::env::home_dir()` から組み立てる | **採用** |

採用した理由: `noriba-config` は「OS の API を使わない純粋な Rust のクレート」とされているが、実際には `dirs` → `dirs-sys` → `windows-sys` を通して、すでに Windows の API に依存していた (`cargo tree -p noriba-config --target x86_64-pc-windows-msvc` で確認)。つまりこの決まりは「直接は使わない」という意味でしか守られていなかった。`dirs-sys` と同じ形の小さなクレートに OS の呼び出しを閉じ込めれば、`noriba-config` 自身はどこでもコンパイルでき、テストもしやすいまま、`dirs` と同じ値を返せる。

### 3.3 表記の作り方 (洋一郎さんが選んだもの: cargo-about)

| 案 | 内容 | 判断 |
|---|---|---|
| **1. cargo-about** | Embark 社のツールで、cargo-deny と作者が同じ。SPDX の式を解釈し、クレートごとのライセンス文を集め、テンプレートで 1 ファイルにまとめる。ライセンス文がないクレートには SPDX の標準文を当てる | **採用**。漏れなく正しいことが一番大事なので、実績のあるツールに任せる |
| 2. xtask で自前に作る | `cargo metadata` とレジストリの `LICENSE*` から組み立てる | 不採用。SPDX の式、ライセンス文のないクレート、`MIT/Apache-2.0` のような古い書き方への対応を全部自前で書くことになり、間違えたときに表記が漏れる |

cargo-about と cargo-deny が必要なのは、表記を作り直す人と QA を回す PC (Windows と Mac) だけ。ソースからビルドするだけの人には要らない (アンチゴール 3)。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

**Security Review: Required (Areas: ユーザーごとのフォルダーの解決 — 設定、ローカルデータ、ホーム、ダウンロード)**

- **IPC / Named Pipe / DACL**: 触らない。
- **シェルの実行、引数、環境変数**: 子プロセスの環境は変えない。xtask は `cargo about` と `cargo deny` を固定の引数で起動するだけ。
- **暗号、鍵**: 触らない。ただし、パスコードの保存場所は OS の資格情報ストアで、フォルダーの解決とは関係ないことを確かめる。
- **WebView への公開、外部の読み込み**: 触らない。WebView2 のユーザーデータフォルダーは `data_local_dir` の下にあるので、その値が変わらないことを確かめる (下の監査基準 1)。
- **正規化されたパス**: 触る。設定 (`config.toml` ほか)、ConPTY の書き出し先、シェル統合のフック、通知のアイコン、WebView2 のプロファイル、ダウンロードの保存先は、どれも `dirs` が返す値から決まっている。

監査基準:

1. Windows の 4 つの関数が、`dirs` 6.0 と**同じ Known Folder** (`FOLDERID_RoamingAppData` / `FOLDERID_LocalAppData` / `FOLDERID_Profile` / `FOLDERID_Downloads`) を、同じフラグ (0、トークンなし) で引いている。macOS では `dirs` と同じ組み立て方 (`$HOME`、なければ `getpwuid_r` → `Library/Application Support`、`Downloads`) になっている。
2. `SHGetKnownFolderPath` (`windows` 0.62.2 のラッパー: `SHGetKnownFolderPath(&FOLDERID_x, KNOWN_FOLDER_FLAG(0), None) -> Result<PWSTR>`) が成功して返したメモリを、文字列にしたあと必ず `CoTaskMemFree(Some(ptr.0 as *const c_void))` で解放している。失敗したときはラッパーがポインターを渡さないので、`None` を返すだけでパニックしない。
3. 空のパスと相対パスは `None` にしている。**これは `dirs` にはない、意図した違い**である (`dirs-sys` の `is_absolute_path` は Linux の XDG の変数にしか使われず、Windows の Known Folder と macOS の `$HOME` はそのまま返す)。相対パスを返すと、作業フォルダーの下に設定を書いてしまうおそれがあるため、ここだけは安全側に倒す (Claude の判断)。違いが出るのは、`$HOME` が相対パスのときと、`pw_dir` が空のときだけで、通常の環境では値は変わらない。
4. `NORIBA_DEV_PROFILE` の扱い (`noriba-config/src/paths.rs`) が変わっていない。デバッグビルドでは今までどおり開発用のフォルダーが優先される。
5. `unsafe` は `noriba-dirs` の Windows のモジュールの中だけにあり、それぞれに `SAFETY:` のコメントがある。

## 5. 詳細設計

### 5.1 新クレート `noriba-dirs`

```
crates/noriba-dirs/
  Cargo.toml        license.workspace = true。Windows でだけ windows (ワークスペースで固定した版) に依存する
  src/lib.rs        4 つの公開関数と、OS ごとのモジュールの切り替え
  src/windows.rs    #[cfg(target_os = "windows")]: known_folder(&GUID) -> Option<PathBuf>
  src/home.rs       #[cfg(not(target_os = "windows"))]: home_dir から組み立てる (macOS)
```

公開する関数 (どれも、通常の環境では `dirs` 6.0 の同名の関数と同じ値を返す。違うのは §4 の監査基準 3 の空 / 相対パスだけ):

| 関数 | Windows | macOS |
|---|---|---|
| `config_dir() -> Option<PathBuf>` | `FOLDERID_RoamingAppData` | `home_dir()/Library/Application Support` |
| `data_local_dir() -> Option<PathBuf>` | `FOLDERID_LocalAppData` | `home_dir()/Library/Application Support` |
| `home_dir() -> Option<PathBuf>` | `FOLDERID_Profile` | `std::env::home_dir()` (`$HOME`、なければ `getpwuid_r`。Rust 1.98 で `dirs-sys` と同じ順) |
| `download_dir() -> Option<PathBuf>` | `FOLDERID_Downloads` | `home_dir()/Downloads` |

- **Windows の依存**: ほかのクレートですでに固定している `windows` を使う。足す feature は `Win32_UI_Shell` と `Win32_System_Com` (`CoTaskMemFree`) だけ。`windows-sys` は足さない。
- **それ以外の OS**: noriba が対象にしているのは Windows と macOS だけ。ほかの OS では、4 つとも `std::env::home_dir()` を元にした macOS と同じ組み立てにしておく (コンパイルが通ることだけが目的。`noriba-config` が「どこでもコンパイルできる」ことを保つため)。
- **純粋な関数を分ける**: 「ホームからの組み立て」と「空 / 相対パスを `None` にする」は、OS を呼ばない純粋な関数にして、どの OS でもユニットテストできるようにする。

### 5.2 `dirs` から `noriba-dirs` への置き換え (ふるまいは変えない)

| 場所 | 今 | 変更後 |
|---|---|---|
| ルート `Cargo.toml` | `[workspace] members` に 9 個、`[workspace.dependencies]` に `dirs = "6"` | `members` に `crates/noriba-dirs` を足す。`dirs` を削除し、`noriba-dirs = { path = "crates/noriba-dirs" }` を足す。`[workspace.package]` に `publish = false` を足す (§5.4) |
| `crates/noriba-config` | `dirs::config_dir()`、`dirs::data_local_dir()` | `noriba_dirs::…` |
| `crates/noriba-gui` | `home_dir` 2 か所、`data_local_dir` 1 か所 (`os_notify.rs`)、`download_dir` 2 か所 (Windows と macOS のブラウザー)、テスト 1 つ | `noriba_dirs::…` |
| `xtask` | `pixel.rs:70` と `screenshot/mod.rs:223` の `data_local_dir`、`screenshot/mod.rs:349` の `home_dir` の 3 か所 | `noriba_dirs::…` |
| 既存のテスト `dirs_config_dir_matches_appdata_env` (`noriba-config/src/paths.rs`)、`dirs_data_local_dir_matches_localappdata_env` (`noriba-gui/src/shell_integration/mod.rs`) | `dirs` と環境変数を比べる | `noriba-dirs` のテストに移す (§6) |

コメントの `dirs::home_dir()` などは `noriba_dirs::home_dir()` に書き換える。直接 `dirs::data_local_dir()` を呼んでいて開発用のフォルダーを通らない箇所 (`os_notify.rs` の通知のアイコン) は、今のふるまいのまま置き換えるだけにし、開発用のフォルダーを通すように変えることはしない (#363 の範囲外)。

### 5.3 許可リスト (`deny.toml`)

ルートに `deny.toml` を置き、`[licenses]` だけを書く。

- `allow`: 今の依存に実際に出てくるライセンスだけ。見込みは `Apache-2.0`、`MIT`、`BSD-2-Clause`、`BSD-3-Clause`、`Zlib`、`Unicode-3.0`、`Unicode-DFS-2016`、`CC0-1.0`、`Unlicense`。`ISC` は今の依存にはなく、`Apache-2.0 WITH LLVM-exception` は `OR` の中にしか出てこないので、たぶん要らない。最終的な一覧は、`dirs` を外したあとに `cargo deny check licenses` を実行し、足りないものと使われていないもの (`license-not-encountered` の警告) を見て決める。警告も残さない。
- 同梱物のライセンス (フォントの `OFL-1.1`、アイコンの `CC-BY-4.0` など) は、`deny.toml` には入れない。使うクレートがないので警告になり、クレートの確認を緩めることにもなる。同梱物には別の許可リストを持たせる (§5.4)。
- `exceptions`: **書かない**。
- `confidence-threshold`: 既定値 (0.8)。
- 対象は `x86_64-pc-windows-msvc` と `aarch64-apple-darwin` の 2 つ (`[graph] targets`)。ワークスペース全体 (xtask と gallery を含む) を確かめる。配布しないクレートの依存にも、同じ許可リストを当てておけば、あとで配布物に移ったときに困らない。

### 5.4 表記の生成 (`cargo xtask notices`)

```
about.toml                        cargo-about の設定 (accepted は deny.toml の allow と同じ一覧)
xtask/notices/about.hbs           クレートの部分のテンプレート (Markdown)
xtask/notices/assets.toml         同梱物の一覧 (手書き)
THIRD-PARTY-NOTICES.md            生成物。コミットする
```

- `cargo xtask notices` は、`cargo about generate --locked --fail --manifest-path crates/noriba-gui/Cargo.toml xtask/notices/about.hbs` を実行する (対象の 2 つのターゲットは `about.toml` の `targets` に書く)。配布するのは `noriba-gui` のバイナリ (`noriba` と `noriba-cli`) だけなので、`noriba-gui` から見た依存だけを対象にする。開発用の依存 (`ignore-dev-dependencies`) と、ビルド用の依存 (`ignore-build-dependencies`、ビルドスクリプトが使うもの) は表記から外す (Claude の判断: 配布するバイナリに入らないため)。通常の依存になっている proc-macro は外れず、表記に載る。
- そのあとに `assets.toml` の各項目を、ライセンス文とともに付け足して `THIRD-PARTY-NOTICES.md` に書く。改行は LF、同じ入力からは同じバイト列ができるようにする (最新かどうかの確認をバイトの比較で行うため)。
- **バイトの比較を壊さないために:**
  - `.gitattributes` に `THIRD-PARTY-NOTICES.md text eol=lf` を足す。`autocrlf=true` の Windows の PC で CRLF で取り出されても比較が崩れない。
  - cargo-about の版を固定する。版が違うと、テンプレートの処理や SPDX の標準文が変わり、出力のバイトが変わるおそれがある。xtask に版を定数で持ち、`cargo about --version` が違えば、`cargo install --locked cargo-about@<版> --features cli` を出して止める。cargo-deny は合否しか見ないので、版は固定しない (今の 0.22.3 以上)。
- **自分たちのクレートは表記に載せない。** noriba のクレートは `LICENSE` と `NOTICE` で足りる。cargo-about は `publish = false` のクレートを `[private] ignore = true` で外せるので、`[workspace.package]` に `publish = false` を足して全クレートに継承させる (Claude の判断。crates.io に出す予定はなく、間違って公開するのも防げる)。
- `assets.toml` の 1 項目: 名前、版、出どころ (URL)、SPDX、ライセンス文のファイルのパス (リポジトリ内)、どのバイナリに入るか。ファイルの先頭に同梱物用の許可リスト `allow` を持ち (`MIT`、`Apache-2.0`、`BSD-2-Clause`、`BSD-3-Clause`、`ISC`、`OFL-1.1`、`CC-BY-4.0`、`CC0-1.0`、WebView2 SDK の条項、`Unlicense`)、各項目の SPDX がそこに入っていることを xtask が確かめる。許可リストを足すときは、洋一郎さんに聞く。
- 同梱物の一覧 (初版):
  - フォント 4 つ (`crates/noriba-gallery/assets/NOTICES.md` と `licenses/` を使う)
  - pdf.js 6.4.299 と、その中の cmaps (Adobe、BSD-3-Clause 型)、ICC プロファイル (`iccs/`、CC0-1.0)、標準フォント (Foxit、Liberation Sans 2.1.5 の OFL-1.1。pdf.js に入っている 1.07.4 は置き換える)、wasm (OpenJPEG、JBIG2、QCMS)。`build.rs` が `pdfjs/` の下の全ファイルを埋め込むので、全部が対象。どれも `crates/noriba-viewer/assets/pdfjs/` にライセンス文がすでにある
  - highlight.js 11.11.1 (BSD-3-Clause、`LICENSE-highlightjs`)
  - Mermaid 11.17.2 と、`mermaid.min.js` に入っているライブラリ全部。一覧は `mermaid.min.js` の sourcemap と、ビルド済みのファイルを読んで見つけたものから作り、ライセンス文を `crates/noriba-viewer/assets/licenses/mermaid/` に置く。DOMPurify (`MPL-2.0 OR Apache-2.0`) は Apache-2.0 を選ぶ
  - Windows Terminal のコンソールホスト (`conpty.dll`、`OpenConsole.exe`、MIT、`crates/noriba-pty/conpty/LICENSE`)
  - Microsoft WebView2 SDK の `WebView2LoaderStatic.lib` (`webview2-com-sys` 0.39.1 が同梱。ライセンス文は Microsoft.Web.WebView2 の NuGet パッケージの `LICENSE.txt` から取り、`crates/noriba-gui/assets/licenses/` に置く。実装のときに条項を確かめ、許可リストに合わなければ止めて洋一郎さんに聞く)
  - パスコードの禁止リスト (SecLists、MIT、`passcode_blocklist.txt` の先頭のコメントにある文)
- 実装のときに、ほかに入っている同梱物がないかを `include_bytes!` / `include_str!` と `build.rs` で洗い直し、見つけたら一覧に足す。

### 5.5 QA のゲート `licenses`

`xtask/src/run.rs` の `GATES` (今は `[&str; 11]` の固定長の配列) に `licenses` を足して 12 個にする。中身:

1. `cargo deny check licenses` が成功すること。
2. 表記が最新であること: `cargo xtask notices --check` と同じ関数を、ゲートの中から**同じプロセスで**呼ぶ (入れ子の `cargo xtask` は起動しない)。表記を一時ファイルに作り、コミットされた `THIRD-PARTY-NOTICES.md` とバイト単位で比べる。違えば「`cargo xtask notices` を実行してコミットしてください」と出して失敗する。
3. `cargo about` か `cargo deny` が見つからない、または cargo-about の版が違うときは、インストールの方法 (`cargo install --locked cargo-about@<版> --features cli` と `cargo install --locked cargo-deny`) を出して**失敗**にする。黙ってスキップしない (リリースの前に必ず確かめるため)。

ゲートはリリースの記録 (`--record`) にも入り、Windows と Mac の両方で通す。

### 5.6 配布物への同梱

- **MSIX** (`xtask/src/bundle/msix/mod.rs` の `build_layout`): レイアウトのルートに `LICENSE`、`NOTICE`、`THIRD-PARTY-NOTICES.md` をコピーする。インストール先 (`WindowsApps\…`) で `noriba.exe` の隣に置かれる。
- **macOS** (`xtask/src/bundle/sign.rs` の `assemble`): `noriba.app/Contents/Resources/` にコピーする。署名の前に置くので、署名に含まれる。
- どちらも、コピーする前に `THIRD-PARTY-NOTICES.md` が最新かを確かめる (§5.5 の 2 と同じ確認)。cargo-about がない PC では、この確認はせず、コミットされたファイルをそのまま入れる (アンチゴール 3。ソースからバンドルを作るだけの人にツールを求めない)。

### 5.7 Win / Mac の差

- `noriba-dirs`: Windows は Known Folder、macOS はホームからの組み立て (§5.1)。
- 表記: 1 つのファイルに両方の OS の依存を入れる。Windows にしか入らないもの (ConPTY、WebView2Loader、`windows` クレートなど) も、macOS の `.app` に入る表記に載る。ファイルを OS ごとに分けると、確認と生成が 2 倍になるため (Claude の判断)。各項目に「Windows のみ」などの印を付ける。

### 5.8 ドキュメント

- **必ず直すもの** (今の文のままだと事実と食い違う): `.agents/rules/architecture.md` (5、20、36 行目ほか)、`CLAUDE.md` の「Pure-Rust Isolation」とクレート図、`AGENTS.md` (44 行目の「9 product crates」)、`docs/crate-structure.md`、`docs/architecture.md`。`noriba-config` は `noriba-dirs` を通して `windows` クレートに届くようになる (今は `dirs-sys` を通して `windows-sys` に届いている)。クレートを 10 個にし、「OS に依存しないクレートは `windows-rs` / `objc2` に直接依存しない。ユーザーごとのフォルダーを知るための OS の呼び出しは `noriba-dirs` だけが持つ」と書く。
- README (英語と日本語) の開発の節: QA を回す人には `cargo install --locked cargo-about@0.9.3 --features cli` と `cargo install --locked cargo-deny` が必要なこと。ライセンスの節に `THIRD-PARTY-NOTICES.md` へのリンクを足す。
- `CLAUDE.md` / `AGENTS.md` のコマンド一覧: `cargo xtask notices [--check]`。
- `docs/qa/*.toml`: 新しいゲートとバンドルの中身の項目を足す (`noriba-qa-manifest` で決める)。

## 6. 検証戦略

- **`noriba-dirs` のユニットテスト**:
  - 純粋な関数: ホームからの組み立て、空 / 相対パスを `None` にすること (どの OS でも)。
  - Windows: `config_dir() == %APPDATA%`、`data_local_dir() == %LOCALAPPDATA%` (今の 2 つのテストを移したもの)、`home_dir() == %USERPROFILE%`、`download_dir()` が絶対パスであること。環境変数がないときは比べない (今のテストと同じ)。
  - macOS: `config_dir() == $HOME/Library/Application Support` など、`HOME` から組み立てた値と同じであること。
  - 移行の期間だけ、`dirs` と値を比べるテストを書くことはしない (`dirs` を依存から外すのが目的なので)。代わりに、計画の最初のタスクで、置き換える前の `dirs` の値と `noriba-dirs` の値を両方の OS で手で比べ、結果を PR に書く。
- **xtask のユニットテスト**: `assets.toml` の読み込みと検証 (SPDX が許可リストにない、ライセンス文のファイルがない、項目の重複)、表記の組み立て (同じ入力から同じバイト列、LF)、`--check` の比較、ツールがないときのメッセージ、MSIX と macOS のレイアウトに 3 つのファイルが入ること。
- **ゲート**: `cargo xtask qa run --gates licenses` を Windows と Mac で通す。`cargo deny check licenses` が例外なしで通ること、`cargo tree -i option-ext` と `cargo tree -i dirs` が何も出さないこと。
- **既存のテスト**: `cargo test --workspace`、`cargo check-win`、`cargo check-mac`、`cargo fmt --all --check`、`cargo xtask qa lint`。
- **見た目**: 変わらない (表示する画面はない)。ただし、`noriba` を開発用のフォルダーで起動し、設定が読めること、ダウンロードが今と同じ場所に保存されることを、両方の OS で確かめるタスクを計画の最後に置く。
- **QA マニフェスト**: `licenses` ゲート、配布物の 3 つのファイル、`noriba-dirs` の値を、`noriba-qa-manifest` で登録する。

## 7. ADR の要否

ADR が要る決定が 2 つある。どちらにも、検討して採らなかった案がある。

1. **ADR 0046: ユーザーごとのフォルダーは新クレート `noriba-dirs` が OS から引き、`dirs` は使わない。** 依存をやめること、10 個目のクレートを足すこと、「OS に依存しないクレート」の決まりの書き方を変えることにあたる。採らなかった案は §3.2 のとおり。
2. **ADR 0047: 依存のライセンスは例外なしの許可リスト (cargo-deny) で確かめ、表記は cargo-about と手書きの同梱物一覧から作り、配布物に入れる。** ツールを足すこと、プロジェクト全体の決まり (QA のゲート) にあたる。採らなかった案は §3.1 と §3.3 のとおり。

同じ範囲の既存の ADR: [ADR 0015](../../adr/0015-macos-distribution-adhoc-signed-bundle.md) (macOS のバンドル) と [ADR 0044](../../adr/0044-windows-msix-distribution.md) (MSIX) は、バンドルの中身を広げるだけで、決定を覆さない。それぞれに「後の変更」として ADR 0047 へのリンクを足す。ADR は仕様が承認されたあと、同じブランチで英語で書く。

## 8. レビューと承認ゲート

- この設計書を洋一郎さんがレビューし、承認してから、コミットして計画 (`noriba-plan`) に進む。
- 実装のあと、§4 の監査基準でセキュリティのレビューを行う。
- 実装の途中で、許可リストに合わない同梱物 (WebView2 SDK の条項など) が見つかったら、止めて洋一郎さんに聞く。

## 9. 実装で分かった訂正 (2026-12-22)

本文の該当する箇所は、この内容に直してある。

- **Liberation Sans (§5.4)**: pdf.js に入っている Liberation Sans 1.07.4 は OFL-1.1 ではなく、フォント例外付きの GPL-2.0 だった。同じファイル名のまま、OFL-1.1 の 2.1.5 に置き換えることを選んだ。v0.14.0 までのリリースと git の履歴には 1.07.4 が残る。
- **cargo-about のインストール (§5.4、§5.5、§5.8)**: バイナリは `cli` feature を付けないとビルドされないので、`--features cli` が要る。
- **Mermaid のパッケージ一覧 (§5.4)**: インストールした npm の依存ツリーではなく、バンドルの sourcemap と、ビルド済みのファイルを読んだ結果から作った。npm のツリーは、バンドルに入っているより新しい版を解決するため。
- **同梱物の許可リスト (§5.4)**: WebView2 SDK の条項などに加えて、`ISC` と `Unlicense` (`OpenConsole.exe` の中の wyhash) を、洋一郎さんの了承を得て足した。一覧には `BSD-2-Clause` (OpenJPEG と pdf.js の wasm ラッパーの 2 項目) も入っている。最初の見込みにはなかったが、クレートの許可リストではすでに許可している。記録から漏れていたことがレビューで分かり、2026-12-22 に洋一郎さんの了承を得た。
- **proc-macro (§5.4)**: 通常の依存になっている proc-macro は `ignore-build-dependencies` では外れないので、表記に載る。
- **Public Suffix List (§5.4)**: `psl` クレートは `MIT/Apache-2.0` を宣言しているが、中に生成されている Public Suffix List のデータは MPL-2.0 で、cargo-deny と cargo-about には見えないことがブランチ全体のレビューで分かった。`psl` を外さずに同梱物として明記し、このデータに限って同梱物の許可リストに `MPL-2.0` を足す案を、洋一郎さんが 2026-12-22 に選んだ。その案を勧めた理由 (Claude の意見) は、この一覧には代わりがないことと、登録ドメインの表示がアプリ内ブラウザの安全機能であること。
- **Rust 標準ライブラリ (§5.4)**: 静的にリンクされるのに Cargo の依存ではないため表記から漏れていたので、ツールチェーンの COPYRIGHT ファイル (そこにない macOS 向けのクレートはクレートのパッケージ) をもとに同梱物の一覧へ手で足し、`compiler_builtins` は上流の表記を note に書いて `Apache-2.0` として載せることを 2026-12-22 に選んだ。
