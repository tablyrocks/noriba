# noriba UI リセット設計 — Component-first アプローチ

**作成日:** 2026-09-11
**対象バージョン:** v0.3.0-rc.0 〜 v0.3.2
**Status:** Draft (洋一郎さんレビュー待ち)

**関連ドキュメント:**
- 継承する ADR: [ADR 0001](../../adr/0001-ui-framework-not-adopted.md) (単一 D2D + 自作ウィジェット層)
- 継承する ADR: [ADR 0002](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md) (MSRV 廃止 + edition 2024)
- 部分 supersede: [UI architecture decision v2](2026-09-11-noriba-ui-architecture-decision.md) — **§1-4 (アーキ判断) は維持、§5 (実装ステップ 12 個) は本 spec の Rollout で置き換え**
- Design mockup: `~/Desktop/noriba-stitch/` (`screen.png` / `DESIGN.md` / `code.html`)
- 上位 design doc: [2026-09-05-noriba-design.md](2026-09-05-noriba-design.md)

**由来:**
2026-09-11 洋一郎さんの意思決定 — 過去に議論されていた具体的 UI 機能 (タブ / ペイン分割 / ワークスペース / コマンドパレット / URL 検出等) は「間違った前提」の残滓であり、実際に作りたい UI に含まれない可能性が高い。Stitch モックアップから UI コンポーネントを discover し直し、そこから逆算でロードマップと実装を組み直す。

Brainstorming session (12 質問 + 6 セクション設計合意) を経て確定した内容を本 spec に統合。実装ストラテジーは **D. Component-first** (先に `noriba-gallery` bin で全ウィジェットを pixel-perfect に仕上げ、その後 app 本体を組み上げる)。

---

## 1. Discovery で確定した前提

### 1.1 スコープ

- **noriba は 1 画面完結** — 設定画面 / モーダル / コマンドパレット / 通知トースト / 右クリックメニューは無い
- 対象 UI コンポーネント数: **7 primitives + 13 composed widgets**
- **Light theme only** (dark は Backlog、ただし token 層は最初から dark 対応可能な構造にする)
- モックアップに含まれない機能は本リセットの scope 外 (v0.4.0+ で必要が生じた際に再度 brainstorming)

### 1.2 データモデル

- **Project = 名前のみ** の単純グループ (name: String の 1 フィールド)、完全永続化
- **Default Project** = 1 個常に存在、名前固定 (rename 不可)、delete 不可、位置は並び替え可
- **TerminalSpec = (shell, name, cwd_option)** — shell は作成時 fix、name は OSC 0/2 で auto-update、cwd は OSC 7 (別 spike で決定) で auto-update

### 1.3 相互作用

- **Sidebar / Preview / Main の 3 view で単一 active_terminal state を共有** (3-way sync、どこクリックでも 3 者連動)
- **Terminal 作成 = Project header の 3 shell 別ボタン** (`[+ PS5] [+ PS7] [+ WSL]`)、default 属性で即作成 (dialog なし)
- **Terminal 削除 = 即刻** (確認 dialog なし)、active は右隣→左隣に移譲、両側なければ empty state
- **Project reorder = MRU** (project header クリック → sidebar 先頭に prepend)、**Terminal reorder = 作成順固定** (並び替え手段なし)
- **ドラッグ&ドロップなし** (drag ghost widget 不要)

### 1.4 レイアウト

- 3 zone: **Sidebar / Splitter / RightSide** (RightSide = ProjectHeader + PreviewCarousel + MainTerminal の縦 3 段)
- **Sidebar 幅は Splitter で drag 可能**、min 200px / max 500px (persist 対象)
- **Preview は本物のミニチュアを並べる水平カルーセル**、`<` `>` ボタンで scroll (詳細は §4.3。当初は N=5 固定 fit だったが §4.3 の改訂で撤回された)
- **空状態** (project 内 terminal 0 個) = 右側完全ブランク (Mint canvas bg のみ)

### 1.5 ビジュアル言語

- **Mint & Sky Studio palette** (light chrome + obsidian terminal core)
- **Pill philosophy** (button = `rounded-full`、card = 20px 角丸)
- Font: **Plus Jakarta Sans (UI) + JetBrains Mono (terminal / label)**
- Elevation: Level 1 (soft teal shadow) + Level 2 (raised) + TerminalGlow (cyan ambient)

---

## 2. Workspace 構造の変更

現行 5 crate に **1 個追加**:

```
noriba-gui       (bin: noriba, 本体 app)
noriba-gallery   (bin: noriba-gallery, ⭐ 新規 — Widget 開発サンドボックス)
noriba-render    (Direct2D パイプライン)
noriba-terminal  (grid + parser, OS 非依存)
noriba-pty       (ConPTY wrapper)
noriba-input     (キー encoding, OS 非依存)
```

**noriba-gallery** は `noriba-render` + `noriba-terminal` に依存し、`noriba-gui` と同じ D2D パイプラインを使う。全ウィジェットを縦にスクロール可能なキャンバスに並べるだけの bin。**実開発中は `cargo run -p noriba-gallery` を叩いて widget を polish、本体 app には触らない**。

依存関係の invariant (現行維持):
- `noriba-terminal` / `noriba-input` は OS 非依存 (`windows` crate 依存なし)
- `noriba-gallery` は Windows-only (`#[cfg(target_os = "windows")]`)

---

## 3. Widget カタログ

構造は **2 層**: primitive を固めて、それらを組み合わせて composed widget を作る。

### 3.1 Primitives (7 種類、P1 で実装)

| # | Primitive | 責務 |
|---|---|---|
| 1 | `Text` | Plus Jakarta Sans / JetBrains Mono の文字描画 (size / weight / color / letter-spacing) |
| 2 | `RoundedRect` | 塗りつぶし/線 rounded rectangle。全ての card / pill / button の基盤 |
| 3 | `Icon` | Material Symbols グリフ描画 (mockup 採用のアイコン系)。size / color |
| 4 | `ElevationShadow` | Level 1 / Level 2 を pre-baked bitmap で描画 (毎フレーム D2D Gaussian blur は cost 過大) |
| 5 | `FocusRing` | 1.5px teal border + 4px 拡散 halo (`rgba(153,246,228,0.45)`) |
| 6 | `InteractionState` (enum) | `Idle / Hover / Pressed / Focused / Disabled / Active` の状態機械 |
| 7 | `HitTest` (trait / helper) | rounded rect / pill 形状のマウス衝突判定 (角丸内部/外部の正確判定) |

### 3.2 Composed Widgets — 全 13 種類 (#9 は P2.5 で実装)

Primitive を組み合わせて作る具体的な UI 部品。**dep 順** に (build order 兼):

| # | Widget | 主な構成 |
|---|---|---|
| 1 | `PillButton` | `RoundedRect(full)` + `Text` + `InteractionState` |
| 2 | `IconButton` | `RoundedRect` + `Icon` + `InteractionState`。バリアント: `+` / `✎` / `🗑` / `✕` / `<` / `>` / chevron |
| 3 | `Badge` | `RoundedRect(full)` + `Text` (プロジェクトの terminal count 表示用) |
| 4 | `SidebarHeader` | `Text("PROJECTS")` + `IconButton(+)` (`+ New Project`) |
| 5 | `TerminalListItem` | `Text` + `RoundedRect` (active 時 sky bg + border)、click hit test |
| 6 | `ProjectNode` | `Icon(chevron)` + `Text` + `Badge` + `IconButton(🗑, hover-only)` + 展開/折り畳み state |
| 7 | `Sidebar` | 縦分割: `SidebarHeader` + Scrollable `[ProjectNode { TerminalListItem[] }]` リスト、白 bg + teal border + Level 1 shadow |
| 8 | `ProjectHeader` | `Text(project name)` + `IconButton(✎)` + `IconButton(🗑)` (Default project 時は非表示) + spacer + `IconButton×3` (`[+ PS5] [+ PS7] [+ WSL]`) |
| 9 | `ScaledTerminalRenderer` | **P2.5 で実装済み** — `Renderer` からフレーム所有 (`begin_draw`/`present`) を分離し、借りたコンテキストに描ける形にしたことで入れ子が可能になった。詳細は [レンダー層準備設計 §7](2026-09-12-noriba-render-layer-prep-design.md) |
| 10 | `PreviewCard` | 暗色 `RoundedRect` + `Text(session name, tiny)` + `IconButton(✕)` + `TerminalBackdrop` + Active 時に下端 gradient bar (teal→sky→mint) + Level 1 shadow |
| 11 | `PreviewCarousel` | `IconButton(<)` + 横スクロール可能な `PreviewCard[]` + `IconButton(>)` + translateX アニメ |
| 12 | `MainTerminalContainer` | 暗色 `RoundedRect(1.25rem)` + header pill (`Text(name)`) + `IconButton(✕)` + 既存 `Renderer::draw_grid` (フル解像度) + Level 2 shadow + cyan glow |
| 13 | `Splitter` | 縦棒 hit region + drag state machine + col-resize カーソル変更 |

### 3.3 Gallery bin (`noriba-gallery`) の構成

`cargo run -p noriba-gallery` を叩くと単一ウィンドウが開き、以下がスクロール可能なキャンバスに縦に並ぶ:

```
─── Primitives ───
  Text (色/サイズ/フォント各バリアント)
  RoundedRect (radius バリアント)
  Icon (Material Symbols サンプル)
  ElevationShadow (Level 1 / 2 の box に white card 乗せた見本)
  FocusRing (button に付いた状態見本)

─── Widgets: buttons & badges ───
  PillButton (各サイズ + 全 InteractionState 遷移)
  IconButton (全アイコン variants × 全 states)
  Badge (count 1 / 10 / 999)

─── Widgets: sidebar ───
  SidebarHeader
  TerminalListItem (idle / hover / active / active+hover)
  ProjectNode (collapsed / expanded / hover / Default project variant)
  Sidebar (完成品を実寸で表示)

─── Widgets: right side ───
  ProjectHeader
  PreviewCard (idle / active / hover)
  PreviewCarousel (5 cards)
  MainTerminalContainer
  Splitter (idle / hover / active drag)
```

各セクションの下に captions で「モックアップのどの部分に対応するか」を明記し、pixel 比較しやすくする。

---

## 4. Layout + 描画パイプライン

### 4.1 Taffy layout tree

Flexbox で 3 column の root、preview strip は水平カルーセル:

```
Root  (flex row, viewport-wide)
├── Sidebar  (fixed w = sidebar_width, splitter で調整)
│   ├── SidebarHeader     (fixed h)
│   └── ProjectListScroll (flex-grow 1, overflow-y)
│       └── ProjectNode × N
│           ├── ProjectRow            (fixed h)
│           └── [if expanded]
│               └── TerminalListItem × M
├── Splitter (fixed w = 6px, drag handle)
└── RightSide  (flex column, flex-grow 1)
    ├── ProjectHeaderBar  (fixed h, ~50px)
    ├── PreviewCarousel   (fixed h, ~140px)
    │   ├── IconButton(<)         (fixed w = 28px)
    │   ├── CarouselViewport      (flex-grow 1, overflow-x hidden)
    │   │   └── CarouselTrack     (translateX(-offset))
    │   │       └── PreviewCard × N (fixed w × h)
    │   └── IconButton(>)         (fixed w = 28px)
    └── MainTerminalContainer (flex-grow 1)
        ├── MainTerminalHeader (fixed h)
        └── FullTerminalRenderer (flex-grow 1)
```

- Sidebar 幅は splitter state (`sidebar_width: f32`) を毎フレーム taffy node に注入
- `ProjectListScroll` は overflow-y scrollable (自作スクロールバー widget、必要ならこの spec に追加)
- `CarouselTrack` は translateX 位置を app 状態から読む (`preview_scroll_offset: f32`)

### 4.2 WM_PAINT 描画パイプライン (1 フレーム 1 Present)

spec v2 §5 Step 1 の「WM_PAINT 一本化」を前提。P0 で先に入れる。

```
WM_PAINT 到達
  │
  ├─→ 1. Pump all sessions (PoC-D 継承)
  │     └─ 全 session の PTY からの新 bytes を Terminal::feed
  │
  ├─→ 2. BeginDraw (Direct2D)
  │
  ├─→ 3. Layout pass (taffy)
  │     └─ AppState → widget_spec tree を build
  │     └─ taffy.compute_layout(root, viewport_size) で全矩形確定
  │
  ├─→ 4. Paint pass (widget tree walk, taffy 順)
  │     ├─ Sidebar 描画
  │     ├─ Splitter 描画
  │     ├─ ProjectHeader 描画
  │     ├─ PreviewCarousel 描画
  │     │   └─ PreviewCard × N
  │     │       └─ TerminalBackdrop
  │     │           ├─ PushTransform (scale × 現在の transform)
  │     │           ├─ 既存 Renderer::draw_grid(&session.terminal, ...)
  │     │           └─ PopTransform
  │     └─ MainTerminalContainer 描画
  │         └─ FullTerminalRenderer (既存 Renderer::draw_grid、フル解像度)
  │
  ├─→ 5. Overlay pass
  │     └─ IME candidate window 位置調整 (現行 IMM32 実装を DispatchOp 経由で active_terminal に routing)
  │
  ├─→ 6. EndDraw + Present
  │
  └─→ 7. Hit test map 更新 (次フレームのマウス event のため)
```

**Wake sources (WM_PAINT を trigger するもの):**

- PTY reader thread → `PostMessage(hwnd, WM_NORIBA_WAKE)` → `InvalidateRect` (現行維持)
- Cursor blink → 専用スレッド → `PostMessage(WM_NORIBA_BLINK)` → `InvalidateRect` (現行維持)
- **アニメ tick (新規)** → 専用スレッド → `PostMessage(WM_NORIBA_ANIM_TICK)` → `InvalidateRect` (spec v2 §3-2 の PostMessage 迂回 pattern)
- Mouse move / click / key → 通常の WM_* → `InvalidateRect`
- Splitter drag → mouse move → sidebar_width 更新 → `InvalidateRect`

### 4.3 Preview Carousel メカニクス

**カード寸法は「本物のミニチュア」として `MainTerminalContainer` に追随する。**
可視枚数 N は結果であって入力ではない。

```
CarouselViewport 幅 W (splitter 位置で決まる)
  ├─ IconButton(<)  幅 28px
  ├─ CarouselViewport (visible area)  幅 W - 56 - 8 (gap)
  └─ IconButton(>)  幅 28px

card_height   = 112 DIP (固定、mockup 準拠)
card_width    = main.width × (card_height − card_header) / (main.height − main_header)
                (body 同士のアスペクト比一致。chrome は含めない)

visible_count = floor((viewport_width + gap) / (card_width + gap))
translateX    = -leftmost_index × (card_width + gap)
```

**式の意図:**
- **プレビューは本物のミニチュア。** 本物 (`MainTerminalContainer`) の body アスペクト比と
  カードの body アスペクト比を一致させる。ウィンドウ変更で本物が横長になればカードも横長
  に、縦長になればカードも縦長に、比率が保たれる。
- **可視枚数は動的。** spec 初版の「常に N=5 fit」は撤回された。同時に見える枚数は
  card_width と viewport_width の比から自然に決まり、余りは右に空白、足りない分は
  スクロールで補う。

**⚠️ P2.5 の 0.50x 判定との関係 (2026-09-14 の意図的トレードオフ):**
widget #9 の P2.5 実測 (2026-09-12) は「縮小率 ≥ 0.50 で判読可能」と結論した。上の式は
今の `card_height=112` と典型的な `main.height` (300〜900 DIP) の組み合わせで
約 **0.30× を返す** — その閾値を下回る。三律背反 (aspect 一致 / 0.50x / カード小型) の
うち「0.50x 判読性」を撤回したのが本改訂 (fix/preview-carousel-aspect-ratio) である。

  - 撤回の理由: 「aspect 一致で本物のミニチュアに見える」ことは**認識** (identify what
    process is running) には十分で、プレビューは**読む**ためではなく**識別**するために
    ある、という洋一郎さん判断。文字を追う必要が生じたら active promote してメイン化。
  - widget #9 の P2.5 判定 (`docs/manual-qa-v0.3.0-rc.3.md` §7) は**そのまま有効**。
    scaled_terminal_renderer 単体の可読性の測定として保存する。撤回したのは
    「その 0.50 制約を PreviewCarousel の card_width に適用する」判断のみ。
  - P3 で実画面を見て「やっぱり識別も難しい」と判定された場合は、card_height を
    大きくする / カルーセルを可変高さにする / ホバーで拡大する等の追加検討に入る。

**スクロール発動条件:**
- Session 数 ≤ `visible_count` → `<` `>` **無効化** (disabled visual + click ignore)
- Session 数 > `visible_count` → `>` クリックで translateX を 1 card 分右に (index++)
- Session 数 > `visible_count` → `<` クリックで 1 card 分左に (index--)
- キーボード shortcut は Phase 5 で決める

**Active preview の視野内 auto-scroll:**
- Sidebar / preview で active を変更した時、その preview が視野外なら auto-scroll して視野内に

**改訂履歴:**
- 初版: 「常に N=5 fit」の水平カルーセル、`card_width = (visible_area - (N-1)×gap) / N`。
- 2026-09-14 (fix/preview-carousel-aspect-ratio): 「本物のアスペクト比一致」に書き換え。
  一時的に「0.50x 下限」も併記していたが、上のトレードオフに基づき同日中に撤回。

### 4.4 Splitter drag 挙動

- Splitter 上で `MouseDown` → `dragging = true`, `drag_start_x = mouse_x`, `drag_start_width = sidebar_width`
- `MouseMove` (dragging 中) → `sidebar_width = clamp(drag_start_width + (mouse_x - drag_start_x), min=200, max=500)` → `InvalidateRect`
- `MouseUp` → `dragging = false`, sidebar_width を app state に確定 (persist は Phase 4)
- Hover 中は col-resize カーソル (`SetCursor(IDC_SIZEWE)`)

**Min/Max 値:**
- Min: 200px (`SidebarHeader` の "PROJECTS" テキスト + `+` ボタンが読めるギリギリ)
- Max: 500px (画面の半分に届く前で止める、TUI 用ペイン領域を確保)

**Initial value:** 288px (mockup の `w-72` に一致)

### 4.5 アニメーション tick thread

Active preview の gradient bar 出現アニメ、hover fade、splitter drag 中の連続再描画等に必要:

```rust
// アニメ start 時
tick_thread.wake();  // 条件変数で sleep から復帰

// tick_thread body
loop {
    sleep(16ms);        // 60fps target
    if animations.is_empty() { wait_on_condvar(); continue; }
    PostMessageW(hwnd, WM_NORIBA_ANIM_TICK, 0, 0);
}

// wnd_proc
WM_NORIBA_ANIM_TICK => {
    self.animations.tick();
    InvalidateRect(hwnd, None, false);
}
```

- 全アニメ終了で thread は condvar で sleep (バッテリー節約)
- 新規アニメ開始で wake → 16ms tick 再開

---

## 5. State Model + Interaction

### 5.1 データ型 (3 層分離)

```rust
// ─── 永続層 (Phase 4 で TOML serialize) ───

struct Project {
    id: ProjectId,               // stable ID (uuid v4)
    name: String,                // Default project は fixed value
    is_default: bool,            // Default 判定 (rename/delete 無効化)
    terminals: Vec<TerminalSpec>, // 作成順固定
}

struct TerminalSpec {
    id: TerminalId,              // stable ID (uuid v4)
    shell: ShellChoice,          // PS5 | PS7 | Wsl { distro }
    name: String,                // OSC 0/2 で auto-update される dynamic 値
    cwd: Option<PathBuf>,        // OSC 7 (別 spike) で auto-update、None = 未検出
}

// ─── ランタイム層 (メモリのみ) ───

struct Session {
    terminal_id: TerminalId,                   // TerminalSpec への link
    pty: Box<dyn Pty>,                         // ConPTY handle (現行)
    terminal_state: noriba_terminal::Terminal, // grid + parser + scrollback (現行)
    reader_thread: JoinHandle<()>,             // 背景 PTY reader
}

// ─── App 状態 (top level) ───

struct AppState {
    // Persistent 相当 (Phase 4 で TOML)
    projects: Vec<Project>,                // 先頭 = MRU
    active_project: Option<ProjectId>,
    active_terminal: Option<TerminalId>,
    sidebar_width: f32,                    // splitter 位置

    // Runtime only
    sessions: HashMap<TerminalId, Session>,

    // UI state (memory)
    preview_scroll_offset: usize,          // carousel 左端 index
    expanded_projects: HashSet<ProjectId>, // Sidebar で展開中の project
    hover_widget: Option<WidgetId>,
    focused_widget: WidgetId,              // 通常は WidgetId::MainTerminal 固定
    animations: AnimationState,

    // Hit test (毎フレーム再構築)
    hit_test_map: HitTestMap,              // (rect, WidgetId) の Z-order 付き list

    // Splitter drag
    splitter_drag: Option<SplitterDragState>,
}
```

**Naming の判断根拠:**
- `TerminalSpec` — design doc §7.1 の `SessionSpec` パターン踏襲。`Terminal` は `noriba_terminal::Terminal` (grid state) と衝突するので回避
- `Session` — PoC-D で既に導入済みの concept を延長

### 5.2 単一 active state による 3-way 同期

**Invariant:** `active_project` と `active_terminal` は常に整合。

```rust
fn set_active_terminal(&mut self, tid: TerminalId) {
    // 1. どのプロジェクトの子か特定
    let pid = self.find_project_of(tid);
    self.active_project = Some(pid);
    self.active_terminal = Some(tid);

    // 2. プロジェクトを MRU で sidebar 先頭へ
    self.move_project_to_front(pid);

    // 3. Preview strip が視野外なら auto-scroll
    self.ensure_preview_visible(tid);

    // 4. 次フレームで描画反映 (Sidebar 強調 / Preview gradient / Main 描画差し替え)
    self.invalidate();
}
```

Sidebar / Preview / Main で同じ関数を呼ぶだけ → **視覚同期は render 側が読むので自動で 3-way 同期**。

### 5.3 Mouse event routing

```
WM_LBUTTONDOWN(x, y)
  │
  └─→ App::on_mouse_click(x, y)
        │
        ├─→ hit_test_map.query(x, y) → WidgetId
        │
        └─→ match widget_id {
              SidebarProject(pid) => toggle_expand(pid) + set_active_project(pid),
              TerminalListItem(tid) => set_active_terminal(tid),
              PreviewCard(tid) => set_active_terminal(tid),
              MainTerminalCanvas => forward_mouse_to_terminal(x, y),  // 選択・スクロール等
              Splitter => start_splitter_drag(x),
              IconButton(kind, target) => execute_action(kind, target),
              // ...
            }
```

**IconButton の kind × target 展開:**
- `NewProject` → 新規 Project 作成 (Phase 5 で inline edit UI)
- `NewTerminal { shell }` → 3 種 shell のいずれか、active_project 内に追加
- `EditProject(pid)` → rename inline edit 開始 (Phase 5)
- `DeleteProject(pid)` → 削除 (Default project 以外)
- `CloseTerminal(tid)` → kill session + spec 削除 + 隣接に active 移譲
- `CarouselPrev` / `CarouselNext` → preview_scroll_offset を ±1

### 5.4 IME Routing (spec v2 §3-5 reuse)

現行 IMM32 実装 (`composition.rs` + `window.rs`) をそのまま流用。

- `wnd_proc` の `WM_IME_COMPOSITION` → `DispatchOp::WidgetImeComposition { text, attrs, cursor_wchar }` を発行
- App は `self.focused_widget` を見て routing
- **本 UI では `focused_widget` は常に `WidgetId::MainTerminal` 固定** (Sidebar の filter search bar が cut されたので、他の text 入力 widget がない)
- → 既存 `Terminal::feed` に text を直接 forward、cursor 位置は既存 `IMR_QUERYCHARPOSITION` パスで維持

**将来 (Phase 5+)** で Project 追加/rename 用の inline edit UI を作る時、そこに `focused_widget` を切り替える設計にする。今は不要。

### 5.5 Terminal ライフサイクル

```rust
fn close_terminal(&mut self, tid: TerminalId) {
    // 1. Session を kill (PTY drop + reader thread join)
    self.sessions.remove(&tid);

    // 2. Spec を Project の terminals から削除
    let pid = self.find_project_of(tid);
    let idx = self.projects[pid].terminals.iter().position(|t| t.id == tid).unwrap();
    self.projects[pid].terminals.remove(idx);

    // 3. Active 移譲: 右隣 → なければ左隣 → なければ None (empty state)
    if self.active_terminal == Some(tid) {
        let terms = &self.projects[pid].terminals;
        let next = terms.get(idx).or_else(|| terms.get(idx.saturating_sub(1)));
        self.active_terminal = next.map(|t| t.id);
    }

    self.invalidate();
}
```

Shell 自然終了 (Ctrl+D / exit) 時も同じ関数を reader thread 経由で呼び出す (PTY EOF 検出 → `PostMessage(WM_NORIBA_TERMINAL_EXITED, terminal_id)`)。

### 5.6 Name / cwd 自動追随

現行 `Terminal::title()` API を使って毎フレーム観測:

```rust
// render pass の直前
for (tid, session) in &self.sessions {
    let latest_title = session.terminal_state.title();
    let spec = self.find_spec_mut(*tid);
    if latest_title != spec.name.as_str() && !latest_title.is_empty() {
        spec.name = latest_title.to_string();
        self.mark_dirty_for_save();  // Phase 4 の debounce save 用
    }
}
```

**cwd も同じパターン** (Phase 5 で OSC 7 検出手段が決まってから、`Terminal::cwd()` 相当の getter を追加、上と同じループで観測)。

### 5.7 アニメーション state

```rust
struct AnimationState {
    hovers: HashMap<WidgetId, HoverAnim>,
    gradient_bars: HashMap<TerminalId, GradientBarAnim>, // active preview
    // ... 少数、必要に応じて追加
}
```

- 開始: `animations.start_hover(widget_id)` → tick_thread wake
- 進行: 各フレーム `tick(elapsed_ms)` で interpolate、完了で自動除去
- 全消化で tick_thread 自動 sleep (condvar 待ち)

---

## 6. Design Language (Mint & Sky Studio)

DESIGN.md の宣言を noriba 実装形式のトークンに落とす。全 widget がこれを参照。

### 6.1 Color Tokens

```rust
struct Palette {
    // ─── Canvas & Surface (light chrome) ───
    canvas_bg: Rgb,              // #F4FAF8  ミント風味の base
    canvas_sky_tint: Rgb,        // #F0F9FF  sidebar/inspector 用の淡いスカイ
    surface_card: Rgb,           // #FFFFFF  白カード
    surface_mint_subtle: Rgb,    // #E6F7F3  控えめミント
    surface_sky_subtle: Rgb,     // #E0F2FE  控えめスカイ (active terminal list item bg)

    // ─── Brand chromatic ───
    primary_teal: Rgb,           // #0D9488  active states / 主 CTA / focus ring
    primary_teal_soft: Rgb,      // #99F6E4  hover fill / chip
    secondary_sky: Rgb,          // #0284C7  breadcrumb / info
    secondary_sky_soft: Rgb,     // #BAE6FD  active list item border
    tertiary_mint: Rgb,          // #059669  success / git commit
    tertiary_mint_soft: Rgb,     // #A7F3D0

    // ─── Text ───
    on_surface: Rgb,             // #0A1E22  primary text
    on_surface_variant: Rgb,     // #3D4947  secondary text
    on_teal: Rgb,                // #005049  active list item text
    outline: Rgb,                // #6D7A77  border 弱
    outline_variant: Rgb,        // #BCC9C6  border 強

    // ─── Terminal core (dark) ───
    terminal_bg: Rgb,            // #0B0F17  obsidian
    terminal_header: Rgb,        // #111827
    terminal_border: Rgb,        // #1E293B

    // ─── Syntax (dark bg 上のパステル) ───
    syntax_cyan: Rgb,            // #67E8F9
    syntax_mint: Rgb,            // #6EE7B7
    syntax_sky: Rgb,             // #7DD3FC
    syntax_amber: Rgb,           // #FCD34D
    syntax_rose: Rgb,            // #FDA4AF

    // ─── Error ───
    error: Rgb,                  // #BA1A1A
    error_container: Rgb,        // #FFDAD6
}

impl Palette {
    fn mint_and_sky_studio_light() -> Self { /* 上記固定 */ }
    // 将来 dark_mode 追加時: Palette::mint_and_sky_studio_dark()
}
```

**将来 dark theme に備える構造:**
- 全ての widget は `&Palette` を引数で受け取り、tokens を参照
- ハードコードされた色は 1 箇所も存在しない (P1 gallery で厳密に enforce)

### 6.2 Typography

```rust
enum TextStyle {
    HeadlineMd,   // Plus Jakarta Sans, 22px, 600 weight, -0.01em letter, 28px line
    HeadlineSm,   // Plus Jakarta Sans, 18px, 600 weight, 24px line
    BodyMd,       // Plus Jakarta Sans, 14px, 400 weight, 20px line — メインテキスト
    BodySm,       // Plus Jakarta Sans, 12px, 400 weight, 18px line
    LabelLg,      // JetBrains Mono, 13px, 600 weight, 0.02em letter, 18px line — session name
    LabelMd,      // JetBrains Mono, 12px, 500 weight, 0.01em letter, 16px line — badge / status
    LabelSm,      // JetBrains Mono, 11px, 500 weight, 14px line
    CodeBody,     // JetBrains Mono, 13px, 400 weight, 22px line — terminal 内部 (現行フォント設定と互換)
}
```

**マッピング:**
- Sidebar "PROJECTS" ヘッダー → `LabelMd` (uppercase + tracking-wider を CSS 相当で追加)
- Project 名 → `HeadlineSm` (font-bold)
- Terminal name (list item / preview card / main header pill) → `LabelLg`
- Count badge → `LabelSm` (font-bold)
- Terminal 内部 → `CodeBody` (既存 renderer の DirectWrite 設定を継承)

### 6.3 Corner Radius (Pill Philosophy)

```rust
enum Radius {
    Sm,         // 1.0rem (16px)  — 小さめカード (badge の container 等)
    Default,    // 1.25rem (20px) — 標準カード (Sidebar container / Terminal 窓外周)
    Md,         // 1.5rem (24px)  — 中カード
    Lg,         // 1.75rem (28px) — 大パネル
    Full,       // 9999px         — pill (buttons / chip / status indicator)
}
```

**マッピング:**
- 全 `IconButton` / `PillButton` → `Radius::Full`
- `Sidebar` container → `Radius::Default` (20px)
- `PreviewCard` → `Radius::Default` (20px)
- `MainTerminalContainer` → `Radius::Default` (20px、DESIGN.md §Terminal Shell Windows で明示 1.25rem)
- `Badge` → `Radius::Full` (小さい pill)
- `Splitter` → 角丸なし (視覚的な握り目印だけ小さい dot 3 個で示す)

### 6.4 Elevation Shadow

```rust
enum Elevation {
    Level0, // なし (canvas)
    Level1, // 標準カード用: 0 4px 20px -2px rgba(13,148,136,0.05) + 0 2px 6px -1px rgba(2,132,199,0.04)
    Level2, // 浮くコントロール用: 0 12px 32px -4px rgba(13,148,136,0.08) + 0 4px 12px -2px rgba(2,132,199,0.06)
    TerminalGlow, // Terminal 窓用: 1px border #1E293B + 0 8px 30px rgba(13,148,136,0.14) (cyan glow)
}
```

**実装ノート:**
- Level 1 / Level 2 は **pre-baked 9-slice bitmap** で描く (毎フレーム D2D Gaussian blur は cost 過大、spec v2 §3-7 記述通り)
- TerminalGlow は border stroke + ambient tint、静的なので keyed brush で cache

### 6.5 Interaction State Overlays

| State | 適用 | 色変化 |
|---|---|---|
| Idle | デフォルト | tokens そのまま |
| Hover | mouse over | `surface_mint_subtle` overlay (α 0.4-0.6) + 100ms ease-in fade |
| Pressed | mouse down | overlay α 0.8 + scale 0.98 |
| Focused | keyboard focus | `FocusRing` primitive を上に重ねる |
| Active | active_terminal / active_project 等の "選択中" | list item bg = `surface_sky_subtle` + border = `secondary_sky_soft` + text = `on_teal` |
| Disabled | Default project の 🗑 / edit | opacity 0.4 + click 無効化 |

### 6.6 Syntax Highlighting (Terminal 内)

現行 `noriba-render` の DirectWrite pipeline を延長 (変更なし)。terminal_bg を `#0B0F17` に固定するのは MVP でハードコード可 (テーマ切替が来る前提の設計は Phase 5 で入れる)。

### 6.7 Gallery visual invariants (P1 完了時に洋一郎さんに承認してもらう項目)

- [ ] 全 button が pill 形状 (角丸 `rounded-full`)
- [ ] 全 card / panel の角丸が 20px (`Radius::Default`)
- [ ] canvas bg が `#F4FAF8` (ミント風味)
- [ ] Level 1 shadow が teal ambient (青くない、緑寄り)
- [ ] Terminal 内部の暗色 bg が `#0B0F17` (完全な黒ではない、微かに navy)
- [ ] Hover fade が 100ms ease-in (急でも遅くもない)
- [ ] Focused ring が teal 主体 (青単色ではない)
- [ ] JetBrains Mono の x-height が読みやすい (session name)

---

## 7. Rollout 計画

### 7.1 Phase タイムライン

| Phase | 対象 | Branch | Deliverable | Acceptance | Version |
|---|---|---|---|---|---|
| **P0** | 土台整備 (spec v2 §5 Step 1〜5) | `feature/ui-reset-p0-foundation` | WM_PAINT 一本化 / アニメ tick thread / panic hook / DispatchOp 拡張 / taffy retained substrate | 現行 UI が引き続き動作、IME regression なし、全 test 緑 | v0.3.0-rc.0 |
| **P1** | Gallery + Primitives | `feature/ui-reset-p1-primitives` | `noriba-gallery` bin 新設、7 primitives 実装、Palette / Typography / Radius / Elevation の token 層 | Gallery で全 primitive がモックアップ tone にマッチと洋一郎さん承認 | v0.3.0-rc.1 |
| **P2** | Composed Widgets | `feature/ui-reset-p2-widgets` | 13 composed widgets 実装、gallery で 1 個ずつ検証 | 全 widget が gallery で pixel-perfect マッチと洋一郎さん承認 | v0.3.0-rc.2 |
| **P2.5** | レンダー層の準備 | `feature/ui-reset-p2.5-render-prep` | フレーム所有分離 / DIP モデル / `dpi_scale` 引数削除 / widget #9 | 本体の描画が 100% DPI で同一、150% で本体も gallery も正しいサイズ | v0.3.0-rc.3 |
| **P3** | App 合成 | `feature/ui-reset-p3-composition` | `noriba-gui` の全書き換え、mockup と同じ画面が動く、in-memory only | 実 app とモックアップの並置比較で一致、基本操作 (Terminal CRUD / Preview promote / Splitter drag / 3-way active sync) が動く | **v0.3.0** 🎉 |
| **P4** | Persist | `feature/ui-reset-p4-persist` | TOML schema (`%APPDATA%\noriba\workspace.toml`)、debounced save、restore | 再起動で Project + TerminalSpec (shell + name + last-known cwd) が復元 | v0.3.1 |
| **P5** | Dynamic sync + Polish | `feature/ui-reset-p5-dynamic` | cwd 追随 (別 spike 後)、~~Project 追加/rename/delete UI、キーボードショートカット~~ **実際は cwd tracking のみで着地** (Project CRUD → v0.3.3、shortcuts → v0.3.4、[roadmap-v2 §3](../specs/2026-09-16-noriba-roadmap-v2.md) 参照) | 全機能 QA 緑、モックアップ + backend 完全対応 | v0.3.2 |

**実装状況:**

| Phase | 状態 | 手動 QA |
|---|---|---|
| P0 | 完了 | [`docs/manual-qa-v0.3.0-rc.0.md`](../../manual-qa-v0.3.0-rc.0.md) |
| P1 | 完了 | [`docs/manual-qa-v0.3.0-rc.1.md`](../../manual-qa-v0.3.0-rc.1.md) |
| P2 | 完了 (2026-09-12) | [`docs/manual-qa-v0.3.0-rc.2.md`](../../manual-qa-v0.3.0-rc.2.md) |
| P2.5 | 完了 (2026-09-12) | [`docs/manual-qa-v0.3.0-rc.3.md`](../../manual-qa-v0.3.0-rc.3.md) |
| P3 | **完了 (2026-09-15)** — v0.3.0 tag | [`docs/manual-qa-v0.3.0.md`](../../manual-qa-v0.3.0.md) (全 12 セクション green) |
| P4 | **完了 (2026-09-15)** — v0.3.1 tag | [`docs/manual-qa-v0.3.1.md`](../../manual-qa-v0.3.1.md) (§6, §9 skipped: env limits) |
| P5 | **完了 (2026-09-16)** — v0.3.2 tag | [`docs/manual-qa-v0.3.2.md`](../../manual-qa-v0.3.2.md) (Persist §6/§9 still skipped: env limits) |

**マイグレーション戦略:**
- **P0〜P2 は main の現行 UI に影響ゼロ** (追加のみ、既存構造そのまま) — この間 daily use OK
- **P3 で big-bang merge** (現行 UI 破棄 + 新 UI 全面移行)。ここが唯一の「後戻り不可」ライン
- P3 merge 前は各 branch で単独 QA、merge 後は普段使いで検証

**Tag 慣習 (2026-09-14 に確定):**
上の "Version" 列には 2 種類の値が混ざっている。**このプロジェクトは実リリースのみに
git tag を打ち、内部 RC は tag しない**という慣習が確立された。

- `v0.3.0-rc.N` (P0〜P2.5 行) は**内部フェーズラベル**である。git tag ではなく、
  QA doc のファイル名 (`docs/manual-qa-v0.3.0-rc.N.md`) と本 spec の実装状況表に
  のみ現れる。
- `v0.3.0` / `v0.3.1` / `v0.3.2` (P3〜P5 行) は**実リリース**であり、それぞれの
  Phase 完了時に annotated git tag を打つ。

P0〜P2.5 の一連の成果は、2026-09-14 に **`v0.2.2`** としてまとめて tag された
(P2.5 完了 + `fix/idle-cpu-validate-rect` [WM_PAINT ビジーループ] +
`fix/preview-carousel-aspect-ratio` [§4.3 改訂] +
`fix/card-bottom-corners` [rc.2 見逃し] の 3 前準備込み)。shipping UI は v0.2.1
と同一のまま基盤だけ更新した「same visible product, much better foundation」
リリースとして扱う。`git show v0.2.2` に全成果の索引が入っている。

### 7.2 Docs 成果物

| Doc | 場所 | 状態 |
|---|---|---|
| **本 spec** | `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` | 新規 |
| Phase 別 plan | `docs/superpowers/plans/YYYY-MM-DD-noriba-ui-reset-p<N>.md` × 6 | 各 Phase 着手時に別途執筆 (writing-plans skill 経由) |
| ADR 0001 (UI framework not adopted) | `docs/adr/0001-*.md` | **既存維持** |
| ADR 0002 (MSRV migration) | `docs/adr/0002-*.md` | **既存維持** |
| Spec v2 UI architecture | `docs/superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md` | **§1-4 (アーキ判断) 維持、§5 (実装計画) は本 spec で supersede** |
| Design doc §11 roadmap | `docs/superpowers/specs/2026-09-05-noriba-design.md` | v0.3.0+ 行を本 rollout 計画に書き換え |

---

## 8. Open Items (別 spike / 判断保留)

Phase 実施時に個別に片付ける項目:

| # | 項目 | 影響 Phase | 決着方式 |
|---|---|---|---|
| 1 | ~~**cwd 検出手段** (OSC 7 profile inject vs 独自 hook vs タイトル parse)~~ **解決済み (2026-09-15, [`docs/superpowers/spikes/2026-09-15-cwd-detection.md`](../spikes/2026-09-15-cwd-detection.md))** — OSC 7 injection を採用。PowerShell (`function prompt` override) / cmd.exe (`prompt $E]7;...`) / WSL bash (`PROMPT_COMMAND`) / WSL zsh (`precmd_functions`) の 4 パターンで実測 OK。fish は v0.4.0 送り。P5 plan の Shell Integration タスクで実装 | — | — |
| 2 | **キーボードショートカット inventory** (最小限 vs 豪華) | ~~P5~~ → **v0.3.4** | P5 で明示的 non-goal 化 (P5 plan §1308)、v0.3.4 で実装 ([roadmap-v2 §3.2](2026-09-16-noriba-roadmap-v2.md) 参照) |
| 3 | ~~**Splitter min/max/persist の細部** (min 200px でいい？ initial 288px で妥当？)~~ **解決済み (2026-09-15, P3)** — min 200 / max 500 DIP で clamp、initial 288 DIP、persist は P4 (v0.3.1) 送り。`AppState::SIDEBAR_MIN_PX` / `SIDEBAR_MAX_PX` / `sidebar_width` 参照 | — | — |
| 4 | ~~**Preview strip の N=5 固定を可変にする？**~~ **解決済み (2026-09-14, fix/preview-carousel-aspect-ratio)** — §4.3 の card_width 式改訂で可視枚数は動的になった | — | — |
| 5 | ~~**Default project の実際の表示名** ("Default"? "General"? "Sandbox"?)~~ **解決済み (2026-09-15, P3)** — `"General"` に確定 (`AppState::seed_default_project` 参照) | — | — |
| 6 | **Session crash 時の recovery / notification UX** | P4 | P4 plan 内で仕様化 |
| 7 | **Preview 数が多い時 (10+) の performance** | P3 完了時 → **繰延** | P3 QA では 8 terminal でスムーズだった (`docs/manual-qa-v0.3.0.md` §6)。10+ での profile 実測は実運用で該当ケース報告があった時に着手する形に繰延。必要なら spec v2 §6 の "Windows Terminal AtlasEngine 方式" へ昇格 |
| 8 | **animation の詳細タイミング** (fade 100ms は妥当？ gradient bar 出現速度は？) | P2 | Gallery で目視調整 |

---

## 9. v0.4.0 以降のロードマップ再構成

現行 design doc §11 の v0.4.0 以降は「複数タブ + ペイン分割前提」の要件が多いので、リセット後の姿を再定義:

| バージョン | スコープ (旧) | スコープ (リセット後の提案) |
|---|---|---|
| v0.4.0 | リモート (SSH セッション種別) | ⚠️ ~~維持~~ → **Backlog へ降格 (2026-09-16 洋一郎さん判断)**。SSH / fish / nushell の shell backend 系はすべて Backlog、user demand ベース (件数 ≥ 3 or 具体 pain point) で復活判定。v0.4.0 の実スコープは [roadmap-v2 §4](../specs/2026-09-16-noriba-roadmap-v2.md) 参照 |
| v0.5.0 | 探索性 UX (コマンドパレット、履歴検索、ブロック単位履歴) | **保留** — モックアップに含まれてないので、必要が生じた時に再度モックアップから discovery |
| v0.6.0+ | polish (アクセシビリティ、i18n、リガチャ表示、dark theme) | **維持** — dark theme はここで追加 |
| v1.0.0 | 安定化 (docs、インストーラ、Windows Store、`noribasvc` 分離再評価) | **維持** — `noribasvc` は本リセット後の設計だと必要性がさらに薄まるので再評価 |

v0.4.0 以降は本リセットが着地した後に、また 1 バージョンずつ brainstorming セッションをやる方針。

---

## 10. 再検討条件

決定を固定化しないため、以下が観測された場合は本 spec を再検討する:

- **Gallery で primitive/widget がモックアップと一致しない** (色ズレ、角丸ズレ、shadow ドリフト) → §6 Design Language を修正
- **P3 完了時に performance profile が閾値越え** (frame drop 継続、TUI 高頻度出力と競合) → §4.2 の "1 Present per WM_PAINT" pattern から spec v2 §6 の "Windows Terminal AtlasEngine 方式" (waitable swap chain + 専用 render thread) へ昇格
- **Discovery で漏れていた必須 UI 要素が P3 実装中に発覚** → 該当 widget を追加し、§3 Widget カタログに反映
- **cwd 検出 spike (Open Item 1) の結果、shell 側 profile 設定なしでは cwd 追随 100% 動かないと判明** → `TerminalSpec.cwd` を UI 表示から外す or documentation 責任を明示する形に修正
- **モックアップの update** (洋一郎さんが Stitch で mockup を改訂) → discovery を差分で再実施し、影響 section のみ update

なお「実装が面倒」「コード量が多い」は再検討の理由にならない。それは ADR 0001 の構造的判断 (単一 D2D + 自作ウィジェット層) と釣り合う対価として受け入れた前提。

---

## 11. 参考

### 本リセットの入力
- **モックアップ画像:** `~/Desktop/noriba-stitch/screen.png`
- **モックアップ設計仕様:** `~/Desktop/noriba-stitch/DESIGN.md`
- **モックアップ HTML:** `~/Desktop/noriba-stitch/code.html`

### 継承するアーキ判断
- [ADR 0001 — UI framework not adopted](../../adr/0001-ui-framework-not-adopted.md)
- [ADR 0002 — MSRV pin removed, toolchain file adopted](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md)
- [UI architecture decision v2 §1-4](2026-09-11-noriba-ui-architecture-decision.md) (§5 は本 spec で置き換え)

### 上位 design doc
- [2026-09-05-noriba-design.md](2026-09-05-noriba-design.md)

### PoC 資産 (活用先)
- [PoC-D findings (multi-session window)](../spikes/2026-09-10-poc-d-multi-session-window.md) — `Vec<Session>` refactor、pump all sessions、layout enum、click-to-focus 等
- [PoC-C Phase A findings (zoom-based thumbnail)](../spikes/2026-09-10-poc-c-phase-a-zoom.md) — `SetTransform` による preview scaled render の実現性 (0.5x floor, 0.4x borderline)
- [PoC-B findings (multi-conpty benchmark)](../spikes/2026-09-10-poc-b-multi-conpty.md) — N=5/10/15 session の同時実行性能

### 外部参考
- [taffy (Flexbox layout engine)](https://github.com/DioxusLabs/taffy)
- [Material Symbols icon set](https://fonts.google.com/icons)
- [Plus Jakarta Sans / JetBrains Mono](https://fonts.google.com/)

---

**次のステップ (brainstorming skill → writing-plans skill):**

1. 本 spec を洋一郎さんが review
2. 修正あれば inline で反映
3. 承認後、`writing-plans` skill を invoke して各 Phase の implementation plan を執筆
   - Phase 0 plan を最優先 (P0 完了 = 他 Phase の前提)
   - P1〜P5 は順次、着手時に plan 執筆
