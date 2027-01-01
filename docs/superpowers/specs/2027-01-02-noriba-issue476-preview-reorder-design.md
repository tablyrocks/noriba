# 設計仕様書: プレビューカードのドラッグによるターミナルの並べ替え

- **Issue**: #476: Previews: reorder the terminals of a project by dragging their cards
- **ステータス**: 承認済み (2027-01-02)
- **日付**: 2027-01-02
- **作成者**: Claude
- **対象エリア**: area:ui, area:app

## 1. 背景と課題

プレビュー（サムネイル）のカードは、プロジェクトのターミナルの順番（`Project::terminals`）で並ぶ。この順番は作成順で、変える手段がない。ユーザーはターミナルを位置で覚えるので、関係するものを隣に置けるようにしたい。rail のプロジェクトは #239 で並べ替えられるようになっている。

今の実装で、設計に影響する点は次のとおり。

| 事実 | 場所 |
|---|---|
| カードの順番は「自分の PC のターミナル（プロジェクト内の順）、その後ろに他の PC のターミナル（ホスト名と名前の順）」 | `AppState::terminal_rows` |
| カードは**押した瞬間**に選択される | `dispatch.rs`（`PreviewCard` → `SelectTerminal`）、`InputRouter::on_mouse_down` |
| カルーセルは 1 枚単位でスクロールし、全体が見えるカードだけを widget tree に入れる | `preview_scroll_offset`、`build_preview_carousel` |
| サイドバーの一覧、`Cmd+1`〜`9`、`Cmd+←/→` は同じ `terminals` の順を使う | `select_terminal_by_index`、`focus_terminal_in_active_project` |
| 順番は `workspace.toml` の配列の順として保存済み | `state/persist.rs` |

## 2. ゴールと非ゴール

### ゴール

- **G1 ドラッグ**: 自分の PC のカードを左右にドラッグすると、同じプロジェクトの中でターミナルの順番が変わる。ドラッグ中は浮いたカードと挿入位置の線を描き、元のカードは薄くする。
- **G2 クリック**: 動かさずに離した押下は、今までどおりそのターミナルを選択する。選択する時点は、押した瞬間から**離した瞬間**に変わる（5.3）。
- **G3 アクティブは変えない**: 並べ替えてもアクティブなターミナルは変わらず、動いているプログラムにも影響しない（PTY に何も送らず、サイズも変えない）。
- **G4 自動スクロール**: ドラッグ中にカルーセルの左右の端の近くで止めると、1 枚ずつスクロールする。
- **G5 取り消し**: Esc で取り消す。
- **G6 順番は 1 つ**: サイドバーの一覧、番号での選択、左右の移動も新しい順に従う。
- **G7 保存**: 既存の workspace の保存で残り、次の起動で戻る。
- **G8 メニュー**: View メニューに Move Terminal Left / Move Terminal Right を足す（アクティブなターミナルを 1 つ動かす。ショートカットなし、端では無効）。
- **G9 検証**: テスト、gallery でのドラッグ中の見た目、QA マニフェスト、README。

### 非ゴール

- 別のプロジェクトへの移動（メッセージングの宛先とパスコードがプロジェクト単位なので、別に検討する）。
- サイドバーの行のドラッグ。
- 他の PC のターミナルの並べ替え。そのカードは掴めず、自分の PC のカードもその間や後ろには置けない。
- 並べ替えのショートカット、`noriba-cli` からの並べ替え、カードが滑らかに動くアニメーション。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| A | ドラッグ中に `terminals` をその場で入れ替える | 描くものが少ない | 保存の対象がドラッグ中に変わり続け、取り消しと途中終了の後始末が増える。Issue が求める挿入位置の線もない |
| **B（推奨）** | 離すまで状態に触らず、浮いたカードと線を描く。専用の `app/input/preview_drag.rs` を足す | #239 と同じ考え方で、取り消しは「ドラッグの情報を捨てる」だけ | #239 と似た骨組みがもう 1 つできる |
| C | B と同じ動きで、`RailDrag` を縦横両用の共通部品に作り直す | 重複が減る | rail は連続スクロールと押した瞬間の選択、カードは 1 枚単位のスクロールと離した瞬間の選択で、違いが多い。動いている #239 に手を入れることになる |

**B を推奨する**。#239 と共有するのは、ドラッグ開始の距離（4 DIP）と端の帯の幅（24 DIP）の定数だけにする。

## 4. セキュリティ影響度判定

IPC、シェルの実行、暗号、WebView、リンクの解決のいずれにも触れない。保存する項目も増えず、既存の配列の順番が変わるだけである。

**Security Review: Not Required**

## 5. 詳細設計

### 5.1 状態

`state/app_state_order.rs` に足す。

```rust
/// Move `tid` to `to` within its project (`to` indexes the order without
/// `tid`, clamped to the end). Returns whether the order changed.
pub fn move_terminal(&mut self, tid: TerminalId, to: usize) -> bool
pub fn move_terminal_by(&mut self, tid: TerminalId, delta: isize) -> bool
pub fn can_move_terminal_by(&self, tid: TerminalId, delta: isize) -> bool
```

- 変えるのは `Project::terminals` の順だけ。`active_terminal`、`last_active_terminal`、`project_mru`、通知、ビューアの状態には触れない。
- `display_order_rev` は上げない。これはプロジェクトの順番の版で、上げると進行中のプロジェクト巡回が無駄にやり直しになる。
- 動かしたのがアクティブなターミナルなら、`ensure_preview_visible` と `sidebar_reveal_pending` でカードと行を見える範囲に入れる。別のターミナルなら、スクロール位置は変えない。
- App 側の `move_terminal` / `move_active_terminal` は、モーダルが出ている間は何もせず、変わったときだけ `mark_dirty()` と `invalidate()` を呼ぶ。

### 5.2 ドラッグの状態機械

`app/input/preview_drag.rs` に `PreviewDrag { pid, tid, press, pointer, grab_dx, started, next_step }` を置く。`router.rs` は 989 行で上限に近いので、router 側には呼び出しだけを足す。

1. **押す**: 自分の PC のカードの本体への左の単独クリック（`click_count == 1`）で作る。閉じるボタンと他の PC のカードは今までどおり。
2. **動かす**: どちらかの軸で 4 DIP 動いたら開始。ローカルのターミナルが 1 つだけのプロジェクトでは開始しない。
3. **離す**: 開始前なら選択する。開始後なら挿入位置へ動かす。元の位置なら何もしない。

次の場合は取り消し、選択も並べ替えもしない: Esc（開始後だけ。PTY には送らない）、フォーカスを失ったとき、モーダルが開いたとき、サイドバーやプレビューの表示を切り替えたとき、次の左の押下（離したことを取りこぼした場合）。ドラッグ中にそのターミナルが閉じたり、アクティブなプロジェクトが変わったりした場合も、離したときに何もしない。

ドラッグがある間は `noriba_drag_active` を真にする。これで、ビューアやブラウザーのページに移動が渡らず、右クリックも働かない。ツールチップも出さない。

### 5.3 選択の時点を離した瞬間に変える理由

今のまま押した瞬間に選択すると、並べ替えるだけでアクティブなターミナルが切り替わり、G3 に反する。作業中の画面を変えずに並べ替えられるよう、自分の PC のカードだけ、離したときに選択する。rail（#239）は押した瞬間に切り替わるままにする。ダブルクリックの 2 回目の押下と他の PC のカードも今のままとする。

**見た目の影響**: カードのクリックの反応が、指を離すまでの分だけ遅くなる。

### 5.4 挿入位置の計算

挿入位置は gallery の `PreviewCarousel` だけが計算する（geometry single source of truth）。

```rust
pub struct PreviewDragView {
    pub source: usize,      // card index in the whole row
    pub pointer_x: f32,
    pub grab_dx: f32,
    pub movable: usize,     // local cards: the slots are 0..=movable
}
pub fn drop_slot(&self, d: &PreviewDragView) -> usize
pub fn drop_index(&self, d: &PreviewDragView) -> usize
pub fn drop_moves(&self, d: &PreviewDragView) -> bool
```

- ポインターを見えている範囲に丸め、中心がポインターより右にある最初のカードの前を挿入位置とする。`movable` を超えた分は、自分の PC の最後のカードの後ろに丸める。
- 元のカードの両隣の位置では順番が変わらないので、線を描かない。
- node の `drag` は今のフレームのカルーセルの幾何とカードの全件数を持ち、描画と離したときの処理が同じ値を使う。

### 5.5 描画

- `WidgetNode::PreviewCarousel` に `drag: Option<PreviewDragNode>` を足す。中身は上の `PreviewDragView` と、浮いたカードの `PreviewCardLayout`。元のカードがスクロールで見えなくなっても描けるよう、カードの情報を別に持つ。
- App が tree を作った直後、状態バッジを付ける前に入れる（`set_rail_drag` と同じ場所）。バッジとプレビュー画像の計画（`plan_preview_cards`）は、浮いたカードも対象にする。
- 順番: カード、元のカードを薄くする幕、挿入線、浮いたカード。すべてカルーセルの clip の中に描く。浮いたカードは縦に動かず、見えている範囲の中に収まる。
- 幕は `palette.surface`、線は `palette.primary` で、濃さと太さは #239 の値に合わせる。新しい色は足さない。
- 浮いたカードは当たり判定に入れない。

### 5.6 自動スクロール

- カルーセルの見えている範囲の左右 24 DIP、またはその外（`<` `>` のボタンの上を含む）で止めると動く。
- カードの途中で止まる位置はないので、連続ではなく 1 枚ずつ動かす。最初は 400 ms 待ち、その後も 400 ms ごと。値は試して調整する。
- 新しい `DeadlineKind::PreviewAutoScroll` を使う。#239 と同じく ambient ではなく、`render` の Phase A で進め、動いたら `FramePolicy::note_external_change` を呼ぶ。
- 右へは、自分の PC の最後のカードが見えるところで止まる。
- 帯から出る、端に着く、離す、取り消す、のどれでも解除する。

### 5.7 メニュー

`MenuCommand` に `MoveTerminalLeft`（tag 17）と `MoveTerminalRight`（tag 18）を足し、View メニューの Next Terminal の直後に置く（Windows と macOS）。キーの表示はない。アクティブなターミナルが自分の PC のもので、その方向に動けるときだけ有効。プレビューを隠しているときも使える。

### 5.8 プラットフォームの差

入力と描画は共通のコードで、OS ごとの実装はメニューの項目だけである。ウィンドウの外へ出たドラッグは、rail と同じ既存のマウスキャプチャーに従う。

## 6. 検証戦略

- **状態**: 左右、端、範囲外、知らない ID。アクティブなターミナルと MRU が変わらないこと。保存して読み直しても順番が残ること。
- **幾何**: スクロール位置ごとの挿入位置、元の位置、他の PC のカードとの境目、NaN。
- **操作（router 経由）**: 動かさずに離すと選択、押しただけでは選択しない、ドラッグで順番が変わりアクティブは変わらない、各取り消し、PTY に何も送らない、ドラッグ中にターミナルが閉じる。
- **自動スクロール**: 時間を渡して進め、間隔、止まる位置、解除を確かめる。
- **メニュー**: tag、位置、有効と無効。Windows と macOS の一覧。
- **gallery**: ドラッグ中のカルーセルの見本を足す。見本が増えるとピクセルの基準画像が変わるため、比較と承認（`cargo xtask qa bless`）は規則どおりリリースの工程で行う。
- **QA**: `docs/qa/` に自動の項目を足し、`cargo xtask qa lint` を通す。
- **実機**: macOS で見た目と手触りを人が確かめる。Windows は型チェックまでで、実機の確認は別に必要。
- **文書**: README、`invariants.md` の Sidebar と Previews の節。

## 7. ADR の要否

なし。1 つのクレート群の中の UI の変更で、依存、保存形式、プロトコル、プロジェクト全体の規則のいずれも変えない。

## 8. レビューと承認ゲート

- [x] 設計の承認 (2027-01-02)
