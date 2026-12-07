# 設計仕様書: Windows でウィンドウが非アクティブになったときにプロジェクトの巡回を確定する

- **Issue**: [#352: Windows: losing focus during a Ctrl+Shift+Up/Down project cycle leaves the cycle pending](https://github.com/tablyrocks/noriba/issues/352)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-07)
- **日付**: 2026-12-07
- **対象エリア**: area:input, os:windows
- **ブランチ**: `fix/352-commit-cycle-on-deactivate`

## 1. 不具合と原因

再現: Ctrl+Shift を押したまま Ctrl+Shift+Down でプロジェクトを巡回し、Ctrl を離す前に Alt-Tab や他のアプリのウィンドウのクリックでアクティブなウィンドウを移す。Ctrl の release (`WM_KEYUP`) は移った先のウィンドウに届くので、noriba の巡回は確定されず (MRU の並べ替えが起きない)、`InputRouter::cycling_project` が開いたまま残る。次の Ctrl+Shift+Down は古いスナップショットの続きから進む。

根本原因: 巡回の確定は `ProjectCycle::on_key_up` (主修飾キーの release)、モーダルを開くショートカット、表示順の変更による再開の 3 か所と、#15 (#351) で加えた `InputRouter::on_focus_lost` で起きる。`on_focus_lost` を呼ぶのは macOS の `MacHost::apply` (`PendingInput::Focus(false)`) だけ。Windows では、`wnd_proc.rs` の `WM_ACTIVATE` (`WA_INACTIVE`) が自分のモーダルへの移動でなければ `DispatchOp::Activate(false)` を経て `Runner::on_activate(false)` (`crates/noriba-gui/src/platform/windows/runner.rs`) に届く。しかしこの関数は `App::set_window_focus` しか呼ばず、`InputRouter` には何も伝わらない。

## 2. ゴールと非ゴール

ゴール:
- Windows で noriba が本当にアクティブでなくなったとき (`Runner::on_activate(false)`)、進行中の巡回を macOS と同じく確定する: `InputRouter::on_focus_lost` を `App::set_window_focus(false)` の前に呼ぶ。`Runner::on_activate(false)` にはメインウィンドウの `WM_ACTIVATE` (`wnd_proc.rs`) からも、noriba のモーダルウィンドウが他のアプリにアクティブを渡したときの `WM_ACTIVATE` (`modal.rs`) からも届く。どちらも本当のフォーカスの喪失なので、どちらでも確定する。

非ゴール:
- 自分のモーダルウィンドウへのアクティブの移動の扱い。`wnd_proc.rs` の `modal::is_own_window` による早期 return が既にフォーカスの喪失と見なさず、`Runner::on_activate` に届かない。この経路は変えない。
- 巡回中のプレビューの見た目、巡回の順序、MRU の意味の変更。macOS 側の変更。

## 3. 直し方

採用: `Runner::on_activate` で `!active` のとき、`App::set_window_focus(active)` の前に `self.router.on_focus_lost(&mut self.app)` を呼ぶ。macOS の `MacHost::apply` と同じ順序。確定の中身 (`take()` して `commit_cycle_mru` と `invalidate`) は #351 の `ProjectCycle::on_focus_lost` をそのまま使う。

検討して捨てた直し方:
- `wnd_proc.rs` の `WM_ACTIVATE` の中で処理する: ウィンドウプロシージャは `App` と `InputRouter` を持たない。メッセージの翻訳と入力の解釈を分ける既存の層 (`DispatchOp` → `WindowHandler`) に反する。
- `App::set_window_focus` の中で確定する: #15 の spec で捨てた案と同じ理由。巡回の状態は `InputRouter` にあり、MRU だけを確定すると古いスナップショットが残る。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。変更はキー入力のルーターとプロジェクトの MRU の確定だけで、`process.md` の Security Review Focus に挙がる subsystem (PTY の起動、ビューア、メッセージング、リンク、CLI ターミナル、ブラウザ) に触れない。Issue に `security` ラベルもない。

## 5. 検証

- 失敗するテスト: `noriba-gui[test:win_runner_e2e]::deactivation_mid_cycle_commits_the_project_cycle`。この機械 (Windows) で、`main` `83c5ab76` に対して実行した。直す前の出力:
  ```
  thread 'deactivation_mid_cycle_commits_the_project_cycle' panicked at crates\noriba-gui\tests\win_runner_e2e.rs:283:5:
  assertion `left == right` failed: losing activation committed the MRU reorder
    left: Some(ProjectId(d57bb9ab-...))
   right: Some(ProjectId(81a49148-...))
  ```
  直した後は通る (この機械で確認済み)。
- `WM_ACTIVATE` の `lparam` は 0 (別スレッド / 別プロセスのウィンドウがアクティブになるときに Windows が渡す値) なので、自分のモーダルへの移動の早期 return は通らない。新しいエージェントがこの経路と根本原因を確かめた。
- 自分のモーダルへのアクティブの移動が `Runner::on_activate` に届かないことは、既存の `modal_app_integration::focus_moving_to_the_modal_window_keeps_the_app_focused` が確かめている (Issue の Items 3)。
- 巡回が閉じること (スナップショットが捨てられること) は #351 の `app::tests::project_order::a_focus_loss_commits_the_cycle_and_the_next_press_starts_a_new_one` が `InputRouter::on_focus_lost` について既に確かめている。
- QA マニフェスト: `docs/qa/windows-events.toml` に新しい行 WEV-024 (`introduced = "v0.13.1"`、仮) を加える。
- 古くなる文書: `.agents/rules/invariants.md` の "Display Order vs MRU" と `ProjectCycle` の doc コメントが、フォーカス喪失での確定を macOS だけのこととして書いている。Windows の非アクティブ化も加える。`WindowHandler::on_activate` の doc コメント (`platform/windows/mod.rs`) は「Runner は `App::set_window_focus` に渡す」とだけ書いているので、非アクティブ化で先に巡回を確定することを加える。
- この機械で検証できない OS: macOS。変更は Windows 専用のファイルと文書だけ。macOS は `cargo check-mac` で型検査し、テストは peer (`mac` 端末) の `verify` に任せる。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 非アクティブ化で巡回を取り消すのではなく確定する | Issue #352 は macOS (#15) と同じ振る舞いを求めている | 取り消しが望ましかった場合、両 OS で MRU の並べ替えを戻す変更が要る |
| 呼び出しを `Runner::on_activate` に置き、`wnd_proc.rs` には置かない | 入力の解釈は `WindowHandler` の層の仕事で、macOS の `MacHost::apply` と対になる | なし (呼び出し元は 1 か所) |
