# noriba v0.4.7 手動QAチェックリスト

**対象バージョン:** v0.4.7
**レビュー担当:** ___________
**実施日:** YYYY-MM-DD
**ビルド:** commit `_______`
**ベースライン:** 比較用測定行 (M1〜M3) は v0.4.6 タグのビルドを使用。

前提条件:
- Windows 10 22H2 または Windows 11。
- アプリを起動しておくこと (`cargo run --release -p noriba-gui`)。
- フォアグラウンド系テスト用に、いずれかのプロジェクト内で PowerShell 7 のターミナルを最低1つ開いておくこと。
- 測定行のためにタスクマネージャーまたは Process Explorer を開いておくこと。

## 機能テスト (12項目)

- [PASS] **QA-1 通常時の点滅周期。** 数文字入力する。カーソルが約 400ms 周期で点滅すること。期待値: PASS。
- [PASS] **QA-2 フォーカス喪失 → 中空表示 & 停止。** noriba 以外のウィンドウをクリックする。カーソルが即座に 1-DIP の中空矩形になり、点滅が停止すること。期待値: PASS。
- [PASS] **QA-3 フォーカス復帰 → 塗りつぶし & 点滅再開。** noriba に戻ってクリックする。カーソルが即座に塗りつぶしに戻り、点滅を再開すること。期待値: PASS。
- [PASS] **QA-4 最小化中も PTY 出力が保持される。** noriba 内で `ping -t 8.8.8.8` を開始し、ウィンドウを最小化し 10 秒待って復元する。スクロールバックに最小化中に到着した ping 応答が約 10 行分蓄積されていること。期待値: PASS。
- [PASS] **QA-5 最小化中でもクラッシュ通知が生存する。** ひとつのターミナルで `Get-Process noriba | Stop-Process`（入れ子の PowerShell から実行するか、bash から `kill` でシェルの PID を落とす）を実行 → 反映される前に最小化する。復元すると、右下にクラッシュトーストが表示されていること。期待値: PASS。
- [PASS] **QA-6 最小化中でも OSC 133 の完了トーストが生存する。** PS 系では `Start-Sleep 6; echo done`、WSL 系では `sleep 6 && echo done` を実行し、すぐに最小化する。6 秒経過時点でタスクバーエントリがフラッシュし、復元時には完了トーストが右下にスタック表示されていること。期待値: PASS。
  - 補足: v0.4.6 の `long_command_threshold_secs` はデフォルト 5 秒。5 秒より短いコマンドは gate を通らず完了トーストが作られない。また `exit 1` を末尾に置くと shell が死んで OSC 133 D が emit されず、代わりに v0.4.2 の crash toast (FlashWindowEx を呼ばない設計) が上がるだけになるので、shell を生かしたまま threshold 超えする形にする。
  - 2026-09-24 の QA-6 post-fix で `wnd_proc.rs` の `WM_NORIBA_WAKE` を修正: iconic window では `InvalidateRect(NULL, NULL, FALSE)` が client area 0×0 のため no-op になり `WM_PAINT` が発火しない → `IsIconic(hwnd)` を判定して true なら `call_handler(DispatchOp::Paint)` で直接 `App::render` を回すよう変更。Phase A が最小化中も確実に走り、`sync_shell_integration_events` が taskbar flash を発火する。
- [PASS] **QA-7 モーダル表示中はカーソル点滅停止。** Terminal Settings を開く (`Ctrl+,`)。モーダル表示中はカーソルが OFF フェーズで固定される（見えない状態のまま）こと。モーダルを閉じると通常通り点滅を再開すること。期待値: PASS。
- [PASS] **QA-8 cursor_blinking=false → スレッド停止。** Terminal Settings → Cursor → Blinking を OFF にして Apply。Process Explorer を開き noriba のスレッドで絞り込む。約 400ms 周期で起きていた blink-tick スレッドの CPU 使用率が 0% かつコンテキストスイッチ/秒が 0 になること。期待値: PASS。
- [PASS] **QA-9 cursor_blinking=true → スレッド復帰。** Terminal Settings → Cursor → Blinking を ON にして Apply。点滅が再開し、Process Explorer 上で同じスレッドに周期的なアクティビティが観測されること。期待値: PASS。
- [PASS] **QA-10 Empty 状態 → 点滅停止。** すべてのプロジェクトの全ターミナルを閉じる（各々 Ctrl+Shift+Delete、またはプロジェクトごと削除）。MainTerminal エリアが Empty プレースホルダを表示すること。Process Explorer 上で blink スレッドが停止 (CPU 0%) していること。期待値: PASS。
- [PASS] **QA-11 Empty → 非 Empty → 点滅復帰。** Empty 状態から新規ターミナルを起動する (Ctrl+Shift+T → PS7)。カーソルが出現し点滅すること。Process Explorer 上で blink スレッドが再びアクティブになること。期待値: PASS。
- [SKIP] **QA-12 オプトアウト時に defer が無効化される。** `%APPDATA%\noriba\settings.toml` を編集し、`[power] battery_defer_background_ticks = false` に設定して noriba を再起動する。ノート PC で AC を抜き、別ウィンドウをクリックする。タスクマネージャー上、noriba の spinner-tick 挙動が AC 接続時と同じ周期（つまり 500ms へスロットリングされない）で動作すること。ノート PC、または Windows power API 経由で Battery 状態を強制できるワークステーションが必要。期待値: PASS。

## 測定 (3項目、v0.4.6 との比較)

手順:
1. v0.4.6 タグをビルド: `git worktree add ../noriba-v0.4.6 v0.4.6 && cd ../noriba-v0.4.6 && cargo build --release -p noriba-gui`
2. 現在のブランチをビルド: `cargo build --release -p noriba-gui`
3. 同一マシン・同一ウィンドウ状態・同一ターミナル構成で両ビルドを連続実行する。CPU% はタスクマネージャーの 60 秒平均値で記録すること。

- [PASS] **QA-M1 フォアグラウンドのアイドル CPU。** フォアグラウンド、PS7 ターミナル 1 個をプロンプトで待機、カーソル点滅中、Running なコマンドなし。v0.4.6 ベースライン: 0.2%。v0.4.7: 0.1%。期待値: 同オーダーか、それ以下。PASS/FAIL: ___。
- [PASS] **QA-M2 最小化時の CPU (Running なし)。** 最小化状態、PS7 ターミナル 1 個をプロンプトで待機（実行中コマンドなし）。v0.4.6 ベースライン: 0.2%。v0.4.7: 0.1%。期待値: **明確に低下していること**——これが本リリース最大の改善点。PASS/FAIL: ___。
- [SKIP] **QA-M3 最小化時の Present 頻度。** 最小化状態、Running なコマンドなし。`dxdiag` でアタッチするか、`cargo test` ランナー経由で `RenderSurface::present_count` を 60 秒間ポーリングする。v0.4.6 ベースライン: 約 ____ Present/sec。v0.4.7: **0 Present/sec**。PASS/FAIL: ___。

## サインオフ

- 機能テスト合格数: ___/12
- 測定合格数: ___/3
- 観測された回帰: __________________________________
- 備考: ____________________________________________________

レビュー担当者サイン: ___________________ 日付: __________
