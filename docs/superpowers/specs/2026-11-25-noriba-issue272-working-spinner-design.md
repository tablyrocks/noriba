# 設計仕様書: 作業中のエージェントをスピナーで表す

- **Issue**: #272: Sidebar: show a working agent as a spinner so it reads apart from a ready agent
- **ステータス**: 承認済み (2026-11-25)
- **日付**: 2026-11-25
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:ui
- **ブランチ**: `feature/issue-272-working-spinner`

## 1. 背景と課題

洋一郎さんの観察 (2026-11-25):

> AIエージェントが入力待ちを示す青色のドットと、処理中を示す青色の跳ねるアニメーションですが、常に跳ねているわけではないので、パッと見てそれらの区別が付かないんです。

今の作り (コードで確認済み):

- 入力待ち (`StatusDot::AgentIdle`, #177) は青い点で、動かない。
- 処理中 (`StatusDot::Running`, #177 以降) は**同じ色** (`palette.status_running`) の点で、跳ねる。
- 跳ねるのは `BOUNCE_PERIOD` 2400 ms のうち `BOUNCE_HOP` 650 ms だけ (`status_motion.rs:6-8`)。残りの約 73 % は止まっていて、入力待ちと見た目が同じになる。
- ヘッダーとトレイのポップアップの点は、もともと跳ねない (`status_label.rs:106-108`, `status_popup.rs:352-360`)。そのため、この 2 か所では処理中と入力待ちを点で見分ける手段がない (ヘッダーは文言の `Running — Ns` / `Ready` だけが頼り)。

#158 では「状態の印は 1 つの点、動きは跳ねる 1 種類だけ」と決めた。そのときに v0.4.6 のスピナー (処理中) も外している。今回は**処理中に限ってこの方針を見直す**。
理由: 跳ねる動きは「あなたを呼んでいる」という合図であり、ずっと続く状態を表すのには向いていない。作業中は「続いている状態」なので、止まらない別の動き (スピナー) で表すのが筋が通る。

ブレスト中の決定 (ブラウザのモックアップで比較):

| 項目 | 決定 | 決めた人 |
|---|---|---|
| どちらを目立たせるか | 処理中 (B: 常に動く、跳ねるとは違う動き) | 洋一郎さん |
| 動きの種類 | スピナー (薄い輪の上を濃い弧が回る) ※呼吸 / 波紋 / 周回は不採用 | 洋一郎さん |
| コマ数 | 毎秒 15 コマ (66 ms) | 洋一郎さん |
| 出す場所 | 処理中の点が出る全部の場所 (§5.4) | Claude の判断 |
| 動きオフのとき | 止まったスピナー (形で見分けられる) | Claude の判断 (モックアップで提示) |

## 2. ゴールと非ゴール

### ゴール

1. 作業中のエージェント (`StatusDot::Running`) を、**常に回り続けるスピナー**で描く。どの瞬間を切り取っても、入力待ち (塗りつぶしの青い点) と形で見分けられること。
2. スピナーは、跳ねる動き (許可待ち / 完了 / エラー) とは見た目も動き方も違うこと。
3. 回転は毎秒 15 コマ、0.9 秒で 1 周する。
4. `[sidebar] motion = false` のときは、止まったスピナーを描く。

### 非ゴール

- 状態の判定 (OSC 7501 / OSC 133 / wait の種類) や順位を変えること。
- 許可待ち・完了・エラーの跳ね方を変えること (`BOUNCE_*` は不変)。
- トレイのアイコン (`compose_tray_icon`) と macOS メニューバーの「●」を変えること。どちらも静止画で、アプリ全体を集約した表示なので今回は対象外。
- 普通のプロセス (`StatusDot::Process`, 灰色) と、コマンドの失敗 (`Failed`) の見た目を変えること。
- #152 (動きオフ時のスピナー tick を ambient に載せる件)。名前は似ているが、別の件。

### アンチゴール (動いても失敗とみなす)

- 処理中のスピナーが、一瞬でも塗りつぶしの点に見えること (今回の問題そのもの)。
- 何も回っていないのに 66 ms ごとに描き直し続けること。たとえば、入力待ちしかいない、ウィンドウが隠れている、動きがオフ、など。
- スピナーのせいで、跳ねる点のフレーム予定 (休み中は描かない、#158) が崩れること。
- rail のタイル、行、カードの中で、スピナーが枠や切り抜き (clip) からはみ出すこと。

## 3. アーキテクチャとアプローチ検討

### 見た目と場所 (決定済み)

スピナーの描き方は §5.1、出す場所は §5.4。ここで比べるのは**フレームの回し方**だけ。

### 案 1: 新しい締め切り `DeadlineKind::Spin` を足す (推奨)

- スピナーが画面にある間は、`Spin` を `now + 66 ms` で予約し続ける (非 ambient)。
- 跳ねる点の `Bounce` とは独立させる。両方あれば、先に来る方の予定でフレームを描く。描くたびに、両方の位相を時刻から計算し直す。
- 電池で後ろに回っているとき (`motion_frame_interval_ms == MOTION_FRAME_DEFERRED_MS`) は、今の跳ねる動きと同じように `Spin` を外し、ambient の `SidebarMotion` (250 ms) に乗せて飛び飛びに回す。
- 利点: 「跳ねる点は休み中に描かない」という #158 の規則に手を入れずに済む。テストも「回るものがあれば Spin、跳ねるものがあれば Bounce」と分けて書ける。
- 欠点: `frame_deadlines.rs` の match / 配列 (arm / disarm / rendered / deadline_of / earliest) に 1 つずつ足す手間がある。

### 案 2: 既存の `Bounce` 締め切りに相乗りする

- `next_bounce_frame` を `min(次の跳ねるフレーム, now + 66 ms)` に変え、`tree_has_bounce` を「動くものがある」に広げる。
- 利点: 締め切りの種類が増えない。
- 欠点: `Bounce` という名前と「休み中は描かない」という不変条件の意味が変わってしまい、#158 / #177 のテストや QA の説明を広く書き直すことになる。

### 案 3: ambient tick に載せる

- `SidebarMotion` のように ambient の格子に載せる。
- 欠点: ambient の間隔は 100 ms / 250 ms で、15 コマ (66 ms) を出せない。決定と食い違う。**不採用**。

**推奨: 案 1。** 不変条件の境目がはっきりしていて、決めた 15 コマをそのまま実現できるため。

## 4. セキュリティ影響度判定

- Named Pipe / UDS / DACL: 触らない。
- シェル実行・引数・環境変数: 触らない。
- 暗号・メッセージング: 触らない (`WireStatus` は不変、`MIRROR_VERSION` も 1 のまま)。
- WebView へのファイル公開や外部リソースの読み込み: なし。
- リンクのパス解決 / OSC 8 / OSC 7501 の解釈: 変えない (描き方だけを変える)。

**Security Review: Not Required**

## 5. 詳細設計

### 5.1 スピナーの見た目 (`noriba-gallery`)

モックアップ `running-motion.html` の案 B と `spinner-fps.html` の 15 コマ案に合わせる。

| 要素 | 値 |
|---|---|
| 外径 | 9 px (今の点は 8 px。輪にすると細く見えるので 1 px 大きくする) |
| 線の太さ | 2 px (中心線の半径 3.5 px) |
| 下地の輪 | 点と同じ色で alpha 0.25 の完全な円。`stroke_rounded_rect` (角の半径 = 半径) で描く |
| 弧 | 点と同じ色で alpha 1.0、90° の弧。`stroke_arc` で描く |
| 回転 | 時計回り。`SPIN_PERIOD` 900 ms で 1 周。弧の始まりの角度 = 位相 × 360° (位相 0 = 12 時の位置から) |
| 色 | 今の `StatusDot::Running.color(palette, surface)` のまま (Panel / TerminalHeader を使い分ける) |

- 下地の円を `stroke_arc` の 360° で描かない理由: D2D の `AddArc` は、始点と終点が同じだと何も描かないことがある。
- `primitives/spinner.rs` の `Spinner` を使い回す。描く弧の角度と線の太さをフィールドにして、ギャラリーの `spinner` スナップショットは今の値 (270° / 1.5 px) を渡し続ける (ベースラインは変えない)。`Spinner::color` は RGBA のバイト値なので、`Rgb` から変換する小さな関数を足す。モジュール先頭のコメントは、v0.4.6 の説明から今回の用途に書き換える。

### 5.2 状態ごとの動き (`status_badges.rs` / `status_motion.rs`)

- `StatusDot::bounces()` から `Running` を外す: Waiting / Done / Error だけを true にする。
- `StatusDot::spins()` を新しく足す: `Running` だけを true にする。
- `status_motion.rs` に `SPIN_PERIOD = 900 ms` と `SPIN_FRAME = 66 ms` を足す。
- 動きの状態を表す型に、回転の位相を足す: `RowMotion { bounce, spin }`、`RailMotion { bounce, spin }`。プレビューカードと、ヘッダーのラベルにも同じ形で渡す。
  - 回転の位相は `AnimationState::motion_origin` から `SPIN_PERIOD` で計算する: `motion_phase(now, SPIN_PERIOD)`。
  - 動きがオフのとき、回転の位相は `None` にする。
- `draw_status_dot` は唯一の描画口のまま (#158 の不変条件)。`dot.spins()` のときは、点ではなくスピナーを描く。
  - 位相が `None` なら位相 0 で描く (= 止まったスピナー)。
  - 跳ねる位相は、`bounces()` が true の点にだけ効く (今と同じ)。
  - 回転の位相は `appeal` に左右されない。今の行は「appeal のある行にだけ位相を渡す」(`terminal_list_item.rs:366-368`) が、作業中の行は必ず appeal なので、偶然そろっているだけ。回転の位相は、動きがオンなら必ず渡す。
  - 引数の形は、実装する人が決めてよい。たとえば `Option<MotionPhase>` を、跳ねると回るの 2 つを持つ小さな構造体に置き換える、など。
- rail のタイルは、点を自分で描いている (`project_rail.rs:644-670`)。Running のときは、12 px の halo の上にスピナーを描く。スピナーは跳ねないので `RAIL_HOP_SCALE` は関係しない。色は今と同じく `RailStatusIndicator::dot()` → `StatusDot::color(Panel)` から取る。
  - 形は共通の描画関数 (§5.1) を呼んで描く。不変条件の文言は、「8 px の点の形は `bounced_dot_bounds` と、作業中は共通のスピナー描画から取る」に直す。

### 5.3 フレームの予定 (`noriba-gui`、案 1)

- `DeadlineKind::Spin` を足す。非 ambient で、`frame_deadlines.rs` の match と配列すべてに足す。
- `sync_status_motion_deadline` (`app/sidebar.rs`) を、次の表のように広げる:

| 条件 | Bounce | Spin | SidebarMotion |
|---|---|---|---|
| 動きオフ、または回るものも跳ねるものもない | 外す | 外す | 外す |
| 後ろに回っている (電池 + オプトイン) | 外す | 外す | 250 ms の ambient で予約 (跳ねる・回るの両方をここで進める) |
| 通常で、跳ねるものがある | `next_bounce_frame` | — | 外す |
| 通常で、回るものがある | — | `now + SPIN_FRAME` | 外す |

- 上の表の 2 行目の「回るものがある」かどうかは、`tree_has_spin(tree)` で調べる。次のどれかに作業中のエージェントの点があれば true:
  - パネルの行 (今いるプロジェクト / ほかのプロジェクト)
  - rail のタイル
  - 表示中のカルーセルのカード
  - メイン端末のヘッダーのラベル
- 締め切りが来ていたら `note_external_change()` で全面を描き直す (今の `Bounce` / `SidebarMotion` と同じ)。
- `tree_has_bounce` は、跳ねる点 (`StatusDot::bounces()`) だけを数えるように絞る。
  - 今は行やカードの `appeal` を見ているだけなので、作業中の行 (`row_appeals` で `appeal` = true) も「跳ねる」と数えてしまう。
  - 絞らないと、作業中しかいないときにも `Bounce` が予約されてしまう。
  - `row_appeals` と `appeal` の意味は変えない。ほかの読み手がいるため。
- ウィンドウが隠れているときの扱いは `Bounce` と同じ: Phase B が走らない。戻ったときの最初のフレームで予約し直す。
- フレームの量の見込み (作業中のエージェントがいる間):
  - 今: 2400 ms ごとに約 20 枚 (毎秒約 8 枚)。
  - 今回: 毎秒 15 枚。
  - Windows は毎回全面描画、macOS は締め切りが来たフレームを全面で描く。
  - §6 で実測して、Gate 2 で報告する。

### 5.4 出す場所

| 場所 | 今 | 今回 |
|---|---|---|
| サイドバーの行 (`TerminalListItem`) | 跳ねる点 | 回るスピナー |
| プレビューカード | 跳ねる点 (header 用の色) | 回るスピナー (header 用の色) |
| rail のタイル | 跳ねる点 (hop は半分) | halo の上で回るスピナー |
| メイン端末のヘッダーのラベル | 止まった点 + `Running — Ns` | 回るスピナー + 同じ文言 |
| トレイのポップアップの「Agent working」行 | 止まった点 | **止まったスピナー** (位相 0) |
| リモート端末のヘッダー | Running は出ない (`remote_status_label` は Idle を渡す) | 変えない |
| トレイのアイコン / macOS メニューバーの「●」 | 止まった点 | 変えない (非ゴール) |
| ギャラリー `status_marks_section` | 止まった点 | 決まった位相のスピナー |

- ヘッダーとポップアップは Claude の判断。
- ヘッダー: 今のルールは「ヘッダーの点は跳ねない」だが、スピナーは呼ぶための演出ではなく状態を表す形なので、ヘッダーでも回す。行やカードが回っている間はどのみちフレームを描いているので、ヘッダーだけのために増えるのは、サイドバーを閉じてカルーセルも隠しているときだけ。
- ポップアップ: 別の描画先で、アニメーションの時計を持たない (`status_item.rs`)。時計を足すのは割に合わないので、形だけをそろえる。
- リモートの作業中 (`WireStatus::AgentWorking`) は、行・カード・タイルでは今と同じく Running として扱うので、そこでは回る。

### 5.5 プラットフォーム差

- Windows (D2D):
  - `stroke_arc` はパスジオメトリなので、アンチエイリアスが効く。
  - 描画は毎回全面。
- macOS (Metal):
  - `stroke_arc` は 24 分割の三角形の帯で、AA のふちがない。9 px の大きさだと粗く見える心配がある。
  - Retina (2 倍) では許容範囲と見込むが、実機で目視する (§6)。粗すぎたら、Metal 側で分割数を増やす。
  - partial redraw は、締め切りが来ていれば全面にするので、`Bounce` と同じ扱い。

### 5.6 ルールとドキュメント

`.agents/rules/invariants.md` を次のように更新する:

- **Status Marks (#158)**: 作業中のエージェントは、`draw_status_dot` が描くスピナーになる。rail のタイルは、共通のスピナー描画を使う。
- **Sidebar Motion (#140)**: `Spin` 締め切りを足す。`tree_has_bounce` は、跳ねる点だけを数える。
- **#144 / #177**: 「running agent bounces since #177」を「spins since #272」に直す。「the main header dot never bounces」は残し、「作業中のスピナーはヘッダーでも回る」を足す。

古いコメントも直す: `app/sidebar.rs:113-123` / `:177-181` の「a running dot never moves」。

## 6. 検証戦略

### 単体テスト (TDD、`noriba-gallery`)

- `Running.spins()` が true になり、`bounces()` は false になる。ほかの点は `spins()` が false になる。
  - 今のテスト `waits_and_running_bounce` と `running_bounces_and_agent_idle_stays_still` を書き換える。
- `draw_status_dot(Running, …)` が、下地の輪 (`StrokeRoundedRect`、alpha 0.25) と 90° の弧 (`StrokeArc`) を記録する。
  - `stroke_arc` の角度 0 は 3 時の方向 (D2D / Metal とも `cos`, `sin`)。12 時から始めるため、始点は `位相 × 2π − π/2` にする。
  - 位相が `None` なら、始点は `−π/2` (12 時) になる。
- 行・カード・タイルで、Running は位相によって弧の向きだけが変わり、ほかの描画は変わらない。今の「a bouncing … moves only its dot」系のテストを書き換える。
- rail のタイルで、スピナーが clip の中に収まる (`the_hop_stays_inside_the_list_clip` と同じ考え方)。
- `SPIN_PERIOD` と `SPIN_FRAME` の値。

### 結合テスト (`noriba-gui`, `app/tests/sidebar_motion.rs` ほか)

- 作業中のエージェントがいると `Spin` が `now + 66 ms` で予約され、`Bounce` は予約されない。
  - 今のテスト `a_running_agent_arms_bounce_motion_deadline` と `an_agent_working_arms_bounce_while_standby_arms_nothing` を置き換える。
- 入力待ちしかいないなら、どちらも予約されない。
- 跳ねるものと回るものが同時にあるときは、両方が予約される。
- 動きがオフなら、何も予約されない。
- 後ろに回っているときは、`SidebarMotion` (250 ms) だけが予約される。
- 締め切りが来たフレームは全面で描かれる。
- 隠れた後の最初のフレームで、予約し直される。
- サイドバーを閉じてカルーセルも隠していても、ヘッダーが作業中なら `Spin` が予約される。
- `badges_tests.rs` / `remote_tree.rs`: `appeal` の意味は変えない。リモートの AgentWorking も回る。

### ピクセル / ギャラリー

- `pixel_snapshots.rs` の作業中の行 (SIDEBAR-011) は、位相 0 のスピナーになる。`cargo xtask qa bless` で更新し、差分を目で確かめる。
- ギャラリーの `status_marks_section` と `status_popup_section` を、スピナーの表示に更新する。

### 負荷の実測

- `NORIBA_FRAME_STATS=1` で、作業中のエージェント 1 つ (サイドバーを開いた状態) のフレーム数と CPU を、今 (main) と比べる。
- 結果は Gate 2 で報告する。目安: 毎秒 15 枚前後で、それ以上に増えていないこと。

### QA マニフェスト

更新する項目:

| ファイル | 項目 |
|---|---|
| `docs/qa/sidebar.toml` | SIDEBAR-011 / 021〜029 のうち、Running の動きを述べているもの (022, 024, 026, 028, 029 ほか) |
| `docs/qa/status-marks.toml` | MARKS-002 / 005 / 007 / 008 |
| `docs/qa/status-item.toml` | STATUS-001 / 002 / 004 |

あわせて、「作業中は回るスピナー」「止まった入力待ちと形で区別できる」「動きオフでは止まったスピナー」「`Spin` の予約」の各項目を足す。登録は `noriba-qa-manifest` の手順に従う。

### 実機確認 (任意。Gate の条件にはしない)

- Windows / Mac で、Claude Code が作業中の行と待機中の行を並べて、パッと見て区別できるか。
- Mac の 9 px スピナーの粗さを目で見る。

### ファイルサイズ

- `preview_card.rs` (990 行) は 1,000 行を超えやすい。超えるなら、テストを `preview_card_tests.rs` に出す (振る舞いは変えない)。
- `lifecycle/test_support.rs` (1007 行) は、すでに超えている。触る場合は増やさない。

## 7. レビューと承認ゲート

- [ ] 洋一郎さんによるこの仕様書のレビューと承認
- 承認後: 仕様書をコミット → `noriba-plan` で実装計画を書く
- 完了条件: Gate 1 (両 OS の自動 QA) + Gate 2 (レビュー、負荷の実測の報告を含む)
