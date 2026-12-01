# 設計仕様書: メインヘッダの exit ラベルが 3 秒で消えるフレームを予約する

- **Issue**: [#160: UI: let the main header's exit label fade after 3 s even in an unfocused quiet window](https://github.com/tablyrocks/noriba/issues/160)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-01)
- **日付**: 2026-12-01
- **対象エリア**: area:ui, area:app
- **ブランチ**: `fix/160-exit-label-fade-deadline`

## 1. 不具合と原因

**再現手順** (失敗するテストが行うこと):

1. テスト用の App を作り、アクティブなターミナルのセッションを「1 秒前にコマンドが終了した」状態 (`SessionStatus::Finished`、exit 0、所要 21 秒) にする。
2. ウィンドウのフォーカスを外し、出力がないまま 1 フレーム描画する。ヘッダには `exit 0 in 21s` が出る。
3. `DeadlineKind::StatusLabel` の期限を調べると、何も予約されていない。

**根本原因**: `App::sync_status_label_deadline` (`crates/noriba-gui/src/app/status_label_tick.rs`) が `StatusLabel` の期限を予約するのは、通知 (notice) の期限切れと、数字が進むラベル (`shown_label_clock` が返す Running と待ち) だけ。アクティブなターミナルが `Finished` のときは `shown_label_clock` が `None` を返し、期限は解除される。

一方 `main_terminal_status_label` (`crates/noriba-gui/src/state/session_status.rs`) は、`finished_at` から `RESIDUAL_FADE_AFTER` (3 秒) を**超える**まで `exit N in Ns` のラベルを返す。ラベルが消える理由は時刻だけなのに、その時刻にフレームを要求するものがない。そのため、フォーカスがなく出力もないウィンドウでは、無関係なフレームが来るまでラベルが残る。

## 2. ゴールと非ゴール

**直すこと**

- アクティブなターミナルのヘッダに exit ラベルが出ている間、ラベルが消える時刻 (`finished_at + 3 秒` の直後) に `StatusLabel` の期限を 1 回だけ予約する。
- ウィンドウが隠れている間は予約しない (他のラベルの刻みと同じ)。
- ラベルが消えた後は期限を解除する。

**直さないこと**

- ラベルの見た目、文言、色、3 秒という長さ。
- サイドバーやプレビューカードの表示。
- リモート端末のヘッダ (1 秒ごとの age 更新が別にある)。
- `tree_has_status_label` による「次のフレームを全面描画にする」仕組み。
- Issue が述べていない周辺の改善すべて。

## 3. 直し方

**採用する修正**

1. `RESIDUAL_FADE_AFTER` を `main_terminal_status_label` の関数内定数から、`session_status.rs` のモジュール定数 (`pub const`) に移す。値は 3 秒のまま。
2. `status_label_tick.rs` に `App::shown_exit_label_end(&self, now: Instant) -> Option<Instant>` を追加する。次の条件をすべて満たすときだけ `Some(finished_at + RESIDUAL_FADE_AFTER + 1 ms)` を返す。
   - アクティブなターミナルがあり、dead ではない。
   - ローカルのセッションがある (リモート端末ではない)。
   - 待ち (`waiting_since`) がなく、エージェントが待機中 (`is_osc7501_idle`) でもない。どちらも `main_terminal_status_label` では exit ラベルより優先される。
   - セッションが `Finished` で、`now` がその時刻より前。
3. `sync_status_label_deadline` で、数字が進むラベルがないときに `shown_exit_label_end` を見る。`Some(end)` なら `end` を境界として既存の経路 (`+ AMBIENT_SNAP_SLACK` → `snap_ambient` → 置き換えで予約) に流す。どちらもなければ今までどおり解除する。ウィンドウが隠れているときは見ない。

**1 ms を足す理由**: ラベルは「3 秒を超えたら」消える (`>`)。ちょうど 3 秒のフレームではまだ描かれるので、境界を 1 ms 後ろに置く。

**検討して捨てた直し方**

- `shown_label_clock` に `Finished` 用の `LabelClock` を足す: この関数は「数字が進むラベル」の開始時刻と刻み方を返すもので、dead ラベルのテスト (`dead_label.rs`) も「数えるものがない = `None`」を前提にしている。1 回きりの終了時刻は性質が違うので別関数にした。
- `render` の中から次のフレームを要求する: invariants §10「Header Label Tick (#158)」が禁止している (macOS で全面フレームが 2 回走る)。
- 判定を `>=` に変えて 1 ms をなくす: ラベルが出る長さの定義が変わる。表示の仕様は変えない。

## 4. セキュリティ影響度判定

`Security Review: Not Required`

根拠: 変更はフレームの予約時刻だけ。PTY、ビューア、メッセージング、リンク、CLI、内蔵ブラウザ (`process.md` の Security Review Focus にあるサブシステム) には触れない。外部入力の経路も増えない。Issue に `security` ラベルもない。

## 5. 検証

**失敗するテスト**: `noriba-gui[lib]::app::tests::exit_label::the_exit_label_fades_at_its_deadline_in_an_unfocused_window_with_no_output` (新規ファイル `crates/noriba-gui/src/app/tests/exit_label.rs`)

直す前の出力 (Windows、main `c0e3e68`):

```
test app::tests::exit_label::a_faded_exit_label_arms_no_deadline ... ok
test app::tests::exit_label::the_exit_label_fades_at_its_deadline_in_an_unfocused_window_with_no_output ... FAILED

panicked at crates\noriba-gui\src\app\tests\exit_label.rs:52:35:
the exit label arms the frame that drops it

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1865 filtered out
```

**追加するテスト** (同じファイル):

- `the_exit_label_fades_at_its_deadline_in_an_unfocused_window_with_no_output`: 期限が 3 秒より後、かつ 3 秒 + 500 ms 以内に予約される。期限が来たら描画するとラベルが消え、期限も解除される。
- `a_faded_exit_label_arms_no_deadline`: 10 秒前に終了したコマンドでは期限を予約しない (直す前から通る。「Finished なら常に予約」という直し方を防ぐ)。

**試作での確認**: 上の修正を試作して当てると 2 つとも通り、近くの既存テスト (`running_label`、`header_notice`、`dead_label`、`session_status`、`status_label_tick`) 29 件も通った。この試作の実行には `wait_label` と `remote_sync` (アイドル、隠れたウィンドウ、リモートの各ケース) は含めていない。plan の Task 1 Step 4 で一緒に実行する。試作は破棄済みで、実装は plan の Task 1 で書き直す。

**QA マニフェスト**: `docs/qa/status-marks.toml` に `auto` の行を 1 つ追加し、上の 2 テストを載せる。

**この機械で検証できない OS**: macOS。テストは OS に依存しない書き方だが、実行は Windows だけ。macOS は `cargo check-mac` の型チェックと、bus にいる `mac` ロールの peer による `verify` (応答があれば) で確認する。

**テストでは見ていない点** (レビューで見る):

- 隠れたウィンドウでは予約しないこと。
- 待ち、エージェント待機、dead、リモートの各ケースで予約しないこと (コードの条件が `main_terminal_status_label` と `badges.rs` の優先順位に合っているか)。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| #160 を「見た目の変更」とは扱わない | ラベル、文言、3 秒という長さは既にある。直すのは、既存の規則でラベルが消える時刻にフレームを要求することだけで、ピクセルのベースラインも変わらない | 人が UI の変更として、PR の前にタイミングを確認したかった |
| 期限は `finished_at + 3 秒` の 1 ms 後に置く | ラベルは 3 秒を「超えたら」消えるので、ちょうど 3 秒のフレームではまだ描かれる | ラベルが消えるのが、最短より 1 ms 遅い |
| テストは実時間で約 2 秒待つ | App は `Instant::now()` を自分で読み、時計を差し替える口がない。余裕を広くして、負荷の高い機械でのフレークを防ぐ | テストスイートが 2 秒遅くなる。状態の設定と最初の描画に合わせて 2 秒以上かかる機械ではまだ落ちうる (App の準備時間は含まない) |
| `shown_label_clock` には足さず、別関数 `shown_exit_label_end` にする | 既存の関数とそのテストは「数えるラベル」だけを扱う前提 | 似た判定が 2 か所に並ぶ (保守で片方だけ直す恐れ) |
| `RESIDUAL_FADE_AFTER` を `pub const` に移す | 予約側と表示側が同じ 3 秒を使うため。値を 2 か所に書くとずれる | 公開範囲が少し広がるだけ |
