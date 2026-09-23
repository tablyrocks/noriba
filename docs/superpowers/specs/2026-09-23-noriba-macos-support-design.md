# noriba macOS 対応 設計検討書 (macOS Support Design Doc)

**作成日:** 2026-09-23  
**対象バージョン:** Backlog (マイルストーン未定 / 将来の機能拡張)  
**Status:** Draft (洋一郎さんレビュー待ち)  
**Author:** 洋一郎さん (方針決定) + Antigravity (起草)  

**関連ドキュメント:**
- 上位 roadmap: [`2026-09-16-noriba-roadmap-v2.md`](2026-09-16-noriba-roadmap-v2.md) §5.4
- コア設計: [`2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)
- UI アーキテクチャ決定: [`2026-09-11-noriba-ui-architecture-decision.md`](2026-09-11-noriba-ui-architecture-decision.md)
- レンダリング層準備設計: [`2026-09-12-noriba-render-layer-prep-design.md`](2026-09-12-noriba-render-layer-prep-design.md)
- プラットフォーム層リファクタ設計: [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](2026-09-21-noriba-v0.4.5-refactoring-design.md)

---

## 1. 前提と基本方針

### 1.1 目的
`noriba` は Windows ネイティブのターミナルとして、Direct2D / DirectWrite による低遅延・高精細レンダリング、ConPTY 統合、IMM32 による日本語入力などを極めて高い完成度で提供してきた。  
本ドキュメントは、この妥協なきネイティブ品質と軽快な操作性を **macOS** 環境へ展開するための全体設計とタスクの洗い出しを行うものである。

### 1.2 コア原則 (Design Principles)

1. **Metal + CoreText の採用 (アプローチA: ネイティブ最優先)**
   - クロスプラットフォーム抽象ライブラリ (wgpu や Skia 等) を挟まず、macOS 純正の **Metal** および **CoreText** を直接使用する。
   - **理由:** Windows 版が Direct2D/DirectWrite に特化して最高の描画性能・省電力・フォント美しさを実現したのと同様に、macOS でも OS 最適化の恩恵を最大現に引き出すため。
2. **Apple Silicon 専用 (aarch64-apple-darwin)**
   - サポート対象は Apple Silicon (Mシリーズチップ) のみに絞り、Intel Mac (`x86_64`) はサポート対象外とする。
   - **理由:** 将来的な macOS のサポート動向、バイナリサイズ削減、ビルド時間の短縮、および検証・保守コストを最小化するため。
3. **AppKit (Cocoa) ネイティブ ウィンドウ管理 (`platform/macos`)**
   - v0.4.5 で新設された `crates/noriba-gui/src/platform/` 抽象化に則り、`platform/windows` と対称となる `platform/macos` を実装する。
   - `NSApplication`, `NSWindow`, `NSView` を Rust から制御し、macOS ネイティブの挙動（スムーズなリサイズ、Retina 解像度対応、メニューバー統合）を実現する。
4. **コアロジックの 100% 共有**
   - VT パーパー/バッファ (`noriba-terminal`)、Taffy による flexbox レイアウト (`noriba-gui/src/widget_tree`)、モーダル状態管理 (`noriba-gui/src/state`)、デザインシステムトークン (`noriba-gallery`) は共通コードとして一切手を加えずに再利用する。

---

## 2. クレート別 詳細要件 & タスク洗い出し

### 2.1 `noriba-render` (描画エンジン)
**現状:** Direct2D, DirectWrite, DirectComposition, DXGI への直接依存。  
**変更方針:** 描画インターフェースのトレイト化と Metal バックエンドの新設。

- **インターフェース抽象化:**
  - 描画コンテキスト (`Renderer` / `RenderContext`) トレイトを定義。
  - テキスト計測・グリフ生成 (`TextLayoutEngine` / `FontMetrics`) トレイトを定義。
- **Metal レンダラー実装 (`backend/metal/`):**
  - `MTLDevice`, `MTLCommandQueue`, `CAMetalLayer` の初期化。
  - 背景色スパン、選択範囲、カーソル、モーダル Scrim の矩形描画シェーダー (MSL: Metal Shading Language)。
  - グリフアトラスキャッシュ (グリフビットマップをテクスチャへキャッシュしてインスタンシング描画)。
- **CoreText 統合 (`backend/coretext/`):**
  - `CTFont`, `CTLine`, `CTRun` を用いた文字幅計測およびグリフパス取得。
  - CJK 全角・絵文字 (Apple Color Emoji) のワイド文字メトリクス判定。
  - サブピクセルアンチエイリアシングの調整。

### 2.2 `noriba-gui` (GUI & プラットフォーム層)
**現状:** Win32 API (`CreateWindowExW`, `wnd_proc`, `IMM32`, `WINDOWPLACEMENT`, `SetTimer`)。  
**変更方針:** `crates/noriba-gui/src/platform/macos/` の実装。

- **ウィンドウ & イベントループ:**
  - `NSApplication`, `NSWindow`, `NSView` のライフサイクル管理 (`objc2` または `raw-window-handle` 経由)。
  - `CVDisplayLink` またはタイマーを用いた 60/120Hz (ProMotion) アニメーション駆動。
- **日本語 / CJK IME (最重要):**
  - `NSTextInputClient` プロトコルを `NSView` に実装。
  - `hasMarkedText`, `markedRange`, `selectedRange`, `setMarkedText:selectedRange:replacementRange:` 等のハンドリング。
  - 変換中文字列のインライン描画、および候補ウィンドウのキャレット位置追従 (`firstRectForCharacterRange:actualRange:`)。
- **macOS ネイティブ UX & メニューバー:**
  - グローバルメニューバー (`NSMenu`: App名, File, Edit, View, Window, Help)。
  - `Cmd+,` による Terminal Settings モーダル起動。
  - `Cmd+Q` による安全な終了フロー (`ExitAppModal` との連携)。
- **外部ファイル ドラッグ＆ドロップ:**
  - `NSDraggingDestination` を実装し、Finder からのファイル/フォルダドロップを受理。
  - スペースを含むパスのクォート処理（既存ロジックを共有）。
- **OS 通知 & ベル:**
  - `FlashWindowEx` の代替: Dock アイコンのバウンス (`[NSApp requestUserAttention:NSInformationalRequest]`)。
  - `MessageBeep` の代替: システムビープ (`NSBeep()`)。
- **ジオメトリ永続化:**
  - `WINDOWPLACEMENT` の代替: `NSRect` (X, Y, Width, Height) の永続化、または `[NSWindow saveFrameUsingName:]` の活用。
  - マルチディスプレイ間の安全な復元。

### 2.3 `noriba-pty` (PTY & プロセス管理)
**現状:** `portable-pty` の ConPTY 実装 (`conpty.rs`)。  
**変更方針:** POSIX PTY 実装の追加とシェル自動検出。

- **POSIX PTY 接続 (`unix.rs`):**
  - `portable-pty` の Unix バックエンド (`openpty`) を使用した `Pty` トレイト実装。
  - バックグラウンド読み込みスレッドと終了監視 (`waitpid`)。
  - ウィンドウサイズ変更 (`TIOCSWINSZ` ioctl) の連携。
- **macOS デフォルトシェル対応:**
  - ユーザーのログインシェル (`$SHELL` 環境変数、または `getpwuid`) の検出。
  - macOS 標準の `/bin/zsh` を第一候補とし、`/bin/bash`, `fish` などをフォールバックとしてサポート。
  - Windows 固有の `PowerShell` / `WSL` 起動パスの非表示・無効化。

### 2.4 `noriba-input` (キーボード & ショートカット)
**現状:** Win32 仮想キーコード (`VK_*`) ベース。  
**変更方針:** macOS キーコードおよび修飾キーの適合。

- **修飾キーのマッピング:**
  - `NSEventModifierFlagsCommand` → `KeyModifiers::SUPER` / `COMMAND`。
  - `NSEventModifierFlagsOption` → `KeyModifiers::ALT`。
  - `NSEventModifierFlagsControl` → `KeyModifiers::CONTROL`。
- **macOS 標準キーバインドのサポート:**
  - `Cmd+C` / `Cmd+V`: コピー＆ペースト。
  - `Cmd+T`: 新規ターミナル作成。
  - `Cmd+W`: ターミナル削除確認。
  - `Cmd+1..9`: ターミナル切り替え。
  - `Option+←/→`: シェルへの単語単位移動エスケープシーケンス送信。

### 2.5 `noriba-config` (設定 & パス)
**現状:** `%APPDATA%\noriba\settings.toml`。  
**変更方針:** macOS 標準パスへの移行。

- **ディレクトリ解決:**
  - `~/Library/Application Support/noriba/settings.toml` (および `workspace.toml`) を利用。
  - `dirs::config_dir()` または `dirs::data_dir()` によるクロスプラットフォーム解決。
- **Windows 専用設定のガード:**
  - `wsl_translate_paths` など Windows 特有の項目を macOS 実行時には非表示/無視。

---

## 3. 配布・ビルド基盤 (Distribution & Build Pipeline)

### 3.1 アプリケーションバンドル構造
macOS アプリとして配布するため、以下のバンドル構造を生成する:
```text
noriba.app/
└── Contents/
    ├── Info.plist              (Bundle Identifier, バージョン, 高DPI対応設定等)
    ├── MacOS/
    │   └── noriba              (Apple Silicon aarch64 バイナリ)
    └── Resources/
        └── noriba.icns         (macOS 用アプリアイコン)
```

### 3.2 ターゲット & ツールチェーン
- **コンパイルターゲット:** `aarch64-apple-darwin`
- **アイコン:** 既存の `noriba.ico` / ベクターソースから `iconutil` を用いて `noriba.icns` を生成。

### 3.3 署名と公証 (Codesign & Notarization)
- **Hardened Runtime:** JIT や PTY 実行に必要な最小限の Entitlements (`entitlements.plist`) を定義。
- **Developer ID Application 署名:** `codesign` によるバイナリおよびバンドルの署名。
- **Apple Notary Service:** `xcrun notarytool` による公証取得と Staple (`stapler`)。

### 3.4 CI/CD パイプライン
- GitHub Actions の `macos-14` または `macos-15` (Apple Silicon M1/M2 ランナー) を用いたビルドおよび自動テストの構築。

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
- **ゴール:** Windows の既存動作を 100% 維持したまま、`noriba-render` と `noriba-gui` にプラットフォーム抽象トレイトを導入する。
- **成果物:**
  - `RenderBackend` トレイトの定義 (Direct2D をその実装とする)。
  - `noriba-pty` の Unix 対応 (`cfg(unix)` でのビルド導通)。

### Phase 2: macOS 最小 PoC (Spike)
- **ゴール:** macOS (Apple Silicon) 上で、Metal + CoreText を用いてターミナル 1 画面が開き、シェルと対話できる。
- **成果物:**
  - 最小限の `NSWindow` + `CAMetalLayer`。
  - CoreText による固定幅フォントグリフのレンダリング。
  - PTY 入出力ループの導通。

### Phase 3: GUI & ウィジェット統合
- **ゴール:** Windows 版と同等のフル UI (Taffy レイアウト, Sidebar, PreviewCard, Modal, Settings) が macOS で動作する。
- **成果物:**
  - `NSTextInputClient` による日本語入力。
  - Cmd キー主体のショートカット。
  - `settings.toml` / `workspace.toml` の保存と復元。

### Phase 4: OS 統合 & 配布基盤
- **ゴール:** 一般ユーザーが `.dmg` または `.zip` からインストールして即座に安全に起動できる。
- **成果物:**
  - `.app` バンドル化スクリプト (`cargo-bundle` または 自作スクリプト)。
  - Apple 公証パイプラインの整備。

---

## 5. 未決事項・検討課題 (Open Questions)

1. **Cocoa バインディングの選定:**
   - `objc2` クレート (型安全なモダンバインディング) を直接使用するか、ウィンドウ生成部分に `winit` を薄く挟むか。
   - *暫定方針:* 自由な `NSView` カスタマイズと `NSTextInputClient` の完全制御のため、`objc2` による直接実装が有力。
2. **CoreText と DirectWrite のフォントメトリクス差異:**
   - 同じフォント名・サイズでも、DirectWrite (Windows) と CoreText (macOS) で行の高さ (line-height) やアセント/ディセントの比率が微妙に異なる可能性がある。
   - セル矩形の中央揃え描画ロジックの調整要否を Phase 2 で検証する。
3. **CI/CD における Apple Developer 秘密鍵の運用:**
   - リポジトリのオープンソース化に伴い、署名・公証用証明書の GitHub Secrets 管理手法を確定する。
