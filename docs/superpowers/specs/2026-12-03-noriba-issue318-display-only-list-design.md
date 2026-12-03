# 設計仕様書: 表示専用のサイドバーリスト (`list set --display-only`)

- **Issue**: #318: Sidebar: show a display-only list with no insert button and no target detection
- **ステータス**: 承認済み (2026-12-03)
- **日付**: 2026-12-03
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:ui, area:docs

## 1. 背景と課題

サイドバーのリスト (#298, v0.11.0) は、どの行も「操作する対象」として扱う。

- 行の右に挿入ボタンが必ず付き、押すと行の文字がプロンプトに入る (`insert_list_row`)。
- タブのない行は、`find_links` が行の中から URL やファイルを拾ってクリックできる行にする (`list_input::find_target`)。
- 開く先のない行 (`open: None`) は `on_surface_variant` の薄い色で描かれる。

進捗のように「見せるだけ」のリスト、たとえば `noriba-subagent-driven-development` (SDD) の進捗 (Task 3 / 8、Stage 1 のレビュー通過) では、どれも邪魔になる。

- 挿入ボタンを押すと、状態を書いた行がターミナルに入ってしまう。
- `Task 3: edit src/app.rs` の `src/app.rs` が勝手にクリックできる行になる。
- 全部の行が無効のように薄く見える。

さらに `ListHub::set` は置き換えのたびにスクロールを先頭へ戻すため (`state/list.rs`)、頻繁に置き換える進捗リストでは、20 行を超えると更新のたびに先頭へ戻される。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. `noriba-cli list set --display-only` で、リスト全体を表示専用にできる。
2. 表示専用のリストは、挿入ボタンを出さず、どの行も普通の文字色で描き、タブのない行のターゲットを拾わない。
3. タブで明示した `<label><TAB><target>` の行は、表示専用でもクリックで開ける (SDD のレポートを開く用途)。
4. 表示中のリストと新しいリストがどちらも表示専用のとき、置き換えてもスクロール位置を保つ。
5. `noriba-list` スキルと利用者ガイドに書き足し、SDD スキルが進捗を表示専用のリストで出すようにする。

### 非ゴール

- 行ごとに挿入の有無を選ぶこと (案 C、§3)。
- 状態の印を専用の部品で描くこと (ステータスドットなど)。印はラベルの絵文字で表す。
- 普通のリストのスクロールの扱いを変えること (今までどおり置き換えで先頭へ戻す)。
- SDD の `progress.md` にタスク途中の段階を記録すること (別の改善として扱う)。
- IPC のプロトコル版 (`PROTOCOL_VERSION = 1`) を上げること。

## 3. アーキテクチャとアプローチ検討 (2-3案の比較と推奨案)

| 案 | 内容 | 長所 | 短所 |
|---|---|---|---|
| **A: リスト単位のフラグ (採用)** | `IpcRequest::ListSet` に `display_only: bool` を足す。行の `insert` はそのまま必須で、CLI がラベルと同じ文字を入れる。noriba は表示専用のリストでは使わない | 変更が最小。古い noriba は知らないフィールドを無視し、普通のリストとして表示する | 表示専用のリストでも使われない `insert` が行に残る |
| B: フラグ + `insert` を `Option` に | A に加えて `ListRow.insert: Option<String>` にする | 「挿入できない」ことがデータで表せる | 古い noriba は `insert` のない行を解析できず、リクエスト全体がエラーになる。`check_row` と既存のテストへの影響が広い |
| C: 行ごとの指定 | stdin の 3 列目などで行ごとに挿入とターゲット検出を切り替える | 一番自由 | 入力の書式が複雑になる。今の用途ではリスト全体が同じ性格なので作りすぎ |

**推奨と合意: 案 A。** 表示専用かどうか、スクロールを保つかどうか、ターゲットを拾うかどうかは、どれもリスト全体の性質で、案 A の形にそのまま収まる。使われない `insert` は、§5.4 の二重の止め (描画しない + `insert_list_row` が何もしない) で無害にする。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

| 観点 | 該当 | 内容 |
|---|---|---|
| Named Pipe / UDS / DACL | **はい** | IPC リクエスト `ListSet` にフィールドが 1 つ増える。エンドポイントと権限は変えない |
| シェル実行・引数・環境変数 | いいえ | |
| 暗号・鍵 | いいえ | |
| WebView へのローカルファイル / 外部リソース | いいえ | URL の行は今までどおり `validate_link_web` を set のときとクリックのときに通る |
| リンクのパス解決 / OSC | 変化は縮小方向 | 表示専用ではタブのない行で `find_links` も存在確認 (`Path::is_file`) も走らない。タブのある行の扱いは変えない |
| PTY への書き込み | 縮小方向 | 表示専用のリストからは PTY に書き込む経路がなくなる |

**Security Review: Required (Areas: IPC `ListSet`, sidebar list → PTY insert path)**

監査の基準:

1. `display_only` は `bool` で `#[serde(default)]`。欠けていれば `false` で、今までと同じ動きになる。
2. 表示専用のリストでは、`insert_list_row` が `paste_into` を呼ばない。描画が古いヒットマップを持っていても、作り込んだリクエストが来ても同じ。
3. 表示専用でも、行のチェック (`validate`、URL の門) は今までと同じ強さで、CLI と noriba の両方で走る。
4. 表示専用かどうかは、そのリストを作った端末の `list set` だけが決める。メッセージングのバスからは変えられない (不変条件 §19 のまま)。

## 5. 詳細設計

### 5.1 IPC (`noriba-viewer::protocol`)

```rust
ListSet {
    terminal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    rows: Vec<crate::list::ListRow>,
    /// #318: a list that only shows: no insert button, normal color, and
    /// its scroll kept when another display-only list replaces it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    display_only: bool,
}
```

- `false` は書き出さないので、普通のリストの JSON は今までとバイト単位で同じになる。
- 新しい CLI から古い noriba に送った場合、`display_only` は無視されて普通のリストになる。これまで新しいオプションを足したときと同じ扱いで、エラーにはしない。利用者ガイドの「うまくいかないとき」に「挿入ボタンが出る → noriba が古い」と書く。

### 5.2 CLI (`noriba-cli list set`)

- 書式: `noriba-cli list set [--title <TEXT>] [--display-only] [-]`。`args.rs` の `Cli::ListSet` に `display_only: bool` を足し、`usage/list.rs` の表にフラグと説明を足す。`--help` はこの表から生成される (#221)。
- `list_input::parse_rows` に `display_only: bool` を足す。真のとき:
  - **タブのない行**: ラベル = 行全体、`open = None`、`insert` = ラベル。`find_target` は呼ばない。つまり `find_links` も `is_file` も走らない。ラベルの長さのチェックは今までどおり先に行う。
  - **タブのある行**: 今までと同じ。ターゲットは書かれたとおりに取り、存在は確かめない。不正なターゲットはエラーになる。
- 行が 0 のときは今までどおり `ListClear` を送る。

### 5.3 状態 (`noriba-gui::state::list`)

```rust
pub struct TerminalList {
    pub title: Option<String>,
    pub rows: Vec<ListRow>,
    pub scroll_y: f32,
    pub rev: u64,
    /// #318
    pub display_only: bool,
}

/// Replace `tid`'s list as a whole. The scroll starts at the top, except
/// when both the list shown and the new one are display-only: then it is
/// kept (the build clamps it to the new height).
pub fn set(&mut self, tid, title, rows, display_only: bool) -> u64
```

- `rev` は今までどおり置き換えのたびに新しい値を取る。古いフレームのヒットマップからのクリックは、スクロールを保ったときも何もしない。
- スクロールを保つのは「表示中のリストが表示専用」かつ「新しいリストも表示専用」のときだけ。どちらかが普通のリストなら 0 に戻す。リストを消してから set した場合は表示中のリストがないので 0 に戻す。
- 行が減ってはみ出す位置になっても、毎フレームの build が `with_scroll_y` で `max_scroll()` に詰める (今ある仕組み)。

### 5.4 描画とヒット (`noriba-gallery::SidebarListPane` / `noriba-gui::widget_tree`)

- `SidebarListPane` に `display_only: bool` を足す (既定 `false`、`with_display_only(bool)`)。`insert_enabled` (終了した端末で挿入ボタンを無効の色にする) とは別のフラグ。
- 今の `ListPaneRow.openable` は、文字色 (`sidebar_list_pane.rs` の描画) と行本体のホバー (`draw/sidebar.rs` の `list_hover_rows`) の両方を決めている。表示専用でも `openable` の意味 (= 開く先があるか) は変えず、`build.rs` は今までどおり `open.is_some()` を渡す。
- `display_only == true` のとき:
  - 挿入ボタンを描かず、`row_rects()` が返すボタンの矩形を幅 0 にする。これで `SidebarListHit::Insert` も `WidgetId::SidebarListInsert` のヒットも作られない (`draw/sidebar.rs` は幅 0 の矩形を `intersect` で落とす)。
  - ラベルの領域をボタンの分だけ広げる。直すところは 2 つ。折り返しの幅 (`rewrap_for_width` が `self.display_only` を見て、ボタンなしの幅で計算する) と、描画の幅 (`draw` の `label_width = rect.width - LABEL_PAD_X - BUTTON_PX`) の両方で `BUTTON_PX` を引かない。静的な `cells_for_width(width)` は `tests/sidebar_list_pane_fit.rs` と `noriba-gui/tests/pixel_snapshots.rs` も呼ぶので、意味を変えない。ボタンなしの幅用に別の関数 (例: `cells_for_width_without_button`) を足す。行の高さの最小値 (`BUTTON_PX`) は変えないので、行の間隔は普通のリストと同じに見える。
  - 文字色は `openable` に関係なく、どの行も `on_surface` にする。
  - 行本体のホバーは今までどおり `openable` で決まる。開く先のある行にだけ出て、開く先のない行はクリックしても何もしない。
- 折り返しは `Sidebar::with_list` での配置のときに行われるので、`with_display_only` はその前に呼ぶ。
- ペインを組み立てる場所は 2 つある。`build.rs` は自分でペインを作る (`GallerySidebarListPane::unplaced(..).with_openable(..)`)。draw、ホイール (`app/sidebar.rs`)、rail のドラッグは `gallery_sidebar_from_node` を通る。両方で `with_display_only` を呼び、`SidebarListNode` (`widget_tree/node.rs`) に `display_only` を足して build から draw へ運ぶ。どちらかで抜けると、build と draw で折り返しが食い違い、幾何とスクロールの詰めが壊れる。不変条件 §19「Pane Geometry」の「build and draw both go through `gallery_sidebar_from_node`」という書き方は実態と合っていないので、§19 を直すときにあわせて正確にする。
- `insert_list_row` は、対象のリストが `display_only` なら何もしない (二重の止め)。`list_row` は行の複製しか返さないので、`insert_list_row` の中で `lists.get(tid)` からフラグを読む。`open_list_row` も `list_row` を使うが、こちらは止めない。

### 5.4.1 変更が及ぶ場所 (構築・分解しているところ)

| 対象 | 場所 |
|---|---|
| `IpcRequest::ListSet` | `app/list_ipc.rs` (`lists.set` にフラグを渡す)、`bin/noriba-cli/main.rs`、`app/tests/list_ipc.rs`、`app/tests/list_ops.rs`、`tests/sidebar_list_hits.rs`、`noriba-viewer/src/protocol/tests.rs`、`tests/noriba_cli_list.rs` (`..` なしで分解している) |
| `Cli::ListSet` | `args.rs`、`args/tests.rs`、`main.rs` |
| `ListHub::set` (約 17 か所) | `list_ipc.rs`、`app/tests/list_pane_input.rs`、`app/tests/tooltip.rs`、`widget_tree/build_sidebar_list_tests.rs` |
| `SidebarListNode` | `build.rs`、`build_sidebar_list_tests.rs`、`draw/sidebar.rs` |
| `parse_rows` | `list_input.rs` のテスト用ヘルパー |
- ツールチップ: 挿入ボタンのツールチップは出なくなる。行のツールチップ (ラベル全文) は今のまま。

### 5.5 ファイルサイズ (#77)

`sidebar_list_pane.rs` は今 899 行ある。`display_only` の分岐とテストで 1,000 行に近づくなら、テストを `sidebar_list_pane_tests.rs` に分ける (振る舞いは変えない)。そのほかのファイルは十分に余裕がある (`build.rs` 762 行、`args.rs` 603 行、`main.rs` 481 行、`list_input.rs` 688 行)。

### 5.6 プラットフォーム差

描画は gallery の共通コードで、Direct2D と Metal の差はない。CLI も OS に依存しない。`cargo check-win` / `cargo check-mac` の両方で通す。

### 5.7 スキルと文書

- **`skills/noriba-list/SKILL.md`**: 「進捗など見せるだけのリストは `--display-only`」の節を足す。行の作り方、スクロールが保たれる条件、古い noriba では挿入ボタンが出ることを書く。
- **`skills/noriba-subagent-driven-development/`**: `references/progress-list.md` を新しく作り、本体の各 Step からは 1 行で参照する。
  - タイトル: `SDD <plan-name>` (60 文字を超えるときは末尾を切る)。
  - 行: タスクごとに 1 行 (`✅` 完了 / `🔄` 作業中 / `⬜` 未着手 / `⛔` 停止)。作業中のタスクには段階とラウンドを付ける (`🔄 Task 3: <name> — Stage 1 review, round 2`)。最後に `Final whole-branch review` と `Finish` の 2 行を置く。
  - 完了したタスクの行は、そのタスクのレビュー結果を書いた PR コメントの URL を `<label><TAB><URL>` の形で開けるようにする (`gh pr comment` が出力する URL)。PR がない (GitHub でない、`gh` がない) ときは開く先を付けない。`task-<id>-report.md` は Finish で作業フォルダごと消えるので、開く先にはしない (実装中の 2026-12-03 に洋一郎さんが決定)。
  - 置き換えるタイミング: Step 0.3 (初期化と再開)、1.2 (ワーカー起動)、1.4 / 1.5 (判定のたび)、1.6 (完了)、Phase 2 の各 Step、Phase 3 (終了)、停止条件で止まったとき (`⛔`)。
  - 終わったときは、最後の状態のまま残す。消すのは洋一郎さんが閉じるボタンで行う。
  - `noriba-cli list set` が失敗しても (noriba の外、古い noriba など) SDD は止めない。進捗リストはおまけで、記録の正本は `progress.md`。
  - 圧縮から再開したときは、`progress.md` から行を組み立て直す。作業中のタスクの段階はわからないので、段階なしの `🔄` にする。
  - unattended モードでも同じように出す (人がいなくても害はない)。
- **利用者ガイド** `docs/guide/{ja,en}/list.md`: §3 に表示専用の小節、§6 に古い noriba の症状を足す。タブのない行のターゲット検出を説明している箇所 (§3.2) に「表示専用では拾わない」と添える。
- **不変条件** `.agents/rules/invariants.md` §19: 「Whole or Nothing」(スクロールのリセット)、「Rows without a Tab」(ターゲット検出)、「Pane Geometry」(薄い色、ペインを組み立てる経路) に表示専用の例外を明記する。「Insert Is GUI-only」には「表示専用のリストからは挿入しない」を足す。
- **`docs/architecture.md`**: リストの記述に 1 行足す。
- **`skills/noriba-list/SKILL.md`** の既存の記述: タブのない行の説明に「`--display-only` では拾わない」と添える。
- スキルを変えたら、同じリリースで `~/.dotfiles/claude/skills/` にコピーする (既存の運用)。

## 6. 検証戦略 (テスト方針、noriba-gallery 先行検証、QA マニフェスト)

### 6.1 単体テスト (TDD)

| 層 | テスト |
|---|---|
| `noriba-viewer::protocol` | `display_only: true` が往復する。`false` は書き出されない。`display_only` のない古い JSON が `false` で読める |
| `noriba-cli::args` | `list set --display-only` を受け付ける。`--title` と `-` と組み合わせられる |
| `noriba-cli::usage` | `list set --help` に `--display-only` と説明が出る |
| `noriba-cli::list_input` | 表示専用ではタブのない行が `open: None` になり、`is_file` が一度も呼ばれない (呼ばれた回数を記録するモックで確かめる)。タブのある行は今までどおり開ける。ラベルの長さのチェックは今までどおり |
| `state::list` | 表示専用 → 表示専用でスクロールが保たれる。普通 → 表示専用、表示専用 → 普通、消してから表示専用、のどれでも 0 に戻る。`rev` はいつも増える |
| `SidebarListPane` (gallery) | `display_only` で `Insert` のヒットがない。ボタンの矩形が幅 0 になる。ラベルの折り返し幅がボタンの分だけ広い。行の高さの最小値は同じ。開く先のない行も `on_surface` で描かれる |
| `widget_tree` build / draw | 表示専用のリストで `display_only` がノードに渡り、`openable` は `open.is_some()` のまま。`SidebarListInsert` のヒットが 1 つもない。開く先のない行にホバーがない。`build` と `draw` が同じ幾何になる |
| `app` (`AppState` レベル / 既存の list_ops テストの形) | 表示専用のリストで `insert_list_row` が PTY に何も書かない。開く先のある行は `open_list_row` で開ける |

### 6.2 gallery 先行検証

`crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs` のリストの見本に、表示専用の例 (✅ / 🔄 / ⬜ の進捗、開く先のある行とない行の混在) を足し、ボタンがないこと、色、折り返し幅を目で確かめる。

### 6.3 QA マニフェスト

`docs/qa/sidebar-list.toml` に `SLIST-018` 以降として、プロトコル、CLI、状態、ペイン、挿入の止めをそれぞれ自動テストに結び付けて登録する。表示専用と矛盾するようになる既存の項目にも「表示専用を除く」と添える。対象は、置き換えでスクロールを戻す項目、薄い色の項目、挿入ボタンとそのヒットの項目、タブのない行のターゲット検出の項目。`cargo xtask qa lint` を通す。

### 6.4 実機確認

Windows と macOS の両方で次を確かめる。

1. `printf '✅ Task 1\n🔄 Task 2 — src/app.rs\n' | noriba-cli list set --display-only --title SDD` でボタンが出ない。`src/app.rs` がクリックできる行にならない。色が普通。
2. 30 行のリストを下までスクロールしてから、表示専用で置き換えても位置が保たれる。

SDD スキルは、この Issue の実装そのものを SDD で回すときに進捗リストが出るかで試す。

## 7. レビューと承認ゲート

- [ ] 洋一郎さんがこの spec をレビューし、承認する
- [ ] 承認後に spec をコミットし、`noriba-plan` に進む
- [ ] Gate 1 (両 OS の自動 QA) と Gate 2 (ブランチ全体のレビュー、Security Review を含む) で完了とする
