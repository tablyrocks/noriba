# 設計仕様書: RIS (`ESC c`) による端末の完全リセット

- **Issue**: #5: RIS (ESC c) is not implemented, so reset / tput reset does not fully reset the terminal
- **ステータス**: 承認済み (2026-11-27)
- **日付**: 2026-11-27
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:terminal（`noriba-terminal` の VT 処理）
- **ブランチ**: `feature/issue-5-ris-full-reset`

## 1. 背景と課題

- RIS（Reset to Initial State、`ESC c`）は、端末を起動直後の状態に戻すシーケンス。`reset` / `tput reset` が送る。vim や TUI アプリが異常終了して、マウス追跡、代替画面、罫線文字セット、スクロール領域、カーソルの形などが残ったときに、ユーザーが表示を直す最後の手段になる。
- noriba は今、RIS をほぼ無視している。`Terminal::handle_esc`（`crates/noriba-terminal/src/terminal/vt/esc.rs:23`）の `ESC c` の腕は、開いている OSC 8 リンクを終わらせるだけ（#3、v0.5.19 で追加）。画面、モード、SGR、文字セット、スクロール領域、代替画面はそのまま残る。
  - Issue #5 の本文は「`ESC c` は受け皿の腕に落ちて捨てられる」と書いているが、これは #3 より前の状態。今は腕があり、中身がリンク 1 つ分しかない。
- そのため、たとえばマウス追跡が残った端末で `reset` を打っても、クリックのたびにエスケープシーケンスがシェルに入力され続ける。直すにはターミナルを閉じて開き直すしかない。
- DECSC / DECRC と文字セットの保存 / 復元は v0.4.14 で済んでいる。リセット系で残っているのは RIS。

### 1.1 Windows で `ESC c` が noriba まで届くことの確認（実測、2026-11-27）

Windows ではアプリの出力が同梱の ConPTY コンソールホスト（#124）を通る。コンソールホストが RIS を自分で処理して noriba に渡さない場合、この Issue の修正は Windows で効かない。そこで、同梱ホストの下で PowerShell に `ESC c` を書かせ、noriba 側に届くバイト列を記録した（使い捨てのテスト、コミットしていない）。

```
BEFORE ESC[?1000h ESC[?2004h ESC[5 q ESC[31m RED MARK1 ESC c ESC[?1004h ESC[?9001h AFTER
```

- `ESC c` は**そのまま届く**。
- コンソールホストは RIS の直後に `ESC[?1004h`（フォーカス報告）と `ESC[?9001h`（win32-input-mode）を**送り直す**。RIS がこれらのモードを消すことを前提にした動きで、noriba が RIS でフォーカス報告を切っても、直後に再び有効になる。
- この動きを Windows のテストで固定する（§6.1）。

## 2. ゴールと非ゴール

### ゴール

1. `ESC c` を受けたら、端末の**表示状態**を起動直後の既定値に戻す：
   - 画面：プライマリ画面に戻り、プライマリも代替画面も空にする。カーソルは左上。
   - **スクロールバックを消す**（xterm、Windows Terminal と同じ。2026-11-27 に洋一郎さんが選択）。選択範囲も消す。
   - ペン：SGR 属性、前景色、背景色、OSC 8 リンク、文字セット（G0 / G1 と GL）。
   - モード：DECAWM、DECOM、DECCKM、DECTCEM、括弧付きペースト、フォーカス報告、マウス追跡とその符号化、同期出力（`?2026`）。
   - スクロール領域（DECSTBM）、DECSC の保存スロット、`?1049` の保存スロット、遅延折り返しの状態。
2. カーソルの形と点滅を、**ユーザーの設定の値**に戻す（点滅ブロック固定ではない。2026-11-27 に洋一郎さんが選択）。設定画面で変えたあとの RIS は、新しい設定の値に戻す。
3. RIS のあともスクロールバックは今までどおり溜まる（容量は変えない）。
4. 端末の大きさ（列数、行数）は変えない。
5. 「シェルの文脈」と「GUI に渡す途中のもの」は**残す**（§5.2 の表）。タイトル、cwd、home もここに含める（2026-11-27 に洋一郎さんが選択）。
6. `Terminal` にフィールドを足した人が、RIS での扱い（戻す / 残す）を決め忘れることがない（§3 の案 A）。
7. Windows（同梱 ConPTY 経由）と macOS の両方で動く。

### 非ゴール

- DECSTR（ソフトリセット、`CSI ! p`）。`reset` は端末の種類によって RIS と一緒に送るが、RIS が先に全部戻すので、この Issue では要らない。必要になったら別の Issue にする。
- DECSCUSR 0（`ESC[0 q`）の動きの変更。今は設定を見ずに点滅ブロックにする。RIS と同じ「設定の値に戻す」にそろえるかは、この Issue では決めない。
- タブストップ（HTS / TBC）。noriba はタブストップを 8 桁固定で扱っていて、設定するシーケンスを実装していないので、戻すものがない（Issue #5 の本文の「tab stops」は対象外とする）。
- OSC 104 などの色パレットのリセット。noriba はパレットを変える OSC を実装していない。
- タイトル、cwd、home のリセット（ゴール 5 のとおり残す）。
- GUI 側のコードの変更。GUI は端末のモードを毎回 `Terminal` から読んでいて、二重には持っていない（§5.5）。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| **A: 全フィールドを分解して明示リセット（採用）** | 専用メソッドで `Self` を `..` なしのパターンに分解し、フィールドごとに「戻す / 残す」を書く | フィールドを足すとコンパイルが通らなくなるので、決め忘れが起きない。読めば RIS で何が起きるかが全部分かる | 既定値を `with_defaults` と 2 か所に書く（ずれはテストで検出、§6.1 の 1） |
| B: 作り直して残すものだけ移す | `with_defaults` で新品を作って入れ替え、残すフィールドだけ古い方から移す | 既定値が 1 か所。コードが短い | 新しいキューを足した人が移し忘れると、RIS でイベントが黙って消える。コンパイルでは分からない。スクロールバック用のバッファも毎回確保し直す |
| C: リセット対象を別の構造体に切り出す | モードとペンを `VtState` のような構造体にまとめ、RIS はそれを既定値で置き換える | 構造としては一番整理される | `self.autowrap` などの参照をクレート全体で書き換える大きなリファクタリングで、#5 の規模を大きく超える。`ops.rs`（984 行）など上限に近いファイルに触る |

**推奨と決定：案 A**（2026-11-27、洋一郎さんが選択）。起きやすい事故は「新しいモードを足した人が RIS への追加を忘れる」ことで、案 A だけがこれをコンパイルエラーにできる。既定値が 2 か所になる欠点は、「全部のモードを立ててから RIS → 新品の端末と同じ」を確かめるテストで補う。

## 4. セキュリティ影響度判定

| 観点 | 該当 |
|---|---|
| Named Pipe / Unix Domain Socket / DACL | なし |
| シェルコマンドの実行、引数、環境変数 | なし |
| 暗号、nonce、鍵（`noriba-messaging`） | なし |
| WebView2 / WKWebView へのファイル公開、外部リソースの読み込み | なし |
| ターミナルのリンクのパス解決、OSC 8 / OSC 7501 の処理 | **一部あり**：RIS が OSC 8 の開いているリンクを終わらせる既存の動きを保つ。OSC 7501 のイベントのキューは RIS で消さない |
| 信頼できない入力の解析 | **あり**：PTY の出力（リモートのサーバーや、`cat` したファイルの中身も含む）で起きる状態変化を足す |

**Security Review: Required (Areas: VT handling of untrusted PTY output)**

監査の観点：

1. RIS は PTY への応答を 1 バイトも出さない。RIS より前に積まれた応答（DSR / CPR など）は消さずに送る。
2. RIS は GUI に渡す途中のイベント（OSC 133、OSC 7501、通知、ベルの回数）とタイトル、cwd、home を消さない。出力の中の `ESC c` で、注意状態やエージェントの状態の通知を握りつぶせない。
3. 大量の `ESC c`（2 バイトごと）が来ても、1 回あたりの処理はプライマリと代替の画面 2 枚分（2 × 行数 × 列数）にとどめる。スクロールバック用のバッファを毎回確保し直さない（§5.3）。
4. 出力の中の `ESC c` でスクロールバックが消えることは、xterm などと同じ仕様どおりの動きとして受け入れる（`cat` したバイナリで履歴が消えうる）。今も ED 3（`ESC[3J`）で同じことが起きる。
5. RIS のあと、括弧付きペーストは切れている。ペースト時の扱いは `?2004l` を受けたあとと同じで、新しい経路は増えない。

## 5. 詳細設計

### 5.1 入口

`handle_esc` の `ESC c` の腕を、新しいメソッドの呼び出しに置き換える。

```rust
(b"", b'c') => self.reset_to_initial_state(),
```

- 一致するのは intermediates なしの `c` だけ。`ESC ( c` のような列は今までどおり SCS として扱う。
- `handle_esc` の doc コメントの「RIS (`ESC c`) only ends an open OSC 8 hyperlink (#3)」を、完全リセットの説明に書き換える。
- `handle_event` は ESC の処理の前に `utf8_buf` / `last_leader` / `last_printed` を消している。パーサーはイベントを返した時点で Ground に戻っている。

### 5.2 `reset_to_initial_state`（新しいファイル `terminal/reset.rs`）

`let Self { … } = self;` で**全フィールドを `..` なしで分解**し、下の表のとおりに扱う。残すフィールドは `field: _` と書き、理由を 1 行のコメントで添える。

| 分類 | フィールド | RIS での扱い |
|---|---|---|
| 画面 | `primary`、`alternate` | `Screen::reset`（§5.3）で空にする |
| | `active` | `Primary` |
| | `selection` | `None` |
| 大きさ | `cols`、`viewport_rows` | **残す** |
| ペン | `current_attrs`、`current_fg`、`current_bg` | 既定 |
| | `current_link` | `None`（既存の動き） |
| | `charsets`、`gl` | `[Ascii; 2]`、`0` |
| モード | `autowrap` | `true` |
| | `origin_mode`、`cursor_key_app_mode`、`bracketed_paste`、`focus_reporting` | `false` |
| | `cursor_visible` | `true` |
| | `mouse_tracking`、`mouse_encoding` | `Off`、`Default` |
| | `sync_output` | `SyncOutput::default()` |
| カーソルの形 | `cursor_style`、`cursor_blinking` | `default_cursor_style`、`default_cursor_blinking` の値（§5.4） |
| | `default_cursor_style`、`default_cursor_blinking`（新設） | **残す** |
| 印字の途中 | `utf8_buf`、`last_leader`、`last_printed` | 空 / `None` |
| パーサー | `parser` | **残す**（すでに Ground） |
| シェルの文脈 | `title`、`title_updated`、`cwd`、`home` | **残す** |
| GUI に渡す途中 | `bell_count`、`shell_events`、`notifications`、`program_status_events`、`fed_change` | **残す** |
| 通知 / OSC 133 の途中 | `last_osc99_id`、`osc99_pending`、`pending_command_line` | **残す** |
| PTY への応答 | `out_buffer` | **残す** |

補足：

- `fed_change` は残すが、`feed` が ESC のイベントを `FedChange::Content` と分類するので、RIS のあとのフレームは必ず描き直される。追加の処理は要らない。
- 新しい画面のセルは `Cell::default()`。invariants §1 の「Fresh grids … stay `Cell::default()`」と同じ扱いで、BCE は使わない（ペンも既定に戻っているので結果は同じ）。
- `title_updated` を残すのは、RIS の直前に来たタイトルの変更を GUI が取りこぼさないため。

### 5.3 `Screen::reset`（`screen.rs`）

`Screen::clear`（`?1049h` で使っている）は、バッファを同じ場所で空にして行数分の空行を入れ直し、カーソル、ビューポート、`follow_live`、`pending_wrap`、スクロール領域、DECSC のスロットを戻す。足りないのは `?1049` の保存スロット（`saved_cursor`）だけなので、これを足した `reset` を作る。

```rust
/// RIS: `clear` plus the `?1049` slot, so nothing saved before the reset can be restored after it.
pub(crate) fn reset(&mut self, viewport_rows: u16) {
    self.clear(viewport_rows);
    self.saved_cursor = None;
}
```

- `scrollback_capacity` はそのまま残るので、RIS のあともスクロールバックは溜まる。
- `VecDeque` の確保済みの領域は使い回す。行のセルは解放されるので、`reset` を打てば履歴の分のメモリは戻る。
- 履歴を見ている途中（`follow_live == false`）でも、RIS で最新の画面に戻る。

### 5.4 カーソルの既定値

`Terminal` は今、構築時に `TerminalDefaults` を受け取ったあと、その値を持っていない。設定画面で変えたときは、GUI が開いている全端末に `set_cursor_style` / `set_cursor_blinking` を呼んで現在値を上書きしている（`app/modal_ops.rs:389`）。この 2 つのメソッドを呼んでいるのは、この設定の経路だけ。

- `Terminal` に `default_cursor_style: CursorStyle` と `default_cursor_blinking: bool` を足す。`with_defaults` で `defaults` の値を入れる。
- `set_cursor_style` / `set_cursor_blinking` は、現在値に加えて**既定値も更新する**。doc コメントに「RIS が戻す先でもある」と書く。
- DECSCUSR（`handle_decscusr`）は現在値だけを変える。既定値には触らない。
- これで GUI 側の変更は要らない。設定の変更は今の経路のまま既定値に届く。

### 5.5 GUI への影響

GUI のコードは変えない。確かめたこと：

- マウス追跡、括弧付きペースト、フォーカス報告、カーソルの表示 / 形 / 点滅、同期出力は、GUI が必要なときに `Terminal` の読み取りメソッドで読んでいる。GUI 側に写しを持っていない。
- カーソルの点滅は DECSCUSR でも変わるので、点滅タイマーの起こし方（`refresh_blink_tick_awake`）は RIS でも同じ経路で追従する。実装計画でこの経路を 1 度たどって確かめる。
- リンクのホバー、サイドバーのプレビュー、リモート端末の表示は、フレームごとに画面の内容から作り直す。RIS は `FedChange::Content` なので、次のフレームで追従する。
- OSC 133 の状態（実行中かどうか）は GUI がイベントから組み立てている。`reset` はふつうのコマンドなので、終わればシェルが D と A を送り、今までどおり進む。

### 5.6 ファイルの大きさ

| ファイル | 今 | 変更後の見込み |
|---|---|---|
| `terminal/reset.rs`（新設） | - | 約 100 行 |
| `terminal/tests/reset.rs`（新設） | - | 約 300 行 |
| `terminal/mod.rs` | 838 行 | 約 855 行（フィールド 2 つ、`mod reset;`、setter の 2 行） |
| `terminal/vt/esc.rs` | 31 行 | 31 行 |
| `screen.rs` | 272 行 | 約 295 行（`reset` とテスト） |

どれも ~1,000 行の目安（#77）に収まる。`ops.rs`（984 行）には足さない。

### 5.7 プラットフォーム

`noriba-terminal` は純 Rust で、OS 固有のコードはない。

- Windows：`ESC c` は同梱の ConPTY を素通しして届く（§1.1 で実測）。直後に `ESC[?1004h` が来るので、フォーカス報告は RIS のあとも有効なままになる。WSL も同じコンソールホストを通る。
- macOS：PTY の出力がそのまま届く。実機の PTY（openpty）でも確かめる（§6.1 の 21、22。2026-11-27 に洋一郎さんが依頼）。

`cargo check-win` と `cargo check-mac` の両方で確かめる。

### 5.8 ドキュメント

- `.agents/rules/invariants.md` の「1. Terminal / VT」：
  - 「Selection Clearing Rules」に RIS を足す（`feed` が選択を消す場合の一覧に `ESC c`）。
  - 新しい項目「RIS (`ESC c`)」：`Terminal::reset_to_initial_state` は全フィールドを `..` なしで分解する。フィールドを足すときは、戻すか残すかをそこに書く。残すのは大きさ、パーサー、シェルの文脈（タイトル、cwd、home）、GUI に渡す途中のキュー、PTY への応答、カーソルの既定値。
- ユーザー向けのドキュメントは `noriba-doc-sync` で確かめる（今の見込みでは、`docs/` に RIS への言及はない）。

## 6. 検証戦略

### 6.1 テスト（TDD）

**`Terminal` の単体テスト**（`terminal/tests/reset.rs` を新設）：

1. 全部のモードとペンを変えてから RIS すると、読み取りメソッドで見える値がすべて新品の `Terminal` と同じになる（DECAWM、DECOM、DECCKM、DECTCEM、`?2004`、`?1004`、`?1000` / `?1002`、`?1006`、`?2026`、SGR、文字セット、SO）。
2. RIS のあとに印字した文字は、左上に、既定の色と属性で、リンクなしで入る。
3. 代替画面にいるときの RIS でプライマリに戻り、どちらの画面も空になる。そのあとの `?1049l` は何も復元しない。
4. スクロールバックが消える：履歴を溜めてから RIS すると、バッファが画面の行数ちょうどになり、上にスクロールできない。
5. RIS のあともスクロールバックは溜まる：行数を超えて出力すると、また上にスクロールできる。
6. 履歴を見ている途中の RIS で、最新の画面に戻る。
7. 選択範囲が消える。
8. スクロール領域が画面全体に戻る（RIS のあと、最下行での改行が画面全体をスクロールさせる）。
9. DECSC のスロットが消える：`ESC 7` → RIS → `ESC 8` で、RIS の前の位置や SGR が戻らない。
10. カーソルの形：`with_defaults`（バー、点滅なし）→ DECSCUSR で変える → RIS → バー、点滅なしに戻る。
11. カーソルの形：`set_cursor_style` / `set_cursor_blinking`（設定の変更）→ DECSCUSR で変える → RIS → 設定で入れた値に戻る。
12. 残すもの：タイトル、cwd、home、ベルの回数、OSC 133 のイベント、通知、OSC 7501 のイベントが、RIS のあとも取り出せる。
13. 残すもの：同じ `feed` の中で RIS の前に出した DSR の応答が、RIS のあとも `drain_out` で取れる。RIS 自身は応答を足さない。
14. 大きさが変わらない：`resize` のあとの RIS で `dims()` が同じ。
15. `ESC` と `c` が別の `feed` に分かれても同じ結果になる。
16. `ESC ( c` は RIS として扱わない（画面が消えない）。
17. RIS だけを `feed` したあとの `take_fed_change` が `FedChange::Content`。
18. 既存の `ris_ends_an_open_osc8_link`（`tests/osc.rs`）がそのまま通る。

**`Screen` の単体テスト**（`screen.rs` の `tests`）：

19. `reset` が `saved_cursor` と `decsc` を消し、`scrollback_capacity` を残す。

**ConPTY の結合テスト**（`crates/noriba-pty/tests/conpty_ris.rs` を新設、Windows のみ）：

20. 同梱ホストの下の PowerShell（`-NoProfile`）が、マウス追跡と赤い文字のあとに `ESC c` と `AFTER` を書く。届いたバイト列に `ESC c` が含まれる。それを `Terminal` に `feed` すると、画面に残るのは `AFTER` だけで、マウス追跡は切れていて、フォーカス報告は有効（ホストが送り直す）。

**macOS の PTY の結合テスト**（`crates/noriba-pty/tests/native_ris_unix.rs` を新設、macOS のみ）：

21. `/bin/sh -c` が、マウス追跡、括弧付きペースト、赤い文字のあとに `ESC c` と `AFTER` を書く。届いたバイト列に `ESC c` が含まれ、`Terminal` に `feed` すると、画面に残るのは左上の `AFTER` だけで、マウス追跡と括弧付きペーストは切れている。
22. `TERM=xterm-256color` で `tput reset` を実行する（Issue #5 が挙げている実際のコマンド）。マウス追跡が切れ、`reset` の前の文字が画面から消える。`tput reset` が出すバイト列は ncurses の版で変わるので、バイト列ではなく端末の状態だけを確かめる。

この 2 つは Windows ではコンパイルの確認（`cargo check-mac`）しかできないので、**Mac の実機で実行してから**タスクを完了にする。

コンパイル時の保証（ゴール 6）はテストではなく、`reset_to_initial_state` の `..` なしの分解そのもので成り立つ。Gate 2 のレビューで、パターンに `..` がないことを確かめる。

### 6.2 noriba-gallery

画面の部品を変えないので、gallery での先行確認はしない。

### 6.3 QA マニフェスト

`docs/qa/terminal-vt.toml` に 3 つ足す（どれも `kind = "auto"`）。

- `VT-027`（`os = ["windows", "macos"]`）：「RIS (`ESC c`, sent by reset / tput reset) returns the terminal to its initial state: both screens blank on the primary screen, scrollback and selection dropped, pen, charsets, modes, scroll region and saved cursors back to defaults, the cursor shape back to the configured one; the size, title, cwd, pending events and replies are kept」。上の 1〜17 と 19 の代表を `tests` に並べる。
- `VT-028`（`os = ["windows"]`）：「Windows: RIS written by a client under the bundled console host reaches the terminal, which then shows only the text written after it; the host re-enables focus reporting right after」。上の 20。
- `VT-029`（`os = ["macos"]`）：「macOS: RIS written by a client on a real PTY reaches the terminal and resets it, and tput reset clears a leftover mouse mode and the screen」。上の 21 と 22。

`ris_ends_an_open_osc8_link` は今のまま `docs/qa/links.toml` の項目に残す。

### 6.4 手動確認（任意、ドッグフーディング）

- WSL / macOS で `printf '\e[?1000h'` のあとクリックしてゴミが入ることを見てから、`reset` で直ることを見る。
- 設定でカーソルをバーにして、`printf '\e[2 q'` のあと `reset` でバーに戻ることを見る。

完了条件（Gate 1 + Gate 2）には含めない。

## 7. レビューと承認ゲート

- [x] 洋一郎さんがこの spec を確認し、承認する（2026-11-27）。
- [x] 承認後、spec をコミットしてから `noriba-plan` で実装計画を書く（`6f5edb46`、`2e575750`）。
- [ ] 実装後、Gate 2 のコードレビューで §4 の監査の観点と、`reset_to_initial_state` のパターンに `..` がないことを確かめる（実装時のセキュリティレビューとブランチ全体レビューでは確認済み、2026-11-27）。
