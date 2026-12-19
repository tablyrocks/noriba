# noriba v0.4.11 手動QAチェックリスト

**対象バージョン:** v0.4.11 (統一シェル起動 UX — 単一 "+" ボタン ＆ ShellPickerModal 統合)
**レビュー担当:** 洋一郎さん
**実施日:** 2026-09-26
**ビルド:** feature/v0.4.11-unified-shell-launch
**結果:** ✅ ALL PASS (洋一郎さん手動QA完了・LGTM 承認済み)

前提条件:
- Windows 10 22H2 または Windows 11。
- **本 QA 対象 binary:** `target\release\noriba.exe` (`cargo build --release -p noriba-gui` でビルド済み、Task 4 automated gate 確認済み、`--version` = `noriba 0.4.11`)。
  - Explorer から起動する場合: エクスプローラーで `target\release\noriba.exe` をダブルクリック
  - PowerShell から起動する場合: `.\target\release\noriba.exe` (worktree root からの相対パス)
- `%APPDATA%\noriba\workspace.toml` / `settings.toml` は既存のまま保持して良い (v0.4.11 は設定 schema 破壊的変更なし)。
- 本 QA は spec `docs/superpowers/specs/2026-09-26-noriba-v0.4.11-unified-shell-launch-design.md` §1.3 (SC-1〜SC-10) 及び §5.3 の 11 項目を検証する。

**変更概要 (spec §1.1):**
ProjectHeaderBar 右端に並んでいた 3 つの個別シェル起動 pill ボタン（PS 5 / PS 7 / WSL）を撤去し、単一の `+` ボタン（36×36 Filled スタイル, Material Symbols add アイコン）に集約。クリックまたはキーボードショートカット `Ctrl+Shift+T` のどちらからでも共通の `ShellPickerModal` を起動してシェルを選択・起動する統一シェル起動 UX を導入。右端の専有幅が大幅に削減（約 176px ➔ 52px）され、プロジェクト名表示領域が拡大。内部的にはプラットフォーム別シェル一覧抽象化 Provider (`available_picker_shells`) を導入。

---

## 1. ProjectHeaderBar "+" ボタン表示・マウス操作 (QA-1 〜 QA-3)

- [x] **QA-1 Visual display of single "+" button on ProjectHeaderBar right side (SC-1, SC-2).**
  - **手順:** `target\release\noriba.exe` を起動し、メインウィンドウを表示する。
  - **確認点:**
    - ProjectHeaderBar の右端に単一の "+" ボタンが表示されていること。
    - 旧仕様の 3 つのシェル pill ボタン（"PS 5", "PS 7", "WSL"）が完全に消滅していること。
    - "+" ボタンは 36×36 px の円形 Filled スタイル（サイドバーの「+ New Project」ボタンと同じく、通常時から soft teal チップ背景と teal アイコンで目立つプライマリアフォーダンス）、中央に Material Symbols の `add` アイコン（\u{e145}）が描画されていること。
    - 右端マージンが 16px、上下中央揃えで配置されていること。
  - **期待値:** PASS

- [x] **QA-2 Mouse hover overlay on "+" button (SC-2).**
  - **手順:** マウスカーソルを "+" ボタン上に移動し、ボタンから外す操作を行う。
  - **確認点:**
    - マウスホバー時に 100ms のスムーズな背景ハイライト（円形オーバーレイ）が表示されること。
    - マウスを外した際にスムーズにホバーハイライトがフェードアウトすること。
    - カクつきや再描画アーティファクトが発生しないこと。
  - **期待値:** PASS

- [x] **QA-3 Mouse click on "+" button opens `ShellPickerModal` (SC-3).**
  - **手順:** "+" ボタンを左クリックする。
  - **確認点:**
    - `ShellPickerModal` が画面中央にスムーズにポップアップ表示されること。
    - モーダル内に利用可能なシェル一覧（"1. PS 5", "2. PS 7", "3. WSL"）が縦並びで表示されること。
    - 背後のターミナルやヘッダーが scrim で暗転すること。
  - **期待値:** PASS

---

## 2. ShellPickerModal の選択・起動動作 (QA-4 〜 QA-7)

- [x] **QA-4 `last_spawned_shell` initial focus persistence on modal open (SC-4).**
  - **手順:**
    1. 初回起動時（または直前 spawn 履歴なし）に "+" ボタンをクリックしてモーダルを開く。デフォルトで PS 7 にフォーカス（ハイライト枠）があることを確認する。
    2. "3. WSL" を選択して terminal を 1 つ起動する。
    3. 再度 "+" ボタンをクリックしてモーダルを開く。
  - **確認点:**
    - 直前に起動した "3. WSL" に初期フォーカス（ハイライト）が当たっていること。
    - 次に "1. PS 5" を起動してモーダルを再度開いた場合、初期フォーカスが "1. PS 5" に遷移していること。
  - **期待値:** PASS

- [x] **QA-5 Numeric shortcuts `1`/`2`/`3` in modal immediately spawn PS5/PS7/WSL (SC-6).**
  - **手順:**
    1. "+" ボタン（または `Ctrl+Shift+T`）で `ShellPickerModal` を開く。
    2. キーボードで `1` を押下する。
    3. 再度モーダルを開き、キーボードで `2` を押下する。
    4. 再度モーダルを開き、キーボードで `3` を押下する。
  - **確認点:**
    - `1` 押下で即座にモーダルが閉じ、PowerShell 5.1 ターミナルが新規 spawn されること。
    - `2` 押下で即座にモーダルが閉じ、PowerShell 7 ターミナルが新規 spawn されること。
    - `3` 押下で即座にモーダルが閉じ、WSL ターミナルが新規 spawn されること。
  - **期待値:** PASS

- [x] **QA-6 Enter key in modal confirms focused shell and spawns terminal (SC-7).**
  - **手順:**
    1. モーダルを開く。
    2. 上下矢印キー（`↑` / `↓`）でフォーカスを任意のシェル（例: PS 7 または WSL）に移動する。
    3. `Enter` キーを押下する。
  - **確認点:**
    - モーダルが閉じ、フォーカスされていたシェルが新規 spawn されること。
  - **期待値:** PASS

- [x] **QA-7 Esc key or Scrim click cancels modal without spawning (SC-8).**
  - **手順:**
    1. モーダルを開き、`Esc` キーを押下する。
    2. 再度モーダルを開き、モーダル外の暗転領域（Scrim）をクリックする。
  - **確認点:**
    - どちらの操作でもモーダルが閉じ、ターミナルが新規 spawn されないこと。
    - 既存のターミナルやフォーカス状態が正常に復帰すること。
  - **期待値:** PASS

---

## 3. ショートカット統一 ＆ レイアウト堅牢性 (QA-8 〜 QA-10)

- [x] **QA-8 Keyboard shortcut `Ctrl+Shift+T` opens identical modal with same behavior (SC-5).**
  - **手順:** ターミナルフォーカス中に `Ctrl+Shift+T` を押下する。
  - **確認点:**
    - "+" ボタンをクリックした時と完全に同一の `ShellPickerModal` が開くこと。
    - 初期フォーカス、数字キー `1`/`2`/`3`、Enter、Esc/Scrim クリックの全挙動がマウス起動時と完全に一致すること。
  - **期待値:** PASS

- [x] **QA-9 Long project name expands across reclaimed space without colliding with "+" button (SC-9).**
  - **手順:**
    1. `Ctrl+Shift+R`（または名前横のリネームアイコン）を押して、プロジェクト名を非常に長い文字列（例: `SuperLongProjectNameWithUnifiedShellButtonLayoutVerificationTest2026`）に変更する。
    2. ウィンドウ幅を変更（縮小・拡大）しながら、プロジェクトヘッダーバーの表示を確認する。
  - **確認点:**
    - 旧仕様（3 pill で右端約 176px 専有）に比べてプロジェクト名表示領域が右側に広く拡大していること。
    - 長い名前が右端の "+" ボタン（およびリネーム・削除アイコン）と重ならず、適切にクリップまたは表示されること。
    - ウィンドウリサイズ時にも "+" ボタンが右端 16px の所定位置に正しく留まること。
  - **期待値:** PASS

- [x] **QA-10 Default project (rename/delete hidden) displays and functions correctly with "+" button (SC-10).**
  - **手順:**
    1. デフォルトプロジェクト（"default"）を選択する（リネーム・削除ボタンが非表示の状態）。
    2. ヘッダーバーの配置と "+" ボタンの動作を確認する。
  - **確認点:**
    - プロジェクト名 "default" が左側に表示され、リネーム/削除ボタンが表示されないこと。
    - 右端の "+" ボタンが定位置に表示され、クリック・ホバー・シェル起動が通常通り動作すること。
  - **期待値:** PASS

---

## 4. Release バイナリ総合検証 (QA-11)

- [x] **QA-11 Release binary verification (`target\release\noriba.exe`).**
  - **手順:**
    1. PowerShell で `.\target\release\noriba.exe --version` を実行する。
    2. `.\target\release\noriba.exe` を直接起動し、アプリ全体の基本操作（Project 切り替え、Terminal 作成、閉じる、設定モーダル `Ctrl+,` など）を一巡確認する。
  - **確認点:**
    - `--version` で `noriba 0.4.11` が親コンソールに出力されること。
    - リリースビルドの起動時に空コンソールが開かず、GUI がスムーズに起動すること。
    - 既存機能に退行がなく、メモリリークや異常終了が発生しないこと。
  - **期待値:** PASS

---

## 追加検証 (自動 gate 済み記録)

- [x] **Automated gate 完了確認 (Task 4):**
  - `cargo fmt --all -- --check` clean (0 formatting issues)
  - `cargo clippy --workspace --all-targets -- -D warnings` clean (0 warnings)
  - `cargo test --workspace` clean (all workspace tests passing)
  - `cargo build -p noriba-gui --release` clean
  - `target\release\noriba.exe --version` ➔ `noriba 0.4.11`
- [x] **Final code review (Task 5):**
  - superpowers:requesting-code-review / subagent code review
- [x] **Manual QA 実機確認 (Task 6):**
  - 洋一郎さんによる上記 11 項目の実機検証
