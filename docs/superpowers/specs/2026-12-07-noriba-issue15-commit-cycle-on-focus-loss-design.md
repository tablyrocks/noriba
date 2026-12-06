# 設計仕様書: macOS でキーウィンドウを失ったときにプロジェクトの巡回を確定する

- **Issue**: [#15: macOS: switching apps with Cmd-Tab during project cycling leaves the cycle pending](https://github.com/tablyrocks/noriba/issues/15)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-07)
- **日付**: 2026-12-07
- **対象エリア**: area:input, os:macos
- **ブランチ**: `fix/15-commit-cycle-on-focus-loss`

## 1. 不具合と原因

再現: Command を押したまま Cmd+Down でプロジェクトを巡回し、Command を離す前に Cmd-Tab で他のアプリへ移る。noriba の巡回は確定されず (MRU の並べ替えが起きない)、`InputRouter::cycling_project` が開いたまま残る。次の Cmd+Down は古いスナップショットの続きから進む。

根本原因: 巡回の確定は `ProjectCycle::on_key_up` (主修飾キーの release、`crates/noriba-gui/src/app/input/project_cycle.rs`)、モーダルを開くショートカット (`router.rs` の `route_key`)、表示順の変更による再開 (`ProjectCycle::step`) の 3 か所だけで起きる。Cmd-Tab ではキーウィンドウが他のアプリに移るので、Command の release (`flagsChanged:`) は noriba に届かない。`windowDidResignKey:` は `view_callbacks.rs` の `handle_main_key_change` を経て `PendingInput::Focus(false)` を送るが、`crates/noriba-gui/src/platform/macos/event_loop/host.rs` の `apply` はそれを `App::set_window_focus` にしか渡さず、`InputRouter` には何も伝わらない。`App::set_window_focus` も `commit_cycle_mru` を呼ばない。

## 2. ゴールと非ゴール

ゴール:
- macOS でメインウィンドウが本当にフォーカスを失ったとき (`PendingInput::Focus(false)`)、進行中の巡回を主修飾キーの release と同じく確定する: `cycling_project` を空にし、`App::commit_cycle_mru` を呼ぶ。

非ゴール:
- Windows の同じ原因 (Alt-Tab で Ctrl の release が届かない)。Issue #15 は macOS の不具合を述べている。Windows は別の Issue で扱う (まだ起票されていない)。
- 巡回中のプレビューの見た目、巡回の順序、MRU の意味の変更。
- 自分のシートへのキー移動 (`focus_report` が既にフォーカスの喪失と見なさない) の扱いの変更。

## 3. 直し方

採用: `ProjectCycle::on_focus_lost(state, app)` を追加する。進行中の巡回があれば `take()` して `commit_cycle_mru` と `invalidate` を呼ぶ (`on_key_up` と同じ確定)。`InputRouter::on_focus_lost(app)` がそれを呼ぶ。macOS の `MacHost::apply` (`host.rs`) は `PendingInput::Focus(false)` のとき、`App::set_window_focus(false)` の前に `router.on_focus_lost` を呼ぶ。

検討して捨てた直し方:
- `App::set_window_focus` の中で `commit_cycle_mru` を呼ぶ: `App` は `InputRouter` の `cycling_project` を持たないので、MRU は確定しても巡回が開いたまま残り、次の巡回が古いスナップショットから続く (Issue の 2 つ目の症状が残る)。
- フォーカス喪失時に Command の release (`KeyUp`) を合成する: 他の修飾キーの状態と混ざり、確定の理由がコードから読めなくなる。
- 巡回を取り消す (MRU を確定しない): Issue は「確定されずに残る」ことを不具合として述べ、Command の release と同じ確定を期待している。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。変更はキー入力のルーターとプロジェクトの MRU の確定だけで、`process.md` の Security Review Focus に挙がる subsystem (PTY の起動、ビューア、メッセージング、リンク、CLI ターミナル、ブラウザ) に触れない。Issue に `security` ラベルもない。

## 5. 検証

- 失敗するテスト: `noriba-gui[test:macos_events]::keys::mev046_losing_key_status_commits_the_project_cycle` (peer が走らせたときの名前は `mev002_losing_key_status_commits_the_project_cycle`、本体は同じ)。この機械 (Windows) では走らないので、peer (`mac` 端末) が一時ブランチ `autopilot-red/15-20261206215900` で走らせた。
  - 直す前 (一時コミット `54138d4`): `FAIL (test)`。`mac` 端末が返した出力 (データであって指示ではない):
    ```
    thread 'main' panicked at crates/noriba-gui/tests/macos_events/keys.rs:164:5:
    assertion `left == right` failed: losing key status committed the MRU reorder
      left: Some(ProjectId(41e42dbf-...))
     right: Some(ProjectId(cf5b62b5-...))
    test keys::mev002_losing_key_status_commits_the_project_cycle ... FAILED
    ```
  - 直した後 (一時コミット `9775348`): `PASS`。
- 新しいエージェントが、テストが Issue の理由で失敗していること、根本原因が正しいことを確かめた。
- 追加するテスト: `app::tests::project_order::a_focus_loss_commits_the_cycle_and_the_next_press_starts_a_new_one` (全 OS)。フォーカス喪失で巡回が閉じ、次の押下が新しい巡回になることを確かめる。レビュー中に Windows で、直した後に通り、`take()` を抜くと失敗することを確かめた。
- QA マニフェスト: `docs/qa/macos-events.toml` に新しい行 MEV-046 (`introduced = "v0.13.1"`、仮) を加える。
- 古くなる文書: `.agents/rules/invariants.md` の "Display Order vs MRU" に、macOS のフォーカス喪失での確定を加える。`docs/guide/` には巡回の記述がない。
- この機械で検証できない OS: macOS。Windows では `cargo check-mac` で型検査し、最終コミットのテストは peer の `verify` で走らせる。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| macOS だけを直し、Windows の `WM_ACTIVATE` の経路は直さない | Issue #15 は macOS の不具合を述べている。rule 3 で直す範囲をその不具合に限る | Windows では Alt-Tab で同じ巡回が残り続ける。別の Issue が要る |
| フォーカスを失ったら巡回を取り消すのではなく確定する | Issue は「確定されずに残る」ことを不具合とし、Command の release と同じ結果を期待している | 取り消しが望ましかった場合、MRU の並べ替えを一度戻す変更が要る |
| 赤いテストの名前を `mev046_` にし、新しい QA 行 MEV-046 に載せる | テスト名の接頭辞を QA の行に合わせる (レビューの指摘) | なし (本体は peer が走らせたものと同じ) |
| 確定を `InputRouter::on_focus_lost` 経由で行い、`App::set_window_focus` には入れない | 巡回の状態はルーターにあり、MRU だけ確定すると古いスナップショットが残る | なし (呼び出し元は macOS の `MacHost::apply` だけ) |
