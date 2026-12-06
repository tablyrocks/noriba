# ADR 0012: 新しい ConPTY ホスト (conpty.dll + OpenConsole.exe) を同梱し、フルパスで読み込む

**Status:** Accepted
**Date:** 2026-10-26
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** —

## Context

Windows では、noriba の中で Claude Code が OSC 7501 を出さなかった。Claude Code は起動時に `OSC 7501 ; ?` を送り、2 秒以内に端末の返事が stdin に届いたときだけこのプロトコルを使う。noriba の返事は正しかった。原因は OS 標準のコンソールホスト (kernel32 の `CreatePseudoConsole` の先にある conhost) にあった。conhost は、端末からクライアントへ返る OSC を入力の状態機械ですべて捨てる (DCS と CSI は通る)。その結果 v0.4.23 のタイトル検出に戻り、v0.5.21 の状態表示も `msg=` の文も出なかった (設計書 [`2026-10-26-noriba-issue124-bundled-conpty-design.md`](../superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md) §1)。

2026-10-26 に `noriba-pty` の使い捨て spike で測った。Node、PowerShell、WSL bash のどれも、標準ホストでは OSC の返事を受け取れなかった。Windows Terminal の `conpty.dll` + `OpenConsole.exe` を置くと、3 つとも受け取れた。macOS (openpty) には関係がない。Claude Code 側で回避する方法も無い (anthropics/claude-code#103022)。

## Decision

**Windows Terminal のコンソールホスト (`conpty.dll` + `OpenConsole.exe`) を noriba に同梱し、最初のセッションを開く前に `conpty.dll` をフルパスで読み込む** (設計書 D1-D3、D6)。

- **同梱 (D1)**: NuGet の `Microsoft.Windows.Console.ConPTY` 1.25.260930003 (MIT) から x64 と arm64 の組を `crates/noriba-pty/conpty/` にコミットする。出どころとハッシュは `conpty/README.md`、ライセンス本文は `conpty/LICENSE` に置く (G4)。arm64 の組は試していない。
- **埋め込みと読み込み (D2 / D3)**: `noriba_pty::conpty` が `include_bytes!` で埋め込み、`%LOCALAPPDATA%\noriba\conpty\<HOST_VERSION>\` に書き出す (同じバイトなら書かない)。`conpty.dll` はフルパスで 1 プロセスに 1 回だけ読み込む。後から portable-pty が呼ぶ `LoadLibraryW("conpty.dll")` は、読み込み済みのこのモジュールを使う。portable-pty は変えない。
- **失敗しても止めない (G3)**: 書き出しや読み込みに失敗したとき、または `OpenConsole.exe` が DLL の隣に無いときは、標準の conhost のまま動き、ログに出す。
- **逃げ道は環境変数 1 つ**: `OpenConsole.exe` はあるのに起動できない機械 (AppLocker やウイルス対策のルール) のために、`NORIBA_INBOX_CONPTY=1` で同梱ホストを使わない。これは Gate 2 の指摘で足した。設定キーや CLI フラグは作らない (非目標)。
- **テストも同じホスト (G2)**: 本物の ConPTY を開くテストと example は、`ensure_for_tests()` で `%TEMP%` の下に同じホストを入れてから spawn する。

## Alternatives considered

- **標準の conhost のまま使う**: OSC の返事が捨てられ、Claude Code が OSC 7501 を有効にしない (§1)。
- **Claude Code 側で直す / 回避する**: 回避の手段が無い。上流に要望 (anthropics/claude-code#103022) があるだけである (§1)。
- **ビルド時 (`build.rs` / `xtask`) や実行時にダウンロードする**: ビルドをオフラインで閉じたものに保つため、anti-goal とした。同梱すれば、どのテスト実行ファイルも自分だけで動く (§2、§4.1)。
- **settings.toml のキーや CLI フラグでホストを切り替える**: 非目標とした。最初は「切り替えは一切なし」だったが、自動の切り戻しでは救えない「起動できない `OpenConsole.exe`」のために、環境変数 1 つだけを Gate 2 で足した (§2、§6)。
- **portable-pty に手を入れる (パッチや fork)**: 採らなかった。設計書は「最初の spawn の前にフルパスで読み込めば portable-pty は変えずに済む」と書くだけで、パッチと比べた理由は記録していない (§3、§4.2)。

## Consequences

- **良い点**: Windows でも Claude Code が OSC 7501 を使い、待ちの種類の表示と `msg=` の文が出る ([ADR 0027](0027-osc7501-single-source-of-agent-status.md))。
- **ホストは 1 プロセスに 1 回、最初の spawn の前に読む**: `App::new` が `from_parts` の前に入れる。遅れた `load` は `AlreadyLoaded` のエラーになり、黙って何もしないことはない。`OpenConsole.exe` が消えると `conpty.dll` は黙って conhost を起動するので、`active_host()` が `HostMissing` を報告する (`.agents/rules/invariants.md` の Bundled Console Host)。
- **動きの違い**: 新しいホストは起動時に DA1 (`CSI c`) を聞くので、noriba が答えるようにした (G5)。クライアントの出力をそのまま流し、最初の画面消去や `OSC 0` のタイトル差し込み、末尾の色付き空白の `ESC[K` への書き換えをしない (§5)。
- **大きさと置き場所**: Windows の実行ファイルはそれぞれ約 1.2 MB 大きくなる。ユーザーが書ける場所に実行ファイルを置くが、DLL はフルパスで読み、起動のたびに埋め込みのバイトと比べる (§6)。
- **更新の手順**: `conpty/README.md` に書いてある。新しい `.nupkg` を取って 4 ファイルを差し替え、ハッシュを記録し、`HOST_VERSION` を上げる (書き出し先のディレクトリも変わる)。そのあと OSC 7501 の往復テストと Windows の Gate 1 を回す。
- README (英 / 日) のライセンスの節に、同梱ホストと MIT ライセンス、`NORIBA_INBOX_CONPTY=1` を書いた。

## References

- 設計書 [`2026-10-26-noriba-issue124-bundled-conpty-design.md`](../superpowers/specs/2026-10-26-noriba-issue124-bundled-conpty-design.md) (§1-§6)
- Gate 2 レビュー [`2026-10-26-noriba-v0.5.23-bundled-conpty-review.md`](../superpowers/reviews/2026-10-26-noriba-v0.5.23-bundled-conpty-review.md)
- 出どころと更新の手順 [`crates/noriba-pty/conpty/README.md`](../../crates/noriba-pty/conpty/README.md)、ライセンス [`crates/noriba-pty/conpty/LICENSE`](../../crates/noriba-pty/conpty/LICENSE)
- `docs/history.md` の v0.5.23 (Issue #124)
