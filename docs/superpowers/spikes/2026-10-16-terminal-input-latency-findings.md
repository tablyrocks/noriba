# Spike Findings: ターミナルの文字入力・スクロールのもっさり感 (Windows)

- **Date:** 2026-10-16
- **Branch:** `spike/terminal-latency` (AKICHI 上、main `d13117f4` + 計測コード、未コミット)
- **Authors:** 洋一郎さん, Claude (role `win` @ DANDY), fmv (role `fmv` @ AKICHI)
- **Status:** 調査中 — エコー遅延の追加調査 (§6) の結果待ち。修正方針は洋一郎さんが検討中
- **Goal:** プレビューが何枚表示されていても、メインターミナルに文字がどれだけ表示されていても、文字入力が軽いこと

---

## 1. エグゼクティブサマリー

Windows + PowerShell で「タイピングとスクロールがもっさりする」症状 (UI 操作は快適) を 3 回に分けて計測した。原因は次の 4 つに分かれる。

1. **空振りフレーム**: キー送信直後の invalidate で、何も変わっていないフレーム (f1) をまるごと 1 枚描いている。エコーは数 ms で届くのに、f1 の描画が終わるまで待たされ、その後の f2 でようやく描かれる。キー→画面が 2 フレーム分になる。
2. **1 セル 1 回の DrawText**: ASCII / かな / 漢字 / 記号はどれも 1 回約 10µs。130x35 の画面が埋まると、メイングリッドだけで約 45ms。
3. **カラー絵文字の描画**: 絵文字 1 個の DrawText が約 1.8〜2.5ms。DirectWrite 側のキャッシュは効かず、毎フレーム同じコストがかかる。重さのほぼ全部がカラーフォント描画 (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`) から来ていて、フォールバック自体は約 30µs。
4. **プレビューカードの中身**: 毎フレーム全セルを DrawText している。6 枚で 86ms。

GPU (end_draw 0.4〜1.9ms) と Present (0.3〜0.6ms) は原因ではない。枠や装飾 (サイドバー、ヘッダーなど) の描画は合計 3ms 未満。

別の問題として、**エコーが 15〜60ms 遅れて届く山**がアプリ内でだけ出る (§5)。noriba の外では再現せず、原因は調査中。

---

## 2. 計測環境

- **ホスト:** AKICHI / Core i7-1355U (P コア + E コア) / Intel Iris Xe / 32GB / Windows 11 Pro 10.0.26300
- **表示:** 1920x1200、DPI スケール 1.25、表示領域 1512x892.8 DIP (約 1890x1116 px)
- **メインターミナル:** 130 列 x 35 行、セル 9x18 DIP、フォント Bizin Gothic 18pt
- **ターミナル:** 11 個 (表示中のプレビューカードは 2〜6 枚)
- **シェル:** pwsh 7 (PSReadLine 2.4.5)
- **ビルド:** release

### 計測コード (spike ブランチのみ)

- `noriba-render/src/latency_probe.rs`: DrawText の回数、EndDraw / Present の所要時間、カラーフォントの一時スイッチ (`set_no_color_font`)
- `noriba-gui/src/app/latency_trace.rs`: 5 秒ごとに p50 / p95 / max を出力
  - `phase_a` / `build` / `draw` / `end_draw` / `present` / `frame`
  - `key_to_fed` / `key_to_presented` / `frames_per_key` / `scroll_to_presented`
  - 場所ごとの draw (main_grid / preview_grid / sidebar / preview_chrome / header / main_chrome)
  - キーごとのタイムライン (書き込み、f1、エコー到着、f2、各フレームの要求元)
- 有効化: `NORIBA_LATENCY_TRACE=1`、`NORIBA_TRACE_LOG=<path>`
- オフラインベンチ:
  - `crates/noriba-render/tests/spike_glyph_bench.rs` (`#[ignore]`): 本物の `GridPainter` と D2D キャンバスで 130x35 を `render_offscreen` に 20 回描く
  - `crates/noriba-pty/tests/spike_echo_bench.rs` (`#[ignore]`): 本物の `NativePty` (ConPTY) でキーを書き、読み取りスレッドが最初の出力を受け取るまでの時間を測る

```powershell
cargo test -p noriba-render --release --test spike_glyph_bench -- --ignored --nocapture
cargo test -p noriba-pty --test spike_echo_bench -- --ignored --nocapture   # NORIBA_BENCH_SET=real / NORIBA_BENCH_IDLE=1
```

---

## 3. 計測 1: 状態ごとのレイテンシ (アプリ内、p50)

| 状態 | DrawText 回数 | draw | frame | キー→画面 |
|---|---|---|---|---|
| 空の画面 | 48 | 7.7ms | 12.6ms | — |
| 少し文字あり | 195 | 29.5ms | 31.3ms | 66ms |
| 画面が埋まった状態 | 2,753 | 48.5ms | 50.1ms | 99ms |
| ターミナル多め | 6,642 | 109.6ms | 111.3ms | 215ms (p95 235ms) |
| スクロール | 7,730 | 98.5ms | — | 100ms (p95 112ms) |

- `frames_per_key` はほぼすべて 2。
- PowerShell / ConPTY の往復自体は速い (空振りフレームを待たずにエコーを取り込めた例では `key_to_fed` 0.2ms)。
- 「空の画面 → 少し文字あり」で +147 回に対して draw が +21.8ms (約 148µs/回) と、回数に比例しない段差があった。→ §4.1 でプロンプトの絵文字 (📁🌿⚠️) が原因と判明。

---

## 4. 計測 2: 内訳と修正の効き目

### 4.1 段差の原因の切り分け

| 候補 | 結果 | 判定 |
|---|---|---|
| `FontLoader::measure` (`CreateTextLayout`、キャッシュなし) | 定常状態では 0 回/フレーム。起動直後だけ 18〜20 回、約 4.5ms | 原因ではない |
| `middle_truncate` | 20〜41 回/フレーム呼ばれるが、中の measure は 0 回、p50 0.0ms | 原因ではない |
| `PushLayer` (角丸クリップ) | 1〜7 回/フレーム、呼び出しは約 0.0ms、end_draw も約 1ms | 原因ではない |
| フォントフォールバック / 絵文字 | ASCII 画面 main_grid 約 15µs/回、日本語と絵文字の画面 約 150µs/回 | **原因** (§5.1 で詳細) |

### 4.2 場所ごとの draw (baseline、p50)

| 場所 | 画面が埋まった状態 (カード 2 枚) | ターミナル多め (カード 6 枚) | 日本語と絵文字 (カード 6 枚) |
|---|---|---|---|
| main_grid | 17〜20ms / 1,331 回 | 21〜23ms / 1,360 回 | 280〜300ms / 1,880 回 |
| preview_grid | 27ms / 1,375 回 | 86ms / 6,500 回 | 310〜365ms / 7,000 回 |
| sidebar | 1.2ms / 36 回 | 1.3ms / 40 回 | — |
| preview_chrome | 0.9ms / 6 回 | 1.5ms / 14 回 | — |
| header | 0.1ms / 4 回 | — | — |
| main_chrome | 0.1ms / 2 回 | — | — |

### 4.3 修正を一時的に入れたときの効き目 (p50、括弧内は p95)

- (a) プレビューの中身を描かない
- (b) 同じ色で連続する ASCII を 1 行ずつ 1 回の DrawText にまとめる
- (c) プレビュー欄を丸ごと描かない、サイドバーを畳む

| 構成 | 画面が埋まった状態: キー→画面 / draw | ターミナル多め: キー→画面 / draw | 日本語と絵文字: キー→画面 |
|---|---|---|---|
| baseline | 94〜101ms (105) / 47〜49ms | 220〜225ms (226〜229) / 111ms | 680〜1,240ms |
| (a) | 50ms (65〜76) / 21〜23ms | 62ms (101) / 28ms | 280〜333ms (485〜541) |
| (b) | 52〜58ms (71〜83) / 20〜26ms | 92〜94ms (92〜123) / 42〜46ms | 590〜666ms (効かない) |
| (c) | 47〜49ms (67〜96) / 18〜20ms | 50〜73ms (59〜106) / 25〜35ms | 297〜334ms (502〜591) |

- (b) は DrawText の回数が 1/20〜1/25 になったが、draw は 1/2〜1/2.5 にしかならなかった。長い文字列の 1 回が重くなるのと、絵文字のコストが残るため。
- 台数に関係なく効いたのは (a) と (c)。

### 4.4 空振りフレームの時系列 (アプリ内、228 キー)

- PTY への書き込みは、キーが `handle_key` に届いてから +16〜40µs。
- f1 は +0.1〜0.6ms に開始。要求元は key で、出力の取り込みなし。毎回まるごと 1 フレームを空振りしている。
- エコーが f1 の描画中に届くと、f1 が終わるまで待たされる。f2 (要求元は wake、取り込みあり) は f1 の直後に始まる。
- `frames_per_key`: 2 が 208 件、1 が 20 件。
- 例 (画面が埋まった状態): `write=+40us f1=[+290us..+44211us req=key fed=no] read=+2716us f2=[+44410us..+89467us req=wake fed=yes]` — エコーは 2.7ms で届いているのに、画面に出たのは 89ms。
- 例 (ターミナル多め): `write=+16us f1=[+229us..+106477us req=key fed=no] read=+1410us f2=[+106951us..+225945us req=wake fed=yes]`
- 要求元の内訳 (5 秒あたりの例): key 13、wake 14、blink 13、anim 0〜40 (サイドバーなどのアニメーション)。

---

## 5. 計測 3: 文字の種類とエコー遅延 (オフラインベンチ)

### 5.1 文字の種類ごとの DrawText コスト (130x35、メイングリッドのみ)

「自前」は Bizin Gothic 自身にグリフがあるもの (`IDWriteFont::HasCharacter` で確認)。

| 文字 | DrawText 回数/フレーム | 2〜20 フレーム目 p50 / p95 | 1 回あたり (カラーあり) | 1 回あたり (カラーなし) | 1 フレーム目 |
|---|---|---|---|---|---|
| ASCII (自前) | 4,550 | 45.0 / 54.9ms | 9.9µs | 11.3µs | 80.4ms |
| かな (自前) | 2,275 | 23.7 / 25.3ms | 10.4µs | 10.1µs | 27.6ms |
| 漢字 (自前) | 2,275 | 25.1 / 27.5ms | 11.0µs | 10.5µs | 28.1ms |
| 記号 ※←→§① (自前) | 4,550 | 55.5 / 62.7ms | 12.2µs | 12.1µs | — |
| ① (横 0.5 倍の変換あり) | — | — | 30.6µs | 41.9µs | — |
| 絵文字 😀📁🌿 (フォールバック) | 2,275 | 4,050 / 4,137ms | 約 1,780µs | 約 29µs | 4,191ms |
| ⚠ U+26A0 (フォールバック) | — | — | 約 2,495µs | 21.2µs | — |

- かなと漢字は ASCII と同じ約 10µs/回。日本語がまとめて重いわけではない。
- フォールバック自体のコストは約 3 倍 (約 30µs)。絵文字の重さのほぼ全部は**カラーフォント描画**から来ている (フォールバックだけの場合の約 60 倍)。
- DirectWrite 側のキャッシュは絵文字には効かない。2〜20 フレーム目も毎回約 1.8ms。
- アプリ内の値 (日本語と絵文字の混在で平均約 150µs) とも矛盾しない: 混在の画面は 11 文字に 1 個が絵文字なので 1.7ms ÷ 11 ≒ 150µs。

### 5.2 ConPTY のエコー到着時間 (各 200 キー、描画なし)

| 構成 | p50 | p95 | max | 15ms 以上 |
|---|---|---|---|---|
| cmd.exe | 0.1ms | 0.2ms | 8.1ms | 0 |
| pwsh -NoProfile、PSReadLine なし | 0.1ms | 0.2ms | 0.8ms | 0 |
| pwsh -NoProfile、PSReadLine 既定 | 0.5ms | 1.6ms | 47.4ms | 1 |
| + PredictionSource None | 0.4ms | 3.4ms | 8.5ms | 0 |
| + 色付けなし | 0.4ms | 1.9ms | 9.6ms | 0 |
| noriba と同じ起動 ($PROFILE + 統合スクリプト) | 0.5ms | 3.3ms | 9.7ms | 0 |
| + PredictionSource None | 0.4ms | 2.4ms | 10.4ms | 0 |
| + CPU を 1 スレッド回し続ける | 0.7ms | 4.1ms | 146ms | 1 |
| アイドルモード (キーの間は完全に sleep) | 0.4〜0.7ms | — | — | 0〜1 |

- キーの種類 (文字 / スペース / Backspace) による差はない。入力間隔が 30ms のときだけ p95 が 6〜9ms に上がる。
- **noriba の GUI の外では、15〜60ms の山は出ない** (p95 でも 10ms 未満)。

アプリ内のログを直前のキーからの間隔で再集計した結果 (190 キー):

| 直前のキーからの間隔 | 遅い山に入った割合 |
|---|---|
| 150ms 未満 | 22% (6/27) |
| 150〜300ms | 46% (32/70) |
| 300〜1000ms | 39% (17/44) |
| 1 秒以上 | 56% (27/48) |

f1 (空振りフレーム) の長さとは相関が見えない。

> **注:** 「noriba と同じ起動」の構成はユーザーの実際の `$PROFILE` を読み込んでいて hermetic ではない (`HistorySaveStyle SaveNothing` は設定済み)。spike 限定のベンチとして扱い、本番のテストに昇格させるときは temp の HOME / `-NoProfile` にする。

---

## 6. 未解決と調査中の項目

### 6.1 エコーが 15〜60ms 遅れる山 (fmv に依頼済み、2026-10-16)

**仮説:** 直前のキーから時間が空くほど遅い山に入りやすいので、電源管理を疑っている。i7-1355U は P コア + E コアの構成で、Windows 11 はウィンドウを持たないバックグラウンドの子プロセス (conhost / OpenConsole、pwsh) を EcoQoS / Power Throttling で省電力側に回すことがある。

依頼した調査:
- (a) キー送信後に届いたチャンクごとに、受信時刻とバイト列を記録する。遅い山の最初のチャンクが本当にエコーか、別の出力 (プロンプトの再描画、OSC、カーソル制御) かを確認する。
- (b) baseline / 電源モード「最適なパフォーマンス」/ 子プロセスの Power Throttling 無効化 (`SetProcessInformation(ProcessPowerThrottling)`) / 優先度を上げる、の各構成で、間隔別のエコー到着時間の分布を比べる。

### 6.2 その他

- Windows Terminal との比較は未実施。
- macOS (Metal / CoreText) 側は未計測。同じ構造 (1 セル 1 回の描画、カラー絵文字) の問題があるかは別途確認が必要。

---

## 7. 修正方針の候補 (洋一郎さんが検討中)

洋一郎さんの最初の候補:

- ① キー送信直後の空振りフレームをやめる
- ② 変化のないプレビューをキャッシュして描き直さない
- ③ 同じ属性の連続セルを 1 回の DrawText にまとめる
- ④ グリフアトラス

計測を踏まえた Claude の推奨順 (未決定):

1. **① 空振りフレームをやめる** — 修正が小さく、キー→画面がおよそ半分になる (画面が埋まった状態で 94ms → 約 50ms の見込み)。キー入力では描かず、エコーの wake で描く。一定時間エコーが来なければ描く保険が要る。`ValidateRect` が render 中の `InvalidateRect` を消す件と、blink-park の不変条件に注意。
2. **④ の第 1 段: カラー絵文字のキャッシュ** — 1 回だけビットマップに描いて、以後はそれを貼る。小さめの改修で最大の外れ値 (1 個 1.8〜2.5ms/フレーム) を消せる。
3. **② プレビューのキャッシュと更新の間引き** — カードごとに描いた結果を画像として持ち、そのターミナルに変化があったときだけ、間隔を空けて (例: 最大 10fps) 更新する。メインターミナルもカードに映るので、間引かないと 1 文字ごとにカードも描き直しになる。
4. **④ の完成形: すべての文字をアトラスで描く** — ASCII の約 10µs × 4,550 回 = 約 45ms を消す。③ (まとめ描き) は計測上、回数ほどは効かなかったので ④ に吸収する。

① と ② で ASCII の画面は 1 フレーム約 20ms まで下がる見込みだが、日本語と絵文字の画面は ④ なしでは約 300ms 残る。「どんな画面でも入力が軽い」を満たすには、キー入力 1 回あたりの描画コストを画面の内容から切り離す必要があり、最終的には変化した部分だけを描き直す設計も視野に入る。

---

## 8. ログとファイル (すべて AKICHI 上)

- アプリ内のログ: `C:\Users\yoichiro\AppData\Local\Temp\noriba-latency.log` (計測 1)、`noriba-latency-{baseline,a,b,c}.log` (計測 2)
- 文字の種類ベンチ: `C:\Users\yoichiro\AppData\Local\Temp\noriba-glyph-bench.txt`
- エコーベンチ: `noriba-echo-bench.txt` (hermetic な 5 構成)、`noriba-echo-bench-real.txt` (noriba と同じ起動の 4 構成)、`noriba-echo-bench-real-idle.txt` (同じ 4 構成をアイドルモードで)
- 起動スクリプト: AKICHI の scratchpad の `spike-run.ps1` (`-Name baseline|a|b|c`)
- spike 用の release ビルド: `target\spike-latency\release\noriba.exe`
