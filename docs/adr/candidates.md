# ADR 候補リスト (Issue #349)

> **このファイルの位置づけ (2026-12-06)**: Issue #349 で ADR 0005〜0034 を書いたときの候補の一覧。書いた ADR の一覧は [`README.md`](README.md) にある。このファイルは、**ADR にしなかった候補と、その理由**の記録として残す。新しい候補はここに足さず、設計書の「ADR の要否」で判断する。

`docs/superpowers/specs/` の 144 本 (と `docs/superpowers/decisions/` の 1 本) を 8 班に分けて読み、Issue #349 の基準で ADR になる決定を拾った結果。

- **判定**: keep = 書く / skip = 書かない / fold = 他の行に吸収する / skip = 書かない
- **基準**: 下の 5 つのどれかに当たり、**しかも実際に検討して却下した代案がある**こと: クレート / スレッド / プロセスをまたぐ構造、依存・OS API・同梱物・ツールチェーンの採否、後から変えにくいワイヤプロトコル・保存形式・セキュリティモデル、プロジェクト全体のルールやプロセス、前の決定を覆す / 狭めるもの
- **番号**: 仮の番号。分野ごとにバッチ A〜D で書き、各バッチをレビューしてから次へ進む (レビューゲート 2)
- **「狭める」**: 後の決定が既存の ADR / spec の一部を変えたもの。新しい ADR に `Supersedes (in part)` と書き、古い ADR には `Amended by` の注記を足す

## 既存 ADR の再確認

| ADR | 判定 | 足す注記 |
|---|---|---|
| 0001 UI フレームワーク不採用 | Accepted のまま + 注記 | フレームワークを使わない、自作ウィジェット、taffy の 3 点は今も成り立つ。成り立たなくなった部分は 3 つ: 「単一 Direct2D」は macOS の Metal / CoreText と `Canvas` トレイトで狭まった (→ 0009 / 0010)。「モーダルは別 HWND にしない」(spec v2 §3-6) は v0.4.19 で覆った (→ 0011)。「WebView2 は却下」は viewer と内蔵ブラウザで覆った (→ 0016 / 0018) |
| 0002 MSRV 廃止 + toolchain 固定 | Accepted のまま + 注記 | 1.98.1、`rust-version` なし、edition 2024、`windows =0.62.2` は今も成り立つ。ずれが 4 つある: (1) `aarch64-apple-darwin` が足され、どちらのホストでも両 OS を型検査するようになった (mac.1a D2 / D3、mac.3 D18、`check-mac` / `check-win`)。(2) 書かれていた CI は作られていない (`.github/` なし。代わりにローカルの xtask QA)。(3) 6 週ごとの bump はまだ一度もしていない。(4) `unicode-segmentation =1.11.0` の固定が残っている |
| 0003 GUI が別マシンの端末を表示 | Accepted のまま + 注記 | (1) #174 (v0.5.35) からメイン領域の PgUp / PgDn / Shift+PgUp / ホイールがリモートに届く。(2) spec D10 は #155 の `Seen` で覆った。(3) #65 で join (`share_screen` を含む) が保存され、再起動後に共有が自動で再開する |
| 0004 GUI からリモート端末に返事 | Accepted のまま + 注記 | (1) #174 で `InputKey` が 12 個になり、返事パネル以外 (メイン領域) からも送るようになった。(2) #288 / #310 で返事も配信キューに乗り、`Delivered` は「キューに入った」の意味になった |

**ついでに見つけたこと**: `invariants.md` §13 の "RemoteHub & Input Isolation" (返事欄にフォーカスがないと入力はどこにも行かない) と "Remote Scrollback" (メイン領域のスクロールキーを送る) が食い違っている。ADR 0003 / 0004 に注記を足すときに、規則の文も直す。

## 新しい ADR の候補

### バッチ A: 土台と OS 層

| # | 仮タイトル | 元の spec | 却下した代案 (要点) | 判定 |
|---|---|---|---|---|
| 0005 | 1 プロセス: 端末は GUI と生死を共にし、セッションのデーモン (noribasvc) は作らない | 2026-09-05 design §3.3 / §4 / §5、ui-reset §9 | tmux 型の独立セッション、Named Pipe + グリッド差分のデーモン (詳細設計まであったが延期し、作らなかった) | keep |
| 0006 | VT エンジンは自作: `VecDeque<Row>` 1 本 + live viewport、幅は自前の書記素クラスタ幅 | v0.4.14 §1.2、feature4 §4 / §11.5、#4 §3 | `alacritty_terminal` に置き換え、`vte` に置き換え、live ring と scrollback の分割 (v0.2 で捨てた設計)、シェルの wcwidth に合わせる | keep |
| 0007 | 描画は UI スレッドで要求があったときだけ: WM_PAINT / wake、描画スレッドなし、時間で動くものは `FrameDeadlines` + ambient グリッド | ui-arch §3-2 / §6、render-perf §2.2、v0.4.7 §4 / §9、#140 D8、#148 | WaitMessage ループ、SetTimer、AtlasEngine 型の描画スレッド、16 ms のティックスレッド、FLIP_SEQUENTIAL での部分 Present (一度入れて戻した) | keep (2026-12-06 承認、borderline から) |
| 0008 | 保存は種類ごとに TOML 1 つ + 各自の `schema_version`、足すだけで育て、裏のスレッドで原子的に書く | P4 persist §2.3 / §2.6-2.8、v0.3.4 §1.2 | ワークスペースごとのファイル + 30 秒自動保存、UI スレッドでの保存、壊れたファイルの上書き | keep (2026-12-06 承認、borderline から) |
| 0009 | macOS の基盤: objc2 を直接使い Metal + CoreText で描く、winit / wgpu は使わない、Apple Silicon + macOS 14 以上 | macos-support §1.2 / §2 / §6、mac.0 §2 A3、mac.1b D14、`decisions/2026-09-25-macos-poc-gate-decision.md` | winit、wgpu / Skia / metal-rs、MTKView、servo `core-text`、Intel / Universal、CVDisplayLink | keep (0001 を一部狭める) |
| 0010 | 共通の OS 非依存コア + 薄い OS 層: `Canvas` トレイトと `PlatformBackend`、共通の `App` + `InputRouter` (VK + MOD_* が共通語彙) | mac.1b D3 / D15、mac.3 D1 / D3 / D7 / D13、mac.4 Q10、v0.4.5 §3 | display list、`Canvas<B>` / `App<B>` ジェネリクス、OS ごとの入力の再実装 (mac.3 v1 で実際に失敗)、`noriba-input::Key` の新設、NSMenu を唯一の入口にする | keep |
| 0011 | モーダルは別の OS ウィンドウ (Windows は owned window、macOS は sheet)、作るのは `&mut App` の外で遅延 | v0.4.19、v0.4.20 | 窓の中に描くモーダル (WebView との airspace)、入れ子のモーダルループ / `runModalForWindow:`、NSPanel、ハンドラの中で同期的に作る | keep (0001 の §3-6 を覆す) |
| 0012 | 新しい ConPTY ホスト (conpty.dll + OpenConsole.exe) を同梱し、フルパスで読み込む | #124 | inbox conhost のまま (OSC の返事を捨てる)、ビルド時 / 実行時に取得、設定キー、portable-pty へのパッチ | keep |
| 0013 | シェル統合はディスクに書いた起動ファイルで読み込み、PTY に打ち込まない | v0.4.6 wsl-rcfile §1.2、mac.5a §1 | `ShellInit::SendBytes` で打ち込む (履歴を汚す)、打ち込み + 履歴の削除、両方式をトグルで残す | keep |
| 0014 | クラッシュ診断はローカル・プロセス内: JSON レポート + OS 標準のダンプ、スナップショットは opt-in、送信なし | v0.4.8 §1.2 / §1.3、mac.5a §3 | プロセス外のヘルパー (Crashpad 型、Backlog #22 で今も候補)、zip / base64、スナップショットを既定で on、外部サービスへの送信 | keep |
| 0015 | macOS の配布: `cargo xtask bundle`、既定は ad-hoc 署名、Sandbox なし、entitlements なし、公証は v1.0 まで延期 | macos-support §3.3、mac.6 §1.4 | App Sandbox / App Store (PTY と両立しない)、今すぐ Developer ID + 公証、6 キーの entitlements、cargo-bundle | keep (2026-12-06 承認、borderline から) |

### バッチ B: viewer・CLI・リンク・通知

| # | 仮タイトル | 元の spec | 却下した代案 (要点) | 判定 |
|---|---|---|---|---|
| 0016 | viewer は OS の WebView (WebView2 の visual hosting / WKWebView) を 1 つ共有し、中身は純 Rust の `noriba-viewer` と同梱 JS (pdf.js / highlight.js / mermaid) で作る | v0.5.0 viewer D2 / D5 / D7、viewer discussion §2.2、v0.5.8 D3 / D6、v0.5.13 D6 | 自前の Canvas + PDFium (roadmap-v2 §5.5 ①: 一度決めて覆した)、windowed hosting、wry、CEF OSR、端末ごとに WebView、PDF 専用のページ | keep (roadmap §5.5 ① を覆し、0001 の Alt 6 を狭める) |
| 0017 | 別の console バイナリ `noriba-cli` が、インスタンスごと・同じユーザー限定のローカル IPC (改行区切り JSON v1、1 往復) で GUI を動かす | v0.5.0 viewer D3 / D12-D14 / §6、v0.4.21、#221、#178 | GUI exe のサブコマンド (GUI サブシステムなので待てない)、固定のグローバルな endpoint、WSL のシェル関数、グローバルなロック、clap、メッセージングバス経由の terminal open | keep (インスタンスキー = exe パスのハッシュ、手書きパーサ、ローカル限定の terminal open / close もここに吸収) |
| 0018 | 内蔵ブラウザは document viewer とは別のサブシステム (信頼の境界 = コードの境界) | #169 §3 / §4.1 / §5.1 | viewer を拡張する、1 つの WebView で shell page と web page を切り替える (spike で bridge に届くことを確認) | keep (invariants §7 / §8 / §14 を viewer に限定した) |
| 0019 | リンクは既定で拒否: noriba の外へ出るものは確認する、他のファイルは許可リストだけ、何も実行しない、クリックはアプリに渡さない | #3 §4 / §5.2 / §5.4 / §6.1 | denylist、マウスを追跡しているアプリにクリックを渡す、拒否した種類にも確認を出す | keep (#169 / #105 / #107 で狭まった) |
| 0020 | 窓の外への知らせは OS ネイティブの通知 (判定は OS 非依存の planner 1 つ)、アプリ内トーストは廃止し、窓の中はヘッダーに出す | v0.5.2 D4 / D10、v0.5.2 discussion §4、#213 §3 | notify-rust、トレイのバルーン、`removeAllDeliveredNotifications`、トーストを残して OS 通知も出す、下部のスナックバー | keep (v0.4.2 / v0.4.8 / v0.5.19 のトーストを覆す) |

### バッチ C: メッセージングとエージェント

| # | 仮タイトル | 元の spec | 却下した代案 (要点) | 判定 |
|---|---|---|---|---|
| 0021 | メッセージングは P2P (mDNS / DNS-SD + TCP) で各 GUI プロセスの中で動く、`noriba-cli` は薄い IPC クライアント、ローカルとリモートは同じ経路 | msg discussion §3.1 / §5.1 / §5.3 / §5.4、v0.5.4 §1.2 / §2 | エージェント専用の RPC、PC / プロジェクトごとのサービス、デーモンか CLI がネットワークを持つ、ローカル専用の経路、固定ポート | keep |
| 0022 | メッセージングのセキュリティモデル: passcode → Argon2id のマスター鍵、HMAC の相互チャレンジ、HKDF のセッション鍵、ChaCha20-Poly1305、CLI に passcode を渡さない | msg discussion §5.5、v0.5.4 §3.2 / §3.3 | 公開鍵 / 証明書、`HMAC(Passcode, Project)` をハッシュと鍵の両方に使う (Gate 2 C1 で発見)、`--passcode` 引数 (CWE-214)、認証後は平文 | keep |
| 0023 | メッセージはキーボード入力として届く (bracketed paste 1 回)、Enter とヘッダーは受け手だけが決め、配信は受け手の端末ごとのキューが持つ | msg discussion §4.1、v0.5.4 §6、v0.5.7 §0 / §4、#288 §3 | 構造化 RPC、送り手が実行を決める、送り手側のヘッダーフラグ、呼び出し側が待つ CLI、UI スレッドでの sleep、PTY 層での時間指定の書き込み、エンジンごとの挙動 | keep (0004 D17、#310 は注記) |
| 0024 | mDNS は probe なしで、デーモンごとの `noriba-<hex8>.local.` で登録し、mdns-sd を fork せず browse スレッドから再問い合わせする | #237 §3.1-§3.3 | OS のホスト名のまま probe を切る、loopback / IPv6 を切る、mdns-sd の fork、`ServiceDaemon` の作り直し、OS の wake 通知 | keep |
| 0025 | プロトコルは足すだけで育てる: IPC は `#[serde(default)]` のフィールドを足し、mirror は末尾に variant を足して相手の `app_version` で出し分ける。版は上げず、必須を `Option` にしない | #129 D1 / D2、#155 §4.2、remote scrollback、#177 D7、#318、v0.5.7 | 既存の variant にフィールドを足す、新しいフレームを全員に送る、`MIRROR_VERSION` / `PROTOCOL_VERSION` を上げる、必須フィールドを `Option` にする | keep (2026-12-06 承認、borderline から) |
| 0026 | passcode は OS の資格情報ストアに置き、OS API を専用ワーカーから直接呼ぶ、平文への逃げ道も起動時の掃除もなし | #332 §2 / §3 / §5 | `keyring` クレート、ストアの鍵 + 暗号化ファイル、macOS でプロジェクトごとの項目、data protection keychain、開発用の平文バイパス、起動時の孤児削除 | keep (0022 の保存の部分を狭める) |
| 0027 | OSC 7501 (Program Status Protocol) を一度送ったセッションでは、エージェントの状態はそれだけで決める | #112 D1 / D2、v0.4.23 §0、#114 | タイトル / ベルからの推測だけ (v0.4.23 の方針)、エージェントごとにユーザーに設定させる、推測と混ぜる | keep (2026-12-06 承認、borderline から) |
| 0028 | エージェントプロファイルは入れて (v0.5.22) 外した (v0.5.24): 作業ディレクトリは起動ごとに決めるもので、プロファイルには持たない | #119、#127 §1 / §2 / §4.3 | プロファイルを残して起動ごとにディレクトリを選ぶ、作業中の端末の cwd を引き継ぐ、noriba 自身の cwd で起動する (home が信頼の境界に入る) | keep (#119 の決定は Superseded として本文に書く) |

### バッチ D: プロセスとルール

| # | 仮タイトル | 元の spec | 却下した代案 (要点) | 判定 |
|---|---|---|---|---|
| 0029 | ソースファイルは ~1,000 行まで (v0.4.5 の上限 → #77 で追跡する目安に緩めた) | v0.4.5 §2、roadmap-to-issues §2.8、contributor-workflow | 巨大なファイルのまま育てる、hook / CI で機械的に強制する (延期) | keep |
| 0030 | QA はマニフェストで駆動し、両 OS のローカルで `cargo xtask qa` を回す。OS 層は本物の OS に合成イベントを送ってプロセス内で試す。リリースは Dual-Gate | v0.4.16 §1.2 / §5、v0.4.17、v0.4.18、history.md「Release gates (2026-10-05)」 | OS 全体への SendInput / CGEventPost E2E、PowerShell + zsh スクリプト、nextest + JUnit、CI、ベースラインを repo に置く、偽の OS に対する `translate()`、libtest-mimic、手動 QA をゲートにする | keep |
| 0031 | 予定の作業は GitHub Issues (Issue Type + `area:` / `os:` ラベル) とボードで追い、roadmap は凍結し、長期の構想は `docs/vision.md` に置く | roadmap-to-issues §1 / §2、#136 | roadmap を保守し続ける、消す / 書き直す、type / priority ラベル | keep |
| 0032 | エージェントに依存しない置き場所: ルールは `.agents/rules/` が正本、スキルは `.agents/skills/` が正本。`CLAUDE.md` / `AGENTS.md` / `.claude/skills/` / `.codex/skills/` は入口かリンクだけ | contributor-workflow §1 / §2、dev-lifecycle-skills、#309 §3 | 大きな `CLAUDE.md` 1 つ、入口ごとにコピーする、CLI ごとのスキル、共通の本文 + 薄い入口 | keep |
| 0033 | SDD は見える noriba のタブでメッセージバス越しに回す。タブは controller が持ち、モデルは毎回指定し、マージは決してしない | #189、#196、#198、teardown-watchdog、#191 | ハーネスの組み込みサブエージェント、プロンプトを CLI 引数で渡す、ロール名で送る、サブエージェントが自分で閉じる、受け身で待つ、レビュー後に自動マージ、CLI の既定モデルを継ぐ | keep |
| 0034 | 無人の bug-fix autopilot は人の承認ゲートに対するただ 1 つの狭い例外 (他 OS の peer による確認、複数の CLI からの起動を含む) | #302 §3 / §5.0、#304 §5.0、#309 §5 | spec / plan / SDD に無人の分岐を足す、スケジュールした `claude -p`、広い `allowed-tools`、peer に実装させる、peer が git ref / PR コメントで返す、クォータが尽きたらエンジンを自動で切り替える | keep (#304 / #309 は本文で amendment として書く) |
| 0035 | first-class のシェルとプラットフォームは本人が使うもの (PS5 / PS7 / WSL + macOS の login shell) に絞る。それ以外は Backlog に置き、要望 3 件以上で復活 | roadmap-v2 §1.2 / §5.1 / §5.4、mac.1a D6 | v0.4.0 の軸を SSH にする、fish / nushell / cmd.exe を `ShellChoice` に入れる、Linux / Intel Mac、macOS で bash / zsh を選ばせる | skip (2026-12-06 承認: 製品の範囲で、`docs/vision.md` に書いてあれば十分) |

**レビューゲート 1 (2026-12-06)**: 洋一郎さんが推奨どおりで承認。borderline のうち 0007 / 0008 / 0015 / 0025 / 0027 は keep、0035 は skip にして、書くのは 0005〜0034 の 30 本。`decisions/` は推奨どおり廃止する。

## 書かない (skip) / 他の行に吸収する (fold)

| 候補 | 元の spec | 判定 | 理由 |
|---|---|---|---|
| UI を mockup から作り直す + `noriba-gallery` | ui-reset | skip | ほぼ製品の範囲の話。gallery クレートの存在は architecture.md にある |
| `platform/{windows,macos}` への分離 | v0.4.5 §3 | fold → 0010 | spec に代案が書かれていない |
| 両方の OS を型検査する (`check-mac` / `check-win`) | mac.1a、mac.3 D18 | fold → 0002 の注記 | 0002 の延長 |
| ショートカットの体系 (Ctrl+Shift+X / Cmd+X) | v0.4.10、mac.4 | skip | UX の約束事。invariants に書いてある |
| Windows の GUI サブシステム + `AttachConsole` | v0.4.9 | skip | 小さく、変えるのも安い。invariants にある |
| macOS は login shell だけ | mac.1a D6 | fold → 0035 | |
| 誤差 0 のピクセルスナップショット | mac.1b D2 | fold → 0030 | |
| 黙って成功するスタブを作らない | mac.3 D17 | skip | 代案がない。規則 1 行にするなら別件 |
| Explorer からのドロップは `WM_DROPFILES` | v0.3.5 | skip | 1 つの機能の入力 API で、変えるのも安い |
| macOS の部分再描画 (blit) / SDF の影 / Menlo | mac.5b | skip | 1 つのバックエンドの中の技術 |
| GUI テーマは Rust の固定パレット | v0.5.3 | skip | 1 つの機能のデータモデル |
| v0.5.10 のグリフキャッシュ | v0.5.10 | skip / fold → 0007 | 性能のチューニング |
| OS バッジに FA Brands のサブセットフォント | v0.5.16 | skip | 1 つのウィジェットの素材。NOTICES の話 |
| トレイ / メニューバーの状況表示 | #144 | skip | 1 つの機能の形 |
| 状態の印の統一 (ドット + バウンド) | #158 | skip | UI デザインの選択 |
| 起動時のロックは exe パスのハッシュ | v0.4.21 | fold → 0017 | |
| noriba-cli は clap を使わない | #221 | fold → 0017 | |
| `terminal open` / `close` はローカルだけ | #178 | fold → 0017 | 代案は非目標としてしか出てこない |
| `vte` を使わない | #4 | fold → 0006 | 却下の理由が「#4 には大きすぎる」だけ |
| roadmap の viewer = Canvas + PDFium | roadmap-v2 §5.5 ① | fold → 0016 | 覆された決定として 0016 に書く |
| エージェントの待ちを推測する (v0.4.23) | v0.4.23 | fold → 0027 | 前の方針として 0027 に書く |
| モデルの指定 + 仕事かどうかの質問 | #191 | fold → 0033 | |
| peer による確認 / 複数の CLI | #304、#309 | fold → 0034 | |
| `.agents/skills/` に一本化 | #309、dev-lifecycle-skills | fold → 0032 | |
| IPC の `#[serde(default)]` | #318 | fold → 0025 | |
| 上の候補の元にならなかった残りの spec | (残り全部) | skip | バグ修正、1 つの機能やウィジェットの挙動、チューニング、ファイル分割など。各班の報告にファイルごとの理由がある |

## `docs/superpowers/decisions/` の扱い (Issue の項目 5)

中にあるのは `2026-09-25-macos-poc-gate-decision.md` 1 本だけで、中身は spike の go / no-go の記録 (合格表、コミット SHA、次の作業のチェックリスト) で、ADR の形をしていない。後まで残る中身 (objc2 を直接使う、Metal + CoreText、winit / wgpu を使わない、PIVOT の代案) は 0009 に書いて、このファイルを参照する。

**決定 (2026-12-06)**: ファイルは `docs/superpowers/spikes/` に移し、`decisions/` フォルダは廃止する。`process.md` の "Feature Decisions" の項は「決定は ADR に書く」に置き換える。

## 進め方の確認

- ADR は ADR 0003 / 0004 の形式で日本語、30〜60 行で書き、詳しいことは元の spec へのリンクに任せる。Accepted にする前に、今のコードと `invariants.md` で決定がまだ成り立っているか確かめる
- 既存の ADR への注記 (0001〜0004) は、関係するバッチと一緒に入れる (0001 / 0002 はバッチ A、0003 / 0004 はバッチ C)
- このファイルを最後にどうするか (見送った決定の記録として残すか、README に畳むか) は、項目 4 (索引とプロセス) のときに決める
  - → 2026-12-06 に決定: 見送った候補の記録として残し、[`README.md`](README.md) からリンクする (冒頭の注記)
