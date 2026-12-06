# ADR 0022: メッセージングは passcode から Argon2id で作ったマスター鍵で守る (HMAC の相互チャレンジ、HKDF のセッション鍵、ChaCha20-Poly1305、CLI には passcode を渡さない)

**Status:** Accepted (一部を [ADR 0026](0026-passcode-in-os-credential-store.md) が狭めた)
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (v0.5.4 設計書のドラフト、spike)、Claude Code (v0.5.4 の Gate 2 レビュー)
**Supersedes:** 議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §5.2 / §5.5 の `project_hash` = 鍵 = `HMAC-SHA256(ProjectName, Passcode)` (鍵の導出の部分だけ。v0.5.4 の Gate 2 C1 で替えた) (一部)

## Context

メッセージングは LAN の上の P2P で動く ([ADR 0021](0021-messaging-p2p-inside-gui.md))。同じ LAN の第三者によるポートスキャン、なりすまし、盗み聞きから守り、違うプロジェクトのターミナル同士が混ざらないようにする必要があった (議論メモ §3.2 R1 / R2、§5.5)。届いた文字は受け手のターミナルにキー入力として入るので、認証を抜けられると任意のコマンドを打ち込まれる。

一方で、中央のサーバーや証明書の配布は持ちたくなかった。共有するのは「同じプロジェクト名と同じ passcode」だけにしたかった (v0.5.4 設計書 §1.2 の 1)。

## Decision

**プロジェクトの passcode だけを秘密にし、そこから作った鍵で相互認証と暗号化を行う。passcode はネットワークにも `noriba-cli` の引数にも出さない** (議論メモ §5.5、v0.5.4 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §3.2 / §3.3)。

- **マスター鍵 (§3.2 の 1、2026-10-12 改訂)**: `MasterKey = Argon2id(passcode, salt = "noriba-master-key/v1/" || ProjectName, m = 64 MiB, t = 3, p = 1)`。作れるのは `MasterKey::derive(project_name, passcode)` だけで、引数の取り違えを型で防ぐ。`Debug` は伏字、drop でゼロ化する。
- **放送する値 (§3.2 の 1)**: mDNS の TXT `project` はマスター鍵から一方向に作る `hex(HMAC-SHA256(MasterKey, "noriba-project-hash/v1"))`。
- **相互認証 (§3.2 の 2)**: サーバーとクライアントが 32 バイトの乱数を出し合い、`HMAC(MasterKey, nonce || "CLIENT" / "SERVER")` を定数時間で確かめ合う。合わなければすぐ切る。
- **セッション鍵と暗号化 (§3.2 の 3、§3.3)**: `(MasterKey, ServerNonce, ClientNonce)` から HKDF-SHA256 で 32 バイトの鍵を作り、すべてのフレームを ChaCha20-Poly1305 で暗号化する。
- **CLI には渡さない (議論メモ §5.5 の 6)**: passcode はプロジェクトの属性として GUI のプロジェクトのダイアログで入れ、GUI が持つ。`noriba-cli` は passcode を受け取らない。

## Alternatives considered

- **公開鍵 / 証明書**: ハッシュの計算だけで 1.5 往復で済み、公開鍵の計算も証明書の検証も要らない形を選んだ (議論メモ §5.5 の 2「超軽量・低遅延」)。
- **同じ HMAC の値をハッシュと鍵の両方に使う** (議論メモ §5.5 の当初の形 `HMAC-SHA256(ProjectName, Passcode)`。実装は passcode を鍵にした HMAC、v0.5.4 §3.2): Gate 2 のレビューで、放送している TXT の値がそのままマスター鍵になり、TXT を hex デコードしただけの鍵でハンドシェイクを通って文字を配達できることを、レビュアーの PoC が示した (C1、`docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md`)。
- **ストレッチの無い HMAC 一発の鍵導出**: 放送するハッシュがオフライン総当たりの手がかりになり、短い passcode が GPU の速さで破られる (同レビュー C1 の残存リスク)。レビューは Argon2id か PBKDF2 を勧めた。PBKDF2 でなく Argon2id にした理由は記録されていない。
- **`--passcode` 引数**: プロセスの一覧、シェルの履歴、エージェントのログに平文で残る (CWE-214、議論メモ §5.5 の 6)。
- **認証の後は平文で送る**: 同じ LAN での盗み聞き (ソースコードや指示の漏れ) を防ぐため、暗号化する (議論メモ §5.5 の 3)。

## Consequences

- **良い点**: 設定はプロジェクト名と passcode だけで、passcode はネットワークに 1 バイトも出ない。接続ごとに新しい乱数を使うので、過去の通信を送り直しても通らない。
- **残る危険 (§3.2 の 1)**: 放送するハッシュと盗み聞きした `(ServerNonce, ClientProof)` は、passcode のオフライン総当たりに使える。Argon2id で 1 回を重くしたが、短い passcode は危ない。8 文字以上のランダムな passcode を勧めるだけで、最低の長さは強制していない (roadmap §5.3 に先送り)。導出はホストを作るときの 1 回で、リリースビルドで約 100 ms。
- **先送りしたもの** (`docs/history.md` v0.5.4): channel binding、passcode の文字列のゼロ化 (#332 でも非ゴールのまま)。
- **TXT は認証されていない**: `id` / `role` / `host` / `desc` は誰でも名乗れるので、使う前に制御文字を除き長さを切る。ロール宛ての送信は要求したロールをペイロードに入れ、受け手が join したロールと照らす (Gate 2 の再レビュー)。送信者ヘッダーも送り手の自己申告として扱う (v0.5.7)。
- **同じ鍵の上に載ったもの**: v0.5.15 のミラー接続は同じハンドシェイクを別のラベル (`MIRROR-CLIENT` / `MIRROR-SERVER`) で使い、セッション鍵から方向ごとの鍵を HKDF で作ってカウンタの nonce を使う ([ADR 0003](0003-gui-shows-remote-terminals.md))。
- **passcode の置き場所は後で替えた**: v0.5.4 は `workspace.toml` に平文で保存した (§5.1)。#332 (v0.13.0) で OS の資格情報ストアに移した ([ADR 0026](0026-passcode-in-os-credential-store.md))。鍵の導出とプロトコルは変えていない。
- **ルール**: `.agents/rules/invariants.md` §13 の Master Key & Passcode Security、Mirror Protocol & Transport、Passcode Store。

## References

- 議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§3.2、§5.2、§5.5)
- 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2、§3.1-§3.3、§5.1)
- Gate 2 レビュー記録 `docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md` (C1)
- spike [`2026-10-11-terminal-messaging-spike-findings.md`](../superpowers/spikes/2026-10-11-terminal-messaging-spike-findings.md)
- 設計書 [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md)
- `docs/history.md` の v0.5.4、v0.5.15、v0.13.0
