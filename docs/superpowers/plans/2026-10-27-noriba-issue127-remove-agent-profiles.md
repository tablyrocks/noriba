# AI エージェントプロファイル機能の撤回 (Issue #127) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** v0.5.22 の AI エージェントプロファイル (#119, PR #120) をコード・テスト・文書から取り除き、ピッカーと復元を v0.5.21 の挙動に戻して v0.5.24 としてリリースする。

**Architecture:** PR #120 のマージコミット `8b8d0f2f` を `git revert -m 1 --no-commit` で外し、同じブランチに紛れていたプロファイル以外の変更 (`crates/noriba-viewer/src/link.rs` の #103 修正) と v0.5.22 の記録文書を HEAD から復元して 1 コミットにする。その上に互換性テスト、文書、version bump を積み、Dual-Gate (Gate 1 両 OS + Gate 2) で閉じる。

**Tech Stack:** Rust 1.98.1 workspace、git、`cargo xtask qa`、`noriba-cli msg` (Mac への Gate 1 依頼)。

**Spec:** `docs/superpowers/specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md`

## Global Constraints

- ブランチは `feat/remove-agent-profiles` (main `d25d9ae1` = v0.5.23 から)。main 直コミット禁止。push / PR / tag は洋一郎さんの明示指示を待つ。
- コミットメッセージ・ソースコメントは単一行英語。
- `cargo check-win` と `cargo check-mac` の両方が通ること (`-D warnings`)。
- `.agents/rules/` の全ルール (1,000 行ガイドライン、invariant を黙らせない) に従う。
- 残すもの: OSC 7501 バッジ (v0.5.21 #112)、同梱 ConPTY (v0.5.23 #124)、cwd 追跡と復元、`crates/noriba-viewer/src/link.rs` の現在の内容、`docs/qa/results/v0.5.22-*.json`、v0.5.22 の spec / plan / review。
- 設定ファイルの移行コードは書かない (未知キーは無視される)。
- 洋一郎さんが使用中の `noriba.exe` には触れない。Windows Gate 1 の前に C: の空き容量を確認する。

## Review Focus

1. v0.5.22 / v0.5.23 が書いた `workspace.toml` (`profile_id` と `command` を持つ端末) が読め、端末名と `cwd` が保たれる → Task 2 のテスト。
2. v0.5.22 が書いた `settings.toml` (`[[profiles]]` 配列) が読め、他の設定値が保たれる → Task 2 のテスト。
3. macOS で `+` / `Ctrl+Shift+T` がピッカーを開かずログインシェルを起動する (`new_terminal_plan` が候補 1 つで `SpawnNow`) → Task 1 Step 9 で `new_terminal_plan_tests.rs` と `tests/new_terminal_spawn_macos.rs` が v0.5.21 の形で通ることを名指しで確認。
4. 復元時に WSL 端末が `--cd <cwd>` を、ログインシェル端末が `cwd` を受け取る → Task 1 Step 9 で `restore_cwd_tests.rs` と `restored_login_shell_launch_starts_in_the_persisted_cwd` を名指しで確認。
5. Windows の `App::new` が引き続き同梱 ConPTY を入れる (v0.5.23 の `boot_spawn.rs` / `lifecycle/mod.rs` の行が revert で消えていない) → Task 1 Step 6 の diff 確認 + Gate 1 の START-012。

---

### Task 1: PR #120 のマージを revert して型検査を通す

**Files:**
- Modify (revert が触る 90 ファイル。主なもの): `crates/noriba-config/src/{lib.rs,settings.rs,settings_io.rs,workspace.rs}`、`crates/noriba-gui/src/app/{terminal_ops.rs,modal_ops.rs,boot.rs,mod.rs,render.rs,native_modal.rs}`、`crates/noriba-gui/src/app/lifecycle/{boot_spawn.rs,mod.rs,test_support.rs}`、`crates/noriba-gui/src/state/**`、`crates/noriba-gui/src/widget_tree/**`、`crates/noriba-gallery/src/viewer/modal_sections/*`、`README.md`、`README.ja.md`、`docs/qa/session-lifecycle.toml`
- Delete (revert が消す): `crates/noriba-config/src/profile.rs`、`crates/noriba-config/tests/profile_tests.rs`、`crates/noriba-gui/src/detect/`、`crates/noriba-gui/src/app/profile_detection.rs`、`crates/noriba-gui/tests/{profile_launch_tests,new_terminal_profiles_tests,picker_click_tests,picker_profile_tests,picker_refresh_tests,detect_tests,detect_worker_tests}.rs`、`docs/qa/agent-profiles.toml`
- Keep at HEAD (revert 後に戻す): `crates/noriba-viewer/src/link.rs`、`docs/qa/results/v0.5.22-macos.json`、`docs/qa/results/v0.5.22-windows.json`、`docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md`、`docs/superpowers/plans/2026-10-26-ai-agent-profiles.md`、`docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md`
- Conflicts (HEAD 側を採る): `CLAUDE.md`、`Cargo.lock`、`crates/noriba-gui/Cargo.toml`、`crates/noriba-messaging/Cargo.toml`、`crates/noriba-viewer/Cargo.toml`、`docs/history.md`

**Interfaces:**
- Consumes: main `d25d9ae1` (v0.5.23)。
- Produces: `TerminalSpec` / `PersistedTerminalSpec` から `profile_id` と `command` が消え、`SettingsState` から `profiles` が消え、`App::spawn_terminal(NewTerminalShell)` と `boot_spawn::pty_spec_for` が v0.5.21 の形に戻った tree。Task 2〜4 はこの tree を前提にする。

- [ ] **Step 1: ブランチを切る**

Run: `git switch -c feat/remove-agent-profiles main`
Expected: `Switched to a new branch 'feat/remove-agent-profiles'`、`git status --short` が空。

- [ ] **Step 2: マージを revert する (コミットしない)**

Run: `git revert --no-commit -m 1 8b8d0f2f`
Expected: exit 1、`CONFLICT (content)` が上の 6 ファイルにだけ出る。`git diff --name-only --diff-filter=U` がその 6 ファイルと一致する。他のファイルに衝突が出たら止めて報告する。

- [ ] **Step 3: 衝突 6 ファイルは HEAD (v0.5.23) 側を採る**

Run: `git checkout HEAD -- CLAUDE.md Cargo.lock crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml docs/history.md`
Expected: `git diff --name-only --diff-filter=U` が空。`CLAUDE.md` は「Currently at **v0.5.23**」のまま (Task 3 で書き換える)、3 つの `Cargo.toml` は `version = "0.5.23"` のまま (Task 4 で bump)。

- [ ] **Step 4: 残すファイルを HEAD から戻す**

Run: `git checkout HEAD -- crates/noriba-viewer/src/link.rs docs/qa/results/v0.5.22-macos.json docs/qa/results/v0.5.22-windows.json docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md docs/superpowers/plans/2026-10-26-ai-agent-profiles.md docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md`
Expected: `git diff HEAD --stat -- crates/noriba-viewer/src/link.rs docs/qa/results docs/superpowers` が空 (6 ファイルとも HEAD と同一)。

- [ ] **Step 5: プロファイルの残骸を grep する**

Run: `rg -n "Profile\b|profile_id|profile_detection|agent_pty_spec|profile_launch_spec|spawn_terminal_with_profile|detect::|detect_worker|ProfilePicker" crates xtask docs/qa --glob '!docs/qa/results/*'`
Expected: 該当なし。`ShellPicker` / `shell_picker` / `PersistedShellChoice` は別物なので対象外 (正規表現に入れない)。残っていれば手で外し、その行を Step 10 のコミットに含める。

- [ ] **Step 6: v0.5.23 の行が消えていないことを読む**

Run: `git diff HEAD -- crates/noriba-gui/src/app/lifecycle/boot_spawn.rs crates/noriba-gui/src/app/lifecycle/mod.rs`
Expected: 消える行 (`-`) はすべて `command` / `agent_pty_spec` / `profile_id` に関するもの。`conpty` / `bundled` / `console host` を含む行が `-` に 1 行もない。

- [ ] **Step 7: Cargo.lock を実態に合わせる**

Run: `cargo check-win`
Expected: warnings 0 で終了。`git diff --stat -- Cargo.lock` に差分が出てよい (v0.5.22 だけが使っていた依存が落ちる)。

- [ ] **Step 8: macOS 向け型検査とフォーマット**

Run: `cargo check-mac && cargo fmt --all --check`
Expected: どちらも exit 0。

- [ ] **Step 9: ワークスペースのテスト**

Run: `cargo test --workspace 2>&1 | grep -E "^test result:" | awk '{p+=$4; f+=$6; i+=$8} END {print "passed="p" failed="f" ignored="i}'`
Expected: `failed=0`。続けて名指しで Review Focus 3 / 4 を確認する:

Run: `cargo test -p noriba-gui --lib -- new_terminal_plan restore_cwd 2>&1 | grep -E "^test "`
Expected: `crates/noriba-gui/src/state/shell_choice/tests/new_terminal_plan_tests.rs` (候補 1 つで `NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell)` を返す、v0.5.21 の形に戻ったもの) と `restore_cwd_tests.rs` (WSL が `["--cd", "/tmp", "-d", "Ubuntu"]` を受け取る) の全テストが `ok`。どちらのファイルも revert 後に存在しなければ止めて報告する。

Run: `cargo test -p noriba-gui --test new_terminal_spawn_macos --test restore_repair 2>&1 | grep -E "^test |^test result"`
Expected: `new_terminal_spawn_macos` (macOS では `+` がピッカーを開かず `SpawnNow(LoginShell)`) と `restore_repair` が全部 `ok`。Windows では macOS 専用テストは `ignored` でよい。

Run: `cargo test -p noriba-gui --lib -- restored_login_shell_launch_starts_in_the_persisted_cwd 2>&1 | grep -E "^test "`
Expected: `ok`。

- [ ] **Step 10: QA manifest の lint**

Run: `cargo xtask qa lint`
Expected: exit 0 (`docs/qa/agent-profiles.toml` が消え、`session-lifecycle.toml` が v0.5.21 の 2 行に戻っている)。

- [ ] **Step 11: コミット**

```bash
git add -A
git commit -m "revert: remove the AI agent profile feature shipped in v0.5.22 (#127)"
```

Expected: `git show --stat HEAD | tail -1` が約 85 ファイル。`git show HEAD --stat -- crates/noriba-viewer/src/link.rs docs/qa/results docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md` が空 (残すファイルはこのコミットで変わっていない)。

---

### Task 2: 古い設定ファイルがそのまま読める互換性テスト

**Files:**
- Test: `crates/noriba-config/src/workspace.rs` (既存 `mod tests`、`cwd_defaults_to_none_when_missing` の隣)
- Test: `crates/noriba-config/src/settings.rs` (既存 `mod tests`)

**Interfaces:**
- Consumes: Task 1 後の `WorkspaceState` / `PersistedTerminalSpec` (フィールドは `id`, `name`, `shell`, `cwd`, `status` 系のみ) と `SettingsState`。
- Produces: なし (回帰テストのみ)。

- [ ] **Step 1: workspace.toml のテストを書く**

`crates/noriba-config/src/workspace.rs` の `mod tests` に追加:

```rust
#[test]
fn v0_5_22_profile_terminal_loads_as_a_plain_shell_keeping_name_and_cwd() {
    // v0.5.22 / v0.5.23 wrote `profile_id` and `command`; v0.5.24 ignores them (#127).
    let text = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = []

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "Remap"
is_default = true

[[projects.terminals]]
id = "01937a1b-3fe2-7001-8000-000000000001"
name = "Claude Code (PowerShell 7)"
cwd = "C:\\work\\remap\\frontend"
profile_id = "6d2c2c3e-8b7a-4c47-9a6e-0a3d1f2b5c7e"
command = "claude --resume"

[projects.terminals.shell]
kind = "power_shell7"
"#;
    let ws: WorkspaceState = toml::from_str(text).expect("a v0.5.22 file loads");
    let t = &ws.projects[0].terminals[0];
    assert_eq!(t.name, "Claude Code (PowerShell 7)");
    assert_eq!(t.cwd.as_deref(), Some(std::path::Path::new("C:\\work\\remap\\frontend")));
    assert!(matches!(t.shell, PersistedShellChoice::PowerShell7));
}
```

`PersistedShellChoice` は `#[serde(tag = "kind", rename_all = "snake_case")]` なので `PowerShell7` の TOML 表記は `power_shell7` (`settings.rs:726` の既存テストと同じ綴り)。

- [ ] **Step 2: settings.toml のテストを書く**

`crates/noriba-config/src/settings.rs` の `mod tests` に追加:

```rust
#[test]
fn v0_5_22_profiles_table_is_ignored() {
    // v0.5.22 wrote `[[profiles]]`; v0.5.24 has no such field and must still load the rest (#127).
    let text = r#"
[[profiles]]
id = "6d2c2c3e-8b7a-4c47-9a6e-0a3d1f2b5c7e"
name = "Claude Code (PowerShell 7)"
command = "claude"

[profiles.shell]
kind = "power_shell7"
"#;
    let s: SettingsState = toml::from_str(text).expect("a v0.5.22 settings file loads");
    assert_eq!(s, SettingsState::default());
}
```

`SettingsState` は `PartialEq` を derive している (`settings.rs:8`) ので `assert_eq!` がそのまま使える。

- [ ] **Step 3: 走らせる**

Run: `cargo test -p noriba-config -- v0_5_22 2>&1 | grep -E "^test |^test result"`
Expected: 2 本とも `ok`。未知キーは serde が既定で無視するので **最初から通る**。失敗したら (`unknown field`)、どこかに `deny_unknown_fields` が入ったということなので spec §4.3 の前提が崩れる。止めて報告する。

- [ ] **Step 4: コミット**

```bash
git add crates/noriba-config/src/workspace.rs crates/noriba-config/src/settings.rs
git commit -m "test(config): pin that v0.5.22 profile keys in workspace and settings files are ignored (#127)"
```

---

### Task 3: 文書 (撤回の注記、README、CLAUDE.md、history)

**Files:**
- Modify: `docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md:1-2`、`docs/superpowers/plans/2026-10-26-ai-agent-profiles.md:1-2`、`docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md:1-2`
- Modify: `README.md:15`、`README.ja.md:11` (revert で v0.5.21 の文に戻っている行)
- Modify: `CLAUDE.md:7`
- Modify: `docs/history.md` (末尾、`## v0.5.23 ...` 節の後)

**Interfaces:**
- Consumes: Task 1 の tree。
- Produces: なし。

- [ ] **Step 1: v0.5.22 の 3 文書に撤回の注記を入れる**

各ファイルの 1 行目 (`# ...` 見出し) の直後に空行と次の 1 行を入れる:

```markdown
> 2026-10-27: この機能は v0.5.24 (#127) で撤回された。設計書 [`2026-10-27-noriba-issue127-remove-agent-profiles-design.md`](2026-10-27-noriba-issue127-remove-agent-profiles-design.md) を参照。
```

plans / reviews からのリンクは相対パスを `../specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md` にする。

- [ ] **Step 2: README の「Currently at」を v0.5.24 にする**

`README.md:15` を次に置き換える:

```
Currently at **v0.5.24**: bundled ConPTY console host so Claude Code's OSC 7501 status reaches Windows sessions (#124), zero-config real-time AI agent status via OSC 7501 Program Status Protocol (#112), 24 GUI themes (including 1980s retro concepts), 15 terminal schemes, visual theme guides, and LAN terminal messaging. Windows and macOS (Apple Silicon) are both supported. The AI agent launch profiles of v0.5.22 were removed in v0.5.24 (#127): start an agent from a plain shell in the directory it should own.
```

`README.ja.md:11` を次に置き換える:

```
現在のバージョンは **v0.5.24** です。Claude Code の OSC 7501 ステータスが Windows でも届くようにする同梱 ConPTY コンソールホスト (#124)、OSC 7501 (Program Status Protocol) によるゼロコンフィグでの AI エージェント稼働状態・待機状態のリアルタイム検知 (#112)、GUI テーマ全 24 種類 (1980 年代レトロ調テーマ 4 種を含む)、ターミナル配色プリセット全 15 種類、ビジュアルガイド ([`docs/guide/ja/themes.md`](docs/guide/ja/themes.md))、LAN 端末間メッセージングを備えています。Windows と macOS (Apple Silicon) の両方に対応しています。v0.5.22 の AI エージェント起動プロファイルは v0.5.24 で撤回しました (#127)。エージェントは、作業させたいディレクトリで開いた素のシェルから起動してください。
```

Run: `rg -n "profile|プロファイル" README.md README.ja.md`
Expected: 上の 2 行以外に該当なし。

- [ ] **Step 3: CLAUDE.md の現在バージョン**

`CLAUDE.md:7` の `Currently at **v0.5.23** (bundled ConPTY console host so Claude Code's OSC 7501 reaches Windows sessions, #124).` を `Currently at **v0.5.24** (the v0.5.22 AI agent profiles removed; agents start from a plain shell in their own directory, #127).` に置き換える。

- [ ] **Step 4: history.md に v0.5.24 の節を足す**

`docs/history.md` の末尾 (v0.5.23 の節の後) に、既存の節と同じ体裁で追加する。見出しは `## v0.5.24 remove the AI agent profiles (issue #127) (2026-10-27)`。本文は spec §1 の 2 つの理由 (cwd がホームになる信頼境界の問題、ディレクトリは起動 1 回ごとの属性で Remap のような複数コンポーネントのプロジェクトに Project ルートもプロファイル cwd も合わない、結局「素のシェルで cd して claude」が速い)、方式 (`git revert -m 1 8b8d0f2f` + `link.rs` と v0.5.22 の記録を残す)、残したもの (OSC 7501、同梱 ConPTY、cwd 復元)、互換性 (未知キー無視、移行なし、Task 2 のテスト名)、`docs/qa/agent-profiles.toml` を retire でなく削除した判断、#121〜#123 / #126 を not planned で閉じたこと、#47 が v0.5.25 にずれたことを箇条書きで書く。Gate の記録行は Task 6 で足す。

- [ ] **Step 5: コミット**

```bash
git add docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md docs/superpowers/plans/2026-10-26-ai-agent-profiles.md docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md README.md README.ja.md CLAUDE.md docs/history.md
git commit -m "docs: record the v0.5.24 removal of the agent profiles and mark the v0.5.22 documents withdrawn (#127)"
```

---

### Task 4: version bump 0.5.24

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml:3`、`crates/noriba-messaging/Cargo.toml:3`、`crates/noriba-viewer/Cargo.toml:3`、`Cargo.lock`

- [ ] **Step 1: 3 つの `version = "0.5.23"` を `0.5.24` にする**

Run: `rg -n '^version = "0.5.23"' crates/*/Cargo.toml`
Expected: 3 件。置換後は 0 件、`rg -n '^version = "0.5.24"' crates/*/Cargo.toml` が 3 件。

- [ ] **Step 2: Cargo.lock を追従させる**

Run: `cargo check-win`
Expected: exit 0。`git diff --stat -- Cargo.lock` に 3 crate の version 行だけが出る。

- [ ] **Step 3: コミット**

```bash
git add crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml Cargo.lock
git commit -m "chore: bump version to 0.5.24 (#127)"
```

---

### Task 5: Gate 1 (Windows はこの端末、macOS は mac ロールに依頼)

**Files:**
- Create: `docs/qa/results/v0.5.24-windows.json` (`qa run --record`)
- Create (Mac 側): `docs/qa/results/v0.5.24-macos.json`

- [ ] **Step 1: 空き容量と stray process の確認**

Run: `df -h /c | tail -1` と `Get-Process | Where-Object { $_.ProcessName -match 'crash_writer|shortcut_integration|noriba_gui' } | Select-Object Id, ProcessName`
Expected: 空きが 30 GB 以上、stray process なし (あれば `Stop-Process -Force`。`noriba.exe` 単独名は絶対に触らない)。

- [ ] **Step 2: ピクセル基準を bless し直す**

Run: `cargo xtask qa bless`
Expected: exit 0。gallery の Profile Picker showcase 2 行が消えた分、基準が更新される。

- [ ] **Step 3: Windows Gate 1 を記録する (clean tree 必須)**

Run: `git status --short` が空であることを確認してから `cargo xtask qa run --record v0.5.24`
Expected: 全 gate PASS、`docs/qa/results/v0.5.24-windows.json` が生成される。失敗した gate があれば修正して Task 単位でコミットし、再記録する (パイプの exit code を信用せず JSON の verdict を読む)。

- [ ] **Step 4: 記録をコミット**

```bash
git add docs/qa/results/v0.5.24-windows.json
git commit -m "qa: record v0.5.24 windows gate 1 (#127)"
```

- [ ] **Step 5: push の許可を得て Mac に依頼する**

洋一郎さんに `feat/remove-agent-profiles` の push 許可を求める (`git push -u origin feat/remove-agent-profiles`)。push 後、`noriba-cli msg send --role mac` で次を依頼する: `feat/remove-agent-profiles` を fetch / checkout し、`cargo xtask qa bless` で基準を bless し直してから `cargo xtask qa run --record v0.5.24` を実行、結果の JSON をコミットして push し、`win` ロールに PASS / FAIL と失敗 gate 名を返す。

- [ ] **Step 6: 両 OS の verdict を合わせる**

Mac の結果が push されたら `git pull` の後:

Run: `cargo xtask qa merge v0.5.24 && cargo xtask qa status v0.5.24`
Expected: `0 problems`、Dual-Gate の Gate 1 が両 OS とも PASS。

---

### Task 6: Gate 2 (レビュー) と締め

**Files:**
- Create: `docs/superpowers/reviews/2026-10-27-noriba-v0.5.24-remove-agent-profiles-review.md`
- Modify: `docs/history.md` (v0.5.24 の節に Gate の記録行を足す)

- [ ] **Step 1: ブランチ全体のレビューを依頼する**

superpowers:requesting-code-review で、`main..feat/remove-agent-profiles` の diff を spec と plan を渡してレビューさせる。観点: 残すべきもの (`link.rs`、同梱 ConPTY、OSC 7501、cwd 復元) が残っているか、プロファイルの残骸がないか、README / CLAUDE.md / history の整合、Task 2 のテストが spec §4.3 を本当に pin しているか。

- [ ] **Step 2: 指摘を直す**

Critical / Important は直して Task 単位でコミットし、コードを触った場合は Task 5 Step 3 からやり直す (Gate 1 は最終コミットの記録でなければならない)。Minor は review 文書の ledger に残す。

- [ ] **Step 3: review 文書と history の Gate 行**

review 文書を上のパスに保存し、`docs/history.md` の v0.5.24 節に `- Gate 1: ...` (両 OS の記録コミット) と `- Gate 2: ...` (review 文書のパス、critical / important / minor の数と処置) を足す。

```bash
git add docs/superpowers/reviews/2026-10-27-noriba-v0.5.24-remove-agent-profiles-review.md docs/history.md
git commit -m "docs(history): record v0.5.24 agent profile removal release gates (#127)"
```

- [ ] **Step 4: 洋一郎さんに引き渡す**

push / PR 作成 / マージ / tag `v0.5.24` はそれぞれ洋一郎さんの指示を待つ。PR 本文は英語で、spec と Issue #127 を指す。マージ後にメモリ (`project_v0524_remove_agent_profiles_status`) を更新する。
