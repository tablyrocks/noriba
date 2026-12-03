# 設計仕様書: 閉じかけの確認モーダルに同じリンクのクリックが無視される

- **Issue**: [#105: Links: a click is ignored while the previous confirmation is closing](https://github.com/tablyrocks/noriba/issues/105)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-02)
- **日付**: 2026-12-02
- **対象エリア**: area:ui
- **ブランチ**: `fix/105-link-click-during-modal-close`

## 1. 不具合と原因

再現手順 (失敗するテストが行うこと):

1. `open_links_in = "system"` で、ターミナルの URL `https://example.com/x` をクリックする。`OpenExternal` の確認モーダルが積まれる。
2. そのモーダルを閉じる (`close_top_modal_cancel`。確定 `confirm_top_modal` も同じ)。モーダルは `ModalAnimation::Closing` になり、フェードの約 150 ms のあいだスタックの一番上に残る。
3. フェード中に同じ URL をもう一度クリックする。新しい確認モーダルが出ず、スタックの一番上は閉じかけのモーダルのまま。

根本原因: `crates/noriba-gui/src/app/links.rs` の `push_open_external` は、ダブルクリックで確認が 2 つ出ないよう、一番上のモーダルが同じ `kind` と `target` の `OpenExternal` なら積まない。この比較が `form` だけを見て `animation` を見ないため、すでに閉じられてフェード中のモーダルも「同じ確認が出ている」と数えてしまう。クリック後にプローブが着地する経路 (パスのクリック) も同じ関数を通るので同じく無視される。

## 2. ゴールと非ゴール

ゴール:
- 一番上の同じ確認モーダルが `ModalAnimation::Closing` のときは、`push_open_external` が新しい確認を積む。
- 閉じかけでない同じ確認が一番上にあるときは、これまでどおり積まない (ダブルクリックで 1 つ、LINK-013)。

非ゴール:
- `crates/noriba-gui/src/app/browser/links.rs` の内蔵ブラウザ用確認 (`OpenInBrowser`) にある同じ形の重複判定。Issue が述べていないので変えない (§6)。
- モーダルのアニメーションや、閉じかけのモーダルの上に別のモーダルを積んだときの扱い。後者は目的地の違うリンクですでに起きている既存の動作で、変えない。
- 見た目、文言、モーダルの時間。

## 3. 直し方

`push_open_external` の `same` の判定に「一番上のモーダルが `ModalAnimation::Closing` でない」を加える。同じファイル群の `open_top_modal_form` (`app/browser/modals.rs`) がすでに「閉じかけのモーダルは数えない」を同じ `matches!(m.animation, ModalAnimation::Closing { .. })` で書いているので、それにそろえる。

新しい確認は閉じかけのモーダルの上に積まれる。閉じかけのモーダルは、新しい確認が閉じたあとに一番上へ戻り、`drive_modal_animation` がフェードの完了を見て取り除き、その `on_complete` を実行する。これは目的地の違うリンクをフェード中にクリックしたときと同じ、既存の経路である。

捨てた直し方: 新しい確認を積む前に閉じかけのモーダルを即座に取り除く。確定した操作 (`on_complete` で外部に開く) の実行順を変え、`drive_modal_animation` 以外の場所で `on_complete` を呼ぶことになるので、Issue の範囲を超える。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: terminal links)`

根拠: `.agents/rules/invariants.md` §14 (Terminal Links) の外部確認ダイアログに触れる。変更は確認を「出さない」条件を狭めるだけで、確認なしに外へ開く経路は増えない。閉じかけのモーダルは確定済みでも取り消しでも、その結果はこれまでどおり `on_complete` で一度だけ実行される。新しい確認は既定のフォーカスが Cancel のまま (`Modal::open_external`)。

## 5. 検証

失敗するテスト: `noriba-gui[lib]::app::tests::links::a_click_while_the_same_confirmation_is_closing_opens_a_new_one`

直す前の失敗:

```
$ cargo test -p noriba-gui --lib a_click_while_the_same_confirmation_is_closing
test app::tests::links::a_click_while_the_same_confirmation_is_closing_opens_a_new_one ... FAILED
panicked at crates\noriba-gui\src\app\tests\links.rs:225:5:
assertion failed: !matches!(top.animation, crate::state::modal::ModalAnimation::Closing { .. })
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1873 filtered out
```

既存の `two_quick_clicks_on_a_path_open_one_confirmation` と `two_clicks_on_a_url_open_one_confirmation` が、ダブルクリックで確認が 1 つのままであることを引き続き確かめる。

QA マニフェスト: `docs/qa/links.toml` の LINK-013 (ダブルクリックで確認は 1 つ) の隣に、新しいテストを証拠とする行を `introduced = "v0.11.1"` (仮) で追加する。

この機械 (Windows) で検証できない OS: macOS。テストは OS に依存しない `App` レベルのテストで、macOS では peer (`mac` ロール) に `verify` を依頼する。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 内蔵ブラウザの `OpenInBrowser` 確認の同じ重複判定は直さない | Issue は `push_open_external` だけを述べている (修正は述べられた不具合だけ) | 内蔵ブラウザ経由の確認でも、フェード中の同じリンクのクリックが無視されたまま残る。別 Issue で同じ 1 行の修正ができる |
| 新しい確認は閉じかけのモーダルの上に積み、閉じかけのモーダルはそのまま残す | 目的地の違うリンクですでに起きている既存の経路で、`on_complete` の実行場所を変えない | 確定済みの外部オープンが、新しい確認を閉じるまで遅れる。新しい確認を取り消しても先に確定したオープンはそのとき実行され、新しい確認も確定すれば確定 1 回ごとに 1 回開く。目的地の違うリンクと同じ振る舞い |
| テストは取り消し (`close_top_modal_cancel`) でフェードを起こす | 確定と同じ `Closing` 状態になり、テスト中に URL を開く副作用がない | 確定の経路だけ別の扱いがあれば見逃すが、両者は同じ `close_top_modal_confirm_with` を通る |
