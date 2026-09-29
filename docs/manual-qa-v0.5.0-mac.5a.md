# 手動 QA チェックリスト: v0.5.0-mac.5a (macOS Feature parity — OS 境界)

本書は `v0.5.0-mac.5a` の Gate 3 (実機手動 QA) の記録である。根拠は
`docs/superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md` §5-4 と
`docs/superpowers/plans/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity.md`。構成は
`docs/manual-qa-v0.5.0-mac.4.md` に倣う。結果欄は洋一郎さんの実機報告をもとに記入する。

- **Build SHA (ブランチ先頭。全タスク + whole-branch review の fix wave 完了時点)**: `884b3c0`
- **macOS ホスト**: Apple Silicon Mac, arm64, Darwin 25.3.0
- **Windows ホスト**: Windows PC (洋一郎さんの環境)、WSL (Ubuntu。zsh ユーザー / bash ユーザー)
- **起動コマンド**: macOS は `cargo build -p noriba-gui --release` のあと `target/release/noriba [flags]` (または `cargo run -p noriba-gui --release -- [flags]`)、Windows は `cargo run -p noriba-gui -- [flags]`。
- **パス (macOS)**: 設定 / クラッシュレポートは `~/Library/Application Support/noriba/` (`crash-reports/`)、シェル hook は `~/Library/Application Support/noriba/shell-integration/`、OS のクラッシュログは `~/Library/Logs/DiagnosticReports/`。
- **パス (Windows)**: クラッシュレポートは `%APPDATA%\noriba\crash-reports\`、シェル hook は `%LOCALAPPDATA%\noriba\shell-integration\`。

凡例: ⬜ 未実施 / ✅ PASS / ❌ FAIL / ➖ N/A (理由を記入。例: 「外部ディスプレイなし」)

QA 後の後片付け: dotfiles に追記した `NORIBA_QA_*` の行を削除し、`rm -rf "$HOME/qa dir"` を実行する。M-6 / M-7 でログインシェルを変えた場合は `chsh -s /bin/zsh` で戻す。

---

## 🍎 macOS (Apple Silicon 実機)

### M · シェル統合 (Task 1〜3)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-1 | `M-zsh-startup-files` | `~/.zshenv` に `export NORIBA_QA_ZSHENV=1`、`~/.zprofile` に `export NORIBA_QA_ZPROFILE=1`、`~/.zshrc` に `export NORIBA_QA_ZSHRC=1`、`~/.zlogin` に `export NORIBA_QA_ZLOGIN=1` を追記する。noriba を起動 (ログインシェル = zsh) してターミナルを開き、`env \| grep NORIBA_QA_`、`echo $PATH`、`echo "${ZDOTDIR-unset} ${NORIBA_USER_ZDOTDIR-unset}"` を実行する。 | `NORIBA_QA_*` の 4 変数がすべて表示される。`$PATH` に `.zprofile` 由来の Homebrew prefix (`/opt/homebrew/bin`) が含まれる。最後のコマンドは `unset unset` を表示する (noriba の shim がユーザーの ZDOTDIR の状態を元に戻している)。 | ✅ OK |
| M-2 | `M-zsh-user-zdotdir` | `mkdir -p ~/.config/qa-zdotdir && echo 'export NORIBA_QA_ZD=1' > ~/.config/qa-zdotdir/.zshrc` を実行する。Terminal.app から `ZDOTDIR=$HOME/.config/qa-zdotdir target/release/noriba` で起動してターミナルを開き、`echo $ZDOTDIR $NORIBA_QA_ZD`、続けて `sleep 6; echo done` を実行する。 | `/Users/…/.config/qa-zdotdir 1` と表示される (ユーザーの ZDOTDIR が尊重されている)。`sleep 6` の間スピナーが出る (統合も有効なまま)。 | ✅ OK |
| M-3 | `M-zsh-osc133` | ターミナル A で `sleep 6; false` を実行し、すぐにターミナル B をクリックする。次に A にフォーカスした状態で `sleep 6; echo done` を実行し、終わる前に別アプリに切り替える。 | A のサイドバー行に実行中はスピナー、終了後に Failed バッジと完了 toast が出る。2 回目はバックグラウンド中に完了 toast が出る (Dock バウンスは M-18 で確認)。 | ✅ OK |
| M-4 | `M-zsh-framework` (oh-my-zsh / p10k。どちらも未導入なら ➖) | oh-my-zsh か powerlevel10k を有効にした新しいターミナル (最初のプロンプトを含む) で M-3 を繰り返す。続けて `PS1='%~ %# '` を実行し、`sleep 6; echo done` をもう一度実行する。 | どちらも最初のプロンプトから M-3 と同じ結果になる。最初のプロンプトは `zle line-init` の fallback で、それ以降はテーマの precmd の後に走る PS1 のラップで印が付く。PS1 を再代入しても次のプロンプトで再びラップされる。 | ➖ N/A (oh-my-zsh / p10k 未実施) |
| M-5 | `M-zsh-history-clean` | 新しいターミナルを開き、`fc -l -15` と `tail -n 15 ~/.zsh_history` を実行する。 | どちらにも noriba の hook / インストーラの行がない。最初のプロンプトにセットアップ用の文字列がエコーされていない。 | ✅ OK |
| M-6 | `M-bash-login-emulation` | `chsh -s /bin/bash` を実行し、noriba を終了して再起動する。`~/.bash_profile` に `export NORIBA_QA_BASHPROFILE=1` を追記する。ターミナルを開き、`echo $BASH_VERSION $NORIBA_QA_BASHPROFILE`、`echo $PATH`、`shopt login_shell`、`sleep 6; false` (M-3 と同様にターミナルを切り替える) を実行し、最後に空のプロンプトで Enter を 3 回押す。 | `3.2.x 1` と表示される。`$PATH` は通常のログイン bash と同じ。`login_shell off` (ドキュメント化済みの差分)。スピナー → Failed バッジ → 完了 toast が出る。空の Enter ではスピナー・toast・Failed バッジのいずれも出ない。 | ✅ OK |
| M-7 | `M-fish-plain` (fish 未導入なら ➖) | fish を `/etc/shells` に追加して `chsh -s "$(command -v fish)"` を実行し、noriba を再起動してターミナルを開き、`echo $TERM_PROGRAM`、`sleep 6` を実行する。終わったら `chsh -s /bin/zsh` で戻して再起動する。 | fish がエラーなくログインシェルとして起動する。`noriba` と表示される。スピナーは出ない (fish の noriba 統合はなし。spec §4 のスコープ外)。 | ➖ N/A (fish 未導入) |
| M-8 | `M-osc7-encode` | `mkdir -p "$HOME/qa dir/日本語/100%"`、`cd "$HOME/qa dir/日本語/100%"`、続けて `cd ..` を実行する。ターミナルを `…/100%` にいる状態にして終了 (⌘Q ▸ Confirm) し、再起動して `pwd` を実行する。 | ターミナル名が cwd に追従し、`100%` → `日本語` と変わる。再起動後の `pwd` が `/Users/…/qa dir/日本語/100%` を表示する (`%20` / `%E6…` のままではなくデコードされている)。 | ✅ OK |
| M-9 | `M-integration-disabled` | 終了し、`target/release/noriba --no-shell-integration` で再起動する。ターミナルを開き、`echo "${ZDOTDIR-unset}"`、`env \| grep NORIBA_QA_`、`sleep 6` を実行する。フラグなしで `settings.toml` に `[shell_integration] enabled = false` を書いた場合も同じ手順を繰り返す。終わったら設定を戻す。 | `unset` と表示される。M-1 のマーカーはすべて表示される (素の `-l` 起動)。スピナーは出ない。設定経由でも同じ結果になる。 | ✅ OK |
| M-10 | `M-term-program` | zsh のターミナルで `echo $TERM_PROGRAM $TERM_PROGRAM_VERSION` を実行する。 | `noriba <version>` と表示される。`<version>` は `crates/noriba-gui/Cargo.toml` の `version` と一致する。 | ✅ OK |
| M-11 | `M-hook-files` | `ls -la "$HOME/Library/Application Support/noriba/shell-integration" "$HOME/Library/Application Support/noriba/shell-integration/zdotdir"`、`file "$HOME/Library/Application Support/noriba/shell-integration/"*.sh` を実行する。 | `bash-rcfile.sh`、`noriba-integration.zsh`、`zdotdir/.zshenv` が存在する。`zdotdir/.zshrc` はない。`file` の結果に CRLF 改行の表示がない。 | ✅ OK |
| M-45 | `M-p10k-consecutive-prompts` (powerlevel10k 未導入なら ➖) | powerlevel10k を有効にした新しいターミナルで、`sleep 6; false` (ターミナルを切り替える)、`sleep 6; echo done`、`true`、もう一度 `sleep 6; false` と、複数のプロンプトを続けて実行する。 | 連続する**すべての**プロンプトで OSC 133 の印が効く (1 回おきに抜ける現象がない)。実行中はスピナー、失敗したコマンドごとに Failed バッジ、長いコマンドごとに完了 toast が出る。印の欠落も重複もない。 | ➖ N/A (p10k 未導入) |
| M-46 | `M-hook-files-removed` | noriba の起動中に `rm -rf "$HOME/Library/Application Support/noriba/shell-integration"` を実行し、⌘T で開いた新しいターミナルで `echo $PATH`、`env \| grep NORIBA_QA_`、`echo "${ZDOTDIR-unset}"`、`sleep 6` を実行する。noriba を終了して再起動し、ターミナルを開いて `sleep 6; false` と `ls "$HOME/Library/Application Support/noriba/shell-integration"` を実行する。 | 新しいターミナルは、ユーザーの通常の PATH / 設定が効いた素のログインシェルになる (M-1 のマーカーあり。設定の読まれない裸の zsh ではない)。スピナーは出ない。再起動後は hook ファイルが作り直され、統合が戻る (スピナー、Failed バッジ)。 | ✅ OK |

### M · 電源 (Task 4)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-12 | `Power-1` (AC ↔ バッテリー。デスクトップ Mac では ➖) | `RUST_LOG=debug` で起動する。AC 接続中にターミナルで `sleep 30` を実行し、サイドバー行に Running のスピナー / 経過秒カウンタが出ている状態にする。別アプリをクリックして、noriba が見えているがフォーカスされていない状態にする。MagSafe / USB-C のケーブルを抜いて 10 秒ほど見てから、差し直す。 | バッテリー駆動中はスピナー / 経過秒カウンタの更新が目に見えて遅くなる (1 秒に 2 回程度)。AC に戻すと滑らかな更新に戻る。noriba がフォーカスされている間は常に滑らか。 | ➖ N/A (デスクトップ / AC↔バッテリー切り替え未実施) |
| M-13 | `Power-2` (低電力モード) | AC 接続中に M-12 と同じ状態を作る。noriba がバックグラウンドでコマンド実行中の状態で低電力モードをオンにし (システム設定 ▸ バッテリー ▸ 低電力モード、または `sudo pmset -a lowpowermode 1`)、様子を見てからオフにする (`sudo pmset -a lowpowermode 0`)。 | 低電力モードをオンにすると、バッテリー時と同じようにバックグラウンドのスピナーが遅くなる。オフにすると速さが戻る。フォアグラウンドの noriba は遅くならない。再起動は不要。 | ✅ OK |
| M-14 | `Power-3` (起動時の判定) | 終了する。最初からバッテリー駆動 (または低電力モードがオン) の状態で noriba を起動し、`sleep 30` を実行してフォーカスを外す。 | 電源の切り替えがなくても、バックグラウンドになった最初のフレームからスピナーが遅い。 | ✅ OK |
| M-15 | `M-power-setting-off` | `[power] battery_defer_background_ticks = false` を設定して再起動し、M-13 (可能なら M-12 も) を繰り返す。終わったら設定を戻す。 | スピナーは一度も遅くならない。 | ✅ OK |

### M · ベル / Dock (Task 5)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-16 | `Bell-1` (音) | 設定 (⌘,) ▸ Bell Notification = All にして、フォーカス中のアクティブなターミナルで `printf '\a'` を実行する。Visual / Audible / Off でも同じ手順を繰り返す。 | All: macOS の警告音が鳴り、画面のフラッシュも出る。Visual: フラッシュのみで音なし。Audible: 音のみ。Off: どちらもなし。 | ✅ OK |
| M-17 | `Bell-2` (Dock、ベル) | Bell = All にする。`sleep 3; printf '\a'` を実行し、3 秒以内に別アプリに切り替える。 | noriba の Dock アイコンが **1 回だけ**跳ねて自然に止まる (跳ね続けない informational)。サイドバー行に黄色のベルバッジが出る。 | ✅ OK |
| M-18 | `Bell-3` (Dock、長時間コマンド) | `sleep 6 && echo done` を実行し、別アプリに切り替える。 | 完了時に Dock アイコンが 1 回跳ねる。noriba に戻ると完了 toast が表示されている。 | ✅ OK |
| M-19 | `Bell-4` (フォアグラウンド) | noriba を最前面にしたまま `printf '\a'` を実行する。`sleep 6 && echo done` も実行し、noriba から離れずに待つ。 | どちらでも Dock は跳ねない。 | ✅ OK |
| M-20 | `M-bell-background-terminal` | Bell = All にする。ターミナル A で `sleep 3; printf '\a'` を実行し、3 秒以内にターミナル B に切り替える (noriba は最前面のまま)。 | A に黄色のベルバッジが出る (サイドバーとプレビューカード)。A をアクティブにすると消える。Dock は跳ねない。 | ✅ OK |

### M · 画面構成 (Task 6) — 外部ディスプレイが必要な項目は、ない場合 ➖ N/A と記録する

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-21 | `Screen-1` (1x/2x 間の移動) | ウィンドウを内蔵 Retina ディスプレイから 1x の外部ディスプレイへドラッグし、また戻す。外部ディスプレイ上にある状態で終了して再起動する。 | どちらのディスプレイでも文字がくっきりしていて (ぼやけや 2 倍サイズのグリフがない)、移動のたびにグリッドがウィンドウに収まり直す。再起動すると外部ディスプレイ上に開く。 | ➖ N/A (外部ディスプレイなし) |
| M-22 | `Screen-2` (取り外し) | ウィンドウを外部ディスプレイに置いた状態でディスプレイを外し、終了して再起動する。 | noriba が内蔵ディスプレイ上で問題なく使える状態になる (macOS か救出処理が移動させる)。再起動すると内蔵ディスプレイ上に開く。 | ➖ N/A (外部ディスプレイなし) |
| M-23 | `Screen-3` (救出の経路) | `RUST_LOG=info` で起動する。ウィンドウを右端にドラッグして、画面上に細い帯 (48 pt 未満) だけが残る状態にし、システム設定 ▸ ディスプレイ で解像度を変える。 | ログに「window is no longer reachable on any screen; moving it to the primary screen」が出て、ウィンドウが元のサイズのままメインディスプレイの中央に移動する。 | ➖ N/A (外部ディスプレイなし) |
| M-24 | `Screen-4` (フルスクリーン) | ネイティブのフルスクリーン (⌃⌘F) にしてから、外部ディスプレイを外すか解像度を変え、フルスクリーンを抜ける。 | noriba が AppKit と取り合いをしない (ウィンドウが飛ばない、救出のログが出ない)。フルスクリーンを抜けたあとのフレームは画面上に見えている。 | ➖ N/A (外部ディスプレイなし) |

### M · クラッシュ診断 (Task 7〜9)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-25 | `M-panic-dialog` | `target/release/noriba --panic-test` を実行する。 | 「noriba - fatal error」のアラートが出る。文言は Windows の MessageBox と同じ (Location / Details / "A crash report has been saved to: …")。OK を押すとプロセスが終了する。そのパスの `crash-*.json` が `crash-reports/` にあり、中身が `"kind": "rust_panic"`。 | ✅ OK |
| M-26 | `M-native-crash-signal` | `crash-reports/` のファイル数を控える。zsh から `target/release/noriba --native-crash-test` を実行し、続けて `echo $?` を実行する。 | ダイアログは出ない。zsh が segmentation fault を表示し、`$?` は `139`。新しい `crash-*.json` がちょうど 1 つ増え、その `trigger` は `"kind": "signal"`, `"signal": 11`, `"signal_name": "SIGSEGV"`、`fault_address` が `0`、`instruction_pointer` が null でない、`backtrace` が空、`state_snapshot` が null、`minidump_filename` が null。`~/Library/Logs/DiagnosticReports/` に新しい `noriba-*.ips` もできる。 | ✅ OK |
| M-27 | `Crash-Finder` (起動時の toast) | M-25 のあと (M-26 のあとにも同様に) noriba を普通に起動し、toast の `[Open reports folder]` をクリックする。もう一度再起動する。 | StartupCrash の toast が出る (M-26 のものは `SIGSEGV` と表示)。ボタンを押すと Finder で `~/Library/Application Support/noriba/crash-reports/` が開き、toast が消える。次の再起動では toast は出ない。補足: mac.5a での最初の起動時はまだ `last_launch.txt` がないため、以前の macOS 実行時のレポートが最大 3 件出ることがある (v0.4.8 からの仕様で不具合ではない)。 | ✅ OK |
| M-28 | `M-crash-reports-cli` | `target/release/noriba --crash-reports` を実行し、続けて `target/release/noriba --crash-reports --detail <M-26 のレポート名>` を実行する。 | 一覧に M-26 の signal レポート (Signal / SIGSEGV と表示) と M-25 の panic レポートが含まれる。`--detail` は整形された JSON を表示する。GUI のウィンドウは開かない。 | ✅ OK |
| M-29 | `M-system-env` | M-26 の JSON の `system_env` を確認し、`sw_vers`、`sysctl -n hw.memsize` と比べる。 | `os_version` が `sw_vers` と一致する `macOS 26.3 (25D125)` のような形式。`os_build` は Darwin のメジャーバージョン (例: `25`)。`gpu_adapter` は Apple GPU の名前 (例: `Apple M…`)。`physical_memory_bytes` は `hw.memsize` と一致。`process_memory_bytes` は 0 より大きい。`monitors` に接続中のディスプレイがすべて並ぶ。Retina のメインディスプレイなら `primary_dpi` は `192`。プレースホルダや空の値がない。 | ✅ OK |
| M-30 | `M-seh-test-alias` | `target/release/noriba --seh-test` を実行する。別途 `target/release/noriba --help` を実行する。 | `--seh-test` は `--native-crash-test` を案内する警告を表示 / ログ出力し、noriba は普通に起動する (クラッシュしない)。`--help` に `--native-crash-test` が載っている。 | ✅ OK |
| M-31 | `M-crash-hermetic` | `~/Library/Application Support/noriba/crash-reports/` と `…/shell-integration/` の中身と更新日時を控え、`NORIBA_REQUIRE_METAL=1 cargo test --workspace` を実行してから、もう一度確認する。 | どちらのディレクトリもファイルが増えず、更新日時も変わらない (テストは一時ディレクトリを使い、signal の子プロセステストも自分の一時ディレクトリにしか書かない)。 | ✅ OK |
| M-47 | `M-crash-retention` | noriba を終了する。一時 HOME (`HOME=$(mktemp -d)`) かディレクトリのコピーを使い、`crash-reports/` のレポートを 20 件より多くする (`--native-crash-test` を繰り返すか、ファイルをコピーする)。そのあと noriba を起動してファイル数を数える。 | 起動後は新しい順に 20 件のレポート (JSON) だけが残り、古いものは削除されている。 | ✅ OK |
| M-43 | `M-crash-screen-refresh` (外部ディスプレイがなければ ➖) | ディスプレイ 1 台で noriba を起動し、外部ディスプレイを接続 (または取り外し) して数秒待つ。Terminal.app から `kill -SEGV $(pgrep -x noriba)` を実行する。再起動して、新しいレポートを `--crash-reports --detail` で開く。 | 新しい signal レポート (`SIGSEGV`) がちょうど 1 つできる。その `system_env.monitors` は構成を変えた**後**のディスプレイを並べている (`PreparedCrashContext` が起動時だけでなく、画面構成変更の通知でも更新されている)。 | ➖ N/A (外部ディスプレイなし) |

### M · DEAD toast の signal 名 (Task 10)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-32 | `M-dead-segv` | zsh のターミナルで `kill -SEGV $$` を実行する。 | DEAD バッジが出る。toast のサブタイトルが `Terminated by signal: Segmentation fault: 11` で、この長いサブタイトルが toast 内に収まるか、きれいに省略表示される (はみ出しや描画の乱れがない)。 | ✅ OK |
| M-33 | `M-dead-kill9` | 別のターミナルで `kill -9 $$` を実行する。 | toast のサブタイトルが `Terminated by signal: Killed: 9`。 | ✅ OK |
| M-34 | `M-dead-exit-code` | `exit 3` を実行する。別のターミナルで `exit` も実行する。 | `exit 3` → DEAD の toast が `Process exited with code 3` (文言は従来どおり)。普通の `exit` ではターミナルが閉じ、toast は出ない。 | ✅ OK |
| M-35 | `M-dead-reconnect` | M-32 の toast で Reconnect をクリックし、`sleep 6; echo done` と `echo $TERM_PROGRAM` を実行する。 | `--- [Session Reconnected] ---` のバナーが出て、スクロールバックが残ったまま新しい zsh が起動する。`sleep 6` の間スピナーが出る (Reconnect は最初の起動と同じ `App::launch_spec` で起動仕様を作り直すので、hook 用の env — `ZDOTDIR` など — も同じ)。`noriba` と表示される。 | ✅ OK |

### M · mac.4 の機能の非退行 (Task 0 の `event_loop` 分割の確認も兼ねる)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| M-36 | `M-cmd-shortcuts` | ⌘1..9、⌘←/→/↑/↓、⌘T/W/N/R/D、⌘,、⌘C/⌘V (テキストを選択した状態で) を押す。 | mac.4 の M-1 / M-2 と同じく、それぞれの操作がちょうど 1 回ずつ実行される。シェルには何も届かない (`cat -v` に何も出ない)。 | ✅ OK |
| M-37 | `M-option-meta` | zsh で左 ⌥B / ⌥F を押す。右 ⌥ + E のあと E を押す。 | 単語単位でカーソルが移動する。「é」が入力される。 | ✅ OK |
| M-38 | `M-IME` | `きょうはいいてんきです` と入力して Space で変換し、←/→ で文節を移動して Enter で確定する。別途、Rename Project モーダルでも変換する。 | 文節ごとの下線 (文節間の隙間とフォーカス文節のハイライト付き) が出て、確定するとテキストが 1 回だけ送られる。モーダルの変換中表示は 1 本の下線 — mac.4 の M-47 / M-50 と同じ。 | ✅ OK |
| M-39 | `M-dnd` | 名前に空白を含む Finder のファイルをメインターミナルにドラッグする。サイドバーにもドラッグする。 | ターミナル: バックスラッシュでエスケープされた POSIX パスが挿入され、Enter は送られない。サイドバー: 禁止カーソルになり、何も挿入されない。 | ✅ OK |
| M-40 | `M-quit` | 生きているターミナルがある状態で ⌘Q → Cancel、続けて ⌘Q → Confirm を押し、再起動する。 | ExitApp モーダルが出る。Cancel で動作を続け、Confirm で終了する。再起動するとワークスペースが復元される。 | ✅ OK |
| M-41 | `M-menu-minimize` | noriba / Shell / Edit / View / Window の各メニューを使う。`sleep 6; echo done` の実行中に ⌘M で最小化し、しばらく待ってから戻す。 | メニューは mac.4 と同じく動く。最小化中でも完了 toast が出て (戻したときに見える)、Dock が 1 回跳ねる。 | ✅ OK |
| M-42 | `M-settings-persist` | 設定でフォントサイズとカラースキームを変えて Save し、再起動する。 | 変更が保持されている。 | ✅ OK |
| M-44 | `M-view-callbacks` (Task 0 / Task 6 で移動した処理) | ターミナルをクリックしてトラックパッドでスクロールする。⌘H (noriba を隠す — AppKit に任せる動作) のあと再表示する。⌘↓ のあと ⌘ を離す。タイトルバーをダブルクリック (ズーム) し、もう一度ダブルクリックする。緑のボタン → フルスクリーン → 抜ける。ウィンドウの角をドラッグしてリサイズする。 | クリックでフォーカスし、余計なものは何も入力されない。スクロールでスクロールバックが滑らかに動く。⌘H で隠れる。⌘ を離すとプロジェクトの切り替えが確定する。ズーム / フルスクリーン / リサイズでグリッドが収まり直し、各操作後のフレームが再起動時に復元されるものと一致する。 | ✅ OK |

---

## 🪟 Windows (実機)

| # | 項目 | 手順 | 期待結果 | 結果 |
|---|---|---|---|---|
| W-1 | `W-gates` | Windows ホストの `884b3c0` で `cargo test --workspace` と `cargo clippy --workspace --all-targets -- -D warnings` を実行する。 | 0 failed。clippy は clean。 | ✅ OK |
| W-2 | `W-hook-dir` | noriba を起動し、`dir /a "%LOCALAPPDATA%\noriba\shell-integration"` と `…\shell-integration\zdotdir` を実行する。 | `bash-rcfile.sh`、`noriba-integration.zsh`、`zdotdir\.zshenv` がある。`zdotdir\.zshrc` はない。旧 `%LOCALAPPDATA%\noriba\wsl-hook\` は (あれば) そのまま残っている。 | ✅ OK |
| W-3 | `W-wsl-zshenv` (シェルが zsh の WSL ユーザー) | WSL 側で `~/.zshenv` に `export NORIBA_QA_ZSHENV=1`、`~/.zshrc` に `export NORIBA_QA_ZSHRC=1` を追記する。noriba で WSL のターミナルを開き、`env \| grep NORIBA_QA_` と `echo "${ZDOTDIR-unset}"` を実行する。 | 両方の変数が表示される (`~/.zshenv` が読まれるようになった — mac.5a より前の読み込み漏れが直っている)。`unset` と表示される。 | ✅ OK |
| W-4 | `W-wsl-zsh-osc133` | WSL の zsh ターミナルで `sleep 6; false` を実行してターミナルを切り替える。`cd /tmp` を実行する。 | スピナー → Failed バッジ → 完了 toast が出る。ターミナル名が `tmp` になる。 | ✅ OK |
| W-5 | `W-wsl-bash-osc133` (シェルが bash の WSL ユーザー、または WSL 内で `chsh -s /bin/bash`) | `~/.bashrc` に `export NORIBA_QA_BASHRC=1` を追記する。WSL のターミナルを開いて `echo $NORIBA_QA_BASHRC` を実行し、W-4 の手順を繰り返す。空のプロンプトで Enter を 3 回押す。 | `1` と表示される。W-4 と同じ結果になる。空の Enter ではスピナー・toast・Failed バッジのいずれも出ない。 | ✅ OK |
| W-6 | `W-wsl-osc7-encode` | WSL (zsh と bash の両方) で `mkdir -p ~/"qa dir/日本語/100%"; cd ~/"qa dir/日本語/100%"` を実行する。noriba を終了して再起動し、そのターミナルで `pwd` を実行する。 | ターミナル名が `100%` になる。再起動後の `pwd` がデコードされたパスを表示する。 | ✅ OK |
| W-7 | `W-wsl-history-clean` | WSL の zsh で `fc -l -15`、WSL の bash で `history 15` を実行する。 | noriba の hook / インストーラの行がない。 | ✅ OK |
| W-8 | `W-powershell-nonregression` | Ctrl+Shift+T で PowerShell 5 と PowerShell 7 のターミナルを開き、それぞれで `Start-Sleep 6; echo done` (ターミナルを切り替える)、`cd C:\Windows`、`echo 日本語` を実行する。 | どちらも v0.4.13 と同じように起動する。スピナー + 完了 toast が出る。ターミナル名が `Windows` になる。`日本語` が正しくエコーされる。 | ✅ OK |
| W-9 | `W-seh-test` | `noriba --seh-test` を実行し、そのあと noriba を普通に起動する。 | `%APPDATA%\noriba\crash-reports\` に新しい `crash-*.json` (`"kind": "seh_exception"`) と `.dmp` がちょうど 1 組できる。次の起動で起動時クラッシュの toast が出て、Open reports folder で Explorer が開く。 | ✅ OK |
| W-10 | `W-native-crash-test` | `noriba --native-crash-test`、`noriba --crash-reports` を実行する。 | W-9 と同じ結果 (アクセス違反を SEH フィルタが捕まえ、JSON と `.dmp` が 1 組)。一覧にも表示される。`noriba --help` に `--native-crash-test` が載っている。 | ✅ OK |
| W-11 | `W-panic-test` | `noriba --panic-test` を実行する。 | MessageBox の文言が v0.4.13 から変わっていない。JSON が 1 つ書かれる。 | ✅ OK |
| W-12 | `W-dead-toast-unchanged` | PowerShell 7 で `exit 1` を実行する。 | DEAD バッジが出る。toast のサブタイトルは `Process exited with code 1` (従来どおり。Windows に signal はない)。Reconnect が動く。 | ✅ OK |
| W-13 | `W-bell-power-nonregression` | Bell = All にして、PowerShell で `Write-Host ([char]7)` をフォーカス中とバックグラウンドの両方で実行する。ノート PC なら、noriba をフォーカスから外してスピナーが見えている状態で AC を抜く (デスクトップでは ➖)。 | MessageBeep と画面のフラッシュが出る。バックグラウンド時はタスクバーが点滅する。バッテリー駆動になると v0.4.7 と同じようにスピナーが遅くなる。 | ✅ OK |
| W-14 | `W-dnd-ime-nonregression` | `C:\…\my file.txt` を PowerShell 7 にドロップする。MS-IME (インストール済みなら ATOK / Google 日本語入力も) で日本語を入力・変換・確定する。 | `"C:\…\my file.txt"` が挿入される。IME の文節表示と確定が mac.4 の W-12〜W-17 と同じ。 | ✅ OK |
| W-15 | `W-pixel-0diff` | PowerShell でリポジトリのルートに移動し、`884b3c0` で (事前に `main` でベースラインを取っておく) `cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery` と `$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE` を実行する。 | どちらも差分ピクセル 0 と報告される (signal がない場合の DEAD toast のサブタイトルはバイト単位で同一)。 | ✅ OK |
| W-16 | `W-wsl-zdotdir-unset` (WSL の zsh) | noriba で新しい WSL の zsh ターミナルを開き、`echo "${ZDOTDIR-unset}"` と `env \| grep NORIBA_QA_ZSHENV` を実行する。 | `$ZDOTDIR` が unset になっている (mac.5a より前は `$HOME`)。`~/.zshenv` が読まれている。 | ✅ OK |
| W-17 | `W-panic-dialog-report` | `noriba --panic-test` を実行してから、`%APPDATA%\noriba\crash-reports\` の中身を一覧する。 | ダイアログが引き続きレポートのパス付きで出る。新しいレポートがちょうど 1 つ書かれる。 | ✅ OK |

---

## 総合判定

- macOS: ✅ PASS (38 項目 ✅ / 9 項目 ➖ N/A: 外部ディスプレイ M-21〜M-24・M-43、fish M-7、oh-my-zsh / p10k M-4・M-45、AC↔バッテリー M-12)
- Windows: ✅ PASS (W-1〜W-17 全項目 ✅)
- 報告: 洋一郎さん 2026-09-30 (実機 QA、ビルド `884b3c0`)

---

## QA 中に見つかった既知の問題 (mac.5a 起因ではない)

- **macOS で vim 等の全画面アプリのスクロールが壊れる** (洋一郎さん報告、2026-09-30): `vi .zshrc` でカーソル上下によるスクロールが効かず、最上行 / 最下行だけが書き換わる。根本原因は `noriba-terminal` が DECSTBM (`CSI r`)、IL / DL (`CSI L` / `M`)、SU / SD (`CSI S` / `T`)、RI / IND (`ESC M` / `ESC D`)、ICH / DCH (`CSI @` / `P`) を未実装であること (vim は `ESC[1;11r` + 領域最下行での `\r\n`、`ESC[1;11r` + `ESC[L` でスクロールする)。mac.5a では VT 処理に手を入れておらず以前からの欠落。Windows では ConPTY が画面を再描画して送るため表面化しない (Windows の vim は正常にスクロールすることを確認済み)。**別ブランチ (v0.4.14 相当) で修正する** (洋一郎さん決定)。
- QA 後の修正: whole-branch review で保留にしていた「別スレッドでほぼ同時に 2 回 panic するとレポートが 0 件になる」問題を QA 後に修正した。単一クラッシュ時の挙動は変わらないため QA の再実施は不要とし、ゲートとレビューで確認した。

---

## ゲート (この Mac ホスト、`884b3c0` 時点)

- `NORIBA_REQUIRE_METAL=1 cargo test --workspace`: ✅ 1655 passed / 0 failed / 0 ignored (mac.4 baseline 1509 から +146)
- `cargo clippy --workspace --all-targets -- -D warnings`: ✅ clean
- `cargo check-win`: ✅ clean
- `cargo check-mac`: ✅ clean
- `cargo fmt --all --check`: ✅ clean
- `git diff main...HEAD -- crates | grep "^+.*allow(dead_code)"`: ✅ 出力なし
