# ADR 0025: プロトコルは足すだけで育てる (IPC は `#[serde(default)]` のフィールドを足し、ミラーは末尾に variant を足して相手の `app_version` で出し分ける。版は上げず、必須を `Option` にしない)

**Status:** Accepted
**Date:** 2026-10-27
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code、Antigravity (#177 の設計書)
**Supersedes:** —

## Context

noriba には、版の違う相手と話すプロトコルが 3 つある。

- `noriba-cli` と GUI のローカル IPC (改行区切り JSON、`PROTOCOL_VERSION = 1`、[ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md))。GUI は知らない `v` を断る。
- `msg send` の 1 往復の `MessagePayload` (serde、`WIRE_VERSION = 1`)。
- リモート端末表示のミラー接続 (postcard、`MIRROR_VERSION = 1`、[ADR 0003](0003-gui-shows-remote-terminals.md))。

Windows と macOS の 2 台で同時に使うので、片方だけ新しい noriba になる状態は日常的に起きる。新しいオプションや状態を足すたびに、古い相手との接続を切らない足し方を決める必要があった。

最初の例は v0.5.7 の `sender_role` (`#[serde(default)]`、`WIRE_VERSION` は 1 のまま、[`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) §1.1、§3) で、ミラーでは v0.5.17 の `Input` ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)) が最初だった。#129 (2026-10-27) で、待ち種別を運ぶときにこのやり方を決定として書いた ([`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) D1 / D2)。

## Decision

**プロトコルは足すことだけで育てる。古い相手が知らないものを、古い相手に読ませない。**

- **JSON (IPC と `MessagePayload`)**: 新しいフィールドは `#[serde(default)]` で足す。serde は知らないフィールドを無視するので、古い受け手は新しい要求を、新しい受け手は古い要求を既定値で読める (v0.5.7 §1.1)。新しいフラグは真のときだけ書き出し、既定の要求は今までとバイト単位で同じにする (#318、[`2026-12-03-noriba-issue318-display-only-list-design.md`](../superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md) §5 の `skip_serializing_if`)。
- **ミラー (postcard)**: 既存の variant と型は変えず、新しい `MirrorFrame` の variant (`Input`、`TerminalsV2`、`Seen`) や `InputKey` の値は末尾に足す。新しいものは、相手の `Hello.app_version` が門 (`supports_input` >= 0.5.17、`supports_wait_kind` >= 0.5.25、`supports_seen` >= 0.5.31、`supports_scroll_input` >= 0.5.35) を通るときだけ送り、ほかの相手には今までのフレームを送る (#129 D1 / D2、#155 [`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) §4.2、[`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) §3.1)。古い variant のバイト列はテストで固定する。
- **版は上げない**: `PROTOCOL_VERSION`、`WIRE_VERSION`、`MIRROR_VERSION` は 1 のまま、`Hello` も変えない。門に使うのはアプリの版なので、門を足すブランチは最初のコミットで workspace の版を上げる (#129 D3、v0.5.17 D16)。
- **必須のフィールドを `Option` にしない**: 新しい意味は新しいフィールドで表す (#318 §3 案 A)。

## Alternatives considered

- **既存の variant にフィールドを足す**: postcard は自己記述でないので、旧版が誤って decode する (#129 §3、D1)。同じ理由で `Hello` に capability のフィールドも足さない (v0.5.17 設計書 [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) §2.1)。
- **新しいフレームを全員に送る**: 古い見る側 / 公開側は decode できないフレームで接続を切り、画面の共有まで止まる (#129 D2、#155 §4.2、v0.5.17 §2.1)。
- **`MIRROR_VERSION` を上げる**: 両側が `v == MIRROR_VERSION` を厳密に比べているので、上げると古い版との画面の共有まで切れる (v0.5.17 §2.1)。`PROTOCOL_VERSION` を上げないことは #318 が非ゴールに挙げたが、理由は書いていない (§2)。
- **必須のフィールドを `Option` にする** (#318 §3 案 B、行の `insert`): 古い noriba は `insert` のない行を解析できず、要求全体がエラーになる。`check_row` と既存のテストへの影響も広い。

## Consequences

- **良い点**: 片方のマシンだけ更新しても、メッセージも画面の共有も切れない。古い相手では新しい機能が出ないだけになる (例: 古い noriba で `list set --display-only` を使うと挿入ボタンが出る、#318 §5)。
- **門の関数が増える**: 比較は `version_at_least` 1 つにまとまっている (#129 §4.1 はビルダーに委ね、実装でまとめた)。数字だけを比べて pre-release は無視し、読めない版は「非対応」とする (v0.5.17 §2.1)。
- **例外: `WireStatus` の値**: #144 (2026-10-28、[`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) D10) で洋一郎さんが「古い noriba との互換は考えない (ドッグフーディング中)。`WireStatus` は自由に変えてよい」と決めた。`AgentWorking` (#144) と `AgentIdle` (#177、[`2026-11-06-noriba-issue177-agent-standby-motion-design.md`](../superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md) D7) は末尾に足したが、`app_version` での出し分けはせず、今のコード (`app/mirror_publish.rs`) も全員に送る。
- 同じ足し方の考えは、設定ファイルの TOML にもある ([ADR 0008](0008-per-kind-toml-additive-schema-background-save.md))。
- **ルール**: `.agents/rules/invariants.md` §13 の Sender Header Formatting、Remote Input、Wait Kinds on the Wire、Seen、Remote Scrollback。

## References

- 設計書 [`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) (§3、§4.1、D1-D3)
- 設計書 [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) (§2.1、D10、D16)
- 設計書 [`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) (§4.2)
- 設計書 [`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) (§3.1)
- 設計書 [`2026-11-06-noriba-issue177-agent-standby-motion-design.md`](../superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md) (D7)
- 設計書 [`2026-12-03-noriba-issue318-display-only-list-design.md`](../superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md) (§2、§3、§5)
- 設計書 [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) (§1.1、§3)
- 設計書 [`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) (D10)
- [ADR 0003](0003-gui-shows-remote-terminals.md)、[ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)、[ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)
