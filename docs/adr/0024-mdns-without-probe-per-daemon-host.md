# ADR 0024: mDNS は probe なしで、デーモンごとの `noriba-<hex8>.local.` で登録する (mdns-sd は fork せず、browse スレッドから 5 分ごとと復帰後に問い合わせ直す)

**Status:** Accepted
**Date:** 2026-11-19
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** —

## Context

別の PC で `msg join` している端末が、`msg list` にもリモート端末の表示にも出てこないことがあった。見られる側の noriba を長く起動していて、Mac が Wi-Fi のときに起き、見られる側で join し直すと直った (Issue #237)。

2026-11-19 に Mac の Wi-Fi を切って戻す操作で毎回再現し、mdns-sd 0.21.5 のソースから原因を突き止めた ([`2026-11-19-noriba-issue237-mdns-keep-name-design.md`](../superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md) §1.2)。

- インターフェースが戻ると、mdns-sd は新しいレコードについて probe をやり直す。自分が送ったパケット (マルチキャストのループバックやアクセスポイントのエコーで戻ったもの) を無視せず、新しいアドレスを含まない直前の自分のアナウンスを衝突とみなし、ホスト名とインスタンス名を改名する (`(2)`、`-6931` …)。
- 見る側では古い名前の SRV が 120 秒で切れて消える。新しい名前を知る機会は browse の再問い合わせだけで、その間隔は倍々に伸びて最大 3600 秒になる。noriba は browse をデーモンごとに 1 回しか出していなかった。

改名が「消える」引き金で、再問い合わせの間隔が「戻らない」時間の長さを決めていた。

## Decision

**端末は probe なしで、デーモンごとに乱数で作る SRV のホスト名 `noriba-<16 進 8 文字>.local.` で登録する。mdns-sd には手を入れず、browse スレッド自身が 5 分ごとと、スリープ復帰を見つけたときに browse を出し直す** (設計書 §3.1 案 A2、§3.2 案 B1、§3.3 案 C1、§5)。

- **登録** (§5.1): `ServiceInfo::set_requires_probe(false)`。SRV のホスト名は `DiscoveryService` が作るときに決める `host_label` で、同じデーモンの端末はすべて同じ名前を使う。表示用の TXT `host` はこれまでどおり OS のホスト名。インスタンス名には端末の UUID が入るので、probe なしでもぶつからない (§3.1)。
- **再問い合わせ** (§5.2): browse スレッドが `REQUERY_EVERY` (5 分) ごと、または 1 周の間に壁時計が `CLOCK_JUMP` (30 秒) 以上進んだら、`daemon.browse` を出し直して受信口を差し替える。`stop_browse` は呼ばず、browse はデーモンごとに 1 つのまま ([ADR 0003](0003-gui-shows-remote-terminals.md) の常時 browse の前提を守る)。UI スレッドは関わらない。
- 変更は `crates/noriba-messaging/src/discovery.rs` に閉じ、Windows と macOS で同じコードを使う (§5、§5.5)。

## Alternatives considered

- **OS のホスト名のまま probe だけ切る** (§3.1 案 A1): 改名は止まるが、同じ名前の PC や OS 自身の Bonjour とぶつかっても誰も気づかない。
- **マルチキャストのループバックや IPv6 を切る** (§3.1 案 A3): アクセスポイントのエコーで自分のパケットは戻ってくるので止まらない。IPv6 を切ると IPv6 の発見ができなくなる。
- **mdns-sd を fork する** (§3.2 案 B2、§2 非ゴール): 上限 3600 秒を縮め、自分のパケットを無視させれば問い合わせは最小になるが、fork を持ち続けて上流に追いつく作業が続く。
- **`ServiceDaemon` を定期的に作り直す** (§3.2 案 B3): キャッシュが消えて全員が一瞬見えなくなり、登録のやり直しも要る。
- **OS の wake 通知を使う** (§3.3 案 C2、Windows の `PBT_APMRESUMEAUTOMATIC`、macOS の `NSWorkspaceDidWakeNotification`): 正確だが、OS ごとのコードと UI → host → browse スレッドへの伝達経路が増える。Windows のモダンスタンバイでは通知が来ない場合もある。
- **CLI の手動更新 (`msg list --refresh`) や表示時の問い合わせ** (§2 非ゴール): 保険としては 5 分ごとと復帰時の出し直しで足りるので外した。

## Consequences

- **良い点**: Wi-Fi の再接続、スリープ復帰、アドレスの変化で名前が変わらず、join 済みの相手を見失わない。取りこぼしても最長 5 分で見つかる。
- **問い合わせが増える**: 出し直すたびに mdns-sd の間隔が 1 秒からやり直すので、5 分あたり約 9 回になる。数台の LAN では問題にならない量とした (§3.2)。
- **時計の手動変更でも出し直す**: 問い合わせが 1 回増えるだけで害はない (§3.3)。
- **安全性は変わらない**: probe はもともと悪意のある相手を防ぐ仕組みではなく、偽のレコードは今までどおり流せる (#41 / #67)。SRV に OS のホスト名を載せる場所が 1 つ減る (§4)。
- **実装中のレビューで固めた点** (§5.2): 差し替えた古い受信口は新しい受信口に `SearchStarted` が届くまで毎周 `try_recv` で空にしてから捨てる (`ServiceRemoved` を落とさず、デーモンも止めない)。出し直しの失敗でスレッドを終えるのは `Error::DaemonShutdown` のときだけ。
- **同じリリースの関連修正**: 同じ相手が新しい接続先 (TXT `host` が変わり、インスタンスとポートは同じ) で再び見つかったとき、古い接続の終わりが生きている相手を消していた不具合を直した (#249、`docs/history.md` の v0.7.1)。
- 古い noriba とも互換: 相手は SRV のホスト名を A / AAAA で引くだけで、名前の形に依存しない (§5.1)。
- **ルール**: `.agents/rules/invariants.md` §13 Discovery Registration & Browsing。

## References

- 設計書 [`2026-11-19-noriba-issue237-mdns-keep-name-design.md`](../superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md) (§1.2、§2、§3.1-§3.3、§4、§5)
- 設計書 [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) (D17: 常時 browse と `stop_browse` を呼ばない理由)
- [ADR 0003](0003-gui-shows-remote-terminals.md)、[ADR 0021](0021-messaging-p2p-inside-gui.md)
- `docs/history.md` の v0.7.1 (#237、#249)
