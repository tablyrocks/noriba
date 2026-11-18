# 設計仕様書: レールのタイルとアイコンボタンのツールチップ

- **Issue**: #238: Sidebar: Show the full project name in a tooltip when hovering a rail tile
- **ステータス**: 承認済み (2026-11-18)
- **日付**: 2026-11-18
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:ui（sidebar / widget_tree / gallery）
- **ブランチ**: `feature/issue-238-rail-tooltip`

## 1. 背景と課題

- レールのタイルは、プロジェクト名の**先頭 2 書記素**しか表示しない（`project_rail.rs` の `tile_label()`）。そのため「PM検討」「PM教育」「PM反省会」のように先頭が同じプロジェクトは見分けられない（#232）。
- ユーザーはふだん、レール上のタイルの**位置**でプロジェクトを覚えている。足りないのは、自信がないタイルを、メイン画面をそのプロジェクトに切り替えずに確かめる手段。
- noriba にはアプリ内のツールチップがまだない。`IconButton::label`（doc コメントは "Optional tooltip or accessible label"）はあるが、`IconButton::draw` は描いておらず、画面に出たことがない。
- ユーザーから、#232 の色分けより先にこのツールチップを出してほしいという要望があった。色に頼らない唯一の手がかりなので、色の区別がつきにくいユーザーにも効く。

## 2. ゴールと非ゴール

### ゴール

1. Canvas（Direct2D / Metal）で描くツールチップを 1 つ実装し、Windows と macOS で共有する。色はテーマのパレットに従う。
2. レールのタイルにホバーすると、タイルの右隣にプロジェクトのフルネームを出す。サイドバーのパネルやターミナルの上に重なってよい。
3. 同じツールチップで、**既存の** `IconButton::label` を出す。対象は次の 5 種類。
   - レール下部の New Project / Settings / Collapse Sidebar・Expand Sidebar
   - プロジェクトヘッダーの New Terminal (Ctrl+Shift+T)
   - メインターミナルの Show/Hide previews (Ctrl+Shift+P / ⌘P)
4. 表示のタイミング：最初は 500 ms 待ってから出す。ツールチップが出ている間か、消えてから 500 ms 以内に別の対象へ移ったときは、待たずにすぐ出す。
5. 次のときに消す：ポインターが対象から離れたとき、クリック、スクロール、キー入力、ウィンドウのフォーカスが外れたとき。
6. ビューアやブラウザのネイティブ WebView の下に隠れない。
7. 長い名前は最大幅 320 DIP で、書記素単位で最大 3 行まで折り返す。それでも収まらないときは、3 行目の末尾を「…」にする。
8. gallery のプレビュー、テスト、QA マニフェストの項目を用意する。

### 非ゴール

- ラベルがないアイコンボタン（閉じる、ブラウザの戻る・進む、カルーセルの矢印、プロジェクト名の変更・削除）にラベルを付けること。これは別の Issue にする。
- ウィンドウがアクティブでないときのツールチップ。両 OS とも、フォーカスがあるときだけ出す（macOS はそもそもアクティブなウィンドウにしかホバーが届かない。Windows もこれに合わせる）。
- キーボードのフォーカスでツールチップを出すこと、スクリーンリーダー向けの accessible name。
- フェードのアニメーション。出るときも消えるときも、1 フレームで切り替える。
- #232 の色分け、#239 のタイルの並べ替え。

## 3. アーキテクチャとアプローチ検討

すべての案で共通：状態は `AppState` に持ち、500 ms の遅延は新しい `DeadlineKind::Tooltip` で管理する。

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| **A: ツリーの最後のノード（採用）** | `build_widget_tree_at` の最後に `WidgetNode::Tooltip` を足す | 「ツリーが画面の正」の流れにそのまま乗る（モーダルと同じ）。`now` を渡せるので、テストでツリーを見るだけで表示を確かめられる。部分描画の仕組みも既存のまま使える | ノードが 1 種類増える |
| B: `draw_scene` の最後に別パス | ツリーには入れず、描画の最後で直接描く | 変更する箇所が少ない | ツリーから外れるので、テストと部分描画の扱いを別に用意する必要がある |
| C: OS の小さなウィンドウ | `status_popup` のようにネイティブのポップアップを使う | WebView には絶対に隠れない | OS ごとに実装が 2 つ必要。Issue の「両 OS で 1 つの実装」に反する |

**推奨と決定：案 A。** WebView の問題は、§5.5 の配置のルールで避ける。

## 4. セキュリティ影響度判定

| 観点 | 該当 |
|---|---|
| Named Pipe / Unix Domain Socket / DACL | なし |
| シェルコマンドの実行、引数、環境変数 | なし |
| 暗号、nonce、鍵（`noriba-messaging`） | なし |
| WebView2 / WKWebView へのファイル公開、外部リソースの読み込み | なし（WebView の矩形を避ける計算に使うだけ） |
| リンクのパス解決、OSC 8 / OSC 7501 | なし |

プロジェクト名はユーザーが入力した文字列だが、Canvas にテキストとして描くだけで、解釈はしない。

`Security Review: Not Required`

## 5. 詳細設計

### 5.1 状態（`AppState`）

```rust
/// #238: what the tooltip points at, captured when the pointer arrives.
pub struct TooltipTarget {
    pub id: WidgetId,
    /// The widget's rect in the hit map the pointer was tested against.
    pub anchor: Rect,
    /// `Right` for rail tiles and rail buttons, `Below` for header buttons.
    pub side: TooltipSide,
    /// The full project name or the button's `IconButton::label`.
    pub text: String,
}

/// #238: the tooltip of the hovered rail tile or labelled icon button.
pub struct TooltipState {
    /// The widget the pointer rests on, while it has a tooltip text.
    pub target: Option<TooltipTarget>,
    /// When the tooltip becomes visible; `None` until the target is set.
    pub show_at: Option<Instant>,
    /// When the last visible tooltip went away; drives the "warm" window.
    pub hidden_at: Option<Instant>,
    /// Set by a click / scroll / key press; cleared when the pointer
    /// leaves `target`, so the same target does not show again under a
    /// resting pointer.
    pub suppressed: bool,
}
```

- 対象になる `WidgetId`：`SidebarProject(pid)`、`NewProjectButton`、`SidebarSettingsButton`、`SidebarCollapseButton`、`SidebarExpandButton`、`NewTerminalButton`、`MainTerminalPreviews`。それ以外へのホバーでは `target = None` にする。
- 「見えている」かどうかは保存しない。`show_at <= now` かつ `!suppressed` かつ ウィンドウにフォーカスがある、から導く。

### 5.2 タイミングの状態遷移

ホバーしている対象が変わったとき（`InputRouter::on_mouse_move` → `App::on_hover_change` の流れ）に、新しいモジュール `app/input/tooltip.rs` の関数を呼ぶ（`router.rs` は 957 行あり、1,000 行の目安に近いため）。

| 起きたこと | 処理 |
|---|---|
| 対象に入った（ウォームでない） | `target` を設定し、`show_at = now + 500ms`。`DeadlineKind::Tooltip` をその時刻で予約する |
| 対象に入った（ウォーム：今ツールチップが見えている、または `now - hidden_at < 500ms`） | `show_at = now` にして、すぐ再描画する |
| 対象から離れた（別の対象に移った場合も含む） | 見えていたら `hidden_at = now`。`target` と `suppressed` をリセットする。ただし、クリックで同じ位置の Collapse Sidebar と Expand Sidebar が入れ替わった場合は、`suppressed` を引き継ぐ |
| クリック、スクロール、キー入力 | 見えていたら `hidden_at = now`。`suppressed = true` |
| フォーカスが外れた、最小化、モーダルを開いた | `target = None`（`set_window_focus` の `drop_link_hover_on_focus_loss` と同じ場所） |
| `DeadlineKind::Tooltip` の期限が来た | 全体を再描画する。ツリーを作るときに `show_at <= now` で見えるようになる |

- `DeadlineKind::Tooltip` は ambient グリッド（100 / 250 ms）に**乗せない**。500 ms ちょうどに出したいので、`BrowserNotice` と同じく、グリッドの外の期限にする。
- `render` の中では invalidate しない（invariants §3 / §10 "Header Label Tick"）。時刻で見た目が変わるので、期限が来たフレームは全体の再描画にする（`FramePolicy` の `drew_time_driven` に入れる）。

### 5.3 ツリーとテキストの取得

- 対象の矩形とテキストは、**ホバーした瞬間**に `App::on_hover_change` で取り、`TooltipTarget` として `TooltipState` に保存する（plan で変更。ボタンの矩形は描画のときにしか計算されないため、ツリーを作るときに取ろうとすると、ボタンのレイアウトを二重に書くことになる）。
  - 矩形：ポインターの当たり判定に使った、直前のフレームのヒットマップ（`HitTestMap::rect_of`）から取る。タイルのヒット矩形は、もともとレールの list の矩形でクリップ済み。
  - テキスト：タイルは `AppState` のプロジェクト名。ボタンは gallery に定数として置いたラベル（`ProjectRail` / `ProjectHeader`）と、Previews ボタンの `previews_label`。
  - 矩形が動く操作（レールのスクロール、クリック、キー入力、リサイズ）では、どれもツールチップを消すので、古い位置に出ることはない。
- `build_widget_tree_at(state, viewport, cell, now, home)` の最後（モーダルの Scrim / Modal よりあと）に、見えているときだけ `WidgetNode::Tooltip { target, avoid }` を 1 つ足す。`avoid` は、そのフレームのビューア / ブラウザのカードの矩形。
- `build_widget_tree_at` はフォントを受け取らないので、折り返しと配置（§5.4 / §5.5）は描画のときに `UiFonts` で行う。
- `WidgetNode::Tooltip` は当たり判定を登録しない。クリックは下のウィジェットにそのまま届く（届いたクリックで、ツールチップは §5.2 のとおり消える）。

### 5.4 Gallery の widget（`noriba-gallery/src/widgets/tooltip.rs`）

OS に依存しない純粋なコードにする（architecture.md）。

- **見た目**：
  - 背景は `palette.terminal_header`、文字は `palette.terminal_fg`。この組み合わせは全テーマでコントラストを確認済み（`themes/mod.rs` の検査）で、どのテーマでも暗い地に明るい文字になる。
  - 枠線は `palette.outline_variant` の 1 px、角丸は `Radius::Xs`、影は `PhaseShadows.level1`。
  - 文字のスタイルは `BodySm`、余白は上下 4 DIP / 左右 8 DIP。
  - 具体的な色の組み合わせは、gallery で 16 テーマを並べて確認してから確定する。
- **折り返し**：`text_layout.rs` に `wrap_graphemes(text, max_w, max_lines, measure) -> Vec<String>` を足す。
  - 書記素単位の貪欲法で折り返す。日本語の名前にはスペースがないので、単語単位では折り返さない。
  - `max_lines` 行目に収まらない残りがあれば、その行を `end_truncate` で末尾「…」にする。
  - 描画は 1 行ずつ `wrap: false` で行う。描画側の `wrap: true` は行数を返さないので使わない。
  - `TextMeasure` のフェイクでテストできる。
- **定数**：`MAX_WIDTH = 320.0` DIP、`MAX_LINES = 3`、`GAP = 6.0` DIP（対象との間隔）。

### 5.5 配置

- **タイル**：タイルの右隣（`tile.right() + GAP`）に置き、タイルの上下中央に合わせる。サイドバーのパネル、またはターミナルの上に重なる。
- **ボタン**：ボタンの下（`button.bottom() + GAP`）に置き、ボタンの左右中央に合わせる。レール下部のボタンは下に余白がないので、タイルと同じく右隣に置く。
- **画面の端**：ウィンドウの内側（端から 4 DIP）に収まるよう、左右・上下にずらす。
- **WebView の回避**：その時点で見えているビューア / ブラウザの WebView の矩形（`viewer_surface()` / `browser_surface()` が `visible` で返す矩形）と重なるときは、左にずらして重ならないようにする。それでも重なるときは、ツールチップを出さない。
  - 補足：WebView はターミナル（最小 320 DIP）の右にあるので、レールのタイルから出したツールチップが WebView に届くことはない。この回避が効くのは、Previews ボタンのように WebView の近くにあるボタンだけ。
- 配置は純粋な関数 `place_tooltip(anchor, size, side, window, avoid: &[Rect]) -> Option<Rect>` にして、単体テストする。

### 5.6 描画

- `walk_and_draw` が `WidgetNode::Tooltip` を最後に描く。描くのは影、角丸の背景、枠線、各行のテキスト。
- テーマを変えても、次のフレームではパレットを読み直すので、特別な処理はいらない。

### 5.7 プラットフォームごとの違い

- 共通のコードは `app/**`、`widget_tree/**`、gallery だけ。Win32 / AppKit の呼び出しは増やさない（invariants §3）。
- macOS：トラッキングエリアは `ActiveInKeyWindow` なので、アクティブでないウィンドウにはホバーが届かない（変更しない）。
- Windows：アクティブでないウィンドウにもマウス移動は届くが、`window_state.focused == false` のときはツールチップを出さない。これで両 OS の動きをそろえる。
- macOS のシートが key になるのはフォーカスの変化として扱わない（invariants §5）。シートを開いたときは「モーダルを開いた」として消える。

### 5.8 ファイル構成と行数

| ファイル | 変更 |
|---|---|
| `noriba-gallery/src/widgets/tooltip.rs` | 新規（見た目、サイズ計算、配置） |
| `noriba-gallery/src/text_layout.rs` | `wrap_graphemes` を追加（329 行 → 約 400 行） |
| `noriba-gallery/src/viewer/tooltip_section.rs` | 新規（gallery のプレビュー） |
| `noriba-gui/src/state/app_state.rs` | `TooltipState` のフィールドを追加（826 行。構造体は `state/tooltip.rs` に分ける） |
| `noriba-gui/src/app/input/tooltip.rs` | 新規（§5.2 の状態遷移） |
| `noriba-gui/src/app/frame_deadlines.rs` | `DeadlineKind::Tooltip` |
| `noriba-gui/src/widget_tree/{node,build}.rs`、`draw/tooltip.rs` | ノード、作成、描画 |
| `router.rs`、`router_wheel.rs`、`lifecycle/window_state.rs` | 消すための呼び出しを数行ずつ |

## 6. 検証戦略

### 6.1 単体テスト（OS に依存しない）

- `text_layout`：ASCII と日本語の折り返し、3 行を超えたときの末尾「…」、1 書記素も入らない幅のとき、空文字。
- `tooltip.rs`：右隣に置く、下に置く、画面の端でずらす、WebView を避ける、避けられないときは `None`。
- `ProjectRail` / ボタンからのラベルの取り出し。

### 6.2 AppState / InputRouter のテスト（`app/tests/tooltip.rs`）

`app/tests/links_hover.rs` の `InputHost` スタブと `build_widget_tree_at(now)` を使う。

- タイルにホバーすると、499 ms ではツリーに `Tooltip` がなく、500 ms ではあり、`lines` がフルネームになる。
- `DeadlineKind::Tooltip` が `now + 500ms` で予約される。
- 見えている間に隣のタイルへ移るとすぐ出る。消えてから 500 ms 以内なら同じ。それ以降は再び待つ。
- クリック、スクロール、キー入力で消え、同じ対象の上ではもう出ない。離れて戻ると再び出る。
- フォーカスが外れると消える。フォーカスがないときは出ない。
- ラベルのあるボタン 5 種類でラベルが出る。ラベルのないボタンでは出ない。
- `Tooltip` ノードはクリックを奪わない（下のタイルが当たり判定に残る）。

### 6.3 Gallery と見た目

- gallery に、短い名前、日本語の長い名前（3 行と「…」）、ボタンのラベルを並べたセクションを足す。
- 全テーマ（16 種類）で、ライトとダークの両方を目で確認する。
- pixel のベースラインを更新する（`cargo xtask qa bless`、invariants §15）。

### 6.4 QA マニフェスト

- `docs/qa/sidebar.toml` に、タイルのツールチップ（遅延、ウォーム、消える条件、フォーカス）を追加する。
- ボタンのツールチップと WebView の回避は、該当するマニフェスト（ui 系）に追加する。
- OS に依存しない挙動は、Windows 専用でゲートされたテストファイルを参照しない（process.md）。
- `cargo xtask qa lint` を通す。

### 6.5 完了条件

- `cargo check-win` / `cargo check-mac` / `cargo fmt --all --check` / `cargo test --workspace` を通す。
- Gate 1（両 OS の自動 QA）と Gate 2（レビュー）を通す。

## 7. レビューと承認ゲート

- [x] 洋一郎さんがこの spec をレビューして承認する
- [ ] 承認後に spec をコミットし、`noriba-plan` に進む

### 決定事項（ブレインストーミングで合意済み）

| 論点 | 決定 |
|---|---|
| ボタンの対象 | 既存のラベルだけ。ラベルがないボタンへの追加は別 Issue |
| 表示のタイミング | 500 ms。表示中か、消えてから 500 ms 以内なら、待たずにすぐ出す |
| アクティブでないウィンドウ | 両 OS とも出さない |
| 長い名前 | 最大 320 DIP、書記素単位で 3 行まで折り返し、それでも収まらなければ末尾「…」 |
| 作り方 | 案 A（ツリーの最後のノード） |
