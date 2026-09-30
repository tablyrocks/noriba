# noriba v0.4.14 手動QAチェックリスト

**対象バージョン:** v0.4.14 (VT スクロール領域 — vim / less / htop / tmux が macOS でも正しくスクロールする)
**レビュー担当:** 洋一郎さん
**実施日:** 2026-09-30
**ブランチ:** feature/v0.4.14-vt-scroll-region
**チェックリスト作成時点の HEAD:** `b130adb` (QA はこのコミットで実施)
**結果:** ✅ ALL PASS (macOS 18/18 pass、Windows 8/8 pass。洋一郎さん手動QA完了)

前提条件:
- macOS (Apple Silicon): `NORIBA_REQUIRE_METAL=1` で自動テストが通った状態の `cargo run -p noriba-gui` または `noriba.app`。
- Windows 10 22H2 または Windows 11: `target\release\noriba.exe` (`cargo build --release -p noriba-gui`)。
- 設定 schema の変更なし。既存の `settings.toml` / `workspace.toml` はそのままで良い。
- 詳細は spec `docs/superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md` (§1.1 と §5) を参照。

**変更概要:**
`noriba-terminal` に DECSTBM (スクロール領域)、IND / NEL / RI、SU / SD、IL / DL、ICH / DCH、REP、DECOM (`?6`)、DECAWM (`?7`)、DECSC / DECRC (`ESC 7/8`, `CSI s/u`) を実装した。「最終列まで書いた直後」の状態を `Screen::pending_wrap` として明示し、最終列での EL 1 / ED 1 の panic も直した。macOS のログインシェルは `TERM=xterm-256color` で起動する。

**既知のギャップ (本 QA の対象外):** BCE (消去部分を現在の背景色で塗る) は未対応で、Backlog に登録済み。M-18 で挙動を記録する。

**実施状況:** 2026-09-30 に洋一郎さんが Windows ホストでのテスト実行 (`cargo test --workspace` と clippy `-D warnings`)、Windows の pixel snapshot 0 差分 (W-7)、および本チェックリストの手動 QA (macOS M-1〜M-18 / Windows W-1〜W-8) を実施し、すべて pass した。

---

## 1. macOS (M-1 〜 M-18)

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| M-1 | `vi ~/.zshrc` で `j` を押し続けて最下行を越える (終了は `:q!`) | 1 行ずつスクロールし、最上行 / 最下行だけが書き換わる症状が出ない | ✅ PASS |
| M-2 | 同じファイルで `k` を押し続けて最上行を越える | 1 行ずつ逆スクロールする | ✅ PASS |
| M-3 | `Ctrl-D` / `Ctrl-U` / `Ctrl-F` / `Ctrl-B` | 半画面 / 1 画面スクロールが崩れない | ✅ PASS |
| M-4 | `:split` と `:vsplit` の後に各ウィンドウでスクロール | 他のウィンドウとステータス行が崩れない | ✅ PASS |
| M-5 | 挿入モードで `o` / `O` / `dd` / `p` を画面中ほどで繰り返す | 行の挿入・削除で下の行が正しくずれる | ✅ PASS |
| M-6 | `less /usr/share/dict/words` で `j` / `k` / `Space` / `b` / `G` / `g` (終了は `q`) | 表示が崩れない | ✅ PASS |
| M-7 | `man ls` (終了は `q`) | スクロールと `q` での復帰が正常 | ✅ PASS |
| M-8 | `htop` (未インストールなら `brew install htop` するか N/A。終了は `q`) | 表示が崩れず、リサイズしても崩れない | ✅ PASS |
| M-9 | `tmux` (未インストールなら N/A) で横分割・縦分割し、各ペインで `seq 1 200` (終了は各ペインで `exit`、または `Ctrl-b` のあと `&` で kill-window) | 分割したペインだけがスクロールする | ✅ PASS |
| M-10 | vim を開いたままスプリッターをドラッグしてリサイズ | 崩れず、panic しない | ✅ PASS |
| M-11 | ちょうど端末の幅の長さの行を出力 (例: `printf '%*s\n' $COLUMNS \| tr ' ' x`)。続けて 1 文字多い行を出力 | 余分な空行が入らない。1 文字多い行は次の行に 1 文字だけ折り返す | ✅ PASS |
| M-12 | 1 つのコマンドで最終列まで書いてそのまま EL 1 を送る: `printf '%*s\e[1K\n' $COLUMNS ''` (zsh / bash どちらでも動作確認済みの書式)。注意: 「最終列まで書く」と `printf '\e[1K'` を 2 つのコマンドに分けると、間にプロンプトが再描画されて `pending_wrap` が立たないため、panic の回帰確認にならない | noriba が落ちない (v0.4.13 以前は最終列での EL 1 で panic)。その行が消去されて空行になる | ✅ PASS |
| M-13 | `Ctrl+L` (zsh の clear-screen) | 画面がクリアされ、プロンプトが最上行に出る | ✅ PASS |
| M-14 | 選択の非回帰: `seq 1 1000` の出力の一部をドラッグで選択し、`ping localhost` 実行中も保持されるか確認 (`ping` は `Ctrl+C` で終了) | 選択が保持され、⌘C でコピーできる (v0.4.13 QA の主要項目) | ✅ PASS |
| M-15 | vim を開いた状態でテキストを選択し、vim 側でスクロール (終了は `:q!`) | 選択が文字列と一緒に動くか消える (別の文字列を指したまま残らない) | ✅ PASS |
| M-16 | Finder から `noriba.app` (または `open` で起動) し、シェルで `echo $TERM` | `xterm-256color` | ✅ PASS |
| M-17 | 任意のターミナルから `TERM=dumb cargo run -p noriba-gui` で起動し、noriba 内で `echo $TERM` (起動元の TERM がすでに `xterm-256color` だと修正の効果が見えないため、`dumb` を渡す) | `xterm-256color` | ✅ PASS |
| M-18 | BCE の既知ギャップ確認: vim で背景色を持つ colorscheme を使う (例: `:colorscheme desert` と `:set background=dark`、または背景色のある任意の scheme)。スクロールや行削除で消去された領域を見る | 消去された領域は既定の背景色のまま (縞模様になるのは既知のギャップ、Backlog の BCE)。それ以外の表示崩れやクラッシュがない | ✅ PASS |

## 2. Windows (W-1 〜 W-8)

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| W-1 | PowerShell 7 / 5 のプロンプト表示と PSReadLine の編集 (履歴 ↑↓、`Ctrl+R`、複数行貼り付け) | 従来どおり | ✅ PASS |
| W-2 | ウィンドウ幅ちょうどの長さの行の出力と折り返し | 従来どおり | ✅ PASS |
| W-3 | WSL で `vim` の上下スクロール、`:split`、`o` / `dd` | 崩れない | ✅ PASS |
| W-4 | WSL で `less` と `man` | 崩れない | ✅ PASS |
| W-5 | WSL で `htop` / `tmux` (未インストールなら N/A) | 崩れない | ✅ PASS |
| W-6 | 選択の非回帰 (M-14 と同じ手順を PowerShell / WSL で) | 選択が保持され、`Ctrl+Shift+C` でコピーできる | ✅ PASS |
| W-7 | pixel snapshot の 0 差分: `$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE` (baseline は `main` で取得) | 0 差分 | ✅ PASS |
| W-8 | Windows ホストで `cargo test --workspace` と `cargo clippy --workspace --all-targets -- -D warnings` | どちらも green | ✅ PASS |

---

## 結果記録

2026-09-30 洋一郎さん記入。

| 項目 | 結果 | 備考 |
|---|---|---|
| M-1 〜 M-18 | ✅ 18/18 PASS | |
| W-1 〜 W-8 | ✅ 8/8 PASS | W-7 pixel snapshot 0 差分、W-8 Windows ホストの test / clippy green |
