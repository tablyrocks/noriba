# 手動 QA — v0.5.0-mac.5b (macOS 描画系 Polish / 省電力)

対象ブランチ: `feature/mac-5b-render-polish`
設計書: `docs/superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`

## 測定 (記録のみ、合否には使わない)

手順 (各シナリオ共通):
1. `RUST_LOG=noriba_gui::render=debug cargo run -p noriba-gui --release 2>&1 | tee /tmp/noriba-5b.log` で起動する。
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
