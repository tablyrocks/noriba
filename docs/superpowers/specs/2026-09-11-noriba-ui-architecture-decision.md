# noriba UI アーキテクチャ決定: UI フレームワーク不採用、単一 Direct2D + 自作ウィジェット層

**作成日:** 2026-09-11
**対象バージョン:** v0.3.0 以降
**Status:** Accepted

**関連ドキュメント:**
- ADR: [`../../adr/0001-ui-framework-not-adopted.md`](../../adr/0001-ui-framework-not-adopted.md) (本決定の formal ADR)
- Supersedes: [`2026-09-10-noriba-poc-a-ui-framework-design.md`](2026-09-10-noriba-poc-a-ui-framework-design.md) (PoC-A 中止)
- 上位 design doc: [`2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)
- Phase 0 findings (5 候補中 3 が MSRV ハード落選): [`../spikes/2026-09-10-poc-a-phase0-matrix.md`](../spikes/2026-09-10-poc-a-phase0-matrix.md)
- 現行 IMM32 実装: `crates/noriba-gui/src/composition.rs`, `crates/noriba-gui/src/window.rs`
- 現行 WakeFn / PostMessage pattern: `crates/noriba-gui/src/app.rs`, `crates/noriba-gui/src/window.rs`

**本 spec の由来:**
洋一郎さんの意思決定文書 (2026-09-11 draft) をベースに、Claude Code による技術レビューで以下 5 補正を適用した v2 版:
1. §1-1 airspace 表現を「実現不可能」→「割に合わない」にダウングレード (DComp interop の実在性を反映)
2. §1-2 フレームワーク独自 IME の主張を差替 (iced/egui/Slint は winit の IMM32 実装を共有、独自 TSF ではない)
3. §3-2 アニメーション駆動を SetTimer → 専用スレッド + PostMessage 迂回に統一 (既存 blink tick workaround との整合)
4. §3-4 コード規模見積 200-300 行 → 1500-3000 行 (taffy retained substrate + 補助機構含む)、§6 再検討ラインも上方修正
5. §1-3 ウィジェット表を 9 種類 → 15-18 種類に拡張 (tab bar / splitter / context menu / tooltip / modal overlay 本体 / drag ghost / toast / kinetic list / breadcrumb 追加)

補正の詳細技術根拠は独立の fork agent による adversarial cross-check + 既存 noriba コード照合により裏付け済 (ADR §Corrections applied to draft v1 参照)。

---

# 決定：UI フレームワークは採用しない — 単一 D2D レンダリング + 自作ウィジェット層で進める

UI フレームワーク選定 PoC について、方針を決定した。**UI フレームワークは採用せず、chrome (サイドバー・ヘッダー・カード列・ダイアログ等) もターミナルと同一の Direct2D レンダリングパスで自前実装する。** PoC は本決定をもって終了とする。

以下、決定の根拠と採用アーキテクチャ、実装順序を示す。

---

## 1. 根拠

### 1-1. Airspace 問題は工夫では解決しない構造的制約であり、確定済みのデザイン要件と正面衝突する — DComp interop の総コストは自作ウィジェット層を上回る

HWND は「矩形・不透明・常に合成コンテンツの最前面」という OS レベルの性質を持つ。素朴に UI フレームワークで chrome を作り、ターミナルを子 HWND として埋める構成では、以下がすべて実現不可能になる。

- ターミナルカードの**角丸**（矩形 HWND が角を突き抜ける）
- カードの**ソフトシャドウ**（境界で破綻する）
- **ターミナル面の上に出るオーバーレイ**：コマンドパレット、ドロップダウン、ツールチップ、トースト、ドラッグ中のゴースト
- リサイズ時の**外枠とターミナルの同期**（別々の Present タイミングになりズレる）

これらは「あったら嬉しい」ではなく、確定済みの UI デザインが前提としている要件である。

**技術的可能性 (要件を満たす迂回策の存在):**

DirectComposition の visual tree (`IDCompositionDesktopDevice::CreateTargetForHwnd` + `CreateSurfaceFromHwnd`) を使えば layered child window を composition surface として合成でき、角丸・シャドウ・変形・オーバーレイは技術的には実現可能である。WinUI 3 の ContentIsland (Windows App SDK 2024-2025) もこの方式で XAML tree に D3D surface を合成できる。Chromium・Windows Terminal も `CreateSwapChainForComposition` を利用している実例がある。

**しかし総コストで比較すると:**

| 選択肢 | 実装内容 | 副次コスト |
|---|---|---|
| DComp interop | フレームワーク chrome + composition swap chain で埋め込む terminal | 描画二系統 + 入力ルーティング二系統 + DPI 二系統 + A11y ツリー分割 の interop 起因の副次的複雑性が長期の保守コストとして残る |
| 単一 DC 自作 | chrome も terminal も同一 `ID2D1DeviceContext` に描く | ウィジェット 15-18 部品の自作 (§1-3) |

前者は interop 実装自体は数百行程度で済むが、副次コスト (フォーカス遷移バグ・DPI 不整合・A11y 分断) が継続的な保守負担になる。**加えて、フレームワーク側の chrome には引き続き §1-2 の IME 二重化問題が残る。**

**同一の `ID2D1DeviceContext` に chrome とターミナルを描けば、この問題群は発生しない。** 既に D2D レンダラを保有しているため、これが最短経路である。**すなわち「技術的可能性ではなく総コストの問題として取らない」判断である。**

### 1-2. UI フレームワークを入れると IME 経路が二重化し、本プロダクト最大の差別化要素が壊れる

現在の実装は IMM32 ベースの inline composition (`WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION` / `ImmGetCompositionStringW` / `GCS_COMPATTR`) で、ATOK での動作実績がある。IMM32 の入力コンテキスト (HIMC) は **HWND 単位**である。

UI フレームワークを導入すると、そのフレームワーク独自の入力経路が並走する。

- **WebView2 系** → WebView2 内部の TSF ベース実装
- **iced / egui / Slint (winit backend 系)** → **winit の Windows IME 実装 (`WindowEvent::Ime`、IMM32 ベース) を共有**

**重要な事実確認:** iced / egui / Slint は「各フレームワーク独自の TSF 実装」を持つのではなく、**winit の IMM32 実装を共有** している。しかし winit の IMM32 実装には以下の既知バグが多く残る:

- [winit #3893](https://github.com/rust-windowing/winit/issues/3893) 中国語 preedit の描画位置ズレ (2026 時点未解決)
- [slint #1644](https://github.com/slint-ui/slint/issues/1644) 中国語 IME 入力不可 (macOS)
- [egui #248](https://github.com/emilk/egui/issues/248) IME サポート追跡 issue (未クローズ)
- [egui #2317](https://github.com/emilk/egui/issues/2317) Windows 11 で IME を切り替えられない
- [slint #8716](https://github.com/slint-ui/slint/issues/8716) Microsoft Pinyin IME 切り替え時に UI がフリーズ (Phase 0 findings 参照)
- preedit スタイル (`GCS_COMPATTR`) の下線色サポート不完全
- ATOK 固有動作 (`《...》` hint 等) の対応は数件のみ

**既存の noriba IMM32 直接実装** (`composition.rs` + `window.rs`) は既に成熟している:

- `IMR_QUERYCHARPOSITION` (候補ウィンドウ位置を preedit character に固定) 実装済
- `IMR_DOCUMENTFEED` (ATOK 推測変換用の周辺文脈提供) 実装済
- ATOK の `《...》` hint (`ATTR_TARGET_NOTCONVERTED` = attr 3) の `AttrStyle::Hint` 分類実装済
- `read_ime_composition_string` / `read_ime_composition_attrs` / `read_ime_cursor_wchar` 完備

結果として発生する問題 (フレームワーク導入時):

- 検索ボックスで変換中にターミナルへフォーカスが移ると**変換が消える／状態が壊れる**
- IME の ON/OFF・変換モードが**二系統で二重管理**になる
- 候補ウィンドウの位置制御が二系統になり、片方だけ DPI スケーリングでズレる
- winit 側の既知バグ (上記) に引きずられる
- **既存の成熟した noriba IMM32 資産を捨てて未成熟な winit IMM32 実装に乗り換える合理性がない**

**「IMM32 と TSF の混在は避けるべき」の precision:** Windows 内部で IMM32 は CUAS (Cicero Unaware Application Support) 層経由で TSF 上にエミュレートされる。**同一 HWND 内で IMM32 メッセージと TSF `ITextStoreACP` を混在させる**とフォーカス管理と composition state が破綻する (異なる HWND なら共存可能)。移行するなら同一 HWND 内で全体を一度に移行する必要がある。

逆に、**単一 HWND を維持すれば `WM_IME_*` はすべて既存の `wnd_proc` に到達する。** 新しいテキスト入力ウィジェット (検索ボックス、コマンドパレット、ダイアログの入力欄) を追加するコストは「フォーカス先へのルーティング」だけで、新規 COM オブジェクトの実装はゼロ。TSF を採用していた場合に必要だった `ITfDocumentMgr` の per-widget 生成と `ITfThreadMgr::SetFocus()` 切り替えも不要。

「日本語入力が正しく動くターミナル」は本プロダクトの明確な競争優位である。ここを二重化する / 既存資産を捨てる選択は取れない。

### 1-3. 必要なウィジェットは 15-18 種類程度で、フレームワークの投資対効果が成立しない

現行デザインから必要な部品を洗い出すと以下の通り (v1 draft の 9 種類から実数を修正):

| # | 部品 | D2D 実装 |
|---|------|----------|
| 1 | 角丸パネル / カード | `FillRoundedRectangle` + `DrawRoundedRectangle` |
| 2 | ソフトシャドウ | 9-slice プリベイクしたぼかしビットマップ |
| 3 | リスト行 (hover / selected) | 矩形 + テキスト + 状態色 |
| 4 | バッジ (ACTIVE / GIN / JOB / WATCH) | 角丸 + 小テキスト |
| 5 | ステータスドット | `FillEllipse` |
| 6 | ボタン | 角丸 + テキスト + hover |
| 7 | ツリー開閉トグル + tree body | `ID2D1SvgDocument` またはアイコンフォント + hit rects + expand/collapse state |
| 8 | テキスト入力 (検索・フォーム) | DirectWrite + 既存 IMM32 経路 (§3-5) |
| 9 | スクロールバー | 矩形 2 つ + drag state |
| 10 | **タブバー / タブ切替** (noriba の product core) | 角丸 + テキスト + close ボタン + hit rects |
| 11 | **分割ペーン境界 (splitter) + ドラッグハンドル** | 矩形 + hit rect + drag cursor + drag state |
| 12 | **コンテキストメニュー** (自前実装、§3-7 参照) | 角丸パネル + リスト行 + focus trap |
| 13 | **ツールチップ** | 角丸パネル + 遅延タイマー + hover 追従 + delayed dismiss |
| 14 | **モーダル overlay 本体 (scrim + panel container)** | 半透明矩形 + パネル + focus trap (§3-6) |
| 15 | **ドラッグゴースト (半透明のカード追従)** | 半透明カード + マウス追従 + drop target ハイライト |
| 16 | **トースト / 通知** | 角丸パネル + スライドイン + auto-dismiss timer + stack management |
| 17 | **キネティックスクロール可能なリスト** | クリップ矩形 + オフセット + 慣性計算 + overscroll |
| 18 | **breadcrumb** | テキスト行 + 区切り + hit rects |

UI フレームワークが本来解決するのは「多様な標準部品の提供」と「フォーム系の複雑な状態管理」である。本アプリにはそのどちらも存在しない。本アプリの複雑性はターミナルレンダリング・PTY 管理・プロセス管理に集中しており、**それらは既に自前実装済みである。** つまりフレームワークが担う領域が実質的に存在しない。

15-18 部品は 9 部品時の見積より多いが、依然として:
- 部品の多くは「角丸パネル / hit test / focus 状態 / hover」の共通基盤で実装可能 (10 個の primitives × バリエーション)
- フォーム系のバリデーション、日付ピッカー、リッチテキストエディタ、OS 連携ドラッグ&ドロップのような標準的な GUI complexity は不要
- タブバー・splitter・context menu は noriba の product core (multi-terminal workspace) を構成する部品であり、フレームワーク採用時にも独自スタイルで書き直しが必要になる可能性が高い

総合すると、taffy による layout + 上記 15-18 部品の自作コストは、UI フレームワーク採用時の airspace + IME + A11y interop コスト + 未成熟な IMM32 実装に乗り換えるリスクを下回ると判断する。

### 1-4. フレームワーク採用の唯一の実質的メリット（レイアウト）は単独調達できる

フレームワークを検討する最大の動機は Flexbox 相当のレイアウトエンジンだが、これは [`taffy`](https://github.com/DioxusLabs/taffy) (Rust 製、Flexbox / CSS Grid、Dioxus・Bevy が採用) で単独調達できる。taffy は**レイアウト計算のみを行い、描画には一切関与しない。**

つまり、描画・入力・IME の主権を明け渡すことなく、レイアウトだけを買うことができる。フレームワークを丸ごと採用する必要はない。

**注意:** taffy は fundamentally retained tree を前提とする API (`LayoutPartialTree` / `CacheTree`) を持つため、純粋な immediate mode との統合パターンには少し工夫が要る。詳細は §3-4 参照。

### 1-5. 製品要件（軽量・高速起動・低メモリ）と整合しない選択肢がある

本アプリは Warp 等の競合に対して「軽い・速い・ネイティブ」を立ち位置とする。

- **Win32 + D2D:** バイナリ数 MB、起動数十 ms、追加ランタイム不要
- **WebView2 系:** プロセス増加、RAM +100〜200MB、起動遅延、IPC 設計が必要

WebView2 系はデザイン実装速度では圧倒的に有利だが、上記の商品性と直接矛盾する。

### 1-6. 前例が本決定を支持している

- **Windows Terminal:** chrome は XAML (WinUI Islands) だが、テキスト描画は自作の **AtlasEngine** (DirectWrite + D3D)。既存フレームワークではターミナル描画要件を満たせないという判断
- **Warp / Zed:** UI 全体を自作 GPU レンダラ (Zed の場合は GPUI、Windows では DirectX バックエンド) で構築

本プロジェクトは**この道の最難関であるターミナルレンダラを既に保有している。** 残っているのは、彼らが通った道の中で最も難易度の低い区間である。

### 1-7. Rust という言語制約が選択肢をさらに狭める

- **WinUI 3 / XAML Islands:** XAML マークアップコンパイラを前提とするため、Rust からの実用的な利用は現実的でない
- **iced / egui / Slint:** Phase 0 matrix findings で **候補 3 つとも Rust 1.80.0 MSRV でハード落選**。仮に MSRV が緩和されても、winit IMM32 共有の問題 (§1-2) と airspace 問題 (§1-1) は残る
- **winit + wgpu + glyphon (自作 GPU):** Phase 0 で条件付き通過 (wgpu を 2024 年当時の v22 まで pin) だったが、既存 Direct2D 資産 + Windows Terminal AtlasEngine の実装参照可能性を捨てる ROI が悪い
- **GPUI (Zed):** 外部利用者向け API が安定していない。**参照実装として読む価値は高いが、依存すべきではない**

---

## 2. PoC の評価軸に誤りがあった点について

これは PoC の作業品質の問題ではなく、**評価軸の設定の問題**である。

PoC-A spec (`2026-09-10-noriba-poc-a-ui-framework-design.md`) は主に「レイアウトが組めるか」「ウィジェットが作れるか」「見た目を再現できるか」を Phase 2 で測定する計画だった。しかし本件の実際の争点は以下 2 点である。

1. **既存 D2D 描画面をそのフレームワークと合成できるか** (airspace / DComp interop コスト)
2. **IME 経路が単一に保てるか** (IMM32 の既存実装を全ウィジェットで共用できるか、winit IMM32 の未成熟さを許容できるか)

この 2 軸が Phase 2 の合否条件に含まれていなかったため、PoC の Phase 2 結論は本意思決定には使用できない構造になっていた。この 2 軸を条件に加えると、**候補のうち「フレームワークを採用しない」が唯一の合格解になる。**

なお、PoC の Phase 0 成果は破棄しない。Phase 0 matrix findings (`docs/superpowers/spikes/2026-09-10-poc-a-phase0-matrix.md`) で判明した「5 候補中 3 が Rust 1.80.0 MSRV でハード落選、残る 1 も条件付き通過」の事実は、本決定の裏付けとして ADR (`docs/adr/0001-ui-framework-not-adopted.md`) の Alternatives Considered セクションに記録している。

---

## 3. 採用アーキテクチャ

### 3-1. 全体構成

```
単一 HWND
  └ 単一 DXGI swapchain（flip model）
      └ 単一 ID2D1DeviceContext
          ├ chrome（サイドバー / ヘッダー / カード列 / ステータスバー）
          ├ ターミナル面 × N（既存レンダラを同一 DC に描画）
          └ オーバーレイ（scrim / モーダル / トースト / ツールチップ / drag ghost）
```

1 フレームで全要素を同一 DC に描画し、1 回 Present する。DPI・テーマ・入力・IME がすべて単一系統になる。

### 3-2. 【最優先】描画駆動を `WM_PAINT` に一本化する

**これは他のすべての作業の前提となる土台である。最初に着手する。**

**理由:** `IFileDialog::Show()`、`TrackPopupMenu()`、`TaskDialogIndirect()` は **OS 側が独自のモーダルメッセージループを回す。** 自前の `WaitMessage()` ベースのレンダーループはその間まったく回らない。結果として、ダイアログ表示中に背景のターミナルが固まり、ダイアログを動かすと背景が描画されず黒く残る。

```rust
// ❌ 現状想定される設計（モーダルループ中に停止する）
loop {
    WaitMessage();
    pump_messages();
    if dirty { render(); }
}

// ✅ 採用する設計
// ターミナル出力スレッド → InvalidateRect(hwnd, None, false)
// wnd_proc: WM_PAINT => { render(); }
// アニメーション中のみ 専用スレッドが 16ms sleep → PostMessageW(hwnd, WM_NORIBA_ANIM_TICK)
//   (SetTimer は使わない — 下記「既存 workaround との整合」参照)
// 非アニメーション時は再描画しない (バッテリー消費の観点で重要)
```

`WM_PAINT` は OS のモーダルループ中も配送されるため、この設計にすれば背景が生き続ける。

**アニメーション tick の設計 (既存 workaround との整合):**

現行 noriba では `SetTimer` が silent failure を起こすことが観測されており、blink tick (`window.rs:154-158`) は既に「専用スレッド + `PostMessageW(hwnd, WM_NORIBA_BLINK)`」の pattern に迂回して運用している。**アニメーション tick も同じ pattern を採用する。**

具体的には:

- `WM_NORIBA_ANIM_TICK = WM_APP + 3` を定義 (既存 `WM_NORIBA_WAKE = WM_APP + 1`、`WM_NORIBA_BLINK = WM_APP + 2` に続く)
- アニメーション中のみ、専用 tick thread が `sleep(16ms)` → `PostMessageW(hwnd, WM_NORIBA_ANIM_TICK)` を発行
- `wnd_proc` は `WM_NORIBA_ANIM_TICK` を受けて `InvalidateRect` する → 次の `WM_PAINT` でアニメーション frame を描画
- アニメーション終了で tick thread は `sleep(large)` 状態に入る (あるいは条件変数で待機)

**この選択の理由:**

1. noriba では `SetTimer` が silent failure を起こすことが既に観測されており (`window.rs:154-158` の doc comment 参照)、blink tick は既に PostMessage 迂回で運用中
2. 同じ pattern で統一することで cognitive overhead が下がり、既知の workaround を再利用できる
3. システムタイマーの実効精度 (`USER_TIMER_MINIMUM = 10ms`、既定 15.6ms 刻み) は 60fps アニメには不十分。専用スレッド + `sleep` の方が細かく制御可能

**将来的な昇格 (再検討条件):**

単一 DC + 単一 swap chain の "1 Present per WM_PAINT" pattern がターミナル高頻度出力 (`printf` 連打・大量ログ) と競合し、frame drop や tearing が観測された場合、Windows Terminal AtlasEngine 方式 (`CreateSwapChainForComposition` + `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT` + 専用 render thread + `WaitForSingleObject(frameLatencyWait, INFINITE)` + `Present(1, 0)`) への昇格を検討する。詳細は §6 の再検討条件参照。

### 3-3. レイアウト：`taffy` を採用（retained substrate + IM 表面層のハイブリッド）

Flexbox / Grid でレイアウトツリーを定義し、確定した矩形を D2D で描画する。CSS と同等の記述性を得ながら、描画は完全に自前のまま維持する。

**重要:** taffy は fundamentally **retained tree** を前提とする API (`LayoutPartialTree` / `TraversePartialTree` / `CacheTree` trait) を持つ。純粋な immediate mode との統合には以下 2 パターンがある:

- **(a) 安定 hash + diff (推奨):** IM で生成したウィジェット spec から node ID を安定 hash して retained tree を diff。taffy 側の `CacheTree` キャッシュを活かす
- **(b) 毎フレーム完全 rebuild:** 数百ノード規模なら 1-2ms 追加程度で許容範囲だが、キャッシュ効果を捨てる

**採用パターン:** (a) を基本とする。実装参考: Blitz (Dioxus 系) の `LayoutPartialTree` 実装、Bevy UI の taffy 統合。

**diff/rebuild 層のコストは §3-4 のコード規模見積 (1500-3000 LOC) に含まれる** — 洋一郎さんの初稿では「200-300 行」だったが、これは taffy retained substrate + focus 管理 + hit test + IME routing + theme + アニメーションを合わせると届かない見積であり、修正した。

### 3-4. ウィジェット：Immediate Mode を採用（retained tree は採用しない）

- ウィジェット ID は「親のハッシュ + キー」で生成
- hover / active / focus のみフレーム間で保持
- **コアは 1500-3000 行程度を想定**

**内訳の目安:**

| 領域 | 想定 LOC |
|---|---|
| ウィジェット primitives (15-18 部品、§1-3) | 600-1000 |
| フォーカス管理 + キーボードナビゲーション | 200-400 |
| ヒットテスト + マウス routing | 150-300 |
| taffy retained substrate + diff (§3-3) | 200-400 |
| IME routing + `DispatchOp` 拡張 (§3-5) | 150-250 |
| Theme adapter + ブラシキャッシュ | 100-200 |
| アニメーション state + easing | 100-200 |
| A11y hook (穴を空けるだけ) | 50-100 |
| **合計目安** | **1550-2850** |

retained なウィジェットツリーはイベント配線と状態同期のコストが本規模に見合わない。本アプリの chrome はフレームごとに再構築しても十分軽量である (この方針は維持)。

### 3-5. 入力と IME：既存 `DispatchOp` enum を拡張する形で間接化

現行 `window.rs` の `WindowHandler` は `dyn` を使わず、`DispatchOp` enum + monomorphised `DispatchFn` で dispatch している (SetWindowLongPtrW が thin pointer しか保存できない制約のため)。この pattern を維持しつつ、新しいテキスト入力ウィジェットに対応するため、以下の拡張を行う。

**設計:**

- `DispatchOp` に **`widget_id: WidgetId`** フィールドを追加した variant を導入 (例: `DispatchOp::WidgetImeComposition { widget_id: WidgetId, text, attrs, cursor_wchar }`)
- `App` 内に `focused_widget: Option<WidgetId>` を保持
- `wnd_proc` は `App::focused_widget()` を参照して DispatchOp を発行、App は widget_id から適切な widget storage を索引して更新
- 現行の TerminalPane 向け経路 (widget_id なしの `DispatchOp::ImeComposition`) も後方互換のため維持

```rust
// window.rs (擬似コード) — 既存 IMM32 パースはそのまま流用
WM_IME_COMPOSITION => {
    let flags = lparam.0 as u32;
    if flags & GCS_COMPSTR.0 != 0 {
        let text = read_ime_composition_string(hwnd, GCS_COMPSTR)
            .map(|buf| String::from_utf16_lossy(&buf))
            .unwrap_or_default();
        let attrs = read_ime_composition_attrs(hwnd);
        let cursor_wchar = read_ime_cursor_wchar(hwnd);

        // 新規: 現在フォーカスされているウィジェットへ dispatch
        //       (widget_id は App が保持、DispatchOp 経由で widget_id 付きで届く)
        call_handler(DispatchOp::WidgetImeComposition {
            text, attrs, cursor_wchar,
        });
    }
    set_ime_composition_pos(hwnd);
    LRESULT(0)
}
```

```rust
// App 側 (擬似コード)
struct App {
    focused_widget: Option<WidgetId>,
    widget_state: HashMap<WidgetId, WidgetState>,
    // ...
}

impl WindowHandler for App {
    fn on_widget_ime_composition(&mut self, text: String, attrs: Vec<u8>, cursor_wchar: usize) {
        // widget_id は App 自身の focused_widget から取得
        let Some(wid) = self.focused_widget else { return; };
        if let Some(state) = self.widget_state.get_mut(&wid) {
            state.on_composition_update(&CompositionState::new(text, attrs, cursor_wchar));
        }
    }
    // ...
}
```

**なぜ `Option<&mut dyn TextInputTarget>` を採用しないか:**

洋一郎さん初稿の `focused_text_target(&mut self) -> Option<&mut dyn TextInputTarget>` は Rust の borrow checker と衝突する。IM で widget tree を走査中 (App の他部分への借用が active) の状態で App から `&mut dyn TextInputTarget` を取り出せない。event queue + widget_id による間接化がほぼ必須。現行の `DispatchOp` パターンは既にこの間接化と整合するため、そのまま拡張するのが自然。

**既存の IMM32 実装は書き直さない。**

`crates/noriba-gui/src/composition.rs` の `CompositionState` / `AttrStyle` / `segment_attrs`、`crates/noriba-gui/src/window.rs` の `read_ime_composition_string` / `read_ime_composition_attrs` / `read_ime_cursor_wchar` / `set_ime_composition_pos` / `IMR_QUERYCHARPOSITION` / `IMR_DOCUMENTFEED` ハンドリングは全て流用する。追加するのは以下のみ:

1. `DispatchOp` に widget_id 付き variant を追加
2. `App::focused_widget` フィールド + getter
3. widget-by-widget の focus 保持 + Tab 循環

**必ず実装すること:**

- **フォーカス移動時に `ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0)`** を呼ぶ。これを忘れると変換中の文字列がウィジェット間で移動する不具合になる
- 候補ウィンドウ位置は `ImmSetCompositionWindow` + `CFS_POINT` に加えて、**`ImmSetCandidateWindow` + `CANDIDATEFORM { dwStyle: CFS_EXCLUDE, rcArea: 現在行の矩形 }`** を併用する。候補リストがターミナル出力を隠すのを防ぐ
- **`ImmSetCompositionWindow` / `ImmSetCandidateWindow` に渡す座標は client 座標の物理ピクセル**である。D2D は DIP なので必ず `dip_to_px()` ヘルパを経由する (`px = dip * dpi / 96.0`)。この変換漏れは高 DPI 環境での候補ウィンドウ位置ズレの主要原因
- テキスト入力対象にフォーカスが無い状態では IME を閉じる (`ImmSetOpenStatus(himc, false)`)。ウィジェットごとの IME ON/OFF 状態を記憶して復帰させると体験が良い

**この抽象化を今引くことが、v1.0.0 で予定されている TSF 移行のコストを最小化する。** 移行時は「`wnd_proc` が `DispatchOp::WidgetImeComposition` を発行」から「`ITextStoreACP` 実装が `DispatchOp::WidgetImeComposition` を発行」へバックエンドを差し替えるだけで済み、ウィジェット側のコードは変更不要になる。逆に、この境界を引かずに検索ボックスへ IMM32 を直接書き足すと、v1.0.0 で移行対象が 2 箇所以上に増える。

### 3-6. ダイアログ：3 分類で扱いを分ける

| 分類 | 対象 | 方針 |
|---|---|---|
| OS 標準に委譲 | ファイル / フォルダ選択、フォント選択、色選択、印刷、資格情報 | **自作しない**。`IFileOpenDialog` に `FOS_PICKFOLDERS \| FOS_FORCEFILESYSTEM` を指定。親 HWND を渡すだけでモーダル化される |
| アプリ内モーダル | 新規プロジェクト、新規ターミナル、削除確認、終了確認、コマンドパレット | **自前オーバーレイ**。別 HWND にしない (§1-1, §1-2 の理由がそのまま適用される) |
| OS ダイアログを使う例外 | panic 時のクラッシュ通知 | **`MessageBoxW` を使用。** panic hook で自作 UI を使うと、その UI 自体が壊れている可能性があり何も表示されないリスクがある |

アプリ内モーダルの設計:

```rust
struct App {
    modal_stack: Vec<Modal>,            // 重ねられる（設定の上に確認ダイアログ等）
    focus_before_modal: Vec<WidgetId>,  // 閉じたら復帰させる
}

fn route_input(&mut self, ev: InputEvent) {
    if let Some(top) = self.modal_stack.last_mut() {
        top.handle(ev);
        return;                          // 背後へ絶対に漏らさない
    }
    self.main_ui.handle(ev);
}
```

モーダルの本質は描画ではなく**入力の排他**である。実装時のチェックリスト:

- **`Esc` をターミナルへ漏らさない** (PTY に ESC シーケンスが飛ぶ事故になる)
- 開く前の `focus_id` を保存し、閉じたら復帰させる
- Tab 循環を最上位モーダル内にトラップする
- Enter で既定ボタン確定、Esc でキャンセル
- scrim (半透明の暗幕) でクリックを吸収。破壊的操作の確認ダイアログでは scrim クリックで閉じない
- 開閉アニメーションは opacity `0→1` + scale `0.96→1.0`、140ms、ease-out-cubic。閉じるときは 100ms (待たされる感を出さない)
- 背景ブラーを行う場合は**開く瞬間に 1 回だけ** `CLSID_D2D1GaussianBlur` をかけてビットマップにキャッシュする。毎フレームのブラーは行わない。背景のターミナル出力を動かし続けたい場合はブラーを諦め、単純な暗幕 (黒 40% 程度) にする

**OS ダイアログが開いている間の合成順序:**

アプリ内モーダル (自前 scrim) 開閉アニメ中に OS ダイアログが上に開いた場合、OS ダイアログは別 HWND なので DWM が最前面で合成する。順序自体は問題ない (fork agent 検証で確認済)。ただし背景ブラーが 9-slice キャッシュだと、モーダル開閉遷移中にサイズ変更が入ると再ブラー必要になるため、**scrim だけで妥協する現行方針を採用**。

**panic hook の `MessageBoxW`:**

`MessageBoxW` 自体もモーダルループを回す。そこで background thread の render loop (もしあれば) が停止しないよう `MB_TASKMODAL` を選び親 HWND を渡さない pattern を採用する。ただし本 spec では render loop 分離はしていないため、panic hook 内では `WM_NORIBA_WAKE` を post しても pump されない — panic hook は「ユーザーへ通知して exit」だけを目的とし、通知後の render は諦める。

**設定画面はモーダルダイアログにしないこと。** フォント、テーマ、キーマップ、シェル、スクロールバック行数、IME 挙動、ショートカット等、設定項目は必ず増加する。ダイアログで開始すると巨大なスクロール領域になって破綻する。フルページまたは右パネルのタブ付きビューとする。モーダルでないことにより、設定変更の結果を背後のターミナルで即座に確認できるという利点もある。

### 3-7. その他の実装方針

- **角丸・影:** `FillRoundedRectangle` + 9-slice プリベイク影ビットマップ (毎フレームの Shadow エフェクトより高速)
- **アイコン:** `ID2D1SvgDocument` (Windows 10 1703+) で SVG を直接描画。ただし SVG 1.1 の filter や複雑アニメは非対応 — アイコン用途は OK、複雑 SVG は pre-rasterize
- **テーマ:** 色トークンの struct + ブラシキャッシュ。`WM_SETTINGCHANGE` でダーク／ライト追従
- **ウィンドウ枠:** `WM_NCCALCSIZE` でカスタムフレーム + `DwmExtendFrameIntoClientArea`、Windows 11 の角丸は `DWMWA_WINDOW_CORNER_PREFERENCE`
- **DPI:** レイアウトは全て DIP、`WM_DPICHANGED` で `SetDpi`
- **コンテキストメニュー:** 自前実装 (`TrackPopupMenu` はダークテーマ追従とデザイン一貫性で不利)
- **アクセシビリティ (UIA):** 今フェーズでは実装しない。ただし**ウィジェット構造体に `role` / `name` / `bounding_rect` フィールドを持たせて、UI Automation プロバイダを後から実装できる穴を空けておく**。後付けでこれを入れるのは高コストになる
- **panic hook:** 現行 noriba には未実装。§3-6 の `MessageBoxW` 方針を採るなら、`std::panic::set_hook` で hook をセットし、backtrace を tracing に流しつつ MessageBoxW でユーザー通知 → `std::process::exit(1)` する。§5 実装順序に含める

---

## 4. 認識しているトレードオフ

本決定は以下のコストを承知の上で行っている。隠さず記録する。

1. **デザインの試行錯誤速度は CSS に大きく劣る。**
   → 対策: デザインは Figma 等で先に確定させ、実装は一度で入れる運用にする。実装しながらデザインを探る進め方は取らない

2. **アクセシビリティ (UIA) は完全に自前実装が必要。**
   → 対策: §3-7 の通り設計に穴を空け、実装は後続フェーズ

3. **想定外の標準部品が必要になった場合、自作コストが発生する。**
   → 発生時に個別判断。現行デザインの範囲では §1-3 の 15-18 種類で充足する

4. **「車輪の再発明」に見える。**
   → 実際に再発明する車輪は 15-18 個であり、かつ最も大きい車輪 (ターミナルレンダラ) は既に自作済み

5. **単一 DC + 単一 swap chain の "1 Present per WM_PAINT" pattern はターミナル高頻度出力と競合する可能性がある。**
   → 現時点では YAGNI で採用。競合が観測されたら §6 の再検討条件により Windows Terminal AtlasEngine 方式へ昇格

---

## 5. 実装順序

1. **`WM_PAINT` 一本化と `render()` の分離** (他のすべての前提。最優先)
2. **アニメーション tick thread + `WM_NORIBA_ANIM_TICK`** (§3-2 の PostMessage 迂回 pattern、既存 blink tick と同じ形)
3. **panic hook + `MessageBoxW`** (§3-7、他の作業を安全に進めるため早期に)
4. **`DispatchOp` 拡張 + widget_id 付き IME variant + `App::focused_widget`** (既存 IMM32 実装の共用化。入力の設計は後から直すのが最も高コストなため早期に)
5. **taffy retained substrate + IM 表面層の統合基盤** (Step 6 のウィジェット層の土台)
6. **最小 IM ウィジェット層 (カード / リスト行 / バッジ / ボタン / スクロールバー)** (§1-3 の primitives 5 個から着手)
7. サイドバー・ヘッダー・上段カード列の実装
8. `modal_stack` + scrim + focus trap、新規ターミナルダイアログ
9. `IFileDialog` 連携、設定パネル (フルページ)
10. タブバー・splitter・context menu (product core 部品、§1-3 の #10-12)
11. tooltip・toast・drag ghost (§1-3 の #13, #15, #16)
12. UIA プロバイダ、TSF 移行 (v1.0.0)

**v1 draft からの変更点:**

- Step 2 (アニメーション tick) を明示追加 (draft では Step 1 に包含)
- Step 3 (panic hook) を明示追加 (draft では §3-7 に一行だけ)
- Step 5 (taffy substrate) を明示追加 (draft では Step 3 に包含していたが、依存的に先に固めるべき)
- Step 10-11 で §1-3 拡張分の部品実装を明示

---

## 6. 本決定を再検討する条件

決定を固定化しないため、以下が観測された場合は再検討する。

- **フレームレート:** 単一 DC 描画で目標フレームレート (60fps) を維持できないことがプロファイル結果で示された場合
- **コード規模:** IM ウィジェット層のコア実装が想定 (1500-3000 行) の **2 倍以上 (6000 行超)** に膨らんだ場合
- **描画競合:** ターミナル面と chrome の描画要件が本質的に競合する具体的事例が発生した場合
- **swap chain 競合:** 単一 swap chain の "1 Present per WM_PAINT" pattern がターミナル高頻度出力と競合し、frame drop が観測される場合 → Windows Terminal AtlasEngine 方式 (waitable swap chain + 専用 render thread) への昇格を検討
- **IME 抽象の破綻:** widget_id ベースの `DispatchOp` 拡張が実装中に複雑化し、当初想定した「TSF 移行時のコスト最小化」効果が失われる兆候が出た場合

なお「実装が面倒である」「コード量が多い」「テストが書きにくい」は再検討の理由にならない。それは §1-1 と §1-2 の構造的制約と釣り合う対価として受け入れた前提である。

---

## 参考

- 現行 IMM32 実装: `crates/noriba-gui/src/composition.rs`, `crates/noriba-gui/src/window.rs:811-919` (WM_IME_* handlers)
- 現行 SetTimer workaround: `crates/noriba-gui/src/window.rs:154-158` (WM_NORIBA_BLINK doc comment)
- 現行 WakeFn pattern: `crates/noriba-gui/src/app.rs:296-305`, `crates/noriba-gui/src/window.rs:151-158`
- 現行 DispatchOp: `crates/noriba-gui/src/window.rs:387-426`
- taffy: [github.com/DioxusLabs/taffy](https://github.com/DioxusLabs/taffy)
- Windows Terminal AtlasEngine: [github.com/microsoft/terminal](https://github.com/microsoft/terminal) (`src/renderer/atlas/`)
- IDCompositionDesktopDevice::CreateTargetForHwnd: [Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondesktopdevice-createtargetforhwnd)
- WinUI 3 ContentIsland: [Microsoft Learn](https://learn.microsoft.com/en-us/windows/apps/develop/composition/content-island)
