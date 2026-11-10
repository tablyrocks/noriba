# noriba Issue #50 設計: System テーマモード (OS の Dark / Light 設定への自動追従) [v0.5.37]

- 日付: 2026-11-10
- バージョン: `v0.5.37`
- 分類: Architectural (spec → plan → 実装)
- ブランチ: `feature/issue-50-system-theme-mode`
- 関連: GitHub Issue #50, roadmap §5.3, [`2026-10-09-noriba-v0.5.3-app-themes-design.md`](2026-10-09-noriba-v0.5.3-app-themes-design.md), Issue #158 (タスクバー・ステータスアイコン)
- 完了の条件: Gate 1 (両 OS の `cargo check-win` / `cargo check-mac` / `cargo test --workspace` / `cargo clippy` / `cargo xtask qa run`) + Gate 2 (レビュー)。

---

## 0. 目的と前提

**目的 (2026-11-10 洋一郎さん談・Issue #50)**:
OSの外観設定 (Windows のアプリモード、macOS の System Appearance) に合わせて、noriba のテーマ (Light / Dark) を自動で同期・切り替えできるようにする。

**うまくいった状態**:
1. 新規インストール時および `mode` 未指定時のデフォルト動作が `System` になり、初回起動からOSの外観に合わせて自動で最適なテーマ (Light / Dark) で起動する。
2. 設定画面 (Terminal Settings の Appearance タブ) で `[☀ Light]` `[☾ Dark]` `[💻 System]` の3つの選択肢から自由に選択でき、Save すると正しく反映・保存される。
3. `System` モード選択時、OS側で外観 (Dark ⇔ Light) を切り替えると、即座に noriba のテーマ (パレット、ウィンドウ枠クローム、シャドウ) が完全イベント駆動で滑らかに切り替わる。
4. 本格実装の前に、まず `noriba-gallery` で `System` モードの外観解決・動作を確認できる。

**前提となる事実 (コードベース調査)**:
- `crates/noriba-config/src/appearance.rs`:
  - `ThemeMode` は現在 `Light` と `Dark` の2値。
  - `AppearanceSettings` のデフォルトは `Sky` + `Light`。
  - デシリアライズは lenient で、未知の文字列が来ても全体を隔離せずデフォルト値へフォールバックする設計。
- `crates/noriba-gui/src/platform/`:
  - **Windows**: Issue #158 で `WM_SETTINGCHANGE` の受信、`"ImmersiveColorSet"` 判定 (`names_immersive_color_set`)、レジストリ読み取り (`RegGetValueW`) の基盤が `taskbar_theme.rs` および `wnd_proc.rs` に実装済み。アプリのモードは `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` の `AppsUseLightTheme` (0=Dark, 1=Light)。
  - **macOS**: `status_item.rs` にて `NSApp.effectiveAppearance()` / `bestMatchFromAppearancesWithNames:` による Dark Aqua / Aqua 判定コードが実装済み。
- `crates/noriba-gui/src/app/appearance.rs`:
  - `apply_theme(&mut self, theme: AppTheme)` が唯一のテーマ変更窓口。パレット差し替え、シャドウ再ベイク、`set_dark_chrome`、画面再描画を一括処理する。

---

## 1. 決定事項 (2026-11-10 洋一郎さんとのブレインストーミング)

| # | 論点 | 決定内容 |
|---|---|---|
| D1 | 既定のテーマモード | **`System`** (初回起動時や未設定時は OS の外観設定に追随) |
| D2 | テーマコンセプトとの関係 | **同一コンセプトのまま Light / Dark が自動追従** (例: `Sky` を選んで `System` の場合、OS に応じて `Sky-Light` ⇄ `Sky-Dark` が切り替わる) |
| D3 | 設定ダイアログの表記 | **`[☀ Light]` `[☾ Dark]` `[💻 System]`** (既存トーンに合わせたラップトップアイコン `\u{1F4BB}`) |
| D4 | 設定ダイアログのプレビュー | **`System` 選択時は現在の OS 実効外観 (Light または Dark) の配色でリアルタイム表示** |
| D5 | アーキテクチャ | **アプローチ 1 (イベント駆動 & ThemeMode 拡張)**。ポーリングは行わず、OS の設定変更シグナルを受け取って低オーバーヘッドで切り替える |
| D6 | 開発・検証順序 | **最初に `noriba-gallery` で動作・外観を確認できるようにし、その後に `noriba-gui` 本格実装へ進む** |

---

## 2. アーキテクチャとデータモデル

### 2.1 `noriba-config` の拡張

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConcreteThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn id(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]
            .into_iter()
            .find(|m| m.id() == id)
    }

    /// OSの外観（dark かどうか）を元に具象モード (Light / Dark) を決定する
    pub fn resolve(self, os_is_dark: bool) -> ConcreteThemeMode {
        match self {
            ThemeMode::System => if os_is_dark { ConcreteThemeMode::Dark } else { ConcreteThemeMode::Light },
            ThemeMode::Light => ConcreteThemeMode::Light,
            ThemeMode::Dark => ConcreteThemeMode::Dark,
        }
    }
}
```

- `settings.toml` へのシリアライズ / デシリアライズ:
  - `"system"` / `"light"` / `"dark"` をサポート。
  - 未知の値は `ThemeMode::System` にフォールバック (`tracing::warn!` 出力)。

### 2.2 `noriba-gallery` での解決とプレビュー (Phase 1)

- `Palette::for_concrete_theme(concept: ThemeConcept, mode: ConcreteThemeMode)` または `AppTheme::resolve` に対応。
- `noriba-gallery` の起動引数 `--theme <concept>-<mode>` において、`<mode>` に `system` が指定可能になる (例: `--theme sky-system`)。
- 引数なし起動のデフォルト時 (`AppTheme::default()`)、OS の外観を自動検出して初期パレットを構築。
- gallery の UI で `System` モード選択時の外観切り替えやトークン解決を確認可能にする。

### 2.3 プラットフォーム固有の OS 外観検知・購読 (`noriba-gui`) (Phase 2)

#### Windows
1. **起動時の検出**:
   `taskbar_theme.rs` のパターンに準じ、`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` の `AppsUseLightTheme` (DWORD) を読み取るヘルパー `os_apps_use_dark() -> bool` を追加。
   - `0`: Dark
   - `1` (またはキー不在): Light
2. **実行時イベント購読**:
   `wnd_proc.rs` の `WM_SETTINGCHANGE` ハンドラにて、`names_immersive_color_set(lparam)` が true の場合に最新の `os_apps_use_dark()` を取得し、前回の値から変化があれば `App::on_os_theme_changed` を呼び出す。

#### macOS
1. **起動時の検出**:
   `[NSApp effectiveAppearance]` の `bestMatchFromAppearancesWithNames:` で Dark Aqua か判定するヘルパー `os_appearance_is_dark() -> bool` を実装。
2. **実行時イベント購読**:
   `NSApplicationDidChangeEffectiveAppearanceNotification` を購読し、通知受信時にメインスレッドで `App::on_os_theme_changed` を呼び出す。

#### Platform Seam (テスト用モック)
- テスト実行環境 (`Window::create_test` 等) ではプラットフォームの生 API をバイパスし、任意の `os_is_dark` を設定・シミュレートできるように設計する。

### 2.4 設定ダイアログ (Appearance タブ)

- `crates/noriba-gui/src/state/modal/view_build.rs`:
  - `theme_modes` に `(ThemeMode::System, "\u{1F4BB} System")` を追加。
  - 3 つのボタン (`Light`, `Dark`, `System`) を均等レイアウト。
- `crates/noriba-gui/src/state/modal/terminal_settings/input.rs`:
  - 左右矢印キーによるフォーカス移動で、`Light ⇄ Dark ⇄ System` を順繰りに巡回。
- タイルプレビュー:
  - `state.app_theme.mode == ThemeMode::System` の場合は、`os_is_dark` に応じた具象パレットを生成してタイルのストリップ色を表示。

---

## 3. 実装・検証フェーズ計画

```mermaid
flowchart TD
    A["Phase 1: noriba-config & noriba-gallery"] --> B["洋一郎さんによる gallery での外観・動作確認"]
    B --> C["Phase 2: noriba-gui 本格実装 (OS検知・ライフサイクル・設定UI)"]
    C --> D["Phase 3: クロスターゲット検証 & Dual-Gate QA"]
```

### Phase 1: `noriba-config` & `noriba-gallery`
1. `noriba-config`: `ThemeMode::System` の追加、デフォルト値変更、serde 更新、単体テスト。
2. `noriba-gallery`: `System` モードの解決、OS外観検出による起動サポート。
3. 洋一郎さんに `cargo run -p noriba-gallery` でご確認いただく。

### Phase 2: `noriba-gui` 本格実装
1. OS外観判定関数の追加 (Windows: `AppsUseLightTheme`, macOS: `effectiveAppearance`).
2. OSイベント購読の配線 (Windows: `WM_SETTINGCHANGE`, macOS: 外観通知).
3. `App::on_os_theme_changed` の実装と動的テーマ切り替え (`apply_theme`).
4. Terminal Settings モーダル Appearance タブの 3 択化 & キーボード操作対応.
5. 自動テスト (単体テスト、イベントハンドリングテスト).

### Phase 3: 品質検証
1. `cargo check-win` & `cargo check-mac`
2. `cargo test --workspace`
3. `cargo clippy --workspace --all-targets -- -D warnings`
4. `cargo fmt --all --check`
