# ADR 0020: 窓の外への知らせは OS ネイティブの通知にし (判定は OS 非依存の planner 1 つ)、アプリ内トーストは廃止して窓の中の知らせはヘッダーに出す

**Status:** Accepted
**Date:** 2026-10-09 (トーストの廃止は 2026-11-12)
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code、Antigravity (#213)
**Supersedes:** v0.4.2 の設計書 [`2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`](../superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md) §1.2 の非ゴール「Windows の通知領域 (Action Center) への OS ネイティブのトーストは送らない (noriba の窓の中の Direct2D のオーバーレイだけ)」と、同じ設計書の §3.1 / §3.3 で作ったアプリ内トースト。あとから同じ仕組みに乗せた v0.4.6 の完了トースト ([`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) §1.3)、v0.4.8 の前回クラッシュのトースト ([`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md) §1.1 の 6)、v0.5.19 のリンクを拒否したときのトースト ([`2026-10-23-noriba-issue3-clickable-links-design.md`](../superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md) §5.2 / §6.1) も覆す

## Context

v0.5.1 までの noriba が気付かせる手段は、窓の中のアプリ内トースト (シェルの異常終了、長いコマンドの完了) とタスクバーの点滅 / Dock のバウンスだけだった。エージェントが OSC 9 / 777 / 99 で送る通知の本文も、解析はしていたがどこにも出していなかった (議論メモ [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../superpowers/specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §1)。

v0.5.2 で洋一郎さんが困っていたのは 3 つ: 入力待ちに気付けない、エージェントの本文を読みたい、通知のクリックでそのターミナルに移りたい (議論メモ §2 Q1、設計書 [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](../superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md) §0、D1)。

v0.5.2 のあとも、アプリ内トーストは 4 つの用途で残った。#213 の設計書が挙げた問題は 3 つある: 右下に積まれるカードがターミナルの出力やスクロールバーを隠す。完了のトーストは noriba が他の窓の後ろにあると見えず、知らせの役目を果たさない。`toast.rs` だけで約 850 行あり、独立したオーバーレイの走査とディスパッチを保守し続ける必要がある ([`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) §1)。

## Decision

**窓の外に知らせるものは OS ネイティブの通知に一本化する。何を・いつ出すかは OS に依存しない planner 1 つが決める。窓の中の知らせはヘッダーに出し、浮かぶトーストは作らない** (v0.5.2 設計書 D4 / D10、#213 の設計書 §2 / §3)。

- **方式 (D4)**: Windows は WinRT の `ToastNotificationManager` と HKCU の AUMID `rocks.tably.noriba`、macOS は `UNUserNotificationCenter`。
- **判定 (D10、§3)**: `os_notify::OsNotifyPlanner` だけが出す・置き換える・消すを決める。OS 層は「出す・消す・クリックされた」を中継するだけにする。
- **Windows (§4.1)**: AUMID は起動のたびに書く。登録がないと通知はエラーなしで捨てられ、登録の有無も判定できないため (spike)。プロセスには AUMID を付けず、通知のために COM も初期化しない。
- **macOS (§5.1)**: バンドル ID があるときだけ `UNUserNotificationCenter` に触る。バンドルの外では abort するため (spike)。`cargo run` では Dock のバウンスだけになる。
- **消すのは自分のインスタンスの分だけ (D7、§4.2 / §5.3)**: Windows は `noriba-<instance key>` のグループ、macOS は自分の identifier だけを消す。同じ AUMID / バンドル ID の別の noriba の通知を消さないため。
- **設定 (D3)**: OS 通知のオン / オフ (既定オン) と「本文を隠す」を置く。タスクバーの点滅 / Dock のバウンスは残す。
- **トーストの廃止 (#213 §2 / §5)**: 長いコマンドの完了と前回クラッシュの検出は OS 通知に移す。死んだシェルはヘッダーの `[ Reconnect ]` / `[ Close ]` に、リンクを拒否した知らせはヘッダーのラベルに 4 秒出す形にする。`WidgetNode::ToastOverlay` などのトーストの仕組みは全部消す。

## Alternatives considered

- **汎用クレート (`notify-rust` など、案 B)**: 退けた。macOS では非推奨の `NSUserNotification` を使い、送り主を Terminal.app に見せるので、クリックで noriba に戻れない (Q1 の 3 を満たせない)。Windows も既定では PowerShell の AUMID で出る。テスト用の差し込みも難しい (議論メモ §4)。
- **Windows はトレイアイコンのバルーン (`Shell_NotifyIcon`、案 C)**: 退けた。タスクトレイに noriba のアイコンが常に出る。見た目が古く、通知の一覧にきれいに残らない (議論メモ §4)。
- **プロセスに AUMID を付ける**: 議論メモの案 A は `SetCurrentProcessExplicitAppUserModelID` を含んでいたが、設計書で外した。タスクバーのピン留めとグループ化の ID が変わるため。spike で不要とも分かった (設計書 §0、§4.1)。
- **macOS で `removeAllDeliveredNotifications` を使う**: 退けた。同じバンドル ID の別の noriba の通知も消える (設計書 §5.3)。
- **トーストを残し、OS 通知にも同じものを流す (#213 Approach 1)**: 退けた。コードは減らずに処理が二重になり、出力も隠れたまま。2 つの通知の経路を保守することになる (#213 §3)。
- **画面の下端に 1 行のスナックバーを新しく作る (#213 Approach 3)**: 退けた。オーバーレイの層は残り、窓が隠れていると見えない (#213 §3)。

## Consequences

- **良い点**: noriba が背面にあっても、裏のターミナルでも、待ちと完了に気付ける。クリックでそのターミナルに戻れる。浮かぶカードが出力を隠さなくなり、トーストの描画層とその保守がなくなった。
- **範囲が広がった**: v0.5.2 は入力待ちだけを対象にし、長いコマンドの完了は対象外だった (D1)。#213 (v0.5.38) で完了と前回クラッシュも planner が扱うようになった。OS はターミナルごとに 1 件なので、完了は待ちの通知を置き換え、新しい本文が来ないかぎり待ちは出し直さない (#213 §5.1、全体レビュー M3)。リモート端末の入力待ちも同じ planner で手元に知らせる ([ADR 0003](0003-gui-shows-remote-terminals.md))。
- **前提が OS に縛られる**: Windows は起動のたびにレジストリを書く。macOS は `.app` のときだけ動き、許可を一度拒否されると同じバンドル ID ではもう聞けない (設計書 §0、§12)。
- **#144 のトレイ / メニューバーの表示は通知の経路ではない**: 消えずに残る状況表示で、新しい通知は足さない (#144 の設計書 D1)。案 C を退けた理由の「トレイに常にアイコンが出る」は、#144 でトレイのアイコンを置いたので今は当てはまらない。それでもバルーンは使っていない。
- 今の不変条件は `.agents/rules/invariants.md` の §11 Notifications and OS Notifications にある。

## References

- 議論メモ [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../superpowers/specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) (§1、§2、§4、§8)
- 設計書 [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](../superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md) (§0、§1 D1 / D3 / D4 / D7 / D10、§3、§4、§5)
- spike [`2026-10-09-os-notifications-windows-spike.md`](../superpowers/spikes/2026-10-09-os-notifications-windows-spike.md)、[`2026-10-09-os-notifications-macos-spike.md`](../superpowers/spikes/2026-10-09-os-notifications-macos-spike.md)
- #213 の設計書 [`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) (§1、§2、§3、§5)
- #144 の設計書 [`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) (D1)
- v0.4.2 の設計書 [`2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`](../superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md) (§1.2、§3.1、§3.3)
- [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md) (OS 非依存のコア + 薄い OS 層)、[ADR 0014](0014-local-in-process-crash-diagnostics.md) (前回クラッシュの知らせ方)、[ADR 0019](0019-links-deny-by-default.md) (リンクを拒否したときの知らせ)
