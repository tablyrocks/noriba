# Issue #107: Links: expand `~/` in clicked paths — 設計書

- **ステータス**: レビュー待ち (Reviewed with 洋一郎さん)
- **作成者**: Antigravity & 洋一郎さん
- **日付**: 2026-11-09
- **Issue**: [#107](https://github.com/tablyrocks/noriba/issues/107) (Follow-up from v0.5.19 [#3](https://github.com/tablyrocks/noriba/issues/3))
- **ブランチ**: `feat/107-expand-home-in-clicked-paths`

---

## 1. 目的と背景

v0.5.19 (#3) にて、noriba のターミナル画面上に表示されたファイルパスや URL を Ctrl+クリック (macOS では Cmd+クリック) することで、内蔵ビューアまたは OS 既定アプリで直接開くリンク機能が実装された。

しかし現在、Claude Code や各種シェル (bash, zsh, pwsh 等) が頻繁に出力する `~/notes/plan.md` や `~/.config/noriba`、あるいは単体の `~` といったチルダ記法で表現されたホームディレクトリ相対パスは、`resolve_link_path` で展開されず相対パス (`cwd` 基準) としても解釈できないため、クリックしても `File not found: ...` トーストが表示されて開くことができない。

洋一郎さんが日常的にターミナル内でエージェントやシェルを操作する際、出力された `~/` 形式のパスをクリック一発で内蔵ビューアやエクスプローラー等で開けるようにし、**コピペや手動パス入力の手間を完全に排除する** ことが本機能の目的である。

---

## 2. ゴールと非ゴール

### ゴール
1. **チルダ記法の自動展開**:
   - `~` 単体、または `~/...` / `~\...`（Windows セパレータ含む）で始まるクリック対象パスを、セッションのホームディレクトリを起点とする絶対パスへと自動展開する。
2. **OSごとのホームディレクトリ解決**:
   - **Windows / macOS**: noriba 起動時に取得・保持しているユーザーホーム (`dirs::home_dir()`) へ展開する。
   - **WSL ターミナル**: Linux 側のホームディレクトリ (例: `/home/user`) へ展開し、既存の WSL パス変換ロジック (`\\wsl.localhost\<distro>\...`) と連携させる。ただし WSL 側のホームが未確定・不明な場合はリンク化せず安全に `None` とする (`unknown → not a link`)。
3. **セキュリティ不変条件の厳格な維持**:
   - 展開後のパスに対しても、既存の `link_path_shape_ok`（不正 UNC / NT `\??\` / macOS `/net`, `/Network` 拒否）、制御文字・bidi/不可視フォーマット文字 (`has_hidden_format_char`) の排除、およびシンボリックリンク検証 (`check_symlinks_safely`) を確実に適用する。
4. **クロスプラットフォーム対応 & 回帰防止**:
   - Windows / macOS 両プラットフォームで型チェック・リントを通過し (`cargo check-win`, `cargo check-mac`)、各種シェル種別 (Windows Native, macOS, WSL) ごとの単体テスト・統合テストを整備する。

### 非ゴール
- `~otheruser/...` のような他ユーザーのホーム展開 (セキュリティおよび可搬性の観点から対象外とし、既存のパス解決ルールに任せる)。
- WSL ターミナルの Linux ホームディレクトリ自動検出の仕組み自体の刷新 (これは Issue #93 のスコープとし、本 Issue ではリンク解決関数が `home: Option<&str>` を受け取れる設計にして疎結合を保つ)。

---

## 3. 主要な設計判断 (Decisions)

| # | 項目 | 決定内容 | 理由 |
|---|---|---|---|
| **D1** | **展開対象のパターン** | `text == "~"` または `text.starts_with("~/")` または `text.starts_with("~\\")` のみ。 | `~otheruser` のような任意ユーザー指定は予期しないファイルアクセスや SMB/NTLM 漏洩リスクがあり、Claude Code やシェルが日常出力するのは自ユーザーホーム `~/` / `~\` のみであるため。 |
| **D2** | **セパレータの許容** | `/` (スラッシュ) に加えて Windows スタイルの `\` (バックスラッシュ) もサポートする。 | PowerShell や Windows ネイティブ環境の CLI で `~\foo\bar` と出力されるケースがあるため。 |
| **D3** | **関数シグネチャの拡張** | `resolve_link_path` に `home: Option<&str>` (または `&Path`) を追加する。 | `cwd` や `wsl_distro` と同様に、呼び出し元 (`noriba-gui`) が持つセッション情報を純粋ロジック層 (`noriba-viewer`) に明示的に注入し、純粋関数としてテスト容易性を最大化するため。 |
| **D4** | **WSL 環境での挙動** | WSL ターミナルで `home` が `None` の場合は `None` を返し、リンクとして扱わない。 | Issue #107 の仕様要求 (`unknown → not a link`) に厳格に準拠。推測で適当なパスを開く誤動作を完全に防止する。 |
| **D5** | **検証順序とセキュリティ** | チルダを展開した文字列を構築した上で、既存の UNC 検証・bidi 検証・Lexical 正規化を通常どおり通過させる。 | チルダ展開によって不正な UNC や不可視文字がバイパスされる抜け道を一切作らないため。 |

---

## 4. 詳細設計

### 4.1 `noriba-viewer` (`crates/noriba-viewer/src/link.rs`)

#### 1. シグネチャ変更
```rust
pub fn resolve_link_path(
    text: &str,
    cwd: Option<&str>,
    home: Option<&str>,
    wsl_distro: Option<&str>,
    is_wsl: bool,
) -> Option<PathBuf>
```

#### 2. チルダ展開ロジック (`resolve_unchecked` 内)
```rust
fn expand_tilde(text: &str, home: Option<&str>) -> Option<String> {
    if text == "~" {
        return home.map(str::to_owned);
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        let h = home?;
        let h_trimmed = h.trim_end_matches(['/', '\\']);
        let sep = if h.contains('\\') || (!h.contains('/') && cfg!(windows)) {
            "\\"
        } else {
            "/"
        };
        return Some(format!("{h_trimmed}{sep}{rest}"));
    }
    Some(text.to_owned())
}
```
- `text` が `~` で始まる場合、上記で展開を試みる。
- もし `home` が `None` でチルダ展開が必要な場合は、即座に `None` を返す。
- 展開されたパス文字列 `expanded` をもとに、以降の相対パス/絶対パス解決、WSL UNC 変換 (`wsl_to_windows`)、正規化を行う。

### 4.2 `noriba-gui` (`crates/noriba-gui/src/app/links.rs`)

`resolve_link_target_path` において、ターミナル種別に応じた `home` を取得して渡す。

```rust
pub(in crate::app) fn resolve_link_target_path(
    &self,
    tid: TerminalId,
    text: &str,
) -> Option<PathBuf> {
    let spec = self.state.find_terminal(tid)?;
    let cwd = self
        .sessions
        .get(&tid)
        .and_then(|s| s.cwd().map(str::to_owned))
        .or_else(|| spec.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()));
    let is_wsl = spec.shell.is_wsl();
    let distro = self.wsl_distros.get(&tid).map(String::as_str);

    let home = if is_wsl {
        // WSL の Linux ホームは現状未保持 (Issue #93 スコープ) のため None
        None
    } else {
        self.home_dir.as_deref().and_then(|p| p.to_str())
    };

    resolve_link_path(text, cwd.as_deref(), home, distro, is_wsl)
}
```

---

## 5. テスト計画

### 5.1 単体テスト (`crates/noriba-viewer/src/link.rs`)
1. **ローカル環境 (Windows / macOS)**:
   - `text = "~"` → `home` (`/Users/yoichiro` または `C:\Users\yoichiro`)
   - `text = "~/notes/plan.md"` → `home/notes/plan.md`
   - `text = r"~\notes\plan.md"` → `home\notes\plan.md`
   - `home = None` のとき `~/notes/plan.md` → `None`
   - `text = "~other/plan.md"` → チルダ展開されず、相対パスとして解決を試みる
2. **WSL 環境 (`is_wsl = true`)**:
   - `home = Some("/home/u")`, `distro = Some("Ubuntu")`:
     - `~/notes/plan.md` → `\\wsl.localhost\Ubuntu\home\u\notes\plan.md`
     - `~` → `\\wsl.localhost\Ubuntu\home\u`
   - `home = None` (ホーム不明):
     - `~/notes/plan.md` → `None`
     - `~` → `None`
3. **セキュリティ & 不正文字**:
   - `~/foo\u{202E}bar` (bidi 文字) → `None`
   - 制御文字を含む `~/\x1bfoo` → `None`

### 5.2 統合テスト (`crates/noriba-gui/src/app/tests/links.rs`)
- `App::activate_link` にて `~/test.md` をクリックした際、正しくプローブが走り、実在するファイルに対してビューアまたは確認モーダルが起動すること。
- WSL ターミナルで `~/test.md` をクリックした際、現状ホームが未定であればリンクとして無視されること。

### 5.3 自動化品質ゲート
- `cargo check-win`
- `cargo check-mac`
- `cargo test --workspace`
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
