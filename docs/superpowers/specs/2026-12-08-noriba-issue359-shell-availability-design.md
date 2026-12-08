# 設計仕様書: Windows のシェルの有無の検出と、起動できなかったシェルの表示

- **Issue**: #359: Windows: detect which of PS 5 / PS 7 / WSL are installed and show a shell that cannot start
- **ステータス**: 承認済み (2026-12-08、洋一郎さん)
- **日付**: 2026-12-08
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:terminal, area:ui, os:windows

## 1. 背景と課題

noriba は `powershell.exe` / `pwsh.exe` / WSL のディストリビューションがあるかどうかを一度も確かめていない (2026-12-08 時点の main 98e2ac18 で確認)。

| 場面 | 今の動き | 場所 |
|---|---|---|
| シェルピッカー | PS 5 / PS 7 / WSL の 3 つを固定で並べる | `state/shell_choice/picker.rs` `available_picker_shells` |
| ピッカー / `+` / メニューから起動して失敗 | `tracing::warn!` だけ。画面には何も出ず「押しても何も起きない」 | `app/modal_ops.rs` `confirm_shell_picker` (`let _ = app.spawn_terminal(shell)`)、`request_new_terminal_from` |
| 起動時の復元で失敗 | ログを残してそのタブを黙って閉じる | `app/lifecycle/boot_spawn.rs` `restore_from_workspace` |
| 初回起動 (workspace なし) で失敗 | `?` でそのまま `App::new` が失敗し、noriba 自体が起動しない | `boot_spawn.rs` `first_run` |
| `noriba-cli terminal open` で失敗 | `failed to spawn terminal: ...` を返す (これは良い) | `app/terminal_ipc.rs` |
| `ShellChoice::is_available()` | OS の種類だけで決める (Windows なら PS5 / PS7 / WSL は常に true) | `state/shell_choice/mod.rs` |

PS 7 は入っていない人が多く、いちばん実害が大きいのは「PS 7 を押しても無反応」。`wsl.exe` は Windows に最初から入っているので、ディストリが 1 つも無いと WSL のタブは開いて中に wsl.exe のメッセージが出る。OSS として作者以外の環境で使われると最初につまずく場所になる。

v0.5.22 (#119) には `detect/` モジュールで「実在するシェルだけをピッカーに出す」機能があったが、#127 (v0.5.24) でエージェントプロファイルごと削除された ([ADR 0028](../../adr/0028-agent-profiles-added-then-withdrawn.md) の Consequences「Lost: ... detection that shows only shells that exist」)。そのときの学び (#121): `wsl.exe -l -q` の出力は UTF-16LE、ディストリが無いと名前ではなくメッセージ行を出すことがある。

## 2. ゴールと非ゴール

### ゴール

1. **G1 検出**: Windows で PS 5 / PS 7 / WSL (1 つ以上のディストリ) が使えるかを、UI スレッドを止めずに調べる。
2. **G2 ピッカー**: 使えないシェルのボタンは消さずに無効 (薄く表示) にし、理由をピッカーの中に書く。数字キー 1 / 2 / 3 と並びは変えない。
3. **G3 起動失敗の表示**: ピッカー / `+` ボタン / メニューからの起動が失敗したら、ログだけでなくエラーのモーダルで知らせる。
4. **G4 復元失敗の表示**: 起動時の復元で開けなかったタブは今どおり閉じ、起動後にそれらを 1 つのモーダルにまとめて知らせる。
5. **G5 初回起動**: workspace が無い初回起動で設定のシェルが起動できないときは、noriba を落とさず既定のシェル (PS 5) で開き、G4 と同じモーダルで知らせる。

### 非ゴール

- WSL 1 と WSL 2 の区別 (noriba の挙動はどちらも同じ。表示もしない)。
- ディストリごとのピッカー項目 (今どおり既定のディストリだけ)。
- ディストリが無い状態で復元された WSL タブの扱い (今どおり wsl.exe が自分のメッセージをタブの中に出す)。
- `noriba-cli terminal open` の挙動変更 (すでにエラーを返している)。
- 起動できないシェルの代わりに別のシェルを黙って選ぶこと (G5 の初回起動だけは例外。知らせたうえで PS 5)。
- macOS の検出 (ログインシェルは 1 つで、ピッカーも出ない)。ただし G3 のモーダルは共通の `App` なので macOS でも出る。

## 3. アーキテクチャとアプローチ検討

ブレインストーミングで決めたこと (2026-12-08、洋一郎さん):

| 問い | 決定 | 退けた案 |
|---|---|---|
| ピッカーでの見せ方 | 無効化して理由を書く | 隠す (数字がずれる、理由が分からない) / 変えない (押せるのに動かない) |
| 失敗の知らせ方 | 小さなエラーモーダル | OS 通知 (Windows の設定で通知を切っていると見えない) / 両方 |
| 復元できないタブ | 今どおり閉じ、1 つのモーダルにまとめる | 死んだタブとして残す (セッションのないターミナル状態が要り大きい) / PS 5 で開き直す (WSL の Linux の cwd が使えず、シェルが黙って変わる) |
| WSL 1 / 2 | 区別しない | Version を読んでラベルに出す |
| 検出の時期とスレッド | 起動時とピッカーを開くたびに、ワーカースレッドで | UI スレッドで同期 (PATH にネットワークドライブがあると固まる) / 起動時 1 回だけ (起動中に PS 7 を入れても気づかない) |

検出そのものの方式の比較:

| 案 | 内容 | 評価 |
|---|---|---|
| **A. ファイルとレジストリだけを見る (推奨)** | PS: 起動 (portable-pty) が探す `PATH` (レジストリの system + user から組み直したもの) の各フォルダに `pwsh.exe` / `powershell.exe` があるか (PS 5 はまず `%SystemRoot%\System32\WindowsPowerShell\v1.0\`)。WSL: `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\{guid}\DistributionName` が 1 つ以上あるか | プロセスを起動しない。速く、UTF-16 の出力解析も要らない。`wsl_registry.rs` を流用できる |
| B. 実際に起動して確かめる | `pwsh -NoProfile -Command exit`、`wsl.exe -l -q` を動かす | 確実だが遅い (数百 ms〜秒)、#121 の UTF-16 / メッセージ行の罠を抱え直す、ユーザーのプロファイルを動かさない配慮も要る |
| C. `SearchPathW` | Win32 API に探させる | 探す順に noriba のフォルダやカレントディレクトリが入り、ConPTY の起動 (portable-pty の PATH 探索) と結果がずれうる |

**推奨は A**。検出はあくまで「ピッカーで先に教える」ためのヒントで、正しさの最後の砦は G3 のモーダル (実際の起動の結果) に置く。だから検出が外れても実害は「押してみたらモーダルが出る」だけで済み、軽くて安全な A で十分。

## 4. セキュリティ影響度判定

- 名前付きパイプ / UDS / DACL: 触れない。
- シェルの実行・引数・環境変数: **起動の argv と環境は変えない** (今どおり `pwsh.exe` を名前で起動する)。検出はプロセスを起動せず、`PATH` とレジストリ (HKCU、読むだけ) を見るだけ。
- 暗号 / `noriba-messaging`: 触れない。
- WebView / 外部リソース: 触れない。
- リンクのパス解決 / OSC: 触れない。

**Security Review: Not Required**。エラーモーダルに出すのは自分の PC のシェル名と OS のエラー文で、外へは出ない。

## 5. 詳細設計

### 5.1 検出 (`shell_probe`)

新しいモジュール `crates/noriba-gui/src/shell_probe/` (passcode_store と同じ形: trait + Windows 実装 + fake + worker)。

```rust
/// What the last probe found. `None` field = not probed yet (treated as available).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellAvailability {
    pub ps5: Option<bool>,
    pub ps7: Option<bool>,
    /// At least one WSL distribution is registered.
    pub wsl: Option<bool>,
}

pub trait ShellProbe: Send {
    fn probe(&mut self) -> ShellAvailability;
}
```

- **Windows 実装** (`platform/windows/shell_probe.rs`):
  - `find_on_path(exe, path_var)`: `PATH` を `;` で分け、各フォルダの `<dir>\<exe>` を `std::fs::symlink_metadata` で調べる。**`metadata` / `Path::exists` は使わない**: Microsoft Store 版 PS 7 の `pwsh.exe` は `WindowsApps` の App Execution Alias (reparse point) で、`metadata` はリンク先を辿って失敗する。空のフォルダ名や `"` で囲まれたフォルダを扱う。純粋関数にして、存在確認だけ注入してテストする。
  - PS 5: `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`、無ければその `PATH`。
  - PS 7: その `PATH` の `pwsh.exe`。
  - 探す `PATH` は起動が探す `PATH` (レジストリの system + user から組み直したもの、`noriba_pty::child_base_env("PATH")`、取れなければこのプロセスの `PATH`)。noriba の起動中に入れた PS 7 も次にピッカーを開いたときに見える。
  - WSL: `wsl_registry.rs` に `count_distributions()` を足す (`Lxss` の子キーを列挙し、`DistributionName` が空でないものを数える)。`wsl.exe` の有無は見ない (ディストリが登録されていれば wsl.exe はある)。
- **macOS / その他**: 何も調べず `ShellAvailability::default()` (全部「未調査 = 使える扱い」)。
- **worker** (`shell_probe/worker.rs`): スレッド `noriba-shell-probe` で probe を実行し、結果をチャネルに送って `WakeFn` で UI を起こす。`App` は wake のときに結果を取り込む (passcode_store の `StoreWorker` と同じ流れ)。**実行中に再要求が来たら重ねない** (in-flight フラグ、要求は最大 1 件だけ待たせる)。probe が panic しても 2 回目以降は答えを返し続ける (passcode_store と同じ防御)。
- **依頼するタイミング**: `App` の起動直後に 1 回、`push_shell_picker_modal` のたびに 1 回。
- **テスト**: `AppParts` (`app/lifecycle/mod.rs`、`passcode_store` と同じ場所) に `shell_probe: Box<dyn ShellProbe>` を足し、テストは fake を入れる (実際の PATH やレジストリに依存しない)。

### 5.2 ピッカー (G2)

- `AppState` に `shell_availability: ShellAvailability` を持たせ、worker の結果で更新して `invalidate` する (ピッカーが開いていれば結果がすぐ反映される)。
- `Modal::view` の ShellPicker で、使えないシェルのボタンを `enabled: false` にする (描画は既に `enabled` に応じて半透明: `widget_tree/draw/modal.rs`)。
- 理由は、ボタンの列とキャンセルの間に 1 行で書く。例: `PS 7 was not found on PATH.` / `WSL has no Linux distribution installed.` / 2 つあれば 2 行。ピッカーの高さ (`ModalForm::ShellPicker` の 200 dip) は行数ぶん伸ばす。ボタン (幅 100 dip) の中には書かない。
- 無効なボタンは: クリックしても何もしない、数字キー (`handle_shell_picker_key`) でも何もしない、Enter でも何もしない、Tab のフォーカス移動で飛ばす。
- 初期フォーカス (`Modal::shell_picker`): 「前回のシェル → PS 7 → 最初の使えるシェル → Cancel」の順に、**使えるもの**を選ぶ。
- 検出結果はピッカーを開いている間に変わりうるので、フォーカス中のボタンが無効になったら次の使えるボタン (無ければ Cancel) へ移す。
- `ShellChoice::is_available()` (OS で決まる。設定の持ち回り用) は変えない。名前が近いので、`ShellAvailability` 側の doc コメントで「こちらは PC ごとの実在、あちらは OS ごとの対応」と書き分ける。

### 5.3 エラーのモーダル (G3)

- 新しい `ModalForm::Notice { title: String, lines: Vec<String> }`: 本文の行と OK ボタン 1 つ。Esc / Enter / OK / スクリムのクリックで閉じる。形は `About` に合わせる (focus は OK だけ)。Windows のモーダルウィンドウ / macOS のシートの両方で出る (§5 の Modal Windows and Sheets の決まりに従う)。
- 起動の失敗 (`confirm_shell_picker` の on_complete 内と `request_new_terminal_from` の `SpawnNow`) で、`tracing::warn!` に加えて Notice を出す:
  - タイトル: `Could not open a terminal`
  - 本文: `PowerShell 7 (pwsh.exe) could not be started.`、最後の検出結果がそのシェルを「無い」としていれば `It was not found on PATH.`、続けて OS のエラー文 (`AppError` の Display)。
- モーダルが開いているときは重ねない: `push_modal` 自体は積み重ねを許すので、Notice を出す側で「`modal_stack` が空のときだけ積み、空でなければログだけ」と決める。ピッカーからの起動は on_complete でピッカーが閉じた後なので、ふつうは出る。

### 5.4 復元と初回起動 (G4 / G5)

- `restore_from_workspace` の戻り値の `partial_failure: bool` を、失敗したタブの一覧 `Vec<RestoreFailure { project: String, terminal: String, shell: String, error: String }>` に変える (`terminal` は `TerminalSpec` の表示名)。今どおりそのタブは閉じる。
- `first_run`: 設定 / `--shell` のシェルが起動できなければ、それが既定 (PS 5) でないかぎり既定で 1 回やり直し、失敗を同じ一覧に入れる。既定でも失敗したら今どおり `Err`。
- 一覧が空でなければ、ウィンドウができて最初のフレームが描けるようになった後に Notice を 1 つ出す:
  - タイトル: `Some terminals could not be reopened`
  - 本文: `<project> / <terminal> — PowerShell 7: <error>` を最大 8 行、それ以上は `…and N more.`。初回起動のやり直しは `PowerShell 7 could not be started, so Windows PowerShell was opened instead.`。
- 起動時に OS 通知は使わない (決定どおりモーダル 1 つ)。

### 5.5 ファイルと行数

| ファイル | 変更 |
|---|---|
| `src/shell_probe/{mod,worker,fake}.rs` | 新規 (trait、`ShellAvailability`、worker、fake) |
| `src/platform/windows/shell_probe.rs` | 新規 (PATH 探索、PS 5 / PS 7 / WSL) |
| `src/platform/windows/wsl_registry.rs` | `count_distributions` を追加 |
| `src/state/modal/mod.rs` (現在 980 行) | `Notice` の追加とピッカーの無効化。1,000 行を超えるので Notice を `state/modal/notice.rs` に、ピッカーの view を `shell_picker.rs` に移す (振る舞いを変えない分割、Directive 4) |
| `src/state/modal/shell_picker.rs` | 初期フォーカス、数字キー / Enter / Tab での無効ボタンの扱い |
| `src/app/modal_ops.rs` | 起動失敗で Notice、ピッカーを開くときに probe を依頼 |
| `src/app/lifecycle/{mod,boot_spawn}.rs` | `RestoreFailure` の一覧、初回起動のやり直し、worker の起動、起動後の Notice |
| `src/widget_tree/draw/modal.rs`、`widget_tree/node.rs` | Notice の描画、ピッカーの理由の行 |

## 6. 検証戦略

- **単体テスト (両 OS で動く純粋関数)**: `find_on_path` (空フォルダ、`"` 付き、大小文字、存在確認の注入で App Execution Alias を模す)、`ShellAvailability` からのボタンの有効 / 無効と理由の行、初期フォーカス、数字キー / Enter / Tab が無効ボタンを飛ばすこと、Notice の本文の組み立て (8 行の上限と `…and N more.`)。
- **AppState / App レベル** (`App::new` は `cargo test` で作れないので AppState 側のロジックで、作れるところは test_support の headless App で): fake probe でピッカーの表示が変わる、ピッカーが開いている間に結果が届くとフォーカスが移る、`push_fake_spawn` 相当で起動を失敗させて Notice が積まれる、復元の失敗一覧から Notice が 1 つ積まれる。
- **worker**: in-flight 中の再要求が重ならないこと、panic 後も答えること、結果ごとに wake が呼ばれること。
- **Windows の実機確認 (Gate 1 前の自分の確認)**: `PATH` から PS 7 のフォルダを外した環境で noriba を起動し、ピッカーで PS 7 が薄くなって理由が出る、PS 7 の保存タブが閉じられて起動後にモーダルが出る。Store 版 PS 7 (App Execution Alias) の環境で「ある」と判定される。テストはユーザーの実データ (workspace.toml 以外の設定、PS の履歴) に触らない。
- **QA マニフェスト**: `docs/qa/session-lifecycle.toml` に、ピッカーの無効化、起動失敗のモーダル、復元失敗のモーダル、初回起動のやり直しの項目を `auto` で追加。`docs/qa/modal-window.toml` の MODAL-003 (全モーダルの見た目) の対象に Notice を足す。`SESS-001` の「3-entry」は変わらない。
- **noriba-gallery**: モーダルの showcase は無いので先行検証はしない (ボタンの無効描画は既存の `enabled` を使う)。
- 両 OS で `cargo check-win` / `cargo check-mac`。

## 7. ADR の要否

- **ADR 0036 (新規)**: 「Windows ではシェルの有無を UI スレッドの外でファイルとレジストリから調べ、ピッカーは無いシェルを無効にし、起動の失敗はすべてモーダルで見せる」。[ADR 0028](../../adr/0028-agent-profiles-added-then-withdrawn.md) が削除した「実在するシェルだけを出す検出」を、形を変えて (隠さず無効化、プロセスを起動しない) 戻すので、ADR 0028 を狭める決定にあたる。退けた案: 隠す、同期で調べる、起動して確かめる、OS 通知。
- ADR 0028 の Status を `Accepted (partly narrowed by ADR 0036)` にし、末尾に "Later changes" を足す。README の索引に 0036 を足す。
- ADR は英語で、spec の承認後、PR を Ready にする前に同じブランチで書く。

## 8. レビューと承認ゲート

- この spec を洋一郎さんがレビューし、明示的に承認するまでコミットも plan も始めない。
- 承認後: spec をコミット → `noriba-plan` で plan → 実装 → Gate 1 (両 OS) + Gate 2。
- ルールの更新 (doc-sync で): `.agents/rules/invariants.md` §16 (新しいシェルを足すときは probe にも足す) と §5 (Notice モーダル)、§2 (起動失敗はモーダルで見せる)。
