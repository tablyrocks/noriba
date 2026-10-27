# AI エージェントプロファイル自動検知とターミナル即時起動 — 設計書 (Spec)

> 2026-10-27: この機能は v0.5.24 (#127) で撤回された。設計書 [`2026-10-27-noriba-issue127-remove-agent-profiles-design.md`](2026-10-27-noriba-issue127-remove-agent-profiles-design.md) を参照。

- 日付: 2026-10-26
- 関連仕様:
  - [`2026-09-16-noriba-roadmap-v2.md`](2026-09-16-noriba-roadmap-v2.md) §3.4（Unified shell launch）
  - [`2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md`](2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md)（シェルピッカー設計）
  - [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](2026-10-24-noriba-issue112-osc7501-program-status-design.md)（エージェントステータス連携）
- 状態: 洋一郎さん承認済み (Approved)

---

## 1. 目的と背景

### 1.1 背景
noriba は現在、プロジェクト内に 1 つ以上のターミナルを開くワークスペースモデルを採用している。Windows では `Ctrl+Shift+T` や `+` ボタンを押すとシェルピッカー（`PS 5`, `PS 7`, `WSL`）が表示され、macOS ではログインシェルが即時起動する。

しかし、実際の日常開発ユースケースの 9 割以上は**「ターミナルを開いた後に何らかのコード生成 AI エージェント（Claude Code や Antigravity CLI 等）を起動する」**という作業に集中している。そのため、ターミナルを開くたびに毎回 `claude` や `agy` といったコマンドを手打ちすることが求められ、日々の開発において大きなストレス要因となっていた。

さらに、ユーザー環境やプロジェクトごとに「PowerShell 7 で Claude Code を動かす」「WSL2 で Antigravity CLI を動かす」といった**「シェル環境 × エージェント」の固定的な組み合わせ**が存在する。

また、既存の noriba のシェルピッカーは Windows 向けに `PS 5`, `PS 7`, `WSL` の 3 つを固定でハードコードして表示しているため、WSL や PS7 を導入していないユーザーにとっては存在しない無効な選択肢が混ざるという課題もあった。

### 1.2 目的
noriba を AI ネイティブなターミナルへと進化させ、初回起動時からユーザー環境に実在するシェルと AI エージェントを自動検知して**「エージェント名 (シェル環境)」**のプロファイル一覧を提供し、キー 1 つで即座にエージェントセッションを起動・終了できるストレスフリーな UX を実現する。

---

## 2. ゴールと非ゴール

### 2.1 ゴール
1. **ゼロコンフィグでの自動検知＆プロファイル生成**:
   - `settings.toml` にプロファイルが未定義の場合、初回起動時にバックグラウンドで実在するシェル（PS5, PS7, WSL 各ディストロ, Login Shell）と AI エージェント（Claude Code, Antigravity CLI, Codex CLI）を自動検知し、組み合わせプロファイルを生成して `settings.toml` に保存する。
   - 実在しないシェルやエージェントは候補に含めない。
2. **ピッカーでの 1 打鍵起動**:
   - `Ctrl+Shift+T` や `+` ボタンで開くピッカーに、エージェントプロファイルを上位、素のシェルを下位に配置し、数字キー（`1`〜`9`）の 1 打鍵で目的のエージェントを即時起動する。
3. **エージェントライフサイクル連動**:
   - エージェントが正常終了（exit code 0）した際、ターミナルセッションを自動的に Close して無駄なタブを残さない。
4. **いつでも再検知（Re-detect）**:
   - ピッカーから `R` キー等で再検知を実行し、新しくインストールされたエージェントの組み合わせを差分追加できる。
5. **UI 非ブロッキングと堅牢性**:
   - 自動検知のすべてのファイル I/O および外部コマンド実行をバックグラウンドスレッドで行い、検知中にキーが押された場合でも安全にローディング表示を行う。

### 2.2 非ゴール
- 独自のエージェント専用プロトコルや GUI ウィジェットの新規開発（既存の PTY / VT / OSC 7501 インフラをそのまま活用する）。
- 自動検知対象外の未知ツールの全自動推測（設定ファイルの編集により任意のコマンドを自由に追加可能とする）。

---

## 3. 決定事項 (洋一郎さんとの合意)

| # | 論点 | 決定内容 |
|---|---|---|
| 1 | 起動トリガーの方式 | ピッカー統合型（専用ショートカットキーは設けず、ピッカーから 1 打鍵で選ぶ）。 |
| 2 | プロファイルモデル | 「シェル環境 × エージェント」の組み合わせ（例: PowerShell 7 で Claude Code、WSL2 で Antigravity CLI）。 |
| 3 | 設定管理アプローチ | **アプローチ A (設定ファイル自動生成＆追記型・SSOT方式)**。初回自動検知で `settings.toml` に保存し、ユーザー編集および再検知による追記を可能にする。 |
| 4 | プロファイル表示名順序 | **エージェント名先行型**: `Claude Code (PowerShell 7)`, `Antigravity CLI (WSL: Ubuntu)`。 |
| 5 | エージェント終了時の挙動 | **ターミナルも一緒に閉じる（専用プロセス型）**。エージェント正常終了時はタブが自動 Close する。 |
| 6 | シェルの自動検知 | PS5 / PS7 / WSL もハードコードせず、マシンに実在するものだけを自動検知して提供する。 |
| 7 | 初期検知レースコンディション | スキャン完了前に `Ctrl+Shift+T` が押された場合は、ピッカーに「Detecting available shells & agents...」と表示し、完了次第クリーンな実在リストへ昇格する。 |

---

## 4. アーキテクチャとデータ構造

### 4.1 プロファイル構造体 (`noriba-config`)
`crates/noriba-config/src/profile.rs` を新設し、プロファイルを定義する。

```rust
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::workspace::PersistedShellChoice;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// 内部識別用 UUID（設定ファイルでの記述時は省略可能）
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,

    /// ピッカー等で表示される名前（例: "Claude Code (PowerShell 7)"）
    pub name: String,

    /// ベースとなるシェル種別
    pub shell: PersistedShellChoice,

    /// 実行するコマンドライン（None の場合は通常の対話シェル）。
    /// 引数ごと 1 文字列で書く (例: "claude --resume")。3 つの起動経路
    /// (PowerShell -Command / wsl.exe -- / $SHELL -l -c) はいずれも 1 文字列を
    /// シェルに渡すので、別個の args リストは持たない (Gate 2 S4 で削除)。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}
```

### 4.2 設定スキーマの拡張 (`SettingsState`)
`crates/noriba-config/src/settings.rs` の `SettingsState` に `profiles` を追加する。

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsState {
    // ... 既存フィールド ...
    #[serde(default)]
    pub profiles: Vec<Profile>,
}
```

### 4.3 ワークスペース永続化との連携 (`PersistedTerminalSpec`)
ターミナル復元時やセッション情報のために、`PersistedTerminalSpec` に `profile_id: Option<Uuid>` および `command: Option<String>` を追加し、ウィンドウ再起動後も同一のプロファイル状態を保持できるようにする。

復元の挙動 (2026-10-26 Gate 2 S6 で決定): `command` を持つ端末は、復元時にそのコマンドを同じシェル・同じ cwd で再起動する (`boot_spawn::pty_spec_for` が `agent_pty_spec` を使う)。つまり終了時に Claude Code が動いていたタブは、再起動後も Claude Code が立ち上がった状態で戻る。会話そのものは再現されない (エージェント側の `--resume` 等を `command` に書けば継続できる)。

---

## 5. 自動検知エンジン (`noriba-gui::detect`)

### 5.1 ディレクトリ構成
```text
crates/noriba-gui/src/detect/
├── mod.rs         // 自動検知オーケストレーター、プロファイル合成、マージ
├── probe.rs       // PATH / コマンド探索の抽象トレイト（テスト Seam）
├── windows.rs     // Windows 固有のシェル & エージェント走査
└── macos.rs       // macOS 固有のシェル & エージェント走査
```

### 5.2 検知対象とロジック

#### 1. シェルの走査
- **Windows**:
  - `PowerShell 7`: PATH 上の `pwsh.exe`、または標準インストールパス（`%ProgramFiles%\PowerShell\7\pwsh.exe` 等）の存在確認。
  - `PowerShell 5`: `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` の存在確認。
  - `WSL`: `wsl.exe -l -q`（UTF-16LE 出力をパース）を実行し、登録されているディストロ名の一覧を取得。
- **macOS**:
  - `Login Shell`: `SHELL` 環境変数、または `/bin/zsh` / `/bin/bash`。

#### 2. AI エージェントの走査
対象エージェント定義:
- `claude` -> `"Claude Code"`
- `agy` -> `"Antigravity CLI"`
- `codex` -> `"Codex CLI"`

探索手順:
- **Windows ホスト側**:
  - PATH ディレクトリ群から `claude.cmd`, `claude.exe`, `agy.exe`, `codex.cmd`, `codex.exe` 等を探索。
- **WSL 各ディストロ内**:
  - 列挙されたディストロに対し、`wsl.exe -d <distro> -- sh -c "command -v <cmd>"` を実行（タイムアウト 2 秒）。
- **macOS Login Shell 側**:
  - ログインシェル環境の PATH から各コマンドを探索。

### 5.3 プロファイル合成ルール
1. **エージェントプロファイル（優先配置）**:
   - 検知されたエージェントとシェルの組み合わせを作成。
   - 表示名: `"{Agent Name} ({Shell Name})"`
   - 並び順: Claude Code -> Antigravity CLI -> Codex CLI の順で、各シェル（PS7 優先、次に WSL、PS5）と組み合わせる。
2. **プレーンシェルプロファイル（下位配置）**:
   - 検知されたシェル単体（`command = None`）。
   - 表示名: `"{Shell Name}"`（例: `"PowerShell 7"`, `"WSL: Ubuntu"`）

### 5.4 非同期スレッドと UI 保護
- `settings.toml` に `profiles` が空の場合、またはピッカーから「再検知」がトリガーされた場合、バックグラウンドスレッドで検知を実行する。
- UI スレッドは一切ブロックしない。
- 検知完了時、noriba の `WakeFn`（`WM_NORIBA_WAKE`）を通じて UI スレッドに完了が通知され、`settings.toml` に自動保存されるとともにピッカーの状態が更新される。

---

## 6. UI/UX とピッカー操作

### 6.1 ピッカーモーダル (`ModalForm::ShellPicker`)
- タイトル: `"New Terminal"`
- 候補リスト:
  - `1`: `Claude Code (PowerShell 7)`
  - `2`: `Antigravity CLI (WSL: Ubuntu)`
  - `3`: `Codex CLI (PowerShell 7)`
  - `4`: `PowerShell 7`
  - `5`: `WSL: Ubuntu`
- 操作:
  - `1`〜`9`: 対応するプロファイルを 1 打鍵で即座に起動。
  - `↑` / `↓` + `Enter`: ハイライト選択して起動。
  - マウスクリック: 行番号 (`WidgetAction::ShellPickerButton(idx)`) をモーダルが持つ profiles で解決する (profiles が空のときだけ旧 PS 5 / PS 7 / WSL リスト)。
  - `R`: 環境の再検知（Re-detect）を実行。
  - `Esc`: ピッカーを閉じる。

### 6.2 スキャン中のローディング表示
初回起動直後などで検知が進行中に `Ctrl+Shift+T` が押された場合:
- ピッカーを開き、中央に `"Detecting available shells & agents..."` を表示する。
- バックグラウンド検知が完了した瞬間に候補リストへスムーズに切り替わる (`App::sync_open_shell_picker`: 開いているモーダルの profiles / detecting を差し替え、行数が変わればネイティブ窓も新しいサイズで作り直す)。`R` 押下時も同じ経路で "Detecting..." に切り替わる。
- `Esc` でいつでもキャンセル可能。

---

## 7. PTY 起動とライフサイクル

### 7.1 PTY コマンドの組み立て
(2026-10-26 ドッグフーディングで補正: 素のシェルは既存の起動経路と完全に同一でなければならない。独自に組むと UTF-8 コンソール設定 / shell integration (OSC 7・133) / `-NoExit` / WSL ディストロ指定が抜け落ちる。)

- **コマンドなし (素のシェル)**: `App::launch_spec` (既存の `ShellChoice::to_pty_spec`) をそのまま使う。PowerShell の UTF-8 設定と `-NoExit`、shell integration hook、WSL の `-d <distro>` と `--exec sh -c <wrapper>` は従来通り。`last_spawned_shell` も記録する。
- **コマンドあり (エージェント)**: `agent_pty_spec` でシェルの中でコマンドを実行し、コマンド終了と同時にシェルも終了させる (hook は入れない: エージェントがプロンプトを出さないため。Claude Code の状態は OSC 7501 で届く)。
  - **PowerShell 7 / 5**: `pwsh.exe -NoLogo -Command "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8; <command>"` (`-NoExit` なし。UTF-8 設定はコンソール単位なので子プロセスの node.exe にも効く)
  - **WSL**: `wsl.exe [--cd <cwd>] [-d <distro>] -- <command>`
  - **macOS Login Shell**: `$SHELL -l -c "<command>"`

### 7.2 終了ライフサイクル
- エージェントが正常終了（exit code 0）した場合:
  - noriba の `exit_reap.rs`（`ExitDecision::Close`）に基づき、ターミナルが自動的に Close される。
- 異常終了時:
  - `ExitDecision::Dead` となり、クラッシュトーストが表示され、エラー内容を確認できる。

---

## 8. テスト戦略とクロスプラットフォーム配慮

### 8.1 ハーメチックテスト (Hermetic Testing)
- `Probe` トレイトにより、PATH 走査やプロセス実行をモック可能にする。
- 単体テストで以下のケースを完全に網羅する:
  1. PS7 と Claude Code が存在する環境のプロファイル生成
  2. WSL ディストロと各エージェントの組み合わせ生成
  3. エージェントが一切存在せずシェルのみが存在する場合の生成
  4. 新規エージェント検出時の設定ファイル差分マージ（既存の独自プロファイルを破壊しないこと）
  5. スキャン中の状態遷移とピッカーの描画

### 8.2 クロスプラットフォーム検証 (Directive 5)
- enum バリアントの cfg-gate は禁止。`Profile` は全ターゲット共通型とする。
- `cargo check-win` および `cargo check-mac` の両方で warnings ゼロをパスすること。
- Windows 実機での実エージェント起動・終了テスト。
