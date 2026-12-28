# 設計仕様書: noriba-cli が noriba に届かないとき、サンドボックスの可能性を伝える

- **Issue**: #444: Terminal: noriba-cli says a sandbox may be the reason when it cannot reach noriba
- **ステータス**: 承認済み (2026-12-28)
- **日付**: 2026-12-28
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:terminal

## 1. 背景と課題

コード生成 AI エージェント (Claude Code、Codex CLI、Antigravity CLI) のサンドボックスは、`noriba-cli` から noriba 本体への接続を止めることがある (#440)。そのとき、エージェントに見えるのは次の表示だけである。

| 環境 | 表示 | 出しているもの |
| :--- | :--- | :--- |
| macOS | `noriba-cli: cannot communicate with noriba: Operation not permitted (os error 1)` | `noriba-cli` |
| Windows | `noriba-cli: cannot communicate with noriba: アクセスが拒否されました。 (os error 5)` | `noriba-cli.exe` |
| WSL | `<3>WSL (...) ERROR: UtilBindVsockAnyPort:317: socket failed 1` など | WSL (`noriba-cli.exe` は起動していない) |

どの表示にも、サンドボックスが理由かもしれないという情報がない。エージェントは原因を推測するしかなく、利用者も何を調べればよいか分からない。

利用者向けの説明は、#445 で `docs/guide/en/sandbox.md` (日本語は `docs/guide/ja/sandbox.md`) として用意した。この Issue では、失敗したときの表示から、その説明にたどり着けるようにする。

## 2. ゴールと非ゴール

### ゴール

1. `noriba-cli` が IPC エンドポイントを開くときに権限のエラーを受け取ったら、今のエラーの行に続けて、ヒントの行を 1 行出す。
2. WSL では、シェルスクリプトが「Windows のプログラムを起動できなかった」と判断したときに、同じヒントの行を出す。
3. ヒントの行は、サンドボックスが理由「かもしれない」ことと、利用者向けのガイドの URL だけを伝える。
4. ヒントを出さない場合の表示、終了コード、成功したときの速さは変えない。

### 非ゴール

- サンドボックスの中にいることを確実に判定すること。エージェントごとの環境変数には頼らない (3.1 の案 3)。
- サンドボックスの外に出る方法を、表示の中で案内すること。再実行するかどうかも指示しない (3.3)。
- サンドボックスの中から noriba に届くようにすること。#440 の検討の対象で、この Issue では扱わない。
- noriba 本体 (`noriba.exe` / `noriba.app`) の変更。変えるのは `noriba-cli` と WSL のシェルスクリプトだけである。

## 3. アーキテクチャとアプローチ検討

3 つの点について案を比べ、洋一郎さんがそれぞれ案 1 を選んだ。

### 3.1 どのエラーのときにヒントを出すか

| 案 | 条件 | 評価 |
| :--- | :--- | :--- |
| 1 (採用する案) | IPC エンドポイントを開くときに権限のエラーが返ったときだけ | #440 の実測の失敗はすべてこの形 (macOS は `os error 1`、Windows は `os error 5`)。noriba が終了している場合などには出ない |
| 2 | 接続の失敗すべて | noriba が終了しているだけのときにも出て、エージェントを間違った方向に導く |
| 3 | 案 1 + エージェントの環境変数でサンドボックスの中かを確かめる | 変数はエージェントと版に依存する。作り込みに対して得るものが小さい |

### 3.2 WSL のシェルスクリプトの判断のしかた

| 案 | 判断 | 評価 |
| :--- | :--- | :--- |
| 1 (採用する案) | `exec` をやめて終了コードを受け取る。0 以外のときだけ、`noriba-cli.exe --version` を試す。それも起動できなければヒントを出す | 成功したときの速さは変わらない。WSL のエラーの文や終了コードの値に頼らない |
| 2 | WSL が返す終了コードの値で判断する | 値は Microsoft の実装しだいで、`noriba-cli.exe` の値 (0・1・2・3・130) と重なるおそれがある |
| 3 | 標準エラーを取り込んで、WSL のエラーの文を探す | 出力が遅れる。文は内部の関数名と行番号で、変わりやすい |
| 4 | WSL ではヒントを出さない | WSL ではガイドにたどり着けないままになる |

### 3.3 ヒントの文

| 案 | 内容 | 評価 |
| :--- | :--- | :--- |
| 1 (採用する案) | 事実 (サンドボックスかもしれない) と、利用者向けのガイドの URL | 再実行するかどうかは、エージェントと利用者の設定に任せる |
| 2 | 案 1 + 「止まって利用者に伝えよ、再実行するな」 | 利用者が設定した許可の規則による再実行まで止めるおそれがある (#445 の実測では、「1 回だけ」と頼むだけで再実行が止まった) |
| 3 | 案 1 + 「許可されているなら外で再実行する」 | noriba がエージェントに、サンドボックスの外に出る方法を教えることになる |

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: noriba-cli の IPC クライアントのエラー処理、WSL のシェルスクリプト)**

IPC のプロトコル、パイプやソケットの権限、noriba 本体は変えない。ただし、IPC の失敗の表示と、コマンドを起動するシェルスクリプトを変えるので、次の点をレビューで確かめる。

| 観点 | 確かめること |
| :--- | :--- |
| ヒントの文は固定か | ヒントの行は、コンパイル時に決まる固定の文字列だけでできている。実行時の値 (パス、環境変数、引数) を含まない。エージェントの文脈に入る文を、外から変えられない |
| サンドボックスを弱めないか | ヒントは、サンドボックスの外に出る方法を書かない。再実行を勧めも止めもしない。表示が増えるだけで、`noriba-cli` の動作 (再送しない、終了コード) は変わらない |
| スクリプトが新しく起動するもの | 試しの呼び出しは、本番と同じ `$exe` に固定の引数 `--version` を付けたものだけ。利用者の引数や標準入力を渡さない。`--version` は noriba 本体に接続しない |
| スクリプトの既存の守り | #442 の標準入力の扱い (端末なら `/dev/null` に替える、`-` の引数があれば残す)、`WSLENV` の内容、`$exe` の決め方は変えない。引数は `"$@"` のまま渡す |
| 判断の誤り | ヒントが出るのは権限のエラーのときだけで、「かもしれない」と書く。パイプの権限など、ほかの理由のときにも正しい文になっている |
| URL | `https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md` に固定。パスを動かさない決まりは `.agents/rules/invariants.md` §17 にある (#445) |

## 5. 詳細設計

### 5.1 ヒントの文

```
noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba. For the user: using noriba-cli from a sandboxed agent is explained at https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md
```

- 1 行で、標準エラーに出す。今のエラーの行の直後に置く。
- 「reaching noriba」という言い方は、macOS / Windows (接続が止められる) と WSL (Windows のプログラムの起動が止められる) の両方に当てはまる。
- 「For the user:」は、エージェントが利用者への報告に URL を含めることを期待した書き方である。命令の形にはしない。
- 文は `noriba-cli` のほかの表示と同じく英語にする。

### 5.2 noriba-cli (Rust)

変えるのは `crates/noriba-gui/src/bin/noriba-cli/send_result.rs` の `settle` である。接続の失敗の表示を作っている場所は、ここ 1 か所だけである (呼び出しは `main.rs` の 1 か所)。

- 定数 `SANDBOX_HINT` (5.1 の文) を `send_result.rs` に置く。
- `settle` の最後の分岐を、`RoundTripError::NotWritten(e)` かつ `e.kind() == std::io::ErrorKind::PermissionDenied` のときだけ、エラーの行のあとにヒントの行を足すようにする。
  - Rust は、Unix の `EPERM` (1) と `EACCES` (13)、Windows の `ERROR_ACCESS_DENIED` (5) を `PermissionDenied` にする。実測した 2 つの値は、どちらも含まれる。
  - `NotWritten` は「エンドポイントを開けなかった」か「要求を書けなかった」のどちらかで、どちらも noriba が要求を受け取っていない場合である。
- ヒントを出さない場合: `NoReply` (要求を書いたあとに答えがない)、権限以外のエラー (ソケットがない、接続を拒否された、など)、`msg send` の「届いたか分からない」の表示。これらは今のままにする。
- 終了コードは 1 のまま。`msg send` でも同じである (`NotWritten` は、届いていないことが確かなので 1)。
- `NORIBA_IPC` が設定されていないときの `run this inside a noriba terminal` (終了コード 2) は変えない。サンドボックスとは関係がない。

### 5.3 WSL のシェルスクリプト

変えるのは `crates/noriba-gui/src/shell_integration/bin/noriba-cli` である。最後の 2 つの `exec` を、次の形にする。

```sh
if [ -z "$keep_stdin" ]; then
    NORIBA_CLI_STDIN_TTY=1 WSLENV="...:WSL_DISTRO_NAME:NORIBA_CLI_STDIN_TTY" "$exe" "$@" </dev/null
else
    WSLENV="...:WSL_DISTRO_NAME" "$exe" "$@"
fi
code=$?
if [ "$code" -ne 0 ] && ! "$exe" --version >/dev/null 2>&1 </dev/null; then
    echo "noriba-cli: hint: ..." >&2
fi
exit "$code"
```

- 成功したとき (終了コード 0) は、試しの呼び出しをしない。
- 0 以外のときは、`"$exe" --version` を 1 回だけ試す。出力は捨て、標準入力は `/dev/null` にする (#442 と同じ理由)。
  - 試しが成功した: Windows のプログラムは起動できている。失敗は `noriba-cli.exe` 自身のもの (パスコードがない、など) なので、何も足さない。権限のエラーなら、`noriba-cli.exe` がすでに 5.2 のヒントを出している。
  - 試しも失敗した: Windows のプログラムを起動できない。ヒントの行を出す。
- 終了コードは、本番の呼び出しの値をそのまま返す。
- `exec` をやめるので、`noriba-cli.exe` が動いている間、`sh` のプロセスが 1 つ残る。標準入力、標準出力、標準エラーは子がそのまま引き継ぐ。
- ヒントの文は、スクリプトの中に同じ文をもう 1 つ書く。Rust の定数と同じであることは、テストで確かめる (6.)。

### 5.4 文書

| ファイル | 変更 |
| :--- | :--- |
| `docs/guide/en/sandbox.md`、`docs/guide/ja/sandbox.md` | 「うまくいかないとき」に、ヒントの行が出た場合の説明を足す |
| `docs/guide/{en,ja}/viewer.md`、`docs/guide/{en,ja}/messaging.md` | `cannot communicate with noriba` の説明に、ヒントの行が続く場合があることを足す |
| `skills/noriba-viewer`、`noriba-messaging`、`noriba-terminal`、`noriba-list` の `SKILL.md` | 結果の表の `cannot communicate with noriba` の行に、「`hint:` の行が続いたら、その URL を利用者に伝える」を足す |
| `.agents/rules/invariants.md` | §2 の「WSL Binary Command」を `exec` をやめた形に直し、§17 にヒントの条件を 1 行足す |
| `README.md` | 変更なし (#445 でガイドへのリンクを入れた) |

`skills/` を変えるので、リリースのときに dotfiles との同期が要る。

## 6. 検証戦略

### 自動テスト

| テスト | 場所 | 確かめること |
| :--- | :--- | :--- |
| `settle` の単体テスト | `send_result/tests.rs` | `NotWritten` + `PermissionDenied` でヒントの行が付く (`msg send` とそれ以外の両方)。`NotWritten` + ほかのエラー、`NoReply` + `PermissionDenied` では付かない。終了コードは変わらない |
| OS のエラー番号 | 同上 | `from_raw_os_error(1)` (Unix) と `from_raw_os_error(5)` (Windows) が、ヒントの条件に当てはまる |
| スクリプトの文 | `shell_integration/mod.rs` | スクリプトが `SANDBOX_HINT` と同じ文を含む。`--version` の試しが、終了コードが 0 以外のときだけ動く並びになっている。#442 の標準入力の扱いが残っている |
| スクリプトの実行 (macOS) | `shell_integration/mod.rs` (`cfg(unix)`) | 一時フォルダーに偽の `$exe` を置いて `sh` で実行する。(a) いつも失敗する偽物ではヒントが出て、終了コードが保たれる。(b) `--version` だけ成功する偽物ではヒントが出ない。(c) 成功する偽物では試しの呼び出しがない |

既存の `the_wsl_noriba_cli_script_...` のテストは、`exec` があることを確かめているので、新しい形に合わせて直す。

### 実機での確認

- macOS: サンドボックスをかけた Codex CLI から `noriba-cli msg status` を実行して、ヒントの行が出ること。
- WSL: サンドボックスを有効にした Claude Code (または Codex CLI) から実行して、WSL のエラーのあとにヒントの行が出ること。サンドボックスなしで、パスコードのないプロジェクトの `msg status` (終了コード 1) ではヒントが出ないこと。Ctrl+C で `sh` も `noriba-cli.exe` も残らないこと。
- インストール済みのファイルと `target/` の実行ファイルは、直接使わない。コピーを `PATH` の先頭に置いて確かめる (#442、#445 と同じやり方)。

### QA マニフェスト

`docs/qa/viewer.toml` (#442 の行と同じ場所) に、次の行を足す。版は仮に v1.0.1 とする。

1. 権限のエラーで開けなかったとき、エラーの行のあとにヒントの行が出て、終了コードは 1 (自動テスト)。
2. 権限以外の失敗と、答えがない場合には、ヒントが出ない (自動テスト)。
3. WSL のスクリプトは、0 以外で終わって `--version` も起動できないときだけヒントを出し、終了コードを保つ (自動テスト、macOS で実行)。
4. 実際の WSL で、サンドボックスの中からの実行にヒントが出る (手動)。

## 7. ADR の要否

なし。クレート、スレッド、プロセスの境界、依存、プロトコル、保存形式、セキュリティのモデルは変えない。ガイドのパスを動かさない決まりは、#445 で `.agents/rules/invariants.md` に入れた。

## 8. レビューと承認ゲート

2026-12-28 に洋一郎さんが承認した。次は実装計画 (`noriba-plan`) である。
