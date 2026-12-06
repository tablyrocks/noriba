# ADR 0021: メッセージングは各 GUI プロセスの中で P2P (mDNS / DNS-SD + TCP) で動き、`noriba-cli` は薄い IPC クライアントで、ローカルとリモートは同じ経路を通る

**Status:** Accepted
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (v0.5.4 設計書のドラフト、spike)、Claude Code (v0.5.4 の Gate 2 レビュー)
**Supersedes:** —

## Context

洋一郎さんは Windows と macOS の実機を並べて開発している。片方のマシンのエージェントからもう片方のターミナルに仕事を頼む手段が欲しかった (議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §1.2)。先行事例は、クラウドに集める形 (Warp) か、1 つのベンダーの CLI の中で閉じる形 (Claude Code Agent Teams など) で、手元の 2 台を直接つなぐものではなかった (§2)。

同じマシンの中のターミナル同士と、LAN の向こうのターミナルとで、作りを分けるかどうかを決める必要があった。また、ネットワークを持つのを誰にするか (GUI、デーモン、CLI) も決める必要があった。

## Decision

**メッセージングは各 noriba GUI プロセスの中で動く P2P のネットワークサービスとし、`noriba-cli` は既存のローカル IPC で GUI に頼むだけの薄いクライアントにする。同じマシンの相手も別のマシンの相手も、同じ mDNS の登録・発見と TCP の経路で扱う** (議論メモ §3.1 / §5.1 / §5.3 / §5.4、v0.5.4 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §1.2 / §2)。

- **プリミティブ (§3.1)**: エージェント向けの RPC は作らない。届いた文字は受け手のターミナルにキー入力として入る。届け方は [ADR 0023](0023-messages-arrive-as-keyboard-input.md)。
- **発見 (§5.1)**: mDNS / DNS-SD の `_noriba._tcp.local.`。join したターミナル 1 つを 1 つのサービスインスタンスとして登録する。TCP のポートは OS に選ばせる (Port 0)。名前の付け方は [ADR 0024](0024-mdns-without-probe-per-daemon-host.md)。
- **同じ経路 (§5.3)**: ローカル専用の道や分岐を持たない。Wi-Fi が無いときは「ネットワーク機能は使えない」とし、ローカルへの逃げ道は作らない。
- **持ち主 (§5.4)**: mDNS の登録と browse、TCP の待ち受けと送信、PTY への入力は GUI プロセスが持つ。`noriba-cli` は mDNS も TCP も持たず、[ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md) の IPC で頼んで終わる。
- **範囲**: 同じプロジェクト名と passcode を持つターミナルだけが相手になる (§3.2 R1 / R2)。守り方は [ADR 0022](0022-messaging-security-model.md)。

## Alternatives considered

- **エージェント専用の RPC プロトコル**: エージェントが動いていないシェルやスクリプトでも動くことを土台にするため、採らなかった (議論メモ §3.1)。
- **PC ごと・プロジェクトごとに 1 つのサービスを登録する**: ターミナルごとに登録すれば、見つけたサービスがそのまま宛先になり、中継や問い合わせの層が要らない (§5.1)。
- **デーモン、または CLI がネットワークを持つ**: GUI が持てばデーモンが要らず軽い。WSL2 の中のエージェントも同じローカル IPC で使える (§5.4)。
- **ローカル専用の経路 (オフライン時のフォールバックを含む)**: コードを二重に持たないため (§5.3)。
- **固定ポート**: Port 0 なら衝突が起きない (§5.1)。
- **クラウドに集める形**: 手元の 2 台を P2P でつなぐという向きと違う (§2 の Warp の評価)。

## Consequences

- **良い点**: サーバーも IP の設定も無しに、同じ LAN の 2 台がつながる (v0.5.4 の spike で Windows ⇔ macOS の双方向を確認)。エージェントは相手がローカルかリモートかを気にせず、同じ `noriba-cli msg send` を使う。
- **実装で変わった点**: TCP の待ち受けは議論メモ §5.5 の「プロセスに 1 つ」ではなく、プロジェクトごとの `MessagingHost` に 1 つになった (v0.5.4 §2.1、`messaging/host.rs`)。同じマシンの相手には loopback から試すが、それも同じ TCP とハンドシェイクを通る (`candidate_addrs`、`docs/history.md` v0.5.4)。インスタンス名と TXT の中身も v0.5.4 §3.1 で変わった ([ADR 0024](0024-mdns-without-probe-per-daemon-host.md))。
- **沈黙は守れていない**: 「受信できるターミナルが 0 個なら mDNS を送らない」(議論メモ §5.5 の 5) は v0.5.4 では先送りした。v0.5.15 からは、passcode のあるプロジェクトのホストを起動時に作り、止めない browse を続ける (`docs/history.md` v0.5.15、#74)。
- **GUI の上に載ったもの**: 別マシンの端末の表示 ([ADR 0003](0003-gui-shows-remote-terminals.md)) と返事 ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)) は、同じポートの別種の接続として載った。プロトコルの育て方は [ADR 0025](0025-protocols-grow-additively.md)。
- **join は GUI が持つ状態**: #65 (v0.5.35) で join を `TerminalSpec.messaging` として `workspace.toml` に保存し、ホストを作るときに入れ直すようにした (設計書 [`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md) D1-D5)。
- **P2P の発見は古いレコードを持つ**: 生きていないピアのレコードが残る。#40 (v0.12.0) で、ロール宛ての送信が届かなかったら、同じ発見の期限まで試していないレコードを待ち直すようにした (設計書 [`2026-12-02-noriba-issue40-role-send-stale-peer-design.md`](../superpowers/specs/2026-12-02-noriba-issue40-role-send-stale-peer-design.md))。
- **ルール**: `.agents/rules/invariants.md` §13 (MessagingHost Lifecycle、UI Thread Non-Blocking、Candidate Address Delivery、Join Persistence)。

## References

- 議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§2、§3.1、§5.1、§5.3、§5.4)
- 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2、§2、§3.1)
- spike [`2026-10-11-terminal-messaging-spike-findings.md`](../superpowers/spikes/2026-10-11-terminal-messaging-spike-findings.md)
- 設計書 [`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md)
- 設計書 [`2026-12-02-noriba-issue40-role-send-stale-peer-design.md`](../superpowers/specs/2026-12-02-noriba-issue40-role-send-stale-peer-design.md)
- `docs/history.md` の v0.5.4、v0.5.15、v0.12.0
