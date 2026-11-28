# 設計仕様書: Codex / Antigravity のエージェント端末へメッセージを確実に届ける

- **Issue**: #288: msg: deliver messages reliably to Codex and Antigravity agent terminals
- **ステータス**: 承認済み (2026-11-28)
- **日付**: 2026-11-28
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:messaging, area:tooling

## 1. 背景と課題

`noriba-subagent-driven-development` スキルは、子エージェントのエンジンとして Claude Code のほかに Codex CLI と Antigravity CLI (`agy`) を選べる。ところが Claude 以外を選ぶとメッセージの送受信に失敗することがあり、実際には Claude しか選べない状態になっている。

2026-11-28 に Windows (DANDY、codex-cli 0.171.0、agy 1.5.18) で再現させ、原因を 4 つ特定した。

### 1.1 原因 1: Codex は貼り付け直後の Enter を改行として扱う

noriba はメッセージを届けるとき、貼り付け本文と Enter (`\r`) を **1 回の書き込み**で PTY に送っている (`paste_into`、`crates/noriba-gui/src/app/input/dnd.rs`)。

Codex の TUI は、速い連続入力のあと 120 ms 以内に来た Enter を「貼り付けの一部の改行」とみなし、送信しない (`codex-rs/tui/src/bottom_pane/paste_burst.rs` の `PASTE_ENTER_SUPPRESS_WINDOW`)。Codex は括弧付き貼り付け (`?2004h`) を有効にしているが、それでもこの判定が働く。

結果として、本文は Codex の入力欄に入ったまま送信されず、入力待ちになる。手で Enter を押すと送信され、そのあとの Codex から controller への返信は正常に届いた。

リモート端末への返事 (「⌨ Type」、`crates/noriba-gui/src/app/remote_input_apply.rs`) も同じ `paste_into` に `\r` を渡しているので、同じ理由で送信されないはずである (こちらは実機では未確認)。

### 1.2 原因 2: `terminal open` の直後に送ったメッセージが消える

スキルは `noriba-cli terminal open` の直後に `noriba-cli msg send` を呼ぶ。相手のプログラムが入力を読み始める前に届いた貼り付けは、そのまま消える。`msg send` は `Message delivered to 1 terminal(s)` を返すので、送信側は失敗に気づけない。

### 1.3 原因 3: スキルの起動コマンドが auto モードで拒否される

スキルが指定する `codex --dangerously-bypass-approvals-and-sandbox` と `agy --dangerously-skip-permissions` は、controller の Claude Code が auto モードのとき、分類器に「Undermining Oversight」として拒否される。Claude の `--dangerously-skip-permissions` が拒否されたのと同じ理由である (PR #247 で Claude 側だけ修正済み)。

### 1.4 原因 4: Codex の effort 指定が効いていない

スキルは `-c reasoning_effort="low"` を渡しているが、Codex はこれを認識しない設定として無視する (`codex doctor` が "ignoring 1 unrecognized configuration setting" と報告)。正しいキーは `model_reasoning_effort` である。メッセージの失敗とは別件だが、同じスキルの起動コマンドなのでここで直す。

### 1.5 実測結果

計測プログラム (PTY でエンジンを直接起動し、出力の時刻と入力モードを記録する。`spike/issue-288-startup-probe` ブランチの `crates/noriba-pty/examples/startup_probe.rs`、製品には入れない) で測った。各 1 回の試行である。

**Windows (DANDY)**

| 項目 | agy 1.5.18 | Codex 0.171.0 |
| :-- | :-- | :-- |
| `?2004h` を出すまで | 0.33〜0.40 秒 | 0.08〜0.10 秒 |
| 起動時の出力が止まるまで | 約 4.4 秒 (途中に最大 1.5 秒の無出力あり) | 約 2.5 秒 (途中に 1.3〜1.9 秒の無出力あり) |
| `?2004h` より前の貼り付け | 消える | (未計測) |
| `?2004h` より後の貼り付け | 届く (起動バナーの表示中でも届く) | 届く (0.6 秒、1.5 秒の時点で確認) |
| Enter を同じ書き込みで送る | (未計測) | **送信されない** |
| Enter を 150 ms / 300 ms 後に別で送る | 300 ms で送信される | どちらも送信される |
| 起動時の割り込み画面 | なし (お知らせは入力欄の上に出るだけ) | **更新確認の選択画面が出ることがある** |

**macOS (penkichi-7190)**

| 項目 | agy 1.5.18 | Codex 0.160.1 |
| :-- | :-- | :-- |
| `?2004h` を出すまで | 0.26〜0.36 秒 | 0.03〜0.10 秒 |
| 起動時の出力が止まるまで | 約 4.5 秒 (途中に最大 1.3 秒の無出力あり) | 約 2.1〜5.3 秒 (途中に 1.3〜1.9 秒の無出力あり) |
| `?2004h` より前の貼り付け | 消える (入力欄に残らない) | (未計測) |
| Enter を同じ書き込みで送る | (未計測) | 送信される |
| Enter を 300 ms 後に別で送る | (未計測) | 送信される |
| 起動時の割り込み画面 | なし | なし (`check_for_update_on_startup=false` を付けて計測) |

読み取れること:

- **`?2004h` はどちらの OS でも、どちらのエンジンでも起動から 0.4 秒以内に出る。** 準備できたの目印として両 OS で使える。
- **agy が `?2004h` より前の貼り付けを失うのは、両 OS で同じ。**
- **Codex が同じ書き込みの Enter を改行扱いにするのは、今回の計測では Windows だけ。** macOS では送信された (Codex の版が違う点に注意: Windows 0.171.0、macOS 0.160.1)。Enter を 300 ms 離す動きは、macOS でも害がなかった。
- **起動時の出力には、1 秒を超える無出力の区間が途中にある。** したがって「出力が 1 秒止まる」は「起動が終わった」を意味しない。`?2004h` の後なら起動の途中でも貼り付けは届くので、この条件は主役ではなく保険である。

Codex の更新確認の画面は `-c check_for_update_on_startup=false` を付けると出なくなり、入力欄から始まることを確認した (Windows)。

なお、計測はエンジンを直接起動している。noriba の実際の経路はシェル経由 (Windows は `pwsh -Command`、macOS は `-l -c`) なので、起動にかかる時間はこれより長い。実際の経路での往復は §6.2 の手動項目で確認する。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. auto-enter で届けたメッセージが、Codex と agy の端末でも送信される。
2. `terminal open` でコマンド付きで開いた端末に、開いた直後に送ったメッセージが消えない。
3. スキルが指定する Codex / agy の起動コマンドが、controller が auto モードでも実行でき、effort の指定が効く。
4. Claude Code の端末への配信は、今までどおり動く (Enter が 300 ms 遅れる以外の違いがない)。

### 非ゴール

- **起動時の割り込み画面の検出**: 更新確認、フォルダの信頼確認、モデルのお知らせなどの画面を、noriba は入力欄と見分けない。スキルの起動コマンドで出ないようにする (Codex の更新確認)。それ以外の画面は扱わない。
- **相手が作業中・質問中のときの配信の保留**: #172 の範囲である。
- **送信側への配信結果の通知**: `msg send` の返事は今までどおり「受け取り側の noriba が受け付けた」ことを表す。保留中かどうか、送信されたかどうかは返さない (#67 の配信 ACK とは別の話)。
- **Codex の app-server デーモンが古い `NORIBA_TERMINAL_ID` を持ち続ける件**: #262 の調査で見つかったが、今回の再現では起きなかった。
- **Enter を待つ 300 ms の間に、人が同じ端末に打った文字が混ざること**: 起こりうるが、扱わない (#172 と同じ種類の問題)。
- **リモートのキー操作の順序**: リモートのキー操作 (`InputAction::Key`) はキューを通らないので、待っている Enter や預かり中の本文より先に届くことがある。権限は増えない (閲覧側は Enter も本文も元から送れる)。順序をそろえるのはフォローアップ。
- **エンジンごとの出し分け**: 相手が Codex か Claude かを noriba は見分けない。

## 3. アーキテクチャとアプローチ検討

### 3.1 起動直後のメッセージをどこで守るか

| 案 | 内容 | 評価 |
| :-- | :-- | :-- |
| **A. noriba が預かる (採用)** | 相手のプログラムが入力を読める状態になるまで、noriba が配信を保留する | スキルも人も意識しなくてよい。どのエンジンでも効く。「準備できた」の判定が必要 |
| B. スキルが待つ | `noriba-cli` に準備待ちのコマンドを足し、スキルが `msg send` の前に呼ぶ | 仕組みは単純だが、呼び忘れると同じ事故が起きる。人が手で送る場合は守られない |

`msg send` が「届けた」と返したのに実際は消えている、という点が一番の問題なので、呼ぶ側に頼らない A を採る (2026-11-28 に洋一郎さんが決定)。

### 3.2 Enter を離す仕組み

| 案 | 内容 | 評価 |
| :-- | :-- | :-- |
| 1. UI スレッドで待つ | 貼り付けのあと 300 ms スリープしてから Enter を書く | 最小の変更だが、UI スレッドを止めるので不可 (invariants §13 UI Thread Non-Blocking) |
| **2. App の配信キュー + フレーム期限 (採用)** | 端末ごとの配信キューを App に持ち、Enter の時刻を `DeadlineKind` の新しい種類で起こす | 既存の期限の仕組みに乗る。保留 (3.1 の A) と同じキューで扱える。テストは時刻を渡して決定的に書ける |
| 3. PTY の書き込みスレッドで時刻付き書き込み | `Session` / `NativePty` に「何 ms 後に書く」を足す | UI からは単純だが、PTY 層に時刻の概念を入れることになり、保留の判定 (端末の状態を見る) は結局 App 側に要る |

保留と Enter の遅延は「あとで書く」という同じ形なので、1 つのキューにまとめられる案 2 を採る。

### 3.3 決定済みの数値と規則

| 項目 | 決定 | 根拠 |
| :-- | :-- | :-- |
| Enter の遅延 | 貼り付けの 300 ms 後、別の書き込み | Codex の判定窓は 120 ms。150 ms でも送信されたので 2 倍以上の余裕 |
| 遅延の適用範囲 | auto-enter の配信すべてと、リモート端末への返事。相手のプログラムは見分けない | 別の CLI で同じ穴に落ちないため |
| 準備できたの判定 | `?2004h` が有効、かつ出力が 1 秒止まっている | agy は両 OS で `?2004h` より前の貼り付けを失う。出力の停止は、`?2004h` の直後の描画が続いている間を避ける保険 (起動の完了は意味しない、§1.5) |
| 保留の対象 | `terminal open` でコマンド付きで開いた端末だけ。一度準備できたら、以後は即配信 | 影響範囲を絞る。手で開いた端末、コマンドなしの `terminal open` は今までどおり |
| 保留の上限 | 開いてから 30 秒。過ぎたら準備できていなくても配信する | `?2004h` を出さないプログラムでも止まらない。届かない場合はスキルの 60 秒ごとの見張りが拾う |

## 4. セキュリティ影響度判定 (Security Impact Assessment)

**Security Review: Required (Areas: PTY への入力注入、ターミナル間メッセージングの配信、リモート端末への入力)**

この変更は、他の端末や他のマシンから届いた文字列を PTY に書く経路の、書き込みの時刻と分割を変える。暗号、ハンドシェイク、IPC の権限、ワイヤ形式は変えない。

監査の観点は次のとおり。

1. **Enter は括弧の外、かつ実行が許された配信だけ**: Enter を書くのは `auto_enter && !no_enter` の配信 (とリモートの返事) だけで、必ず `ESC[201~` を書いたあとである。分割しても、この条件が貼り付けと Enter の両方に同じ値で適用される。
2. **サニタイズは書く時点で行う**: 保留していた本文は、保留を解いて書く時点の `bracketed_paste_active` で、括弧の付け方、`ESC[201~` の除去、改行の扱いを決める。保留した時点の状態を使い回さない。
3. **Enter だけが残らない**: 貼り付けが書けなかった (端末が終了した、消えた) ときは、その配信の Enter も捨てる。Enter を待つ間に端末が終了・クローズしたときも捨てる。逆に、貼り付けが書けたあとは、`msg leave` や再参加で前提が崩れても、その Enter は `ENTER_DELAY` 後に必ず書く (前提が崩れて捨てるのは、まだ貼り付けていない配信だけ)。残った本文が次の配信の Enter でまとめて送信されるのを防ぐため (セキュリティレビュー第 2 回の指摘 R1、裁定 S2)。
4. **宛先は変わらない**: キューは端末 ID ごとで、別の端末に流れない。保留中に `msg leave` した端末のキューは捨てる。
5. **キューには上限がある**: 端末ごとの件数とバイト数に上限を置き、超えた分は捨ててログに残す (本文はログに出さない)。保留を使ったメモリ枯渇を防ぐ。
6. **順序が保たれる**: 同じ端末への配信は届いた順に書く。前の配信の Enter を書くまで、次の配信の貼り付けを書かない (2 つの本文が 1 つの入力として送信されない)。
7. **上限を過ぎた配信は今と同じ動き**: 30 秒で保留を解いて書くのは、今の「すぐ書く」と同じ危険度であり、新しい経路を足さない。
8. **リモートの返事の規則は変えない**: 返事は GUI からだけ、`clean_reply_text` (1 行、長さ上限) を通す、ログに本文を残さない (invariants §13 Remote Input)。

## 5. 詳細設計

### 5.1 全体像

変更は 3 か所に分かれる。

1. **noriba 本体 (`noriba-gui`)**: 端末ごとの配信キュー、Enter の遅延、起動時の保留。Windows と macOS で共通のコード (`app/`) に置き、プラットフォーム層は変えない。
2. **スキル (`skills/noriba-subagent-driven-development/`)**: Codex / agy の起動コマンドと、関連する説明。
3. **ドキュメント**: invariants §13 / §17、QA マニフェスト、スキルの dotfiles 同期。

```mermaid
sequenceDiagram
    participant S as 送信側 (controller)
    participant N as 受信側の noriba (UI スレッド)
    participant P as 相手の端末 (PTY)

    S->>N: msg send (暗号化フレーム)
    N-->>S: Message delivered (受け付けた)
    Note over N: 端末ごとのキューに積む
    alt 起動時の保留中
        Note over N: ?2004h が有効 かつ 出力が 1 秒停止<br/>または 開いてから 30 秒
    end
    N->>P: 貼り付け (ESC[200~ 本文 ESC[201~)
    Note over N: 300 ms 待つ (フレーム期限)
    N->>P: Enter (\r)
    Note over N: 次の配信があれば続ける
```

### 5.2 配信キュー

新しいモジュール `crates/noriba-gui/src/app/delivery_queue.rs` に、時刻を引数で受け取る純粋な状態機械を置く (テストを決定的にするため)。

```rust
/// One text to write into a terminal, with an optional Enter after it.
struct Delivery {
    text: String,          // already sanitized by the caller
    enter: bool,           // write `\r` ENTER_DELAY after the paste
    allow_newlines: bool,  // as `paste_into` takes today
}

/// Per-terminal queue of deliveries (pure; the caller does the writes).
struct TerminalQueue {
    waiting: VecDeque<Delivery>,
    /// Set after a paste whose Enter has not been written yet.
    enter_due: Option<Instant>,
    /// Present only for a terminal opened by `terminal open` with a command,
    /// until it first becomes ready.
    gate: Option<StartupGate>,
}

struct StartupGate {
    opened_at: Instant,
    last_output_at: Instant,
}
```

定数:

| 定数 | 値 | 意味 |
| :-- | :-- | :-- |
| `ENTER_DELAY` | 300 ms | 貼り付けから Enter までの間隔 |
| `READY_QUIET` | 1 秒 | 準備できたとみなす出力の停止時間 |
| `GATE_TIMEOUT` | 30 秒 | 開いてから保留を諦めるまで |
| `MAX_QUEUED_DELIVERIES` | 16 件 | 端末ごとのキューの件数の上限 |
| `MAX_QUEUED_BYTES` | 256 KiB | 端末ごとのキューの本文の合計の上限 |

キューの 1 回の進め方 (`step(now, terminal_state) -> Action`) は次の順で決める。

1. 端末が終了している、または消えている: キューを空にして `enter_due` も消す。
2. `enter_due` があり、時刻が来ている: Enter を書く。`enter_due` を消す。
3. `enter_due` があり、まだ来ていない: その時刻に起こしてもらう。何も書かない。
4. `gate` があり、準備できていない: 次に判定すべき時刻 (出力の停止が満たされる時刻か、30 秒の上限の早いほう) に起こしてもらう。何も書かない。
5. `gate` があり、準備できた (または上限を過ぎた): `gate` を消す。上限で消したときはログに残す。
6. `waiting` の先頭を 1 件取り出し、貼り付けを書く。`enter` が真なら `enter_due = now + ENTER_DELAY`。

準備できたの条件は「`session.bracketed_paste_active()` が真」かつ「`now - last_output_at >= READY_QUIET`」である。`last_output_at` は、その端末の `Session::pump` が 1 バイト以上を取り込んだフレームで更新する。

キューが空で `gate` もない端末は、キューを持たない (`HashMap<TerminalId, TerminalQueue>` から消す)。保留は一度準備できたら戻らないので、通常の端末のコストは「配信 1 件ごとに Enter を 300 ms 遅らせる」だけになる。

### 5.3 App への組み込み

- **積む側**: `sync_messaging_incoming` (`app/messaging.rs`) と `sync_remote_input` の本文の分岐 (`app/remote_input_apply.rs`) は、`paste_into` を直接呼ぶ代わりにキューへ積む。積んだ直後に同じフレームで `step` を回すので、保留も Enter 待ちもない端末では、貼り付けは今と同じフレームで書かれる。
- **書く側**: `paste_into` は「貼り付けだけを書く」形で残し、`trailing` 引数を外す。Enter は新しい小さな関数が `\r` だけを書く。ドラッグ&ドロップとクリップボードの貼り付け (`send_as_paste`) はキューを通さず、今までどおり `paste_into` を直接使う (これらは Enter を送らない)。
- **保留を付ける側**: `answer_terminal_open` (`app/terminal_ipc.rs`) が、コマンドが空でないときだけ、新しい端末に `StartupGate` 付きのキューを作る。`--role` の有無は問わない (あとから `msg join` した端末にも効く)。
- **起こす側**: `DeadlineKind::Delivery` を足す。ambient ではない。描画は不要で、Phase A が走ればよい種類である。期限が来たら Phase A の `sync_deliveries` が全キューの `step` を回し、次の最も早い時刻で期限を張り直す。
- **ウィンドウが隠れているとき**: 子エージェントのタブは `--background` で開かれ、noriba が最小化されていることも多い。`Mirror` / `StatusItemAge` と同じく、隠れたウィンドウでも Phase A が走るようにする (`wake_hidden_for_phase_a_deadlines` の対象に `Delivery` を足す)。Windows と macOS の両方でこの経路を確認する。
- **リモートの返事の結果**: `InputResult` は今と同じく、貼り付けを書けた時点で `Delivered` を返す。待ちの確認 (`acknowledge_wait`) も同じ時点で行う。キューが上限で受け付けなかったときは `Refused` を返す。保留中の端末への返事はキューに積まれ、積めた時点で `Delivered` とする (貼り付けは保留が解けてから書かれる)。
- **永続化**: 保留もキューも保存しない。noriba を再起動して復元した端末には保留が付かない (復元時は今までどおり)。
- **ファイルサイズ**: `app/messaging.rs` は約 530 行、`app/terminal_ipc.rs` は約 720 行ある。キューの本体とテストは新しいファイルに置き、既存ファイルには呼び出しだけを足す (~1,000 行の目安、#77)。

### 5.4 プラットフォーム固有の設計

共通コードだけで完結する。プラットフォームごとの違いは、隠れたウィンドウでの期限の届き方だけである。

| | Windows | macOS |
| :-- | :-- | :-- |
| 期限の届き方 | `on_deadline` (既存) | 既存の期限タイマー |
| 隠れたウィンドウ | `wake_hidden_for_phase_a_deadlines` に `Delivery` を足す | 同じ関数を通る経路を確認し、足りなければ同じ扱いにする |
| 実測済みのエンジン | Codex 0.171.0、agy 1.5.18 | Codex 0.160.1、agy 1.5.18 |
| 同じ書き込みの Enter (Codex) | 送信されない | 送信される |
| `?2004h` より前の貼り付け (agy) | 消える | 消える |

macOS の Codex は同じ書き込みの Enter でも送信したので、Enter の遅延が効くのは今のところ Windows である。それでも遅延は OS で分けない: macOS でも害がないこと、Codex の版や別の CLI で同じ判定が入る可能性があること、コードを 1 本に保てることが理由である。起動時の保留は両 OS で必要である。

### 5.5 スキルの変更

`skills/noriba-subagent-driven-development/SKILL.md` と `references/model-catalog.md`、`references/messaging-protocol.md` を直す。

| | 今 | 変更後 |
| :-- | :-- | :-- |
| agy の権限 | `--dangerously-skip-permissions` | `--mode auto` |
| Codex の権限 | `--dangerously-bypass-approvals-and-sandbox` | `-a on-request -c approvals_reviewer="auto_review"` |
| Codex の更新確認 | (指定なし) | `-c check_for_update_on_startup=false` |
| Codex の effort | `-c reasoning_effort="low"` | `-c model_reasoning_effort="low"` |

変更後の起動コマンドの例:

```bash
# Antigravity CLI worker
agy --model gemini-3.8-flash-low --effort low --mode auto
# Codex worker
codex -m gpt-6-sol -c model_reasoning_effort="low" -a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false
```

あわせて次を直す。

- `model-catalog.md` の「Permissions Bypass」の説明を、3 つのエンジンとも「自動審査つきのモードを使う。バイパスフラグは auto モードの分類器に拒否される」という内容にそろえる。
- `messaging-protocol.md` §2 に、noriba が起動時の配信を保留すること、Enter が貼り付けの 300 ms 後に別で送られることを書く。スキル側に待ち時間や再送の手順は足さない。
- Codex のモデル名 (`gpt-6-sol` など) は今回の実機で起動できたので変えない。

Codex の `auto_review` は、承認を Codex 自身の審査役に任せる設定である。審査役が人に確認を回す場面は残りうる。その場合はスキルの 5 分の無反応エスカレーションが人に知らせる。

スキルを変えたら、同じ変更で `~/.dotfiles/claude/skills/` にコピーして一致を確認する (dotfiles の push は指示を待つ)。

### 5.6 ドキュメントの変更

- `.agents/rules/invariants.md` §13 Message Routing & Injection: 「CR after the bracket」を「貼り付けとは別の書き込みで `ENTER_DELAY` 後」に直し、配信キューの規則 (順序、上限、端末の終了時に捨てる) を足す。
- 同 §13 Remote Input: 返事の本文も同じキューを通ることを足す。
- 同 §17 CLI Terminal Lifecycle: コマンド付きの `terminal open` に起動時の保留が付くこと、その条件と上限を足す。
- 同 §3: `DeadlineKind::Delivery` を ambient でない期限の一覧に足す (#252 の趣旨に合わせる)。
- `skills/noriba-messaging/SKILL.md`: 「Enter は少し遅れて押される」「開いた直後の端末への配信は準備ができるまで保留される」を 1〜2 文で足す。
- `docs/guide/` にメッセージングの説明があれば、同じ内容を足す (計画の段階で該当箇所を確認する)。

## 6. 検証戦略

### 6.1 自動テスト

`App::new` は `cargo test` で作れないので、キューは純粋な状態機械としてテストし、App への組み込みは既存の `app/tests/` の `FakePty` を使う形でテストする。時刻はすべて引数で渡す。

**配信キュー (純粋)**

- 保留なしの端末: `step` は貼り付けをすぐ書かせ、`enter_due` を 300 ms 後に置く。
- `enter_due` の前に `step` しても Enter を書かせない。時刻が来たら Enter を 1 回だけ書かせる。
- `enter` が偽の配信は Enter を書かせず、次の配信へすぐ進む。
- 2 件積むと、1 件目の Enter のあとに 2 件目の貼り付けが来る。
- 保留中: `?2004h` が無効なら書かせない。有効でも出力から 1 秒未満なら書かせない。両方満たすと書かせる。
- 保留中に出力が続くと判定が先へ延びる。30 秒で必ず解ける。
- 一度解けた保留は、そのあと `?2004h` が無効になっても戻らない。
- 件数とバイト数の上限を超えた配信は受け付けない。
- 端末が終了すると、待っている配信と Enter が捨てられる。`msg leave` や再参加で前提が崩れたときに捨てられるのは、まだ貼り付けていない配信だけで、貼り付け済みの Enter は書かれる。

**App への組み込み (`FakePty`)**

- メッセージを届けると、`FakePty::outgoing` には貼り付けだけが出ていて `\r` がない。期限を進めると `\r` が 1 バイト足される。
- `no_enter` の配信、auto-enter でない端末への配信では `\r` が出ない。
- 括弧付き貼り付けが有効な端末では `\r` が `ESC[201~` のあとにある。
- コマンド付きの `terminal open` で開いた端末は、`?2004h` を食わせるまで何も書かれない。コマンドなしの `terminal open` と通常の端末はすぐ書かれる。
- リモートの返事の本文も、貼り付けのあと期限を進めてから `\r` が出る。`InputResult` は `Delivered` のまま。
- `DeadlineKind::Delivery` が ambient でないこと、隠れたウィンドウでも Phase A を起こすこと。
- 既存の `paste_into` を使うテスト (`remote_input.rs`、`remote_input_panel.rs`、messaging 系) を新しい形に合わせて直す。影響範囲は計画の段階で Grep して洗い出す (`paste_into(`、`MESSAGE_ENTER`、`b"\r"`)。

**CLI / 統合テスト**

- `noriba-cli` の引数とワイヤ形式は変えないので、既存の CLI テストはそのまま通ることを確認する。

### 6.2 QA マニフェスト

`docs/qa/messaging.toml` に項目を足す (番号は計画で採番)。

| 内容 | 種類 |
| :-- | :-- |
| auto-enter の配信で Enter が貼り付けと別の書き込みになる | 自動 (上のテストを参照) |
| コマンド付きの `terminal open` の端末への配信が、準備できるまで保留される | 自動 |
| 保留が 30 秒で解ける | 自動 |
| Codex のタブへ `msg send` して送信され、返信が届く (Windows / macOS) | 手動 (実エンジンが要る) |
| agy のタブへ、開いた直後に `msg send` して送信され、返信が届く (Windows / macOS) | 手動 |
| リモート端末から Codex のタブへ返事を打って送信される | 手動 |

手動の項目は Gate の完了条件には入れない (ドッグフーディングで確認する方針)。ただし Codex と agy の往復は、この Issue の目的そのものなので、PR を Ready にする前に Windows で 1 回ずつ実施して結果を PR に書く。

### 6.3 noriba-gallery

見た目の変更はないので、gallery での先行検証は不要である。

### 6.4 検証コマンド

`cargo fmt --all --check`、`cargo check-win`、`cargo check-mac`、`cargo test --workspace`、`cargo xtask qa lint`、Gate 1 として両 OS の `cargo xtask qa run`。

## 7. レビューと承認ゲート

- [x] 洋一郎さんがこの仕様書をレビューし、承認する (2026-11-28)。
- 承認後にコミットし、`noriba-plan` で実装計画を書く。
- 実装の完了条件は Gate 1 (両 OS の自動 QA) + Gate 2 (ブランチ全体のレビュー) + セキュリティレビュー。

### 未決の点 (レビューで確認したいこと)

1. **保留中の端末へのリモートの返事**: 積めた時点で `Delivered` を返す設計にした。「貼り付けを書けた時点」まで返事を遅らせる案もあるが、保留は最長 30 秒で、リモートの返事が起動直後の端末に届く場面はまれなので、単純なほうを選んだ。
2. **リリースの版番号**: 動きの修正なので C の位 (v0.10.1) が規約どおりだが、main には未リリースの #5 / #7 / #9 が載っている。版番号はリリース時に決める。
