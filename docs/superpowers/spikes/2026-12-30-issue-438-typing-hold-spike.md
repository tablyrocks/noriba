# Spike: 入力中の端末への配信を待たせる判定 (#438)

- **Date**: 2026-12-30
- **Related Issue**: #438 (msg: hold an incoming message while a person is typing in the terminal)
- **Status**: Completed (Feasible: 保守的な 1 つの決まりなら成り立つ。保証にはならず、軽減にとどまる)

## 1. Hypothesis & Objective

#438 は、人が入力している途中の端末にメッセージが貼られて混ざる問題を扱う。Push 型 (端末に貼る方式) のまま、推測に頼らず軽減できるかを確かめた。

1. 「前回の送信以降、その端末に人がキーを打ったか」という確実な信号だけで、エージェントの TUI での混ざりを大きく減らせるか。
2. 「入力あり」を「入力なし」に戻すきっかけは、3 つの CLI で同じ決まりにできるか。CLI ごとの特別扱いが要るなら、この案は複雑になりすぎる。
3. 実装は、今の配信キューに条件を 1 つ足すだけで済むか。

## 2. Experiment & Methodology

使い捨ての probe (`spikes/typing-hold-probe`、ワークスペース外のクレート。このコミットには含めず削除した) を作った。`noriba-pty` の `NativePty` で CLI を起動し、決めたキーを順に書き込み、`noriba-terminal` の `Terminal` で画面とカーソルと OSC 7501 のイベントを記録する。noriba 本体は使っていない。

- 環境: Windows 11 Pro 26300、同梱の ConPTY ホスト (`conpty::ensure_for_tests`)、100 桁 × 32 行。
- 対象: Claude Code 2.1.358、Codex CLI 0.180.0、Antigravity CLI (`agy`) 1.6.5。
- 作業フォルダー: 空の一時フォルダー。`NORIBA_IPC` と `NORIBA_TERMINAL_ID` は空にして、子が実行中の noriba に触れないようにした。`AGY_CLI_OSC7501=on` は noriba と同じく渡した。
- 文字は 1 文字ずつ 40 ms 間隔で書いた (人の入力の再現)。貼り付けは 1 つの bracketed paste。
- 各 CLI につき 1 回ずつの実行で、繰り返しはしていない。
- macOS でも同じ probe と同じスクリプトで測った (3.7)。macOS 27.0.1 (26A434)、arm64、Claude Code 2.1.358、Codex CLI 0.180.0、`agy` 1.6.4 (実験中に自分で 1.6.5 に上がった)。3.1 から 3.5 の表は Windows の値。

| 実験 | 送ったもの |
|---|---|
| A | 文字 → Ctrl+C / 文字 → Ctrl+U / 文字 → Backspace で全消し |
| B | 文字 → Esc → Esc (0.9 秒あけて) |
| C | `/` → `hel` → Enter → Esc (スラッシュのメニュー) |
| D | 空の入力で Enter / 文字 → Ctrl+A / 文字 → LF → 文字 (複数行) |
| E | 文字 → メッセージを貼る → Enter (今の不具合の再現) → 応答中に文字 → Enter (先行入力) |

副作用: Claude Code と `agy` は一時フォルダーの信頼の確認に「はい」と答えた (各 CLI の設定にそのフォルダーの記録が残る)。3 つの CLI とも、短い指示を 2 回ずつ送った。各 CLI は自分の履歴にこのセッションを記録する。

## 3. Findings & Raw Evidence

### 3.1 今の不具合は 3 つの CLI すべてで再現する (実験 E)

`half typed ` と打った状態にメッセージを貼って Enter を書くと、3 つとも 1 つの入力として送信された。

```
❯ half typed [noriba msg from probe@spike 00000000] Reply with the single word ok and do nothing
  else.
```

### 3.2 入力欄を空にする操作は CLI ごとに違う (実験 A、B)

| 操作 | Claude Code | Codex CLI | `agy` |
|---|---|---|---|
| Ctrl+C | 空になる | 空になる | **空にならない** (文字が残る) |
| Ctrl+U | 空になる | 空になる | 空になる |
| Backspace で全消し | 空になる | 空になる | 空になる |
| Esc (1 回、間をあけて 2 回) | 残る | 残る | 残る |

Ctrl+C は「入力なしに戻す」きっかけにできない。`agy` では文字が残る。

### 3.3 Enter は送信とは限らない (実験 C、D)

| 場面 | Claude Code | Codex CLI | `agy` |
|---|---|---|---|
| 空の入力で Enter | 何も起きない | 何も起きない | 何も起きない |
| `/hel` で Enter | `/help` を実行、入力は空になる | 「Unrecognized command」、**`/hel` が残る** | 入力が **`/help` に補完されて残る** |
| LF (noriba の Shift+Enter) | 改行が入る | 改行にならず続けて入る | 改行が入る |

Enter だけを「入力なしに戻す」きっかけにすると、Codex CLI と `agy` で文字が残ったまま「入力なし」になる場面がある。

### 3.4 OSC 7501 は送信をすぐに知らせる (実験 E)

| | Claude Code | Codex CLI | `agy` |
|---|---|---|---|
| 起動後の `idle` | あり | あり | あり |
| 送信の Enter から `working` まで | 26 ms | 52 ms | 110 ms |
| 空の入力での Enter | イベントなし | イベントなし | イベントなし |
| 応答中の先行入力の Enter | イベントなし、入力は空になりキューに入る | イベントなし、入力は空になる | 入力は空になりキューに入る (`working` は後でもう一度来た) |
| 完了 | `done` | `done` | `done` |

- Codex CLI 0.180.0 も OSC 7501 を出している。ADR 0027 は「Codex CLI は出さない」と書いているので、ここは変わっている。
- 「Enter の直後に `working` が来た」または「`working` の間に Enter を打った」は、3 つとも「入力が空になった」と一致した。

### 3.5 カーソルの位置は入力の有無の証拠にならない (実験 A、D)

- 3 つとも端末のカーソルは見えていて、入力欄のキャレットの位置にある。空のときは入力行の 2 桁目。
- ただし、文字を打って Ctrl+A を押すと、文字が残ったままカーソルは 2 桁目に戻る (3 つとも)。
- 空の入力欄には、Claude Code と Codex CLI はプレースホルダーを描く。Claude Code のプレースホルダーは入れ替わる (`Try "fix lint errors"`、`Try "how do I log an error?"` など)。`agy` は何も描かないか、モードの説明を描く。
- 「カーソルが元の位置にある」「画面が空のときと同じ」のどちらも、単独では判定に使えない。

### 3.6 実装の入り口 (コードを読んだ結果)

- 人の入力が PTY に書かれる場所は `note_user_input` の呼び出しと同じで、4 か所: `app/input/keyboard.rs` (2 か所)、`app/input/dnd.rs` (貼り付けとドロップ)、`app/input/mouse.rs`。
- `note_user_input` は配信の Enter (`deliveries.rs` の `write_enter`) からも呼ばれるので、そのままでは「人の入力」の印に使えない。別の印が要る。
- OSC 7501 の状態は `Session` の `osc7501_active` と `osc7501_state` にある。
- 待たせる仕組みは `TerminalQueue::step` の起動待ち (`StartupGate`) と同じ形で足せる。`step` は `bracketed` を引数で受け取っているので、同じように「入力あり」を渡せる。起こすのは既存の `DeadlineKind::Delivery`。
- キューの上限 (16 件、256 KiB) を超えた配信は断られてログに残るだけで、送り手には伝わらない。待たせる時間が延びると、ここに当たりやすくなる。

### 3.7 macOS の結果

入力欄を空にする操作 (3.2)、Enter の振る舞い (3.3 の `/hel` と空の入力)、カーソル (3.5)、不具合の再現 (3.1) は、3 つの CLI とも Windows と同じだった。違ったのは次の点。

| | Windows | macOS |
|---|---|---|
| 送信の Enter から `working` まで: Claude Code | 26 ms | 25 ms |
| 同: Codex CLI | 52 ms | 15 ms |
| 同: `agy` | 110 ms | 37 ms |
| Codex CLI の LF | 改行にならない | 改行になる |
| Codex CLI の応答中の Enter | そのまま送られた (`ok` の後に `done`) | キューに入った (`Messages to be submitted after next tool call`) |
| `agy` の応答中の Enter の後の `working` | +913 ms | +291 ms |

- Codex CLI は macOS で、起動のたびに入力欄の上へ案内 (「Your 2026 Codex Recap」) を出した。このとき Enter は案内の項目を選ぶ。送信にならない Enter の例がもう 1 つある。
- Codex CLI で `/hel` が残った後、カーソルは 2 桁目にあった (両 OS とも)。文字が残ったままカーソルが空のときの位置にある例は、Ctrl+A のほかにもある。
- `agy` の信頼の確認は、起動の約 4.8 秒後に出た。
- 信頼の確認の画面では、Claude Code と `agy` が OSC 7501 の `blocked` (`permission`、`agy` は先に `auth`) を出す。

4.1 の決まりは macOS でもそのまま成り立つ。`working` までの時間は macOS のほうが短い。

## 4. Architecture Recommendation

### 4.1 判定

3 つの CLI に共通する決まりは、保守的な形でだけ成り立つ。

| | 決まり |
|---|---|
| 入力ありにする | その端末に人の入力を書いたとき (キー、貼り付け、ドロップ、IME の確定)。IME の変換中も入力ありとして扱う |
| 入力なしに戻す | Enter の後 300 ms 以内に OSC 7501 の `working` が来たとき、または `working` の間に Enter を書いたとき |
| 戻さない | Ctrl+C、Ctrl+U、Backspace、Esc、OSC 7501 を伴わない Enter、カーソルの位置 |

- 外れ方は「待ちすぎ」の側だけになる。打った文字を手で消した後は、時間切れまで「入力あり」のままになる。
- 「打つ → 送信する」という普通の流れでは、送信から 26〜110 ms で正確に解除される。
- CLI ごとの特別扱いは要らない。相手のプログラムを見分けない、という ADR 0023 の方針も保てる。

### 4.2 これは軽減であって保証ではない

- 時間切れで配信した時点で文字が残っていれば混ざる。時間切れをなくせば、手で消した後のメッセージは届かないままになる。両方をなくすことは Push 型ではできない。
- 「待ちすぎ」を減らすために、待っていることの表示と、手動の「今すぐ届ける」が要る (Issue の項目 2、4)。
- 待たせる分、キューの上限に当たりやすくなる。上限に当たったときに送り手へ伝える方法を spec で決める。

### 4.3 範囲を小さく保つための提案

1. 最初の版は、OSC 7501 を出している端末 (`osc7501_active`) だけを対象にする。出していない端末 (古い CLI、普通のシェル) は今のまま配信する。OSC 7501 のない端末の判定 (Enter や OSC 133) は、要望が出てから別に考える。
2. カーソルや画面の照合による解除は入れない (3.5)。
3. 貼り付けと Enter の間のキーを預かる処理 (Issue の項目 5) は別にする。Enter までの遅延は最大 30 秒あり、その間キーを止めるかどうかは別の判断になる。
4. 変更の場所: `Session` に「人の入力あり」の印、入力の 4 か所と IME で立てる、OSC 7501 のイベント処理で下ろす、`TerminalQueue::step` に条件と時間切れ、待ちの表示。

### 4.4 spec で決めること

- 時間切れの長さと、数え始め (最後のキーから数えるのが自然)。
- 待ちの表示の場所と、「今すぐ届ける」の操作。
- キューがあふれたときの扱い。
- リモートの返信パネルからのキー入力 (`InputAction::Key`) を人の入力に数えるか。
- ADR 0027 の「Codex CLI は OSC 7501 を出さない」の記述の更新。

### 4.5 測っていないこと

- OSC 7501 の `working` までの時間のばらつき (各 OS、各 CLI 1 回の値)。
- 権限の確認や質問のダイアログが出ている間の入力 (#172 の範囲)。
- IME の変換中に貼り付けが届いたときの実際の混ざり方。
