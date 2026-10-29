# noriba v0.5.30 設計: プレビューカルーセルを隠してメインに高さを渡す (Issue #139)

**作成日:** 2026-10-29
**状態:** 2026-10-29 の brainstorming (洋一郎さん、ブラウザのモックアップでボタンの置き場所を決めた) の決定を反映。builder check (subagent) は「計画を左右する未決事項なし」。事実の訂正 4 件 (保存の場所、`push_wants` の呼び出し、pixel baseline の範囲、プロジェクト切り替えの resize) を反映済み。2026-10-29 洋一郎さん LGTM。
**Issue:** [#139 UI: hide the preview carousel and give its height to the main terminal and viewer](https://github.com/tablyrocks/noriba/issues/139)
**前提となる文書:**
- UI の構成 (P3): [`../plans/2026-09-14-noriba-ui-reset-p3-composition.md`](../plans/2026-09-14-noriba-ui-reset-p3-composition.md)。右側の列 = `ProjectHeaderBar` (50 px) / `PreviewCarousel` (140 px) / `MainTerminalContainer` (残り) はこの版のもの。
- サイドバーの折りたたみ (v0.5.1): `toggle_sidebar`、`sidebar_collapsed` の保存、View メニューの `Toggle Sidebar` (tag 13)。本書のショートカットとメニューはこれと同じ形にそろえる。
- リモート端末 (#87): `terminal_rows(pid)` がカルーセルの並び (ローカル → リモート)、`remote_wants` が相手に画面を流してもらう範囲。
- ambient tick (v0.5.29、#148): 裏のターミナルの出力は共有の tick で描く。本書はそれを変えない。

## 0. 目的と前提

**目的**: ノート PC で、メインのターミナルで Claude Code に指示しながら隣のビューアで Markdown が書き換わっていくのを見る、という使い方をしている (洋一郎さん)。サイドバーを畳めば幅は足りるが、ヘッダー 50 px とプレビューカルーセル 140 px が高さを食い、ターミナルとビューアの両方が窮屈になる。今はその高さを取り戻す方法がない。

- ターミナルが 1 つだけのプロジェクトでは、カルーセルはメインのターミナルを縮小して映すだけで意味がなく、描画のコストがかかるだけ。
- ターミナルが複数あるプロジェクトでも、1 つのターミナルとビューアに集中したいときは隠したい。

**この版の範囲**: カルーセル**だけ**を隠す。プロジェクトのヘッダー (名前、rename / delete、`+`) とサイドバーは変えない。空いた 140 px はメインのターミナル領域 (ターミナルのカードとビューアのカード) に渡し、PTY はその高さに合わせてリサイズされる。

**成功の基準**:
1. ターミナルのカードのヘッダーにある **↑** (二重矢印) を押すか `Ctrl+Shift+P` / `Cmd+P` を押すと、カルーセルが消え、ターミナルとビューアのカードが 140 px 高くなり、シェルの行数が増える (`tput lines` が増える)。ボタンは **↓** に変わり、押すと元に戻る。
2. 隠すのはそのプロジェクトだけ。別のプロジェクトに移るとカルーセルはそのプロジェクトの状態で出る。
3. カルーセルに並ぶターミナル (ローカル + 見えているリモート) が **1 つ以下**のプロジェクトでは、カルーセルは最初から出ず、ボタンも出ない。ショートカットとメニュー項目は効かない (メニューは無効表示)。
4. カルーセルに並ぶターミナルの顔ぶれが**変わったとき** (ターミナルを開いた / 閉じた、リモートのターミナルが現れた / 消えた)、2 つ以上ならカルーセルは**表示に戻る**。手動で隠した状態は、顔ぶれが変わるまでのもの。
5. リモートの相手との接続が一瞬切れてつながり直しただけでは、カルーセルは出てこない。
6. noriba を再起動すると、各プロジェクトの「手動で隠した」状態が戻る。
7. カルーセルが隠れているあいだ、プレビューカードは描かれない。キー入力の遅延 (v0.5.10 の数値)、ambient tick (v0.5.29) の挙動、サイドバー、モーダル、他のショートカットは今までどおり。

## 1. 決定事項 (2026-10-29、洋一郎さんとの brainstorming)

| # | 論点 | 決定 | 誰の決定 |
|---|---|---|---|
| D1 | 隠すもの | プレビューカルーセルだけ。プロジェクトのヘッダーは残す。空いた高さはメインのターミナル領域 (ターミナル + ビューア) に渡し、PTY をリサイズする | 洋一郎さん |
| D2 | 切り替え方 | 手動 (マウスとキーボードの両方)。View メニューにも項目を置く | 洋一郎さん |
| D3 | 状態の単位 | **プロジェクトごと**。A で隠しても B のカルーセルはそのまま | 洋一郎さん |
| D4 | 1 つ以下のとき | カルーセルに並ぶターミナル (ローカル + リモート) が 1 つ以下なら**常に隠す** (描画もしない) | 洋一郎さん |
| D5 | 顔ぶれが変わったとき | 手動で隠した状態はリセットされ、2 つ以上なら**表示に戻る**。1 つ以下なら D4 で隠れる | 洋一郎さん |
| D6 | リモートの瞬断 | 特別な処理はしない。接続が切れても行は `LinkState::Stale` で残り (`PeerLost`)、150 s 以内に戻れば同じ `TerminalId` (`RemoteHub::id_for(peer, uuid)`) で戻るので、顔ぶれは変わらない。行が消えるのは `Gone` / 一覧から消えた / `PeerGone` / 150 s の期限切れ (`REMOTE_FORGET_AFTER`) / 相手の noriba の再起動のときだけで、それは D5 で表示に戻ってよい変化 | 洋一郎さん (区別できるかの確認を受けて) / 私の調査 |
| D7 | 顔ぶれの比較 | 数ではなく**行の集合** (`terminal_rows(pid)` の `TerminalId` の集合) で比べる。1 つ閉じて別の 1 つを開いた場合も変化として扱う。比較はフレームの組み立てのとき (`build_widget_tree_at`) に 1 回だけ行う。イベントごとには判定しない (相手の再起動で「古い行を消す → 新しい行を足す」が 1 回の同期の中で起きても、途中の状態を見ない) | 私の判断 |
| D8 | ボタンの場所 | **ターミナルのカードのヘッダー** (`MainTerminalContainer`)。ウィンドウの最大化 / 元に戻すボタンのように、右端の枠 (✕ / `⌨ Type` / 空き) の**すぐ左** | 洋一郎さん (ヘッダー案 A とカルーセル上の山形アイコン案 B のモックアップを見たうえで、メインのカードがウィンドウの形なのでそのヘッダーに、と提案) |
| D9 | アイコン | カルーセルが出ているときは **上向き**、隠れているときは **下向き** (高さが縦に伸び縮みするので、斜めの ⤢ ではなく ↑ / ↓) | 洋一郎さん |
| D10 | アイコンの形 | サイドバーの開閉 (`«` / `»`、`IconName::DoubleArrowLeft` / `Right`) にそろえた**二重矢印** (Material Symbols の `keyboard_double_arrow_up` / `keyboard_double_arrow_down`)。プロジェクトの開閉に使う一本線の `ChevronDown` と見分けやすい | 私の判断 (洋一郎さんに提示し、異議なし) |
| D11 | 1 つ以下のときのボタン | **出さない** (無効表示ではなく非表示) | 洋一郎さん |
| D12 | ショートカット | **`P`** (Previews)。Windows `Ctrl+Shift+P`、Mac `Cmd+P`。既存の Ctrl+Shift / Cmd の表 (`1-9`、矢印、`J E B T W N R D`、`C V`、`,`) と重ならない。Mac の `Cmd+P` は一般に「印刷」だが、noriba には印刷のメニューがない | 洋一郎さん (`Enter` 案と比べて) |
| D13 | 保存 | **保存する**。`workspace.toml` の各プロジェクトに `previews_hidden` (§3.3) | 私の推測を洋一郎さんに伝え、異議なし |
| D14 | 名前 | メニュー項目は `Toggle Previews` (`Toggle Sidebar` にそろえる)。ボタンの説明 (`IconButton` のラベル) は `Hide previews (Ctrl+Shift+P)` / `Show previews (Ctrl+Shift+P)` (Mac は `⌘P`)。「最大化」という言葉は使わない (サイドバーまで閉じると誤解されないように) | 私の判断 |
| D15 | リモートの画面の購読 | 隠れているあいだ、そのプロジェクトのリモートのターミナルの画面は**相手に流してもらわない** (`remote_wants` から外す)。アクティブなターミナルがリモートなら、それだけは今までどおり流してもらう | 私の判断 |
| D16 | リリース | **v0.5.30** (v0.5.29 の次。ToDo の並びで前に別の Issue が出れば plan で見直す) | 私の仮置き |

## 2. 全体の構成

```
noriba-gui
  state/project.rs           Project.previews_hidden: Option<HiddenRows>   (手動で隠した時点の行の集合)
  state/app_state.rs (など)  fn previews_shown(pid) -> bool                 (§3.1 の規則、純粋)
                             fn previews_toggle_available(pid) -> bool       (行が 2 つ以上)
                             fn toggle_previews(pid)                         (隠す ⇔ 表示)
  layout.rs                  LayoutEngine::compute が preview_carousel の高さを 0 か 140 に (毎フレーム注入)
  widget_tree/build.rs       隠れているとき PreviewCarousel の node を出さない、
                             MainTerminalContainer に previews_button: Option<PreviewsButton>
                             顔ぶれの変化で手動の状態をリセット (§3.2)
  app/previews.rs (新規)     App::toggle_previews (ショートカット / ボタン / メニューの合流点)
  shortcut.rs / menu.rs      ShortcutAction::TogglePreviews (VK_P)、View メニュー tag 14
  dispatch.rs / modal_ops.rs WidgetAction::TogglePreviews (ヘッダーのボタン)
  app/remote.rs              remote_wants が隠れているプロジェクトのリモート行を外す (D15)
  state/persist.rs           PersistedProject.previews_hidden <-> Project.previews_hidden
noriba-gallery
  primitives/icon.rs         IconName::DoubleArrowUp / DoubleArrowDown
  widgets/main_terminal_container.rs
                             previews_button (↑ / ↓ のアイコンボタン、右端の枠の左)、
                             MainTerminalContainerHit::Previews、name pill / status label の右端の制限
noriba-config
  workspace.rs               PersistedProject.previews_hidden: bool (serde default false)
```

## 3. 規則

### 3.1 カルーセルが出るかどうか

```
rows    = state.terminal_rows(pid)          // ローカル → リモート、カルーセルの並びそのもの
shown   = rows.len() >= 2 && !manually_hidden(pid, rows)
```

- `rows.len() <= 1`: 常に隠す (D4)。手動の状態は見ない。ボタンは出さない (D11)。ショートカットとメニューは何もしない / 無効 (§4)。
- `rows.len() == 0` のときは今までどおり `WidgetNode::Empty` がヘッダーの下を全部覆う (`build.rs` の `is_empty`)。本書はそこを変えない。
- `manually_hidden(pid, rows)`: そのプロジェクトの `previews_hidden` が `Some(hidden_rows)` で、`hidden_rows` が今の `rows` の集合と等しい。

### 3.2 手動の状態と顔ぶれの変化

- `Project.previews_hidden: Option<HiddenRows>` を持つ。`HiddenRows` は手動で隠した時点の `rows` の `TerminalId` の集合 (並びは見ないので、ソートした `Vec<TerminalId>` か `BTreeSet<TerminalId>`)。
- 隠す (`toggle_previews` で表示 → 隠す): `previews_hidden = Some(今の rows の集合)`。
- 表示する (隠す → 表示): `previews_hidden = None`。
- **顔ぶれが変わった**: 毎フレーム、ツリーの組み立て (`build_widget_tree_at`) の**直前**に `App::sync_previews_hidden` が、アクティブなプロジェクトの `previews_hidden` が `Some(h)` かつ `h != 今の rows の集合` なら `None` に戻し、`mark_dirty()` (保存) と `push_wants()` (§3.8) を呼ぶ。`build_widget_tree_at` には保存や通信の副作用を持ち込まない (plan で決定)。
  - アクティブでないプロジェクトは組み立てられないので、そのプロジェクトでターミナルが増減しても、リセットは**そのプロジェクトに移った最初のフレーム**で起きる。見える結果は同じ (移った瞬間に表示)。
  - 比較を「保存されたフラグ + 前のフレームの集合」ではなく「隠した時点の集合」にするのは、どのイベント経路 (ターミナルの追加 / 閉じる / 死んだ PTY の削除 / リモートの `Terminals` / `Gone` / 期限切れ / 相手の再起動) で変わっても 1 か所で拾えて、取りこぼしが構造的に起きないから (#140 D12 と同じ考え方)。
- 変化に**含まない**もの (行の集合が変わらない): アクティブなターミナルの切り替え、名前の変更、ステータス (Running / 待ち / Dead)、ビューアの開閉、リモートの `LinkState` (Live ⇔ Stale)、カルーセルのスクロール位置。

### 3.3 保存と起動

- `noriba-config/src/workspace.rs` の `PersistedProject` に `previews_hidden: bool` を足す。`#[serde(default)]` で古いファイルは `false`。**`terminals` (配列テーブル) より前**に置く (TOML はテーブルの後ろに値を置けない。`PersistedTerminalSpec.viewer` の注意と同じ)。`CURRENT_WORKSPACE_SCHEMA_VERSION` は変えない (`sidebar_collapsed` と同じ扱い)。
- 保存: `previews_hidden.is_some()` を書く。
- 保存と復元の場所は `crates/noriba-gui/src/state/persist.rs` (`persisted_project` と復元の関数)。
- 起動: `true` のプロジェクトは、復元した**ローカルのターミナル**の集合で `previews_hidden = Some(...)` を作る (ローカルの `TerminalId` は uuid から復元されるので再起動をまたいで同じ値)。リモートの行は起動後に相手から届くので、そのプロジェクトにリモートの相手がいると、行が届いた時点で顔ぶれが変わり、カルーセルは表示に戻る。これは D5 の規則どおりの結果 (「他のマシンのターミナルが見えるようになった」) として受け入れる (§7 の制限 1)。
- 起動時にローカルのターミナルが 1 つ以下なら、保存された `true` は意味を持たない (D4 で隠れる) が、`Some` のまま持っておき、次の組み立てで顔ぶれが変わっていれば §3.2 でリセットされる。

### 3.4 レイアウトと PTY

- `LayoutEngine::compute` が、`state` からアクティブなプロジェクトのカルーセルが出るか (§3.1) を見て、`preview_carousel` の高さを `PREVIEW_CAROUSEL_HEIGHT_PX` (140) か **0** にして `set_style` する (サイドバーの幅と同じく毎フレーム注入。`compute` の doc comment の「runtime で変える入力は 2 つ」を 3 つに直す)。0 にすれば `main_terminal_container` (`flex_grow: 1`) が 140 px 伸び、`LayoutSlot::PreviewCarousel` は高さ 0 の rect になる。ビューアの分割 (`split_main_area`) は伸びた main をそのまま分けるので、ビューアのカードも同じだけ伸びる。
- 隠れているとき、`build_widget_tree_at` は `WidgetNode::PreviewCarousel` を出さず、`state.preview_visible_count = 0` にする (Empty のときと同じ)。カードの描画 (`draw_preview_carousel`)、カードの hit test、`<` `>` は node がないので自然に消える。
- PTY のリサイズは、サイドバーの開閉 (`toggle_sidebar`) と同じく「次のフレームがレイアウトを組み直す → main の grid の大きさが変わる → 既存の経路 (`render.rs` の `resize_all_project_sessions_to_layout`、`MainTerminalContainer` の rect から計算) で PTY を resize」に乗る。新しい resize の経路は作らない。
- D3 / D4 により main の高さはプロジェクトごとに違いうる。アクティブでないセッションは最後にアクティブだったときの大きさのままで、`Session::resize` は大きさが同じなら何もしないので、プロジェクトの切り替えで resize が起きるのは、そのプロジェクトのカルーセルの状態が裏で変わったときだけ。
- 表示に戻すときも同じ。`ensure_preview_visible` / `carousel_next` / `carousel_prev` は `preview_visible_count` を使うので、隠れているあいだに呼ばれても破綻しない (0 で clamp される) ことをテストで確かめる。

### 3.5 ターミナルのカードのボタン

- `noriba-gallery` の `MainTerminalContainer` に `previews_button: Option<PreviewsButton>` (`PreviewsButton::Hide` = 上向き、`PreviewsButton::Show` = 下向き) を足す。`None` なら今までどおり (ボタンなし、幾何も変わらない)。
- 位置: `header_action_x()` (右端の枠の左端) から `GAP` (8 px) 空けた左に、`IconButtonSize::Sm` / `IconButtonVariant::Ghost` (✕ と同じ大きさと見た目)。
  - `HeaderAction::Close` / `None`: ✕ の枠の左。`None` (返信できないリモート) でも ✕ の枠の位置を基準にするので、ローカルのターミナルとボタンの位置が同じ。
  - `HeaderAction::Reply`: `⌨ Type` (84 px) の左。
- name pill と status label の右端の制限 (`header_action_x()` - `PAD_X`) は、ボタンがあるときはボタンの左端を基準にする (長い名前がボタンに重ならない)。
- `hit_test` に `MainTerminalContainerHit::Previews` を足す (✕ / `⌨ Type` より先に判定する必要はない。重ならないので順番は問わない)。
- ホバーの見た目は ✕ と同じ `InteractionState` の流れ (`with_previews_state`) に乗せる。
- 説明のラベル (`IconButton` の tooltip / accessible label のフィールド、D14)。noriba に今ツールチップを描く仕組みがなければ、フィールドに入れるだけでこの版では描かない (新しいツールチップの仕組みは作らない)。
- `noriba-gui` 側: `WidgetNode::MainTerminalContainer` に `previews_button` を足し、`build.rs` が §3.1 から決める (`rows.len() <= 1` なら `None`、それ以外は shown なら `Hide`、隠れていれば `Show`)。draw と hit test は node から gallery の widget に渡すだけ。`dispatch.rs` で `MainTerminalContainerHit::Previews` → `WidgetAction::TogglePreviews`、`modal_ops.rs` の `WidgetAction` の分岐で `App::toggle_previews()`。

### 3.6 ショートカットとメニュー

- `ShortcutAction::TogglePreviews` を `// View` の `ToggleSidebar` の後ろに足す。`const VK_P: u32 = 0x50;`、`group_action` に `VK_P => Some(ShortcutAction::TogglePreviews)`、`key_equivalent_for` に `VK_P`。`SHORTCUT_ACTIONS` は 23 個になる。
- Windows の `Ctrl+Shift+P` は既存の Ctrl+Shift の和音と同じく、router が対応する C0 の `WM_CHAR` (0x10) だけを落とす (`invariants.md` §4「Windows Ctrl+Shift Chords」)。
- `App::dispatch_shortcut` の `TogglePreviews` は `self.toggle_previews()`。
- メニュー: `MenuCommand::Shortcut(TogglePreviews)`、tag **14**、title `Toggle Previews`。`MENU_COMMANDS` に足し (15 個)、View メニューの `ToggleSidebar` の**直後** (同じ区切りの中) に置く。`from_tag(14)`、`windows_accelerator_text` は既存の表から `Ctrl+Shift+P` が出る (`0x41..=0x5A`)、`appkit_key_equivalent` は `p`。
- `menu_item_enabled`: アクティブなプロジェクトがあり、`terminal_rows(pid).len() >= 2` のときだけ `true` (モーダル中は既存の規則で `false`)。
- `toggle_previews` は 1 つ以下のプロジェクトでは何もしない (ショートカットが届いても状態を変えない)。

### 3.7 `App::toggle_previews`

`app/previews.rs` (新規、`sidebar.rs` と同じ形):

1. アクティブなプロジェクトがなければ何もしない。
2. `terminal_rows(pid).len() < 2` なら何もしない。
3. `previews_hidden` を反転 (§3.2)。
4. `mark_dirty()` (保存)、`window().invalidate()` (次のフレームでレイアウトを組み直す)。

### 3.8 リモートの画面の購読 (D15)

- `remote_wants` で、アクティブなプロジェクトのカルーセルが隠れているときは `hub.of_project(pid)` の行を足さない。相手 (peer) のキーは今までどおり空のリストで名前を出す (「何もいらない」を伝えるため)。アクティブなターミナルがリモートなら、それは今までどおり足す。
- `push_wants` (private) は今はリモートの同期の終わりにしか呼ばれないので、`toggle_previews` (と §3.2 のリセット) の後にも呼んで、相手にすぐ届くようにする。変化した peer だけ送るので、隠す / 表示するたびに 1 回送られる。
- 表示に戻した直後のリモートのカードは、相手から次の画面が届くまで前の画面 (または空) を映す。既存の「カルーセルに初めて出たリモート行」と同じ見え方なので、特別な処理はしない。
- リモートのステータス (Running / 待ち) とサイドバーのバッジは `Terminals` の一覧で届くので、購読を外しても影響しない。

### 3.9 変えないこと

- カルーセルの見た目、カードの大きさ (`card_width` の比率)、スクロール、`<` `>`。
- プロジェクトのヘッダー、サイドバー、サイドバーの開閉。
- ambient tick (v0.5.29) の発火条件。隠れているあいだも裏のターミナルの出力は ambient tick でフレームを作る (サイドバーのバッジや cwd が変わりうるため)。プレビューを描かないぶん、そのフレームは軽くなる。「隠れているときは裏の出力でフレームを作らない」最適化はこの版ではしない (§7 の制限 2)。
- ビューアのカード (ボタンはターミナルのカードだけに置く)。

## 4. OS ごとの実装

| | Windows | macOS |
|---|---|---|
| ショートカット | `Ctrl+Shift+P` (`group_action`、C0 0x10 の `WM_CHAR` を落とす) | `Cmd+P` (同じ表、Cmd 単独) |
| メニュー | View メニュー、`Ctrl+Shift+P` の表示 | View メニュー、`keyEquivalent = "p"`、`validateMenuItem:` が `menu_item_enabled` |
| 描画 | 既存の `IconButton` (Direct2D) | 既存の `IconButton` (Metal) |
| PTY | ConPTY の resize (既存の経路) | openpty の resize (既存の経路) |

OS 固有の新しいコードはない。

## 5. 変更するファイル (目安)

**noriba-gallery**
- `src/primitives/icon.rs`: `IconName::DoubleArrowUp` / `DoubleArrowDown` (Material Symbols の codepoint は同梱フォント `MaterialSymbolsRounded-VariableFont.ttf` で確かめる。既存の `DoubleArrowLeft` = `\u{eac3}` と同じ系列)。
- `src/widgets/main_terminal_container.rs` (558 行): `PreviewsButton`、`previews_button`、`previews_button()` の幾何、hit、draw、name pill / status label の制限。tests を足すと 1,000 行に近づくなら、tests は別ファイルへ。
- `src/main.rs` (gallery showcase): ボタンありのカードを 1 つ (任意)。

**noriba-gui**
- `src/state/project.rs`: `Project.previews_hidden: Option<HiddenRows>`。
- `src/state/app_state.rs` (997 行、ほぼ上限): §3.1 / §3.2 の関数は**新しいファイル** (`src/state/app_state_previews.rs`、`app_state_remote.rs` と同じ分け方) に置く。
- `src/layout.rs`: carousel の高さの注入。
- `src/widget_tree/build.rs` (699 行): carousel の node の省略、`previews_button`、顔ぶれの変化のリセット。
- `src/widget_tree/node.rs`: `WidgetNode::MainTerminalContainer.previews_button`。
- `src/widget_tree/draw/mod.rs` / hit test の経路: gallery への受け渡し。
- `src/app/previews.rs` (新規): `toggle_previews`。
- `src/shortcut.rs`、`src/app/input/keyboard.rs`、`src/app/menu.rs`、`src/dispatch.rs`、`src/app/modal_ops.rs`: §3.5 / §3.6。
- `src/app/remote.rs`: `remote_wants` (§3.8)。
- `src/state/persist.rs`: `previews_hidden` の保存と復元。

**noriba-config**
- `src/workspace.rs`: `PersistedProject.previews_hidden` + round-trip と古いファイルの test。
- `src/workspace_io.rs`: 既定値の構造体に 1 行。

**docs / rules**
- `docs/qa/*.toml`: 該当する area (レイアウト / ショートカット / メニュー / 保存) に項目 (§6)。
- `.agents/rules/invariants.md`: §4 のショートカットの表に `P`、§3 か §10 に「カルーセルの高さは `LayoutEngine::compute` に毎フレーム注入し、隠れているときは node を出さない」を 1 行。
- `docs/history.md`、`CLAUDE.md` の版、`Cargo.toml` の version (tag の前)。
- `README.md` などのショートカット表があれば `Ctrl+Shift+P` / `Cmd+P` を足す。

## 6. テストと QA

### 6.1 `noriba-config` (純粋)
- `previews_hidden = true` の round-trip、`terminals` の前に書かれる、古いファイル (キーなし) は `false`。

### 6.2 `noriba-gallery` (純粋、両 OS)
- `previews_button` が `None` のとき、幾何 (`name_pill_rect`、`status_label_rect`、✕ / `⌨ Type`) が今と同じ。
- `Some` のとき: ボタンが ✕ (`Close` / `None`) または `⌨ Type` (`Reply`) の左に `GAP` 空けて並ぶ、ヘッダーの縦の中央、name pill の右端がボタンの左端 - `PAD_X` を越えない、`hit_test` が `Previews` を返す。
- `Hide` と `Show` で描かれるアイコンが上向き / 下向き (`RecordingCanvas`)。

### 6.3 `noriba-gui` の OS 共通 (`App::new_test_app` + `FakePty`)
- §3.1 の真理値表: 行 0 / 1 / 2 / 3、手動の状態あり / なし。
- `toggle_previews`: 2 つ以上で隠す → 表示、1 つ以下で何もしない、`mark_dirty` される。
- 顔ぶれの変化 (§3.2): 隠したあと (a) ローカルのターミナルを追加、(b) 閉じて 2 つ残る、(c) 閉じて 1 つ、(d) 1 つ閉じて 1 つ開く (数は同じ)、(e) リモートの `Terminals` で行が増える、(f) `Gone`、(g) `PeerLost` → 再び `Terminals` (同じ uuid) では**リセットされない**、(h) アクティブなターミナルの切り替えではリセットされない。
- プロジェクトごと: A で隠して B に移ると B のカルーセルは出る、A に戻ると隠れたまま。
- レイアウト: 隠れているとき `MainTerminalContainer` の高さが 140 px 増え、`PreviewCarousel` の node がない、ビューアを開いているときはビューアのカードも 140 px 増える。PTY の resize が新しい行数で呼ばれる (`FakePty` の記録)。
- ショートカット: `Ctrl+Shift+P` (Windows scheme) / `Cmd+P` (Mac scheme) が `TogglePreviews` (`shortcut.rs` の既存の両 scheme のテストの形)。Windows で 0x10 の `WM_CHAR` が PTY に届かない (`tests/input_router.rs`)。
- メニュー: tag 14 ⇔ `TogglePreviews`、title、View メニューで `ToggleSidebar` の直後、`menu_item_enabled` が行 1 つで `false` / 2 つで `true` / モーダル中 `false`。`tests/menu_commands.rs` に `toggle_sidebar_menu_item_is_enabled_and_toggles_once` と同じ形の test。
- ボタン: ヘッダーのボタンのクリックが `WidgetAction::TogglePreviews` になる (`dispatch.rs` の tests と `dispatch_matrix`)。
- 保存と起動: `previews_hidden = true` で保存したワークスペースを起動すると、ローカルのターミナルが 2 つ以上のプロジェクトはカルーセルが隠れて始まる。
- `remote_wants`: 隠れているプロジェクトのリモート行が入らない、アクティブなリモートのターミナルは入る、peer のキーは空のリストで残る。
- `carousel_next` / `ensure_preview_visible` が隠れているあいだ (`preview_visible_count = 0`) に呼ばれても panic しない。

### 6.4 pixel
- 新しい scene `main-previews-hidden` (ターミナル 2 つ、隠れている、ボタンは下向き)。既存の scene はすべて `scene_base` (ターミナル 2 つ、`tests/pixel_snapshots.rs`) の上に組まれているので、**すべての scene** でボタン (上向き) が増え、baseline が全部変わる。新しい scene を足した baseline のコピーと比べてから、両 OS で bless (`process.md` の手順)。

### 6.5 手動 (`kind = "manual"`、`recheck = "when-touched"`)
- 本物のシェルで `tput lines` が隠す / 表示するで 140 px ぶん増減する (両 OS)。Claude Code の画面が崩れない。
- リモートの相手 (別マシン) がいるプロジェクトで隠す → 相手の Wi-Fi を数秒切ってつなぎ直す → カルーセルは出てこない。相手で新しいターミナルを開く → 出る。

### 6.6 ゲート
- Gate 1 (両 OS の `cargo xtask qa run`)、Gate 2 (whole-branch review)。手動項目は完了条件外。

## 7. リスクと既知の制限

1. **再起動とリモート**: 起動時の集合はローカルのターミナルだけで作る (§3.3) ので、リモートの相手がいるプロジェクトでは、再起動後に相手の行が届いた時点でカルーセルが表示に戻る。D5 の規則に従った結果として受け入れる。気になるようなら後続の Issue で「起動後 N 秒以内に届いたリモートの行は顔ぶれの変化に数えない」を検討する。
2. **裏の出力のフレーム**: 隠れているあいだも、裏のターミナルの出力は ambient tick でフレームを作る (サイドバーのため)。プレビューを描かないぶん軽くなるが、フレームの数は変わらない。ターミナルが 1 つだけのプロジェクトには裏のターミナルがないので、この制限は手動で隠した 2 つ以上のプロジェクトだけに関わる。
3. **ボタンの説明が見えない可能性**: noriba にツールチップを描く仕組みがなければ、↑ / ↓ の意味はアイコンだけで伝わることになる (D14)。サイドバーの `«` `»` と同じ立場。
4. **ヘッダーの混み具合**: リモートで `⌨ Type` があるとき、ヘッダーの右端は `↑ ⌨ Type` になり、name pill と status label が使える幅は 30 px ほど減る。長い名前は今までどおり省略される。
5. **Mac の `Cmd+P`**: 将来ビューアに印刷を足すときは、別のキーを選ぶ必要がある。

## 8. 実装の順番 (plan への引き継ぎ)

1. `noriba-config` の `previews_hidden` (tests 先行)。
2. `Project.previews_hidden`、§3.1 / §3.2 の純粋な関数 (`app_state_previews.rs`、tests 先行)。
3. `LayoutEngine::compute` の高さの注入、`build.rs` の node の省略とリセット、PTY の resize のテスト。
4. gallery の `IconName` と `MainTerminalContainer` のボタン、node / draw / hit / dispatch の受け渡し。
5. `ShortcutAction::TogglePreviews`、メニュー、`App::toggle_previews`。
6. 保存と起動、`remote_wants`。
7. pixel scene と bless、QA manifest、invariants、history、ショートカット表。
8. 実機 (両 OS) で手動項目、Gate 1 両 OS、Gate 2。
