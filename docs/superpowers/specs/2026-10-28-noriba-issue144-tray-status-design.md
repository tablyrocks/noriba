# noriba v0.5.28 設計: トレイ / メニューバーの状況表示と、エージェントの作業とただのプロセスの区別 (Issue #144)

**作成日:** 2026-10-28
**状態:** 2026-10-28 の brainstorming (洋一郎さん、ブラウザのモックアップで一覧の並べ方 / サイドバーの見せ方 / ポップアップの作り方を決めた) の決定を反映。builder check (subagent) の指摘 (判断 2 件: 複数の noriba のトレイ / 件数のずれ → D18 / D19、事実訂正 5 件: Phase A で集計 / `new_with_fonts` / 前に出す経路 / 待ちの文面の在りか / `objc2-app-kit` の feature) を反映済み。2026-10-28 洋一郎さん LGTM。
**Issue:** [#144 UI: show terminal status in the Windows tray / macOS menu bar, and tell agent work apart from plain running processes](https://github.com/tablyrocks/noriba/issues/144)
**前提となる文書:**
- サイドバーのアニメーション (v0.5.27): [`2026-10-28-noriba-issue140-sidebar-motion-design.md`](2026-10-28-noriba-issue140-sidebar-motion-design.md)。リング / 呼吸 / 波紋、`DeadlineKind::SidebarMotion`、`[sidebar] motion` はこの版のもの。同書 §8 の 7 (「長く走るコマンドでもリングが回り続ける。OSC 7501 の Working のときだけ回すかは後続 Issue で決める」) への答えが本書の §3。
- OSC 7501 (v0.5.21): [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](2026-10-24-noriba-issue112-osc7501-program-status-design.md)。`Session::recompute_status` で OSC 7501 が OSC 133 より優先される規則はこの版のもの。
- OS 通知 (v0.5.2) と待ちの種類 / 文面 (v0.5.25 #129)、リモート端末 (v0.5.15 #87 / v0.5.17)、ELSEWHERE (v0.5.16)、英語 UI (v0.5.18)、アプリのテーマ (v0.5.3)、Windows のネイティブモーダル窓 (v0.4.19)。

## 0. 目的と前提

**目的**: 洋一郎さんは仕事の大半をブラウザや別の仮想デスクトップでしている。そのあいだ noriba の中で何が起きているかを知る術がない。OS 通知は一度出るだけでトーストはすぐ消え、「あれ、なにか起きたな」と思ってもすぐ忘れて時間が過ぎる。タスクバーの点滅 (`FlashWindowEx`) は、Windows の既定ではタスクバーのボタンが noriba のいる仮想デスクトップにしか出ないので、別のデスクトップからは見えない。**通知のあとも状況が目に入る場所に残り続けること**が欲しい。

一目で知りたいのは「どのプロジェクトのどのターミナルがどんな状況か」と、特に「**自分を求めているのはどのプロジェクトのどのターミナルか**」(洋一郎さん)。エージェントが何を聞いているかまで分かれば理想だが、必須ではない。

もう一つの問題: Stable Diffusion や ComfyUI のような常駐プロセスを noriba のターミナルで動かしているので、いくつかのターミナルは何時間も「実行中」のまま。今はエージェントの作業 (OSC 7501) もただのプロセスの実行 (OSC 133) も同じ ⏳ / リング / 呼吸になるので、サイドバーもトレイも「ほぼずっと実行中」で「何が実行中なのか分からない」。**本来知りたいのは AI の稼働状況**。

**成功の基準**:
1. ブラウザを使っていても、別の仮想デスクトップ / Space にいても、タスクバーの通知領域 (Windows) / メニューバー (macOS) のアイコンを見れば「呼ばれているか (何件か)」「エージェントが作業中か」「何もないか」が分かる。
2. アイコンをクリックすると、その場で「Needs you → Agent working → Other」の順にプロジェクトをまたいだ一覧が開き、`<project> / <terminal>`、待ちの種類の絵文字、待ち時間、エージェントの質問文 (分かれば) が読める。Mac など別マシンのターミナルもホスト名付きで並ぶ。
3. 一覧の行をクリックすると noriba が前に出て、そのターミナルがアクティブになる (noriba が別の仮想デスクトップにいればそこへ移る)。
4. ComfyUI のようなただのプロセスが何時間動いていても、トレイのアイコンは「エージェントが作業中」にならず、サイドバーのリングも回らずタイルも呼吸しない。動いていること自体は静止した ⚙️ と灰色の点で分かる。
5. Claude Code / Antigravity CLI が作業しているあいだは、今までどおりリングが回りタイルが呼吸し、トレイのアイコンは「作業中」になる。

## 1. 決定事項 (2026-10-28、洋一郎さんとの brainstorming)

| # | 論点 | 決定 | 誰の決定 |
|---|---|---|---|
| D1 | 何を作るか | 消えずに残る状況表示。新しい通知は足さない (OS 通知はそのまま) | 洋一郎さん |
| D2 | 置き場所 | Windows は通知領域 (時計の隣のトレイ、`Shell_NotifyIcon`)、macOS はメニューバー (`NSStatusItem`)。どちらも全仮想デスクトップ / Space から見える。タスクバーボタンのオーバーレイ (`ITaskbarList3::SetOverlayIcon`) は別デスクトップから見えないので採らない | 洋一郎さん (場所) / 私の判断 (オーバーレイ不採用) |
| D3 | 体験の流れ | アイコンで気づく → その場で中身を確認する → 必要ならそのターミナルへ飛ぶ | 洋一郎さん |
| D4 | 一覧の並べ方 | ブラウザのモックアップで A (緊急度ごと) / B (プロジェクトごと) を比べ、**A**: 「Needs you → Agent working → Other」の見出しで分け、各行に `<project> / <terminal>` を書く | 洋一郎さん |
| D5 | 別マシンのターミナル | 一覧に含める (ホスト名のタグ付き) | 洋一郎さん |
| D6 | 一覧の作り方 | OS 標準メニュー (①) と noriba 独自ポップアップ (②) を見た目で比べ、**両 OS とも ②**: noriba のテーマ色、カラー絵文字、2 行目の質問文、ホスト名タグ。「どうせ作るなら良い体験にしたい」 | 洋一郎さん |
| D7 | AI とただのプロセスの区別 | 区別する。**OSC 7501 の Working だけが「エージェントが作業中」**。OSC 133 の実行中は「ただのプロセス」。サイドバーにも今回一緒に入れる | 洋一郎さん |
| D8 | サイドバーでのただのプロセス | ブラウザのモックアップで A (静止 ⚙️ + タイルに灰色の点) / B (何も出さない) / C (⚙️ + 経過時間) を比べ、**A** | 洋一郎さん |
| D9 | OSC 7501 を話さないエージェント | Codex CLI は作業中も ⚙️ 扱いで許容 (使う頻度はほとんどない)。入力待ちは今までどおりタイトル分類で ✋ になり、トレイでも Needs you に入る。Gemini CLI はサービス終了済みなので対象外 | 洋一郎さん |
| D10 | 古い noriba との互換 | 考えない (ドッグフーディング中)。マシン間の状態 (`WireStatus`) は自由に変えてよい | 洋一郎さん |
| D11 | 件数バッジに数えるもの | `Attention::Waiting` のターミナルすべて (✋ ❓ 🔑 に加え ✅ ターン完了と ❌ エラー、タイトル / 通知 / ベル由来の待ちも)。どれも洋一郎さんの次の一手を待っているので。ELSEWHERE の Waiting と同じ集合 | 私の判断 (2026-10-28 LGTM) |
| D12 | Other に入るもの | ⚙️ ただのプロセス実行中、🔺 失敗、👻 終了、🔊 ベル、🔌 接続切れ。何もしていないシェルは載せない | 私の判断 (LGTM) |
| D13 | オン / オフ | 常に表示。設定のキーも設定モーダルの UI も足さない。noriba を終了するとアイコンも消える。ウィンドウを閉じたあとトレイに残る「常駐」はしない | 私の判断 (LGTM) |
| D14 | クリック | Windows は左クリックでも右クリックでもポップアップを開く (もう一度押すと閉じる)。外をクリック / Esc / noriba 以外がアクティブになると閉じる | 私の判断 (LGTM) |
| D15 | 文面を隠す設定 | `[notification] os_notifications_hide_body = true` のときはポップアップにも質問文を出さない (2 行目は種類の既定文 `fallback_body`) | 私の判断 (LGTM) |
| D16 | UI の言語 | 英語 (v0.5.18 の方針)。見出しは `Needs you` / `Agent working` / `Other`、末尾は `Open noriba` | 私の判断 |
| D18 | 同時に動く複数の noriba | 動いている noriba (exe のパスごと、`single_instance.rs` の `instance_key_for_exe` と同じ単位) ごとにトレイアイコンを出す。`guidItem` は exe のパスから決める (Windows はアイコンの GUID を最初に登録した exe のパスに縛るため)。ピン留めはパスごとに 1 回で、ふだん使いのインストール版だけピン留めすればよい。テスト (`App::new_test_app`、QA の実行) はトレイを出さない | 洋一郎さん (2026-10-28、builder check の問い 1) / 私の判断 (テスト) |
| D19 | トレイの件数とタイルの数字 | ずれを受け入れる。タイルの右上の数字は今のまま ✋ ❓ 🔑 だけ (✅ / ❌ は右下の点)、トレイの件数は D11 のとおり待ちの合計。役割が違う (タイルは種類ごとの見せ分け、トレイは「呼ばれている数」) | 洋一郎さん (2026-10-28、builder check の問い 2) |
| D17 | リリース | **v0.5.28** (v0.5.27 の次。ToDo の並びで前に別の Issue が出れば plan で見直す) | 私の仮置き |
| D20 | Windows のトレイ | 大きな点だけで数字は出さない — 2026-10-28 の実機確認で、色の変化に気づけず数字も読めなかった。実寸の 4 案のモックアップから選んだ | 洋一郎さん |

## 2. 全体の構成

```
noriba-gui
  Session::recompute_status (session.rs)
      OSC 7501 Working ─► Running { by: Agent }      ┐
      OSC 133 C..D     ─► Running { by: Process }    ┘ §3.1
  mirror_publish ─► WireStatus::{AgentWorking, Running(=Process)}   §3.3 (noriba-messaging)
  App::render Phase A (窓が最小化 / 遮蔽でも毎回走る)
      build_status_summary (新規、純粋) ─► StatusSummary { needs_you, agent_working, other }   §4.1
      sync_status_item (新規) ─► platform: StatusItem::update(summary)   §5
  App::render Phase B (窓が見えているときだけ)
      apply_session_badges ─► 行: Running(リング) / Process(⚙️)、タイル: 呼吸 / 灰色の点   §3.2
  platform
      windows/status_item.rs (新規)  Shell_NotifyIcon + ポップアップ窓 (Direct2D、gallery の部品で描く)
      macos/status_item.rs   (新規)  NSStatusItem + ポップアップ (NSPanel + CAMetalLayer、同じ部品で描く)
noriba-gallery
  widgets/status_popup.rs (新規)  ポップアップの中身 (見出し、行、フッタ) のレイアウトと描画、hit test
  widgets/status_badges.rs        BadgeKind::Process (⚙️) を足す
```

`StatusSummary` は OS に依存しない純粋なデータで、ポップアップの描画もアイコンの状態もこれだけから決める。OS ごとのコードは「アイコンを置く / 差し替える」「ポップアップ窓を出す / 閉じる / 位置を決める」「クリックを `App` に届ける」だけを持つ。

## 3. エージェントの作業とただのプロセスの区別

### 3.1 状態モデル

- `SessionStatus::Running` に、誰が走らせているかを足す: `RunBy::{Agent, Process}` (名前は builder に任せる)。
  - `Session::recompute_status` で `osc7501_active && osc7501_state == Some(Working)` のとき `Agent`。
  - それ以外の Running (OSC 133 C から D まで) は `Process`。
  - OSC 7501 が active で Working でない (エージェントがプロンプトで待っている / Idle) ときは今までどおり `Idle` で、Running にはならない (変えない)。
- 「エージェントが作業中」= `Running { by: Agent }` かつ `Attention` なし。「ただのプロセス」= `Running { by: Process }` かつ `Attention` なし。
- `Attention` (待ち) の始まり / 終わりの規則、`AttentionTracker`、タイトル分類、OS 通知の計画 (`os_notify/planner.rs`) は変えない。OS 通知の「長いコマンドの完了トースト」など Running を見ている既存の判定は、今の意味 (by に関係なく Running) のまま。
- MainTerminal ヘッダの `⏳ Running — <command> <経過秒>` も今のまま (by に関係なく出す)。

### 3.2 サイドバー (#140 の見た目の差分)

| | エージェントが作業中 | ただのプロセス |
|---|---|---|
| 行のバッジ | 今のまま: ティールのリングが回る (`[sidebar] motion = false` なら ⏳) | **静止した ⚙️** (`BadgeKind::Process`、新規)。motion の設定に関係なく静止 |
| タイルの右下の点 | 今のまま: ティールの点が呼吸 | **灰色の点** (`palette` の既存の控えめなトークン、例えば `text_tertiary` 系。builder が 16 テーマで読めるものを選ぶ)。呼吸しない |
| `SidebarMotion` の deadline | arm する (今のまま) | **arm しない** (動くものがないので 10 fps のフレームが出ない) |

- タイルの指標の優先順位 (`status_indicator`) は、今の「待ち数 > Error > Done > Running」の Running を「Agent > Process」に分け、`… > Done > Agent の点 > Process の点`。
- `TerminalBadges::stack()` では ⚙️ は今の ⏳ と同じ位置 (待ちがあれば隠れる)。
- ELSEWHERE の分類 (`elsewhere.rs`) は変えない (ただのプロセスも作業中のエージェントも、今どおり ELSEWHERE には載らない)。
- プレビューカードのヘッダは今 `is_running` で ⏳ を出している。カードもサイドバーの行と同じく ⚙️ / ⏳ に分ける (カードは動かないので ⏳ のまま、ただのプロセスは ⚙️)。

### 3.3 マシン間 (`noriba-messaging`)

- `WireStatus` に `AgentWorking` を足し、今の `Running` を「ただのプロセス」の意味にする (名前を `ProcessRunning` に変えるかは builder に任せる)。互換は考えない (D10)。
- `app/mirror_publish.rs` の `SessionStatus → WireStatus` の写しと、受け手の `badges.rs` の `running()` (リモート) を対応させる。
- 受け手側でもリモートの行は §3.2 と同じ見た目になり、トレイの集計にも同じ意味で入る。

## 4. トレイ / メニューバーの中身

### 4.1 `StatusSummary` (純粋、`noriba-gui/src/status_summary.rs` など)

`AppState` (ローカルの全プロジェクトの全ターミナル)、`sessions` (状態と `Attention`)、`RemoteHub` (他マシンのターミナル)、`App::last_wait_text` から毎フレーム組み立てる。**Phase A で組み立てる** (builder check の指摘): `App::render` は窓が最小化されているとき、また macOS で遮蔽されている (別の Space にいる) ときに Phase B を丸ごと飛ばす (`app/render.rs` の Gate 1、`WindowState::is_hidden`)。この機能が役に立つのはまさにその場面なので、widget tree に頼らず、Phase A の入力 (`AppState` / sessions / attention / remote) から直接作る。ポップアップの描画も、メインの窓が hidden かどうかに関係なく行う (macOS のネイティブモーダルの「hidden なら描かない」(`app/native_modal.rs`) を真似しない)。

```
StatusSummary {
    needs_you: Vec<StatusRow>,      // Attention::Waiting のすべて (D11)。待ち始めの古い順 (attention::jump と同じ順)
    agent_working: Vec<StatusRow>,  // Running { Agent } で待ちなし。プロジェクトの並び → ターミナルの並び
    other: Vec<StatusRow>,          // §1 D12。ELSEWHERE の緊急度順 (失敗 > 終了 > ベル > 接続切れ) の後ろに ⚙️
}
StatusRow {
    terminal: TerminalId, project_name, terminal_name, host: Option<String> (リモートだけ),
    badge: BadgeKind,     // ✋ ❓ 🔑 ✅ ❌ / ⏳ / ⚙️ 🔺 👻 🔊 🔌
    detail: Option<String>, // 2 行目: 待ちなら body_for(text, kind, hide_body)、失敗なら "exited <code>"
    since: Option<Instant>, // 待ち時間の表示用 (Needs you だけ)
}
```

- 「ローカルかリモートか」に関係なく同じ規則で振り分ける。
- 現在アクティブで noriba にフォーカスがあるターミナルも一覧から外さない (待ちの集合を ELSEWHERE / OS 通知と同じにするため)。ただしローカルの待ちは今の `acknowledge_newly_seen_wait` で見た時点で終わるので、実際にはほぼ残らない。
- 2 行目の文面は OS 通知と同じ `os_notify::text::{sanitize, body_for}` を使う (同じ文面がトーストとポップアップで違わないように)。文面の在りか (builder check の訂正): ローカルの待ちの文面は `AppState` ではなく `App::last_wait_text: HashMap<TerminalId, String>` (`app/mod.rs`) にあり、待ちが終わると消える。リモートは `RemoteTerminal::wait_text` (`state/remote.rs`) で、相手が画面を共有しているときだけ届く。`body_for` は `Option<&NotificationText>` を取るので、`last_wait_text` を `build_status_summary` に渡してその形に合わせる。
- 待ち時間は ELSEWHERE と同じ書式 (`elsewhere.rs` の wait age の関数) を使う。

### 4.2 アイコンの状態

| 状態 | 条件 | 見た目 (Windows) | 見た目 (macOS) |
|---|---|---|---|
| Calm | needs_you も agent_working も空 | noriba のアプリアイコンそのまま | noriba のアプリアイコン (18 pt、template にしない)、title なし |
| Working | needs_you が空で agent_working が 1 つ以上 | アイコンの右下に青 (#2F80ED) の大きな円 (直径 0.52·size)。まわりを透明に抜き (knockout ring)、縁はアンチエイリアス。色は固定 (テーマに従わない) | title に `●` (ティール) |
| NeedsYou | needs_you が 1 つ以上 | アイコンの右下に赤橙 (#F2542D) の大きな円 (直径 0.60·size)。**件数は出さない** (件数はツールチップとポップアップ)。knockout ring とアンチエイリアス、固定色は Working と同じ | title に `● 2` (琥珀) |

(色は塗り替えではなく重ねる: マークが状態によらず noriba だと分かるように。plan で決めた。)

- ⚙️ / 🔺 / 👻 / 🔊 / 🔌 (Other) はアイコンの状態を変えない (D7、成功の基準 4)。
- アイコンは静止画。アニメーションしない (トレイで動き続けるのは邪魔、という判断。私の判断)。
- 状態か件数が変わったときだけアイコンを差し替える (毎フレーム `Shell_NotifyIcon(NIM_MODIFY)` を呼ばない)。
- ホバーのツールチップ: `noriba — 2 need you · 1 agent working` (空なら `noriba`)。
- アイコンの絵は `crates/noriba-gui/assets/noriba.ico` / `noriba-256.png` を元に、16 px (Windows の DPI に応じて 20 / 24 / 32 px) と macOS の 18 pt で読めるものを用意する。実行時に Direct2D / CoreGraphics で状態ごとに描いてよいし、静止画を同梱してもよい (builder に任せる)。Windows のタスクバーのライト / ダークで両方読めること。

### 4.3 ポップアップの見た目と操作

- モックアップ A (ブラウザで決めたもの) のとおり: 見出し `Needs you · N` / `Agent working · N` / `Other · N` (空の区分は見出しごと出さない)、各行は左に絵文字のバッジ、1 行目に太字の `<project> / <terminal>` とホスト名のタグ、2 行目に小さく `detail`、右端に待ち時間。最後に区切り線と `Open noriba`。
- 何もないとき: 見出しの代わりに `All quiet` の 1 行と `Open noriba`。
- 色は現在のアプリテーマ (`Palette`) に従う。行のホバー、キーボードの選択は `TerminalListItem` の Hover / Active と同じ表現。
- 幅は固定 (~360 DIP)、高さは中身に合わせ、画面の作業領域の 70% を超えたらスクロール (ホイールのみで十分)。長い名前と 2 行目は `TruncateMode` で末尾を省略。
- 開いているあいだも状態が変われば中身は更新する (待ち時間の秒も含め、1 秒程度の間隔で十分)。
- 操作:
  - 行をクリック / Enter: ポップアップを閉じ、noriba のウィンドウを前に出し (最小化なら元に戻し、別の仮想デスクトップならそこへ移る)、そのターミナルのプロジェクトを開いてターミナルをアクティブにする。リモート端末の行はサイドバーでそのリモートの行をクリックしたときと同じ。
  - `Open noriba`: ウィンドウを前に出すだけ。
  - ↑ / ↓ で選択、Enter で決定、Esc で閉じる。
  - ポップアップの外をクリック、他のアプリがアクティブになる、アイコンをもう一度クリック、で閉じる。
- ポップアップを開いたこと自体は「見た」にしない (待ちは終わらない)。行をクリックしてターミナルがアクティブになり、noriba にフォーカスが来たときに既存の規則で終わる。

## 5. OS ごとの実装

### 5.1 Windows

| 部品 | 方式 |
|---|---|
| アイコン | `Shell_NotifyIconW` (`NIM_ADD` / `NIM_MODIFY` / `NIM_DELETE`、`NOTIFYICON_VERSION_4`)。`Win32_UI_Shell` は既に有効。メッセージはメインウィンドウの `wnd_proc` で受ける (`uCallbackMessage` = 新しい `WM_NORIBA_TRAY`)。`guidItem` は exe のパス (canonicalize 後) から決定的に作る (D18)。同じパスなら起動のたびに同じ GUID なので、Windows 11 の「タスクバーに表示する」設定 (ピン留め) が保たれる。`NIM_ADD` が GUID の衝突などで失敗したら、GUID なし (`uID` だけ) で 1 回だけ作り直し、それも失敗したらトレイなしで続ける (ログに残す) |
| Explorer の再起動 | `RegisterWindowMessage("TaskbarCreated")` を受けたらアイコンを作り直す |
| 終了 | 正常終了 / パニック時 (crash ハンドラの経路) に `NIM_DELETE`。異常終了で残った幽霊アイコンは OS がホバーで消すので追わない |
| ポップアップ | **メインウィンドウに所有されない** top-level の popup 窓 (`WS_POPUP`、`WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE` を基本に、キーボード操作のため開いた直後は `SetForegroundWindow` で前に出す)。所有されると owner (メインウィンドウ) のいる仮想デスクトップに縛られ、別のデスクトップで開けないため。描画は v0.4.19 のネイティブモーダル窓と同じく、窓ごとの Direct2D render target に `Canvas` で描く |
| 位置 | `Shell_NotifyIconGetRect` でアイコンの位置を取り、その上 (タスクバーが下のとき) に、作業領域 (`MonitorFromRect` + `GetMonitorInfo`) からはみ出さないように置く。タスクバーが上 / 左 / 右のときもアイコンの内側に。DPI は表示するモニタの DPI |
| 閉じる | `WM_ACTIVATE` で非アクティブになったら閉じる |
| 前に出す | 自分で `SetForegroundWindow` を呼ばない (builder check の訂正: `App` を借りているあいだに呼ぶと `wnd_proc` が再入する)。OS 通知のクリックと同じ `Window::bring_to_front` (`platform/windows/os_notify.rs`、単一インスタンスの「前に出て」のメッセージを **post** する) を使う |

### 5.2 macOS

| 部品 | 方式 |
|---|---|
| アイコン | `NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)`。`objc2-app-kit` は default features で入っているので feature の追加はたぶん要らない。button の image (template) と title (件数) |
| ポップアップ | `NSPanel` (`NSWindowStyleMaskNonactivatingPanel` を基本、`canBecomeKeyWindow` を true にしてキーボードを受ける) を status item の button の直下に置き、中に `CAMetalLayer` を持つ view を置いて描く。描画はシートやオーバーレイと同じく `MetalBackend::new_with_fonts(layer, fonts)` で App の `CoreTextFontLoader` を共有する (`platform/macos/modal.rs`、`app/overlay.rs`)。`MetalBackend::new(layer)` は使わない (`FontHandle` は 1 つの loader の表の添字なので、別の loader だと App の UI フォントが壊れる)。`NSPopover` を使うかは builder に任せる (矢印付きの見た目が気にならなければ配置と閉じる処理が楽) |
| 閉じる | パネルが key でなくなったら (`windowDidResignKey`) 閉じる。Esc |
| 前に出す | OS 通知のクリックと同じ `Window::bring_to_front` を使う。Space をまたぐのは OS の既定動作に任せる |
| Dock | 変えない (noriba は普通のアプリのまま。`LSUIElement` にはしない) |

### 5.3 OS 共通のつなぎ

- `platform` に `StatusItem` の trait 相当 (`update(&StatusSummary, &Palette)`、`set_popup_open(bool)`) を置き、`App` は `sync_status_item` で前回の summary と比べて変わったときだけ呼ぶ。
- ポップアップのクリック / キーは `App` に `StatusPopupEvent::{Activate(TerminalId), OpenNoriba, Close}` として届ける。`Activate` は OS 通知のクリックと同じ `App::on_os_notification_clicked(tid)` (`app/os_notify.rs`) の経路に乗せる (前に出す → モーダルが開いていなければ `set_active_terminal`)。必要なら名前を一般化する (例えば `activate_from_outside`)。新しい経路は作らない。`OpenNoriba` は `bring_to_front` だけ。
- ポップアップの中身のレイアウトと hit test は `noriba-gallery/src/widgets/status_popup.rs` (純粋) に置き、両 OS で同じものを使う。gallery の showcase に 1 画面足す。
- 1,000 行の目安 (#77) を守る: OS ごとの `status_item.rs` が大きくなるなら、アイコンとポップアップでファイルを分ける。

## 6. 変更するファイル (目安)

**noriba-gui**
- `src/state/session_status.rs`、`src/session.rs` (`recompute_status`): `RunBy`。
- `src/app/badges.rs`: 行の ⚙️ / リング、タイルの Agent / Process の点、`running()` の分割。
- `src/app/sidebar.rs`: `SidebarMotion` を Agent のときだけ arm。
- `src/app/mirror_publish.rs`: `WireStatus::AgentWorking`。
- `src/status_summary.rs` (新規、純粋 + tests)、`src/app/status_item.rs` (新規、`sync_status_item` と `StatusPopupEvent` の処理)。
- `src/platform/windows/status_item.rs` (新規)、`wnd_proc.rs` (`WM_NORIBA_TRAY`、`TaskbarCreated`)。
- `src/platform/macos/status_item.rs` (新規)、`Cargo.toml` (`objc2-app-kit` の feature)。
- `src/widget_tree/draw/preview.rs`: カードの ⚙️。

**noriba-gallery**
- `src/widgets/status_badges.rs`: `BadgeKind::Process` (⚙️)。
- `src/widgets/project_rail.rs`: Process の点。
- `src/widgets/status_popup.rs` (新規): ポップアップのレイアウト / 描画 / hit test。
- `src/main.rs` (showcase): ポップアップの画面。

**noriba-messaging**
- `src/mirror/wire.rs`: `WireStatus::AgentWorking`。

**docs / rules**
- `docs/qa/` の新しい manifest (例えば `status-item.toml`) と `sidebar.toml` / `messaging.toml` の追記 (§7)。
- `.agents/rules/invariants.md`: Sidebar (§ Running の意味が Agent / Process に分かれた)、Notifications か新しい節 (トレイのアイコンは summary が変わったときだけ更新、ポップアップは所有されない窓)。
- `docs/history.md`、`CLAUDE.md` の版、`Cargo.toml` の version (tag の前)。

## 7. テストと QA

### 7.1 純粋 (両 OS)
- `recompute_status`: OSC 7501 Working → `Running { Agent }`、OSC 133 C → `Running { Process }`、OSC 7501 active で Idle → `Idle`、7501 が active のあいだに 133 C が来ても Agent / Idle が優先。
- `StatusSummary`: ローカルとリモートの混在、各区分への振り分け、Needs you の順 (待ち始めの古い順)、Other の順、何もしていないシェルが載らない、`hide_body` で 2 行目が既定文、`AgentWorking` のリモートが Agent working に入る。
- アイコンの状態の決定 (Calm / Working / NeedsYou + 件数、`9+`): ⚙️ だけなら Calm。
- `status_popup` (gallery): 区分の見出しと行の rect、空の区分を出さない、`All quiet`、高さの上限とスクロール、hit test (行 / `Open noriba` / 外)、↑↓ の選択の移動。
- `WireStatus` の serde round trip (`AgentWorking`)。

### 7.2 `noriba-gui` の OS 共通 (`App::new_test_app` + `FakePty`)
- 長いコマンド (OSC 133 C のまま) のターミナル: 行のバッジが `Process`、タイルが灰色の点、`SidebarMotion` が arm されない。
- OSC 7501 Working のターミナル: 行がリング、タイルが呼吸、`SidebarMotion` が arm される。
- `StatusPopupEvent::Activate(tid)` で、別プロジェクトのターミナルがアクティブになり、サイドバーのクリックと同じ状態になる。リモートの行も同様。
- `sync_status_item`: summary が変わらないフレームでは platform に何も渡らない。

### 7.3 pixel
- `sidebar-expanded`: ただのプロセスの行 (⚙️) と、灰色の点のタイルを足す。両 OS で bless。
- ポップアップ専用の pixel scene は作らない (Ruling 10)。描画は gallery の `StatusPopup` の RecordingCanvas テスト (STATUS-006) で確かめ、見た目は gallery showcase の Widgets ページの baseline (`widgets-t0`〜`widgets-t5`、3 区分がそろったものと `All quiet`) で見る。

### 7.4 OS 固有の自動テスト (できる範囲で)
- Windows: アイコンの追加 / 更新 / 削除が成功を返す、ポップアップ窓が所有者なしで作られる、位置の計算 (アイコンの rect と作業領域から) を純粋関数にしてテスト。
- macOS (`macos_events`): status item が作られて title が件数になる、ポップアップの panel が開いて閉じる。

### 7.5 手動 (`kind = "manual"`、`reason = "os-event"`、`recheck = "when-touched"`)
- Windows: 仮想デスクトップ 2 で作業中、デスクトップ 1 の noriba の Claude Code が質問 → トレイのアイコンが琥珀 + 件数 → クリックで一覧 → 行をクリックでデスクトップ 1 に移ってそのターミナルがアクティブ。タスクバーが下 / 上、ライト / ダーク、125% / 150% / 200%、Explorer の再起動後にアイコンが戻る。初回はアイコンが `^` の中に隠れるので、ピン留めして再起動後も保たれること。
- macOS: 別の Space で同じ流れ。メニューバーのライト / ダーク、ノッチのある画面でアイコンが隠れたとき (§8)。
- ComfyUI 相当の常駐プロセス (`python -m http.server` などで代用) が動いていても、アイコンが Calm のまま、サイドバーが ⚙️ で静止。

### 7.6 ゲート
- Gate 1 (両 OS の `cargo xtask qa run`)、Gate 2 (whole-branch review)。手動項目は完了条件外 (dogfooding)。

## 8. リスクと既知の制限

1. **Windows 11 の隠れたアイコン**: 新しいトレイアイコンは最初 `^` の中に入る。洋一郎さんに 1 回ピン留めしてもらう前提 (D2 で合意)。ピン留めは exe のパスごと (D18) なので、インストール先を変えたら付け直し。debug / release のビルドもそれぞれ別のアイコン扱いになるが、ふだん使いのインストール版だけピン留めすればよい。
2. **macOS のノッチ**: メニューバーの右側が混んでいるとステータスアイテムがノッチの裏に隠れる。OS の制約なので、manual 項目で確認するだけにする。
3. **所有されないポップアップ窓**: v0.4.19 のモーダル窓は owner 付き。ポップアップは owner なしなので、フォーカスの報告 (`WindowState::focused`、`is_own_window`) に**数えない**こと (ポップアップを開いたことで「noriba にフォーカスがある」にならず、待ちが勝手に終わらない)。
4. **macOS の 2 つ目の Metal 面**: 新しい危険ではない (builder check の訂正)。シートとオーバーレイが既に `MetalBackend::new_with_fonts` で 2 つ目以降の面を持ち、App の font loader を共有している。Windows も `D2dBackend::new_with_fonts` (`platform/windows/modal.rs`) で同じ。ポップアップはこの形に乗る。spike で確かめるのは「メインの窓が hidden のあいだもポップアップの面に描ける」ことだけ。
5. **Codex の作業中が ⚙️** (D9): 知っていて受け入れた制限。Codex が OSC 7501 に対応すれば自然に Agent 側へ移る。
6. **`SessionStatus::Running` を見ている既存のコード**: OS 通知の完了トースト、MainTerminal ヘッダ、`mirror_publish`、ジャンプ、QA のテストなどが Running にパターンマッチしている。`RunBy` を足すと全部のパターンが影響を受ける。意味を変えるのは §3.2 / §3.3 / §4 だけで、それ以外は by を無視して今の意味のままにする。
7. **トレイの件数とサイドバーの数字**: 一致しない (D19)。タイルの数字は ✋ ❓ 🔑 だけ、トレイは ✅ / ❌ とリモートを含む待ちの合計。テストは「トレイの needs_you = ELSEWHERE / CURRENT の行で `attention` を持つものの集合 (ローカル + リモート)」で確かめる。

## 9. 実装の順番 (plan への引き継ぎ)

1. spike: macOS の `NSStatusItem` + `NSPanel` に、メインの窓が別の Space / 最小化のあいだも `new_with_fonts` の面で描けること。Windows の所有されない popup 窓に Direct2D で描けて、別の仮想デスクトップで開けること。Windows のトレイの `guidItem` が exe のパスに縛られる挙動 (別パスの exe が同じ GUID で `NIM_ADD` すると失敗するか)。結果は `docs/superpowers/spikes/`。
2. 状態モデル (`RunBy`)、`WireStatus::AgentWorking`、サイドバー (⚙️ / 灰色の点 / deadline)、pixel の bless。ここまでで #140 の §8-7 が片づく。
3. `StatusSummary` (純粋、tests 先行) とアイコンの状態の決定。
4. gallery の `status_popup` (レイアウト / 描画 / hit test) と showcase、pixel。
5. Windows の `status_item` (アイコン、ポップアップ、位置、前に出す、Explorer 再起動、終了時の削除)。
6. macOS の `status_item`。
7. `App` のつなぎ (`sync_status_item`、`StatusPopupEvent`)、QA manifest、invariants、history。
8. 実機 (両 OS) で手動項目、Gate 1 両 OS、Gate 2。
