# 設計仕様書: rail のプロジェクトタイルの並べ替え

- **Issue**: #239: Sidebar: Let users reorder project tiles in the rail by dragging or with the keyboard
- **ステータス**: 承認済み (2026-11-19)
- **日付**: 2026-11-19
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:ui (Sidebar)

## 1. 背景と課題

ユーザーは rail のプロジェクトを主に**位置**で覚えている（Slack のワークスペースと同じ）。しかし今の rail の並び (`AppState::projects`) は作成順に固定で、変わるのは作成と削除のときだけ（invariants §10 "Display Order vs MRU"）。そのため、よく使うプロジェクトを上の方にまとめておくことができない。#232 で予定しているタイルごとの色と組み合わせると、ユーザーが自分で決めた位置は rail をぱっと見て読み取る速さに大きく効く。

### 1.1 Issue 本文の事実誤認（この spec で訂正する）

Issue #239 本文の次の 2 点は、今のコードと合っていない。

| Issue の記述 | 実際のコード |
|---|---|
| プロジェクト巡回のショートカットは Ctrl+Shift+←/→ | 巡回は **Ctrl+Shift+↑/↓**（Mac は ⌘↑/↓）、`CycleProjectPrev/Next`（`shortcut.rs:191-192`）。Ctrl+Shift+←/→ は同じプロジェクトの中でのターミナル移動 `FocusPrev/NextTerminal`（`shortcut.rs:193-194`） |
| 巡回は MRU 順をたどる（Items 4「並べ替えても、巡回が使う MRU 順は変わらない」） | 巡回は**表示順** `App::project_cycle_order()` = `AppState::projects` の並びをたどる（`terminal_ops.rs:478`、`project_cycle.rs:34`、`menu.rs:370`）。MRU (`project_mru`) を使うのは「アクティブなプロジェクトを削除したとき、次にどれをアクティブにするか」だけ |

このため、並べ替えると巡回の順番も**新しい表示順に変わる**。これは rail で見える上下の並びと ↑/↓ で動く順番がいつも一致するという意味で望ましい挙動として採用する（2026-11-19 洋一郎さん決定）。Items 4 は次の意味に読み替える。

- 並べ替えても `project_mru` は変わらない。
- 巡回しても表示順 (`AppState::projects`) は変わらない（今の挙動のまま）。

## 2. ゴールと非ゴール

### ゴール

- **G1 ドラッグ**: rail のタイルをドラッグすると、プロジェクトの並びが変わる。ドラッグ中は浮いたタイルと挿入位置の線（ドロップ位置の表示）を描く。
- **G2 クリックはそのまま**: 動かさずに離した押下は、今と同じ普通のクリックになる。プロジェクトの切り替えは今と同じく**押した瞬間**に行う（ドラッグされるタイルはその時点でアクティブになる）。
- **G3 メニュー**: View メニューの Previous Project / Next Project の後ろに **Move Project Up / Move Project Down** を足す（アクティブなプロジェクトを 1 つ上／下へ動かす。ショートカットはなし、端では無効）。
- **G4 デフォルトのプロジェクト**: 名前の変更も削除もできないデフォルトのプロジェクトも、ほかと同じく動かせる（先頭に固定しない）。
- **G5 保存**: 新しい並びは既存の workspace の保存（`AppState::projects` の順）で保存され、次の起動で戻る。
- **G6 MRU と分離**: 並べ替えは `project_mru` を変えない。巡回は表示順を変えない。
- **G7 自動スクロール**: rail がスクロールしている（タイルが入りきらない）とき、ドラッグ中のポインタが rail のリストの上端／下端に近づくと、その方向へ自動でスクロールする。
- **G8 検証**: テスト、gallery でのドラッグ中の見た目のプレビュー、QA マニフェストの項目。

### 非ゴール

- **並べ替えのキーボードショートカット**（Issue の Items 2）。候補だった Windows の Ctrl+Shift+Alt+↑/↓ は invariants §4「Alt / Option belongs to the shell」と、それを見張るテスト `alt_combos_return_none_after_alt_group_removal`（`shortcut.rs:427`）にぶつかる。例外を作るより、キーを作らないことにした（2026-11-19 洋一郎さん決定）。キーボードだけで操作したい場合はメニューを使う。
- サイドバーのパネル側（ターミナルの行や ELSEWHERE のカード）の並べ替え。
- ターミナルの並べ替え。
- プロジェクトのフォルダ分けやピン留め。
- OS ネイティブのドラッグ＆ドロップ（OLE `DoDragDrop` / `NSDraggingSession`）。rail の外やほかのアプリへのドロップは扱わない。
- タッチ操作専用の長押しドラッグ。
- 並べ替えのアニメーション（タイルが滑らかに移動する動き）。挿入線と浮いたタイルだけで足りる。
- `noriba-cli` からの並べ替え。

## 3. アーキテクチャとアプローチ検討

### 案 A: ドラッグ中に並びをその場で入れ替える

ポインタがタイルの真ん中を越えるたびに `AppState::projects` を直接入れ替えて、離したら保存する。Esc を押したら、押したときの並びに戻す。

- 利点: 描くものが増えない。
- 欠点: ドラッグ中に保存の対象になる状態が変わり続けるので、Esc で元に戻す処理や、途中で起きること（プロジェクトの削除、フォーカスが外れる、モーダルが開く）の後始末が増える。Issue が求めるドロップ位置の表示もない。

### 案 B: ドロップするまで状態に触らず、浮いたタイルと挿入線を描く（採用）

App 側はドラッグの情報（`RailDrag`）だけを持ち、gallery の `ProjectRail` に `with_drag(...)` で渡す。rail が浮いたタイルと挿入線を描き、**挿入位置の計算も rail 自身が行う**（geometry single source of truth）。離したときに `AppState::move_project` で 1 回だけ並べ替えて保存する。メニューでの並べ替えも同じ `move_project` を通す。

- 利点: キャンセルは「ドラッグの情報を捨てる」だけ。保存は 1 回で済む。ドラッグ中の見た目を gallery で単体プレビューできる。
- 欠点: 描画（浮いたタイル + 挿入線）と自動スクロールの分だけ、案 A より少しコードが増える。

### 案 C: OS のドラッグ＆ドロップを使う

- 利点: OS 標準の見た目になる。
- 欠点: Win/Mac で別々に実装することになり、ウィンドウの中だけで並べ替えるには大げさ。外部ファイルのドロップ（`app/input/dnd.rs`）とも混ざる。

### 推奨と決定

**案 B を採用**（2026-11-19 洋一郎さん決定）。保存の対象になる状態にはドロップの瞬間まで一切触れないので、キャンセルと後始末で事故が起きにくい。また、gallery で見た目を先に確かめる noriba の進め方にも合う。

## 4. セキュリティ影響度判定

| 観点 | 該当 |
|---|---|
| Named Pipe / Unix Domain Socket / DACL | なし |
| シェルの実行、引数、環境変数 | なし |
| 暗号、nonce、鍵 (`noriba-messaging`) | なし |
| WebView2 / WKWebView へのファイル公開、外部 web リソース | なし |
| ターミナルのリンクのパス解決、OSC 8 / OSC 7501 | なし |

保存は既存の `workspace.toml` に、すでに保存しているプロジェクト配列の**順番**を書くだけで、新しい項目は増えない。

**Security Review: Not Required**

## 5. 詳細設計

### 5.1 状態: `AppState::move_project`

`crates/noriba-gui/src/state/app_state.rs`（今 831 行）に、純粋なロジックを 1 つ足す。

```rust
/// Move project `pid` to `to` in the display order (`to` is the index in
/// the order after removal, clamped to the end). Returns whether the order
/// changed. Never touches `project_mru`, `active_project` or
/// `last_active_terminal`.
pub fn move_project(&mut self, pid: ProjectId, to: usize) -> bool
```

- `to` は「`pid` を抜いたあとの並びの中での位置」。範囲外の値は末尾に丸める。並びが変わらなければ `false` を返す。
- 並びが変わったら `sidebar_reveal_pending = true`。reveal が見える範囲に入れるのは**アクティブなプロジェクト**のタイル（`build.rs:415`）。動かすプロジェクトは、ドラッグでは押した瞬間に、メニューでは最初からアクティブなので、これで動かしたタイルが見える範囲に入る。
- workspace を dirty にするのは呼び出し側の App で、既存の `App::mark_dirty()`（`app/mod.rs:454`）を使う。
- メニューでの 1 つ上／下は `move_project_by(pid, -1 | +1) -> bool` として足す（端なら `false`）。
- デフォルトのプロジェクト (`is_default`) も区別せずに動かす。
- ほかの行数が増えすぎる場合は `app_state_nav.rs` と同じように、`app_state_order.rs` などに分ける。

並べ替えたあとの App 側の処理（`App::move_project` / `App::move_active_project(up)`）:

1. モーダルが出ているとき（`modal_stack` が空でない）は何もしない（メニューの `menu_item_enabled` で弾かれるが、念のための保険）。
2. `AppState::move_project*` を呼ぶ。`false` なら何もしない。
3. `App::mark_dirty()`（既存の保存経路で `projects` の順番が書かれる。`persist.rs:44` / `100`）。
4. `invalidate()`。

#### invariant の変更

invariants §10 "Display Order vs MRU" の「The display order (`AppState::projects`, saved) changes only on create / delete」を、「changes only on create / delete / move (`AppState::move_project`, #239)」に書き換える。「巡回は表示順をたどり、MRU は使わない」「activation が更新するのは `project_mru` と `last_active_terminal`」はそのまま。並べ替えは `project_mru` を変えない、を追記する。§10 "Sidebar Reveal & Scroll Clamping" の `sidebar_reveal_pending` を立てるものの一覧に `move_project` を足す。

### 5.2 キーボード

キーボードショートカットは作らない（非ゴール参照）。`shortcut.rs` と invariants §4 には触れない。

**巡回中の並べ替え**: Windows で Ctrl+Shift を押したまま ↑/↓ で巡回している途中（`InputRouter` の巡回状態）に rail のドラッグを離した場合や、Mac で ⌘ を押したまま巡回している途中にメニューから並べ替えた場合、巡回の開始時に取った並びの写し（`project_cycle.rs:21`）が古くなり、次の ↑/↓ で位置が飛ぶ。そのため、並べ替えの前に進行中の巡回を確定する（`commit_cycle_mru`。今はモーダルを開く shortcut だけがこれをしている、`router.rs:415-427`）。ドラッグを離す処理とメニューの処理の両方で、`App::move_project*` を呼ぶ前に確定する。

### 5.3 メニュー: Move Project Up / Move Project Down

`crates/noriba-gui/src/app/menu.rs`（今 770 行）と `platform/macos/menu.rs`（今 318 行）:

- `ShortcutAction` には足さず、`MenuCommand` に `MoveProjectUp` / `MoveProjectDown` を足す（`Copy` / `About` と同じメニュー専用のコマンド）。`menu_key_equivalent` は `None` を返す（ショートカットの表示なし）。
- View メニューの `CycleProjectPrev` / `CycleProjectNext` の直後に足す（Windows の `MenuSection` と Mac の View メニューの両方）。
- 表示名: `"Move Project Up"` / `"Move Project Down"`。
- tag は既存の番号と重ならない値を割り当てる（`menu.rs:64-108` の tag ↔ `from_tag` の表）。
- 更新するテストと表: `MENU_COMMANDS: [_; 15]` と並び順のテスト（`menu.rs:36` / `477`）、`WINDOWS_MENU` の View のテスト（`menu.rs:687` / `713`）、Mac の View の一覧（`macos/menu.rs:188-198`）とその assert（`macos/menu.rs:286`）。
- `menu_item_enabled`: アクティブなプロジェクトがあって、その方向に動ける（一番上で Up、一番下で Down はできない）ときだけ有効。モーダルが出ているときは、ほかの項目と同じく無効。
- メニューからの実行は `menu_item_enabled` を確かめ直してから `App::move_active_project(up)` を呼ぶ（既存の流れのとおり）。

### 5.4 マウス: ドラッグの状態機械

新しいモジュール `crates/noriba-gui/src/app/input/rail_drag.rs` を作る（`router.rs` は 960 行なので、そこへは呼び出しを数行足すだけにする）。

```rust
/// A press on a rail tile that may become a reorder drag (#239).
pub(crate) struct RailDrag {
    pid: ProjectId,
    /// The press point in DIP.
    press: (f32, f32),
    /// The latest pointer point in DIP.
    pointer: (f32, f32),
    /// The pointer moved past `DRAG_THRESHOLD_DIP` at least once.
    started: bool,
}
```

置き場所は `App` の専用のフィールドにし、`App::rail_drag()` で読めるようにする。`AnimationState` には**入れない**（`AnimationState::is_active()`（`animation.rs:110`）がドラッグの間ずっと animation tick を回してしまうため。フレームは移動のたびの `invalidate()` と 5.6 の deadline だけで足りる）。widget tree の build はこれを読んで rail に渡す。

`InputRouter` との結び付け（`router.rs` には数行だけ足し、本体は `rail_drag.rs`）:

- ドラッグ中（`RailDrag` がある間）は `noriba_drag_active` と `press_in_flight`（`router.rs:270-275`）を真にする。そうしないと、ビューアやブラウザのページが出ているとき、ページの上を通る移動と離す操作がページに渡ってしまい、ドラッグが止まる。
- `on_mouse_move` / `on_mouse_up` の先頭近く（スプリッターのドラッグと同じ位置、`router.rs:718` 付近）で rail のドラッグを処理する。離す操作は Selection へのフォールバック（`router.rs:870` 付近）より前で受ける。

流れ:

1. **押下**（`on_mouse_down`、左ボタン、`click_count == 1`、ヒットが `WidgetId::SidebarProject(pid)`）: 今と同じく `SelectProject(pid)` を dispatch してプロジェクトを切り替える。そのあと `RailDrag { started: false }` を作る。ダブルクリック以上（`click_count >= 2`）と左以外のボタンではドラッグを作らない。
2. **移動**（`on_mouse_move`、左ボタンを押したまま）: `pointer` を更新する。押した位置から縦横どちらかに `DRAG_THRESHOLD_DIP = 4.0` 以上離れたら `started = true`。`started` の間は毎回 `invalidate()`。`started` になる前は何も描かない（普通のクリックと見分けがつかない）。
3. **離す**（`on_mouse_up`、左）: `started` なら rail に挿入位置を聞いて（5.5）`App::move_project(pid, to)` を呼ぶ。`started` でなければ何もしない（クリックの処理は押下のときに済んでいる）。どちらの場合も `RailDrag` を捨てる。
4. **キャンセル**（並べ替えずに `RailDrag` を捨てる）。今あるキャプチャ喪失の合図は `WM_CAPTURECHANGED` ではなく、フォーカスの変化（`lifecycle/window_state.rs:53-66`。Windows の `WM_ACTIVATE`、Mac の `windowDidResignKey`）なので、それを使う:
   - ドラッグ中に Esc（キーは PTY に送らない。ドラッグ中でなければ今の Esc の扱いのまま）
   - ウィンドウがフォーカスを失った（Alt+Tab、⌘Tab など）
   - モーダルやシートが開いた（`push_modal`、`modal_ops.rs:420`）。プロジェクトの削除はモーダル経由でしか起きない（`modal_ops.rs:692`）ので、これで「ドラッグ中のプロジェクトが消える」場合も覆える
   - サイドバーの開閉（`App::toggle_sidebar`。既存の「開閉はドラッグを終わらせる」invariant と同じ）
   - 離す操作が失われていた場合: 次の左ボタンの押下で、残っていた `RailDrag` を捨ててから今の押下を処理する
   - invariants §4 の「マウスの移動でドラッグの状態を消さない」に従い、移動のたびのキャンセル判定はしない
   - ドラッグ中にプロジェクトが**増える**ことはありうる（`noriba-cli` など）。`RailDrag` はインデックスではなく `pid` で持ち、離したときに `pid` から今の位置を引き直して `to` を丸める。`pid` が見つからなければキャンセル
5. **ツールチップ**: `RailDrag` があるあいだは rail のツールチップ（#238）を出さない。押下のときに今と同じく `dismiss_tooltip()` する。`dismiss_tooltip` が抑えるのは同じ対象だけなので、ドラッグ中は `sync_tooltip_hover`（`app/input/tooltip.rs:73`）が対象なしを返すようにする（別のタイルの上を通っても新しい待ち時間を始めない）。
6. **`grab_dy`**: 一部が隠れたタイルを押すと、押下のときの reveal で rail がスクロールする。`grab_dy` は押下の座標と、**スクロールしたあと**のタイルの矩形から求める（最初に `started` になったときに、最新の木から計算する）。
7. **カーソル**: 形は変えない（今の `CursorShape` に「つかむ」形はなく、足すほどの価値はない）。

ポインタが rail の外（パネルや terminal、ページの上、ウィンドウの外）に出ても、ドラッグは続く。挿入位置は縦の位置だけで決め、rail のリストの範囲に丸める。Windows は左ボタンの押下ごとに `SetCapture` している（`platform/windows/wnd_proc.rs:321`）ので、ウィンドウの外の移動と離す操作も受け取れる。

### 5.5 描画と挿入位置: `ProjectRail::with_drag`

`crates/noriba-gallery/src/widgets/project_rail.rs`（今 527 行）。挿入位置を計算できるのは rail だけにする（geometry single source of truth）。

```rust
/// A reorder drag shown by the rail (#239).
pub struct RailDragView {
    /// Index of the dragged tile in `tiles`.
    pub source: usize,
    /// Pointer y in window DIP.
    pub pointer_y: f32,
    /// Offset of the press inside the tile, so the floating tile does not
    /// jump to the pointer.
    pub grab_dy: f32,
}

impl ProjectRail {
    pub fn with_drag(self, drag: Option<RailDragView>) -> Self;
    /// The slot the dragged tile would land in (0..=n, in the order with the
    /// source still present), from the pointer y and the current scroll.
    pub fn drop_slot(&self, pointer_y: f32) -> usize;
    /// `drop_slot` converted to the `to` of `AppState::move_project`
    /// (the order after the source is removed).
    pub fn drop_index(&self, drag: &RailDragView) -> usize;
}
```

- **挿入位置**: タイル `i` のセル (`CELL_PX = 32`、間隔 `TILE_GAP_PX = 6`) の縦の中心より上にポインタがあれば slot `i`、すべての中心より下なら slot `n`。スクロール量 (`scroll_y`) とリストの上の余白 (`LIST_TOP_PAD_PX`) を考えに入れる。
- **元のタイル**: 元の位置にそのまま描くが、薄くする。`Canvas` にはグループ全体の opacity やレイヤーがなく（`noriba-render` `canvas.rs:31-81`）、塗りと線の alpha だけがあり、テキストは `Rgb` を受け取る。そのため、タイルを描く関数（`draw_tile`）に alpha を通すか、タイルの上に半透明の surface 色の矩形を重ねる。どちらにするかは gallery での見た目で決める（計画の最初のタスク）。
- **浮いたタイル**: ポインタに合わせて `pointer_y - grab_dy` の位置に、元のタイルと同じ見た目（名前、ステータスのドット）で描く。リストの見える範囲に丸め、ボタン（`+` / ⚙ / `«`）の領域には入れない。弾む動き（bounce）は止める。
- **挿入線**: slot の境目（タイルの間隔のまんなか）に、幅 = タイルの幅、高さ 2 DIP の線を `palette.primary` で描く。slot が `source` か `source + 1` のとき（落としても並びが変わらないとき）は描かない。
- **ヒットテスト**: ドラッグ中もヒットテストの結果は今のまま（浮いたタイルにはヒットの領域を作らない）。
- 行数が 1,000 行に近づく場合は `project_rail_drag.rs` に分ける。

gui 側の流れ:

- `build_sidebar_node` は gallery の rail を作ったあと捨て、`draw_sidebar` が `WidgetNode::Sidebar` から `ProjectRail` を作り直している（`widget_tree/draw/sidebar.rs:51`）。そのため `WidgetNode::Sidebar` にドラッグの欄（`Option<RailDragView>`）を足し、build で `App::rail_drag()` が `started` のときだけ埋め、draw でも `with_drag` を呼ぶ。
- 離したときの挿入位置は、`App::last_tree`（`app/mod.rs:188`。サイドバーの矩形、タイル、`rail_scroll_y` を持つ）から gallery の `Sidebar` / `ProjectRail` を作り直し、その `drop_index` で求める。作り直す処理は draw と共通の 1 つの helper にする（geometry の計算を 2 か所に書かない）。`last_tree` が `None` ならキャンセル。

### 5.6 自動スクロール

- rail のリストの見える範囲の上端／下端から `AUTOSCROLL_EDGE_DIP = 24` の内側にポインタがあり、その方向にまだスクロールできるとき、`rail_scroll_y` を動かす。
- 速さは端に近いほど速くする（端からの距離 0 で最大 `AUTOSCROLL_MAX_DIP_PER_S = 480`、境目で 0 に比例）。経過時間で計算する（フレームの間隔に依存させない）。`RailDrag` に最後にスクロールした時刻（`Instant`）を持たせる。
- フレームは新しい `DeadlineKind::RailAutoScroll` で 16 ms ごとに予約する。端の範囲から出たとき、ドラッグが終わったとき、それ以上スクロールできないときは予約しない（止まっているときにフレームを回さない。ambient tick には乗せない）。
- **スクロールを進める場所**: `on_deadline` は今は invalidate するだけ（`frame_deadlines.rs:328`）。スクロール量の計算と `rail_scroll_y` の更新は、render の**前**（deadline を受けて render に入る前の Phase A、またはマウスの移動の処理）で行い、render の中ではしない（invariants §3 の「render の中で invalidate しない」に従う）。
- `DeadlineKind` を足すと、enum、構造体の欄、arm / disarm、`rendered`、`deadline_of`、`earliest`、`is_ambient` のテスト、doc comment をそろえて直す必要がある（計画で漏れなく並べる）。
- スクロールの上限下限の丸めは、既存の build の丸め（`rail_scroll_y` の clamp）に任せる。
- ポインタが動かなくても自動スクロールで挿入位置は変わるので、毎フレーム描き直す。

### 5.7 クロスプラットフォームの差

| 項目 | Windows | macOS |
|---|---|---|
| メニュー | View の `MenuSection` | View の NSMenu (`validateMenuItem:` → `menu_item_enabled`) |
| ウィンドウ外のドラッグ | 左の押下ごとの `SetCapture`（`wnd_proc.rs:321`） | AppKit の `mouseDragged:` はボタンを押している間ウィンドウ外でも届く |
| キャンセルの合図 | `WM_ACTIVATE` からのフォーカスの変化 | `windowDidResignKey` からのフォーカスの変化 |

状態機械と描画は共通コード（`App` / `InputRouter` / gallery）に置き、OS ごとのコードは増やさない（キャンセルの合図をすでにある経路から受けるだけ）。

### 5.8 そのほかへの影響

- **プロジェクトの順番を使うほかの場所**。どれも並べ替えについてきてよい（rail と同じ順になるほうが自然）と判断する。計画で 1 つずつ確かめる:

  | 場所 | 使い方 | 並べ替えの影響 |
  |---|---|---|
  | `status_item/summary.rs:162` | トレイ／メニューバーのポップアップの行の順 | rail と同じ順になる（望ましい） |
  | `widget_tree/elsewhere.rs:119` | ELSEWHERE のカードの同順位のときの並び | 同順位の並びだけが変わる |
  | `lifecycle/shared_state.rs:54` / `81` | `project_names` / sessions_meta | 順番が変わるだけ |
  | `state/app_state_nav.rs:29` | 起動時の `seed_project_mru` | 起動直後の MRU の初期の並びが表示順に従う（今と同じ規則） |
  | `lifecycle/boot_spawn.rs:163` | 起動時にシェルを立ち上げる順 | 順番が変わるだけ |
  | `messaging.rs:430` | 所属の判定だけ | 影響なし |
  | `terminal_ops.rs:207`、`app_state.rs:425` | `.first()` へのフォールバック | 5.9 を参照 |
- **リモート端末の表示とメッセージング**: 相手側の表示順はこの機能の対象外（相手の rail には関係しない）。

### 5.9 デフォルトのプロジェクト

デフォルトのプロジェクト (`is_default`) は名前の変更と削除ができないだけで（`app_state.rs:395`、`menu.rs:303`、`widget_dispatch.rs:49` / `62`）、先頭にあることを前提にしたコードはない。ほかと同じく動かせるようにする。

表示順の先頭 (`.first()`) を使うフォールバックは 2 か所ある。どちらも「アクティブなプロジェクトがない」（`terminal_ops.rs:207`）、または「MRU が空」（`app_state.rs:425`、アクティブなプロジェクトを削除したとき）という特殊な場合だけで使われる。並べ替えたあとは、デフォルトではなく**表示順の先頭**が選ばれることになる。これは「rail の一番上」という見た目と一致するので、そのままにする。

## 6. 検証戦略

### 6.1 単体テスト（TDD、`cargo test`）

- `AppState::move_project`: 上へ／下へ／先頭へ／末尾へ／同じ位置（`false`）／範囲外（末尾に丸める）／`project_mru`・`active_project`・`last_active_terminal` が変わらない／`sidebar_reveal_pending` が立つ。
- `move_project_by`: 端では `false`。
- 巡回: 並べ替えたあとの `project_cycle_order()` が新しい順番になる。巡回しても表示順が変わらない（既存のテストを残す）。
- 保存: 並べ替え → 保存 → 読み込みで順番が戻る（`persist.rs` のテストの形）。
- 巡回中の並べ替え: 進行中の巡回を確定してから並べ替える（次の ↑/↓ が新しい順番から進む）。
- デフォルトのプロジェクトも動かせる。
- メニュー: `MenuCommand::MoveProjectUp/Down` の tag の往復、表示名、ショートカット表示なし（`menu_key_equivalent` が `None`）、View メニューでの位置（Windows / Mac）。
- `menu_item_enabled`: 端で無効、モーダルの間は無効、プロジェクトが 1 つだけのときは両方無効。
- `ProjectRail::drop_slot` / `drop_index`: タイルの中心の上下、先頭より上、末尾より下、スクロールしているとき、source の前後（並びが変わらない slot）。
- 挿入線: 並びが変わらない slot では描かない（描画のテストは既存の `project_rail_tests.rs` の形で）。
- ドラッグの状態機械（`AppState`／`App` レベル。`App::new` が作れないテストは既存のパターンに従う）: しきい値の手前で離す → 並びは変わらず、プロジェクトは押したときに切り替わっている／しきい値を越えて離す → 並べ替え／Esc・フォーカスを失う・モーダル・サイドバーの開閉でキャンセル／離す操作が失われたあとの次の押下で古いドラッグを捨てる／ドラッグ中に増えたプロジェクトがあっても `pid` で正しく動かす／ダブルクリックではドラッグを作らない／ページ（ビューア・ブラウザ）が出ているときもドラッグが続く（`noriba_drag_active`）／ドラッグ中はツールチップを出さない。
- 自動スクロール: 端の範囲にいる間だけ `DeadlineKind::RailAutoScroll` を予約する。経過時間からスクロール量を計算する純粋関数のテスト。

### 6.2 gallery での先行確認

`noriba-gallery` のショーケースに「rail のドラッグ中」のサンプルを足す（浮いたタイル、薄くした元のタイル、挿入線。並びが変わらない slot の例も）。実装の最初のタスクとして、見た目を洋一郎さんに確認してもらう。

### 6.3 QA マニフェスト

- `docs/qa/sidebar.toml`: ドラッグでの並べ替え、クリックとの見分け、挿入線、キャンセル、自動スクロール、MRU と分けていること。
- `docs/qa/menu-dnd.toml`（またはメニューを扱っているマニフェスト）: Move Project Up / Down の表示と有効・無効。
- `docs/qa/persistence.toml`: 並びが保存され、次の起動で戻ること。
- `cargo xtask qa lint` が通ること。
- 手動の確認（Gate の完了条件ではない、ドッグフーディング）: 両 OS の実機でのドラッグの感触、ビューアやブラウザのページの上を通るドラッグ、ウィンドウの外で離したとき。

### 6.4 ドキュメント

- `.agents/rules/invariants.md` §10 の書き換え（5.1）と、ドラッグの invariant の追加（ドロップするまで `AppState::projects` を変えない、挿入位置は `ProjectRail` だけが計算する）。
- ユーザーガイドのサイドバーの章（ドラッグでの並べ替えと、メニューの Move Project Up / Down）。

## 7. レビューと承認ゲート

- [ ] この spec を洋一郎さんがレビューして承認する。
- [ ] 承認後に spec をコミットし、`noriba-plan` で実装計画を作る。
- [ ] Issue #239 本文の Items 2（キーボード → メニューに置き換え）と Items 4（1.1 の訂正）を直すかどうかを決める（直す場合は英語で、承認を得てから編集する）。
