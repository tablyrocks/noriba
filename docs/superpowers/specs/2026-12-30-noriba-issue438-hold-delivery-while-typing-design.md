# 設計仕様書: 人が入力している端末への配信を待たせる

- **Issue**: #438: msg: hold an incoming message while a person is typing in the terminal
- **ステータス**: 承認済み (2026-12-30)
- **日付**: 2026-12-30
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:messaging, area:input, area:ui

## 1. 背景と課題

`noriba-cli msg send` で届いたメッセージは、宛先の端末に貼り付けとして書き込まれる (ADR 0023)。人がその端末で入力している途中でも貼られるので、打ちかけの文字とメッセージが入力行で混ざる。`--auto-enter` で参加している端末では、その後の Enter が両方を 1 つの入力として送信する。

配信キュー (#288) は配信どうしを離すだけで、人の入力は見ていない。

spike ([`2026-12-30-issue-438-typing-hold-spike.md`](../spikes/2026-12-30-issue-438-typing-hold-spike.md)) で次を確かめた。

- Claude Code、Codex CLI、Antigravity CLI (`agy`) の 3 つとも、Windows と macOS の両方でこの混ざりが再現する (spike 3.1、3.7)。
- 入力欄が空かどうかは相手のプログラムの中にしかない。Ctrl+C、Enter、カーソルの位置は、どれも単独では「空になった」の証拠にならない (spike 3.2、3.3、3.5)。
- 3 つの CLI とも OSC 7501 を出していて、送信の Enter から `working` までは 15〜110 ms だった。空の入力での Enter ではイベントが来ない (spike 3.4、3.7)。

この仕様は軽減策である。混ざりをなくす保証はしない (2 の非ゴール、5.8)。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. OSC 7501 を出している端末で、人が入力を始めてから送信するまでの間、その端末への配信を待たせる。
2. 待たせたせいでメッセージが消えることがないようにする。
3. 待っていることを、その端末のヘッダーとサイドバーで分かるようにし、手動で届けられるようにする。
4. UI スレッドを止めない。
5. CLI ごとの特別扱いをしない (ADR 0023 の「相手のプログラムを見分けない」を保つ)。

### 非ゴール

- 混ざりをなくす保証。時間切れで届けた時点で文字が残っていれば混ざる。
- OSC 7501 を出していない端末 (古い版の CLI、普通のシェル) の判定。今までどおりすぐ配信する。
- 貼り付けと Enter の間に人が打ったキーの扱い (Issue の項目 5)。別の Issue にする。
- 作業中や質問中の端末への配信を待たせること (#172 の残り)。
- 待ちの状態を他の PC のサイドバーに出すこと。通信の形式は変えない。
- 時間切れの長さの設定項目。固定値にする。
- 受信箱を設けてエージェントが取りに行く方式 (Pull 型)。検討した結果、今回は採らない (3.1)。

## 3. アーキテクチャとアプローチ検討

### 3.1 方式: Push 型のまま待たせる

| 案 | 内容 | 評価 |
|---|---|---|
| A (採用) | 今の貼り付け方式のまま、人の入力がある間は配信を待たせる | 変更が小さい。保証はできないが、普通の流れ (打つ → 送信する) の混ざりは防げる |
| B | 受信箱を設け、エージェントが自分で取りに行く | 混ざりは原理的に起きない。待機中のエージェントを打ち込まずに起こす方法が CLI ごとに違い、サンドボックス内のエージェントは IPC に届かない (#440)。範囲が大きい |
| C | 画面やカーソルから入力欄の中身を読む | spike 3.5 のとおり証拠にならない。CLI の更新で壊れる |

Yoichiro が軽減の方向を選んだ (2026-12-30)。

### 3.2 判定の置き場所

| 案 | 内容 | 評価 |
|---|---|---|
| 1 (採用) | `Session` に入力の台帳を持つ。`sync_deliveries` が台帳から「いつまで待つか」を求め、`TerminalQueue::step` に渡す | 判定と配信が分かれ、それぞれ単体でテストできる。キューの既存の決まりに手を入れない |
| 2 | `TerminalQueue` の中に 2 つ目の Gate として入れる | キューは配信があるときしか存在しない。全端末に空のキューを持たせる変更が要り、「空になったら消える」作りが崩れる |
| 3 | キューの手前に待たせる専用の置き場を作る | 上限、端末の終了、参加をやめたときの破棄を二重に持つことになる |

## 4. セキュリティ影響度判定 (Security Impact Assessment)

**Security Review: Required (Areas: メッセージングの配信キュー、PTY への書き込み、リモート入力)**

確認する基準:

1. 待たせている間も、貼る直前の前提の確認 (参加中か、auto-enter か、画面を共有しているか) は今までどおり行われる。待っている間に `msg leave` した端末には貼られない。
2. 貼り付け済みのメッセージの Enter は必ず書く、という決まり (ADR 0023 の S2) は変えない。待たせるのは貼る前だけ。
3. メッセージの本文と送り主は、ログにも、待ちの表示にも出さない。出すのは件数だけ。
4. ためておける量に上限があり (5.4 のたまりすぎ: 8 件または 128 KiB)、入力が止まれば時間切れで届く (5.3)。時間の絶対的な上限はない。リモートの相手がキーを送り続けると、8 件に満たない配信は、相手が止めるか `Deliver` が押されるまで待たされうる (5.8)。
5. 新しい IPC の操作、通信の形式、暗号の扱いは足さない。
6. サニタイズ (`sanitize_content`) と bracketed paste の扱いは変えない。

## 5. 詳細設計

### 5.1 入力の台帳 (`InputLedger`)

新しいファイル `crates/noriba-gui/src/session_input_ledger.rs` (`session.rs` の隣) に、時刻を引数で受け取る純粋な型を置く。`Session` が 1 つ持つ。

```rust
pub(crate) struct InputLedger {
    /// Text may sit on the program's input line.
    present: bool,
    /// When the last input that sets `present` was written.
    last_input_at: Option<Instant>,
    /// An Enter written while `present`; a `working` that follows within
    /// `SUBMIT_WINDOW` clears `present`.
    enter_at: Option<Instant>,
}
```

| 出来事 | 台帳の動き |
|---|---|
| Enter 以外の入力を PTY に書いた | `present = true`、`last_input_at = now`、`enter_at = None` |
| Enter を書いた、`present` が false | 何もしない (Enter は文字を足さない) |
| Enter を書いた、`present` が true、OSC 7501 の状態が `working` | `present = false` (作業中の Enter は入力欄を空にする。spike 3.4) |
| Enter を書いた、`present` が true、それ以外の状態 | `enter_at = now` |
| OSC 7501 の `working` が来た、`enter_at` から `SUBMIT_WINDOW` 以内 | `present = false`、`enter_at = None` |
| OSC 7501 の `working` が来た、それ以外 | 何もしない |
| OSC 7501 の対象でなくなった (`state=clear`、シェルのプロンプトに戻った、端末が終了した、再接続した) | 初期状態に戻す |
| OSC 7501 の対象になった (それまで false の状態で、`clear` 以外のイベントが来た) | 初期状態に戻す |

- `SUBMIT_WINDOW` は 1 秒。実測の最大は 110 ms (spike 3.4)。窓を設けるのは、送信にならない Enter (`agy` の補完、Codex CLI の案内の選択) の後に、別の理由で `working` になった場合を誤って解除しないため。
- Ctrl+C、Ctrl+U、Backspace、Esc は「Enter 以外の入力」で、`present` を立てるだけ。下ろさない (spike 3.2)。
- 台帳は `Session::osc7501_active` が false の間も記録を続ける。待たせるかどうかの判断のときにだけ `osc7501_active` を見る (5.3)。ただし、OSC 7501 の対象になった時点で記録は捨てる。プログラムが名乗る前に打たれた文字は、ふつうはそのプログラムを起動したシェルに打たれたものだからである。

### 5.2 入力を記録する場所

人の入力が PTY に書かれる場所で台帳を更新する。`note_user_input` とは別の呼び出しにする (`note_user_input` はマウスの操作でも呼ばれ、注意の状態を変える役目を持つ)。

| 場所 | 種類 |
|---|---|
| `app/input/keyboard.rs` のキーの送信 (`send_key_to` の経路。リモートの返信パネルからのキーもここを通る。リモートの `PageUp` / `PageDown` は除く) | 修飾なしの Enter は「Enter」、それ以外は「Enter 以外」 |
| `app/input/keyboard.rs` の `commit_composition` (IME の確定) | Enter 以外 |
| `app/input/dnd.rs` の `paste_into` (人の貼り付け、ドロップ、サイドバーの一覧の行の挿入ボタン、配信の貼り付け) | Enter 以外 |
| `app/deliveries.rs` の `write_enter` (配信の Enter) | Enter |

- マウスの操作 (`app/input/mouse.rs`) は記録しない。マウス追跡中のアプリへのクリックは入力欄に文字を入れない。
- フォーカスの通知 (focus report) と端末からの応答 (DSR などへの返事) も記録しない。人の入力ではない。
- リモートのスクロール (`InputKey::ScrollUp` / `ScrollDown`) は PTY に書かないので記録しない。
- リモートの `PageUp` / `PageDown` は PTY に書くが記録しない。表示を読むためのキーで、相手の配信を待たせないためである。手元のキーは今までどおり記録する。
- 配信の貼り付けも「Enter 以外」として記録する。Enter 付きの配信は、その Enter と `working` で解除される。Enter なしの配信 (auto-enter なしの参加、`--no-enter`) は入力欄に文字を残すので、次の配信は待つ。#291 (Enter なしの文が次の配信で一緒に送信される) の軽減にもなる。

### 5.3 待たせる条件と解除

`sync_deliveries` は端末ごとに「待つ期限」を求めて `TerminalQueue::step` に渡す。今の `bracketed` と同じ渡し方にする。

```rust
pub(crate) fn step(&mut self, now: Instant, alive: bool, bracketed: bool, hold_until: Option<Instant>) -> Step
```

待つ期限 (`hold_until`) の求め方:

| 条件 | `hold_until` |
|---|---|
| `osc7501_active` が false | `None` (待たない) |
| その端末で IME の変換中 (アクティブな端末で、モーダルがなく、返信欄にフォーカスがない) | `now + HOLD_TIMEOUT` |
| 台帳の `present` が true | `last_input_at + HOLD_TIMEOUT` |
| それ以外 | `None` |

- `HOLD_TIMEOUT` は 3 分。最後の入力から数える。入力のたびに延びる。
- `step` の中の順番: 終了した端末の破棄 → 保留中の Enter (`enter_due`) → 起動待ち (`StartupGate`) → **入力待ち** → 次の貼り付け。保留中の Enter は入力待ちより前にあるので、貼り付け済みのメッセージの Enter は待たされない。
- 入力待ちの間は `Step::Wait(hold_until)` を返す。起こすのは既存の `DeadlineKind::Delivery`。
- 解除は次のどれか:
  1. 台帳の `present` が下りた (送信が確かめられた)。次の `sync_deliveries` で `hold_until` が `None` になる。
  2. 時間切れ (`now >= hold_until`)。
  3. 手動の「届ける」 (5.5)。
  4. たまりすぎ (5.4)。
- OSC 7501 のイベントの処理は、同じフレームの `sync_deliveries` より前に行う (順番は plan で実コードを確かめて固定する)。

### 5.4 たまりすぎたら届ける

キューの上限 (`MAX_QUEUED_DELIVERIES` 16 件、`MAX_QUEUED_BYTES` 256 KiB) に達してから解除すると、たまった分を届けている間に届いた次の 1 件が入らずに消える。そこで半分で解除する。

- `HOLD_RELEASE_DELIVERIES` = 8 件、`HOLD_RELEASE_BYTES` = 128 KiB。
- `push` の後にどちらかに達していたら、キューに「入力待ちをやめた」印 (`hold_released`) を立てる。
- 待っている配信がある間に `push` が上限で断られたときも、同じ印を立ててキューを進め、もう一度だけ `push` する。2 回目の結果を返す。
- 印は、待っている配信がなくなる (最後の 1 件を貼る、または捨てる) まで残る。最後に貼った配信の Enter を待つ間はキューが残るので、印はキューより先に消えることがある。そのあとに届いた配信は、また待つ。
- 手動の「届ける」も同じ印を立てる。
- 上限そのもの (16 件、256 KiB) は変えない。待っている配信がないときに、あふれた配信を断る動きも変えない。

### 5.5 表示と操作

待っている件数は `App` がフレームごとに求める (キューがあり、入力待ちで止まっているときの `held_len()`)。件数が変わったときは、何も書き込んでいなくても再描画を頼む。

**ヘッダー (その端末を表示しているとき)**

- 閉じるボタンの左に、アイコン 1 つとボタン 1 つを出す。文字はボタンのラベルだけにする。
- アイコン: 砂時計 (`IconName` に足す。Material Symbols の `hourglass_top`)。
- ボタン: `Deliver` のピル。終了した端末の `Reconnect` / `Close` (#213) と同じ見た目の部品を使う。
- 砂時計も `status_badges::draw_mark` を通して描く。
- ツールチップ (#238 の仕組み): アイコンとボタンに `N message(s) waiting for your input`。本文と送り主は出さない。件数が 0 のときは出さない。
- 待ちがある間、プレビューのボタンは砂時計の左に移る。
- ボタンを押すと、その端末のキューに `hold_released` を立てて `sync_deliveries` を呼ぶ。
- `MainTerminalContainer` に `held: Option<usize>` を足す。`None` のときヘッダーの配置は今と変わらない。
- リモートの端末、終了した端末のヘッダーには出さない。

**サイドバーとプレビューのカード**

- 待ちがある端末は、メッセージングの印 (`BadgeKind::MsgAutoEnter` の ⚡、`MsgManual` の ⏸) の代わりに `BadgeKind::MsgHeld` (砂時計) を出す。
- 印は `status_badges::draw_mark` を通して描く (#158 の決まり)。
- ローカルの端末だけ。他の PC の端末の行には出さない (通信の形式を変えない)。

**キーボード**

- ショートカットは足さない。届けたいときは Enter で送信するか、ボタンを押す。

### 5.6 プラットフォーム

台帳、キュー、表示はどれも OS に依らない共有のコード (`noriba-gui` の `app`、`session`、`noriba-gallery`) に置く。Windows と macOS で分かれる処理はない。IME の変換中かどうかは、既存の `App::composition()` を使う。

### 5.7 変わる文書

- `docs/guide/en/messaging.md`、`docs/guide/ja/messaging.md`: 入力中は配信が待つこと、3 分の時間切れ、表示と `Deliver` ボタン、OSC 7501 を出す端末だけが対象であること。
- `skills/noriba-messaging/SKILL.md`: `msg send` の「delivered」は受け手の noriba が受け取ったという意味で、受け手の人が入力中なら貼られるのが遅れること (入力が止まってから 3 分で届く)。
- `.agents/rules/invariants.md` §13: 入力待ちは、Delivery Queue の項とは別の「Input Hold」の項にする。
- ADR (7 を参照)。

### 5.8 分かっている限界

- 打った文字を手で消した後は、時間切れか次の送信まで「入力あり」のままになる。その間に届いたメッセージは、最後の入力から 3 分まで待つ。
- 時間切れ、たまりすぎ、手動の「届ける」で届けた時点で文字が残っていれば混ざる。
- エージェントが最初の状態を知らせる前に先打ちした文字は守られない (OSC 7501 の対象になった時点で記録を捨てる。5.1)。
- Enter の後 1 秒以内に、送信とは別の理由で `working` が来ると、文字が残っていても解除される。
- `working` が 1 秒より遅れると、送信しても「入力あり」のままになり、時間切れまで待つ。
- 時間の絶対的な上限はない。3 分は入力のたびに数え直し (リモートのキーも含む)、IME の変換は続く間ずっと待たせる。
- OSC 7501 を出していない端末では何も変わらない。
- 上限で断られて待ちを解除しても、Enter 付きの配信はすぐには 1 件しか貼れない。2 件以上が待っていると、残りの分のせいで大きな次の 1 件が断られることがある。
- 待たせているリモートの返信も、公開側が受け付けた時点で相手には「届いた」と返る。後から出た別の質問に、その返信が答えになることがある。端末の待ちの印は、返信を書き込むまで残す。
- 役割を指定したメッセージは、届いた時点でだけ役割を確かめる。待っている間に端末が別の役割で参加し直しても、そのまま書き込む。
- OSC 133 の統合がないシェルで、プログラムが `state=clear` を出さずに終わると、OSC 7501 は有効のまま残る。そのシェルで打つと、最後のキーから 3 分まで配信が待つ。

## 6. 検証戦略

### 6.1 単体テスト

- `InputLedger`: 5.1 の表の各行。spike の場面を名前にしたテスト (Ctrl+C では下りない、空の入力の Enter では立たない、補完の Enter の後に遅れて来た `working` では下りない、作業中の Enter で下りる)。
- `TerminalQueue::step`: 入力待ちの間は貼らない、期限で貼る、保留中の Enter は入力待ちでも書く、起動待ちが先、8 件または 128 KiB で解除、`hold_released` は待っている配信がなくなるまで続く。

### 6.2 App のテスト (`FakePty`、`app/tests/delivery_gate.rs` と同じ形)

- 文字を打った後にメッセージが届いても貼られない。Enter と `7501;state=working` の後に貼られる。
- OSC 7501 を出していない端末では、文字を打った後でもすぐ貼られる。
- 待っている間に `msg leave` すると、待っていたメッセージは破棄される (前提の確認が今までどおり働く)。
- リモートのキー (`InputAction::Key`) の後に届いた返信の文章が待つ。
- Enter なしの配信の後に届いた次の配信が待つ。
- `Deliver` の操作で貼られる。
- 待ちの件数が、ヘッダーの `held` とサイドバーの `MsgHeld` に出る。

### 6.3 noriba-gallery

- ヘッダーの砂時計と `Deliver` ボタン、`BadgeKind::MsgHeld` をショーケースに足し、実装の前に見た目を確かめる。

### 6.4 QA マニフェスト

- `docs/qa/messaging.toml`: 入力待ち、解除の 4 つのきっかけ、OSC 7501 のない端末の対象外。
- `docs/qa/status-marks.toml`: `MsgHeld` の印。
- 手動の項目: 実物の Claude Code、Codex CLI、`agy` で、入力中に届いたメッセージが送信の後に貼られること (Windows、macOS)。

### 6.5 両 OS

`cargo check-win`、`cargo check-mac`、`cargo test --workspace`。

## 7. ADR の要否

- **ADR 0051 (新規)**: 「配信は、OSC 7501 を出している端末で人の入力がある間は待つ。解除は Enter の後の `working`、時間切れ、手動、たまりすぎ」。退けた案: 受信箱 (Pull 型)、画面やカーソルの照合、Enter や Ctrl+C だけでの解除。
- **ADR 0023 に「Later changes」を足す**: これまでは人が入力中でも貼っていた (「Remaining limits」には書かれていない)。OSC 7501 を出す端末では、未送信の入力がある間は待つようになる。
- **ADR 0027 に「Later changes」を足す**: Codex CLI 0.180.0 は OSC 7501 を出している (spike 3.4)。「Codex CLI は出さない」の記述は古い。

## 8. レビューと承認ゲート

- [x] Yoichiro のレビューと承認 (2026-12-30)
- [ ] セキュリティの基準 (4) の確認は、実装後のレビューで行う

## 9. 実装中に変えた点 (2026-12-30)

- OSC 7501 の対象になった時点で台帳を捨てる。起動前にシェルへ打った文字で待たないようにするためで、代わりに最初の状態の前の先打ちは守らない (5.1、5.8)。
- 「待たない」印は、キューが消えるまでではなく、待っている配信がなくなるまで残す。Enter 待ちで残ったキューに次の配信が届いても、待たせるためである (5.4)。
- 表と表示の説明を実装に合わせた: 一覧の行の挿入ボタン、記録しない書き込み、砂時計の描き方、件数 0 の扱い、ボタンの位置、再描画 (5.2、5.5)。
- レビューで分かった点: 待たせる時間に絶対的な上限はない (4 の基準 4、5.8)。上限を設けるかどうかは未決で、Yoichiro の判断を待つ。
- セキュリティレビューの後に変えた点:
  - F2: 上限で断られた配信は、待ちを解除してもう一度だけ入れる (5.4)。
  - F3: リモートの返信は、書き込んだ時点で端末の待ちの印を消す (5.8)。
  - N2: リモートの `PageUp` / `PageDown` は入力として記録しない (5.2)。
- F1 は未対応: エージェント向けに待たせたメッセージは、エージェントが終了すると Enter 付きでシェルに書き込まれる。直し方は仕様を変えるので、Yoichiro の判断を待つ。
