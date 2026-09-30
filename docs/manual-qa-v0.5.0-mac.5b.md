# 手動 QA — v0.5.0-mac.5b (macOS 描画系 Polish / 省電力)

**結果 (2026-09-30、洋一郎さん実施)**: macOS M-1〜M-14 / M-16〜M-19 と Windows W-1〜W-5 はすべて pass。M-15 と測定 S1〜S5 (省電力 QA) は見送り。QA 中に見つかった既存不具合 (正常終了したターミナルに Reconnect / Delete の toast が残る) は `aaaef56` で修正し、M-19 で再確認済み。

対象ブランチ: `feature/mac-5b-render-polish`
設計書: `docs/superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`

## 測定 (記録のみ、合否には使わない)

**2026-09-30: 省電力の測定 (S1〜S5) は今回見送り (洋一郎さん判断)。表は空欄のまま残す。**

手順 (各シナリオ共通):
1. `NORIBA_FRAME_STATS=1 cargo run -p noriba-gui --release 2>&1 | tee /tmp/noriba-5b.log` で起動する。
2. シナリオの状態にして 60 秒待つ。
3. 別ターミナルで `sudo powermetrics --samplers cpu_power,gpu_power,tasks --show-process-energy -i 1000 -n 30 >| /tmp/pm-<ID>-<before|after>.txt` を実行する。
4. 同時にアクティビティモニタ「エネルギー」タブで noriba の「エネルギー影響」を読む。
5. `/tmp/noriba-5b.log` の直近の `frame stats` 行を記録する。

| # | シナリオ |
|---|---|
| S1 | フォーカス中アイドル (カーソル点滅 ON) |
| S2 | 非フォーカスでアイドル (別アプリをクリック) |
| S3 | 他ウィンドウで noriba を完全に隠す (S1 の状態から) |
| S4 | `sleep 600` 実行中 + 非フォーカス (spinner) |
| S5 | `yes` を 10 秒 → Ctrl+C (測定は `yes` 実行中の 10 秒) |

### before (Task 2 完了時点)

before のビルドはコミット `337ef63` (git checkout 337ef63 で再現)。測定は after と同じ機会にまとめて実施する。

| # | GPU power (mW, 平均) | CPU power (mW, 平均) | noriba energy impact | wakeups/s | frame stats (full / partial / skipped_hidden) |
|---|---|---|---|---|---|
| S1 | | | | | |
| S2 | | | | | |
| S3 | | | | | |
| S4 | | | | | |
| S5 | | | | | |

### after (Task 8 完了時点)

| # | GPU power (mW, 平均) | CPU power (mW, 平均) | noriba energy impact | wakeups/s | frame stats (full / partial / skipped_hidden) |
|---|---|---|---|---|---|
| S1 | | | | | |
| S2 | | | | | |
| S3 | | | | | |
| S4 | | | | | |
| S5 | | | | | |

`frame stats` の行が出ない場合、その 10 秒間は 0 フレーム (アイドルで描画なし) を意味する。

測定と手動 QA は 洋一郎さん が merge 前に実施する (結果列・測定表は未記入)。

## 機能 QA (macOS)

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| M-1 | カーソル点滅中にサイドバーの行へマウスをホバーする | ホバー表示が正しく出て、点滅の跡や欠けが残らない | ✅ pass |
| M-2 | 点滅中に toast を出す (`sleep 6 && echo done` → 別ターミナルへ切替) | toast と MainTerminal がどちらも崩れない | ✅ pass |
| M-3 | 点滅中に ⌘, で Terminal Settings を開閉する | モーダル表示中・閉じた後とも表示が崩れない | ✅ pass |
| M-4 | 点滅中にウィンドウをライブリサイズする | 残像なし、リサイズ後も点滅が続く | ✅ pass |
| M-5 | Retina と外部ディスプレイの間でウィンドウを移動する (外部ディスプレイがなければ N/A) | 移動後の点滅で縞や残像が出ない | ✅ pass |
| M-6 | 別 Space に移動して 30 秒後に戻る | 戻った瞬間に最新の画面が出る | ✅ pass |
| M-7 | 画面ロック (⌃⌘Q) → 解除 | 解除後に最新の画面が出る | ✅ pass |
| M-8 | `sleep 7 && echo done` を実行して即座に noriba を他ウィンドウで完全に隠す | 隠れている間に完了 toast が出る / Dock が 1 回バウンスする | ✅ pass |
| M-9 | `printf '日本語'` のあとカーソルを全角文字の上へ移動 (`printf '\e[1;2H'`) | ブロックカーソルが 2 セル分点滅し、半分だけ残らない | ✅ pass |
| M-10 | Terminal Settings でカーソルを Bar / Underscore に切替えて点滅を見る | 跡が残らない | ✅ pass |
| M-11 | 別アプリをクリックして非フォーカスにする (hollow カーソル) | 枠カーソルが正しく出る (非フォーカス時は点滅停止) | ✅ pass |
| M-12 | `vim` を開いてスクロール、`less` でページ送り | 表示が崩れない (部分描画の影響なし) | ✅ pass |
| M-13 | `cargo run -p noriba-gallery` で Elevation / PreviewCard を Windows のスクリーンショットと見比べる | 影が自然 (角が歪まない、端で切れない) | ✅ pass |
| M-14 | 起動直後の画面 (PreviewCard / MainTerminal) の影 | カード下に淡い影、MainTerminal に glow | ✅ pass |
| M-15 | `NORIBA_FRAME_STATS=1` で起動して 25 秒カーソル点滅を放置 | `partial` が 10 秒あたり約 25、`full` は少数 | 見送り (省電力 QA は今回見送り) |
| M-16 | `yes` を数秒 → Ctrl+C → キーを押さずに 3 秒待つ | プロンプトが表示される (最終レビュー C1: 出力の積み残しが部分描画で隠れない) | ✅ pass |
| M-17 | `sleep 6; echo done` → 何も入力しない | ヘッダの完了ラベルが約 3 秒後に消える (最終レビュー I1) | ✅ pass |
| M-18 | カーソル点滅中に `printf '\a'` (ベル: Visual) | フラッシュが画面全体から完全に消える (薄い色が残らない、最終レビュー I2) | ✅ pass |
| M-19 | `sleep 6; exit done` を実行する (zsh では終了コード 0) | ターミナルが閉じ、Reconnect / Delete の toast が表示されない。完了 toast やクラッシュ toast も、閉じたターミナルのものは残らない (QA で判明した既存不具合の修正確認) | ✅ pass (`aaaef56` の修正後に再確認) |

## Windows 非回帰

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| W-1 | Windows ホストで `cargo test --workspace` / `cargo clippy --workspace --all-targets -- -D warnings` | すべて green | ✅ pass |
| W-2 | pixel snapshot (`$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture`) | 0 差分 | ✅ pass |
| W-3 | カーソル点滅を 30 秒観察、サイドバーをホバー | v0.5.0-mac.5a と同じ (全面再描画、欠けなし) | ✅ pass |
| W-4 | 最小化中に `Start-Sleep 6; echo done` → 完了 | タスクバー点滅 + toast (v0.4.7 QA-6 と同じ) | ✅ pass |
| W-5 | サイドバーの行をホバーしてすぐ最小化 → 復元 → 再度ホバー / `Ctrl+,` で Terminal Settings を開閉 | 復元後もホバーのフェードとモーダルのアニメーションが正常に動く (最小化中の anim tick 休止の非回帰) | ✅ pass |
