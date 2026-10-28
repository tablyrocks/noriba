# noriba v0.5.27 設計: サイドバーのバッジとタイルのアニメーション (Issue #140)

**作成日:** 2026-10-28
**状態:** 2026-10-28 の brainstorming (洋一郎さん、ブラウザのモックアップで候補を絞った) の決定を反映。builder check (subagent) の指摘 (判断 3 件: macOS の二重フレーム / タイルの波紋の幅 / モーダル中のフォーカス、事実訂正 5 件) を反映済み。2026-10-28 洋一郎さん LGTM。plan: [`../plans/2026-10-28-noriba-issue140-sidebar-motion.md`](../plans/2026-10-28-noriba-issue140-sidebar-motion.md)。
**Issue:** [#140 Sidebar: animate the terminal badges and rail tiles while an agent works or waits](https://github.com/tablyrocks/noriba/issues/140)
**前提となる文書:**
- サイドバーの設計 (v0.5.16): [`2026-10-21-noriba-v0.5.16-sidebar-rail-design.md`](2026-10-21-noriba-v0.5.16-sidebar-rail-design.md)。プロジェクトのタイル (`ProjectRail` / `RailTile`) とターミナル行 (`TerminalListItem`)、ELSEWHERE、`DeadlineKind::SidebarAge` はこの版のもの。本書はその差分で、書いていないことは今のまま。
- 描画の軽量化 (v0.5.10): [`2026-10-17-noriba-v0.5.10-render-latency-design.md`](2026-10-17-noriba-v0.5.10-render-latency-design.md)。時刻で決まるフレーム (`FrameDeadlines` / `DeadlineKind`)、`FramePolicy`、「Running スピナーは新しい request 経路に乗せない」という当時の非目標はこの版のもの。本書はその非目標を**意図して**見直す (§4)。
- 状態バッジ (v0.4.23) と OSC 7501 (v0.5.21 / v0.5.25): ✋ ❓ 🔑 ✅ ❌ の種類 (`WaitKind`) と `Attention` の始まり / 終わりの規則はそのまま使う。

## 0. 目的と前提

**目的**: サイドバーが静かすぎる (洋一郎さん、2026-10-28)。Claude Code が作業しているあいだはターミナル行の ⏳ が止まったまま、質問してきたときや終わったときも ❓ ✅ がぽつんと出るだけで、目が引かれない。**作業中は「くるくる」、待ち状態は「見るまでずっと呼びかける」** 動きをつけて、どのターミナルが今どうなっているかを眺めるだけで分かるようにする。

**この版の範囲**: サイドバーの 2 か所だけ。(a) ターミナル行の右端のバッジ列 (CURRENT と ELSEWHERE の両方。ELSEWHERE には目立つターミナルしか並ばない (`elsewhere.rs`: 待ち / 🔺 / 👻 / 🔊 / 🔌) ので、別プロジェクトで**ただ作業中**のターミナルに行はなく、その作業中はタイルの右下の点だけで分かる)、(b) プロジェクトのタイルの右上 (待ち数) と右下 (点) の指標。プレビューカードのヘッダと MainTerminal のヘッダは変えない。

**成功の基準**:
1. アクティブでないターミナルで Claude Code が作業していると、その行の右端で**ティールの細いリングが 1 秒に 1 回転**し、そのプロジェクトのタイルの右下の点が**ゆっくり呼吸**する (大きさと濃さが上下する)。
2. 別のターミナルで Claude Code が質問してくると (❓)、その行のバッジの周りに**波紋**が繰り返し広がり、そのプロジェクトのタイルの右上の数字バッジにも角丸の波紋が広がる。洋一郎さんがそのターミナルに入力するまで続く。
3. noriba にフォーカスがあるとき、**今見ているアクティブなターミナルの行**は、質問されても終わっても波紋を出さない (バッジは今までどおり静止)。
4. 別のアプリを使っていて (noriba にフォーカスがない) アクティブなターミナルの Claude Code が終わると (✅)、その行にも波紋が出る。noriba に戻ると (フォーカスが戻ると) 波紋は止まる。
5. 動きのあいだ、フレームは**およそ 10 fps** (100 ms ごと) で、何も動いていないときは今までどおり 1 フレームも増えない。バッテリー + 非フォーカスでは 4 fps (250 ms) に落ちるが、止まりはしない。
6. 設定で動きを切ると、サイドバーは v0.5.26 と同じ見た目 (⏳ と静止した絵文字) に戻る。
7. キー入力の遅延 (v0.5.10 の数値)、ターミナル本文の描画、プレビューカード、モーダル、ショートカットは今までどおり。

## 1. 決定事項 (2026-10-28、洋一郎さんとの brainstorming)

| # | 論点 | 決定 | 誰の決定 |
|---|---|---|---|
| D1 | 動かす場面 | 作業中 = くるくる、終わった (✅) / 聞いてきた (❓ ✋ 🔑) = 注目を求める動き。❌ も「終わった」の仲間として同じ注目の動きにする | 洋一郎さん (❌ は私の判断) |
| D2 | 動かす場所 | ターミナル行のバッジと、プロジェクトのタイルの右上 / 右下の指標。プレビューカードと MainTerminal ヘッダは変えない (#139 でカルーセルを隠せるようになる予定もある) | 洋一郎さん (場所) / 私の判断 (カードは対象外) |
| D3 | 作業中の見た目 | ブラウザのモックアップで「⏳ を回す」「ティールのリング」「3 点が順に光る」はどれも可、「タイルの縁を光が周回」は派手すぎ。**ティールのリング** (v0.4.6 の `Spinner` primitive の復活) を採る。タイルの右下の点は**呼吸** | 洋一郎さん (候補) / 私の判断 (選択) |
| D4 | 注目の見た目 | 「跳ねる」「脈打つ」「波紋」はどれも可、「ふるふる揺れる」は気づかない。**波紋** を採る: バッジは動かず周りに輪が広がって消える。位置が動かないので列が乱れず、何分続いても目障りになりにくい | 洋一郎さん (候補) / 私の判断 (選択) |
| D5 | 注目の長さ | **見るまでずっと**。数回で止めない | 洋一郎さん |
| D6 | 「見た」の定義 | 待ち状態が終わること (既存の `Attention` の規則: 入力した、エージェントが作業に戻った)。加えて、**noriba にフォーカスがあるときのアクティブなターミナル**は「見ている」とみなして波紋を出さない。**フォーカスがないときは、アクティブなターミナルも波紋を出す** (別のアプリを使っていても状況が変わったのが分かるように)。「noriba にフォーカスがある」は、メインウィンドウか noriba 自身のモーダル (設定 / 確認) のどれかがフォーカスを持つこと。設定を開いているあいだに裏で波紋が出るのは誤り | 洋一郎さん (モーダルの扱いは私の判断) |
| D7 | くるくるとフォーカス | リングと呼吸はフォーカスやアクティブに関係なく、作業中なら常に動く (D6 の規則は注目の動きだけ) | 私の判断 (洋一郎さんの最初の要望「作業中は回ってほしい」に条件がなかったため) |
| D8 | フレームの駆動 | 16 ms のアニメーション tick スレッドではなく、v0.5.10 の `FrameDeadlines` に `DeadlineKind::SidebarMotion` を足し、**100 ms ごとの full frame** で描く。何も動いていなければ deadline を外す | 私の判断 |
| D9 | 省電力 | 既存の `WindowState::spinner_tick_interval_ms` の判定 (非フォーカス + バッテリー / Low Power Mode + opt-in) に乗り、そのときは **250 ms** にする。止めない (D6 の「フォーカスがないときこそ呼びかける」と両立させる) | 私の判断 |
| D10 | 切る手段 | 設定ファイル `settings.toml` (`noriba-config/src/settings.rs`、`[power] battery_defer_background_ticks` と同じ `SettingsState`) に `[sidebar] motion = true` を足す。設定モーダルの UI は足さない。`false` なら v0.5.26 の見た目そのもの (⏳ と静止バッジ) | 私の判断 |
| D11 | OS の「視覚効果を減らす」 | この版では読まない (フォローアップ Issue)。D10 の設定が手動の代わり | 私の判断 |
| D12 | 位相の持ち方 | バッジごとのタイマーは持たない。`AnimationState` の `motion_origin: Instant` からの経過時間だけで位相を決める純粋関数にし、見せるかどうかは毎フレーム状態から導く (止め忘れが構造的に起きない)。pixel scene は `now` を固定して位相 0 で撮る | 私の判断 |
| D13 | ファイルの置き場 | `terminal_list_item.rs` は既に 1,088 行 (#77 の対象) なので、新しい描画は `noriba-gallery/src/widgets/status_motion.rs` (新規) に置き、行とタイル側は数行の呼び出しだけ足す。分割そのものは #77 / #108 のまま | 私の判断 |
| D14 | リリース | **v0.5.27** (v0.5.26 の次。ToDo の並びで前に別の Issue が出れば plan で見直す) | 私の仮置き |

## 2. 全体の構成

```
noriba-gui  App::render Phase B
  build_widget_tree ──► apply_session_badges (badges.rs)
                           + 行ごとの appeal、タイルごとの appeal (§3.3 の規則、window_state.focused と active_terminal を見る)
                      ──► sync_sidebar_motion_deadline (sidebar.rs、§4)
                           動きがあれば DeadlineKind::SidebarMotion を now + interval に arm、なければ disarm
                      ──► draw (widget_tree/draw/sidebar.rs)
                           animations.motion_phase(now, period) を行とタイルに渡す
noriba-gallery
  widgets/status_motion.rs (新規、純粋)   位相 → 幾何 (リングの開始角、呼吸の倍率、波紋の半径と alpha) と描画
  primitives/spinner.rs (既存)            リングの描画 (stroke_arc)
  widgets/terminal_list_item.rs           Running スロットをリングで、appeal の行は波紋を重ねる
  widgets/project_rail.rs                 右下の点を呼吸、appeal のタイルは指標に波紋を重ねる
```

### 2.1 `noriba-gallery/src/widgets/status_motion.rs` (新規、純粋な Rust)

- `pub struct MotionPhase(pub f32)`: 0.0..1.0 の位相。`MotionPhase::from_elapsed(elapsed: Duration, period: Duration)`。
- 周期の定数: `SPIN_PERIOD = 1.0 s` (1 回転)、`BREATHE_PERIOD = 1.4 s`、`RIPPLE_PERIOD = 1.4 s`。
- `pub fn spin_start_rad(phase) -> f32`: リングの開始角 (`phase * 2π`)。描画は既存の `Spinner` (270° の弧、幅 ~1.5 px) をそのまま使い、半径は 16 px スロットに収まる **6 px** (直径 12 px)、色は `palette.status_running`。
- `pub fn breathe(phase) -> (scale: f32, alpha: f32)`: 正弦で 1.0 → 1.35 → 1.0、alpha 1.0 → 0.6 → 1.0。タイルの右下の点 (`RUN_DOT_PX` 8 px) に掛ける。最大 10.8 px で、下敷きの halo (12 px) の中に収まる。
- `pub fn ripple(phase) -> (expand_px: f32, alpha: f32)`: 広がり 0 → 7 px (ease-out)、alpha 0.8 → 0.0。描画は 2 つ:
  - `draw_ripple_circle(canvas, center, base_radius, phase, color)`: 行のバッジ用。基準半径 7 px (16 px スロットの中心から) に `expand_px` を足した円を `stroke_rounded_rect` の全半径の角丸矩形 (半径 = 円の半径)、幅 1.5 px で描く (`stroke_arc` の全周 2π ではない: Direct2D の AddArc は始点と終点が同じ全周を描けず、実描画で判明した)。最大直径 28 px で行の高さ 34 px に収まる。隣のスロット (4 px 間隔) に薄くかかるのは許容する。
  - `draw_ripple_rounded(canvas, rect, radius, phase, color)`: タイルの右上の数字バッジ用。待ち数の円盤 (`WAIT_DOT_PX` 14 px) を `expand_px * TILE_RIPPLE_SCALE` だけ外へ広げた角丸 (`stroke_rounded_rect`) を描く。タイルの指標は**最大 3 px** しか広げない (`TILE_RIPPLE_SCALE = 3 / 7`): 円盤はもともとタイルの角から 4 px はみ出していて、タイルと rail の縁の余白は 8 px、タイル同士の間隔は 6 px なので、3 px なら縁にも隣のタイルにも届かない。7 px では rail の clip で平らに切れる (builder check の指摘)。
- 色: 待ち (✋ ❓ 🔑) は `palette.attention`、✅ は `palette.status_success`、❌ は `palette.status_failed`。16 テーマすべてに既にあるトークンなので、テーマごとの追加はない。
- すべて `Canvas` の既存メソッド (`stroke_arc` / `stroke_rounded_rect` / `fill_*`) だけで描く。両バックエンド (Direct2D / Metal) に追加はない。

### 2.2 `TerminalListItem` (行)

- `TerminalBadges` は変えない (`stack()`、スロットの幾何、省略の余白、hit test はそのまま)。
- 新しい入力: `motion: Option<RowMotion>` で `RowMotion { spin: Option<MotionPhase>, ripple: Option<MotionPhase> }`。
  - `spin` が `Some` なら `BadgeKind::Running` のスロットに ⏳ の代わりにリングを描く。`None` (設定で切った、動きなし) なら今までどおり ⏳。
  - `ripple` が `Some` なら、注目バッジ (`Attention*` のどれか) のスロットの周りに波紋を重ねる。最大直径 28 px は行の高さ 34 px に収まるので、行ごとの clip は足さない (今も行は個別に clip されず、`SidebarPanel::draw` がパネル全体を clip している。それに乗る)。
- draw の分岐は `draw_badges` の中の十数行。描画本体は `status_motion.rs`。

### 2.3 `ProjectRail` / `RailTile` (タイル)

- `RailTile` に `appeal: bool` を足す (そのプロジェクトのターミナルのどれかが §3.3 の規則で呼びかけている)。
- 新しい入力: `motion: Option<RailMotion>` で `RailMotion { breathe: Option<MotionPhase>, ripple: Option<MotionPhase> }`。
  - 指標が `Running` (右下のティールの点) で `breathe` が `Some` なら呼吸する。`Done` / `Error` の点は呼吸しない (動いていないので)。
  - `appeal && ripple.is_some()` なら、今の指標 (右上の数字バッジ、または右下の緑 / 赤の点) の周りに波紋を重ねる。指標の優先順位 (`status_indicator`) は変えない。
- rail は既に自分の `rect` で clip して描いている (スクロールのため)。タイルの波紋は §2.1 のとおり最大 3 px で、clip にも隣のタイルにも届かない。

### 2.4 変えないこと

- `TerminalBadges::stack()` の順番、`BadgeKind` の種類、`draw_badge`、ELSEWHERE の分類、タイルの指標の優先順位、ジャンプ (`Ctrl+Shift+J`) の順番。
- `Attention` の始まり / 終わりの規則 (`AttentionTracker`)。本書は見せ方だけ。
- プレビューカード (`PreviewCard`) と MainTerminal ヘッダのバッジ / ラベル。
- 16 ms の `anim tick` スレッドとホバー / グラデーションバーのフェード (`AnimationState::hovers` / `gradient_bars`)。
- 16 テーマの色、`Palette` のトークン。

ただし 1 つだけ手を入れる: `render.rs` の v0.4.6 スピナー invalidate (`last_spinner_tick`、66 ms、MainTerminal ヘッダの経過秒のため) は、**`SidebarMotion` が arm されているあいだは呼ばない**。Windows では `ValidateRect` に消されて無害だが、macOS では `invalidate()` が本物のフレーム (`redraw.request()`) なので、100 ms の deadline フレームのたびに 66 ms の invalidate が続き、作業中は 20 fps になってしまう (builder check の指摘)。動きのフレームが 10 fps で来ていれば経過秒のラベルはそれで十分更新される。動きが切られている (設定 off) ときは今までどおり。

## 3. 見た目と規則

### 3.1 作業中

| 場所 | 動き | 周期 | 幾何 |
|---|---|---|---|
| 行の `Running` スロット | ティールのリング (270° の弧) が回る | 1.0 s / 回転 | 半径 6 px、幅 1.5 px、`status_running` |
| タイルの右下の点 | 呼吸 | 1.4 s | 8 px → 10.8 px → 8 px、alpha 1 → 0.6 → 1 |

「作業中」の定義は今の `is_running` (`Session::status()` が `Running`、またはリモートの `WireStatus::Running`、かつ `Attention` なし) のまま。

### 3.2 注目 (待ち)

| 場所 | 動き | 周期 | 幾何 |
|---|---|---|---|
| 行の注目バッジ (✋ ❓ 🔑 ✅ ❌) | 周りに円の波紋 | 1.4 s | 半径 7 → 14 px、alpha 0.8 → 0、幅 1.5 px |
| タイルの右上の数字バッジ | 周りに角丸の波紋 | 1.4 s | 14 px の円盤から外へ 0 → 3 px |
| タイルの右下の緑 / 赤の点 (✅ / ❌ だけのとき) | 周りに円の波紋 | 1.4 s | 点の半径 + 0 → 3 px |

### 3.3 呼びかける (appeal) 規則

`fn row_appeals(is_waiting: bool, is_active_terminal: bool, window_focused: bool) -> bool`

```
is_waiting && !(is_active_terminal && window_focused)
```

- `is_waiting`: その行の `attention` が `Some` (種類は問わない)。
- `is_active_terminal`: `AppState::active_terminal == Some(tid)`。ELSEWHERE の行は常に false。
- `window_focused`: noriba にフォーカスがあること (D6) = `WindowState::focused` そのもの。これは既にアプリ単位の値で、Windows ではメインウィンドウが自分のモーダルに activation を渡しても false にならず (v0.4.19、`wnd_proc.rs` の `WM_ACTIVATE` と `modal.rs` の `is_own_window`)、モーダルからフォーカスが本当に外へ出たときにモーダル側が false を報告する。macOS のシートも同じ (`platform/macos/modal::focus_report`)。新しい述語は要らない (builder check の問い 3 への答え)。
- タイル: `tile.appeal = そのプロジェクトのターミナル (state.terminal_rows(pid)) のどれかが row_appeals`。
- 止まるのは、(a) 待ちが終わる (既存の規則)、(b) そのターミナルをアクティブにして noriba にフォーカスがある、のどちらか。(b) はフォーカスが戻った次のフレームで止まる。
- 注意 (builder check): ローカルのセッションでは、`acknowledge_newly_seen_wait` (`app/attention.rs`) が「ターミナルをアクティブにした / フォーカスが戻った」時点で待ちそのものを終わらせるので、(b) が効いて見えるのは**すでにアクティブなターミナルで始まった待ち**と**リモート端末の待ち** (acknowledge するセッションがない) のとき。テストはそのどちらかで書く (そうでないと (a) で通ってしまう)。

### 3.4 設定で切ったとき (`sidebar.motion = false`)

`motion` を `None` で渡すだけ。行は ⏳、タイルは静止した点と数字、deadline は arm しない。v0.5.26 の pixel baseline と同じ絵になる。

## 4. フレームの駆動と省電力

- `DeadlineKind::SidebarMotion` を足す。`App::sync_sidebar_motion_deadline(tree, now)` を `sync_sidebar_age_deadline` の隣に置き、同じ形で呼ぶ:
  1. 組み上がった tree に「動きのある行かタイル」(spin / breathe / ripple のどれかを描く) が 1 つでもあれば `arm_frame_deadline(SidebarMotion, now + interval)`。なければ `disarm`。
  2. deadline が due で来たフレームは `frame_policy.note_external_change()` で **full frame** (時刻で変わる絵なので、macOS の partial frame に乗せない)。
- `interval` は `WindowState::motion_frame_interval_ms(defer_background_ticks)`: 通常 **100 ms**、`spinner_tick_interval_ms` と同じ判定 (非フォーカス + バッテリー / Low Power Mode + opt-in) のとき **250 ms**。`spinner_tick_interval_ms` と並べて同じ述語を共有する (判定を 2 か所に書かない)。
- 窓が hidden (最小化 / 遮蔽) のあいだは Phase B が走らないので arm されない (既存の `SidebarAge` と同じ)。復帰した最初の full frame で再 arm される。
- Windows は毎フレーム全画面なので、動きのあいだは 10 fps で全画面を描く。v0.5.10 の計測 (`frame_stats`) で 1 フレームのコストを plan の最初に測り、**10 fps で UI スレッドの 15% を超えるなら** interval を 125 ms に上げる (plan の判断項目)。
- 不変条件の更新 (`.agents/rules/invariants.md` §3 / §10): 「follow-ups use `request_frame_after_render` / `request_frame_at` (never the Running spinner)」はそのまま。サイドバーの動きは `DeadlineKind::SidebarMotion` で駆動し、`render` の中の invalidate には乗せない、と §10 に 1 行足す。v0.5.10 の非目標 (6) は本書で意図して見直したと history に書く。
- 計測結果 (2026-10-28、Windows の本機、ピクセルハーネスの `sidebar-expanded` の中央値): 1.0 倍で 4.17 ms、1.5 倍で 4.21 ms と 15 ms を大きく下回るので、`MOTION_FRAME_MS` は 100 に決めた。

## 5. OS ごとの実装

| | Windows | macOS |
|---|---|---|
| 描画 | Direct2D `stroke_arc` (既存) / `stroke_rounded_rect` (既存) | Metal 同上 |
| フレーム | `request_frame_at` → `WM_NORIBA_DEADLINE` → `on_deadline` (既存) | `request_frame_at` → `RedrawScheduler::request` (既存)、`FramePolicy` が full を強制 |
| フォーカス | `WM_SETFOCUS` / `KILLFOCUS` → `window_state.focused` (既存) | `windowDidBecomeKey` / `ResignKey` (既存) |
| 省電力 | `WM_POWERBROADCAST` → `power_source` (既存) | IOPS + Low Power Mode (既存) |

OS 固有の新しいコードはない。両 OS の差は `Canvas` の実装の中に閉じている。

## 6. 変更するファイル (目安)

**noriba-gallery**
- `src/widgets/status_motion.rs` (新規、~200 行 + tests): `MotionPhase`、周期、`spin_start_rad` / `breathe` / `ripple`、`draw_ripple_circle` / `draw_ripple_rounded`、`RowMotion` / `RailMotion`。
- `src/widgets/mod.rs`: 公開。
- `src/widgets/terminal_list_item.rs`: `motion` フィールド + `draw_badges` の分岐 (十数行。ファイルは増やさない方向で、tests は `status_motion.rs` 側に)。
- `src/widgets/project_rail.rs`: `RailTile.appeal`、`motion`、`draw_tile` の分岐。
- `src/main.rs` (gallery showcase): 動きのある行とタイルを 1 つずつ足す (任意)。

**noriba-gui**
- `src/animation.rs`: `motion_origin: Instant`、`motion_phase(now, period) -> MotionPhase`、テスト用に origin を差し替える hook。
- `src/app/frame_deadlines.rs`: `DeadlineKind::SidebarMotion` (slot、`arm` / `disarm` / `rendered` の分岐)。
- `src/state/window_state.rs`: `motion_frame_interval_ms` (`spinner_tick_interval_ms` と述語を共有)。
- `src/app/badges.rs`: 行の `appeal`、タイルの `appeal` (§3.3)。`window_focused` と `active_terminal` を引数で受ける。
- `src/widget_tree/node.rs` (node の型): `TerminalRow.appeal`、`RailTileRow.appeal` (gallery の `RailTile` とは別の型で、`draw/sidebar.rs` が変換している。両方に足す)。
- `src/widget_tree/draw/sidebar.rs`: `motion` を組み立てて行 / タイルに渡す (設定 off なら `None`)、`RailTileRow → RailTile` の変換に `appeal`。
- `src/app/sidebar.rs`: `sync_sidebar_motion_deadline`。
- `src/app/render.rs`: 呼び出し 1 行 + スピナー invalidate を `SidebarMotion` が arm のあいだ止める (§2.4)。
- `src/animation.rs` に `sidebar_motion: bool` (設定の値を `App::new` で写す。draw と deadline の両方がこれを見る)。

**noriba-config**
- `src/settings.rs`: `SidebarSettings { motion: bool }` (default true) を `SettingsState` に足す (`[sidebar]` セクション、既存の round-trip tests に 1 件)。
- `tests/pixel_snapshots.rs`: `sidebar-expanded` に作業中のターミナルを 1 つ足し、`now` を `motion_origin` に固定して位相 0 で撮る。baseline を bless。

**docs / rules**
- `docs/qa/sidebar.toml`: SIDEBAR-021〜 (§7)。
- `.agents/rules/invariants.md` §10: 1 行。
- `docs/history.md`、`CLAUDE.md` の版、`Cargo.toml` の version (tag の前)。

## 7. テストと QA

### 7.1 `noriba-gallery` (純粋、両 OS)
- `status_motion`: 位相 0 / 0.5 / 1.0 でリングの開始角が 0 / π / 2π、呼吸が 1.0 / 1.35 / 1.0、波紋の広がりが 0 / >3.5 / 7 と alpha 0.8 / 中間 / 0。`from_elapsed` が周期で折り返す。
- `terminal_list_item`: `motion.spin` が `Some` のとき Running スロットに ⏳ のテキストが**描かれず**弧が描かれる (`RecordingCanvas`)、`None` のとき ⏳。`ripple` が `Some` のとき注目スロットの中心に全周の弧が 1 つ、その直径が行の高さに収まる。バッジの幾何 (`badge_rects`) は motion の有無で変わらない。
- `project_rail`: `breathe` で右下の点の直径が 8 より大きい、`appeal` のタイルで角丸の輪が 1 つで rail の rect からはみ出さない、`appeal` でなければ輪がない。`status_indicator` は変わらない。

### 7.2 `noriba-gui` の OS 共通 (`App::new_test_app` + `FakePty`)
- `row_appeals` の真理値表 (4 通り)。
- `apply_session_badges`: フォーカスあり + アクティブ + 待ち → 行 appeal なし、タイル appeal なし; フォーカスなし + アクティブ + 待ち → 両方 appeal; 別プロジェクトの待ち → フォーカスに関係なく両方 appeal。待ちは**アクティブなターミナルで始めるか、リモート端末のもの**にする (§3.3 の注意)。
- `sync_sidebar_motion_deadline`: 作業中のターミナルがあると `SidebarMotion` が now + 100 ms に arm、何もないと disarm、設定 off だと arm されない。`motion_frame_interval_ms` が非フォーカス + バッテリーで 250。
- deadline が due のフレームで `FramePolicy::must_be_full()` が true。
- `SidebarMotion` が arm のあいだ、`last_spinner_tick` の invalidate が呼ばれない (macOS で 1 deadline = 1 frame)。
- フォーカスが戻ったフレームで、アクティブなターミナルで始まった待ちの行の appeal が消える。

### 7.3 pixel
- `sidebar-expanded` (位相 0): 作業中の行のリング、別プロジェクトの待ちの行の波紋 (半径 7、alpha 0.8)、タイルの数字バッジの輪。両 OS で bless。
- `sidebar-collapsed`: タイルの輪だけ。

### 7.4 手動 (`kind = "manual"`、`reason = "external-app"`、`recheck = "when-touched"`)
- 本物の Claude Code で: 作業中にリングが回る → 質問で波紋 → アクティブ + フォーカスで止まる → Alt+Tab で別アプリへ → アクティブの ✅ で波紋 → 戻ると止まる。両 OS。
- 10 fps の体感 (カクつきが気にならないか) と、`frame_stats` での 1 フレームの時間。

### 7.5 ゲート
- Gate 1 (両 OS の `cargo xtask qa run`)、Gate 2 (whole-branch review)。手動項目は完了条件外 (dogfooding)。

## 8. リスクと既知の制限

1. **Windows の全画面描画**: 作業中はずっと 10 fps で全画面を描く。v0.5.10 以降の 1 フレームは軽いが、巨大なスクロールバックやプレビューカードの再描画が重なる場面では UI スレッドの負荷が目に見える可能性がある。plan の最初に `frame_stats` で測り、§4 の基準で interval を決める。それでも重ければ D10 の設定で切れる。
2. **波紋の重なり**: バッジ列に 2 つ以上の注目バッジは出ない (`stack()` は注目を 1 つに絞る) が、隣の 🔊 / ⚡ のスロットに波紋の端がかかる。輪は細く透明に向かうので許容。タイル側は 3 px に抑えたぶん控えめになる。pixel scene と実機で物足りなければ 4 px まで (それ以上は隣のタイルに届く)。
3. **pixel baseline の更新**: `sidebar-expanded` / `collapsed` の baseline が変わる (bless が必要)。位相 0 固定で決定的。
4. **CJK 幅や DPI**: リングと波紋は DIP で指定し、`dpi_scale` に従う既存の経路で描かれる。150% / 200% での見た目は手動項目で確認。
5. **OS の「視覚効果を減らす」を読まない** (D11): フォローアップ Issue にする。
6. **リモート端末 (#87)**: `WireStatus::Running` と wait kind (v0.5.25) は既に行に流れているので、リモートの行も同じ規則で動く。リモートの `Attention` は `since` を持つので「見るまで」の規則も同じ。
7. **長く走るコマンドのコスト**: 「作業中」は `SessionStatus::Running` (OSC 133 C から D まで) なので、エージェントではない長いコマンド (`vim`、`ssh`、REPL、`npm run dev`、`tail -f`) でもリングが回り続け、Windows では何時間も全画面を 10 fps で描き直す (1 コアの約 4 %、1 フレーム 4.17 ms の実測)。D7 により発火条件は従来の ⏳ と同じ意味のままにしてあり、`[sidebar] motion = false` で切れる。後続の Issue で「OSC 7501 の Working のときだけ回す」「N 分後に止める」「フォーカスがないときは常に間引き間隔を使う」のどれにするかを決める。

## 9. 実装の順番 (plan への引き継ぎ)

1. 計測: v0.5.26 の `sidebar-expanded` 相当の画面で 1 フレームのコスト (両 OS、`frame_stats`)。interval の最終決定。
2. `status_motion.rs` (純粋、tests 先行)。
3. 行 (`TerminalListItem`) とタイル (`ProjectRail`) の描画分岐 + gallery tests。
4. `AnimationState::motion_phase`、`DeadlineKind::SidebarMotion`、`motion_frame_interval_ms`。
5. `apply_session_badges` の appeal、`draw/sidebar.rs` の受け渡し、`sync_sidebar_motion_deadline`、設定キー。
6. pixel scene の更新と bless、QA manifest、invariants、history。
7. 実機 (両 OS) で手動項目、Gate 1 両 OS、Gate 2。
