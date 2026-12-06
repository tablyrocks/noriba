# Architecture Decision Records (ADR)

noriba の構造や約束事を決めた理由の記録。1 本に 1 つの決定を書き、決めたときの文脈、却下した代案、その後どうなったかを残す。
詳しい設計は `docs/superpowers/specs/` の設計書にあり、ADR はそこへのリンクと「なぜこうしたか」だけを持つ。

0005〜0034 は 2026-12-06 に Issue #349 で、それまでの設計書から後で記録した (`Recorded` 行がある)。見送った候補と理由は [`candidates.md`](candidates.md) に残してある。

## ADR が要るとき

次のどれかに当たり、**しかも実際に検討して却下した代案がある**決定は ADR にする。

- クレート / スレッド / プロセスをまたぐ構造
- 依存、OS API、同梱物、ツールチェーンの採否
- 後から変えにくいワイヤプロトコル、保存形式、セキュリティモデル
- プロジェクト全体のルールやプロセス
- 前の決定 (ADR や設計書) を覆す、または狭めるもの

1 つの機能の中の実装の選び方や、代案のない決定は設計書に書けば足りる。迷ったら設計書の段階で `noriba-spec` の確認項目に従う。

## 書き方

- 番号は 4 桁の連番、ファイル名は `NNNN-<英語の短い kebab-case>.md`。
- 日本語で、短い文で 30〜60 行ほど。ヘッダーは次の形で、節は Context / Decision / Alternatives considered / Consequences / References。

```
# ADR NNNN: <決定を 1 文で>

**Status:** Accepted
**Date:** YYYY-MM-DD (決めた日。元の設計書の日付)
**Deciders:** 洋一郎
**Consulted:** <実際に関わったエージェント>
**Supersedes:** <覆す / 狭める前の決定と §、なければ —>
```

- 却下した代案には、退けた理由と出典の § を書く。理由が記録されていなければ「記録されていない」と書き、推測で埋めない。
- 後の決定が古い ADR を変えたら、新しい ADR の `Supersedes` に書き、古い ADR の Status を `Accepted (一部を ADR NNNN が狭めた)` か `Superseded by ADR NNNN` にして、末尾に「その後の変更」の節を足す。古い ADR の本文は書き換えない。
- 設計書は相対リンク (`../superpowers/specs/<file>`) で引く。

## 一覧

| ADR | 決定 | Date | Status |
|---|---|---|---|
| [0001](0001-ui-framework-not-adopted.md) | UI フレームワークを採用せず、単一 Direct2D レンダリング + 自作ウィジェット層で進める | 2026-09-11 | Accepted (一部を [ADR 0009](0009-macos-native-objc2-metal-coretext.md) / 0010 / 0011 / 0016 / 0018 が狭めた。下の「その後の変更」を参照) |
| [0002](0002-msrv-pin-removed-toolchain-file-adopted.md) | MSRV 宣言を廃止し、`rust-toolchain.toml` によるツールチェーン固定へ移行する | 2026-09-11 | Accepted (2026-12-06 に「その後の変更」を追記) |
| [0003](0003-gui-shows-remote-terminals.md) | GUI が別マシンの端末を表示する (メッセージングの「GUI は読み取り専用ステータスのみ」を広げる) | 2026-10-20 | Accepted (2026-12-06 に「その後の変更」を追記) |
| [0004](0004-gui-sends-replies-to-remote-terminals.md) | GUI が別マシンの端末へ返事を送る (v0.5.15 の「読み取り専用」を広げる。ただし GUI からだけ) | 2026-10-22 | Accepted (2026-12-06 に「その後の変更」を追記) |
| [0005](0005-single-process-no-session-daemon.md) | 1 プロセス: 端末は GUI と生死を共にし、セッションのデーモン (noribasvc) は作らない | 2026-09-05 | Accepted |
| [0006](0006-own-vt-engine-single-buffer-cluster-width.md) | VT エンジンは自作 (`VecDeque<Row>` 1 本 + live viewport、幅は自前の書記素クラスタ幅) | 2026-09-30 | Accepted |
| [0007](0007-render-on-demand-on-ui-thread.md) | 描画は UI スレッドで、要求があったときだけ行う (描画スレッドを持たない) | 2026-09-11 | Accepted |
| [0008](0008-per-kind-toml-additive-schema-background-save.md) | 保存は種類ごとに TOML 1 つ + 各自の schema_version、足すだけで育て、裏のスレッドで原子的に書く | 2026-09-15 | Accepted |
| [0009](0009-macos-native-objc2-metal-coretext.md) | macOS は objc2 で AppKit を直接使い、Metal + CoreText で描く (winit / wgpu は使わない。Apple Silicon + macOS 14 以上) | 2026-09-25 | Accepted |
| [0010](0010-shared-os-neutral-core-thin-platform-layer.md) | OS に依存しない共通のコアと薄い OS 層に分ける (`Canvas` トレイト、共通の `App` + `InputRouter`) | 2026-09-26 (描画、mac.1b。`App` と入力の共通化は 2026-09-28 の mac.3 Rev.2) | Accepted |
| [0011](0011-modals-are-separate-os-windows.md) | モーダルは別の OS ウィンドウにする (Windows は owned window、macOS は sheet)。作るのは `&mut App` の外で、遅らせて行う | 2026-10-02 | Accepted |
| [0012](0012-bundle-modern-conpty-host.md) | 新しい ConPTY ホスト (conpty.dll + OpenConsole.exe) を同梱し、フルパスで読み込む | 2026-10-26 | Accepted |
| [0013](0013-shell-integration-via-startup-files.md) | bash / zsh のシェル統合は、ディスクに書いた起動ファイルで読み込み、PTY に打ち込まない | 2026-09-23 | Accepted |
| [0014](0014-local-in-process-crash-diagnostics.md) | クラッシュ診断はローカル・プロセス内 (JSON レポート + OS 標準のダンプ、スナップショットは opt-in、送信なし) | 2026-09-24 | Accepted |
| [0015](0015-macos-distribution-adhoc-signed-bundle.md) | macOS の配布は `cargo xtask bundle` で作る `.app` にする (既定は ad-hoc 署名 + Hardened Runtime、Sandbox なし、entitlements なし。Developer ID と公証は v1.0 まで延ばす) | 2026-10-06 | Accepted |
| [0016](0016-viewer-shares-one-os-webview.md) | ファイルビューアは OS の WebView を 1 つ共有して表示し、中身は純 Rust の `noriba-viewer` と同梱の JS で作る (ネットワークなし、strict CSP、生の HTML なし) | 2026-10-04 | Accepted |
| [0017](0017-noriba-cli-drives-gui-over-local-ipc.md) | 別の console バイナリ `noriba-cli` が、インスタンスごと・同じユーザー限定のローカル IPC で GUI を動かす (改行区切り JSON v1、1 接続 1 往復) | 2026-10-06 | Accepted |
| [0018](0018-in-app-browser-separate-subsystem.md) | 内蔵ブラウザは document viewer とは別のサブシステムにする (信頼の境界 = コードの境界) | 2026-11-13 | Accepted |
| [0019](0019-links-deny-by-default.md) | リンクは既定で拒否する (noriba の外へ出るものは確認する、他のファイルは許可リストだけ、何も実行しない、クリックはアプリに渡さない、リモート端末にはリンクなし) | 2026-10-23 | Accepted (一部を #169 の設計が狭めた) |
| [0020](0020-os-notifications-no-in-app-toasts.md) | 窓の外への知らせは OS ネイティブの通知にし (判定は OS 非依存の planner 1 つ)、アプリ内トーストは廃止して窓の中の知らせはヘッダーに出す | 2026-10-09 (トーストの廃止は 2026-11-12) | Accepted |
| [0021](0021-messaging-p2p-inside-gui.md) | メッセージングは各 GUI プロセスの中で P2P (mDNS / DNS-SD + TCP) で動き、`noriba-cli` は薄い IPC クライアントで、ローカルとリモートは同じ経路を通る | 2026-10-11 | Accepted |
| [0022](0022-messaging-security-model.md) | メッセージングは passcode から Argon2id で作ったマスター鍵で守る (HMAC の相互チャレンジ、HKDF のセッション鍵、ChaCha20-Poly1305、CLI には passcode を渡さない) | 2026-10-11 | Accepted (一部を [ADR 0026](0026-passcode-in-os-credential-store.md) が狭めた) |
| [0023](0023-messages-arrive-as-keyboard-input.md) | メッセージはキーボード入力として届く (bracketed paste 1 回)。Enter と送信者ヘッダーは受け手だけが決め、配信は受け手の端末ごとのキューが持つ | 2026-10-11 | Accepted |
| [0024](0024-mdns-without-probe-per-daemon-host.md) | mDNS は probe なしで、デーモンごとの `noriba-<hex8>.local.` で登録する (mdns-sd は fork せず、browse スレッドから 5 分ごとと復帰後に問い合わせ直す) | 2026-11-19 | Accepted |
| [0025](0025-protocols-grow-additively.md) | プロトコルは足すだけで育てる (IPC は `#[serde(default)]` のフィールドを足し、ミラーは末尾に variant を足して相手の `app_version` で出し分ける。版は上げず、必須を `Option` にしない) | 2026-10-27 | Accepted |
| [0026](0026-passcode-in-os-credential-store.md) | プロジェクトの passcode は OS の資格情報ストアに置き、専用のワーカーから OS の API を直接呼ぶ (平文への逃げ道も、起動時の掃除もなし) | 2026-12-04 | Accepted |
| [0027](0027-osc7501-single-source-of-agent-status.md) | OSC 7501 (Program Status Protocol) を一度送ったセッションでは、エージェントの状態はそれだけで決める (タイトル / ベルからの推測を止める) | 2026-10-24 | Accepted |
| [0028](0028-agent-profiles-added-then-withdrawn.md) | エージェントプロファイルは入れて (v0.5.22) 外した (v0.5.24): 作業ディレクトリは起動ごとに決めるもので、プロファイルには持たない | 2026-10-27 (#119 の追加の決定は 2026-10-26) | Accepted |
| [0029](0029-source-files-about-1000-lines.md) | ソースファイルは約 1,000 行までに保つ (v0.4.5 の上限を、#77 で追いかける目安に緩めた) | 2026-09-21 | Accepted (v0.4.5 の「例外なく 1,000 行未満」は、2026-09-30 から目安として運用) |
| [0030](0030-manifest-driven-local-qa-dual-gate.md) | QA はマニフェストで駆動し、両 OS の手元で `cargo xtask qa` を回す (OS 層は本物の OS に合成イベントを送ってプロセス内で試し、リリースは Dual-Gate) | 2026-09-30 | Accepted (2026-10-05 に手動 QA をゲートから外した) |
| [0031](0031-github-issues-tracking-roadmap-frozen.md) | 予定の作業は GitHub Issues とプロジェクトのボードで追い、ロードマップは凍結し、長期の構想は `docs/vision.md` に置く | 2026-10-18 | Accepted |
| [0032](0032-agent-neutral-rules-and-skills.md) | ルールとスキルはエージェントに依存しない場所に置く (ルールの正本は `.agents/rules/`、開発用スキルの正本は `.agents/skills/`。`CLAUDE.md` / `AGENTS.md` は入口、`.claude/skills/` / `.codex/skills/` はリンクだけ) | 2026-10-26 | Accepted |
| [0033](0033-sdd-on-visible-noriba-tabs.md) | SDD は見える noriba のタブで、メッセージバス越しに回す (タブは controller が持って閉じ、モデルは毎回指定し、マージは人に任せる) | 2026-11-09 | Accepted |
| [0034](0034-bugfix-autopilot-narrow-exception.md) | 無人の bug-fix autopilot を、人の承認ゲートに対するただ 1 つの狭い例外にする (他の OS の peer による確認と、3 つの CLI からの起動を含む) | 2026-12-01 | Accepted (#304 と #309 で広げた。本文に記す) |
