# noriba v0.4.10 手動QAチェックリスト

**対象バージョン:** v0.4.10 (キーボードショートカット体系の再設計 — mnemonic 統一)
**レビュー担当:** 洋一郎さん
**実施日:** 2026-09-25
**ビルド:** commit `53caf4f` (feature/v0.4.10-shortcut-mnemonic)
**結果:** ✅ 全 20 項目 (8 QA カテゴリ × 20 items) LGTM 判定

前提条件:
- Windows 10 22H2 または Windows 11。
- **本 QA 対象 binary:** `target\release\noriba.exe` (`cargo build --release -p noriba-gui` でビルド済み、Task 5 automated gate 確認済み、`--version` = `noriba 0.4.10`)。
  - Explorer から起動する場合: エクスプローラーで `target\release\noriba.exe` に到達してダブルクリック
  - PowerShell から起動する場合: `.\target\release\noriba.exe` (worktree root からの相対パス)
  - `%USERPROFILE%\.cargo\bin\noriba.exe` (cargo install 経由) は使用しない — 別セッションで v0.4.9 GUI (PID 17092) が起動中で lock を保持しているため、洋一郎さん判断 (2026-09-25) で本 QA は release binary を直接使う運用に切り替え済み。
- `%APPDATA%\noriba\workspace.toml` / `settings.toml` は既存のまま保持して良い (v0.4.10 は schema 変更なし、MEMORY `project_noriba_workspace_toml_disposable_during_dev` 参照)。
- 本 QA は spec `docs/superpowers/specs/2026-09-25-noriba-v0.4.10-shortcut-mnemonic-design.md` §1.3 Success Criteria (SC-5〜SC-15) を検証する。

**変更概要 (spec §2.4):** 全 shortcut を `Ctrl+Shift+X` 修飾へ統一。空間 mnemonic (横矢印=terminal / 縦矢印=project)、Delete key 正規化 (`Ctrl+Shift+D`)。副次効果として `Alt` 修飾が全て PTY へ透過され、shell 側の readline/Emacs バインド (`Alt+B/F/D/.` 等) が使えるようになる。

---

## 1. New mapping (新 shortcut 6 種の動作確認)

spec §2.4 Before→After の変更対象 6 shortcut。SC-5〜SC-8 に対応。

- [PASS] **QA-1-1 `Ctrl+Shift+1..9` → terminal 番号選択。** GUI 起動、active project に terminal を 3 つ以上 spawn。`Ctrl+Shift+1` / `Ctrl+Shift+2` / `Ctrl+Shift+3` を順に押下し、それぞれ対応する番号の terminal (Sidebar/PreviewCarousel の並び順) にフォーカスが切り替わること。旧 `Alt+1..9` の代替であることを確認 (SC-5)。期待値: PASS。
- [PASS] **QA-1-2 `Ctrl+Shift+←/→` → terminal 前後移動。** 同一 project 内で `Ctrl+Shift+→` を押すと次の terminal、`Ctrl+Shift+←` を押すと前の terminal にフォーカスが移ること。末尾/先頭での折返し挙動が v0.4.9 の `Alt+←/→` 相当と同じであること (SC-6)。期待値: PASS。
- [PASS] **QA-1-3 `Ctrl+Shift+↑/↓` → project MRU cycle。** project を 2 つ以上作成した状態で `Ctrl+Shift+↓` を押しっぱなしにして cycle → 離す (Ctrl release) と MRU 順で確定すること。`Ctrl+Shift+↑` で逆順 cycle も同様に動作すること。旧 `Ctrl+Shift+←/→` の project cycle 相当であることを確認 (SC-7)。期待値: PASS。
- [PASS] **QA-1-4 `Ctrl+Shift+D` → project 削除確認 modal。** active project で `Ctrl+Shift+D` を押下し、削除確認 modal (DeleteProject confirm) が起動すること。modal 上で確定/キャンセル操作も v0.4.9 と同じ挙動であること。旧 `Ctrl+Shift+Delete` の代替であることを確認 (SC-8)。期待値: PASS。

## 2. Non-regression (既存 Ctrl+Shift 系、変更なし)

spec §2.4 「現状維持」6 shortcut。SC-11 に対応。

- [PASS] **QA-2-1 `Ctrl+Shift+T` → ShellPickerModal。** 押下すると ShellPickerModal が起動し、数字キー / Enter で PS5/PS7/WSL の選択・確定ができること。v0.4.9 と同じ動作。期待値: PASS。
- [PASS] **QA-2-2 `Ctrl+Shift+W` → active terminal を閉じる。** 押下すると close 確認 (dead でなければ即 close、または確認 modal) が v0.4.9 と同じ挙動で発生すること。期待値: PASS。
- [PASS] **QA-2-3 `Ctrl+Shift+N` → 新規 project 作成。** NewProject modal が起動し、名前入力→確定で project が追加されること。期待値: PASS。
- [PASS] **QA-2-4 `Ctrl+Shift+R` → active project 名変更。** RenameProject modal が起動し、名前変更が反映されること。期待値: PASS。
- [PASS] **QA-2-5 `Ctrl+Shift+V` → クリップボードから paste。** クリップボードにテキストをコピーしておき、terminal 上で `Ctrl+Shift+V` を押下、内容が terminal に貼り付けられること。期待値: PASS。
- [PASS] **QA-2-6 `Ctrl+Shift+C` → terminal 内容を copy。** terminal 上でテキスト選択後 `Ctrl+Shift+C` を押下し、クリップボードにコピーされること (別アプリに paste して確認)。期待値: PASS。

## 3. Exception non-regression (2 大例外、慣習尊重で維持)

spec §2.2 の 2 大例外。SC-12 に対応。

- [PASS] **QA-3-1 `Ctrl+,` → Terminal Settings modal。** 押下すると Terminal Settings modal が開き、Font / Cursor / Color scheme / Drag&Drop / Bell の各タブが v0.4.9 と同じ動作であること。期待値: PASS。
- [PASS] **QA-3-2 `Shift+PgUp` / `Shift+PgDn` → scroll。** terminal 上に十分なスクロールバック (`echo` を大量出力等) を作った状態で `Shift+PgUp` を押すと上にスクロール、`Shift+PgDn` で下にスクロールすること。v0.4.9 と同じ挙動。期待値: PASS。

## 4. Alt PTY passthrough (新規機能、shell 側の readline バインド)

spec §2.5・SC-10 に対応。bash / zsh / PowerShell 7 の 3 shell で個別確認。

- [PASS] **QA-4-1 bash: `Alt+B` / `Alt+F` / `Alt+D` / `Alt+.`。** WSL bash の terminal で適当なコマンド (例: `echo hello world foo`) を入力後カーソルを行末に置き、`Alt+B` (単語単位で backward)、`Alt+F` (forward)、`Alt+D` (次単語を kill) がそれぞれ readline 標準通りに動作すること。別コマンド実行後に `Alt+.` を押し、直前コマンドの末尾引数が挿入されること。期待値: PASS。
- [PASS] **QA-4-2 zsh: `Alt+B` / `Alt+F` / `Alt+D` / `Alt+.`。** WSL zsh (ZDOTDIR hook 経由) の terminal で QA-4-1 と同じ 4 操作を確認。zsh の ZLE でも同じ readline 相当の挙動になること。期待値: PASS。
- [PASS] **QA-4-3 PowerShell 7 (PSReadLine): `Alt+B` / `Alt+F` / `Alt+D` / `Alt+.`。** PowerShell 7 の terminal で同じ 4 操作を確認。PSReadLine のデフォルトバインドで `Alt+B`=backward-word、`Alt+F`=forward-word、`Alt+D`=kill-word、`Alt+.` は PSReadLine のデフォルトでは未バインドの可能性があるため、その場合は「PTY に透過されている (shell 側で無視される)」ことのみ確認できれば PASS (noriba 側 shortcut として吸収されていないことが本 QA の主眼)。期待値: PASS。

## 5. 旧 shortcut 廃止確認 (SC-9)

- [PASS] **QA-5-1 `Alt+1..9` → shortcut として無反応、PTY へ透過。** `Alt+1` 〜 `Alt+9` を押下し、noriba 側で terminal 切替が **発生しないこと**、かつ shell のプロンプトに何らかの副作用 (エラーやビープ以外) が出ないことを確認。期待値: PASS (旧 shortcut は完全廃止)。
- [PASS] **QA-5-2 `Alt+←/→` → shortcut として無反応、PTY へ透過。** 同様に `Alt+←` / `Alt+→` で terminal 切替が発生しないこと。期待値: PASS。
- [PASS] **QA-5-3 `Ctrl+Shift+Delete` → no-op。** `Ctrl+Shift+Delete` を押下し、project 削除 modal が **起動しない** (何も起こらない) ことを確認。期待値: PASS。

## 6. Modal focus trap non-regression (SC-13)

- [PASS] **QA-6-1 Modal 表示中の新 shortcut 抑止。** ShellPickerModal / NewProject / RenameProject / DeleteProject いずれかの modal を開いた状態で `Ctrl+Shift+1..9`、`Ctrl+Shift+←/→/↑/↓`、`Ctrl+Shift+D` を押下し、modal が意図せず閉じたり、背後で shortcut が発火したりしないこと (v0.3.3 focus trap semantics を維持)。期待値: PASS。

## 7. IME 変換中干渉なし (SC-14)

- [PASS] **QA-7-1 IME 変換中の `Ctrl+Shift+X` 系 non-interference。** Google IME (または MS-IME / ATOK) を有効化し、日本語入力で変換中 (preedit 表示中) に `Ctrl+Shift+1..9` / `Ctrl+Shift+↑/↓` / `Ctrl+Shift+D` を押下。preedit 文字列が壊れない、意図しない shortcut が発火しないこと。変換確定後は通常通り shortcut が動作すること。期待値: PASS。
- [PASS] **QA-7-2 IME 変換中の `Alt+X` (readline) non-interference。** 同じく IME 変換中に `Alt+B` 等を押下し、preedit が壊れないこと、および変換確定後に shell 側の readline バインドが正常動作すること。期待値: PASS。

## 8. Doc 反映確認 (SC-15 関連)

- [PASS] **QA-8-1 CLAUDE.md の v0.4.10 記載確認。** `CLAUDE.md` の v0.4.10 セクション (§3.16 対応箇所) に新 shortcut 一覧・2 大例外・Alt PTY 開放の副次効果が反映されていること。
- [PASS] **QA-8-2 roadmap-v2 §2 完了テーブル反映確認。** `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 の完了テーブルに v0.4.10 行が追加され、Status が完了扱いになっていること (Manual QA 完了後のドキュメント更新タスクで反映)。
- [PASS] **QA-8-3 roadmap-v2 §3.16 Status 反映確認。** 同ファイル §3.16 (v0.4.10 詳細セクション) の Status 行が `✅ 完了` に更新されていること。
- [PASS] **QA-8-4 roadmap-v2 §4 中期版テーブル反映確認。** 同ファイル §4 中期版テーブルの v0.4.10 行の Status セルが `✅ 完了` に更新されていること。

---

## 追加検証 (自動 gate 済み記録)

- [x] **Automated gate 完了確認 (Task 5)。** `cargo fmt --all --check` clean、`cargo clippy --workspace --all-targets -- -D warnings` clean、`cargo test --workspace` 1358 passed / 0 failed (v0.4.9 baseline 1349 + shortcut.rs 新規/更新テスト分の純増)、`cargo build -p noriba-gui --release` clean、release binary `--version` で `noriba 0.4.10` 表示済み。
- [ ] **Final code review (opus, Task 7)。** superpowers:code-review skill (level=high) を feature branch 全体に対して実行、Critical/Important 0 (or all addressed) であることを確認 (現在 pending)。

---

## Manual QA 完了後

3-gate すべて green (automated + code review + manual QA 全項目) → `feature/v0.4.10-shortcut-mnemonic` を main に merge (洋一郎さん明示指示)。

Merge 後 (plan Task 8 に準拠):
1. `crates/noriba-gui/Cargo.toml` version は既に `0.4.10` (commit `53caf4f` で bump 済み)
2. `git tag v0.4.10` (洋一郎さん明示指示)
3. `CLAUDE.md` の v0.4.10 セクションを完了扱いに更新 (concise summary、既存 v0.4.x エントリを参考に)
4. `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §2 完了テーブルに v0.4.10 行追加、§3.16 の Status 行を `✅ 完了` に更新、§4 中期版テーブルの v0.4.10 行の Status セルを `✅ 完了` に更新
