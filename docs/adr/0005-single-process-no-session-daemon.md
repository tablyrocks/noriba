# ADR 0005: 1 プロセス: 端末は GUI と生死を共にし、セッションのデーモン (noribasvc) は作らない

**Status:** Accepted
**Date:** 2026-09-05
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** 最初の設計書 [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) の §1 / §5.1-§5.5 / §6.1-§6.3 / §9.3 にある GUI + `noribasvc` の 2 プロセス構成 (2026-09-06 の改訂で、同じ設計書の §3.3「v0.1 に含めない」に移した)

## Context

最初の設計書は、GUI (`noriba.exe`) とセッションを持つデーモン (`noribasvc.exe`) を分ける構成で書かれていた。デーモンが PTY・VT パース・ワークスペースを持ち、GUI は Named Pipe 越しにつなぐビューになる (§5.1 / §5.4)。IPC は MessagePack で、出力は grid diff として push する (§5.5 / §6.2 / §6.3)。切断時の再接続と再 spawn の流れまで決めていた (§9.3)。

2026-09-04 の brainstorming で、洋一郎さんは「GUI が閉じたら全セッションを終了して構わない」と決めた。tmux ほど強いセッションの独立性は狙わず、GUI のクラッシュ耐性も諦める (§4)。デーモンの寿命も GUI に合わせ、最後の GUI が切断したら 3 秒の猶予のあと自分で終わる形にした (§5.2)。それでもデーモンを残したのは、複数ウィンドウ、別マシンとの連携、テストのしやすさのためだった (この理由はセッションログにだけ残っている)。

2026-09-06、v0.1 のゴールを「単一セッションを他のモダンターミナル並みに仕上げる」に絞り直したとき、デーモン分離は v0.1 から外され、「v1.0 手前で必要性を再評価」になった (§3.3、§11 の表)。外した理由は、この再スコープ以上のことが書かれていない。UI リセット ([`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §9) は「本リセット後の設計だと必要性がさらに薄まる」と書いたが、なぜ薄まるのかは書いていない。

## Decision

**noriba は 1 プロセスで動く。PTY、VT パース、画面バッファ、描画、状態はすべて `noriba` の中にあり、シェルは `noriba` の子として動く。セッションを持つデーモンは作らない。**

- GUI を閉じる、または GUI が落ちると、全部の端末が終わる。GUI のクラッシュ耐性は諦める (§4、§9.3 の「GUI 追従ライフサイクル」)。
- 再起動のあとの「復元」は、`workspace.toml` の `TerminalSpec` (shell、name、cwd など) からシェルを新しく起動し直すことを指す ([P4 persist](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.1)。スクロールバックや動いていたプロセスは戻らない (設計書 §6.4)。
- 1 プロセスにメインウィンドウは 1 つ。2 つ目の起動は、すでに動いている窓を前に出して終わる ([v0.4.21](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1 / §1.2)。

後から増えた次のものは、どれもセッションを持つ常駐プロセスではない。

- **`noriba-cli`**: 別のコンソール用バイナリ。GUI が開いているローカル IPC (Named Pipe / unix socket、今のユーザーだけ) に、1 接続につき 1 往復の要求を送るクライアントで、端末は持たない。GUI が動いていなければ何もできない。
- **端末間メッセージング**: `MessagingHost` のワーカーと mDNS (`mdns-sd` の `ServiceDaemon`) は GUI プロセスの中のスレッドで、名前に daemon が付いてもセッションのデーモンではない。別マシンの peer はそのマシンの noriba で、[ADR 0003](0003-gui-shows-remote-terminals.md) のリモート表示も相手の noriba が動いている間だけ成り立つ。
- **`noriba-passcode-store`**: OS の資格情報ストアを呼ぶ、GUI の中のワーカースレッド (#332)。
- **同梱の `OpenConsole.exe`** (#124): ConPTY が端末ごとに起動するコンソールホスト。noriba が擬似コンソールを閉じると一緒に終わり、セッションを noriba より長く生かすものではない。

## Alternatives considered

- **tmux 型の独立セッション** (GUI を閉じても落ちてもシェルが残り、あとで attach する): 洋一郎さんが「GUI が閉じたら全セッション終了でよい」と判断し、却下した。実装の単純さと体験のわかりやすさを優先した、意識的な妥協である (設計書 §4)。これに合わせて detach / attach も MVP から外した。
- **`noribasvc` + Named Pipe + grid diff** (設計書 §5.1-§5.5 / §6.3 / §9.3): 寿命は GUI に合わせつつ、複数の GUI の接続、VT パースの一元化、将来のネットワーク越しの attach を狙った。詳細設計まであったが、2026-09-06 に v0.1 から外して v1.0 手前の再評価に回し、それ以後も作っていない。理由は上の Context に書いた範囲でしか記録されていない。
- **ハイブリッド** (普段は 1 プロセスで、`--detach` のときだけバックエンドに切り離す): 2026-09-04 の brainstorming で 3 つ目の案として出たが、選ばれなかった。選ばなかった理由は記録されていない (セッションログのみ)。

## Consequences

- **良い点**: IPC の層、プロトコルの版管理、再接続と再 spawn の処理が要らない。キー入力は同じプロセスから PTY に直接書くので、間に IPC が挟まらない。
- **失うもの**: GUI のクラッシュや強制終了で、全部のシェルと実行中のコマンドが失われる。対策は「失うものを減らす」方向で取っている: `workspace.toml` の 500 ms debounce 保存 ([ADR 0008](0008-per-kind-toml-additive-schema-background-save.md))、ローカルのクラッシュ診断 ([ADR 0014](0014-local-in-process-crash-diagnostics.md))。
- 設計書 §5.4 の「真実の情報源は `noribasvc`、GUI はステートレスなビュー」は採らず、状態は GUI の `AppState` に置く (UI リセット §5.1)。§5.3 にあった `noriba-daemon` / `noriba-ipc` / `noriba-core` クレートは作られず、今の構成は 9 クレート (`.agents/rules/architecture.md`)。`noriba-cli` は `noriba-gui` の 2 つ目のバイナリになった。
- デーモンを残す理由だった 3 点は、別の形になった。別マシンとの連携は GUI 同士の P2P (v0.5.4 のメッセージング、[ADR 0003](0003-gui-shows-remote-terminals.md) / 0004 のミラー接続) で実現した。複数ウィンドウは対象外のまま (v0.4.21 §1.2)。テストは `AppState` を直接たたく形で書いている。
- 再評価の項目は今も残っている: [`docs/vision.md`](../vision.md) の v1.0.0「常駐サービス (`noribasvc` / LaunchAgent) の再評価」、ロードマップ v2 §4 の v1.0.0、macOS 対応設計の §6 (LaunchAgent は初期リリースの対象外)。セッションの常駐プロセスを作るときは、この ADR を覆す判断として扱う。

## References

- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §1 / §3.3 / §4 / §5.1-§5.5 / §6.1-§6.4 / §9.3 / §11
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §5.1 / §9
- [`2026-09-15-noriba-ui-reset-p4-persist-design.md`](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.1
- [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §4 (v1.0.0)
- [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §6
- [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1 / §1.2
- [`docs/vision.md`](../vision.md) v1.0.0
