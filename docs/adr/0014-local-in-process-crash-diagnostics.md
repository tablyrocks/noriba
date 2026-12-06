# ADR 0014: クラッシュ診断はローカル・プロセス内 (JSON レポート + OS 標準のダンプ、スナップショットは opt-in、送信なし)

**Status:** Accepted
**Date:** 2026-09-24
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** —

## Context

v0.3.3 の panic hook は、`tracing` のログ、`MessageBoxW`、`process::exit(1)` の 3 つだけだった。ダイアログを閉じるとバックトレースも環境も直前の状態も残らない。さらに Rust の panic で捕まえられない Windows の SEH 例外 (アクセス違反、スタックオーバーフロー) では、ダイアログすら出ずに黙って終わっていた (設計書 [`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md))。

noriba は OSS として公開する予定で、ユーザーがクラッシュレポートを GitHub Issue に添付する使い方を想定している。PTY の出力やキー入力の履歴には、パスワードや API トークンが偶然入る危険が高い (§1.3)。

## Decision

**クラッシュ診断は、クラッシュしたプロセスの中で、ローカルのファイルに書くだけにする** (設計書 §1.2、§1.3、§11)。

- **レポート**: panic hook と SEH フィルタ (Windows) が、共通の書き手で `crash-{ISO8601}.json` を書く。中身はトリガー、システム環境、任意のスナップショットである。保存は件数で回す (既定 20 件)。
- **ダンプはプロセス内で best-effort (§1.2 A 案)**: Windows は自分自身に `MiniDumpWriteDump` を呼び、JSON と同じ名前の `.dmp` を並べて置く。失敗しても JSON は書く。
- **macOS (mac.5a §3、Q2)**: async-signal-safe な signal handler を足し、事前に組んだ JSON の断片から同じ形のレポートを書く。minidump に当たるものは作らず、OS の ReportCrash (`.ips`) に任せる。
- **スナップショットは opt-in (§1.3)**: `[crash_diagnostics] include_pty_output` / `include_action_history` は既定で false。無効のときは関連するメモリも確保しない。
- **送信しない (§11)**: Sentry などの外部サービスへは送らない。クラッシュの処理の中でネットワーク I/O もしない。
- **前回のクラッシュ**: 起動時刻を `last_launch.txt` に書き、次の起動でそれより新しいレポートを探して知らせる (§1.2)。
- 診断の途中で何かが失敗しても、v0.3.3 と同じ終わり方を守り、警告ログだけ出して続ける。書けないのは許すが、書こうとして固まるのは許さない (§1.1 の 10)。

## Alternatives considered

- **プロセス外のヘルパーでダンプを書く (Crashpad / Chromium 型)**: 追加のバイナリや IPC が要らず実装が最小なので、プロセス内を選んだ。将来に上げる余地は残した (§1.2、§11 の 5)。今も Backlog の候補である (Issue #22)。
- **前回のクラッシュを PID の生死や開始 / 終了の印のファイルで調べる**: PID は複数インスタンスに対応していない noriba には過剰で、印のペアは正常終了のときの消すタイミングが複雑になる (§1.2)。
- **レポートを zip にまとめる / ダンプを base64 で JSON に埋める**: zip は WinDbg ですぐ開けず、base64 はダンプが約 4 倍に大きくなる (§1.2)。圧縮しないことは、レポートをそのまま GitHub Issue にドラッグできるようにするためでもある (§11 の 11)。
- **スナップショットを既定で有効にする**: 秘密が入る危険が高いので既定は無効にした。診断の力は落ちるが、ローカルで有効にして再現できる (§1.3)。
- **外部のクラッシュ報告サービスに送る**: ローカルで完結させる。需要があれば opt-in のテレメトリとして別に考える (§11 の 1)。
- **macOS で minidump に当たるものを自作する**: OS の `.ips` に任せた (mac.5a Q2)。それ以上の理由は記録していない。

## Consequences

- **良い点**: panic でも SEH 例外でも signal でも、手元にレポートが残る。秘密が入りうる中身は、ユーザーが選んだときだけ入る。
- **プロセス内ダンプの危険が残る**: v0.4.12 で、DbgHelp を並行して呼ぶとテストが固まることがわかり、`DBGHELP_LOCK` で直列にした。それでも、自分をダンプするとほかのスレッドが止まり、そのスレッドが持つロック (loader / heap) でデッドロックしうる。これはプロセス内でダンプする以上避けられない (`docs/history.md` の v0.4.12)。プロセス外のヘルパーは Issue #22 (Open) として Backlog にある。
- **1 クラッシュに 1 レポート**: mac.5a で `CRASH_IN_PROGRESS` を足し、panic のあとの abort などで二重に書かないようにした (mac.5a §3-1)。#23 (v0.12.0) で、`CRASH_ONCE` の中にいるスレッドで SEH 例外が起きたときは再入せずに終わるようにした (`IN_CRASH_ONCE`)。
- **知らせ方が変わった**: 前回のクラッシュは、最初はアプリ内の `StartupCrash` トーストで知らせていた。#213 (v0.5.38) でトーストを廃止し、OS の通知に置き換えた ([ADR 0020](0020-os-notifications-no-in-app-toasts.md))。
- 今の不変条件は `.agents/rules/invariants.md` の §15 Crash Reporting & Handlers にある。

## References

- 設計書 [`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md) (§1.1-§1.3、§11、§12)
- mac.5a 設計書 [`2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](../superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md) (§1.1 Q2、§3)
- #23 の設計書 [`2026-12-02-noriba-issue23-seh-crash-once-reentry-design.md`](../superpowers/specs/2026-12-02-noriba-issue23-seh-crash-once-reentry-design.md)
- #213 の設計書 [`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) (§5.4)
- `docs/history.md` の v0.4.12 (DbgHelp のデッドロック修正)、Issue #22
