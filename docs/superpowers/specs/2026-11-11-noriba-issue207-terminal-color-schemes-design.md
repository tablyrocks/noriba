# 設計仕様書: ターミナルカラーテーマ拡張と既存テーマのコントラスト不具合修正

- **Issue**: #207: Terminal: expand color schemes with distinct conceptual and modern palettes, and repair existing contrast defects
- **ステータス**: ドラフト（洋一郎さんレビュー待ち）
- **日付**: 2026-11-11
- **作成者**: Antigravity & Yoichiro
- **対象エリア**: `area:terminal`, `area:ui`

---

## 1. 背景と課題

現在、noriba は 15 種類のビルトインターミナルカラースキームを提供している（`crates/noriba-config/src/color_scheme.rs`）。しかし、現状の実装には以下の課題がある：

1. **個性の不足と類似性**:
   - モノクロ CRT 再現が 3 種（Green CRT, Amber CRT, Mono CRT）や純粋原色の Retro 8-bit などマニアックなレトロ枠に偏っている一方、大半のテーマ（Campbell, One Half, Solarized, Monokai, Nord, Dracula）が無難な 2010 年代の定番エディタ配色に偏っており、「どんな人が使っても『あ、これかわいい！かっこいい！』が必ず一つはある」という多様性と魅力に欠けている。
2. **深刻なコントラスト欠陥（同化・不可視バグ）**:
   - `One Half Light`: スロット 7（`#fafafa`）およびスロット 15（`#ffffff`）が背景色（`#fafafa`）と同一色であり、白文字が完全に消滅（不可視 1.0:1）。
   - `Solarized Light`: スロット 8（`#fdf6e7`）が背景色（`#fdf6e7`）と同一色で不可視。スロット 0（`#eee8d5`）も 1.1:1 で判読不能。
   - `Solarized Dark`: スロット 8（`#002b36`）が背景色（`#002b36`）と同一色で不可視。
   - `Campbell PowerShell`: 濃紺背景（`#012456`）に対してスロット 4（暗い青 `#0037da`）が 1.8:1、スロット 5（暗い紫 `#881798`）が 1.9:1 となり激しく沈んで判読困難。
   - `noriba Dark`: 黒背景（`#181818`）に対してスロット 4（クラシック xterm 青 `#0000aa`）が 1.3:1 で視認困難。
   - 多くのダーク系でスロット 0（黒）が背景色と同化し、黒文字出力を判読できない。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール
1. **既存 15 テーマのコントラスト救出**:
   - 全 15 テーマの全 16 色スロットについて、背景色に対するコントラスト比を 2.0:1 以上に補正し、文字が消える・読めない問題を根絶する。
2. **極端な世界観コンセプト 6 テーマの新設**:
   - `sweet-sakura`（Sweet Sakura、極端なピンク調・甘酸っぱいベリー）
   - `clear-sky`（Clear Sky、極端な空色調・澄み渡る青空）
   - `deep-ocean`（Deep Ocean、極端な海色調・深海エメラルド＆発光サンゴ）
   - `deep-forest`（Deep Forest、極端な森色調・針葉樹林＆木漏れ日）
   - `cosmic-nebula`（Cosmic Nebula、極端な宇宙調・漆黒の星雲＆サイバーネオン）
   - `uji-matcha`（Uji Matcha、極端な抹茶色調・宇治抹茶＆和三盆アイボリー）
3. **現代のスタンダード大人気 6 テーマの新設**:
   - `catppuccin-mocha`（Catppuccin Mocha、ダークパステル）
   - `catppuccin-latte`（Catppuccin Latte、ライトパステル）
   - `rose-pine`（Rosé Pine、大人ガーリー・ダスティローズ）
   - `tokyo-night`（Tokyo Night、サイバー夜景ネオン）
   - `kanagawa-wave`（Kanagawa Wave、浮世絵和モダン・日本の伝統色）
   - `synthwave-84`（Synthwave '84、80s レトロネオンサイバーパンク）
4. 全 27 テーマのプリセット登録と、UI（モーダル）・レンダラー・設定シリアライズのシームレスな追従。

### 非ゴール
- ユーザーによる自由な 16 色 RGB カスタム編集 UI（本 Issue ではビルトインプリセットの拡充と修正に集中する）。
- アプリウィンドウの外観（UI クローム）テーマの刷新（UI テーマは現状で満足されているため維持）。

---

## 3. アーキテクチャとアプローチ検討

### アプローチ 1: 既存テーマを整理・削減して新テーマに入れ替える
- **概要**: モノクロ CRT 等を廃止し、全体数を 15 前後に抑える。
- **デメリット**: 既存ユーザーが CRT テーマや特定テーマを使用していた場合、設定値が壊れる。

### アプローチ 2: 既存テーマを完全に修正して残し、新テーマ 12 種を追加して 27 テーマ構成にする（推奨・採用）
- **概要**: 既存 15 テーマのバグを修正した上で後方互換性を 100% 維持し、新たに 12 の個性豊かなテーマを追加。
- **メリット**:
  - 既存のすべての `settings.toml` との完全な後方互換性。
  - `TerminalSettingsModal` は動的に `builtin_color_schemes().len()` からリスト行数・スクロール量を計算するため、コード側の UI 変更なしに自動追従する。
  - 誰もが「あ、これ好き！」と直感できる圧倒的なバリエーションが実現する。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- IPC、Named Pipe、Unix Domain Socket: 触れない。
- PTY、シェル実行、環境変数: 触れない。
- 暗号、メッセージング: 触れない。
- ファイルビューア、WebView、外部リンク: 触れない。
- 判定: **Security Review: Not Required**

---

## 5. 詳細設計

### 5.1 プリセットレジストリ（`crates/noriba-config/src/color_scheme.rs`）
- `BUILTIN_SCHEMES` 配列の要素数を 15 から **27** に拡張する。
- 定義順序:
  1. 既存修正テーマ群（`noriba-dark`, `noriba-light`, `campbell`, `campbell-powershell`, `one-half-dark`, `one-half-light`, `nord`, `dracula`, `solarized-dark`, `solarized-light`, `monokai`, `retro-8bit`, `green-crt`, `amber-crt`, `mono-crt`）
  2. 極端な世界観コンセプト群（`sweet-sakura`, `clear-sky`, `deep-ocean`, `deep-forest`, `cosmic-nebula`, `uji-matcha`）
  3. 現代大人気テーマ群（`catppuccin-mocha`, `catppuccin-latte`, `rose-pine`, `tokyo-night`, `kanagawa-wave`, `synthwave-84`）

### 5.2 各新テーマの定義値
- 各テーマは `ColorSchemePreset` 構造体に従い、`id`, `display_name`, `default_fg`, `default_bg`, `selection_bg`, `palette: [RgbColor; 16]`, `preview_dots: [RgbColor; 3]` を正確に定義する。
- すべてのスロットで背景色とのコントラスト比 2.0:1 以上を保証。

### 5.3 影響を受けるクレートとファイル
1. `crates/noriba-config`:
   - `src/color_scheme.rs`: `BUILTIN_SCHEMES` の修正・追加、テストの件数更新（15 -> 27）。
2. `crates/noriba-render`:
   - `src/grid/contrast.rs`: コントラストテストで全 27 スキームが検証されることの確認。
3. `crates/noriba-gui`:
   - モーダル設定UI関連のテスト（`tests/modal_terminal_settings.rs` など）で要素数・スクロールの追従確認。
4. ドキュメント:
   - `docs/guide/en/themes.md`, `docs/guide/ja/themes.md` のカタログ更新。
   - `docs/history.md` に v0.5.37 の更新内容として記録。

---

## 6. 検証戦略

1. **自動テスト (Gate 1)**:
   - `cargo test -p noriba-config`: 27 テーマのパレット数、preview_dots、検索ロジックテスト。
   - `cargo test -p noriba-render`: 全 27 テーマに対する WCAG コントラスト計算テスト。
   - `cargo test -p noriba-gui`: ターミナル設定モーダルのスクロール・選択テスト。
   - `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
2. **ビジュアル検証 (noriba ビューア & noriba-gallery)**:
   - `docs/theme_preview.svg` による全 27 テーマのレンダリング整合性確認。
3. **QA マニフェスト更新**:
   - `docs/qa/` の該当マニフェスト（`terminal-stream.toml` 等）の確認・更新。

---

## 7. レビューと承認ゲート

<HARD-GATE>
本仕様書の内容を開発者（洋一郎さん）が確認し、承認を得てから実装計画（Implementation Plan）の策定に進む。
</HARD-GATE>
