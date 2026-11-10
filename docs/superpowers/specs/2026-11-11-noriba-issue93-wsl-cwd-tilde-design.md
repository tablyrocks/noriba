# 設計仕様書: WSL ターミナルのホームディレクトリ短縮表示 (`~`)

- **Issue**: [#93: Sidebar: WSL terminals' cwd is never shown with ~](https://github.com/tablyrocks/noriba/issues/93)
- **ステータス**: ドラフト（レビュー待ち）
- **日付**: 2026-11-11
- **作成者**: Antigravity & 洋一郎さん
- **対象エリア**: `area:ui`, `os:windows`, `area:terminal`

---

## 1. 目的と背景

v0.5.16 (#90, PR #91) にて、サイドバーのプロジェクト内ターミナル一覧行（`current_rows`）において、各ターミナルのカレントワーキングディレクトリ（`spec.cwd`）を表示する際、ホームディレクトリを `~` に短縮する機能（`cwd_sync::display_cwd_path(path, home)`）が導入された。

しかし現在、渡されている `home` はホスト OS（Windows）のホームディレクトリ（`dirs::home_dir()`、例: `C:\Users\yoichiro`）固定となっている。そのため、WSL ターミナルが OSC 7 等で報告してくる Linux のパス（例: `/home/yoichiro/projects/noriba`）は Windows のホームパスと一致せず、チルダ短縮されずに長いフルパスのまま表示されてしまう。

本機能の目的は、**WSL ターミナルであっても Linux 側のホームディレクトリを自動認識し、サイドバー上で綺麗に `~/projects/noriba` のように `~` 短縮表示させる** ことである。また、先行する Issue #107（ターミナル内の `~/...` リンククリック解決）においても、WSL ターミナルの Linux ホームディレクトリ取得が前提課題として整理されており、本実装によってその情報基盤を整備する。

---

## 2. ゴールと非ゴール

### ゴール
1. **WSL ターミナルのホームディレクトリ通知 & 保持**:
   - シェル統合（`bash-rcfile.sh`、`noriba-integration.zsh`）の初期化時に、シェル内の `$HOME` をエスケープシーケンス（FinalTerm 仕様準拠の `OSC 133 ; P ; home=<path>`）として noriba に通知する。
   - `noriba-terminal` の `Terminal` および `noriba-gui` の `Session` / `TerminalSpec` に `home: Option<PathBuf>` を保持・同期する。
2. **サイドバーでのターミナル個別ホーム短縮**:
   - `crates/noriba-gui/src/widget_tree/build.rs` の `current_rows` において、各 `TerminalSpec` に個別 `home` が存在する場合はそれを優先し、無ければホストの `dirs::home_dir()` をフォールバックとして `display_cwd_path` に渡す。
3. **パスセパレータの柔軟な比較 (Issue #93 関連課題)**:
   - `display_cwd_path` において、`/` と `\` の差異を吸収し、Windows 環境でスラッシュ区切りのパス（`C:/Users/...`）が報告された場合でも安全に `~` 短縮できるようにする。
4. **クロスプラットフォーム完全準拠 & 回帰防止**:
   - `cargo check-win`, `cargo check-mac`, `cargo test` をパスし、単体テスト・統合テストを整備する。

### 非ゴール
- シェル統合が無効化されている WSL ターミナルのホームディレクトリ検出（そもそも非統合時は OSC 7 cwd も送信されないため対象外とする）。
- WSL 以外のリモートターミナル（P2P messaging 等）のホームディレクトリ同期（リモート行はホスト名・ロール表示のため対象外）。

---

## 3. 主要な設計判断 (Decisions)

| # | 項目 | 決定内容 | 理由 |
|---|---|---|---|
| **D1** | **通知プロトコル** | FinalTerm / FTCS 標準のプロパティ通知形式 `OSC 133 ; P ; home=<path>` を採用する。 | noriba はすでに OSC 133 A/B/C/D/E をサポートしており、未定義サブタイプ `P` (Property) を拡張するのが最も自然で標準仕様に合致するため。 |
| **D2** | **送信タイミング** | シェル統合フックの初期化時（bash: `_noriba_bash_precmd` 初回またはファイル読込直後、zsh: `_noriba_precmd` 初回）に1回送信する。 | ホームディレクトリはセッション中に頻繁に変更されるものではないため、初回プロンプト表示時に同期すれば十分であり、描画負荷や I/O を最小化できる。 |
| **D3** | **パスのエンコーディング** | OSC 7 と同様にパーセントエンコード（`_noriba_urlencode "$HOME"`）を施して送信し、受信側の `Terminal` で既存の `percent_decode` を通す。 | 空白文字、セミコロン、日本語（マルチバイト UTF-8）等を含むユーザー名・パスであっても、エスケープシーケンスのパラメータ分割を破壊せず安全に伝送するため。 |
| **D4** | **セッション・スペックでの保持** | `Terminal` に `home: Option<String>`、`Session` に `observed_home(&self) -> Option<&str>` を追加し、毎フレームの cwd 同期ループ（`sync_terminal_cwds`）または専用の同期処理で `TerminalSpec.home` に反映する。 | `cwd` や `name` と完全に同一のライフサイクル・データフロー設計に従い、アーキテクチャの統一性を維持するため。 |
| **D5** | **セパレータ吸収** | `display_cwd_path` でのホーム先頭比較時、文字ごとに `c1 == c2 || (c1 == '/' && c2 == '\\') || (c1 == '\\' && c2 == '/')` を許容する。 | Issue #93 の指摘にある「Windows でスラッシュ表記されたパスとの不一致」を完全に解決するため。 |

---

## 4. 詳細設計

### 4.1 シェル統合スクリプト (`crates/noriba-gui/src/shell_integration/`)

#### 1. `bash-rcfile.sh`
初回プロンプト準備時（`_noriba_bash_precmd`）にて、まだホーム通知を行っていない場合に1回送信する：
```bash
if [ -z "$_noriba_saw_home" ]; then
    _noriba_saw_home=1
    _noriba_urlencode "$HOME"
    printf '\e]133;P;home=%s\e\\' "$_noriba_url"
fi
```

#### 2. `noriba-integration.zsh`
同様に `_noriba_precmd` 内で初回に1回送信する：
```zsh
if [[ -z "$_noriba_saw_home" ]]; then
    _noriba_saw_home=1
    local REPLY
    _noriba_urlencode "$HOME"
    printf '\e]133;P;home=%s\e\\' "$REPLY"
fi
```

---

### 4.2 ターミナルコア (`crates/noriba-terminal/`)

#### 1. `Terminal` 構造体 (`crates/noriba-terminal/src/terminal/mod.rs`)
```rust
pub struct Terminal {
    // 既存フィールド...
    pub(crate) home: Option<String>,
}

impl Terminal {
    pub fn home(&self) -> Option<&str> {
        self.home.as_deref()
    }
}
```

#### 2. OSC 133 パーサー (`crates/noriba-terminal/src/terminal/vt/osc.rs`)
`handle_osc_133` に `b"P"` のハンドラを追加：
```rust
b"P" => {
    // OSC 133 ; P ; home=<path> または k=home;v=<path>
    if let Some(raw) = params.get(1)
        && let Ok(s) = std::str::from_utf8(raw)
    {
        if let Some(h) = s.strip_prefix("home=").or_else(|| s.strip_prefix("Home=")) {
            // パス長上限チェック (最大 1024 バイト) & 不可視制御文字チェック
            if h.len() <= 1024 && !h.chars().any(|c| c.is_control()) {
                self.home = Some(percent_decode(h));
            }
        }
    }
}
```

---

### 4.3 GUI・状態同期 (`crates/noriba-gui/`)

#### 1. `Session` (`crates/noriba-gui/src/session.rs`)
```rust
impl Session {
    pub fn home(&self) -> Option<&str> {
        self.terminal.home()
    }

    pub fn observed_home(&self) -> Option<&str> {
        self.home()
    }
}
```

#### 2. `TerminalSpec` (`crates/noriba-gui/src/state/project.rs`)
```rust
pub struct TerminalSpec {
    pub id: TerminalId,
    pub shell: ShellChoice,
    pub name: String,
    pub cwd: Option<PathBuf>,
    pub home: Option<PathBuf>, // 新設
    pub status: TerminalStatus,
    pub messaging: Option<noriba_config::workspace::PersistedMessagingJoin>,
}
```

#### 3. CWD & Home 同期 (`crates/noriba-gui/src/cwd_sync.rs`)
`sync_terminal_cwds` 内で `session.observed_home()` が存在し、`spec.home` と異なる場合は更新する。

#### 4. `display_cwd_path` のセパレータ対応 (`crates/noriba-gui/src/cwd_sync.rs`)
`display_cwd_path` で `head` と `home` を比較する際、Windows では大文字小文字の違いに加えて、`/` と `\` を同等として比較する。

#### 5. ウィジェットツリー生成 (`crates/noriba-gui/src/widget_tree/build.rs`)
```rust
fn current_rows(state: &AppState, home: Option<&Path>) -> Vec<TerminalRow> {
    // ...
    state
        .terminal_rows(pid)
        .into_iter()
        .filter_map(|tid| {
            if let Some(spec) = state.find_terminal(tid) {
                let term_home = spec.home.as_deref().or(home);
                let cwd = spec.cwd.as_deref().map(|cwd| display_cwd_path(cwd, term_home));
                // ...
            }
        })
}
```

---

## 5. セキュリティ影響評価 (Security Impact Assessment)

| 検査項目 | 判定 | 評価・対策 |
|---|---|---|
| パイプ / ソケット / DACL | なし | 変更なし |
| コマンド実行 / 環境変数 | なし | 既存のシェル統合スクリプトからエスケープシーケンスを出力するのみであり、新規コマンド実行は行わない。 |
| P2P 暗号 / キーライフサイクル | なし | 変更なし |
| WebView / 外部リソース | なし | 変更なし |
| ターミナルストリーム / OSC パーサー | **あり** | シェルから受信するエスケープシーケンスに `OSC 133 ; P` を追加する。悪意ある巨大入力や制御文字混入を防ぐため、**最大長 1,024 バイト制限** および **制御文字 (`c.is_control()`) 拒否** を適用する。 |

**Security Review**: Required (Area: `terminal-stream`, `shell-integration`)

---

## 6. テスト・検証戦略

1. **`noriba-terminal` 単体テスト**:
   - `OSC 133 ; P ; home=/home/testuser` をパースし、`terminal.home()` が `Some("/home/testuser")` になること。
   - パーセントエンコードされたパス（マルチバイト日本語等）が正しくデコードされること。
   - 1,024 バイト超過や制御文字を含む不正入力が安全に無視されること。
2. **`noriba-gui` 単体テスト**:
   - `display_cwd_path` が `/` と `\` が混在する Windows パス（`C:/Users/foo/bar` と `C:\Users\foo`）でも `~\bar` に短縮すること。
   - WSL パス（`/home/user/work`）と Linux ホーム（`/home/user`）で `~/work` に短縮されること。
   - `sync_terminal_cwds` で `Session::observed_home` が `TerminalSpec.home` に反映されること。
3. **`widget_tree` 統合テスト**:
   - `TerminalSpec.home` が設定された WSL ターミナルの行で、二次テキスト（secondary text）が `~/...` 形式で生成されること。
4. **クロスプラットフォーム検証**:
   - `cargo check-win`
   - `cargo check-mac`
   - `cargo test --workspace`
