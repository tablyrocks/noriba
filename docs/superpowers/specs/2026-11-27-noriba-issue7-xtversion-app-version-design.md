# 設計仕様書: XTVERSION の応答にアプリの版を載せる

- **Issue**: #7: XTVERSION reports the noriba-terminal crate version (0.0.1) instead of the noriba release version
- **ステータス**: 承認済み (2026-11-27)
- **日付**: 2026-11-27
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:terminal（`noriba-terminal` の XTVERSION 応答、`noriba-gui` の端末の生成）
- **ブランチ**: `feature/issue-7-xtversion-app-version`

## 1. 背景と課題

- XTVERSION（`ESC [ > 0 q`）は、アプリが端末に名前と版を問い合わせるシーケンス。端末は `ESC P > | <名前> <版> ESC \` で答える。Ink（Claude Code の UI の土台）や tmux が、端末ごとの機能を見分けるために起動時に送る。
- noriba は、どのリリースでも `noriba 0.0.1` と答えている。`write_xtversion`（`crates/noriba-terminal/src/terminal/vt/csi.rs:261`）が `env!("CARGO_PKG_VERSION")` を使っていて、これは書かれているクレート、つまり `noriba-terminal` の版（`0.0.1`）に展開されるため。
  - リリースで版を上げているのは `noriba-gui` / `noriba-viewer` / `noriba-messaging` だけ（今は `0.10.0`）。`noriba-terminal` は `0.0.1` のまま。
  - `write_xtversion` の doc コメントは「タグを打てば版が自動で反映される」と書いているが、実際には反映されない。
- そのため、問い合わせた側は noriba の版で機能を判定できない。将来 noriba が機能を足しても、アプリからは「いつの noriba か」が分からない。
- 既存の結合テスト `xtversion_reply_carries_cargo_package_version`（`crates/noriba-terminal/tests/csi_xtversion.rs:29`）は、テスト側の `env!("CARGO_PKG_VERSION")`（これも `0.0.1`）が応答に含まれることを確かめている。つまり、この不具合を正しい動きとして固定している。
- `docs/qa/*.toml` に XTVERSION を扱う QA 項目はない。

### 1.1 Windows で問い合わせと応答が届くことの確認（実測、2026-11-27）

同梱の ConPTY コンソールホスト（#124）の下で、VT 入力を有効にしたクライアントに `ESC [ > 0 q` を書かせ、noriba 側に届くバイト列と、クライアントが読んだバイト列を記録した（使い捨てのテスト、コミットしていない）。

```
noriba 側に届いた出力:   … READY ESC[>0q
noriba の応答:           ESC P > | noriba 0.0.1 ESC \
クライアントが読んだもの: 1b 50 3e 7c 6e 6f 72 69 62 61 20 30 2e 30 2e 31 1b 5c
```

- 問い合わせは**そのまま届く**。応答の 18 バイトも**そのままクライアントに届く**。
- つまり、`noriba 0.0.1` という応答は Windows でも実際にアプリまで届いている。直す価値がある。

## 2. ゴールと非ゴール

### ゴール

1. noriba が起動した端末は、XTVERSION に `ESC P > | noriba <noriba-gui の版> ESC \` と答える（今のリリースなら `noriba 0.10.0`）。
2. 版は `noriba-gui` の `Cargo.toml` の値から自動で決まる。リリースで版を上げれば、追加の作業なしで応答に反映される。
3. 版を渡されていない端末（テストや gallery が使う `Terminal::new`）は、**名前だけ**を答える：`ESC P > | noriba ESC \`（2026-11-27 に洋一郎さんが選択）。うその版を名乗らず、問い合わせた側はタイムアウトを待たずに済む。
4. `noriba-terminal` は今までどおり純 Rust で、上位のクレートやそのファイルを参照しない。
5. 応答の書式（`noriba` という名前、空白 1 つ、版）と、問い合わせの判定（`>` の intermediate が要る）は変えない。

### 非ゴール

- 版以外の情報（OS、ビルド番号、コミット）を応答に足すこと。
- XTVERSION 以外の問い合わせ（DA2、XTGETTCAP など）への応答。
- `noriba-terminal` などの `0.0.1` のままのクレートの版を上げること（§3 の案 B）。リリース手順の「全クレートの版を上げる」という記述と実際の差は、この Issue では直さない（§5.6 に記録する）。
- 設定で応答を変えたり、止めたりすること。
- リモート端末の表示での応答。ミラー側は `Terminal` に出力を流さないので、応答を作らない（本番で応答を PTY に書き戻すのは `Session::pump` だけ）。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| **A: 端末の生成時に渡す（採用）** | `TerminalDefaults` に版のフィールドを足し、`noriba-gui` が自分の版を入れる | 依存の向き（gui → terminal）を守れる。リリース手順に左右されない。すでにある受け渡し口を使う | `Terminal` にフィールドが 1 つ増える。`TerminalDefaults` を全フィールドで書いているテストを直す |
| B: `noriba-terminal` の版も毎リリース上げる | コードはそのままで、リリースの版上げの対象に `noriba-terminal` を加える | コードの変更がない | 上げ忘れると、また古い版を黙って答え続ける（検出するテストを別に足す必要がある）。「端末の版」と「アプリの版」が同じである理由がコードに現れない |
| C: ビルド時に注入する | `option_env!` や `build.rs` で `noriba-terminal` のビルド時に版を埋め込む | 受け渡しのコードが要らない | `build.rs` だと下位クレートが上位クレートの `Cargo.toml` を読む（依存の向きに反する）。環境変数だと `cargo install` / `xtask bundle` / QA のすべてで設定が要り、忘れると黙って既定値になる |

**推奨と決定：案 A**（2026-11-27、洋一郎さんが選択）。版を知っているのはアプリ（`noriba-gui`）で、端末はそれを教えてもらう側、という関係をそのままコードにできる。`TerminalDefaults` はもともと「アプリが端末に渡す初期値」の置き場所で、本番で端末を作るのは `Session::with_defaults` の 1 か所だけなので、渡し忘れる経路がない。

## 4. セキュリティ影響度判定

| 観点 | 該当 |
|---|---|
| Named Pipe / Unix Domain Socket / DACL | なし |
| シェルコマンドの実行、引数、環境変数 | なし |
| 暗号、nonce、鍵（`noriba-messaging`） | なし |
| WebView2 / WKWebView へのファイル公開、外部リソースの読み込み | なし |
| ターミナルのリンクのパス解決、OSC 8 / OSC 7501 の処理 | なし |
| 信頼できない入力の解析 | なし：問い合わせの判定（`handle_csi` の XTVERSION の分岐）は変えない。変わるのは応答の中身だけ |

**Security Review: Not Required**

確認しておくこと（Gate 2 の通常のレビューで見る）：

1. 応答に入る版は、ビルド時に決まる `&'static str`（`noriba-gui` の `CARGO_PKG_VERSION`）だけ。PTY の出力や設定ファイルなど、実行時の入力から来る文字列は応答に入らない。
2. 版の文字列に制御文字が入ることはない（Cargo の版の書式）。`Terminal` は渡された文字列をそのまま応答に入れるので、`TerminalDefaults::app_version` の doc コメントに「印字可能な ASCII だけを渡すこと」と書く。
3. 正確な版が、端末の中で動くプログラム（SSH の先のものも含む）に伝わるようになる。xterm、Windows Terminal、kitty など他の端末と同じ動きで、今も「noriba であること」は伝えている。受け入れる。

## 5. 詳細設計

### 5.1 `TerminalDefaults`（`terminal/types.rs`）

```rust
pub struct TerminalDefaults {
    pub cursor_style: CursorStyle,
    pub cursor_blinking: bool,
    pub scrollback_lines: usize,
    /// Version of the application that owns the terminal, reported by
    /// XTVERSION (`ESC [ > 0 q`) as `noriba <version>`. `None` (the default)
    /// makes the reply carry the name only. Pass printable ASCII only: it
    /// is written into the reply as is.
    pub app_version: Option<&'static str>,
}
```

- `&'static str` にするので、`TerminalDefaults` は `Copy` のまま。`env!` が返す文字列は `'static`。
- `Default` は `app_version: None`。

### 5.2 `Terminal`（`terminal/mod.rs`、`terminal/vt/csi.rs`、`terminal/reset.rs`）

- `Terminal` に `app_version: Option<&'static str>` を足し、`with_defaults` で `defaults.app_version` を入れる。
- `write_xtversion`：

  ```rust
  let bytes = match self.app_version {
      Some(version) => format!("\x1bP>|noriba {version}\x1b\\"),
      None => "\x1bP>|noriba\x1b\\".to_string(),
  }
  .into_bytes();
  ```

  doc コメントの「`CARGO_PKG_VERSION` … tagging bumps automatically flow through」を、「アプリが `TerminalDefaults::app_version` で渡した版。渡されていなければ名前だけ」に書き換える。
- `reset_to_initial_state`（#5）は全フィールドを `..` なしで分解しているので、フィールドを足すとコンパイルが通らなくなる。`app_version: _` を「**残す**」側に足す（RIS のあとも版は同じ）。invariants §1 の RIS の項目の「Kept」にも足す。

### 5.3 `noriba-gui`

- 今は `App::new`（`app/lifecycle/mod.rs:161`）の中で `TerminalDefaults { … }` を直接書いている。`App::new` は `cargo test` で組み立てられないので、ここを小さな関数に切り出してテストできるようにする。

  ```rust
  /// The defaults every terminal of this app starts from. `app_version` is
  /// this crate's version, so XTVERSION reports the noriba release.
  pub(crate) fn terminal_defaults(
      cursor_style: CursorStyle,
      cursor_blinking: bool,
      scrollback_lines: usize,
  ) -> TerminalDefaults
  ```

  置き場所は `app/lifecycle/` の中で、実装計画で既存のファイルの大きさを見て決める。
- `App.terminal_defaults` はこの関数の結果を持ち、今までどおり `Session::with_defaults` に渡る（新規、復元、Reconnect、テスト用のどの経路も同じ値を使う）。設定の変更（`modal_ops.rs:383`）はカーソルの 2 つのフィールドだけを書き換えるので、版は消えない。

### 5.4 既存のコードへの影響

- `TerminalDefaults { … }` を全フィールドで書いているテストが 3 か所ある（`terminal/tests/cursor.rs:138`、`reflow.rs:369`、`selection.rs:284`）。`..TerminalDefaults::default()` を足す。
- `crates/noriba-terminal/tests/csi_xtversion.rs`：
  - `xtversion_query_produces_dcs_reply_with_noriba_name`：`Terminal::new` の応答が、ちょうど `ESC P > | noriba ESC \` であることを確かめる形に直す。
  - `xtversion_reply_carries_cargo_package_version`：不具合を固定しているので置き換える（§6.1 の 2）。
- gallery（`Terminal::new` を使う）と `vt_record`（録画用の例）は、応答が名前だけになる。gallery は応答を使わない。`vt_record` は応答を書き戻すが、問い合わせた側が待たずに済むことは変わらない。
- `crates/noriba-terminal/tests/vt_golden.rs` の録画データは端末への**出力**で、端末の応答は含まないので変わらない（実装計画で確かめる）。

### 5.5 ファイルの大きさ

| ファイル | 今 | 変更後の見込み |
|---|---|---|
| `terminal/types.rs` | 158 行 | 約 165 行 |
| `terminal/mod.rs` | 851 行 | 約 857 行 |
| `terminal/vt/csi.rs` | 621 行 | 約 626 行 |
| `terminal/reset.rs` | 98 行 | 約 100 行 |
| `app/lifecycle/mod.rs` | 587 行 | 数行の増減 |

どれも ~1,000 行の目安（#77）に収まる。

### 5.6 プラットフォームとドキュメント

- OS 固有のコードはない。Windows では問い合わせも応答も同梱の ConPTY を素通しする（§1.1）。macOS は PTY をそのまま通る。`cargo check-win` と `cargo check-mac` の両方で確かめる。
- `.agents/rules/invariants.md` の「1. Terminal / VT」：RIS の項目の「Kept」に版を足す。XTVERSION の項目を 1 つ足す（版は `TerminalDefaults::app_version` でアプリが渡す。`noriba-terminal` の中で `CARGO_PKG_VERSION` を応答に使わない）。
- README とガイドに XTVERSION の記述はない。`noriba-doc-sync` で確かめる。
- 気づいたこと（この Issue では直さない）：`noriba-release-gate` の手順は「全クレートの版を上げる」と書いているが、実際に上げているのは `noriba-gui` / `noriba-viewer` / `noriba-messaging` だけ。手順の記述を実際に合わせるかどうかは、リリースのときに決める。

## 6. 検証戦略

### 6.1 テスト（TDD）

**`Terminal` の結合テスト**（`crates/noriba-terminal/tests/csi_xtversion.rs`）：

1. 版を渡さない端末（`Terminal::new`）は、ちょうど `ESC P > | noriba ESC \` を答える。
2. 版を渡した端末（`with_defaults` に `app_version: Some("9.8.7")`）は、ちょうど `ESC P > | noriba 9.8.7 ESC \` を答える。`noriba-terminal` 自身の版（`0.0.1`）とは違う値を使い、クレートの版が混ざっていないことを確かめる。
3. `ESC [ 0 q`（`>` なし）には答えない（既存のテスト、変更なし）。

**`Terminal` の単体テスト**（`terminal/tests/reset.rs`）：

4. RIS のあとも XTVERSION の応答が同じ版を含む。

**`noriba-gui` のテスト**：

5. `terminal_defaults(…)` の `app_version` が `Some(env!("CARGO_PKG_VERSION"))`（= `noriba-gui` の版）で、カーソルとスクロールバックの値は引数のとおり。
6. `Session` に `FakePty` と `terminal_defaults(…)` を渡し、`ESC [ > 0 q` を出力として流して `pump` すると、PTY に書き戻される応答が `ESC P > | noriba <noriba-gui の版> ESC \` になる。端末の生成から応答の書き戻しまでを通しで確かめる。

**ConPTY の結合テスト**（`crates/noriba-pty/tests/conpty_xtversion.rs` を新設、Windows のみ）：

7. §1.1 の測定をテストにする。同梱ホストの下のクライアントが `ESC [ > 0 q` を書き、端末（`app_version: Some("9.8.7")`）の応答を読んで 16 進で出力する。クライアントが読んだバイト列が `ESC P > | noriba 9.8.7 ESC \` と一致する。`conpty_sideload.rs` の OSC 7501 のテストと同じ作り。

**macOS の PTY の結合テスト**（`crates/noriba-pty/tests/native_xtversion_unix.rs` を新設、macOS のみ）：

8. `/bin/sh -c` のクライアントが端末を raw にして `ESC [ > 0 q` を書き、返ってきたバイト列を 16 進で出力する。端末（`app_version: Some("9.8.7")`）の応答と一致する。#5 と同じく、**Mac の実機で実行してから**タスクを完了にする。クライアントの書き方（`stty raw -echo` と `dd` / `od`）は実装計画で決め、読み取りは #5 で直した「読み取りスレッドが終わるまで読む」形にする。

### 6.2 noriba-gallery

画面の部品を変えないので、gallery での先行確認はしない。

### 6.3 QA マニフェスト

`docs/qa/terminal-vt.toml` に足す（どれも `kind = "auto"`、番号は実装時の次の空き番号）。

- 両 OS：「XTVERSION (`ESC [ > 0 q`) is answered with `noriba <version>` where the version is the one the application passed when it created the terminal, with the name only when none was passed; a terminal started by noriba reports the noriba release version, and the version survives RIS」。上の 1〜6。
- Windows：「Windows: an XTVERSION query from a client under the bundled console host reaches the terminal and the client receives the reply unchanged」。上の 7。
- macOS：「macOS: an XTVERSION query from a client on a real PTY reaches the terminal and the client receives the reply unchanged」。上の 8。

### 6.4 手動確認（任意、ドッグフーディング）

noriba のターミナルで `printf '\e[>0q'; read -rs -d '\\' reply; printf '%q\n' "$reply"`（bash）を実行し、`noriba 0.11.0` のようにリリースの版が見えることを確かめる。完了条件（Gate 1 + Gate 2）には含めない。

## 7. レビューと承認ゲート

- [x] 洋一郎さんがこの spec を確認し、承認する（2026-11-27）。
- [x] 承認後、spec をコミットしてから `noriba-plan` で実装計画を書く（`5621b7d9`、`9ba2ce64`）。
- [ ] 実装後、Gate 2 のコードレビューで §4 の確認事項を見る（実装時のブランチ全体レビューでは確認済み、2026-11-27）。
