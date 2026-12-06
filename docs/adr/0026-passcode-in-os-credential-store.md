# ADR 0026: プロジェクトの passcode は OS の資格情報ストアに置き、専用のワーカーから OS の API を直接呼ぶ (平文への逃げ道も、起動時の掃除もなし)

**Status:** Accepted
**Date:** 2026-12-04
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code (設計書、keychain の調査 spike)
**Supersedes:** [ADR 0022](0022-messaging-security-model.md) のうち passcode の保存の部分 (v0.5.4 設計書 §5.1 の `workspace.toml` に平文で置く形) (一部)

## Context

プロジェクトの passcode はメッセージングの鍵の元である ([ADR 0022](0022-messaging-security-model.md))。v0.5.4 からは `workspace.toml` に平文で書いていた。そのファイルをバックアップしたり、別の PC にコピーしたり、画面共有で開いたりすると、passcode もいっしょに漏れる (設計書 [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §1)。

このあと作るメモのパネル (#333) は、メモをこの passcode から作った鍵で暗号化する。passcode が平文のファイルの横にあると、暗号化の意味がなくなる。#332 は #333 / #334 の前提である (§1)。

調査 (spike [`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md)) で、macOS の keychain は読むたびに許可のダイアログを出しうること、人が答えるまで読み取りが止まることが分かった (§2 ゴール 3 / 4)。

## Decision

**passcode を Windows では資格情報マネージャーに、macOS ではログインキーチェーンに置き、`workspace.toml` には書かない。金庫の呼び出しは OS の API を直接、専用のワーカーから行う** (設計書 §2 / §3 / §5)。

- **形 (§5.1)**: Windows はプロジェクトごとに 1 エントリ `noriba/passcode/<uuid>` (`CRED_TYPE_GENERIC`、`CRED_PERSIST_LOCAL_MACHINE`)。macOS は全プロジェクトで 1 項目 (service `noriba` / account `project-passcodes`) に、版付きの JSON の表を入れる。名前に入れるのは UUID だけで、プロジェクト名は入れない (§4 の 6)。
- **OS の API を直接 (§3 案 1)**: Windows は `CredWriteW` / `CredReadW` / `CredDeleteW`、macOS は `objc2-security` の `SecItem*`。
- **UI スレッドの外 (§5.5)**: 金庫の呼び出しはすべて `noriba-passcode-store` スレッド 1 本で順に行い、結果は `WakeFn` を経て Phase A の `sync_passcode_store` が受け取る。
- **移行 (§5.6 / §5.7)**: 起動時に、toml に平文の残るプロジェクトを金庫へ移す。移せなかったものは平文のまま残して OS の通知で知らせ、次の起動でやり直す。
- **平文に戻らない (§2 ゴール 5、§4 の 2)**: 読み取りが拒否・失敗したら、そのプロジェクトのメッセージングを止めて理由を伝える (`Unreadable`)。平文に戻る経路は「移行が失敗したので toml に残す」だけ。
- **起動時の掃除はしない (§5.6 の 5、2026-12-05 決定)**: 金庫から消すのは、passcode を空にしたときとプロジェクトを削除したときだけ。

## Alternatives considered

- **`keyring` クレート**: macOS で 1 項目にまとめるには自前の工夫が要り、依存が増えて `windows` / `security-framework` の版がずれる心配があり、拒否 (-128) と未登録 (-25300) の区別がクレートのエラー型に丸められる (§3 案 2)。
- **金庫には鍵だけ、passcode の表は暗号化ファイル**: 結局は金庫から鍵を取り出すので守りの強さは同じで、ファイルと金庫の 2 つを揃える分だけ壊れ方が増える (§3 案 3)。
- **macOS でプロジェクトごとに項目を分ける**: 1 項目にまとめれば、ダイアログが起動 1 回につき 1 回で済む (§2 ゴール 3、§3 の表)。
- **macOS のデータ保護キーチェーン**: entitlement が要り (調査 M5: -34018)、`xtask bundle` は entitlement を付けない決まり (`invariants.md` §15) (§2 非ゴール)。
- **開発用に金庫を飛ばす平文の抜け道**: 平文の経路を残さないため。ad-hoc 署名の開発ビルドで再ビルドごとにダイアログが出ることは受け入れ、Apple Development 証明書を勧める (§2 非ゴール、§5.9 案 c)。
- **起動時に、どのプロジェクトのものでもないエントリを消す**: `workspace.toml` が読めず真っさらで起動したときや、古いバックアップを戻したときに、ほかのプロジェクトの passcode を全部消してしまう (§5.6 の 5)。

## Consequences

- **良い点**: `workspace.toml` のコピーや共有で passcode が漏れない。#333 のメモの暗号化の前提ができた。
- **守れる範囲 (§2 非ゴール)**: 同じユーザーの別のプロセスからは守らない。Windows の資格情報マネージャーは同じユーザーのどのプロセスからも読め、macOS も「常に許可」したアプリからは読める。メモリ上の passcode は今までどおり `String` で、ゼロ化しない。
- **toml の印 (§5.2)**: 金庫に入ったプロジェクトは `passcode_in_store = true` だけを書く。古い noriba で開くと passcode が見えず、そのプロジェクトのメッセージングは止まる。
- **新しい応答 (§5.3。`terminal open --role` への適用と「どちらでも再試行しない」は `docs/history.md` v0.13.0)**: `noriba-cli msg` と `terminal open --role` は「金庫から読み込み中」「金庫から読めない」の 2 つの文言を返し、CLI はどちらでも再試行しない。
- **macOS の 1 項目の扱い (§5.4)**: 読めていない表には書かず、書く前に読み直す。知らない版の表は上書きしない。
- **実装と Gate で足したもの** (`docs/history.md` v0.13.0): 書き込みの途中・失敗の状態 (計画 D1: `Pending` / `SessionOnly`)、書き込みの結果 (`Saved` / `Removed`) はそのプロジェクトの最新の seq のときだけ適用、macOS の起動時の移行は Deny 1 回で止めて金庫を呼ばない。
- **残った課題**: Windows で 1 エントリが読めないと起動時の読み込み全体が失敗する (#340)。リリース版の Developer ID 署名と公証 (#338)。
- **ルール**: `.agents/rules/invariants.md` §13 の Passcode Store。テストは `FakeStore` だけを使う (§6)。

## References

- 設計書 [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) (§1-§5)
- spike [`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md) (W1、M1-M10)
- 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§5.1)
- Gate 2 レビュー記録 `docs/superpowers/reviews/2026-12-05-v0.13.0-review.md`
- `docs/history.md` の v0.13.0
