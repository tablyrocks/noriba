# 設計仕様書: サイドバー下部のターミナルごとのリスト

- **Issue**: #298: Sidebar: show a per-terminal list in the lower part of the panel, filled from noriba-cli
- **ステータス**: 承認済み (2026-11-30)
- **日付**: 2026-11-30
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:ui（サイドバーのパネル、`noriba-cli` の新しい `list` コマンド、IPC の要求 2 つ）
- **ブランチ**: `feature/issue-298-sidebar-terminal-list`

## 1. 背景と課題

- サイドバーのパネルは、選んでいるプロジェクトのターミナルの行と ELSEWHERE の区画を出す。ふだんの使い方では行が少なく、パネルの高さの大半が空いている。
- この空きには、ターミナルで作業中に手元に置きたいものを出せる。例: エージェントが触っているファイル、リポジトリの Issue や Pull Request、失敗したテスト。
- これらを noriba 本体が個別に知る形（GitHub の認証、通信、更新間隔を本体に持つ）は採らない。noriba は**器**だけを持ち、中身はターミナルで動くもの（エージェント、スクリプト、`gh issue list` の出力など）が `noriba-cli` で流し込む。
- 行は 2 通りに使う。ビューアで開くことと、開く先の文字（パスや URL）をターミナルの入力に入れてエージェントに渡すこと。Issue の URL は、開くより渡すほうが多い。

### 1.1 今の実装（2026-11-30 に確認）

| 項目 | 今の作り | 場所 |
|---|---|---|
| パネルの幾何 | `SidebarPanel` がターミナル / ELSEWHERE の 2 区画を 1 つのスクロールで持つ。上下の分割や 2 つ目のスクロールはない | `noriba-gallery/src/widgets/sidebar_panel.rs` |
| パネルの枠 | `Sidebar::panel_slot` がカードの高さ全体をパネルに渡す | `noriba-gallery/src/widgets/sidebar.rs:57` |
| 行のクリック | 押した時点で動く。修飾キーは押した時点で取れる。左以外のボタンはターミナル本体以外では捨てる | `app/input/router.rs`、`dispatch.rs`、invariants §4 |
| ツールチップ | rail のタイルとボタンだけ。ターミナルの行には出ない | `app/input/tooltip.rs:21` |
| CLI | コマンド表（`usage/`）から help を作る。呼び出し元は `NORIBA_TERMINAL_ID` で分かる。要求は 64 KiB まで、返事は 5 秒まで | `bin/noriba-cli/`、`noriba-viewer/src/protocol.rs` |
| stdin | `msg send` だけが読む。TTY は断り、最初のデータか EOF を 5 秒待つ。`-` は上限なし（#294） | `bin/noriba-cli/main.rs` |
| リンクを開く | パスは別スレッドで確かめてから `classify` し、ビューア / 確認 / 断りに分ける。URL は `route_web_link` | `app/links.rs:57-186` |
| 入力に貼る | `paste_into(tid, text, false)` は Enter を足さず、括弧付き貼り付けでないときは改行を空白にする | `app/input/dnd.rs:85` |

## 2. ゴールと非ゴール

### ゴール

1. `noriba-cli list set` が、呼び出したターミナルのリストを丸ごと入れ替える。`noriba-cli list clear` が消す。
2. 選んでいるターミナルにリストがあるとき、パネルの下にリストの区画が出る。高さは中身に合わせ、上限はパネルの半分。超えた分は区画の中でスクロールする。
3. 行の本体をクリックすると、その行の開く先がそのターミナルのビューアに開く（ファイルはファイルのビューア、URL は内蔵ブラウザ）。開く先のない行（§5.5a）は何も開かない。
4. 行の右端のボタンをクリックすると、その行の開く先の文字がそのターミナルの入力に入る（開く先のない行は、行の全体が入る）。Enter は送らない。
5. リストはターミナルごとに 1 つ。ターミナルを切り替えると区画も切り替わる。ターミナルを閉じるとリストも消える。
6. Windows と macOS で同じ動きをする。

### 非ゴール

- GitHub など特定のサービスとの連携を本体に持つこと。
- 1 つのターミナルに複数のリストやタブを持つこと。リストの中の見出し行。
- 行ごとに動作を選ばせること。ほかのターミナルのリストを設定すること。
- リストの保存。noriba を再起動したら消える。
- 上下の境目をドラッグで動かすこと。
- 行の追加や 1 行だけの更新。入れ替えは常に丸ごと。
- リモート端末の表示へリストを送ること。
- 行の範囲指定（`file:10-20`）と PDF のページ指定。行番号 1 つ（`file:10`）だけ受ける。
- JSON での入力。項目を増やしたくなったときの候補として残す。

## 3. アーキテクチャとアプローチ検討

### 3.1 決定の一覧

| # | 決定 | 理由 |
|---|---|---|
| D1 | コマンドは `noriba-cli list set [--title <TEXT>] [-]` と `noriba-cli list clear` | `view open` / `terminal open` と同じ「対象 + 動作」の形 |
| D2 | 行は stdin から 1 行 1 項目、`表示<TAB>開く先`。タブがない行は全体を表示にし、開く先は行の中から探す（§5.5a、Amendment 2） | `ls \| noriba-cli list set` がそのまま動く。`gh ... --jq` でも 1 行で作れる |
| D3 | リストは `AppState` にターミナル ID で引く表として持つ。保存しない | `ViewerHub` と同じ形。流し込む側がいつでも作り直せる |
| D4 | 区画は新しい部品 `SidebarListPane` とし、`Sidebar` がパネルの枠を上下に分ける | 既存の `SidebarPanel` の幾何と不変条件に触らない |
| D5 | 行のクリックはターミナルのリンクと同じ検査を通す | どちらも「外から来た文字列を開く」操作 |
| D6 | 入力に入れる操作は行の右端のボタン | 見れば分かる。OS で同じ。右クリックは不変条件で使えない |
| D7 | 区画の高さは中身に合わせ、上限はパネルの半分 | 下に新しい空きを作らない |

### 3.2 区画をどこに作るか（D4）

| 案 | 内容 | 評価 |
|---|---|---|
| 1 | `SidebarPanel` の 3 つ目の区画にする | スクロールが共有なので D7 を満たせない。不採用 |
| **2（採用）** | 新しい部品 `SidebarListPane`。`Sidebar` が枠を分ける | 既存のパネルは渡される枠が低くなるだけ。ギャラリーで単体確認できる。部品と ID は増える |
| 3 | `SidebarPanel` が 2 つの領域と 2 つのスクロールを持つ | 既存の幾何を書き換える。今のテストと不変条件への影響が大きい |

### 3.3 行を開く経路（D5）

| 案 | 内容 | 評価 |
|---|---|---|
| **A（採用）** | リンクと同じ経路。パスは確認用スレッド → `classify`、URL は `route_web_link` | UNC やデバイスパスの拒否、フォルダの確認、ファイルがないときの案内を共有できる |
| B | `view open` と同じ軽い経路（`is_file()` だけ見て開く） | 単純だが検査が軽く、リンクと動きが食い違う |

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: IPC, PTY 入力, パスの解決, 内蔵ブラウザ)**

| 観点 | 判定 | 設計での扱い |
|---|---|---|
| IPC | 触れる（要求を 2 つ足す） | 既存の端点をそのまま使う（同じユーザーだけ、64 KiB、5 秒）。GUI は CLI を信用せず、受けた要求を自分で検査する（§5.3） |
| PTY への入力 | 触れる（ボタンで文字を入れる） | 入れられるのは検査を通った文字だけ（開く先の文字。開く先のない行は行の全体）。制御文字はリストを受けた時点で断り、入れる直前にも `sanitize_content` を通す。`paste_into(.., false)` を使い、Enter は書かない。入れるのは GUI でのクリックだけで、CLI から入力させる経路は作らない |
| パスの解決 | 触れる | CLI が `view open` と同じ `absolutize` で絶対パスにする（WSL も同じ）。開くときは確認用スレッドが返す正規のパスだけを使う |
| 内蔵ブラウザ | 触れる | URL は `WebUrl::parse` の 1 つの門を通す。開くときは `route_web_link` を通し、表示と URL が違う行は開く前に確認を出す（§5.5） |
| 暗号 / 鍵 | 触れない | メッセージングは使わない |
| No Leaks（§18） | 関係する | 行に出すのは流し込まれた表示用の文字だけ。開く先の URL はサイドバーにもツールチップにも出さない。リストはリモートへ送らない |

**監査の基準**

1. リストから入力に入った文字に、ESC・C0・DEL・C1・括弧付き貼り付けの終わりの並びが含まれない。
2. 改行を含む開く先は受け付けない。括弧付き貼り付けが無効のターミナルでも、ボタンでコマンドが実行されない。
3. 行のクリックで開くパスは、確認用スレッドが返した正規のパスである。UNC・デバイスパス・パッケージのフォルダ・存在しないパスは、リンクと同じ結果になる。
4. `http` / `https` 以外の URL は受け付けない。IDN のホストは必ず確認が出る。
5. ほかのターミナルのリストを設定する手段がない（要求の `terminal` は呼び出し元の ID だけ）。
6. 上限（行数、文字数、要求の大きさ）を超えた要求は、何も変えずに断る。

## 5. 詳細設計

> 2026-11-30 改訂: 実装とレビューの結果に合わせて §5.1〜§5.5 を更新した（§5.4 の 3 行折り返しは Amendment 1。上限と検査の追加はセキュリティレビュー S1 と Task 7 の裁定。ID に `rev` を持たせる形は計画の Deviations）。

### 5.1 CLI

```
noriba-cli list set [--title <TEXT>] [-]
    set this terminal's sidebar list from stdin
noriba-cli list clear
    remove this terminal's sidebar list
```

- コマンド表に `Group::List` を足し、`usage/list.rs` に行を置く。help は表から作る（#221 の決まりどおり）。
- **入力**: 1 行 1 項目。最初のタブの前が表示、後ろが開く先。タブがない行は全体が表示になり、開く先は §5.5a の順で行の中から探す。前後の空白は落とす。空の行は飛ばす。タブが 2 つ以上ある行は断る（列を後で足せるように空けておく）。
- **stdin**: `msg send` と同じ決まり（#294）。TTY は使い方のエラー。最初のデータか EOF を 5 秒待つ。`-` を書くと上限なしで EOF まで読む。UTF-8 でない入力は断る。
- **開く先の種類**: `view open` と同じ規則で URL かファイルかを決める。
  - URL: `WebUrl::parse` を通り、さらに開くときと同じ検査（`validate_link_web`、§5.3）を通り、保存する形（直列化した URL）が `check_open` を通るもの。通らないとき、タブのある行は `line N: the URL cannot be opened` で断り、タブのない行はその候補を飛ばす（§5.5a）。この検査は `noriba_viewer::web`（`link_gate.rs`）にあり、CLI と GUI が同じ関数を呼ぶ（CLI は `noriba-gui` のライブラリを使わない。使うと macOS で AppKit などを読み込む）。
  - ファイル: `<path>` か `<path>:<line>`。`absolutize` で絶対パスにする。タブのある行では、ファイルがあるかは見ない（開くときに確かめる）。タブのない行では、CLI がファイルがあることを確かめる（§5.5a）。
- **入力に入れる文字**: タブのある行は、流し込む側が書いた開く先の文字をそのまま持つ（絶対パスにしない）。タブのない行は §5.5a のとおり。WSL のターミナルでは Linux のパスがそのまま入る。
- **行が 0 件**: `list clear` と同じに扱う。
- **上限**: 200 行、表示は 200 文字、見出し（`--title`）は 60 文字、入力に入れる文字は 2,048 文字、ファイルのパス（絶対パスにした後）は 4,096 文字、要求全体は 64 KiB。超えたら何も送らず exit 2 で、何が超えたかを stderr に書く。黙って切り捨てない。200 行を超えた入力は、超えた時点で行の組み立てをやめて行数だけ数える。
- **検査**: 見出し、表示、入力に入れる文字、絶対パスにしたファイルのパスに、制御文字（C0、DEL、C1。TAB・CR・LF を含む）か、見えない書式の文字（双方向の制御文字など、リンクと同じ `has_hidden_format_char` の集合）があれば断る。Unicode として正しくないパスも断る。検査は `noriba_viewer::list`（`check_row` / `check_open` / `validate`）にあり、CLI と GUI が同じコードを使う。タブのない行では、パスの検査を通らない候補は断らずに飛ばす（§5.5a）。
- **エラーの行番号**: CLI は入力の何行目か（空行も数える）を `line N` で示す。GUI が返すエラーは、空行を除いた行の番号を `row N` で示す（GUI は入力の行を知らない）。どちらも、表示・パス・URL の中身は文面に出さない。
- **stdin の読み取りの失敗**: 読めなかったときは `cannot read stdin: <理由>` を出して exit 1 で終わり、何も送らない（空の入力として扱ってリストを消すことはしない）。
- **終了コード**: 成功 0、使い方や入力の誤り 2、noriba に届かない場合は既存のコマンドと同じ。
- `--title` がないときの見出しは `LIST`。

### 5.2 IPC

`noriba-viewer/src/protocol.rs` の `IpcRequest` に 2 つ足す。

```rust
ListSet {
    terminal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    rows: Vec<ListRow>,
},
ListClear { terminal: String },
```

```rust
pub struct ListRow {
    pub label: String,
    /// What the insert button types: the target as the feeder wrote it,
    /// or for a line without a tab the whole line or the candidate found.
    pub insert: String,
    /// `None`: a row that opens nothing (§5.5a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<ListOpen>,
}
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ListOpen {
    File { path: PathBuf, line: Option<u32> },
    Url { url: String },
}
```

- 送受信の形: `open` は `kind`（`file` / `url`）で種類を示す。`line` は `None` のとき書かない。`title` も `None` のとき書かない。`open` も `None` のとき書かない（開く先のない行）。
- 古い noriba に新しい CLI から送ると、知らない `op` としてエラーの返事になる（既存の動き）。
- 返事の `data` は入った行数。

### 5.3 GUI の状態

- 新しいファイル `state/list.rs` に `ListHub { per_terminal: HashMap<TerminalId, TerminalList> }` を置き、`AppState.lists` として持つ。
- `TerminalList { title: Option<String>, rows: Vec<ListRow>, scroll_y: f32, rev: u64 }`。`rev` は入れ替えのたびに増える。
- 要求の処理は新しいファイル `app/list_ipc.rs`。`dispatch_ipc_request` から呼ぶ。
  - `terminal` を `tid_of` で引く。なければエラー。リモートのターミナルは断る。
  - CLI と同じ検査（`noriba_viewer::list::validate`: 上限、制御文字と見えない書式の文字、URL は `WebUrl::parse`、パスは絶対パスであること、パスの文字と長さ）をやり直す。開く先のない行（`open: None`）は、表示と入力に入れる文字の検査だけを受けて通る。1 つでも外れたら全体を断り、今のリストは変えない。
  - さらに、URL の行は開く直前と同じ検査（`validate_link_web`）にもかける。通らない行があれば `list set: row N: the URL cannot be opened` で全体を断る（登録はできるがクリックしても何も起きない行を作らないため）。開く直前の検査も残す（二重の守り）。CLI も URL を同じ関数（`validate_link_web`）にかける: タブのない行では通らない候補を飛ばし（§5.5a）、タブのある行では `line N: the URL cannot be opened` で断る。だから CLI から来た要求がここで断られることはない。
  - 入れ替えたら `scroll_y` を 0 に戻し、全体の再描画を頼む。
- `AppState::close_terminal` から `lists.forget(tid)` を呼ぶ（`viewer.forget` と同じ場所）。
- `workspace.toml` には書かない。

### 5.4 区画の幾何と描画

- 新しい部品 `noriba-gallery/src/widgets/sidebar_list_pane.rs` の `SidebarListPane { rect, heading, rows, scroll_y, hover }`。
- `Sidebar` はリストがあるとき、パネルの枠を上下に分ける。
  - 区画の高さ = `min(中身の高さ, floor(パネルの高さ / 2))`。
  - 上の `SidebarPanel` には残りの高さを渡す。中身は変えない。
  - 境目に 1px の横線を引く（rail とパネルの間の縦線と同じ色）。
- 区画の中身
  - 見出し 1 行（28 DIP）: `TITLE · n`（既存の区画の見出しと同じ書式）。右端に区画を閉じる `×` ボタン（28 DIP 四方、`IconName::Close`）。押すと `list clear` と同じ結果になる。
  - 行: 表示の文字（等幅、`TextStyle::LabelMd`、ターミナルの行と同じ系統）を折り返して**最大 3 行**まで出す。行の高さは中身に合わせて 1〜3 行分（1 行のとき 28 DIP）。右端に入力ボタン（28 DIP 四方、`IconName::Terminal`）を 1 行目の高さに置く。
  - 見出しは固定し、行だけがスクロールする。
- 文字の折り返しと省略（2026-11-30 改訂: ギャラリーで確認した洋一郎さんの指摘。1 行では入る文字が少なく行を区別できない）
  - 折り返しは幅いっぱいで行う。単語の切れ目は探さない。幅はセル数で数える（全角は 2 セル）。フォントの幅は測らない（確認ダイアログの `wrap_target` と同じ考え方）。
  - 3 行に収まらない表示は、**先頭と末尾の両方を残し、中央を `…` 1 つに置き換える**。1 行目は先頭から、3 行目は末尾から埋め、2 行目は「先頭の続き + `…` + 末尾の手前」にする。行の種類（パス / URL / それ以外）で扱いを変えない。
  - 省略された表示の全文はツールチップで読める（§5.5）。
- 色とフォントは既存のパネルのトークンを使う。新しい色は足さない。色つき絵文字は使わない。
- 折りたたみ中は区画を作らない。リストは残り、開くとまた出る。
- 選んでいるターミナルにリストがないとき、選んでいるターミナルがないとき、リモートのターミナルのときは区画を作らない。パネルは今までどおり全体の高さを使う。
- `noriba-gallery` のショーケースに、行が少ない場合と上限で止まる場合を足す。

### 5.5 入力

- `WidgetId` に `SidebarListRow(u64, u16)`、`SidebarListInsert(u64, u16)`、`SidebarListClose(u64)` を足す。`u64` はリストの `rev`、`u16` は行の番号。当たり判定は区画の枠で切る。
- 操作は既存の行と同じく、左ボタンを押した時点で動く。左以外のボタンは今までどおり捨てる。
- 当たりの表は前のフレームのものなので、操作には行の番号と `rev` を持たせる。押した時点の `rev` と違えば何もしない（入れ替え直後に別の行が動くのを防ぐ）。
- **行の本体**（`App::open_list_row`）
  - ファイル: `App::queue_link_probe`（リンクのクリックと共用）に絶対パスを渡す。結果は既存の `finish_link_job` が処理する（ビューアで開く / 確認 / 「File not found」の案内）。`resolve_link_target_path` は通らない（CLI が絶対パスにしてある）。そこにある文字の検査（制御文字と見えない書式の文字）は、リストを受け取る時点の `validate` がパスに対して行う。
  - 開く先のない行: 何もしない（確認用スレッドも案内も出ない）。
  - URL: `route_web_link(tid, url, LinkOrigin::List { shown: 表示 }, shift)`。`LinkOrigin::List` は `Osc8` と同じ扱いで、表示が URL そのものでなければ内蔵ブラウザへ行く前に確認を出す。Shift はリンクと同じ意味（設定と逆の行き先）。
- **入力ボタン**（`App::insert_list_row`）
  - `sanitize_content(insert)` の結果から制御文字をすべて除き（TAB・CR・LF も落とす）、`paste_into(tid, .., false)` に渡す。Enter は書かない。前後に空白は足さない。
  - ターミナルが終了しているときはボタンを薄く描き、押しても何もしない。
  - 入れた後、キーボードのフォーカスはターミナルへ行く（続けて打てる）。ターミナル本体のクリックと同じ `set_viewer_focused(false)` と `set_browser_focused(false)` を呼ぶ。
- **ホイール**: `App::wheel_over_sidebar` が x で rail とパネルを分けている所に、y で区画を分ける段を足す。区画の上では区画だけがスクロールする。
- **ツールチップ**（`App::tooltip_target` に足す）
  - 行: 表示の全文。
  - 入力ボタン: `Insert into terminal`。
  - `×`: `Close list`。
  - 開く先の URL は出さない。

### 5.5a タブのない行の開く先（Amendment 2、2026-12-01）

洋一郎さんの指摘: PowerShell の `ls` を流すと、外部コマンドには表の形の行（`-a---  2026/11/30  14:28  1234 README.md`）が届き、1 行まるごとがパスになってどの行も「File not found」になった。表示と開く先の距離が遠い。そこで、**タブのない行は、行の中から開く先を探す**。§5.1〜§5.5 とこの節が食い違う所は、この節が勝つ。

- **タブのない行**の開く先は、次の順に決める。表示はどれでも行の全体（前後の空白を落としたもの）。
  1. 行の全体が URL で、開くときと同じ検査（`validate_link_web`）を通れば、その URL。
  2. 行の全体が `<path>` か `<path>:<line>` で、絶対パスにした先に**ファイルがある**なら、そのファイル（今までの動き。拡張子のない `LICENSE` もここで開ける）。
  3. ターミナルのリンク検出（#3、`noriba_terminal` の `find_links`）で行の中の候補を左から見て、最初に通ったもの。URL の候補は、開くときと同じ検査（`validate_link_web`。`WebUrl::parse` より厳しい）を通ること。パスの候補は絶対パスにした先にファイルがあること。
  4. どれもなければ**文字だけの行**（開く先なし）。
- **タブのない行は、開く先が理由では断らない**。断るのは表示の検査（長さ、制御文字、見えない書式の文字）だけ。
- **入力に入れる文字**: 1 は URL、2 は行の全体、3 は見つけた候補の文字（パスに行番号があれば `:<line>` を付ける）、4 は行の全体。
- **ファイルがあるかの確認**は CLI が行う（基準のディレクトリを知っているのは CLI）。確認の前に、書かれた文字と絶対パスの両方が `link_path_shape_ok` を通ること（UNC やデバイスのパスに触れない。リンクと同じ決まり）と、`check_row` のパスの検査を通ることを確かめる。通らない候補は飛ばす。ディレクトリは候補にしない。
- **WSL の UNC パス**（`\\wsl.localhost\`、`\\wsl$\`）は、CLI が WSL の中で動いているか、基準のディレクトリが WSL の UNC パスのときだけ確認する。それ以外では候補にしない。リンクの決まりより厳しい: リンクはクリックして初めて確認するが、この確認は流し込んだ文字に対してクリックなしで動く。WSL のない Windows では、この名前が SMB に渡って認証情報が漏れうる（セキュリティレビュー S3）。
- **確認の量**: 1 行につき、行の全体 1 回と候補の数（表示は 200 文字までなので 66 回ほど）まで。200 行で 13,400 回ほどが上限。触れるのは形の検査を通ったローカルのパスだけ。
- **タブのある行**は今までどおり（開く先を明示する形。ファイルがあるかは見ず、誤りは `line N` で断る）。
- **IPC**: `ListRow.open` を `Option<ListOpen>` にする。`None` のとき書かない。GUI の `validate` は `None` を通す（表示と入力に入れる文字の検査は同じ）。
- **GUI**: 文字だけの行は、本体を押しても何も起きない。hover の強調を出さず、表示の文字を一段薄い既存の色で描く（開ける行と見分けるため。新しい色は足さない）。入力ボタンとツールチップ（表示の全文）は他の行と同じ。
- **分かっている限界**: 表の形の行で、名前に空白があるファイル（`My File.md`）は見つからず、文字だけの行になる。名前だけを流せば開ける。

### 5.6 ファイルの置き場所と 1,000 行の目安

| ファイル | 変更 | 今の行数 |
|---|---|---|
| `noriba-gallery/src/widgets/sidebar_list_pane.rs` | 新規 | — |
| `noriba-gallery/src/widgets/sidebar.rs` | 枠の分割、当たり判定、描画 | 291 |
| `noriba-gui/src/state/list.rs` | 新規 | — |
| `noriba-gui/src/app/list_ipc.rs` | 新規 | — |
| `noriba-gui/src/app/sidebar.rs` | ホイール、開く / 入れる | 259 |
| `noriba-gui/src/widget_tree/build.rs`、`draw/sidebar.rs`、`node.rs` | 区画のノード | 710 / 309 / 538 |
| `noriba-gui/src/bin/noriba-cli/usage/list.rs`、`list_input.rs` | 新規 | — |
| `noriba-gui/src/bin/noriba-cli/args.rs` | `Cli::ListSet` / `ListClear` | 566 |
| `noriba-viewer/src/protocol.rs` | 要求 2 つと型 | — |
| `noriba-viewer/src/web/link_gate.rs` | 新規（Amendment 2: URL の検査を `noriba-gui/src/viewer/url.rs` から移した。GUI は再エクスポート） | — |
| `app/input/router.rs`（988 行）、`noriba-viewer/src/link.rs`（989 行） | **足さない**。ID から操作への対応は `dispatch.rs` に置く | — |

- 結合テストは新しいファイルに書く（`tests/input_router.rs` は 1,213 行）。

### 5.7 OS ごとの違い

- 意図した違いはない。修飾キーは Shift だけを使い、どちらの OS でも同じ。
- 再描画はリストの変更ごとに全体のフレームを頼む（macOS の部分フレームで区画が欠けないように）。

### 5.8 仮で決めた点（レビューで変えられる）

| # | 仮の決定 | 別の選び方 |
|---|---|---|
| P1 | 表示と違う URL の行は、開く前に確認を出す | ローカルの IPC から来た内容なので確認なしにする |
| P2 | 見出しに `×` を置き、手で区画を閉じられる | CLI の `list clear` だけにする |
| P3 | 行が 0 件の `list set` は消去と同じ | 見出しだけの区画を出す |
| P4 | 上限を超えたら全体を断る | 先頭の 200 行だけ受けて警告を出す |
| P5 | 入れる文字は書かれたとおり（相対パスなら相対のまま） | 絶対パスを入れる |
| P6 | 入れる文字の前後に空白を足さない | 末尾に空白を 1 つ足す |
| P7 | スキルは新しい `noriba-list` を作る | `noriba-viewer` のスキルに足す |

## 6. 検証戦略

- **ギャラリーの先行確認**: `SidebarListPane` をショーケースで見てから gui につなぐ。
- **単体テスト**
  - `SidebarListPane`: 高さの上限、スクロールの丸め、当たり判定（行 / ボタン / `×`）、切り詰めの向き。
  - `Sidebar`: 枠の分割。リストなしでは今までと同じ枠になること。
  - CLI: 行の読み方（タブなし、タブ 1 つ、タブ 2 つ以上、空行）、上限、制御文字、URL とファイルの判定、`table_and_parser_agree`、help の 80 桁。
  - プロトコル: `ListSet` / `ListClear` の往復。
- **AppState のテスト**（`App::new` は作れないので状態を直接たたく）
  - 設定、入れ替え、消去、ターミナルを閉じたときの破棄、`rev` が違う操作の無視。
  - GUI 側の検査（上限、制御文字、相対パス、`http` 以外の URL）。
- **結合テスト**
  - 入力ボタンで PTY に届くバイトが、括弧付き貼り付けの有無それぞれで期待どおりで、Enter を含まないこと（`FakePty`）。
  - 行のクリックが確認用スレッドを通ること。存在しないパスで案内が出ること。
  - CLI の stdin の待ち（#294 のテストと同じやり方）。実シェルは起動しない。
- **ピクセルの場面**: リストのあるサイドバーを 1 つ足す。既存の場面は変わらないことを確かめる。
- **QA マニフェスト**: 新しい `docs/qa/sidebar-list.toml`（接頭辞 `SLIST-`）に、§2 のゴールと §4 の監査の基準を 1 つずつ登録する。
- **両 OS**: `cargo check-win` と `cargo check-mac`、Gate 1 は両 OS。
- **文書**: ユーザーガイド（en / ja）、`invariants.md` に新しい節、`CLAUDE.md` の節の数、README のコマンド一覧、新しいスキルと dotfiles への同期。

## 7. レビューと承認ゲート

- [x] 洋一郎さんのレビュー (2026-11-30)
- [x] §5.8 の仮の決定 P1〜P7 の確認 (そのまま採用)
- [x] 承認後にコミットし、`noriba-plan` へ進む (2026-11-30)
