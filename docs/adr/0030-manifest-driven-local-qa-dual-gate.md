# ADR 0030: QA はマニフェストで駆動し、両 OS の手元で `cargo xtask qa` を回す (OS 層は本物の OS に合成イベントを送ってプロセス内で試し、リリースは Dual-Gate)

**Status:** Accepted (2026-10-05 に手動 QA をゲートから外した)
**Date:** 2026-09-30
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** 手書きの手動 QA 文書 (`docs/manual-qa-*.md`) を各リリースの証跡にする運用

## Context

v0.4.15 までは、リリースごとに手動 QA の文書を書き、Mac と Windows の 2 台で確かめていた。項目は v0.4.15 で 35、mac.4 で 50 超、mac.5a で 47 + 17 に増え、2 台の往復がつらく、量のせいで見落としが増えていた (設計書 [`2026-09-30-noriba-v0.4.16-qa-automation-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md) §1 の背景)。CI はなく、ゲートはすべて手で回していた (§2)。

その前の mac.1b (2026-09-26) では、描画を `Canvas` trait の裏に移す大きな置き換えを、許容差 0 のピクセルスナップショット比較で守った (設計書 [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) D2)。目視では 1px のずれや色の微差を見落とすためである。

## Decision

**QA の項目は機能領域ごとのマニフェスト (`docs/qa/<area>.toml`) に書き、両 OS の手元で `cargo xtask qa` を回す (v0.4.16 §1.1 Q2 / Q4-Q6)。リリースは Gate 1 と Gate 2 を通す (2026-10-05 の決定)**。

- **マニフェスト**: 各行を自動テストの名前に紐づける。ランナーは、テスト名が実在し pass したかを確かめ、「行はあるのにテストがない / 落ちた / 名前が消えた」を機械的に見つける。手動の回帰は `when-touched` と、1 OS 5 項目までの `always` に絞る (Q9)。
- **ランナー**: Rust の `cargo xtask qa` 1 本で両 OS を回す (案 A)。テスト実行ファイルを 1 つずつ実行し、タイムアウトとクラッシュを切り分ける (§1.3)。各 OS の `results.json` を `docs/qa/results/` にコミットし、git で 2 台の結果を合わせる (`qa merge`)。
- **pixel**: 許容差 0 の比較 (mac.1b D2) をランナーのゲートに入れる。ベースラインは repo の外 (`<data_local_dir>/noriba-qa/baselines/`) に置き、`qa bless` で更新する (Q7、§3.5)。
- **OS 層はプロセス内で本物の OS に試す** (Lv2.5、Q3): Windows は本物の `wnd_proc` を持つ非表示ウィンドウに同じスレッドから `SendMessageW` を送る ([v0.4.17](../superpowers/specs/2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md) Q3)。macOS は `harness = false` のメインスレッド専用バイナリで本物の `NSApplication` / `NSWindow` / `TerminalView` を作り、合成した `NSEvent` をセレクタに渡す ([v0.4.18](../superpowers/specs/2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md) Q2)。差し替えるのはライブな OS 状態と、本物の表示 (MessageBox、アラート、Explorer など) だけで、本物の表示は小さな `manual` 行に分ける (v0.4.17 Q2、v0.4.18 Q3)。
- **Dual-Gate (2026-10-05 の決定)**: Gate 1 = 両 OS で `qa run --record <ver>` が exit 0、`qa merge <ver>` / `qa status <ver>` も exit 0 (同じコードの記録が両方そろい、全ゲートが pass)。Gate 2 = ブランチ全体のレビュー (`docs/history.md` の「Release gates」、`.agents/rules/process.md` の Dual-Gate Release Process)。

## Alternatives considered

- **OS 全体への `SendInput` / `CGEventPost` + 画面キャプチャの E2E (Lv3)**: 上乗せの削減は 5〜10 ポイントほどなのに、TCC 権限が ad-hoc 署名の作り直しで外れうる、本物のマウスとキーボードを乗っ取る、IME に食われる、スクリーンショットが 1px ぶれる、クリップボードをユーザーと共有する、といった不安定さがある (v0.4.16 §1.2、§5)。v0.4.17 / v0.4.18 でもフォーカスを奪い flaky として採らなかった。
- **PowerShell + zsh のスクリプト** (案 B): 同じロジックを 2 本書くことになり、TOML の解析もつらい (v0.4.16 §1.2)。
- **cargo-nextest + JUnit** (案 C): 外部ツールの導入が要り、`harness = false` のバイナリを nextest のプロトコルに合わせる手間がある (v0.4.16 §1.2)。
- **CI (GitHub Actions)**: 洋一郎さんの決定は「手元の 2 台でスクリプト化」(Q2)。CI を入れない理由は記録していない。後から足せるよう、`qa run` は対話入力なしで完結させる (§5)。
- **pixel のベースラインを repo に置く**: フォントのフォールバックと GPU のアンチエイリアスがマシンごとに違う (v0.4.16 §5)。
- **偽の OS に対する純粋関数 `translate()`**: Windows の `translate(msg, wp, lp, &mut dyn Win32Ops)` (v0.4.17 §1.2 ②) も、macOS の純粋関数中心の案 (v0.4.16 §4.2 の当初案、v0.4.18 §1.2 ②) も、OS の振る舞いを偽物が決めるので配線の勘違いを拾えない。Windows では `wnd_proc` の大きなリファクタにもなる。
- **`libtest-mimic`**: 1 スレッドで本当にメインスレッドで動くか、`--logfile` の形式が xtask の解析と合うかの確認が要り、推移依存も増える。150〜200 行の自前の実行器にした (v0.4.18 Q6、§1.2)。
- **手動 QA をゲートにする**: v0.4.16 では Gate 3 として `qa status` が手動チェックの全 OK を求めていた。2026-10-05 に外した。利用者が 1 人なら日々のドッグフーディングでほとんどの問題が見つかり (v0.4.22 の Esc / Alt の後退はそれで見つかった)、v0.4.10 の手動 QA は壊れた Alt キーを PASS と記録していたため (`docs/history.md` の「Release gates」)。

## Consequences

- **良い点**: 1 コマンドで両 OS の回帰が回り、過去の機能の回帰も毎回自動で見る。v0.13.0 の Gate 1 は Windows 5,049、macOS 4,921 テスト (`.agents/rules/process.md`)。マニフェストは 29 個 (`docs/qa/*.toml`)。
- **手動の行は残る**: `manual` の行は「自動化が覆わない範囲の一覧」として残し、確かめたいときだけ `--with-manual` で見る。手動チェックリストは既定では書かない。普段の使い方で通らない経路 (クラッシュのダイアログ、最小化、別のモニタ、別の IME) は手動に回さず自動テストを足す。他の利用者が出てきたら見直す (`docs/history.md` の「Release gates」)。
- **2 台がそろわないとリリースできない**: Gate 1 は両 OS の記録を同じコードで求める。CI がないので、両方の手元で回す必要がある (`.github/` は今もない)。
- **pixel は許容差 0 のまま**: 今の `pixel_snapshots.rs` も差のあるピクセルが 1 つでもあれば失敗する。見た目を意図して変えたら、目視のあと各マシンで `qa bless` する。ベースラインは repo の外なので、機能 PR の bless がリリースに残ることがある。
- **ルール**: `.agents/rules/process.md` の Manifest-Driven QA、Dual-Gate Release Process。手順はスキル `noriba-qa-manifest` / `noriba-release-gate`。

## References

- 設計書 [`2026-09-30-noriba-v0.4.16-qa-automation-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.16-qa-automation-design.md) (§1.1-§1.4、§2、§3.5、§4、§5)
- 設計書 [`2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md`](../superpowers/specs/2026-10-01-noriba-v0.4.17-windows-event-synthesis-design.md) (§1.1、§1.2)
- 設計書 [`2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md`](../superpowers/specs/2026-10-01-noriba-v0.4.18-macos-event-synthesis-design.md) (§1.1、§1.2、§5)
- 設計書 [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) (D2)
- `docs/history.md` の v0.4.16、「Release gates (2026-10-05 decision, moved here from CLAUDE.md on 2026-10-13)」
