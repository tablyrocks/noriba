# noriba v0.4.15 手動QAチェックリスト

**対象バージョン:** v0.4.15 (マウス選択のクリップボード連携 — 選択して離すとコピー / 右クリックで貼り付け)
**レビュー担当:** 洋一郎さん
**実施日:** 2026-09-30
**ブランチ:** feature/v0.4.15-mouse-clipboard
**チェックリスト作成時点の HEAD:** `9b7acb1` (QA は最終レビューの修正後の `65085d4` で実施)
**結果:** ✅ ALL PASS (macOS 17/17 pass、Windows 18/18 pass。洋一郎さん手動QA完了)

前提条件:
- Windows 10 22H2 または Windows 11: `target\release\noriba.exe` (`cargo build --release -p noriba-gui`)。設定ファイルは `%APPDATA%\noriba\settings.toml`。
- macOS (Apple Silicon): `cargo run -p noriba-gui` または `noriba.app`。設定ファイルは `~/Library/Application Support/noriba/settings.toml`。
- **macOS の項目 (M-*) に入る前に、Mac 実機で自動ゲートを通しておくこと**: `NORIBA_REQUIRE_METAL=1 cargo test --workspace` と `cargo check-win`。macOS 専用のテスト (マウスを離したときのクリップボード内容、右ボタンの `PendingInput`) はこれまで型チェックしかされておらず、Mac 上では未実行である。
- 設定 schema の変更なし (version bump なし)。`settings.toml` に `[clipboard]` セクションが追加される (`copy_on_select = true` / `right_click_paste = true`、既定は両方 ON)。既存の `settings.toml` / `workspace.toml` はそのままで良い。
- Terminal Settings モーダルは 540×580 DIP になり、新しい "Clipboard" 行 (`Copy on Select: Enabled/Disabled`、`Right-Click Paste: Enabled/Disabled`) が加わる。
- 詳細は spec `docs/superpowers/specs/2026-09-30-noriba-v0.4.15-mouse-clipboard-design.md` を参照。

**変更概要:**
左ボタンでのドラッグ / ダブルクリック / トリプルクリックによる選択を、ボタンを離した時点でクリップボードへコピーする (Copy on Select)。ターミナル本体 (`MainTerminalBody`) での右クリックは、クリップボードの内容を貼り付ける (Right-Click Paste)。どちらも Terminal Settings の Clipboard 行で個別に ON/OFF でき、`[clipboard]` として永続化される。マウストラッキング中のアプリ (vim `mouse=a` / tmux `mouse on`) には右クリックがそのまま届き、Shift+右クリックで noriba 側の貼り付けになる。左以外のボタンは `MainTerminalBody` でだけ、左ボタンの操作中でないときだけ処理する。Windows では `WM_RBUTTONDOWN/UP`、macOS では `rightMouseDown/Dragged/Up` を共有ルーターへ配線した。

**既知のギャップ (本 QA の対象外):** 選択が部分的に上書きされたときの無効化 (alacritty 方式) は roadmap §3.23 のスコープ外。

**既知のギャップ (短いウィンドウ):** `center_in_viewport` はモーダルの高さだけを縮め、各行の位置は上端から固定のため、モーダルが約 538 DIP (クライアント高さ約 562 DIP) より低くなると Clipboard トグル (下端 y+494) がフッター (y+h−44) と重なる。フォローアップは最小ウィンドウ高さ、またはスクロール可能なモーダル本体で、QA 後に roadmap Backlog へ追加する。

**実施状況:** Windows ホストの自動ゲートは `9b7acb1` で実行済み (`cargo test --workspace` 1886 passed / 0 failed / 6 ignored、`cargo fmt --all --check` clean、`cargo clippy --workspace --all-targets -- -D warnings` clean、`cargo check-mac` clean)。最終レビューの修正 (`3d3722e`〜`65085d4`) の後は `input_router` / `modal_terminal_settings` / lib のテストと fmt / clippy / check-mac を再確認した。2026-09-30 に洋一郎さんが Mac 実機の自動ゲートと本チェックリストの手動 QA (macOS M-1〜M-17 / Windows W-1〜W-18) を実施し、すべて pass した。

---

## 1. Windows (W-1 〜 W-18)

準備: メモ帳を開いておく。各項目の前に、必要なら `settings.toml` の `[clipboard]` が両方 `true` であることを確認する (Terminal Settings で確認可)。

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| W-1 | PowerShell 7 で `1..30 \| % { "line $_ abc" }` を実行し、数行をマウスでドラッグ選択して離す。メモ帳に `Ctrl+V` | `Ctrl+Shift+C` を押さなくても、選択した文字列と同じ内容が貼り付く | ✅ PASS |
| W-2 | 単語をダブルクリック、別の行をトリプルクリックし、それぞれ離した直後にメモ帳へ `Ctrl+V` | ダブルクリックは単語、トリプルクリックは行の文字列がコピーされている | ✅ PASS |
| W-3 | メモ帳で `KEEP` と入力して全選択 → `Ctrl+C`。noriba に戻り、選択のない場所を左クリックするだけ (ドラッグなし) を数回行い、メモ帳へ `Ctrl+V` | クリックだけではクリップボードは変わらず `KEEP` のまま | ✅ PASS |
| W-4 | メモ帳で `hello` を `Ctrl+C`。noriba の PowerShell 7 で `echo ` まで入力し、ターミナル本体を右クリック | `hello` が入力行に貼り付く (実行はされない) | ✅ PASS |
| W-5 | メモ帳で 3 行のテキスト (`echo a` / `echo b` / `echo c`) を `Ctrl+C`。PowerShell 7 のプロンプトで右クリック | 3 行が PSReadLine の入力として (bracketed paste で) 入り、自動実行されない。Enter で初めて実行される | ✅ PASS |
| W-6 | PowerShell 5 と WSL の bash / zsh で、W-1 (選択 → メモ帳) と W-4 (右クリックで貼り付け) を行う | すべてのシェルで W-1 / W-4 と同じ結果 | ✅ PASS |
| W-7 | WSL で `vim` を開き `:set mouse=a`。テキスト上で右クリックする。次に `Shift` を押しながら右クリックする (終了は `:q!`) | 右クリックは vim に届き、vim 側の動作 (ビジュアル範囲拡張 / ポップアップメニュー) になる。Shift+右クリックは noriba が貼り付ける | ✅ PASS |
| W-8 | WSL で `tmux`、`Ctrl-b` `:` に続けて `set -g mouse on` を実行し、ペイン上で右クリックする (終了は `exit`) | tmux の右クリックメニューが表示され、noriba の貼り付けは起きない | ✅ PASS |
| W-9 | Terminal Settings (`Ctrl+,`) の Clipboard 行で `Copy on Select` と `Right-Click Paste` を両方 Disabled にして Save。ドラッグ選択して離す → メモ帳へ `Ctrl+V`、右クリックする | 選択してもクリップボードは変わらない (`Ctrl+Shift+C` でコピーは可能)。右クリックしても貼り付かない。v0.4.14 と同じ挙動 | ✅ PASS |
| W-10 | W-9 の設定で Save 後に noriba を終了して再起動し、Terminal Settings を開く。`%APPDATA%\noriba\settings.toml` を開く | 設定が保持されている。`settings.toml` に `[clipboard]` があり `copy_on_select = false` / `right_click_paste = false`。両方 Enabled に戻して Save すると `true` / `true` になる | ✅ PASS |
| W-11 | サイドバーの行、PreviewCard、splitter、PreviewCard の ✕ 位置 (右クリックのみ。左クリックはしない)、toast の各所を右クリックする。toast は次のどちらかで出す。(1) ターミナルで `Start-Sleep 6; echo done` (WSL / macOS は `sleep 6 && echo done`) を実行し、終わる前に別のターミナルへ切り替える (完了 toast)。(2) 背景のターミナルで `exit 1` を実行する (クラッシュ toast) | どれも何も起きない (貼り付け・選択・アクティブ切替・閉じる、いずれも発生しない) | ✅ PASS |
| W-12 | Terminal Settings モーダルを開いたまま、モーダル内外を右クリックする | モーダルは閉じず、背後のターミナルへ貼り付けも起きない | ✅ PASS |
| W-13 | splitter を左ボタンでドラッグし、ドラッグ中に右ボタンを押して離す | 右クリックは無視され、ドラッグが途切れずに続く。左ボタンを離すと確定する | ✅ PASS |
| W-14 | Terminal Settings で `Tab` を押し続けてフォーカスを移す。フォーカス上で `Space` | Bell → Copy on Select → Right-Click Paste → Cancel の順に移る。Copy on Select / Right-Click Paste にフォーカスがあるとき `Space` で Enabled/Disabled が切り替わる | ✅ PASS |
| W-15 | 回帰: (a) 選択して `Ctrl+Shift+C`、`Ctrl+Shift+V`。(b) Explorer からファイルをターミナルへドラッグ & ドロップ。(c) `1..100000 \| % { $_ }` の出力中に選択を作る | (a) 従来どおりコピー / 貼り付けできる。(b) パスが入力される。(c) 出力中も選択が残る (v0.4.13) | ✅ PASS |
| W-16 | pixel snapshot: 実装中に実行済み (gui は `terminal-settings@1.0/1.5` のみ差分、gallery は `modals-t1@1.0/1.5` のみ差分、他のシーンは 0 差分)。レビュー担当が画像を目視で確認する。`cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery` と `$env:NORIBA_SNAPSHOT_BASELINE = "target/pixel-baseline/gui"; cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture; Remove-Item Env:NORIBA_SNAPSHOT_BASELINE` (baseline は `main` で取得) | 差分は上記の Terminal Settings モーダル (Clipboard 行の追加) だけで、画像が意図どおり。他は 0 差分 | ✅ PASS |
| W-17 | vim (`:set mouse=a`) または tmux (`mouse on`) で、先に左ボタンを押し、左を押したまま右ボタンを押してドラッグし、(a) 右 → 左の順、(b) 左 → 右の順に離す (Windows ではマウスキャプチャが両ボタンで共有される) | どちらの順でも noriba が固まらず、キャプチャが解放される。離した後に通常のクリック / 選択が効く。誤った貼り付けが起きない | ✅ PASS |
| W-18 | (1) ウィンドウのクライアント高さを約 600 DIP にして Terminal Settings を開く。(2) 約 540 DIP まで縮めて開き直す。サイズの測り方: DIP = ピクセル ÷ 表示倍率 (例: 150% なら 540 DIP ≈ 810 px)。ウィンドウのクライアント領域の高さで測る | (1) Clipboard 行を含む全項目と Save / Cancel が操作できる。(2) Clipboard 行と Save / Cancel が重なる場合がある (既知のギャップ)。観察結果を記録する | ✅ PASS |

## 2. macOS (M-1 〜 M-17)

準備: テキストエディットを開いておく (プレーンテキスト: `⌘⇧T`)。右クリックはトラックパッドの 2 本指クリック。シェルはログインシェル (zsh / bash) を使う。

| ID | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| M-1 | `seq 1 30` を実行し、数行をドラッグ選択して離す。テキストエディットに `⌘V` | `⌘C` を押さなくても、選択した文字列と同じ内容が貼り付く | ✅ PASS |
| M-2 | 単語をダブルクリック、別の行をトリプルクリックし、それぞれ離した直後にテキストエディットへ `⌘V` | ダブルクリックは単語、トリプルクリックは行の文字列がコピーされている | ✅ PASS |
| M-3 | テキストエディットで `KEEP` を `⌘C`。noriba の選択のない場所を左クリックだけ (ドラッグなし) 数回行い、`⌘V` で確認 | クリップボードは変わらず `KEEP` のまま | ✅ PASS |
| M-4 | テキストエディットで `hello` を `⌘C`。noriba で `echo ` まで入力し、ターミナル本体を 2 本指クリック | `hello` が入力行に貼り付く (実行されない) | ✅ PASS |
| M-5 | テキストエディットで 3 行のテキストを `⌘C`。zsh のプロンプトで 2 本指クリック | 3 行が bracketed paste で入り、自動実行されない。Enter で初めて実行される | ✅ PASS |
| M-6 | ログインシェルが zsh の場合と bash の場合 (`chsh` で切り替えるか `bash` を起動) で M-1 と M-4 を行う | どちらのシェルでも M-1 / M-4 と同じ結果 | ✅ PASS |
| M-7 | `vim` を開き `:set mouse=a`。テキスト上で 2 本指クリックする。次に `Shift` を押しながら 2 本指クリックする (終了は `:q!`) | 2 本指クリックは vim に届き vim 側の動作になる。Shift+2 本指クリックは noriba が貼り付ける | ✅ PASS |
| M-8 | `tmux`、`Ctrl-b` `:` に続けて `set -g mouse on` を実行し、ペイン上で 2 本指クリックする (未インストールなら N/A。終了は `exit`) | tmux の右クリックメニューが表示され、noriba の貼り付けは起きない | ✅ PASS |
| M-9 | Terminal Settings (`⌘,`) の Clipboard 行で両方 Disabled にして Save。ドラッグ選択して離す → テキストエディットへ `⌘V`、2 本指クリックする | 選択してもクリップボードは変わらない (`⌘C` でコピーは可能)。2 本指クリックしても貼り付かない | ✅ PASS |
| M-10 | M-9 の設定で Save 後、`⌘Q` で終了して再起動し、Terminal Settings を開く。`~/Library/Application Support/noriba/settings.toml` を開く | 設定が保持されている。`[clipboard]` があり `copy_on_select = false` / `right_click_paste = false`。Enabled に戻して Save すると `true` / `true` | ✅ PASS |
| M-11 | サイドバーの行、PreviewCard、splitter、PreviewCard の ✕ 位置、toast の各所を 2 本指クリックする。toast は次のどちらかで出す。(1) ターミナルで `Start-Sleep 6; echo done` (WSL / macOS は `sleep 6 && echo done`) を実行し、終わる前に別のターミナルへ切り替える (完了 toast)。(2) 背景のターミナルで `exit 1` を実行する (クラッシュ toast) | どれも何も起きない | ✅ PASS |
| M-12 | Terminal Settings モーダルを開いたまま、モーダル内外を 2 本指クリックする | モーダルは閉じず、背後のターミナルへ貼り付けも起きない | ✅ PASS |
| M-13 | splitter を左ボタンでドラッグし、ドラッグ中に 2 本指クリック (右ボタン) を行う | 右クリックは無視され、ドラッグが途切れずに続く | ✅ PASS |
| M-14 | Terminal Settings で `Tab` を押してフォーカスを移し、`Space` を押す | Bell → Copy on Select → Right-Click Paste → Cancel の順に移り、Copy on Select / Right-Click Paste で `Space` により Enabled/Disabled が切り替わる | ✅ PASS |
| M-15 | vim (`:set mouse=a`) を開いて `Ctrl` を押しながらクリックする (終了は `:q!`) | Ctrl+クリックは左クリックのまま扱われ、vim に左クリックとして届く (右クリック扱いにならず、貼り付けも起きない) | ✅ PASS |
| M-16 | 回帰: (a) 選択して `⌘C`、`⌘V`。(b) Edit メニューの Copy / Paste。(c) Finder からファイルをターミナルへドラッグ & ドロップ。(d) `seq 1 100000` の出力中に選択を作る。(e) (1) ウィンドウ高さ約 600 DIP で Terminal Settings を開き、(2) 約 540 DIP まで縮めて開き直す。サイズの測り方: DIP = ピクセル ÷ 表示倍率 (例: 150% なら 540 DIP ≈ 810 px)。ウィンドウのクライアント領域の高さで測る | (a)(b) 従来どおり。(c) パスが入力される。(d) 出力中も選択が残る。(e) (1) 全項目が操作できる。(2) Clipboard 行と Save / Cancel が重なる場合がある (既知のギャップ)。観察結果を記録する | ✅ PASS |
| M-17 | 別のアプリを前面 (key) にした状態で、背景にある noriba ウィンドウのターミナル本体を 2 本指クリックする (`right_click_paste` は Enabled) | 観察を記録する: 貼り付けが起きるか、noriba が key window になるか。(Windows では先にウィンドウがアクティブ化される。)洋一郎さんが挙動の是非を判断する | ✅ PASS |

---

## 結果記録

2026-09-30 洋一郎さん記入。

| 項目 | 結果 | 備考 |
|---|---|---|
| M-1 〜 M-17 | ✅ 17/17 PASS | Mac 実機の自動ゲートも pass |
| W-1 〜 W-18 | ✅ 18/18 PASS | W-16 pixel snapshot は `terminal-settings` の場面だけに差分 |
