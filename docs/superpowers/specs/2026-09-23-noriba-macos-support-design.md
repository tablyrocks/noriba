# noriba macOS 対応 設計検討書 (macOS Support Design Doc)

**作成日:** 2026-09-23 (2026-09-24 Claude Code review 反映により v2 revise)  
**対象バージョン:** Backlog (マイルストーン未定 / 将来の機能拡張)  
**Status:** Draft v2 (Claude Code review 反映済み、洋一郎さん最終レビュー待ち)  
**進捗 (2026-09-28 追記):** mac.0 (PoC) / mac.1a / mac.1b / mac.2 / **mac.3 (GUI コア統合) 完了**。Phase 3 (本書 §Phase 3) の GUI・ウィジェット・IME 統合は mac.3 で実施済み — 入力は Windows と共有の `InputRouter` (VK + `MOD_*` を共通語) 経由とし、本書 §2.4 の `NSEvent → noriba-input::Key` 案から変更した (mac.3 spec D7 / D13)。Cmd 主体ショートカット / `NSMenu` / 永続化は mac.4。詳細は [`2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) と roadmap v2 §3.22。  
**進捗 (2026-09-29 追記):** **mac.4 (Cocoa UX + IME 発展) 完了**。Phase 4 のうち OS 統合部分 (Cmd 主体ショートカット [`ShortcutScheme` で Windows `Ctrl+Shift+X` と 1:1]、Option as Meta、`NSMenu` [本書 §Phase 3 の File / Help メニュー案は採らず noriba / Shell / Edit / View / Window の 5 本]、⌘Q / Dock / ログアウトの安全終了、`~/Library/Application Support/noriba/` への永続化とウィンドウジオメトリ復元、Finder D&D [POSIX バックスラッシュ方式]、IME 文節表示) は mac.4 で実施済み。配布基盤 (.app・ad-hoc 署名・build CI) は mac.6。詳細は [`2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md`](2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md) と roadmap v2 §3.24。  
**進捗 (2026-09-30 追記):** **mac.5a (Feature parity — OS 境界) 完了**。本書の Phase 4 残り (シェル統合・電源・ベル・クラッシュ診断・multi-monitor) を mac.5a で実施 — シェル統合は本書の rcfile 流用案ではなく zsh `.zshenv` shim + bash login エミュレート (`PtySpec.env` 追加、hook dir を両 OS 共通化)、クラッシュ診断は Mach exception ports ではなく async-signal-safe な signal handler (`TriggerKind::Signal`、minidump 相当は OS の `.ips` に委任)。描画系 (partial redraw / 遮蔽 / `CAMetalDisplayLink` / shadow / SF Mono) は mac.5b。QA で判明した既存の VT scroll region 未実装 (macOS の vim / less / htop / tmux がスクロールしない) は v0.4.14 相当の別ブランチ修正として mac.5b の前に対応。詳細は [`2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md) と roadmap v2 §3.25。  
**Author:** 洋一郎さん (方針決定) + Antigravity (起草 v1) + Claude Code (v2 review revision)

**関連ドキュメント:**
- 上位 roadmap: [`2026-09-16-noriba-roadmap-v2.md`](2026-09-16-noriba-roadmap-v2.md) §5.4
- コア設計: [`2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)
- UI アーキテクチャ決定: [`2026-09-11-noriba-ui-architecture-decision.md`](2026-09-11-noriba-ui-architecture-decision.md)
- レンダリング層準備設計: [`2026-09-12-noriba-render-layer-prep-design.md`](2026-09-12-noriba-render-layer-prep-design.md)
- プラットフォーム層リファクタ設計: [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](2026-09-21-noriba-v0.4.5-refactoring-design.md)
- v0.4.7 省電力設計: [`2026-09-23-noriba-v0.4.7-power-optimization-design.md`](2026-09-23-noriba-v0.4.7-power-optimization-design.md) — window state / power source の Win32 依存部を macOS 側でどう置換するかの参照点

---

## 1. 前提と基本方針

### 1.1 目的
`noriba` は Windows ネイティブのターミナルとして、Direct2D / DirectWrite による低遅延・高精細レンダリング、ConPTY 統合、IMM32 による日本語入力などを極めて高い完成度で提供してきた。  
本ドキュメントは、この妥協なきネイティブ品質と軽快な操作性を **macOS** 環境へ展開するための全体設計とタスクの洗い出しを行うものである。

### 1.2 コア原則 (Design Principles)

1. **Metal + CoreText の採用 (アプローチA: ネイティブ最優先)**
   - クロスプラットフォーム抽象ライブラリ (wgpu や Skia 等) を挟まず、macOS 純正の **Metal** および **CoreText** を直接使用する。
   - **理由:** Windows 版が Direct2D/DirectWrite に特化して最高の描画性能・省電力・フォント美しさを実現したのと同様に、macOS でも OS 最適化の恩恵を最大限に引き出すため。
2. **Apple Silicon 専用 (aarch64-apple-darwin)**
   - サポート対象は Apple Silicon (M シリーズチップ) のみに絞り、Intel Mac (`x86_64`) はサポート対象外とする (§6 Non-goals 参照)。
   - **理由:** 将来的な macOS のサポート動向、バイナリサイズ削減、ビルド時間の短縮、および検証・保守コストを最小化するため。
3. **AppKit (Cocoa) ネイティブ ウィンドウ管理 (`platform/macos`)**
   - v0.4.5 で新設された `crates/noriba-gui/src/platform/` 抽象化に則り、`platform/windows` と対称となる `platform/macos` を実装する。
   - `NSApplication`, `NSWindow`, `NSView` を Rust から制御し、macOS ネイティブの挙動 (スムーズなリサイズ、Retina 解像度対応、メニューバー統合) を実現する。
4. **コアロジックの再利用対象を明確化**
   - **共通コード (無変更で再利用):** VT パーサ/バッファ (`noriba-terminal`)、キー入力コーデック (`noriba-input`, pure Rust)、Taffy による flexbox レイアウト (`noriba-gui/src/widget_tree`)、モーダル状態管理 (`noriba-gui/src/state`)、設定スキーマ (`noriba-config`)、および `noriba-gallery` の**データ構造・トークン (Palette, Typography, Radius, Elevation)** と widget 形状構造体 (Sidebar, PreviewCard 等)。
   - **プラットフォーム別に impl block を追加:** `noriba-gallery` の各プリミティブ (`RoundedRect`, `Text`, `Icon`, `ElevationShadow`, `FocusRing` 等) は Direct2D 型を直接扱う `#[cfg(target_os = "windows")]` gated impl block を持つため (v0.4.5 で確立された pattern)、macOS 側の **Metal ベース impl block を並行して用意する必要がある** (詳細 §2.1.5)。
   - **プラットフォーム別に完全新設:** `noriba-render` の Metal backend、`noriba-gui/src/platform/macos/`、`noriba-pty` の Unix backend ラッパー、macOS 用 shell/config パス解決。

---

## 2. クレート別 詳細要件 & タスク洗い出し

### 2.1 `noriba-render` (描画エンジン)
**現状:** `crates/noriba-render/src/{device,frame,swapchain,text,grid_painter}.rs` すべてが Direct2D / DirectWrite / DirectComposition / DXGI 型を直接扱う (crate `Cargo.toml` の `[target.'cfg(target_os = "windows")'.dependencies]` に `windows` の各 Direct2D/DirectWrite feature を要求)。  
**変更方針:** 描画インターフェースのトレイト化と Metal バックエンドの新設。

- **インターフェース抽象化:**
  - 描画コンテキスト (`RenderBackend` / `RenderContext`) トレイトを定義し、Direct2D / Metal 双方の実装を差し込む形にする。
  - テキスト計測・グリフ生成 (`TextLayoutEngine` / `FontMetrics`) トレイトを定義。DirectWrite (`IDWriteTextLayout`) と CoreText (`CTLine` / `CTRun`) を実装として持たせる。
  - 現状 API surface で `noriba-gui` 側に露出している Direct2D 型 (`D2D1_COLOR_F`, `D2D_RECT_F`, `Matrix3x2`) は trait 越しに隠蔽できる形へリファクタする — これは Phase 1 単独で相応の工数を要する (§4 参照)。
- **Metal レンダラー実装 (`backend/metal/`):**
  - `MTLDevice`, `MTLCommandQueue`, `CAMetalLayer` の初期化。
  - 背景色スパン、選択範囲、カーソル、モーダル Scrim の矩形描画シェーダー (MSL: Metal Shading Language)。
  - グリフアトラスキャッシュ (グリフビットマップをテクスチャへキャッシュしてインスタンシング描画)。
  - `MTKView` は使わず `NSView + CAMetalLayer` を直接扱う (トップレベル制御を確保、`NSTextInputClient` プロトコル実装の自由度を保つ)。
- **CoreText 統合 (`backend/coretext/`):**
  - `CTFont`, `CTLine`, `CTRun` を用いた文字幅計測およびグリフパス取得。
  - CJK 全角・絵文字 (Apple Color Emoji) のワイド文字メトリクス判定。CoreText 側のメトリクスと `noriba-terminal` (`unicode-width`) 側の判定食い違いは Phase 2 で早期検証。
  - サブピクセルアンチエイリアシングの調整。

### 2.1.5 `noriba-gallery` の Metal 描画実装

`noriba-gallery` は v0.4.5 で「データ構造・トークン (any target) + Direct2D 描画 impl (`#[cfg(target_os = "windows")]` gate)」の 2 層構造に整理された。macOS 対応には後者の Metal 版が必要:

- **対応対象ファイル (grep 済み):** `crates/noriba-gallery/src/{fonts.rs, primitives/{rounded_rect,text,icon,icon_button,elevation_shadow,focus_ring,mod}.rs, widgets/*/{win_impl,draw}.rs}` の Direct2D-typed `impl` block と 1:1 対称の `#[cfg(target_os = "macos")]` block を追加。
- **共通利用箇所:** トークン (`Palette`, `Typography`, `Radius`, `Elevation`) と widget shape 構造体 (`Sidebar`, `PreviewCard`, `MainTerminalContainer`, `PreviewCarousel`, ...) は現状のまま再利用可能。
- **描画は §2.1 の `RenderBackend` trait を消費する形で書く** ので、gallery が直接 Metal API を叩くのではなく、`noriba-render::backend::metal` に用意した描画プリミティブを経由する。v0.4.5 の layering (`noriba-gallery` → `noriba-render`) を macOS でも守る。

### 2.2 `noriba-gui` (GUI & プラットフォーム層)
**現状:** Win32 API (`CreateWindowExW`, `wnd_proc`, `IMM32`, `WINDOWPLACEMENT`, `SetTimer`)。v0.4.5 以降は `crates/noriba-gui/src/platform/windows/{mod,wnd_proc,input,timer,geometry,tests}.rs` に閉じ込め済み。`platform/mod.rs` は `#[cfg(target_os = "windows")] pub mod windows; pub use windows::*;` の形。  
**変更方針:** `crates/noriba-gui/src/platform/macos/{mod,event_loop,input,timer,geometry,ime,menu,dnd,tests}.rs` を新設し、`platform/mod.rs` の `pub use` を cfg 分岐で追加。

- **ウィンドウ & イベントループ:**
  - `NSApplication`, `NSWindow`, `NSView` のライフサイクル管理 (`objc2` または `raw-window-handle` 経由 — Open Question §5.1)。
  - **`CAMetalDisplayLink` (macOS 14+)** を用いた 60/120Hz (ProMotion) アニメーション駆動。`CVDisplayLink` は macOS 14 で deprecated のため不採用 (Apple Silicon 専用 = macOS 14+ 前提のため問題なし)。
- **日本語 / CJK IME (最重要):**
  - `NSTextInputClient` プロトコルを `NSView` に実装。
  - `hasMarkedText`, `markedRange`, `selectedRange`, `setMarkedText:selectedRange:replacementRange:` 等のハンドリング。
  - 変換中文字列のインライン描画、および候補ウィンドウのキャレット位置追従 (`firstRectForCharacterRange:actualRange:`)。
  - Windows 側 IMM32 で解決済みの ATOK / MS-IME / Google IME 統合ノウハウは、macOS 側では「かわりに `NSTextInputClient` の contract に従っていれば全 IME で動作する」形になるため、Windows で個別対応した細部の再検討は不要。
- **macOS ネイティブ UX & メニューバー:**
  - グローバルメニューバー (`NSMenu`: App名, File, Edit, View, Window, Help)。
  - `Cmd+,` による Terminal Settings モーダル起動 (Win 側の `Ctrl+,` と対称)。
  - `Cmd+Q` は `NSApplicationDelegate::applicationShouldTerminate:` で `NSTerminateLater` を返し、`ExitAppModal` の confirm を経て `[NSApp replyToApplicationShouldTerminate:YES]` する形。単純な即終了は避ける。
- **外部ファイル ドラッグ＆ドロップ:**
  - `NSDraggingDestination` を `NSView` に実装し、Finder からのファイル/フォルダドロップを受理。
  - スペースを含むパスのクォート処理は `crates/noriba-gui/src/drop.rs` の `format_drop_payload` を共有 (`wsl_translate_paths` 分岐は macOS では常に false 扱い)。
- **OS 通知 & ベル:**
  - `FlashWindowEx` の代替: Dock アイコンのバウンス (`[NSApp requestUserAttention:NSInformationalRequest]`)。
  - `MessageBeep` の代替: システムビープ (`NSBeep()`)。
- **ジオメトリ永続化:**
  - `WINDOWPLACEMENT` の代替: `NSRect` (X, Y, Width, Height) の永続化。マルチディスプレイ復元時のオフスクリーン検出は Windows 版 `platform/windows/geometry.rs` の `normalize_placement` と同じ考え方で実装 (画面外 → 主モニタ中央 fallback、既定 1280×800)。
  - `[NSWindow saveFrameUsingName:]` は AppKit ネイティブの手軽な API だが、v0.3.4 で確立した `settings.toml` の `[window]` セクションと互換をとる方が既存永続化パイプラインと整合するため後者を採用。

### 2.3 `noriba-pty` (PTY & プロセス管理)
**現状:** `crates/noriba-pty/src/conpty.rs` が `portable-pty` の Windows ConPTY backend を利用。`portable-pty` 自体は既に Unix (`openpty`) backend を含む。  
**変更方針:** POSIX PTY を叩く薄いラッパー実装追加 (`conpty.rs` と対称) とシェル自動検出。

- **POSIX PTY 接続 (`unix.rs` 新設):**
  - `portable-pty` の既存 Unix backend (`openpty`) を使用した `Pty` trait 実装。**新規開発ではなく既存機能を包む形**なので工数は限定的。
  - バックグラウンド読み込みスレッドと終了監視 (`waitpid`)。
  - ウィンドウサイズ変更 (`TIOCSWINSZ` ioctl) の連携。
- **macOS デフォルトシェル対応:**
  - ユーザーのログインシェル (`$SHELL` 環境変数、または `getpwuid`) の検出。
  - macOS 標準の `/bin/zsh` を第一候補とし、`/bin/bash`, `fish` などをフォールバックとしてサポート。
  - Windows 固有の `PowerShell` / `WSL` 起動パスの非表示・無効化。
- **v0.4.6 shell integration hooks の流用:**
  - `crates/noriba-gui/src/shell_integration/{bash-rcfile.sh, zdotdir/.zshrc}` は POSIX zsh/bash 前提で書かれており、**macOS の default zsh でそのまま使える** (WSL 特有の Windows 側 rcfile materialise は不要)。
  - macOS では WSL wrapper (`wsl.exe --exec sh -c '<wrapper>'`) は不要で、シェルに直接 `--rcfile` / `ZDOTDIR` を渡すだけ。`crates/noriba-gui/src/state/shell_choice.rs::to_pty_spec` の macOS branch でシンプル化。
  - PowerShell 用 hook (`powershell.ps1`) は macOS でも `pwsh` (PowerShell Core) がある環境で流用可能だが、初期スコープでは対象外。

### 2.4 `noriba-gui/src/platform/macos/input.rs` (キーボード & 修飾キー)
**現状:** `noriba-input` crate 自体は pure Rust (`windows` crate 非依存、`Cargo.toml` の `[dependencies]` 空) で、Cross-platform な `Key` / `KeyModifiers` / エンコーダー / char decoder / マウスイベントを提供している。VK\_\* を扱う Win32 依存処理は `crates/noriba-gui/src/platform/windows/input.rs` に閉じ込め済み。  
**変更方針:** `noriba-input` は無変更。`crates/noriba-gui/src/platform/macos/input.rs` を新設し、`NSEvent` → `noriba-input::Key`/`KeyModifiers` 変換を実装。

- **修飾キーのマッピング:**
  - `NSEventModifierFlagsCommand` → `KeyModifiers::SUPER` / `COMMAND`。
  - `NSEventModifierFlagsOption` → `KeyModifiers::ALT`。
  - `NSEventModifierFlagsControl` → `KeyModifiers::CONTROL`。
  - `NSEventModifierFlagsShift` → `KeyModifiers::SHIFT`。
- **macOS 標準キーバインドのサポート:**
  - `Cmd+C` / `Cmd+V`: コピー＆ペースト。
  - `Cmd+T`: 新規ターミナル作成 (Windows `Ctrl+Shift+T` 対称)。
  - `Cmd+W`: ターミナル削除確認 (Windows `Ctrl+Shift+W`)。
  - `Cmd+N` / `Cmd+R` / `Cmd+Delete`: プロジェクト CRUD (Windows `Ctrl+Shift+N/R/Delete`)。
  - `Cmd+1..9`: ターミナル切り替え (Windows `Alt+1..9`)。
  - `Cmd+←/→`: プロジェクト間 MRU 循環 (Windows `Ctrl+Shift+←/→`)。
  - `Cmd+,`: Terminal Settings modal 起動。
  - `Cmd+Q`: 安全な終了フロー (§2.2 `applicationShouldTerminate:` と連携)。
  - `Option+←/→`: シェルへの単語単位移動エスケープシーケンス送信 (macOS Terminal.app / iTerm2 慣例)。
- **`shortcut.rs` の platform-neutral 化:**
  - `crates/noriba-gui/src/shortcut.rs` の pure Rust key→action table は現状 Windows 慣習 (Ctrl+Shift) を前提にしている。macOS では Cmd 主体になるため、`cfg` 分岐で shortcut table を切り替えるか、trait 化してプラットフォーム別実装を差し込む。ここは Phase 3 の課題。

### 2.5 `noriba-config` / 設定パス
**現状:** `crates/noriba-config/src/paths.rs::config_dir()` が `%APPDATA%\noriba` を返し、`loader.rs` が `config_dir().join("config.toml")` で解決。`workspace.toml` / `settings.toml` も同じ dir。  
**変更方針:** `paths.rs` に platform 分岐を導入し、workspace `Cargo.toml` に `dirs` crate 依存を追加。

- **ディレクトリ解決:**
  - `~/Library/Application Support/noriba/` に `settings.toml` / `workspace.toml` を配置 (macOS 標準)。
  - `dirs::config_dir()` (macOS: `~/Library/Application Support`) または `dirs::data_dir()` によるクロスプラットフォーム解決。
  - **workspace 依存に `dirs = "6"` (2026 時点最新) を追加する必要あり** (現状 workspace には含まれていない — 実装時の落とし穴)。
  - Windows 側も dirs 経由へ移行し、`%APPDATA%` 直参照を撤去 (二重管理回避、Phase 1 で実施)。
- **Windows 専用設定項目のガード:**
  - `wsl_translate_paths` (v0.3.5)、その他 WSL 関連キーは macOS 実行時に `#[serde(default)]` かつ getter が `Option::None` を返す形で無視。
  - `SettingsState.shell_integration.enabled` は共通、hook script の materialise 先 (`%LOCALAPPDATA%\noriba\wsl-hook\`) は macOS では不要。
- **フォントデフォルトの platform 別 override:**
  - `SettingsState.terminal.font.family` の default は現状 Windows 前提 (例: `Consolas` / `Bizin Gothic`)。macOS では `SF Mono` を第一候補、`Menlo` / `Monaco` をフォールバックとする。`#[cfg(target_os = ...)]` の platform default helper を導入。
- **shell 種別の platform 分岐:**
  - `ShellChoice::PowerShell5` / `PowerShell7` / `Wsl` variant は macOS では選択肢から非表示 (Windows-only)。
  - macOS 版では `ShellChoice::Zsh` / `Bash` / `Fish` variant を追加し、`shell_display_name` fallback (v0.4.3) にも反映。

### 2.6 v0.4.7 window state / power source の macOS 対応

v0.4.7 で導入された `AppState.window_state { focused, minimized, power_source }` は Win32 (`WM_ACTIVATE` / `WM_SIZE(SIZE_MINIMIZED/RESTORED)` / `WM_POWERBROADCAST(PBT_APMPOWERSTATUSCHANGE)`) に依存しており、blink thread の park、Phase A/B split、spinner tick throttle、hollow cursor 描画などの省電力機能を駆動している。macOS 対応でも同等の挙動を実現するには以下の対応を要する:

- **`focused` の追従:**
  - `NSWindowDidBecomeMainNotification` / `NSWindowDidResignMainNotification` を購読し、`App::set_window_focus(bool)` へ委譲。
  - `NSApplicationDidBecomeActiveNotification` / `NSApplicationDidResignActiveNotification` (アプリ全体レベル) も併用可能。ウィンドウ単位か App 単位かは Phase 3 で判定。
- **`minimized` の追従:**
  - `NSWindowDidMiniaturizeNotification` / `NSWindowDidDeminiaturizeNotification` → `App::set_window_minimized(bool)`。
  - `NSWindow.isMiniaturized` の直接クエリも可能。
- **`power_source` の追従:**
  - **一次案:** `IOPMCopyPowerSourcesInfo` + `IOPSGetProvidingPowerSourceType` (IOKit) で AC/Battery を判定。イベント駆動更新には `IOPSNotificationCreateRunLoopSource` + `CFRunLoop` 統合が必要。
  - **簡易代替案:** `NSProcessInfo.isLowPowerModeEnabled` を LowPowerMode 信号として使い、Battery-like な defer 挙動を実装。低コストだが精度は劣る。
  - Windows 側と挙動を厳密に揃える必要はない (Q4 決定 = 「foreground 中は UX 優先で不変」)。
- **`WM_NORIBA_WAKE` 等価の実装:**
  - Windows 側は `PostMessage(hwnd, WM_APP+1, ...)` でバックグラウンドスレッドから UI thread を wake。
  - macOS 側は `dispatch_async(dispatch_get_main_queue(), ^{ ... })` または `NSObject.performSelectorOnMainThread:` で同等の wake up。
  - **v0.4.7 §9.2 iconic 経路の直接 dispatch 対応:** Windows 側で `IsIconic(hwnd)` 判定 → `call_handler(DispatchOp::Paint)` 直接叩きに置換した hotfix と同じ理屈が macOS でも必要かは Cocoa の描画モデル次第。`NSWindow.isMiniaturized` 中でも `dispatch_async` 経由の main queue block は実行されるはずなので、Windows のような client area 0×0 の落とし穴は基本ないが、Phase 3 で実機検証必要。
- **hollow cursor 描画 (v0.4.7):**
  - `focused=false` 時の `CursorStyle::Block` を 1-DIP 枠のみに切り替える描画は `noriba-render` (Metal backend) 側で同じ考え方で対応。`GridPainter::draw_cursor` の `focused: bool` 引数はプラットフォーム独立に既に設計済み。
- **`refresh_blink_tick_awake` の 5 wiring sites:**
  - `push_modal` / `pop_modal` / `spawn_terminal` / `close_terminal` / `commit_terminal_settings` は AppState 側のロジックなので macOS でもそのまま動く。blink thread の condvar park pattern (`BLINK_TICK_WAKE`) も `std::sync::Condvar` ベースなので pure Rust で共通利用可能。

---

## 3. 配布・ビルド基盤 (Distribution & Build Pipeline)

### 3.1 アプリケーションバンドル構造
macOS アプリとして配布するため、以下のバンドル構造を生成する:
```text
noriba.app/
└── Contents/
    ├── Info.plist              (Bundle Identifier, バージョン, Retina 対応等)
    ├── MacOS/
    │   └── noriba              (Apple Silicon aarch64 バイナリ)
    └── Resources/
        └── noriba.icns         (macOS 用アプリアイコン)
```

**Info.plist 主要キー (初期案):**
- `CFBundleIdentifier`: `rocks.tably.noriba` (reverse-DNS、洋一郎さん所属ドメイン想定)
- `CFBundleDisplayName`: `noriba`
- `CFBundleShortVersionString`: `0.x.y` (Cargo.toml から自動生成)
- `CFBundleVersion`: build number
- `NSHighResolutionCapable`: `YES` (Retina 対応、macOS 10.7+ でデフォルトだが慣例的に明示)
- `LSMinimumSystemVersion`: `14.0` (macOS Sonoma、`CAMetalDisplayLink` のため)
- `NSPrincipalClass`: `NSApplication`
- `CFBundleExecutable`: `noriba`
- `CFBundleIconFile`: `noriba.icns`

### 3.2 ターゲット & ツールチェーン
- **コンパイルターゲット:** `aarch64-apple-darwin`
- **アイコン:** 既存の `noriba.ico` / ベクターソースから `iconutil` を用いて `noriba.icns` を生成 (`iconset` ディレクトリを経由)。

### 3.3 署名と公証 (Codesign & Notarization)

> **2026-09-29 追記 (洋一郎さん指示):** Developer ID Application 署名と Apple Notary Service 公証は **v1.0.0 へ見送り**。v0.5.0-mac.6 / v0.5.0 は Hardened Runtime + 下記 entitlements 付きの **ad-hoc 署名** (`codesign --sign -`) で配布し、未公証のため初回起動時の Gatekeeper 回避手順 (システム設定 ▸ プライバシーとセキュリティ ▸ このまま開く / `xattr -d com.apple.quarantine`) を配布手順に明記する。以下の Developer ID / Notary Service の記述は v1.0.0 時点の計画として残す。roadmap v2 §4 v0.5.0-mac.6 / v1.0.0 行参照。

- **Hardened Runtime & Entitlements:**
  - **初期方針: sandbox off** (通常のターミナルアプリの慣例、Terminal.app / iTerm2 も sandbox off)。sandbox on は PTY で任意コマンドを spawn する要件と両立しない (App Store 配布とのトレードオフは §6 Non-goals 参照)。
> **2026-10-06 追記 (v0.5.0-mac.6):** mac.6 では entitlements を付けずに Hardened Runtime (`--options runtime`) だけで署名する。下の `false` のキーは付けなくても同じ状態で、`get-task-allow` も付けなければ false。`com.apple.security.inherit` は App Sandbox を子プロセスに継承させるキーで、sandbox off の noriba には意味がないため使わない。詳細は [`2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`](2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md) §1.4。

  - `entitlements.plist` の最小構成 (初期案):
    - `com.apple.security.cs.allow-jit`: `false` (JIT は不要)
    - `com.apple.security.cs.allow-unsigned-executable-memory`: `false`
    - `com.apple.security.cs.allow-dyld-environment-variables`: `false`
    - `com.apple.security.cs.disable-library-validation`: `false`
    - `com.apple.security.get-task-allow`: dev/debug ビルドのみ `true`、リリースは `false`
    - `com.apple.security.inherit`: PTY で spawn するシェルへの entitlements 継承
  - PTY で任意コマンドを実行する要件があるため、Hardened Runtime + 上記最小 entitlements + notarization で「Gatekeeper 通過 + sandbox 無し」の構成を目指す。
- **Developer ID Application 署名:**
  - `codesign --sign "Developer ID Application: ..." --options runtime --entitlements entitlements.plist --deep noriba.app` によるバイナリおよびバンドルの署名。
- **Apple Notary Service:**
  - `xcrun notarytool submit --wait noriba.zip` による公証取得と `xcrun stapler staple noriba.app` による staple。

### 3.4 CI/CD パイプライン
- GitHub Actions の `macos-latest` (2026 時点で Apple Silicon runner) を用いたビルドおよび自動テストの構築。
- macOS 特有の CI ステップ: `codesign` 用証明書のインポート (`Import-Certificate` 相当、`security import`)、Notarization 用 App-Specific Password の GitHub Secrets 管理。(2026-09-29: 証明書 / Secrets を伴う署名・公証ステップは v1.0.0 へ見送り、v0.5.0-mac.6 の CI は build + テスト + ad-hoc 署名まで)
- `cargo test --workspace` は既存 Windows CI と同様に走らせ、`#[cfg(target_os = "macos")]` gate されたテスト (Metal / CoreText / IME 系) は macOS runner 上でのみ実行。

---

## 4. 段階的実装ロードマップ (Phased Roadmap)

リスクと工数を最小化するため、以下の 4 フェーズで段階的に進める。

```
Phase 1: インターフェース抽象化 (Windows 上で実施可能)
   │
   ▼
Phase 2: macOS 最小 PoC (Spike: 1 画面でシェルが動く)
   │
   ▼
Phase 3: GUI & ウィジェット統合 (Sidebar, Modal, IME, Settings)
   │
   ▼
Phase 4: OS 統合 & 配布基盤 (.app, 署名, 公証, CI)
```

### Phase 1: インターフェース抽象化
- **ゴール:** Windows の既存動作を 100% 維持したまま、`noriba-render` / `noriba-gallery` / `noriba-gui` / `noriba-config` にプラットフォーム抽象を導入する。
- **Windows 上で実施可能な範囲:**
  - `RenderBackend` / `TextLayoutEngine` / `FontMetrics` trait 定義 (Direct2D をその実装とする)。
  - `noriba-gui` から漏れている Direct2D 型露出 (`D2D1_COLOR_F`, `D2D_RECT_F` 等) の trait 越し隠蔽。
  - `noriba-gallery` の各 primitive の `#[cfg(target_os = "windows")]` impl を trait 経由に置換 (macOS impl block は未実装のまま cfg gate で並置準備)。
  - `noriba-pty` の `unix.rs` 骨組み (`#[cfg(unix)]` で書けるが、実行検証は macOS/Linux 実機か CI が必要)。
  - `paths.rs` の platform 分岐 (`dirs` crate を workspace に追加、Windows 側も dirs 経由へ移行)。
  - `noriba-gui/src/platform/macos/` の module 骨組み (中身は `todo!()` OK)、`platform/mod.rs` の cfg 分岐追加。
- **成果物:**
  - `RenderBackend` トレイト定義 + Windows 実装。
  - `noriba-pty` の Unix 対応スケルトン (cfg(unix) build 導通、実機 smoke test は Phase 2)。
  - `noriba-config` の `dirs` 経由 path 解決 (Windows 側も互換的に動作)。
  - `noriba-gallery` primitive の trait 経由描画 (Windows 側 baseline pass count 維持)。
  - `cargo test --workspace` 全 pass、clippy `-D warnings` clean、fmt clean で Windows 側の完全 non-regression を担保。
- **Non-goals (Phase 1):** macOS 実機での動作、Metal / CoreText 実装、AppKit 統合。

### Phase 2: macOS 最小 PoC (Spike)
- **ゴール:** macOS (Apple Silicon) 上で、Metal + CoreText を用いてターミナル 1 画面が開き、シェルと対話できる。
- **成果物:**
  - 最小限の `NSWindow` + `CAMetalLayer` (`platform/macos/event_loop.rs`)。
  - CoreText による固定幅フォントグリフのレンダリング (§5.2 で識別された line-height 差の検証)。
  - PTY 入出力ループの導通 (`portable-pty` unix backend + `Session::pump`)。
  - `spike/macos-poc` ブランチで実施 (feature/ ではなく spike/、findings は `docs/superpowers/spikes/` に集約)。

### Phase 3: GUI & ウィジェット統合
- **ゴール:** Windows 版と同等のフル UI (Taffy レイアウト, Sidebar, PreviewCard, Modal, Settings) が macOS で動作する。
- **成果物:**
  - `NSTextInputClient` による日本語入力 (v0.4.7 相当の IME 統合)。
  - Cmd キー主体のショートカット (`shortcut.rs` の platform 分岐)。
  - `settings.toml` / `workspace.toml` の保存と復元 (`~/Library/Application Support/noriba/`)。
  - v0.4.7 相当の window state / power source 対応 (§2.6)。
  - macOS titlebar / traffic light UX の実装 (§5.4 で決定した方針に従う)。

### Phase 4: OS 統合 & 配布基盤
- **ゴール:** 一般ユーザーが `.dmg` または `.zip` からインストールして即座に安全に起動できる。
- **成果物:**
  - `.app` バンドル化スクリプト (`cargo-bundle` または 自作スクリプト)。
  - Apple 公証パイプラインの整備 (`entitlements.plist` 確定、`xcrun notarytool` / `stapler` フロー確立)。(2026-09-29: `entitlements.plist` 確定 + ad-hoc 署名は v0.5.0-mac.6、`notarytool` / `stapler` フローは v1.0.0 へ見送り)
  - GitHub Actions macos-latest でのビルド + 署名 + 公証の CI 統合。(2026-09-29: ビルド CI は v0.5.0-mac.6、署名 + 公証の CI 統合は v1.0.0 へ見送り)
  - `Info.plist` の完全確定 (§3.1 主要キーすべて)。

---

## 5. 未決事項・検討課題 (Open Questions)

1. **Cocoa バインディングの選定:**
   - `objc2` クレート (型安全なモダンバインディング) を直接使用するか、ウィンドウ生成部分に `winit` を薄く挟むか。
   - *暫定方針:* 自由な `NSView` カスタマイズと `NSTextInputClient` の完全制御のため、`objc2` による直接実装が有力。`winit` を挟むと `NSTextInputClient` の完全制御が困難になる可能性。
2. **CoreText と DirectWrite のフォントメトリクス差異:**
   - 同じフォント名・サイズでも、DirectWrite (Windows) と CoreText (macOS) で行の高さ (line-height) やアセント/ディセントの比率が微妙に異なる可能性がある。
   - セル矩形の中央揃え描画ロジックの調整要否を Phase 2 で検証する。CJK 全角 vs 絵文字 (Apple Color Emoji) のワイド判定も CoreText 側の実測値と `noriba-terminal` (`unicode-width`) 側の判定が食い違う恐れがあり、同時に検証。
3. **CI/CD における Apple Developer 秘密鍵の運用:**
   - リポジトリのオープンソース化に伴い、署名・公証用証明書の GitHub Secrets 管理手法を確定する。
   - App-Specific Password / Notarization API Key の rotation 方針も同時に確立。
   - *2026-09-29:* 署名・公証の v1.0.0 見送りに伴い、本項の決定も v1.0.0 着手時まで保留。
4. **titlebar / traffic light UX:**
   - Windows 版は custom title bar を採用しているが、macOS では以下 2 択:
     - (a) `NSWindow.styleMask` で `.titled | .closable | .miniaturizable | .resizable` を設定し、標準の traffic light + custom content view を配置 (macOS 慣例、推奨)。
     - (b) frameless (`.borderless`) で完全カスタム描画 (Windows 対称性優先、traffic light も自作描画する必要あり、UX debt が大きい)。
   - *暫定方針:* (a) 標準 title bar + traffic light 採用。Windows 側との差分は許容 (プラットフォーム別 UX の慣例に従う、Terminal.app / iTerm2 / Warp すべて (a) を採用)。
5. **`FLIP_SEQUENTIAL` と Metal drawable の partial redraw semantics 非対称性:**
   - Windows 版 v0.4.7 で `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL` の backbuffer preserve semantics 誤認により partial invalidate を撤回 (v0.4.7 design §9.1 参照)。
   - Metal drawable は default で各フレーム independent (前フレーム内容は保証されない) だが、`CAMetalLayer.framebufferOnly = false` + 明示 blit で似た挙動を実現可能。
   - macOS 側で cursor blink 部分描画を実装する場合の設計判断 (Phase 3 で検証必要) を Open Question として保持。
   - *2026-09-30 解決 (v0.5.0-mac.5b):* 前フレーム texture 保持 + blit + `LoadAction::Load` で cursor blink の部分描画を実装。Windows は全面のまま。
6. **VoiceOver / NSAccessibility 対応:**
   - ターミナル emulator におけるアクセシビリティは特に重要 (視覚障害ユーザーのシェル操作)。
   - `NSAccessibilityProtocol` の完全実装は工数が大きい (行単位のテキスト取得、カーソル位置追跡、選択範囲通知など)。
   - *暫定方針:* macOS 対応初期は Non-goals (§6 参照)、実運用フィードバックベースで Backlog 昇格判定。
7. **`dirs` crate 依存追加のタイミング:**
   - Phase 1 の抽象化フェーズで `dirs` を workspace に追加し、Windows 側の `paths.rs` も `dirs::config_dir()` 経由へ書き換える形になる (統一)。
   - もしくは Phase 2 で macOS 側だけ `dirs` を使い、Windows 側は `%APPDATA%` 直参照を維持 (二重管理)。
   - *暫定方針:* Phase 1 で workspace 追加 + Windows 側も dirs 経由へ移行し、cfg 分岐を最小化。

---

## 6. Non-goals (本設計の対象外)

以下は本 macOS 対応の初期スコープに含めず、実運用フィードバックまたは追加 spec を経て将来のリリースで検討する:

- **Intel Mac (`x86_64-apple-darwin`) サポート**: §1.2.2 で Apple Silicon 専用と決定済み。Universal binary 化 (`aarch64 + x86_64`) は将来の Backlog 判定 (要望件数 3 件以上をトリガーに roadmap-v2 §5.4 相当の再判定)。
- **`noribasvc` 相当のバックグラウンドサービス**: Windows 側の `noribasvc` (roadmap-v2 §4 v1.0.0) は Windows service model 前提。macOS では LaunchAgent (`~/Library/LaunchAgents/*.plist`) で対応するのが慣例だが、初期リリースでは対象外。
- **VoiceOver / NSAccessibility の完全対応**: §5.6 参照。
- **App Store 配布**: sandbox 制約が厳しく PTY 実行に致命的な影響を及ぼす (`com.apple.security.temporary-exception.files.absolute-path.read-write` 等の Exception Entitlement 申請が必要、レビュー通過の不確実性大)。Direct download (Developer ID 署名 + Notarization) のみ対応。(2026-09-29: v1.0.0 までは Direct download でも ad-hoc 署名・未公証)
- **iCloud Drive / Handoff / Universal Control 統合**: macOS エコシステム固有機能。実運用 needs が明確化するまで Backlog。
- **Touch Bar 対応**: 2016-2021 世代 MBP 限定。現行 Apple Silicon 世代 (2024 以降) では非搭載のため対応価値低。
- **Windows 版と完全に同一の UI レイアウト**: title bar / menu bar / shortcut 慣例など、macOS 固有の UX に合わせる箇所は許容 (§5.4)。
- **PowerShell (`pwsh`) 統合の macOS 側 first-class 対応**: v0.4.6 shell integration の `powershell.ps1` hook は流用可能だが、macOS 初期リリースでは zsh / bash 中心。
- **`CVDisplayLink` 互換 (macOS 13 以前サポート)**: `LSMinimumSystemVersion=14.0` で切ることで `CAMetalDisplayLink` 前提化 (§2.2)。
