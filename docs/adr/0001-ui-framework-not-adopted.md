# ADR 0001: UI フレームワークを採用せず、単一 Direct2D レンダリング + 自作ウィジェット層で進める

**Status:** Accepted (一部を [ADR 0009](0009-macos-native-objc2-metal-coretext.md) / 0010 / 0011 / 0016 / 0018 が狭めた。下の「その後の変更」を参照)
**Date:** 2026-09-11
**Deciders:** 洋一郎
**Consulted:** Claude Code (technical review + fork agent adversarial verification)
**Supersedes:** —

## Context

v0.3.0 (multi-terminal workspace) 実装のための UI framework 選定 PoC (PoC-A) を実施中、以下 2 つの構造的制約と 1 つの外部条件が判明した:

1. **Airspace 問題:** HWND ベースの子ウィンドウ埋め込みでは角丸・シャドウ・ターミナル上へのオーバーレイが実現不能 (DComp interop で技術的には可能だが、総コストが自作ウィジェット層を上回る)
2. **IME 経路の二重化リスク:** 現行の成熟した IMM32 in-place composition 実装 (ATOK 対応済、`IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` サポート) と、winit 系フレームワーク (iced/egui/Slint 共通) の未成熟な IMM32 実装が同一 HWND 内で衝突
3. **MSRV 制約:** PoC-A Phase 0 matrix findings で **候補 5 中 3 (Slint / iced / egui) が Rust 1.80.0 workspace pin でハード落選**。残る winit+wgpu+glyphon は wgpu/glyphon を 2024 年当時の版まで pin する条件付き通過

PoC-A の当初 Phase 2 評価軸 (「レイアウトが組めるか」「ウィジェットが作れるか」「見た目を再現できるか」) には airspace / IME 二重化の 2 軸が含まれていなかったため、そのままでは本意思決定に使用できない構造だった。この 2 軸を加えると、候補のうち「フレームワークを採用しない」が唯一の合格解になる。

## Decision

**UI フレームワークは採用しない。chrome (サイドバー・ヘッダー・カード列・ダイアログ等) もターミナルと同一の Direct2D レンダリングパスで自前実装する。レイアウトは `taffy` (retained tree + immediate 表面層のハイブリッド) で単独調達する。**

PoC-A は本決定をもって終了。

詳細な採用アーキテクチャと実装順序は spec v2 参照:
- [`../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md)

## Consequences

### 正の帰結

- Airspace 問題を全面回避 (単一 DC 描画)
- IME 経路が単一のまま維持され、成熟した IMM32 実装 + ATOK 対応がそのまま活きる
- WebView2 レベルのメモリ / 起動遅延ペナルティを回避 (バイナリ数 MB、起動数十 ms、追加ランタイム不要)
- product identity (軽量ネイティブ + 日本語入力の質) との一貫性を保つ
- v1.0.0 で予定される TSF 移行時のコスト最小化 (`DispatchOp` 拡張による widget-level IME 抽象を今引くため)
- 既存 `noriba-render` (Direct2D / DirectWrite / DirectComposition) 資産を全面継続利用

### 負の帰結 (承知の上)

- デザインの試行錯誤速度は CSS に大きく劣る → Figma 等で先にデザイン確定させる運用へ
- アクセシビリティ (UIA) は完全に自前実装が必要 → 抽象に穴を空けて後続フェーズで対応
- ウィジェット自作コスト 1500-3000 LOC 見積が発生
- 想定外の標準部品が必要になった場合、個別に自作判断
- 単一 DC + 単一 swap chain "1 Present per WM_PAINT" pattern がターミナル高頻度出力と競合する可能性 (現時点 YAGNI、観測されたら AtlasEngine 方式へ昇格)

### 中立的影響

- 現行 IMM32 実装 (`composition.rs`, `window.rs` の WM_IME_* handlers、`IMR_QUERYCHARPOSITION` / `IMR_DOCUMENTFEED`) はそのまま流用、書き直しなし
- 現行 `DispatchOp` enum + monomorphised `DispatchFn` pattern もそのまま拡張

## Alternatives Considered

### Alternative 1: Slint 1.17.1

- **判定:** ❌ Phase 0 (M1 MSRV) でハード落選
- **理由:** `rust-version = "1.92"`、workspace pin 1.80.0 との乖離が大きい
- **他軸:** Windows サポート ✅、License (GPL-3.0 系、noriba OSS 方針で許容可) ✅、活発な保守 ✅
- **既知バグ:** Microsoft Pinyin IME 切り替え時 UI freeze ([slint #8716](https://github.com/slint-ui/slint/issues/8716))
- **仮に MSRV が緩和されても不採用の理由:** airspace + IME 二重化問題は依然として発生する。宣言的 DSL の恩恵は本アプリの主要複雑性 (terminal render + PTY) には効かない

### Alternative 2: iced 0.14.0

- **判定:** ❌ Phase 0 (M1 MSRV) でハード落選
- **理由:** `rust-version = "1.88"` + `edition = "2024"`、CLAUDE.md の edition2024 禁止方針 (`clap_lex` を理由に clap を採用しなかったのと同じ判断) に正面から抵触
- **他軸:** Windows Tier 1 サポート ✅、License MIT ✅、preedit IME 改善進行中 ✅ (0.14.0 で variable text size for preedit IME window 対応)
- **仮に MSRV が緩和されても不採用の理由:** winit の IMM32 実装を共有するため、winit 側の既知バグ (preedit 位置ズレ、[winit #3893](https://github.com/rust-windowing/winit/issues/3893)) を継承。既存の成熟した noriba IMM32 資産を捨てるメリットが無い

### Alternative 3: egui + eframe 0.36.2

- **判定:** ❌ Phase 0 (M1 MSRV) でハード落選
- **理由:** `rust-version = "1.95"` + `edition = "2024"` (iced と同一の落選理由)
- **他軸:** Windows サポート ✅、License MIT/Apache ✅、非常に活発 (週次に近いリリース頻度)
- **既知バグ:** Windows 11 IME 切り替え不可 ([egui #2317](https://github.com/emilk/egui/issues/2317))、IME 追跡 issue 未クローズ ([egui #248](https://github.com/emilk/egui/issues/248))
- **仮に MSRV が緩和されても不採用の理由:** Immediate mode 方針は本方針と共通だが、egui の linear placement layout では multi-pane workspace の Flexbox 相当が力不足。IM 方針だけを取るなら taffy 単独調達で十分

### Alternative 4: winit + wgpu + glyphon (自作 GPU レンダラ)

- **判定:** ⚠️ Phase 0 で条件付き通過 → 方針決定により最終見送り
- **Phase 0 通過条件:** winit 0.30.13 は `rust-version = "1.70"` で M1 単体通過するが、wgpu 最新版 (30.0.1、`rust-version 1.87`) は不通、2024 年当時の wgpu v22.0.0 (`rust-version = "1.74"`) まで pin する必要あり
- **不採用理由:**
  - wgpu/glyphon を 2024 年当時の版まで pin する技術的負債 (バグ修正・新機能・セキュリティ修正の恩恵を継続的に受けられない)
  - 既存の Direct2D 資産 + Windows Terminal AtlasEngine の実装参照可能性を捨てる ROI が悪い
  - `Window::set_ime_allowed` 等の winit IME API が過渡期にあり、Preedit 位置計算の修正が継続的に必要
- **将来的な検討:** 単一 DC 描画で 60fps 維持困難な事例が観測された場合、winit ではなく Windows Terminal AtlasEngine 方式 (waitable swap chain + 専用 render thread、Direct2D はそのまま) への昇格を検討 (spec v2 §3-2, §6 参照)

### Alternative 5: DComp interop (HWND ベース chrome + composition swap chain terminal)

- **判定:** 技術的には可能、しかし総コストが自作ウィジェット層を上回る
- **技術的可能性 (肯定):**
  - `IDCompositionDesktopDevice::CreateTargetForHwnd` + `CreateSurfaceFromHwnd` で layered child window を composition surface として合成可能
  - WinUI 3 の ContentIsland (Windows App SDK 2024-2025) で XAML tree に D3D surface を合成できる
  - Chromium・Windows Terminal で `CreateSwapChainForComposition` 使用実績あり
  - 実装自体は数百行程度
- **不採用理由 (総コスト):**
  - 描画二系統 (chrome / terminal) + 入力ルーティング二系統 + DPI 二系統 + A11y ツリー分割 の interop 起因の副次的複雑性が継続的な保守コストとして残る
  - フレームワーク chrome 側には Alternative 1-3 と同じ IME 二重化問題が残る (DComp では解決しない)
  - 洋一郎さん初稿の §1-1「実現不可能」表現は本 alternative の存在を反映して「割に合わない」にダウングレード済 (spec v2 §1-1 参照)

### Alternative 6: WebView2 (Tauri / Wry)

- **判定:** ❌ 商品性 (軽量ネイティブ) と直接矛盾
- **理由:** プロセス増加、RAM +100〜200MB、起動遅延、IPC 設計が必要
- **HTML canvas での terminal 描画:** 入力レイテンシと text render 品質で DirectWrite に届かない
- **デザイン実装速度:** 圧倒的に有利、これが唯一のメリット。しかし noriba のポジショニング (Warp 等競合に対する「軽い・速い・ネイティブ」立ち位置) と両立しない

### Alternative 7: 現構成 (D2D + Win32) — baseline (採用)

- **判定:** ✅ 採用
- **既に保有する資産:**
  - Direct2D / DirectWrite / DirectComposition レンダラ (`crates/noriba-render`)
  - IMM32 in-place composition (`composition.rs` + `window.rs`、ATOK 対応済、`IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` 実装済)
  - PTY 管理 (`noriba-pty`) + terminal state (`noriba-terminal`) + input encoding (`noriba-input`)
  - `DispatchOp` enum + monomorphised `DispatchFn` による安全な dispatch pattern
  - `SetTimer` silent failure workaround (`WM_NORIBA_BLINK`、専用スレッド + PostMessage 迂回、`window.rs:154-158`)
- **拡張が必要な部分:** ウィジェット層 (1500-3000 LOC 見積) + taffy レイアウト統合 + focus / event routing + アニメーション tick thread + panic hook

## Corrections applied to draft v1

洋一郎さん初稿 (2026-09-11) に対し、Claude Code による技術レビューで以下 5 補正を適用した。補正は独立の fork agent による adversarial cross-check + 既存 noriba コード照合で裏付けを取っている。

### 1. §1-1 airspace 表現: 「実現不可能」→「割に合わない」

- **draft 表現:** 「工夫では解決しない構造的制約」「実現不可能」
- **補正:** DComp interop (Alternative 5) の実在性を認めた上で、総コスト比較で不採用と明記
- **根拠:** `IDCompositionDesktopDevice::CreateTargetForHwnd` + WinUI 3 ContentIsland + Chromium / Windows Terminal の実装事例が存在
- **効果:** 決定は覆らないが、ADR の技術的健全性が上がり、将来の再検討で正しい根拠に基づける

### 2. §1-2 IME 根拠差替: 「独自 TSF」→「winit IMM32 共有 + 未成熟」

- **draft 表現:** 「egui / iced / Slint 系 → 各フレームワークの独自 IME 実装」
- **事実 (fork verify):** iced / egui / Slint は winit の IMM32 実装 (`WindowEvent::Ime`、IMM32 ベース) を共有している。独自 TSF ではない
- **補正:** 根拠を「winit IMM32 の既知バグと未成熟さ」+「既存 noriba IMM32 実装 (`IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` + ATOK `《...》` hint 対応) の成熟度」の対比に差替
- **根拠 issues:** [winit #3893](https://github.com/rust-windowing/winit/issues/3893), [slint #1644](https://github.com/slint-ui/slint/issues/1644), [egui #248](https://github.com/emilk/egui/issues/248), [egui #2317](https://github.com/emilk/egui/issues/2317), [slint #8716](https://github.com/slint-ui/slint/issues/8716)

### 3. §3-2 アニメーション駆動: SetTimer → PostMessage 迂回

- **draft 表現:** `SetTimer(hwnd, ANIM_TIMER, 16, None)` でアニメーション駆動
- **既存 noriba コード:** `crates/noriba-gui/src/window.rs:154-158` の `WM_NORIBA_BLINK` doc comment に、`SetTimer` が silent failure を起こすため PostMessage 迂回で運用中との記録あり
- **補正:** アニメーション tick も既存 blink tick と同じ「専用スレッド + `PostMessageW(hwnd, WM_NORIBA_ANIM_TICK)`」pattern を採用
- **追加検証 (fork):** システムタイマーの実効精度 (`USER_TIMER_MINIMUM = 10ms`、既定 15.6ms 刻み) は 60fps アニメには不十分、`timeBeginPeriod(1)` を呼ばない限り 16ms 目標は空振り
- **将来の昇格経路:** 単一 swap chain + 高頻度 terminal 出力の競合が観測されたら Windows Terminal AtlasEngine 方式 (waitable swap chain + 専用 render thread + `Present(1, 0)`) へ (spec v2 §6)

### 4. §3-4 コード規模見積: 200-300 行 → 1500-3000 行

- **draft 表現:** 「コアは 200〜300 行程度を想定」、§6 で「1000 行超えたら再検討」
- **事実 (fork verify):**
  - taffy は fundamentally retained tree を前提とする API (`LayoutPartialTree` / `CacheTree`)、IM との統合には diff/rebuild 層が必須
  - Blitz (Dioxus) / Bevy UI の統合パターンでも retained substrate + IM 表面層のハイブリッド
  - フォーカス管理、キーボードナビ、ヒットテスト、テキスト選択、drag&drop、hover/active 状態、theme adapter、A11y hook を含めると 200-300 行は不可能
- **補正:** コード規模見積を 1500-3000 行に上方修正、§6 の再検討ラインも 1000 → 6000 行に修正
- **内訳:** spec v2 §3-4 の内訳表参照

### 5. §1-3 ウィジェット洗い出し: 9 種類 → 15-18 種類

- **draft 表現:** 9 部品の表
- **見落とし (fork verify):** タブバー (noriba product core!) / 分割ペーン splitter / コンテキストメニュー / tooltip / モーダル overlay 本体 / drag ghost / toast / kinetic list / breadcrumb
- **補正:** ウィジェット表を 15-18 部品に拡張して再評価
- **結論への影響:** 部品数増加で「軽量」の根拠は数字が変わったが、依然として:
  - 部品の多くは共通 primitives の再利用で実装可能
  - フォーム系の標準複雑性 (バリデーション、日付ピッカー、リッチテキストエディタ、OS 連携 drag&drop) は不要
  - フレームワーク採用時にも独自スタイルで書き直しが必要な部品 (タブバー、splitter、context menu) が多い
- 結論 (フレームワーク不採用) は維持可能

### 追加の細かい指摘 (spec v2 に反映済)

- **§3-5 TextInputTarget API:** draft の `Option<&mut dyn TextInputTarget>` は Rust borrow checker と衝突 (IM で widget tree 走査中に App の他部分への借用と競合)。既存 `DispatchOp` enum を拡張する形で widget_id + event queue 間接化に変更
- **§3-6 モーダル合成順序:** アプリ内モーダル (scrim) 開閉アニメ中に OS ダイアログが上に開いても、別 HWND なので DWM が最前面で合成する (順序自体は問題なし)。背景ブラーは scrim だけで妥協
- **§3-7 `ID2D1SvgDocument`:** Windows 10 1703+ で使用可、ただし SVG 1.1 の filter や複雑アニメは非対応 (アイコン用途は OK)
- **§5 実装順序:** taffy retained substrate を明示 step 化、panic hook + アニメ tick thread も明示 step 化

## その後の変更 (2026-12-06 追記、Issue #349)

「UI フレームワークを使わない」「chrome もウィジェットも自作する」「レイアウトは `taffy`」の 3 点は今も成り立つ (`noriba-gallery`、`crates/noriba-gui/src/widget_tree/`)。次の 3 点は後の決定で狭まった、または覆った。

- **「単一 Direct2D レンダリング」**: macOS 対応で、描画は `noriba-render` の OS 非依存な `Canvas` / `FontLoader` / `RenderBackend` トレイトの向こうに置き、Windows は Direct2D、macOS は Metal + CoreText で描くようになった。「chrome と端末を OS ごとに 1 つの自前レンダラで描く」という原則は残っている ([ADR 0009](0009-macos-native-objc2-metal-coretext.md)、[ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md))。
- **「アプリ内モーダルは自前のオーバーレイで、別 HWND にしない」(spec v2 §3-6)**: v0.4.19 / v0.4.20 で、モーダルは別の OS ウィンドウ (Windows は owned window、macOS は sheet) になった。窓の中に描くのは、作れなかったときの代わりだけ ([ADR 0011](0011-modals-are-separate-os-windows.md))。
- **Alternative 6「WebView2 は却下」**: chrome と端末には今も使わないが、ファイルビューア (v0.5.0) と内蔵ブラウザ (v0.6.0) は WebView2 / WKWebView を使う。メモリ (Windows の WebView2 で約 195 MB、WKWebView で約 62 MB) は、ビューアを開いたときだけ作ることで受け入れた ([ADR 0016](0016-viewer-shares-one-os-webview.md)、[ADR 0018](0018-in-app-browser-separate-subsystem.md))。

## References

- **本 ADR 対象の spec:** [`../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md)
- **Superseded PoC-A spec:** [`../superpowers/specs/2026-09-10-noriba-poc-a-ui-framework-design.md`](../superpowers/specs/2026-09-10-noriba-poc-a-ui-framework-design.md)
- **Phase 0 findings (5 候補 MSRV 評価):** [`../superpowers/spikes/2026-09-10-poc-a-phase0-matrix.md`](../superpowers/spikes/2026-09-10-poc-a-phase0-matrix.md)
- **上位 design doc:** [`../superpowers/specs/2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md)
- **既存 IMM32 実装:** `crates/noriba-gui/src/composition.rs`, `crates/noriba-gui/src/window.rs:811-919`
- **既存 SetTimer workaround:** `crates/noriba-gui/src/window.rs:154-158` (`WM_NORIBA_BLINK` doc comment)
- **既存 WakeFn pattern:** `crates/noriba-gui/src/app.rs:296-305`, `crates/noriba-gui/src/window.rs:151-158`
- **既存 DispatchOp:** `crates/noriba-gui/src/window.rs:387-426`

### 外部参考

- **taffy:** [github.com/DioxusLabs/taffy](https://github.com/DioxusLabs/taffy)
- **Windows Terminal AtlasEngine:** [github.com/microsoft/terminal](https://github.com/microsoft/terminal) (`src/renderer/atlas/`)
- **IDCompositionDesktopDevice::CreateTargetForHwnd:** [Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondesktopdevice-createtargetforhwnd)
- **WinUI 3 ContentIsland:** [Microsoft Learn](https://learn.microsoft.com/en-us/windows/apps/develop/composition/content-island)
- **High-Performance Window Layering (Kenny Kerr, MSDN 2014):** [Microsoft Learn](https://learn.microsoft.com/en-us/archive/msdn-magazine/2014/june/windows-with-c-high-performance-window-layering-using-the-windows-composition-engine)
