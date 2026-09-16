# noriba 設計ドキュメント

- **プロジェクト名**: noriba
- **サブシステム / デーモン名**: noribasvc
- **作成日**: 2026-09-05
- **作成者**: 洋一郎 + AI ペアブレスト
- **ステータス**: Draft (v0.1 実装前の設計凍結版)
- **対象読者**: 洋一郎、および将来この設計を継承する開発者

---

## 1. 概要

noriba は Windows 専用のネイティブターミナルアプリケーションである。プロジェクト単位でワークスペースを管理し、タブ・ペインを柔軟に扱い、リモート / マルチマシンセッションを一元化することを目指す。既存の Windows Terminal では満たされない「高度なセッション・タブ管理」を核として設計する。

実装は Rust + `windows-rs` によるネイティブ実装とし、GUI プロセス `noriba.exe` と常駐 (相対的な意味で) デーモン `noribasvc.exe` に分離したサーバー / クライアント構成をとる。

## 2. 動機・背景

Windows Terminal は基本機能としては安定しているが、以下のような「痒いところに手が届かない」不満があり、noriba はそれを埋めることを主目的とする。

- プロジェクトごとにタブ構成 / 作業ディレクトリ / 実行コマンドを保存し、再現的に開き直したい。
- 大量のタブを扱う際、フラットな並びでは可読性・到達性が破綻する。階層 / グループ / タグでの整理が欲しい。
- ペイン分割の自由度・保存性が低い。プリセット化して呼び出したい。
- SSH / WSL / コンテナなど、接続先ごとに視覚的識別・接続履歴・ブックマークを一元管理したい。

なお、AI エージェント (Claude 等) との統合は今回のスコープには含めない。純粋に「ターミナル・セッション管理体験」の質で勝負する。

## 3. スコープ

### 3.1 対象プラットフォーム

Windows 専用ネイティブ (Windows 10 22H2 以降 / Windows 11 を主対象)。クロスプラットフォーム対応は現段階では明示的に非スコープとする。

### 3.2 v0.1 (MVP) に含む機能

v0.1.0 のゴールは **「単一セッションを他のモダンターミナル並みに完成させる」** こと。複数
セッションの統合 UI (タブ・ペイン・ワークスペース) は、単体の体験が固まった上で v0.2 以降
に載せる。

- PowerShell / WSL 起動 (v0.0.2 で対応済み)
- Direct2D / DirectWrite / DirectComposition による GPU レンダリング (v0.0.1 で対応済み)
- ConPTY 経由の PTY 入出力、UTF-8 マルチバイト、East-Asian Wide 文字対応 (v0.0.1〜v0.0.2 で対応済み)
- 完全な入力系: IME (合成位置を cursor に固定 + 絵文字含む UTF-16 サロゲート pair)、Ctrl+letter、Alt+X、Ctrl+Shift+V ペースト、Ctrl+Shift+C コピー
- マウス選択: ドラッグで文字/行/矩形選択、選択領域の反転 highlight、Ctrl+Shift+C クリップボードへコピー
- スクロールバック UI: マウスホイールスクロール、Shift+PageUp/PageDown、任意のキーで最下段へ復帰
- カーソル形状: block / bar / underscore + blinking、DECSCUSR (`ESC[<n> q`) 対応
- 256-color / 24-bit truecolor (v0.0.2 で対応済み)、カラーテーマ切替 (config 経由)
- 設定ファイル (`config.toml`): フォント family/size、カラーテーマ、default shell、scrollback 行数、cursor style、キーバインド
- 折り返しの丁寧な扱い: soft-wrap 情報を保持し、リサイズ後も行が正しく再構築される
- OSC 0/2 (title change) と BEL の**検知 + ログ出力** (実際の window/notification 反映は v0.2.0)
- フォントレンダリング品質: Per-Monitor DPI v2 aware、ClearType antialias 明示、`NATURAL_SYMMETRIC` rendering params、cell 位置の pixel snap (AtlasEngine 相当の custom glyph cache は v0.2+)

### 3.3 v0.1 に含めない (将来リリース)

- **複数タブによるセッション管理 (v0.2)**
- **ワークスペース保存/復元、Scratch (v0.2)**
- OSC 0/2 / BEL を window title / OS 通知へ反映 (v0.2)
- ペイン分割 (v0.3)
- キーバインドのフルカスタマイズ (v0.2/v0.3)
- リモート SSH セッション種別 (v0.4)
- コマンドパレット・履歴検索 (v0.5)
- リガチャ表示 (v0.6+ で polish フェーズに検討)
- `noribasvc` デーモン分離 (v1.0 手前で必要性を再評価)
- 検索、AI 統合、プラグイン API (v1.0 以降で検討)

## 4. 設計思想

noriba は同じ「ターミナル」の下に、思想の異なる 3 系譜の良いところを束ねる。

- **セッション独立性 (tmux 発想)**  
  ただし tmux ほど強い独立性は狙わない。GUI が閉じたら全セッションを終了する。これは意識的な妥協であり、実装の単純化と体験の直感性を優先する。GUI クラッシュ耐性は明示的に諦める。
- **プロジェクト第一級 (VS Code 発想)**  
  ワークスペース = プロジェクトを中心単位とし、`noriba open <project>` でタブ構成・作業ディレクトリを復元する。加えて Scratch という「プロジェクト無所属セッション」の置き場を用意し、気軽な作業も受け止める。
- **GUI ネイティブ (Windows Terminal 発想)**  
  タブ・ペイン・フォント描画は第一級 GUI として扱い、マウス / ドラッグ操作もフル対応する。同時にキーボード駆動も強力にする。

### 4.1 積極的に採らない設計

- プラグイン第一設計 (v1.0 以降で検討)
- CLI 起動のみ (GUI 中心)
- Web ブラウザベース (ネイティブ性能が命)
- AI 連携の第一級組み込み

## 5. 全体アーキテクチャ

### 5.1 プロセス構成

```
┌──────────────────────────────────────────────────────────────┐
│  Windows OS                                                  │
│                                                              │
│   ┌─────────────────────┐        ┌──────────────────────┐    │
│   │  noriba.exe (GUI)   │◀──IPC─▶│  noribasvc.exe        │   │
│   │  ───────────────    │(Named  │  ──────────────────  │    │
│   │  • Win32/WinUI 3    │ Pipe)  │  • Session Manager   │    │
│   │  • Direct2D レンダラ │        │  • Workspace Store   │    │
│   │  • 入力ハンドラ      │        │  • PTY Engine        │    │
│   │  • タブ/ペインUI     │        │  • IPC Server        │    │
│   └─────────────────────┘        └──────┬───────────────┘    │
│         ▲                               │                    │
│         │ (複数 GUI 接続を許容)          │ ConPTY             │
│                                         ▼                    │
│                                ┌────────────────────┐        │
│                                │  Shell Processes    │       │
│                                │  pwsh.exe / wsl.exe │       │
│                                │  cmd.exe / bash 等   │       │
│                                └────────────────────┘        │
└──────────────────────────────────────────────────────────────┘
```

### 5.2 ライフサイクル

- `noriba` 起動時、Named Pipe (`\\.\pipe\noriba-<user_sid>`) の存在を確認する。無ければ `noribasvc.exe` を子プロセスとして spawn する。既に存在すれば既存の `noribasvc` に接続する。
- `noribasvc` は Named Pipe の接続 / 切断イベント (`ConnectNamedPipe` / `DisconnectNamedPipe`) を用いて接続中の GUI 数を管理する。最後の GUI が切断された時点で self-terminate する。デーモンとしての「独立永続性」は持たない (これは意図的な設計)。切断検知は grace period (デフォルト 3 秒) を挟み、直後に新しい GUI が起動する場合の spawn / terminate の往復を抑制する。
- `noriba open <project>` は CLI ラッパーであり、既存 GUI があればそこにコマンドを転送し、無ければ新規に GUI を起動する。

### 5.3 Cargo Workspace 構成

```
noriba/
├── Cargo.toml                 (workspace 定義)
├── crates/
│   ├── noriba-gui/            (bin) GUI 本体。Win32/WinUI 3 + Direct2D
│   ├── noriba-daemon/         (bin) noribasvc デーモン本体
│   ├── noriba-cli/            (bin) `noriba open` 等の CLI
│   │
│   ├── noriba-core/           (lib) セッション/ワークスペース/タブの
│   │                                 ドメインモデル。GUI・PTY 非依存
│   ├── noriba-pty/            (lib) ConPTY 抽象化。1 PTY = 1 セッション
│   ├── noriba-terminal/       (lib) VT/ANSI パーサ + スクリーンバッファ
│   ├── noriba-render/         (lib) Direct2D/DirectWrite/DirectComposition
│   │                                 レンダラー
│   ├── noriba-ipc/            (lib) Named Pipe + プロトコル定義
│   ├── noriba-config/         (lib) 設定・ワークスペース永続化
│   └── noriba-input/          (lib) キー/マウス → 端末 escape sequence
```

### 5.4 設計原則

- `noriba-core` は純粋 Rust とし、`windows-rs` に依存しない。単体テストが極めて容易になる。
- `windows-rs` に依存するのは `noriba-render`、`noriba-pty`、`noriba-gui`、`noriba-daemon` のみに限定する。
- `noriba-terminal` は完全に OS 非依存に保ち、fuzz テスト対象とする。
- 真実の情報源 (single source of truth) は `noribasvc`。GUI はそれを反映するビューであり、極力ステートレスに近づける。

### 5.5 IPC 仕様

- **トランスポート**: Named Pipe。パスは `\\.\pipe\noriba-<user_sid>` で、ユーザーごとに一意。
- **エンコーディング**: MessagePack。バイナリ、軽量、スキーマ進化に強く、Rust エコシステムが厚い。
- **メッセージ種別**:
  - **RPC (リクエスト・レスポンス)**: セッション作成、ワークスペース一覧、タブ閉じる等。
  - **プッシュストリーム**: シェル出力の grid diff、状態変更通知 (セッション死亡等)。
  - **入力転送**: キーストロークを raw で低レイテンシに送る。
- **接続モデル**: 複数 GUI が同じ `noribasvc` に接続することを許容する。`noribasvc` はコネクション ID を保持し、各コネクションが購読するセッション ID を管理する。
- **スキーマ**: `noriba-ipc` crate に定義。`schema_version` フィールドを最初から含め、破壊的変更に耐えられる形にする。

## 6. データフロー

### 6.1 起動シーケンス

1. ユーザーが `noriba.exe` をダブルクリック、または `noriba open <project>` を実行する。
2. GUI が Named Pipe の存在を確認し、無ければ `noribasvc` を子プロセスとして spawn する。
3. GUI が `noribasvc` に再接続を試み、成功したら `OpenWorkspace` リクエストを送出する。
4. `noribasvc` がワークスペース定義を読み込み、`WorkspaceState` を返す。
5. GUI がタブを再構築し、各タブに対応する `CreateSession` を `noribasvc` に発行する。
6. `noribasvc` が ConPTY 経由で各シェルを spawn し、`session_id` を返す。

### 6.2 入出力フロー

- **入力 (低レイテンシ最優先)**: GUI がキー入力を escape sequence に変換し、`noriba-ipc` 経由で raw bytes として `noribasvc` に送出する。`noribasvc` は該当 PTY に write する。
- **出力 (構造化最優先)**: `noribasvc` の PTY read loop が bytes を `noriba-terminal` の VT パーサに投入し、grid を更新する。更新分は「grid diff (変更セル一覧)」として batch 化し、購読中の全 GUI クライアントに broadcast する。GUI 側はその diff を Direct2D で dirty region 描画する。

### 6.3 grid diff アプローチを採る理由

- 複数 GUI 接続時、VT パースを重複させない。
- スクロールバック検索や AI 連携などの将来機能が構造化データの上に自然に載る。
- ネットワーク越しの attach (将来検討) でも帯域を圧迫しにくい。

入力は逆に raw のままとし、レイテンシを最優先する。

### 6.4 ワークスペース保存 / 復元

- 保存トリガ: ユーザー明示 (`Ctrl+S` 相当)、および定期自動保存 (デフォルト 30 秒、`config.toml` の `autosave_interval_seconds` で調整可能、`0` で無効化)。
- 保存されるもの: ワークスペース名、タブ順、各タブのタイトル、シェル種別、CWD、任意の auto-run コマンド。
- 保存されないもの (v0.1): スクロールバック内容、環境変数の全コピー、ペインレイアウト。
- 復元時に auto-run が指定されているタブは、`auto_run_confirm` が有効な場合、承認 UI を経由してから実行される。

## 7. データモデル

### 7.1 主要エンティティ

| エンティティ | 責務 | 永続化 |
|---|---|---|
| Workspace | プロジェクトまたは Scratch。タブの集合を保持する | ○ |
| Tab | 単一のセッションを内包する UI 単位 | ○ (spec のみ) |
| TabGroup (v0.2) | タブの階層化・タグ・色分け | ○ |
| SessionSpec | セッションの起動仕様 (shell, cwd, auto_run) | ○ |
| RuntimeSession | 実行中の PTY・grid・scrollback | × |
| Pane (v0.2) | タブ内の分割単位 | ○ |

### 7.2 Rust 型定義 (抜粋)

```rust
pub struct WorkspaceId(pub Uuid);
pub struct TabId(pub Uuid);
pub struct SessionId(pub Uuid);

pub enum WorkspaceKind {
    Scratch,
    Project { name: String, path: Option<PathBuf> },
}

pub struct Workspace {
    pub id: WorkspaceId,
    pub kind: WorkspaceKind,
    pub tabs: Vec<Tab>,
    pub active_tab: Option<TabId>,
    pub schema_version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub icon: Option<String>,
    pub group: Option<TabGroupId>,   // v0.2 以降
    pub session: SessionSpec,
}

pub struct SessionSpec {
    pub shell: ShellSpec,
    pub cwd: PathBuf,
    pub env_overrides: BTreeMap<String, String>,
    pub auto_run: Option<String>,
}

pub enum ShellSpec {
    PowerShell { profile: Option<String> },
    Wsl { distribution: String, user: Option<String> },
    Cmd,
    Custom { exe: PathBuf, args: Vec<String> },
}

pub struct RuntimeSession {
    pub id: SessionId,
    pub tab_id: TabId,
    pub spec: SessionSpec,
    pub pty: PtyHandle,
    pub grid: TerminalGrid,
    pub scrollback: RingBuffer<Row>,
    pub state: SessionState,
    pub last_output_at: Instant,
}
```

### 7.3 設計判断

- **ID は UUIDv7** を用いる。時系列ソート可能で、IPC・永続化どちらでも安全。
- **`SessionSpec` と `RuntimeSession` を分離**する。永続化は spec のみとし、`pty` / `grid` / `scrollback` は実行時のみ保持する。「閉じても復元できる」が自然に成立する。
- **`env_overrides` は差分のみ**を持つ。親環境の全コピーは持たない。
- **`schema_version` を最初から**含める。データマイグレーションは必ず発生する。

## 8. 永続化スキーマ

### 8.1 ファイル配置

- `%APPDATA%\noriba\config.toml` — グローバル設定
- `%APPDATA%\noriba\workspaces\<name>.toml` — 各プロジェクトワークスペース
- `%APPDATA%\noriba\workspaces\_scratch.toml` — Scratch (persistent モード時のみ)
- `%APPDATA%\noriba\logs\` — ログファイル群
- `%APPDATA%\noriba\crashes\` — クラッシュダンプ

### 8.2 ワークスペース TOML (例)

```toml
schema_version = 1

[workspace]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "my-project"
kind = "project"
project_path = "C:/Users/yoichiro/projects/windows/noriba"
created_at = "2026-09-04T15:12:00Z"
updated_at = "2026-09-04T18:00:00Z"

[[tab]]
id = "01937a1b-3fe2-7001-8000-000000000001"
title = "editor"
icon = "📝"

[tab.session]
shell = "wsl"
wsl_distribution = "Ubuntu"
cwd = "/home/yoichiro/projects/my-project"

[[tab]]
id = "01937a1b-3fe2-7002-8000-000000000002"
title = "dev server"
icon = "🚀"

[tab.session]
shell = "wsl"
wsl_distribution = "Ubuntu"
cwd = "/home/yoichiro/projects/my-project"
auto_run = "npm run dev"
```

### 8.3 グローバル設定 TOML (例)

```toml
schema_version = 1

[general]
scratch_workspace_mode = "volatile"       # "volatile" | "persistent"
auto_run_confirm = true
autosave_interval_seconds = 30            # 0 で無効化
scrollback_lines = 10000                  # セッションあたりの最大行数

[startup]
open_last_workspace = true
last_workspace = "my-project"

[font]
family = "Cascadia Mono"
size = 12.0
```

## 9. エラー処理・障害耐性

### 9.1 3 つの核となる方針

- **Isolation (隔離)**: 1 セッションの異常が他セッションに伝播しないこと。各セッションを独立 `tokio::Task` として扱い、`catch_unwind` で PTY read/write ループを覆う。
- **Fail-visible (失敗を見せる)**: 失敗を静かに握り潰さず、粒度に応じてユーザーに通知する (モーダル / タブ内オーバーレイ / ステータスバー)。
- **Observability (観測可能性)**: `tracing` による構造化ログ、パニック時のクラッシュダンプ、`noriba diagnostics` サブコマンドによる情報収集。

### 9.2 想定シナリオと対処 (抜粋)

| シナリオ | 対処 |
|---|---|
| `noribasvc` 起動失敗 | GUI にモーダル通知、ログ書き出し |
| `noribasvc` パニック | GUI が IPC 切断検知、1 回だけ自動再 spawn を試行 |
| IPC 切断 | 即時 / 100ms / 500ms の 3 段 retry |
| PTY spawn 失敗 | 該当タブに「起動失敗」表示、他タブ無影響、再起動ボタン提供 |
| シェルプロセス異常終了 | `RuntimeSession.state = Zombie`、タブに終了コード表示 |
| VT パースエラー | 不明シーケンスを skip、warn ログ、grid は継続 |
| Direct2D デバイスロスト | device 再初期化、swapchain 再作成 |
| 設定ファイル破損 | defaults にフォールバック、破損ファイルは `.broken.<timestamp>` に温存 |
| ワークスペース破損 | 破損 tab を skip、警告表示、破損ファイル温存 |
| ディスク空き無し | オンメモリ状態は保持、書き込みリトライ |

### 9.3 IPC 障害への具体的なフロー

```
GUI: IPC Send → Timeout / Pipe broken
   │
   ▼
Reconnect Manager
   ├─ 1st retry (immediate)         → 成功なら復帰
   ├─ 2nd retry (100ms wait)        → 成功なら復帰
   ├─ 3rd retry (500ms wait)        → 成功なら復帰
   ▼ 全て失敗
Health check: noribasvc プロセス生存確認
   ├─ 生きている → "IPC 通信不能" 通知、手動再起動を促す
   └─ 死んでいる → 自動再 spawn を 1 回だけ試行
                    ├─ 成功 → 前回ワークスペース自動再オープン試行、
                    │          "セッションは失われました" 通知
                    └─ 失敗 → モーダル、diagnostics 起動を提案
```

`noribasvc` 再起動時にセッション自体は復元しない (GUI 追従ライフサイクル方針に一致)。ただしワークスペース (タブ構成) は復元するため、体験としては「シェルは死んだがタブ枠は残り、クリックで再起動」となる。

### 9.4 診断コマンド (`noriba diagnostics`)

- Windows バージョン、GPU、ConPTY バージョン、WSL バージョン、フォント情報の収集
- 直近ログの抽出
- 設定ファイル妥当性チェック
- 上記を `.zip` にまとめて出力 (issue 報告用)

MVP に含める。運用が楽になるため、投資対効果が高い。

### 9.5 ログ

- `tracing` crate を使用、構造化ログ。
- ログレベルは `RUST_LOG` で調整可能。デフォルトは `info`。
- 日付単位ローテーション。保持期間は 7 日、経過分は自動削除。

## 10. テスト戦略

### 10.1 テストピラミッド

- 単体テスト (最も多く): 各 crate 内の純ロジック。
- 統合テスト: `noribasvc` + `noriba-core` の統合、実 PTY / 実 Named Pipe。
- E2E テスト (最小限): 実 GUI 起動によるシナリオ検証。
- Fuzz テスト (補完的、nightly): VT パーサ、TOML デシリアライザ。
- Property-based テスト: `proptest` によるワークスペース状態遷移。

### 10.2 クレートごとの方針 (抜粋)

| クレート | 単体 | 統合 | 特殊 |
|---|---|---|---|
| `noriba-core` | 厚く (100% 狙う) | — | proptest |
| `noriba-terminal` | VT シーケンス表駆動 | — | fuzz + vt100 corpus |
| `noriba-pty` | `FakePty` で単体 | 実 ConPTY で smoke | — |
| `noriba-ipc` | `InMemoryTransport` | 実 Named Pipe | — |
| `noriba-config` | TOML round-trip | — | `insta` snapshot |
| `noriba-input` | 表駆動 | — | — |
| `noriba-render` | ViewModel 単体 | golden image diff (nightly) | — |
| `noriba-daemon` | 各ハンドラ単体 | core + ipc 統合 | — |
| `noriba-gui` | ViewModel 単体 | — | 手動 QA マトリクス |

### 10.3 CI (GitHub Actions, Windows runner)

- **PR ごと**: `cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test --workspace`、`cargo deny check`
- **nightly**: `cargo fuzz` を各ターゲット 30 分ずつ、golden image diff
- **タグ push (`v*.*.*`)**: `cargo dist` で MSI / portable ZIP 生成、GitHub Releases 自動アップロード

### 10.4 手動 QA マトリクス (MVP 前)

v0.1.0 は単一セッションでの体験完成が目標なので、まずそこに絞る:

- Windows 10 22H2 / Windows 11 での起動
- HiDPI (150%, 200%) / マルチモニタ
- Cascadia Mono / Consolas / MS Gothic (プロポーショナル混在) フォント
- WSL 未インストール環境で PowerShell だけ動くこと
- 起動 → 大量出力 (`ls -R /usr`) でリーク・ハングなし
- ウィンドウリサイズで grid・PTY・swap chain が追随
- マウス選択 → コピー → 他アプリで貼り付け round-trip
- 貼り付け → Enter で意図通り実行 (bracketed paste の shell state に応じて)
- スクロールバック UI で過去出力を辿れ、任意のキー入力で最下段へ復帰
- カーソル形状が config / DECSCUSR で切り替わる
- 3 回連続起動終了でプロセスが完全に消える (noriba.exe / powershell.exe / conhost.exe)

## 11. 開発ロードマップ

> **2026-09-16 注記:** v0.3.3 以降のスコープと Backlog の再優先化は
> [`2026-09-16-noriba-roadmap-v2.md`](2026-09-16-noriba-roadmap-v2.md) が
> 最新の権威 doc となる。本節の v0.4.0 以降の記述は歴史的経緯として残すが、
> 現行のスコープは roadmap-v2 §3-§5 を参照のこと。

v0.1.0 (MVP) の定義は 2026-09-05 に見直し、「単一セッションを他のモダンターミナル並みに
仕上げる」フェーズとした。**v0.2.0 は 2026-09-07 に方針転換し、「ターミナル基盤 (単一
セッション) の仕上げ」フェーズとして再構成**。当初 v0.2.0 に置いていた複数タブ・
ワークスペース等の**セッション統合 UI は v0.3.0 に集約**した。

v0.2.0 の全 5 Feature は 2026-09-08 に緑で着地。**v0.2.1 は v0.2.0 に載りきらな
かった単一セッション体験の詰めを追加リリース**として位置付け、日本語 IME の
インライン描画 (IMM32 in-place composition) と ATOK 推測変換対応
(`WM_IME_REQUEST` の `IMR_DOCUMENTFEED` / `IMR_QUERYCHARPOSITION` /
`IMR_RECONVERTSTRING` に応答して caret 周辺の `Grid` 行テキストと caret
ピクセル位置を IME に返す。ATOK は応答有無で context-aware クライアントか
どうかを判定し、非対応と判定されると過去入力ベースの推測変換ポップアップを
抑制するため、Windows Terminal / Mery 相当の推測変換体験を得るには
DefWindowProc に委ねる現行実装からの引き上げが必須)、Precision Touchpad
のスムーズスクロール (accumulator + `SPI_GETWHEELSCROLLLINES` 尊重)、
Shift+Enter / Ctrl+Enter を LF (0x0A) にエンコードして Claude Code /
PSReadLine 等の複数行入力に対応する Modified Enter、全角文字の
continuation cell (width==2 の右半分) が leader の bg/fg/attrs を継承
しないため SGR 背景色ハイライトが左半分しか塗られない不具合の修正、
および絶対位置系 CSI (CHA `G` / HPA `` ` `` / VPA `d` / CNL `E` /
CPL `F`) の追加実装により Ink ベース TUI (Claude Code 等) の差分再描画が
左側表示を破壊する不具合の解消の 5 点を対象とする。
複数セッション統合 UI (v0.3.0) はこの v0.2.1 完了後に着手する。

| バージョン | スコープ | 状態 |
|---|---|---|
| **v0.0.1** | 骨組み PoC (単一プロセスで PowerShell を PTY 起動、Direct2D で描画) | ✅ Released (2026-09-05) |
| **v0.0.2** | daily driver 拡張 (WSL 起動、PTY-driven repaint、256/24-bit truecolor、Ctrl+Shift+V ペースト、Session 抽象化、UTF-16 サロゲート pair、IME 合成位置固定) | ✅ 実装完了 (未タグ) |
| **v0.1.0 (MVP)** | 単一セッションの完成 (マウス選択+コピー、スクロールバック UI、設定ファイル、フォント CLI、カラーテーマ、カーソル形状、soft-wrap、OSC 0 / BEL の検知ログ、フォント描画品質 (PMv2 DPI + ClearType + pixel snap + fallback baseline)) | ✅ 実装完了 (未タグ) |
| **v0.2.0** | ターミナル基盤の仕上げ (固定グリッド + `--zoom` CLI、DECTCEM カーソル可視制御 `?25`、TUI アプリ対応 = Alt Screen `?1049` + Mouse Tracking `?1000/1002/1006` + Synchronized Output `?2026`、絵文字 cell 幅整合、PowerShell 5/7 選択) | ✅ 実装完了 (Feature 1-5 全緑、未タグ) |
| **v0.2.1** | 単一セッション体験の詰め (IMM32 in-place composition による日本語 IME インライン描画 + ATOK 推測変換対応として `WM_IME_REQUEST` の `IMR_DOCUMENTFEED` / `IMR_QUERYCHARPOSITION` / `IMR_RECONVERTSTRING` 応答を追加し context-aware クライアント判定を通す、Precision Touchpad の accumulator ベース smooth scroll + `SPI_GETWHEELSCROLLLINES` 尊重、Shift+Enter / Ctrl+Enter → LF エンコードで Claude Code / PSReadLine の複数行入力に対応、全角文字 continuation cell の bg/fg/attrs を leader から継承して SGR 背景ハイライトの片側欠けを解消、絶対位置 CSI CHA/HPA/VPA/CNL/CPL 追加で Ink ベース TUI の差分再描画による左側破壊を解消) | ✅ 実装完了 (F1 IMM32 in-place composition + IMR_QUERYCHARPOSITION + IMR_DOCUMENTFEED は 2026-09-09 実装完了 & 手動 QA 緑 (ATOK/MS-IME OK、Google 日本語入力未検証)・未タグ、F3 Modified Enter + F4 全角 continuation cell 属性継承 + F5 絶対位置 CSI CHA/HPA/VPA/CNL/CPL + ECH `CSI Ps X` は 2026-09-09 実装完了 & 手動 QA 緑・未タグ — F5 は当初 CSI 5 種のみで Claude Code `/diff` レイアウトが崩れたため hex dump 調査で ECH 追加要と判明、追加後解消。残る純黒 bg 描画は Ink が `48;5;16m` を明示指定する spec 通りの意図描画で bug なし。追補として DECCKM `CSI ?1` cursor keys app mode + XTVERSION `CSI >0q` 応答は同 hex dump で Ink が使用と判明した高影響シーケンスへの対応で 2026-09-09 実装完了 & 手動 QA 緑 (vim 矢印キー + printf 応答 hex 確認済み)。F2 Precision Touchpad accumulator + `SPI_GETWHEELSCROLLLINES` 尊重 + `WM_SETTINGCHANGE` 実時間反映 (`WheelOutcome` enum で NoOp/LocalScrolled/PtyForwarded を区別、Precision Touchpad の高頻度 delta で無駄 repaint を抑止) は 2026-09-09 実装完了 & 手動 QA 緑 5/5 (OS 3 行スクロール確認、Precision Touchpad 丸め落ち解消、設定変更 3→8 の実時間反映、TUI mouse tracking 内 1 notch = 1 event の xterm 互換保持、Shift+wheel bypass 動作維持)・未タグ) |
| **v0.3.0** | 複数セッション統合 UI (Sidebar + PreviewCarousel + MainTerminalContainer による 3-way 同期、N sessions 併走、Splitter drag、hover fade + gradient bar アニメーション、in-memory only; ワークスペース保存/復元は v0.3.1、cwd 追随 + Project CRUD UI は v0.3.2 へ繰延) | ✅ **実装完了 (2026-09-15、tag: `v0.3.0`)**。P0〜P3 の 5 phase 全 QA green。設計は `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`、実装計画は `docs/superpowers/plans/2026-09-14-noriba-ui-reset-p3-composition.md`、最終 QA は `docs/manual-qa-v0.3.0.md` 参照。P0〜P2.5 分は 2026-09-14 に `v0.2.2` としてまとめて tag 済み |
| **v0.3.1** | 永続化 (TOML schema `%APPDATA%\noriba\workspace.toml`、debounced save、restore) — spec §7.1 P4 | ✅ **実装完了 (2026-09-15、tag: `v0.3.1`)** |
| **v0.3.2** | Dynamic sync + Polish (cwd 追随 [別 spike 後]、Project 追加/rename/delete UI、キーボードショートカット) — spec §7.1 P5 | ✅ **実装完了 (2026-09-16、tag: `v0.3.2`)** — ただし **cwd 追随のみで着地**、Project CRUD UI は v0.3.3、キーボードショートカットは v0.3.4 に再スケジュール (roadmap-v2 §3 参照)。追加で grid render 性能改善 `v0.3.2-perf1` (未タグ、main HEAD) を 2026-09-16 に反映 |
| **v0.4.0** | リモート (SSH セッション種別、接続プロファイル、ブックマーク) | ⚠️ **Backlog へ降格 (2026-09-16、roadmap-v2 §5.1)**。SSH / fish / nushell は user demand ベースで復活判定。v0.4.0 の実スコープは roadmap-v2 §4 |
| **v0.5.0** | 探索性 UX (コマンドパレット、履歴検索、ブロック単位履歴) | |
| **v0.6.0+** | polish (アクセシビリティ、パフォーマンスチューニング、i18n、リガチャ表示) | |
| **v1.0.0** | 安定化 (docs、インストーラ、Windows Store 検討、`noribasvc` 分離の必要性を再評価) | |

v0.1.0 の実装 plan は `docs/superpowers/plans/2026-09-05-noriba-v0.1.0.md` を参照。
v0.2.0 の実装 plan は `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md` を参照
(Feature 3 = TUI アプリ対応は `docs/superpowers/plans/2026-09-07-noriba-tui-support.md`、
Feature 4 = 絵文字 cell 幅整合は `docs/superpowers/plans/2026-09-08-noriba-feature4.md`
に分割。全 5 Feature 完了 (2026-09-08、Feature 5 の commit は `a3dd969` + `770942b` + `9b3622b`)。
v0.2.1 の実装 plan は Phase 3 で `docs/superpowers/plans/<YYYY-MM-DD>-noriba-v0.2.1.md`
として作成予定。

### 11.1 リスク箇所と対策

- **Direct2D レンダラーの実装難度**: v0.0.1 で最小 PoC を通し、早期に危険を検知する。
- **ConPTY の仕様の癖** (シグナル未対応、リサイズ挙動): v0.0.1 で早期検証。
- **VT パーサの網羅性**: 早めに fuzz + vt100 corpus で堅くする。
- **IPC プロトコル進化**: `schema_version` と MessagePack で柔軟性を確保 (5.5 節参照)。

### 11.2 Backlog / 検討中

以下は将来的に取り込む可能性のある機能アイデアで、現時点では**対象バージョン
未定**。要件確定に他 Feature (特に v0.3.0 の複数タブ・ステータス表示) の
GUI 具体化を待つ必要があるものはこのセクションに置く。ロードマップ表 (§11)
に載っている確定スコープと明確に区別する。

- **Read Only モード** — キー入力の PTY 送信 (write) を止めて誤入力を防ぐ /
  スクロールバック閲覧中の stray keypress 対策 / 将来的な観覧セッション共有
  (v0.4.0 SSH) の土台。要件は (a) 何を止めるか (write / paste / mouse
  tracking 送信 / resize 通知)、(b) 有効化 UI (キーバインド / ステータス
  表示 / config) の 2 軸で分岐する。v0.3.0 の複数タブ + ステータスライン
  設計が固まってから再度 brainstorming する。対象バージョン: 未定。

## 12. 未決事項 (Open Questions)

以降のフェーズで判断・調整する事項をここに記録する。

- `Custom` シェル種別を MVP から入れるか、v0.2 に回すか。
- Scratch ワークスペースの `volatile` / `persistent` 切り替えを設定 UI で提供するか、config.toml 手編集のみとするか。
- 手動 QA マトリクスにテーマ (light / dark) の項目を追加するか。
- インストーラーを MSI / MSIX / winget / Windows Store のどれで配布するか (v1.0 に向けて調査)。
- クラッシュダンプに個人情報 (パス、環境変数) が混入しないためのフィルタ設計。

## 13. 用語集

- **noriba**: 本プロジェクトの GUI アプリケーション名。バイナリは `noriba.exe`。
- **noribasvc**: セッション管理を担うデーモン。バイナリは `noribasvc.exe`。命名は Windows サービス命名慣例 (`w3svc`, `mssqlserver` 等) に寄せた。
- **Workspace**: プロジェクトまたは Scratch 単位で束ねられる、タブ群の集合。
- **Scratch**: プロジェクトに属さないセッションを受け止める組み込みワークスペース。
- **Session**: 1 つの PTY と対応する実行実体。1 タブは (v0.1 では) 1 セッションを内包する。
- **SessionSpec**: セッション起動仕様。永続化される部分。
- **RuntimeSession**: 実行時のみ存在する PTY・grid・scrollback を含む状態。
- **ConPTY**: Windows の擬似端末 API (`CreatePseudoConsole` 等)。
- **grid diff**: 端末画面の変更セルを表現するデータ構造。IPC 出力ストリームで用いる。
