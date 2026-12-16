# 設計仕様書: 巡回中にマウスで作成・削除したプロジェクトが、キーボードのプロジェクト巡回に反映されない

- **Issue**: [#97: Project cycle: a project created or deleted while the modifier is held is not reflected](https://github.com/tablyrocks/noriba/issues/97)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-16)
- **日付**: 2026-12-16
- **対象エリア**: area:input, area:ui
- **ブランチ**: `fix/97-cycle-create-delete`

## 1. 不具合と原因

**再現手順** (テストで行うこと):

1. プロジェクト A, B, C があり、A がアクティブ。
2. Ctrl+Shift+↓ (Ctrl は押したまま) で A → B。巡回が始まる。
3. Ctrl を押したまま、マウスで C を削除する (または新しいプロジェクト D を作成して、それがアクティブになる)。
4. もう一度 Ctrl+Shift+↓ を押す。
   - 削除の場合: 削除したはずの C がアクティブになる (`active_project` が存在しない id になる)。
   - 作成の場合: 新しいプロジェクト D からではなく、巡回の開始時の並びで B の次にあたる C へ移る。

**根本原因**: キーボードのプロジェクト巡回 (`ProjectCycle`、`crates/noriba-gui/src/app/input/project_cycle.rs`) は、開始したときの表示順を写して持っている。#239 で、表示順が変わったら `AppState::display_order_rev` が増え、`ProjectCycle::step` はそれを見て巡回を確定し、今の並びからやり直すようになった。ところが、その rev を増やしているのは `AppState::move_project` (`state/app_state_order.rs`) だけで、表示順 (`AppState::projects`) を変えるほかの 2 か所、`AppState::add_project` (`push`) と `AppState::delete_project_cascade` (`remove`) (`state/app_state.rs`) は rev を増やさない。そのため作成や削除のあとも古い写しが使われ、次の押下が古い並びの添字で進む。`AppState::cycle_step` は渡された id が存在するかを確かめないので、削除済みの id もそのままアクティブになる。

マウスでの作成 (`modal_ops.rs` の NewProject の確定: `add_project` のあと `set_active_project`) と削除 (`commit_destructive_action` の DeleteProject: `delete_project_cascade`) は、どちらもこの 2 つの関数を通る。マウスやモーダルの経路には、進行中の巡回 (`InputRouter::cycling_project`) を捨てる処理がない。

`.agents/rules/invariants.md` "Display Order vs MRU" は「表示順が変わるのは create / delete / move」「`display_order_rev` が変わったら進行中の巡回は今の並びからやり直す」と定めている。rev が 3 種類の変化のうち 2 つを見落としていることが不具合である。

## 2. ゴールと非ゴール

**ゴール**
- 巡回の途中でプロジェクトを作成・削除したあと、次の押下は今のアクティブなプロジェクトから、今の表示順でたどる (Issue の期待どおり)。
- 削除済みのプロジェクトが巡回でアクティブになることはない。

**非ゴール**
- `AppState::cycle_step` に「存在しない id を無視する」確認を足すこと (Issue が挙げた案の一つ)。rev を増やせば削除済みの id は写しに残らないので、この不具合を直すのには要らない。
- 巡回中の名前の変更など、表示順を変えない操作の扱い。
- 巡回をモーダル (マウスで開いたもの) の開閉で確定する、などの巡回の仕組みの変更。

## 3. 直し方

**採用**: `AppState::add_project` と `AppState::delete_project_cascade` (プロジェクトが見つかって取り除いたときだけ) で `display_order_rev` を 1 増やす。#239 の仕組みがそのまま働き、次の押下で `ProjectCycle::step` が進行中の巡回を確定 (`commit_cycle_mru`、修飾キーを離したときと同じ) し、今の並びと今のアクティブなプロジェクトから巡回をやり直す。`display_order_rev` の doc comment を「move / create / delete」に直す。

**捨てた案**:
- 押すたびに `App::project_cycle_order()` を読み直し、今のアクティブなプロジェクトの位置から進む (Issue の案の一つ)。写しと rev の仕組み全体を置き換えることになり、#239 で決めた「並びが変わったら巡回を確定してやり直す」と二重になる。直す範囲が広い。
- `AppState::cycle_step` で存在しない id を無視するだけ。削除のほうで存在しない id がアクティブになるのは防げるが、押下が無視されるだけで「今の並びでたどる」にはならず、作成のほうは直らない。

**既存テストへの影響**: `state/app_state_order.rs` のテストの準備 (`three()`) は `add_project` を 2 回呼ぶので、修正後は rev が 2 から始まる。rev を 0 / 1 / 2 という絶対値と比べている 4 つのテスト (`the_same_place_changes_nothing`、`an_unknown_project_is_refused`、`a_move_requests_a_reveal_and_bumps_the_revision_once`、`move_project_by_is_false_at_both_ends_and_correct_in_the_middle`) は、`three()` の直後の rev を覚えておき、それとの差で比べるように直す。「動かなければ変わらない」「1 回動かすと 1 増える」というテストの意図は変わらない。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。Issue に `security` ラベルはなく、変更は `AppState` の表示順の rev (保存されない実行時の値) だけで、`process.md` "Security Review Focus" が挙げるサブシステム (PTY、ビューア、メッセージング、リンク、CLI ターミナル、アプリ内ブラウザ) に触れない。

## 5. 検証

**失敗するテスト** (`crates/noriba-gui/src/app/tests/project_order.rs`):
- `a_project_deleted_mid_cycle_is_never_activated_by_the_next_press`
- `a_project_created_mid_cycle_is_where_the_next_press_starts`

直す前の出力 (`cargo test -p noriba-gui --lib -- project_order::a_project_`、Windows):

```
test app::tests::project_order::a_project_deleted_mid_cycle_is_never_activated_by_the_next_press ... FAILED
test app::tests::project_order::a_project_created_mid_cycle_is_where_the_next_press_starts ... FAILED
panicked at crates\noriba-gui\src\app\tests\project_order.rs:147:5:
  left: Some(ProjectId(8fcbb9c5-...))
 right: Some(ProjectId(104c4db9-...))
panicked at crates\noriba-gui\src\app\tests\project_order.rs:175:5:
  left: Some(ProjectId(083a786e-...))
 right: Some(ProjectId(67d924d0-...))
test result: FAILED. 0 passed; 2 failed
```

修正を仮に入れると、`project_order` の 12 件がすべて通ることを確かめた。

**QA マニフェスト**: `docs/qa/sidebar.toml` に `SIDEBAR-043` を足し、2 つの新しいテストを載せる (`introduced = "v0.14.1"`、リリースで版が決まるまでの仮)。

**この機械で検証できない OS**: macOS (Cmd+↑/↓)。巡回のロジックは OS に依存しない `ProjectCycle` / `AppState` にあり、テストは `ShortcutScheme::Windows` で動かす。macOS は peer (`mac`) が Phase 5 で `cargo test --workspace` を流す。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| rev を増やして #239 のやり直しを使う (押すたびの読み直しではなく) | 変更が最小で、invariants の「create / delete / move で表示順が変わる」「rev が変わったらやり直す」とそろう | 押すたびの読み直しを望むなら、別の Issue で巡回の仕組みを作り直す |
| やり直しのときに進行中の巡回を確定する (MRU の先頭を巡回中のプロジェクトにする) | #239 の並べ替えと同じ動き (`ProjectCycle::step`)。Issue の期待には MRU について書かれていない | 作成・削除のときだけ MRU を確定しない動きが望ましければ、`ProjectCycle::step` に分岐が要る |
| `AppState::cycle_step` に存在確認を足さない | rule 3 (不具合だけを直す)。rev を増やせば削除済みの id は写しに残らない | 将来、別の経路が存在しない id を渡すと、同じ症状が出うる |
| テストはモーダルの閉じるアニメーションを通さず、モーダルの確定処理と同じ `AppState` の呼び出しで作成・削除する | App のテストではアニメーションを進められない。確認役のエージェントも、実際の経路が同じ `AppState` の呼び出しに行き着くことを確かめた | モーダルの経路だけにある不具合は見逃す |
| `app_state_order.rs` の 4 つのテストを、rev の絶対値ではなく `three()` 直後からの差で比べるように直す | 準備の `add_project` が rev を増やすようになるため。テストの意図は変わらない | なし (比べ方だけの変更) |
| 新しい QA 行 `SIDEBAR-043` を `introduced = "v0.14.1"` で足す | 修正だけのリリースなので C を上げる (`process.md` の版の決まり)。版はリリースで決まる | リリースのときに版を直す |
