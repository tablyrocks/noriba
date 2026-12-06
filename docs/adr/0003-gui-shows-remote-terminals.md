# ADR 0003: GUI が別マシンの端末を表示する (メッセージングの「GUI は読み取り専用ステータスのみ」を広げる)

**Status:** Accepted (2026-12-06 に「その後の変更」を追記)
**Date:** 2026-10-20
**Deciders:** 洋一郎
**Consulted:** Claude Code (brainstorming、コード調査、fact check / builder check の subagent)
**Supersedes:** 端末間メッセージングの議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §6.1 の「GUI の役割は『読み取り専用ステータス表示』のみ」(GUI の表示範囲についての部分だけ)

## Context

v0.5.4 の端末間メッセージングは、議論メモ §6.1 の **CLI-First / GUI レス**の方針で作った。操作 (join / leave / role / auto-enter) はすべて `noriba-cli` で行い、GUI は自分の端末の参加状態を小さなバッジ (`⚡ role` / `⏸️ role`) で示すだけにとどめた。

2026-10-20 の時点で、洋一郎さんは Windows から mac の Claude Code に `noriba-cli msg send` で仕事を頼めるようになった。ところが mac の端末が「止まっていないか、許可を求めて入力待ちになっていないか」を知るには mac の前まで歩いて行き、**画面を読んでから** Windows に戻って指示を送り直していた。状態 1 ビットでは足りず、画面の中身を自分の目で読む必要がある (Issue #87、設計書 [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) §0、D1 / D2)。

この用途は「GUI はステータスを小さく出すだけ」の範囲に収まらない。別マシンの端末の画面・入力待ち・通知を、手元の GUI に端末として並べる必要がある。

## Decision

**GUI が、同じプロジェクト (同じ passcode) で `msg join` した別マシンの端末を、ローカルの端末と同じ列 (サイドバー、PreviewCarousel、メイン領域) に読み取り専用で表示する** (設計書 D19)。

- 表示するのは画面 (今映っている行だけ、スクロールバックは運ばない)、状態 (実行中 / 待機 / 終了、入力待ち)、相手の OS アイコン (🍎 / 🪟 / 🐧) と接続切れ (🔌)。リモートの入力待ちは手元の OS 通知にも出す。
- **操作系は引き続き CLI だけ**: join / leave / role / auto-enter / `--no-screen` は `noriba-cli` で行う。GUI にトグルや設定フォームは足さない。リモート端末へのキー入力・ペースト・ドロップは捨てる (指示は今までどおり `msg send` で送る)。
- 公開は join と同時に始まる (D7)。画面を見せたくない端末は `msg join --no-screen` で状態だけを流す。

## Consequences

- **良い点**: Windows と mac を行き来せずに、片方のマシンだけで開発を完結できる。入力待ちに気づくのが通知の時点まで早まる。
- **見られる範囲が広がる** (設計書 R1): passcode を持つ人は、join 済み端末に「書く」だけでなく「読む」こともできる。`--no-screen`、`skills/noriba-messaging/SKILL.md`、`msg status` の `Screen:` / `Viewers:` で見えることを明示する。流すのは認証済みのミラー接続だけで、mDNS の TXT には載せない。
- **messaging の土台が変わる**: 発見は host ごとの止めない browse と `PeerTable` に一本化し、`msg list` / `send` もそこから答える (D17)。ミラーは同じ TCP ポートに来る別種の長生きする接続 (別ラベル、方向別の鍵とカウンタ nonce、専用の上限 8) で、既存の 1 往復の `msg send` 経路は変えない (D13 / D14)。
- **状態モデルの境界**: リモート端末は `AppState.remote` (`RemoteHub`、Session を持たない) に置き、id は手元で振る (D18 / D21)。`workspace.toml` には何も書かない。「端末 = Session を持つ `TerminalSpec`」という既存の前提は崩さない。
- 議論メモ §6.1 の「GUI 実装の複雑度を下げる」という狙いは、操作系を CLI に残すことで引き続き守る。広げたのは「表示」だけである。

## その後の変更 (2026-12-06 追記、Issue #349)

表示を GUI に広げた決定そのものは変わっていない。次の 5 点で中身が動いた。

- **待ちの種類を運ぶ (v0.5.25、#129)**: ミラーに末尾の variant `TerminalsV2` を足し、OSC 7501 の待ちの種類を運ぶ。相手の `app_version` が 0.5.25 以上のときだけ送り、古い相手には今までの `Terminals` を送る (設計書 [`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) D1 / D2)。この育て方は [ADR 0025](0025-protocols-grow-additively.md) にまとめた。
- **眺めたら向こうの待ちも消す (v0.5.31、#155)**: 設計書 D10 は「手元で眺めても相手側の入力待ちは消さない」だった。#155 で、手元で見たら `Seen` を送り、公開側が手元と同じ規則で待ちを消すように変えた。Permission / Question / Auth の待ちは、見ただけでは今も消さない ([`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) G3 と非ゴール)。`Seen` も GUI からだけ送る。
- **join を保存し、再起動後も公開を続ける (v0.5.35、#65)**: join の設定 (`share_screen` を含む) を `workspace.toml` に保存し、起動時に入り直す ([`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md))。「公開は join と同時に始まる」(D7) は、保存した join から入り直したときにも当てはまる。
- **スクロールバックを遡れる (v0.5.35、#174)**: スクロールバックは今も運ばない。代わりに見る側がメイン領域から PgUp / PgDn、Shift+PgUp / PgDn、ホイールを送り、公開側が自分のスクロールバックを動かして見えている行を流す ([`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) D2 / D9)。「リモート端末へのキー入力は捨てる」の例外はこの 4 つだけである (`.agents/rules/invariants.md` §13 RemoteHub & Input Isolation)。
- **相手が別の宛先で見つかっても忘れない (v0.7.1、#249)**: 同じ相手に新しい宛先で繋がり直したとき、古い接続が終わっても画面を消さず、Stale にもしない (`docs/history.md` の v0.7.1)。mDNS の名前の決め方は [ADR 0024](0024-mdns-without-probe-per-daemon-host.md)。
