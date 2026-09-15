# noriba v0.3.2 P5 cwd tracking Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** v0.3.1 で schema と debounced save は用意済みなのに `None` のまま置かれている `TerminalSpec.cwd` を、**shell が cd するたび OSC 7 payload から自動追随して埋める** producer と、**再起動時にその値を活かして shell を保存済み cwd で spawn する** consumer を実装し、v0.3.2 の中核機能 "cwd 追随" をリリースする。

**Architecture:** OSC 7 (`ESC ] 7 ; file://<host><path> ESC \`) を de facto 標準の cwd 伝達手段として採用 (spike で PowerShell / cmd / WSL bash / zsh の 4 パターン実測 OK)。3 層に分けて配線する: (1) `noriba-terminal` の `Terminal` に `cwd: Option<String>` field + `handle_osc` の `b"7"` case + `cwd()` getter を追加、既存 title と対称な API に。(2) `noriba-gui` 側では `Session::observed_cwd()` を title と同 pattern で追加し、`App::sync_terminal_cwds()` を per-frame pump 後に呼び出して `TerminalSpec.cwd` に mirror (差分あれば `mark_dirty()`)。(3) `ShellChoice::to_pty_spec` に shell 別 OSC 7 hook injection を仕込む — PowerShell は既存 `-Command "..."` に prompt 上書き文を追加 (additive wrap で `$PROFILE` の既存 prompt を尊重)、cmd は `/K "prompt $E]7;..."` を追加、WSL は spawn 後に shell-agnostic init bytes を pty.write する (bash `PROMPT_COMMAND` / zsh `precmd_functions` を `$BASH_VERSION` / `$ZSH_VERSION` 判定で分岐)。restore path では `ShellChoice::to_pty_spec` に `Option<PathBuf>` の restore_cwd 引数を追加し、PS/cmd は portable-pty の `CommandBuilder.cwd` 経由、WSL は `wsl.exe --cd <path>` argv 経由で spawn 時 cwd を反映。

**Tech Stack:** Rust 1.98.1 (pinned)、`windows` crate `=0.62.2` (pinned)、workspace edition 2024 / resolver 3、`portable-pty` 0.8 (既存 `noriba-pty`)、`std::path::PathBuf` / `std::ffi::OsString` (既存)、`serde` / `toml` (P4 で導入済み)、追加 crate なし。

**Spec:** [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](../specs/2026-09-11-noriba-ui-reset-design.md) の §5.6 (Name / cwd 自動追随) / §7.1 P5 行 / §8 Open Item #1 (spike で解決済み → [`docs/superpowers/spikes/2026-09-15-cwd-detection.md`](../spikes/2026-09-15-cwd-detection.md))。plan は spike findings §5 (Terminal 側 / GUI 側 / Shell integration snippet / Config 面) と §6 (落とし穴) を実装単位に分割する。executors は spec + spike + 本 plan を全部読むこと。

## Global Constraints

Copied verbatim from the spec, spike, and CLAUDE.md. Every task's requirements implicitly include this section.

- **Target OS:** Windows 10 22H2 / Windows 11 のみ。`windows` crate / ConPTY / GUI コードは `#[cfg(target_os = "windows")]` gate。`noriba-terminal` / `noriba-input` / `noriba-config` は pure Rust 維持。
- **Rust toolchain:** 1.98.1 pinned via `rust-toolchain.toml`; do not bump.
- **`windows` crate:** `=0.62.2` pinned in workspace deps; do not bump.
- **Workspace edition:** 2024, `resolver = "3"`.
- **Comments:** English only (CLAUDE.md)。日本語コメントは書かない。
- **Commit messages:** English, one-line (CLAUDE.md、Conventional Commits `feat(...)` / `test(...)` / `docs(...)` / `chore(...)`)。
- **OSC 7 payload 仕様:** `ESC ] 7 ; file://<host><path> ST` (ST = `ESC \` または `BEL`)。`file://` prefix と `<host>` は捨てる (loopback 前提)、`<path>` を `TerminalSpec.cwd` に格納する。
- **Path normalization:** backslash (`\`) を forward slash (`/`) に置換しない — Windows path は Windows path のまま保持する (PowerShell / cmd は `C:\Users\...`, WSL は `/home/...`)。URL percent-decode は行う (`%20` → 空白 等) — printf/prompt が空白等をエンコードするケースへの備え。
- **Idempotency:** OSC 7 は shell の prompt ごとに fire するので、`sync_terminal_cwds` は「新値が old と同一なら skip」guard 必須 (WSL では 1 prompt で 2 回 fire する — spike §6 参照)。
- **PowerShell `$PROFILE` 尊重:** noriba の OSC 7 injection は `$PROFILE` を dot-source した後に **additive** に prompt を wrap する。ユーザの oh-my-posh / starship / hand-written prompt を上書きしない。
- **cmd 起動時 echo:** `prompt $E]7;...` の初期設定コマンドが 1 行画面に出るのは spec §11 に注記予定 (spike §6)。UI 側での対策は本 plan スコープ外。
- **WSL fish 未対応:** spike §5.3 通り fish / nushell は v0.4.0 送り。本 plan の shell-agnostic wrapper は bash + zsh のみ判定する (fish の pwd hook は無視される想定)。
- **Debounced save:** cwd 更新は既存 P4 の `mark_dirty()` 経由で 500ms debounced save に載せる。頻繁な cd でも I/O は落ち着く。
- **Restore path cwd 適用:** 起動時 `AppState::from_workspace` で復元された `TerminalSpec.cwd` が `Some(path)` の場合、spawn 時に (PS/cmd なら) `CommandBuilder.cwd(path)` / (WSL なら) `wsl.exe --cd <path>` を通す。復元 path が存在しなくても shell 起動は続行 (shell の default cwd に fallback、warn ログ 1 回)。
- **Non-goals (本 plan スコープ外):**
  - Project 追加 / rename / delete UI (別 brainstorming セッションで discovery 起点で進める)
  - キーボードショートカット inventory (spec §8 Open Item #2、別 plan)
  - fish / nushell 対応 (v0.4.0)
  - OSC 7 payload の完全 RFC 8089 準拠 (今回は簡易 parser)
  - UI 上での cwd 表示 (現状 spec に UI 要件なし、side-channel 用途のみ)
  - Session crash 時の cwd 復元強化 (spec §8 Open Item #6、P4 で defer 済み)
- **Branch:** `feature/ui-reset-p5-cwd` 単一 branch (memory `feedback_feature_branch_workflow` 準拠)。各 Task 独立 commit、TDD 順序 (test → run to fail → implement → run to pass → commit)。ローカル merge → main は洋一郎さん明示指示待ち、push は絶対的に明示指示待ち。
- **Safety:** `--no-verify` / `--force` / `git reset --hard` / `git checkout .` / `git clean -f` は洋一郎さん明示指示のみ。
- **各 Task 末で緑必須:**
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`

## Setup (prerequisite before Task 1)

- 現 `main` HEAD (`0d1b441 chore(fmt): normalize struct-literal wrapping in noriba-config` の上、`v0.3.1` tag + 5 commits 先行) から:
  - `git switch -c feature/ui-reset-p5-cwd`
  - `git status` clean を確認
- `cargo build --release --workspace` が現状 branch 上で通ることを sanity check
- `cargo run -p noriba-gui` で v0.3.1 の挙動を目視確認 (spawn → cd → 何も persist されない = 現状の Task 前) — 各 Task で「新しく何が変わったか」を体感で比較できるようにするため

## File Structure

各 Task が作成 or 変更するファイルの responsibility map。

- **`crates/noriba-terminal/src/terminal.rs`** — `Terminal` 構造体に `cwd: Option<String>` field + `handle_osc` の `b"7"` case (OSC 7 payload parse + percent-decode + host prefix strip) + `cwd()` getter + inline unit tests (Task 1)
- **`crates/noriba-gui/src/session.rs`** — `observed_cwd()` accessor 追加 (Task 2)
- **`crates/noriba-gui/src/app.rs`** — `sync_terminal_cwds()` method 追加 + `render()` 内で `sync_terminal_names()` の直後に呼び出し追加 (Task 3)、`pty_spec_for` / `spawn_terminal` / restore path で `restore_cwd: Option<PathBuf>` を通す (Task 7)
- **`crates/noriba-gui/src/state/shell_choice.rs`** — `ShellChoice::to_pty_spec` シグネチャ変更 (`restore_cwd: Option<&Path>` 引数追加、返り値を `(PtySpec, ShellInit)` に)、PowerShell の `-Command` string に OSC 7 additive prompt wrap 追加 (Task 4)、cmd の argv に `prompt $E]7;...` 追加 (Task 5)、WSL の post-spawn init bytes を `ShellInit::SendBytes` として返す + `--cd` argv 追加 (Task 6, Task 7)
- **`crates/noriba-gui/src/state/mod.rs`** — `ShellInit` enum を `shell_choice.rs` から re-export (Task 6)
- **`crates/noriba-pty/src/conpty.rs`** — `PtySpec` 構造体に `cwd: Option<PathBuf>` field 追加、`WindowsPty::spawn_with_wake` で `CommandBuilder.cwd(&path)` 呼び出し (Task 7)
- **`crates/noriba-pty/src/fake.rs`** — `PtySpec` の新 field を drop すればよい (FakePty は spec を受け取るが cwd は無視) — Task 7 内で参照するかどうか判断
- **`crates/noriba-gui/tests/state_semantics.rs`** — OSC 7 → `TerminalSpec.cwd` の end-to-end 統合テスト (FakePty ベース) 追加 (Task 8)
- **`docs/manual-qa-v0.3.2.md`** ⭐ 新規 — v0.3.1 QA doc をベースに v0.3.2 cwd 追随セクション追加 (Task 9)

依存グラフ (invariant 維持):
- `noriba-terminal` は引き続き pure Rust (`windows` crate ゼロ依存) を維持 — Task 1 で file field と OSC 7 handler を足すだけ、OS 依存 API を持ち込まない
- `noriba-gui` の Windows-only cfg gate は変更なし
- `noriba-pty` の `PtySpec` に cwd を足すが、これは portable-pty の `CommandBuilder.cwd` に流すだけで API 表面は保つ (Task 7)

---

## Task 1: Terminal に OSC 7 handler と `cwd()` getter を追加

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
  - `Terminal` struct: 新 field `cwd: Option<String>`
  - `Terminal::new`: `cwd: None` 追加
  - `Terminal::cwd(&self) -> Option<&str>` getter 追加
  - `handle_osc(&mut self, params: &[Vec<u8>])`: `b"7"` case 追加、payload から `file://<host>` prefix 除去 + percent-decode → `self.cwd = Some(...)`
- Test: inline `#[cfg(test)] mod tests` の OSC block (既存の `osc_0_sets_the_window_title` セクション近傍)

**Interfaces:**
- Consumes: 既存 `ParserEvent::Osc { params }` (parser.rs、変更なし)
- Produces:
  - `Terminal.cwd()` — `-> Option<&str>` — `latest_title` と対称、OSC 7 で最後に受け取った payload の `<path>` 部分 (file:// prefix と host 除去済み、percent-decode 済み) を返す。未受信は `None`

- [ ] **Step 1: Write failing tests**

`crates/noriba-terminal/src/terminal.rs` 末尾の `#[cfg(test)] mod tests` の `// ---------- OSC / BEL ----------` セクション内に以下を追記:

```rust
#[test]
fn cwd_is_none_before_shell_emits_osc_7() {
    let t = Terminal::new(80, 24);
    assert_eq!(t.cwd(), None);
}

#[test]
fn osc_7_bel_terminated_sets_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
}

#[test]
fn osc_7_st_terminated_sets_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yoichiro\x1b\\");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
}

#[test]
fn osc_7_strips_windows_style_host_prefix() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://DANDYC:\\Users\\yoichiro\x1b\\");
    // "DANDY" は host、`C:\Users\yoichiro` が path。第 3 スラッシュ以降を path とする素朴 parse では
    // WSL 形式 (`file://host/path`) と Windows 形式 (`file://hostC:\path`) を統一的に扱えないので、
    // 「先頭の英数 host label (`[A-Za-z0-9._-]+`) だけ剥がす」実装を採用する。
    assert_eq!(t.cwd(), Some("C:\\Users\\yoichiro"));
}

#[test]
fn osc_7_percent_decodes_payload() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yo%20ichiro\x07");
    assert_eq!(t.cwd(), Some("/home/yo ichiro"));
}

#[test]
fn osc_7_without_file_scheme_is_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;not-a-url\x07");
    assert_eq!(t.cwd(), None);
}

#[test]
fn osc_7_empty_payload_is_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;\x07");
    assert_eq!(t.cwd(), None);
}

#[test]
fn later_osc_7_replaces_the_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/first\x07");
    t.feed(b"\x1b]7;file://host/second\x07");
    assert_eq!(t.cwd(), Some("/second"));
}

#[test]
fn osc_0_does_not_touch_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]0;my title\x07");
    assert_eq!(t.cwd(), None);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:
```
cargo test -p noriba-terminal cwd_
```
Expected: 8 tests fail — either "no method named `cwd` found for struct `Terminal`" (compile error) or after wiring the getter, all `Some(...)` assertions fail because the OSC 7 branch isn't implemented.

- [ ] **Step 3: Add `cwd` field, getter, and OSC 7 handler**

Edit `crates/noriba-terminal/src/terminal.rs`:

Add the field near `title: Option<String>` (around line 204):

```rust
    /// Latest window title requested via OSC 0 / 2.
    title: Option<String>,
    /// Latest cwd requested by the shell via OSC 7 (`file://<host><path>`).
    /// `<path>` is stored verbatim (native separators preserved, percent
    /// escapes decoded, `file://` scheme + host label stripped). `None`
    /// until the shell has emitted an OSC 7 payload at least once.
    cwd: Option<String>,
```

Add `cwd: None,` in `Terminal::new` alongside `title: None,` (around line 274).

Add the getter next to `pub fn title()` (around line 409):

```rust
    /// Latest cwd requested by the shell via OSC 7. `None` when no OSC 7
    /// payload has been received yet, or when every received payload has
    /// failed validation (missing `file://` scheme, empty path, ...).
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }
```

Extend `handle_osc` (currently around line 1064). Just above the OSC 0/2 handling, add the OSC 7 branch. The complete replacement for the `b"0" | b"2" =>` arm plus a new `b"7" =>` arm looks like:

```rust
    fn handle_osc(&mut self, params: &[Vec<u8>]) {
        let Some((first, rest)) = params.split_first() else {
            return;
        };
        match first.as_slice() {
            b"0" | b"2" => {
                if let Some(payload) = rest.first() {
                    if let Ok(s) = std::str::from_utf8(payload) {
                        self.title = Some(s.to_string());
                    }
                }
            }
            b"7" => {
                if let Some(payload) = rest.first() {
                    if let Some(cwd) = parse_osc7_payload(payload) {
                        self.cwd = Some(cwd);
                    }
                }
            }
            _ => {}
        }
    }
```

(既存 `handle_osc` の match arms の形が違う場合は既存構造に合わせ、新 arm を追加するだけで OK。)

Define `parse_osc7_payload` as a private free function in the same file (下部の `log_bell` の隣あたり):

```rust
/// Extract the path from an OSC 7 payload. Returns `None` when the payload
/// is malformed. Format: `file://<host><path>` where <host> is an optional
/// ASCII label ([A-Za-z0-9._-]+) followed by either a `/` (Unix path) or
/// a drive letter + `:` (Windows path).
fn parse_osc7_payload(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes).ok()?;
    let rest = s.strip_prefix("file://")?;
    // Skip host label chars until we hit the first `/` or `<drive>:`.
    let mut path_start = 0;
    for (idx, ch) in rest.char_indices() {
        if ch == '/' || (idx > 0 && ch == ':') {
            path_start = idx;
            break;
        }
        if !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_')) {
            // Non-host character before we found a separator; give up.
            return None;
        }
        path_start = idx + ch.len_utf8();
    }
    let raw = &rest[path_start..];
    if raw.is_empty() {
        return None;
    }
    Some(percent_decode(raw))
}

/// Decode `%HH` sequences in-place. Any invalid `%HH` is left as-is
/// so a shell that emits raw bytes still round-trips.
fn percent_decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h * 16 + l) as u8) as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:
```
cargo test -p noriba-terminal cwd_
```
Expected: all 8 new tests pass. Also run the full crate suite:
```
cargo test -p noriba-terminal
```
Expected: all pre-existing tests still pass (OSC 0/2 tests must not regress).

- [ ] **Step 5: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-terminal --all-targets -- -D warnings
```
Expected: both green.

- [ ] **Step 6: Commit**

```
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): parse OSC 7 payload into Terminal.cwd"
```

---

## Task 2: Session に `observed_cwd()` accessor を追加

**Files:**
- Modify: `crates/noriba-gui/src/session.rs`
  - `Session::observed_cwd(&self) -> Option<&str>` を `observed_title` と同じ shape で追加
- Test: 既存 inline test module に `observed_cwd_*` を 2 本追加

**Interfaces:**
- Consumes: `Terminal::cwd()` (Task 1 で作成した getter)
- Produces:
  - `Session.observed_cwd()` — `-> Option<&str>` — 現在 session の `Terminal::cwd()` を委譲する薄い accessor。Task 3 の `App::sync_terminal_cwds` から呼ばれる

- [ ] **Step 1: Write failing tests**

`crates/noriba-gui/src/session.rs` の既存 `observed_title_*` テストの直後に追記:

```rust
#[test]
fn observed_cwd_returns_none_before_shell_emits_osc_7() {
    let (mut s, fake) = session_with_fake(80, 24);
    assert_eq!(s.observed_cwd(), None);
    fake.lock().unwrap().push_incoming(b"\x1b]7;file://host/tmp\x07");
    s.pump();
    assert_eq!(s.observed_cwd(), Some("/tmp"));
}

#[test]
fn observed_cwd_reflects_latest_osc_7_after_multiple_pumps() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]7;file://host/first\x07");
    s.pump();
    fake.lock().unwrap().push_incoming(b"\x1b]7;file://host/second\x07");
    s.pump();
    assert_eq!(s.observed_cwd(), Some("/second"));
}
```

- [ ] **Step 2: Run tests to verify they fail**

```
cargo test -p noriba-gui --lib observed_cwd_
```
Expected: 2 tests fail — "no method named `observed_cwd`".

- [ ] **Step 3: Add the accessor**

Edit `crates/noriba-gui/src/session.rs`, add right after `observed_title` (around line 99):

```rust
    /// Same as `cwd`, named for the per-frame observation loop that copies
    /// it into the owning `TerminalSpec.cwd` (`App::sync_terminal_cwds`).
    pub fn observed_cwd(&self) -> Option<&str> {
        self.terminal.cwd()
    }
```

(既存の Session が `title()` を内部で defer している場合はそれに合わせる — `self.title()` 相当の呼び出しにする。実際のフィールド名は `Session::observed_title` の実装を参照して整合させる。)

- [ ] **Step 4: Run tests to verify they pass**

```
cargo test -p noriba-gui --lib observed_cwd_
cargo test -p noriba-gui --lib
```
Expected: all green (2 new + all preexisting session tests).

- [ ] **Step 5: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-gui --all-targets -- -D warnings
```

- [ ] **Step 6: Commit**

```
git add crates/noriba-gui/src/session.rs
git commit -m "feat(session): expose observed_cwd for App mirror loop"
```

---

## Task 3: App に `sync_terminal_cwds` mirror step を追加

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`
  - 新 method `App::sync_terminal_cwds(&mut self)` を `sync_terminal_names` の直後に追加
  - `App::render` の `self.sync_terminal_names();` の直後に `self.sync_terminal_cwds();` を追加
- Test: inline unit test は既存の `sync_terminal_names` テストと同 pattern (or Task 8 の統合テスト経由でカバー)

**Interfaces:**
- Consumes: `Session::observed_cwd` (Task 2)、`TerminalSpec.cwd: Option<PathBuf>` (P4 で既に schema あり)
- Produces:
  - 副作用として `state.projects[*].terminals[*].cwd` が更新される。値が新規または既存 `cwd` と異なる場合に `self.mark_dirty()` を呼ぶ (P4 の debounced save に載せる)

- [ ] **Step 1: Write failing test**

`crates/noriba-gui/src/app.rs` 末尾 (もしくは `crates/noriba-gui/tests/state_semantics.rs`) に:

```rust
#[test]
#[cfg(target_os = "windows")]
fn sync_terminal_cwds_mirrors_observed_cwd_into_terminalspec() {
    // 実際の App::new を呼ぶ headed test は Task 8 に譲り、ここでは
    // 副作用を直接 exercise できる unit-level shim を作る。
    //
    // (テスト shim の実装案: App と同じ蓄積構造を持つ helper struct を
    // 用意し、sync_terminal_cwds のロジックをそこにコピーせず re-export
    // する。もし App がテスト shim を許さない構造ならこの Task の test は
    // Task 8 (統合テスト) にまとめる — その場合 Step 1-2 を skip して
    // Step 3 から進む旨をコミットメッセージに明記。)
    //
    // 現状 App は state と sessions を Weld している。sync_terminal_names
    // の既存テストがないなら、この Task の実装は Task 8 でカバーする。
}
```

**注記:** 既存 `sync_terminal_names` に unit test がないので、この Task 単独では unit test を書かず、統合テスト (Task 8) でカバーする。Step 1-2 を **skip**、Step 3 から進める。

- [ ] **Step 2: (skipped — see note above)**

- [ ] **Step 3: Add `sync_terminal_cwds` method**

`crates/noriba-gui/src/app.rs` の `sync_terminal_names` の直後に以下を追加:

```rust
    /// Mirror `Session::observed_cwd` into `TerminalSpec.cwd` once per
    /// frame. Same shape as `sync_terminal_names` but for OSC 7 payloads.
    /// A cwd update marks the workspace dirty so P4's debounced save
    /// picks it up. WSL emits OSC 7 twice per prompt (bracketed-paste
    /// redraw side effect — see spike §6), so the `spec.cwd != new_cwd`
    /// guard short-circuits the redundant write.
    fn sync_terminal_cwds(&mut self) {
        let updates: Vec<(TerminalId, PathBuf)> = self
            .sessions
            .iter()
            .filter_map(|(tid, session)| {
                session
                    .observed_cwd()
                    .filter(|s| !s.is_empty())
                    .map(|s| (*tid, PathBuf::from(s)))
            })
            .collect();
        let mut changed = false;
        for (tid, cwd) in updates {
            for project in &mut self.state.projects {
                if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == tid) {
                    let new_cwd = Some(cwd);
                    if spec.cwd != new_cwd {
                        spec.cwd = new_cwd;
                        changed = true;
                    }
                    break;
                }
            }
        }
        if changed {
            self.mark_dirty();
        }
    }
```

`use std::path::PathBuf;` が既にある場合は追加不要。無い場合は import block に追加する。

- [ ] **Step 4: Wire into render loop**

`App::render` の `self.sync_terminal_names();` (現在約 line 861) の直後に:

```rust
        self.sync_terminal_names();
        self.sync_terminal_cwds();
```

- [ ] **Step 5: Verify compilation + existing tests**

```
cargo test -p noriba-gui
```
Expected: all preexisting tests pass. (この Task では新規 test を追加しないので、regression 検出のみ。Task 8 で end-to-end 統合を追加する。)

- [ ] **Step 6: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-gui --all-targets -- -D warnings
```

- [ ] **Step 7: Commit**

```
git add crates/noriba-gui/src/app.rs
git commit -m "feat(gui): mirror OSC 7 cwd into TerminalSpec on each frame"
```

---

## Task 4: PowerShell shell に OSC 7 additive prompt injection

**Files:**
- Modify: `crates/noriba-gui/src/state/shell_choice.rs`
  - `powershell_args()` 関数の `-Command` の中身に OSC 7 additive wrapper を追加
- Test: 既存 `powershell_args_tests` mod に OSC 7 injection 検証テスト追加

**Interfaces:**
- Consumes: なし (自己完結)
- Produces:
  - `powershell_args()` の返す argv に、既存 UTF-8 encoding 設定に加えて `function prompt {...}` の additive wrap を含む `-Command` string が入る。仕様 (spike §5.3 補足):
    - `$PROFILE` を dot-source した後の既存 `prompt` 関数を snapshot
    - 新 `prompt` は snapshot を呼び出し、その結果の**前**に OSC 7 `<ESC>]7;file://<host><path><ESC>\` を emit
    - user の prompt output はそのまま返す (additive)
  - host は `[System.Net.Dns]::GetHostName()` (小文字)、path は `(Get-Location).Path` (backslash)

- [ ] **Step 1: Write failing tests**

`crates/noriba-gui/src/state/shell_choice.rs` の既存 `powershell_args_tests` mod に追記:

```rust
    // OSC 7 injection: prompt override は $PROFILE を尊重するために
    // additive wrap でなければならない (spike §5.3、findings §6 落とし穴)。
    #[test]
    fn powershell_args_includes_osc_7_additive_prompt_wrap() {
        let args = powershell_args();
        let combined: String = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        // Snapshot 保存の目印
        assert!(
            combined.contains("$Function:prompt"),
            "expected additive prompt wrap referencing $Function:prompt; got {combined:?}"
        );
        // OSC 7 escape sequence — [char]27 で ESC を生成し ]7;file://... を吐く
        assert!(
            combined.contains("[char]27") && combined.contains("]7;file://"),
            "expected OSC 7 escape emission in prompt; got {combined:?}"
        );
        // host は Dns.GetHostName() 経由
        assert!(
            combined.contains("System.Net.Dns"),
            "expected host acquired via System.Net.Dns; got {combined:?}"
        );
        // path は Get-Location
        assert!(
            combined.contains("Get-Location"),
            "expected path acquired via Get-Location; got {combined:?}"
        );
    }

    // UTF-8 encoding 設定は失われてはならない (Task 4 の目的は additive 拡張)。
    #[test]
    fn powershell_args_still_sets_utf8_after_prompt_injection() {
        let args = powershell_args();
        let combined: String = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            combined.contains(
                "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8"
            ),
            "UTF-8 encoding assignment must survive the prompt injection; got {combined:?}"
        );
    }
```

- [ ] **Step 2: Run tests to verify they fail**

```
cargo test -p noriba-gui --lib powershell_args_includes_osc_7
cargo test -p noriba-gui --lib powershell_args_still_sets_utf8
```
Expected: `powershell_args_includes_osc_7_additive_prompt_wrap` fails (no OSC 7 in current args). The UTF-8 test still passes (nothing has changed yet).

- [ ] **Step 3: Update `powershell_args()` with additive OSC 7 wrap**

Replace the current `powershell_args()` body with:

```rust
pub fn powershell_args() -> Vec<OsString> {
    // Command string executed AFTER $PROFILE. `;` chains three actions:
    //   1. Force UTF-8 on both console encodings (unchanged from v0.3.1).
    //   2. Snapshot whatever `prompt` function the user's $PROFILE ended
    //      up with (oh-my-posh, starship, hand-written function, ...).
    //   3. Wrap it: new `prompt` emits an OSC 7 sequence right before
    //      calling the user's snapshot and returns whatever it returned.
    //
    // OSC 7 payload: `ESC ] 7 ; file://<host><path> ESC \`
    // - host  = [System.Net.Dns]::GetHostName() (lowercased on Windows)
    // - path  = (Get-Location).Path (raw Windows separators; noriba's
    //           OSC 7 parser preserves them verbatim)
    // - [char]27 supplies the raw ESC through the argv boundary without
    //   smuggling literal ESC bytes.
    let command = concat!(
        "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8; ",
        "$noribaOldPrompt = $Function:prompt; ",
        "function prompt { ",
        "$p = (Get-Location).Path; ",
        "$h = [System.Net.Dns]::GetHostName(); ",
        "[Console]::Out.Write(\"$([char]27)]7;file://$h$p$([char]27)\\\"); ",
        "& $noribaOldPrompt ",
        "}",
    );
    vec![
        "-NoLogo".into(),
        "-NoExit".into(),
        "-Command".into(),
        command.into(),
    ]
}
```

- [ ] **Step 4: Run tests to verify they pass**

```
cargo test -p noriba-gui --lib powershell_args
```
Expected: all `powershell_args_*` tests pass (4 total: not_include_noprofile / still_forces_utf8 / keeps_shell_interactive / includes_osc_7 / still_sets_utf8).

- [ ] **Step 5: Manual sanity check (optional but recommended)**

```
cargo run -p noriba-gui
```
- 新規 terminal を PS5 で spawn
- `cd C:\` を実行
- `NORIBA_PTY_DUMP` env で hex dump を取り (`$env:NORIBA_PTY_DUMP="C:\Users\yoichiro\AppData\Local\Temp\noriba_dump.log"; cargo run -p noriba-gui`)、OSC 7 (`1b 5d 37 3b`) が prompt ごとに現れることを確認
- ユーザの `$PROFILE` が oh-my-posh などを設定している場合、それが機能したままでいることを確認

**No commit yet — the shell integration is not visible in App state until Task 3 mirror also runs. This Task's commit sits alongside Task 3.**

- [ ] **Step 6: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-gui --all-targets -- -D warnings
```

- [ ] **Step 7: Commit**

```
git add crates/noriba-gui/src/state/shell_choice.rs
git commit -m "feat(gui): inject OSC 7 additive prompt wrap into PowerShell -Command"
```

---

## Task 5: cmd.exe shell に OSC 7 `prompt` injection

**Files:**
- Modify: `crates/noriba-gui/src/state/shell_choice.rs`
  - `ShellChoice::PowerShell5` / `PowerShell7` 以外に cmd shell がまだ無い場合、ShellChoice enum に **cmd を追加してはならない** (現行 `ShellChoice` の三択は PowerShell5 / PowerShell7 / Wsl。cmd は spec に無いのでこの Task はスコープ外)
- **Alternative:** ShellChoice に cmd variant が今後増えたときのために、prompt injection の**設計だけ**を noriba-gui のコード内 doc-comment に残す

**Task 5 を skip の判断:**

現行 `ShellChoice` に cmd shell variant がないので、cmd 用の OSC 7 injection は現状の noriba 出荷面には表出しない。spike で cmd を実測したのは「候補として validate する目的」であり、production 実装は不要。以下の 1 コミットで**将来のリファレンス**を残す:

- [ ] **Step 1: shell_choice.rs にコメント追加**

`crates/noriba-gui/src/state/shell_choice.rs` の `ShellChoice::Wsl` variant の直後に:

```rust
    // Future ShellChoice variants (SSH / cmd / fish / nu) will hook OSC 7
    // through the same mechanism as the existing three: PowerShell adds
    // the injection to its `-Command` string, cmd.exe would use
    // `/K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"` (spike §5.3), and
    // WSL uses the post-spawn ShellInit::SendBytes flow introduced in
    // Task 6. See docs/superpowers/spikes/2026-09-15-cwd-detection.md.
```

(具体的な variant を追加せず、方針だけコメントで残す。)

- [ ] **Step 2: Commit**

```
git add crates/noriba-gui/src/state/shell_choice.rs
git commit -m "docs(gui): note future OSC 7 hook points for cmd/SSH/fish"
```

---

## Task 6: WSL shell に post-spawn init bytes 経由の OSC 7 injection

**Files:**
- Modify: `crates/noriba-gui/src/state/shell_choice.rs`
  - `ShellInit` enum を追加 (`None`, `SendBytes(Vec<u8>)`)
  - `ShellChoice::to_pty_spec` シグネチャを変更: `(&self, cols: u16, rows: u16) -> (PtySpec, ShellInit)`
  - PowerShell5 / PowerShell7 は `(PtySpec, ShellInit::None)` を返す (Task 4 で argv 側に既に注入済み)
  - `ShellChoice::Wsl` は `(PtySpec, ShellInit::SendBytes(WSL_INIT_SCRIPT.into()))` を返す
- Modify: `crates/noriba-gui/src/app.rs`
  - `spawn_terminal` / restore path で `to_pty_spec` の新シグネチャに追従、`WindowsPty` spawn 後に `pty.write(bytes)` を呼び出す
- Test: inline unit test (shell_choice.rs) + Task 8 の統合テスト

**Interfaces:**
- Consumes: `noriba_pty::WindowsPty::write` (既存)
- Produces:
  - `pub enum ShellInit { None, SendBytes(Vec<u8>) }` — Task 7 でも参照するので `pub`
  - `ShellChoice::to_pty_spec` の返り値がタプルに変わる (**breaking API within noriba-gui**)

- [ ] **Step 1: Write failing tests for the new API shape**

`crates/noriba-gui/src/state/shell_choice.rs` の `#[cfg(test)]` block に追加:

```rust
#[cfg(test)]
mod wsl_init_bytes_tests {
    use super::*;

    #[test]
    fn powershell_variants_produce_no_init_bytes() {
        let (_, init5) = ShellChoice::PowerShell5.to_pty_spec(80, 24);
        let (_, init7) = ShellChoice::PowerShell7.to_pty_spec(80, 24);
        assert!(matches!(init5, ShellInit::None));
        assert!(matches!(init7, ShellInit::None));
    }

    #[test]
    fn wsl_variant_produces_shell_agnostic_osc7_init() {
        let (_, init) = ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24);
        let ShellInit::SendBytes(bytes) = init else {
            panic!("expected SendBytes for WSL");
        };
        let s = std::str::from_utf8(&bytes).unwrap();
        // Both shell hooks must be present so the wrapper works on both bash and zsh.
        assert!(
            s.contains("$BASH_VERSION") && s.contains("PROMPT_COMMAND"),
            "expected bash-specific PROMPT_COMMAND branch; got {s:?}"
        );
        assert!(
            s.contains("$ZSH_VERSION") && s.contains("precmd_functions"),
            "expected zsh-specific precmd_functions branch; got {s:?}"
        );
        assert!(
            s.contains("\\e]7;file://"),
            "expected OSC 7 escape sequence in the printf; got {s:?}"
        );
        // Trailing CRLF so the shell actually executes it.
        assert!(s.ends_with("\r\n"), "expected trailing CRLF; got {s:?}");
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

```
cargo test -p noriba-gui --lib wsl_init_bytes_tests
```
Expected: compile error — `ShellInit` doesn't exist, and `to_pty_spec` returns a plain `PtySpec` not a tuple.

- [ ] **Step 3: Introduce `ShellInit` and refactor `to_pty_spec`**

Edit `crates/noriba-gui/src/state/shell_choice.rs`:

```rust
/// What noriba writes to the pty *after* spawn, on top of whatever the
/// argv already carries. `None` for shells whose OSC 7 hook is installed
/// via argv (PowerShell's `-Command`, cmd's `prompt $E]7;...`). `SendBytes`
/// for shells where argv can't reach — WSL, where the shell inside the
/// distro is determined at runtime, so we send a shell-agnostic wrapper
/// (`$BASH_VERSION` / `$ZSH_VERSION` branching) via `pty.write`.
#[derive(Debug, Clone)]
pub enum ShellInit {
    None,
    SendBytes(Vec<u8>),
}

/// Shell-agnostic OSC 7 hook installer for WSL. Reads `$BASH_VERSION` /
/// `$ZSH_VERSION` at runtime and installs the right prompt callback.
/// fish / nu aren't detected here — those distros' users see no cwd
/// tracking until v0.4.0 (spec §9).
const WSL_OSC7_INSTALLER: &str = "\
if [ -n \"$BASH_VERSION\" ]; then \
  _noriba_osc7() { printf '\\e]7;file://%s%s\\e\\\\' \"$HOSTNAME\" \"$PWD\"; }; \
  case \":$PROMPT_COMMAND:\" in *:_noriba_osc7:*) ;; \
    *) PROMPT_COMMAND=\"_noriba_osc7${PROMPT_COMMAND:+;$PROMPT_COMMAND}\" ;; \
  esac; \
elif [ -n \"$ZSH_VERSION\" ]; then \
  _noriba_osc7() { printf '\\e]7;file://%s%s\\e\\\\' \"$HOST\" \"$PWD\"; }; \
  autoload -Uz add-zsh-hook 2>/dev/null && add-zsh-hook precmd _noriba_osc7 \
    || precmd_functions+=(_noriba_osc7); \
fi\r\n";
```

Refactor `to_pty_spec`:

```rust
pub fn to_pty_spec(&self, cols: u16, rows: u16) -> (PtySpec, ShellInit) {
    match self {
        ShellChoice::PowerShell5 => (
            PtySpec {
                exe: PathBuf::from("powershell.exe"),
                args: powershell_args(),
                cols,
                rows,
            },
            ShellInit::None,
        ),
        ShellChoice::PowerShell7 => (
            PtySpec {
                exe: PathBuf::from("pwsh.exe"),
                args: powershell_args(),
                cols,
                rows,
            },
            ShellInit::None,
        ),
        ShellChoice::Wsl { distribution } => {
            let mut args: Vec<OsString> = Vec::new();
            if let Some(d) = distribution {
                args.push("-d".into());
                args.push(d.into());
            }
            (
                PtySpec {
                    exe: PathBuf::from("wsl.exe"),
                    args,
                    cols,
                    rows,
                },
                ShellInit::SendBytes(WSL_OSC7_INSTALLER.as_bytes().to_vec()),
            )
        }
    }
}
```

- [ ] **Step 4: Update all call sites in `app.rs`**

`crates/noriba-gui/src/app.rs` の `pty_spec_for` helper と `spawn_terminal` を辿り、`to_pty_spec` を呼んでいる箇所 (grep line 267 と line 1026) を新シグネチャに揃える:

```rust
fn pty_spec_for(spec: &TerminalSpec, cols: u16, rows: u16) -> (PtySpec, ShellInit) {
    spec.shell.to_pty_spec(cols, rows)
}
```

`spawn_terminal` の中で:
```rust
let (pty_spec, init) = shell_choice.to_pty_spec(cols, rows);
let mut pty = WindowsPty::spawn_with_wake(pty_spec, Some(wake))?;
if let ShellInit::SendBytes(bytes) = init {
    // Best-effort: shell may not be ready to read for a few ms after
    // spawn; portable-pty buffers writes so the bytes reach stdin once
    // the master pipe drains. If write fails (e.g. shell already exited)
    // the caller sees Err from the very next terminal interaction —
    // logging a warn here is enough.
    if let Err(e) = pty.write(&bytes) {
        tracing::warn!(target: "noriba", "cwd hook install failed: {e:?}");
    }
}
```

同様の変更を restore path (`restore_from_workspace`) にも適用する — grep で `to_pty_spec` の全 caller を確認して漏らさない。

- [ ] **Step 5: Run tests**

```
cargo test -p noriba-gui
```
Expected: all preexisting tests + 2 new ones pass. Any callers I missed surface as compile errors here.

- [ ] **Step 6: Manual sanity check (recommended)**

```
$env:NORIBA_PTY_DUMP="C:\Users\yoichiro\AppData\Local\Temp\noriba_wsl.log"; cargo run -p noriba-gui -- --shell wsl
```
- WSL terminal spawn → `cd /` → `cd ~` → dump ログに OSC 7 が現れることを確認
- WSL 既定 shell が zsh でも bash でも動作すること (私の環境は zsh)

- [ ] **Step 7: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-gui --all-targets -- -D warnings
```

- [ ] **Step 8: Commit**

```
git add crates/noriba-gui/src/state/shell_choice.rs crates/noriba-gui/src/app.rs
git commit -m "feat(gui): send shell-agnostic OSC 7 installer to WSL via post-spawn write"
```

---

## Task 7: 復元時に保存済み cwd を spawn に反映

**Files:**
- Modify: `crates/noriba-pty/src/conpty.rs`
  - `PtySpec` に `cwd: Option<PathBuf>` field 追加、`WindowsPty::spawn_with_wake` で `CommandBuilder.cwd(&path)` 呼び出し
- Modify: `crates/noriba-pty/src/fake.rs` — `PtySpec` の新 field を無視する (FakePty はプロセスを起動しないので cwd は N/A、field 追加による構造体 literal 更新のみ)
- Modify: `crates/noriba-gui/src/state/shell_choice.rs`
  - `ShellChoice::to_pty_spec` に `restore_cwd: Option<&Path>` 引数を追加
  - PS/cmd variants: `PtySpec.cwd = restore_cwd.map(Path::to_path_buf)`
  - WSL variant: `args` の先頭に `--cd <path>` を挿入 (`PtySpec.cwd` は `None` のまま — WSL は Windows 側の cwd ではなく WSL 内 cwd で起動する必要があるため)
- Modify: `crates/noriba-gui/src/app.rs`
  - `pty_spec_for` に `spec.cwd.as_deref()` を渡す
  - `spawn_terminal` の新規 terminal は `restore_cwd = None`
- Test: shell_choice.rs に per-variant の `PtySpec.cwd` / `args` 検証テスト追加

**Interfaces:**
- Consumes: `TerminalSpec.cwd: Option<PathBuf>` (P4 で既に schema あり)、`portable-pty::CommandBuilder::cwd` (既存)
- Produces:
  - `PtySpec.cwd` の存在: `noriba-pty` の公開 API 変更 (structure literal を書いていた既存 test / example コードが影響を受ける — bench_multi_conpty.rs と cwd_probe.rs は Task 内で追従する)
  - `ShellChoice::to_pty_spec` のシグネチャ変更 (Task 6 の (PtySpec, ShellInit) タプル + Task 7 で restore_cwd 引数)

- [ ] **Step 1: Write failing tests**

`crates/noriba-gui/src/state/shell_choice.rs` の test block に:

```rust
#[cfg(test)]
mod restore_cwd_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn powershell_carries_restore_cwd_into_ptyspec() {
        let cwd = Path::new(r"C:\Users\yoichiro\projects\noriba");
        let (spec, _) = ShellChoice::PowerShell5.to_pty_spec_with_cwd(80, 24, Some(cwd));
        assert_eq!(spec.cwd.as_deref(), Some(cwd));
    }

    #[test]
    fn wsl_carries_restore_cwd_as_dashcd_argv_not_ptyspec_cwd() {
        let cwd = Path::new("/home/yoichiro/projects/noriba");
        let (spec, _) = ShellChoice::Wsl { distribution: None }.to_pty_spec_with_cwd(80, 24, Some(cwd));
        assert_eq!(spec.cwd, None, "WSL must not set the Win32 process cwd");
        // Arg list should start with --cd <path> (before any -d <distro>).
        assert_eq!(spec.args.first().and_then(|a| a.to_str()), Some("--cd"));
        assert_eq!(
            spec.args.get(1).and_then(|a| a.to_str()),
            Some("/home/yoichiro/projects/noriba")
        );
    }

    #[test]
    fn wsl_with_distribution_and_restore_cwd_orders_dashcd_first() {
        let cwd = Path::new("/tmp");
        let (spec, _) = ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        }
        .to_pty_spec_with_cwd(80, 24, Some(cwd));
        let args: Vec<String> = spec.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(&args[..], &["--cd", "/tmp", "-d", "Ubuntu"]);
    }

    #[test]
    fn no_restore_cwd_leaves_ptyspec_and_args_unchanged() {
        let (ps, _) = ShellChoice::PowerShell5.to_pty_spec_with_cwd(80, 24, None);
        assert!(ps.cwd.is_none());
        let (wsl, _) = ShellChoice::Wsl { distribution: None }.to_pty_spec_with_cwd(80, 24, None);
        assert!(wsl.args.iter().all(|a| a != "--cd"));
    }
}
```

**Note the naming:** `to_pty_spec_with_cwd` is a new signature. The old `to_pty_spec(cols, rows)` can either be removed (all callers migrate) or kept as a thin wrapper that calls `to_pty_spec_with_cwd(cols, rows, None)`. Recommended: **rename** `to_pty_spec` → `to_pty_spec_with_cwd` and adjust every caller to pass `None` or `spec.cwd.as_deref()`. Then existing test coverage naturally migrates.

- [ ] **Step 2: Run tests to verify they fail**

```
cargo test -p noriba-gui --lib restore_cwd_tests
```
Expected: compile error — `to_pty_spec_with_cwd` doesn't exist yet.

- [ ] **Step 3: Add `cwd` to `PtySpec` and use it in `WindowsPty`**

Edit `crates/noriba-pty/src/conpty.rs`:

```rust
pub struct PtySpec {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub cols: u16,
    pub rows: u16,
    /// Working directory to launch the child process in. `None` inherits
    /// noriba's own cwd. WSL launches must leave this `None` and pass
    /// `--cd <path>` in `args` instead — the WSL init cwd is inside the
    /// distro, not on the Win32 side.
    pub cwd: Option<PathBuf>,
}
```

In `WindowsPty::spawn_with_wake`, after `let mut cmd = CommandBuilder::new(&spec.exe);`:

```rust
    let mut cmd = CommandBuilder::new(&spec.exe);
    for a in &spec.args {
        cmd.arg(a);
    }
    if let Some(cwd) = &spec.cwd {
        cmd.cwd(cwd);
    }
```

- [ ] **Step 4: Migrate all existing `PtySpec { ... }` literals**

Grep for `PtySpec {` across the workspace:
```
cargo check --workspace
```
Compile errors will list every literal missing `cwd`. Add `cwd: None,` to each. Known sites (verify with grep):
- `crates/noriba-pty/examples/bench_multi_conpty.rs` (Line 413 ish)
- `crates/noriba-pty/examples/cwd_probe.rs` (Task 6 で残っている spike code)
- `crates/noriba-pty/src/fake.rs` (test helpers if any)
- `crates/noriba-gui/src/state/shell_choice.rs` (自身)
- `crates/noriba-gui/tests/*.rs` の任意の PtySpec 構築
- `crates/noriba-gui/src/app.rs` の任意の PtySpec 構築 (直接構築していない見込みだが要確認)

- [ ] **Step 5: Rename `to_pty_spec` → `to_pty_spec_with_cwd` and add restore_cwd behavior**

`crates/noriba-gui/src/state/shell_choice.rs`:

```rust
pub fn to_pty_spec_with_cwd(
    &self,
    cols: u16,
    rows: u16,
    restore_cwd: Option<&Path>,
) -> (PtySpec, ShellInit) {
    match self {
        ShellChoice::PowerShell5 => (
            PtySpec {
                exe: PathBuf::from("powershell.exe"),
                args: powershell_args(),
                cols,
                rows,
                cwd: restore_cwd.map(Path::to_path_buf),
            },
            ShellInit::None,
        ),
        ShellChoice::PowerShell7 => (
            PtySpec {
                exe: PathBuf::from("pwsh.exe"),
                args: powershell_args(),
                cols,
                rows,
                cwd: restore_cwd.map(Path::to_path_buf),
            },
            ShellInit::None,
        ),
        ShellChoice::Wsl { distribution } => {
            let mut args: Vec<OsString> = Vec::new();
            // `--cd <path>` MUST come first — wsl.exe rejects positional
            // args if a --cd comes after -d in some versions.
            if let Some(p) = restore_cwd {
                args.push("--cd".into());
                args.push(p.as_os_str().to_os_string());
            }
            if let Some(d) = distribution {
                args.push("-d".into());
                args.push(d.into());
            }
            (
                PtySpec {
                    exe: PathBuf::from("wsl.exe"),
                    args,
                    cols,
                    rows,
                    cwd: None,
                },
                ShellInit::SendBytes(WSL_OSC7_INSTALLER.as_bytes().to_vec()),
            )
        }
    }
}
```

- [ ] **Step 6: Update all callers in `app.rs`**

`pty_spec_for` になっていた helper:

```rust
fn pty_spec_for(spec: &TerminalSpec, cols: u16, rows: u16) -> (PtySpec, ShellInit) {
    spec.shell.to_pty_spec_with_cwd(cols, rows, spec.cwd.as_deref())
}
```

`spawn_terminal` (新規 terminal 生成、restore ではないので cwd=None):

```rust
let (pty_spec, init) = shell_choice.to_pty_spec_with_cwd(cols, rows, None);
```

`restore_from_workspace` (P4 で復元される Terminal ごとに cwd を渡す):
既存の restore ループが `pty_spec_for(spec, cols, rows)` を呼んでいれば、helper 経由で自動的に `spec.cwd` が流れる — 呼び方が変わっていないか確認。

- [ ] **Step 7: Run tests**

```
cargo test --workspace
```
Expected: all preexisting + new restore_cwd tests pass.

- [ ] **Step 8: Manual sanity check**

```
cargo run -p noriba-gui
```
- WSL terminal を spawn → `cd /tmp` → App 終了
- `%APPDATA%\noriba\workspace.toml` を開き、terminal entry の `cwd = "/tmp"` が入っていることを確認
- 再起動 → WSL terminal が `/tmp` で始まることを確認 (プロンプトが `~ $` ではなく `/tmp $` 相当になる)
- 同じ流れを PS5 でも確認 (`cd C:\Windows` → 再起動で `C:\Windows` から起動)

- [ ] **Step 9: fmt + clippy**

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

- [ ] **Step 10: Commit**

```
git add crates/noriba-pty/src/conpty.rs crates/noriba-pty/src/fake.rs \
        crates/noriba-pty/examples/bench_multi_conpty.rs \
        crates/noriba-pty/examples/cwd_probe.rs \
        crates/noriba-gui/src/state/shell_choice.rs crates/noriba-gui/src/app.rs
git commit -m "feat(gui,pty): thread restore_cwd from workspace into shell spawn"
```

---

## Task 8: End-to-end integration test (OSC 7 → workspace.toml round-trip)

**Files:**
- Create: `crates/noriba-gui/tests/cwd_sync.rs` (新規 integration test)
- 参考: 既存の `crates/noriba-gui/tests/state_semantics.rs` の頭部にある App 構築 pattern を流用

**Interfaces:**
- Consumes: `App::new` / `App::spawn_terminal` / `App::render` / `FakePty` (既存)
- Produces: 1 テストケース — FakePty が OSC 7 を吐き、App.render() 1 回で `state.projects[0].terminals[0].cwd` が期待値になる

- [ ] **Step 1: Write the integration test**

`crates/noriba-gui/tests/cwd_sync.rs`:

```rust
//! Integration test for the OSC 7 → TerminalSpec.cwd → mark_dirty round-trip
//! introduced in v0.3.2 (P5 cwd tracking).

#![cfg(target_os = "windows")]

use std::sync::Arc;

use noriba_gui::state::{AppState, ShellChoice, TerminalSpec};
// (import path: adjust to whatever noriba-gui exports as public API. If
// AppState/TerminalSpec are not `pub`, this test lives inside crate as
// #[cfg(test)] mod integration instead.)

#[test]
fn osc_7_from_fake_pty_updates_terminal_spec_cwd() {
    // Build a minimal App with one FakePty session. Uses the same
    // seed_app_with_fake_pty helper the existing state_semantics tests
    // rely on — if that helper doesn't exist yet, extract it into
    // `crates/noriba-gui/tests/common/mod.rs` as part of this Task.

    let (mut app, fake) = test_support::app_with_single_fake_session();

    // 1st render: no OSC 7 emitted yet → cwd stays None.
    app.render().expect("render 1");
    let spec = &app.state().projects[0].terminals[0];
    assert!(spec.cwd.is_none(), "no cwd yet: {:?}", spec.cwd);

    // Simulate the shell emitting OSC 7 for `/home/yoichiro`.
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/home/yoichiro\x07");

    // 2nd render: pump reads bytes, sync_terminal_cwds mirrors it.
    app.render().expect("render 2");
    let spec = &app.state().projects[0].terminals[0];
    assert_eq!(spec.cwd.as_deref(), Some(std::path::Path::new("/home/yoichiro")));

    // Simulate a `cd /`.
    fake.lock().unwrap().push_incoming(b"\x1b]7;file://host/\x07");
    app.render().expect("render 3");
    let spec = &app.state().projects[0].terminals[0];
    assert_eq!(spec.cwd.as_deref(), Some(std::path::Path::new("/")));
}
```

**注記:** `test_support::app_with_single_fake_session` は既存 `state_semantics.rs` が使っている helper を参照して整合させる。存在しない場合は同 Task 内で `tests/common/mod.rs` に extract する (executor 判断)。

- [ ] **Step 2: Run test to verify it fails (baseline)**

```
cargo test -p noriba-gui --test cwd_sync
```
Expected: fails at `assert_eq!(spec.cwd.as_deref(), Some(Path::new("/home/yoichiro")))` because `sync_terminal_cwds` was added in Task 3 but nothing has ever validated its full flow.

**もしこの時点で既に緑になる場合** (= Task 1-3 の実装が正しく機能している場合)、Step 3 は「テスト追加で確認済み」として commit へ進む。

- [ ] **Step 3: Fix any bugs surfaced (should be none if Task 1-3 were TDD-correct)**

- [ ] **Step 4: fmt + clippy**

```
cargo fmt --all --check
cargo clippy -p noriba-gui --all-targets -- -D warnings
```

- [ ] **Step 5: Commit**

```
git add crates/noriba-gui/tests/cwd_sync.rs
git commit -m "test(gui): end-to-end OSC 7 → TerminalSpec.cwd round-trip"
```

---

## Task 9: Manual QA doc (`docs/manual-qa-v0.3.2.md`)

**Files:**
- Create: `docs/manual-qa-v0.3.2.md` (v0.3.1 doc を base に P5 cwd sections を追加)

**Interfaces:**
- Consumes: 既存 `docs/manual-qa-v0.3.1.md` の template
- Produces: v0.3.2 manual QA doc — cwd 検出が 4 shell (PS5 / PS7 / WSL bash / WSL zsh) で動くこと + persist / restore が期待通りに動くこと + `$PROFILE` 尊重が壊れていないこと の 6 セクション

- [ ] **Step 1: Duplicate v0.3.1 QA as v0.3.2 baseline**

```
cp docs/manual-qa-v0.3.1.md docs/manual-qa-v0.3.2.md
```

先頭のバージョン記述を `v0.3.2` に書き換える。既存 §1-§9 (Functional regression + P4 Persist) はそのまま「回帰確認」区分として残す (P4 のセクションは v0.3.2 でも動くべき) — 過去 QA doc の pattern (`docs/manual-qa-v0.3.0.md` を base に v0.3.1 が追加している) に合わせる。

- [ ] **Step 2: Add P5 cwd tracking sections**

`docs/manual-qa-v0.3.2.md` の末尾に以下を追記 (既存の "P4 Persist" セクションと同じ構造 — `## §N. <name>` + `- [ ] step` チェックボックス):

```markdown
## §10. cwd tracking — PowerShell 5

- [ ] `--shell ps5` で起動 (または UI から PS5 terminal 追加)
- [ ] `cd C:\Windows` を実行
- [ ] `%APPDATA%\noriba\workspace.toml` を開き、該当 terminal の `cwd = 'C:\\Windows'` が入っていること (500ms 以内)
- [ ] `cd C:\Users\<name>\Desktop` を実行 → workspace.toml が `C:\\Users\\<name>\\Desktop` に更新されること
- [ ] noriba を ✕ で閉じ、再度起動 → 該当 terminal のプロンプトが `PS C:\Users\<name>\Desktop>` (or 同等) から始まること

## §11. cwd tracking — PowerShell 7 (`--shell pwsh`)

- [ ] §10 と同じ内容を pwsh.exe で確認 (§10 のコピーで OK、shell 名だけ変更)

## §12. cwd tracking — WSL default shell

- [ ] `--shell wsl` で起動
- [ ] `cd /tmp` を実行 → workspace.toml に `cwd = '/tmp'` が入ること
- [ ] `cd /home/<user>/projects` を実行 → 更新されること
- [ ] 閉じて再起動 → WSL terminal が `/home/<user>/projects` から始まること (プロンプトの path 表示で確認)

## §13. cwd tracking — WSL zsh (私の環境が該当)

- [ ] §12 と同じ内容を、WSL 既定 shell が zsh の distro で確認 (bash と zsh の両方で hook が効くこと)
- [ ] 起動時に `_noriba_osc7` 関数の定義行が 1 行 echo されること (許容範囲、spec §6 で文書化予定)

## §14. `$PROFILE` 尊重 (PowerShell)

- [ ] `$PROFILE` に `function prompt { "MY-PROMPT $((Get-Location).Path) > " }` のような custom prompt を仕込む
- [ ] noriba で PS5/PS7 terminal を spawn
- [ ] プロンプトが `MY-PROMPT C:\... > ` になっていること (noriba の OSC 7 wrap が additive に効いており、user prompt が上書きされていないこと)
- [ ] cd 後にプロンプトが更新され、かつ workspace.toml の cwd も更新されること

## §15. cwd restore path — 存在しない dir

- [ ] workspace.toml の terminal entry の `cwd` を手動で `C:\\this\\does\\not\\exist` に書き換えて保存
- [ ] noriba 起動 → terminal が spawn できず crash しないこと。shell の default cwd (home) から起動し、tracing で warn が 1 回出ること
```

- [ ] **Step 3: fmt (docs は fmt 対象外だが最終確認)**

```
cargo fmt --all --check
```

- [ ] **Step 4: Commit**

```
git add docs/manual-qa-v0.3.2.md
git commit -m "docs: v0.3.2 manual QA — P5 cwd tracking (§10-§15)"
```

---

## Wrap-up (after Task 9)

1. Manual QA を洋一郎さんと一緒に (or 各自で) 実施し、`docs/manual-qa-v0.3.2.md` の全チェックボックスを埋める
2. QA green を確認する commit を打つ (`docs: mark v0.3.2 manual QA green`)
3. `feature/ui-reset-p5-cwd` を main へローカル merge (`git merge --no-ff`) — 洋一郎さん明示 GO 待ち
4. `v0.3.2` annotated tag を打つ (spec §7.1 の Tag 慣習に準拠)
5. Design doc §7.1 の実装状況表を「P5: 完了 (2026-09-16)」に更新
6. `spike/cwd-detection` branch の残骸 `crates/noriba-pty/examples/cwd_probe.rs` を **削除** OR **`crates/noriba-pty/tests/` 配下に cfg-gated integration test として移設** — この Task 9 完了時点でどちらにするか洋一郎さんに確認

## Self-Review (完了後の check-list — plan writer 自身が書いた後に見直す用)

- ✅ **Spec coverage:** spec §5.6 (name/cwd auto-follow) → Task 1-3、spec §7.1 P5 行の cwd 追随 → Task 1-8、Open Item #1 → 既に解決済み (spike ですぐ close 済み)、Project CRUD UI / shortcuts → 明示的に non-goal で除外済み
- ✅ **Placeholder scan:** "TBD" / "TODO" / "implement later" は本 plan にない。Task 3 の Step 1-2 は「skip 判断」を明示している (統合テストで代替、理由付き)
- ✅ **Type consistency:** `Terminal::cwd()` → `Session::observed_cwd()` → `App::sync_terminal_cwds` の chain、`ShellChoice::to_pty_spec_with_cwd` の (PtySpec, ShellInit) 返り値 は Task 6 で導入 → Task 7 で拡張 → Task 8 の integration test で validate。命名 drift なし
- ✅ **Idempotency:** OSC 7 double-fire in WSL は `spec.cwd != new_cwd` guard で吸収 (Task 3)、テストで明示検証はしていないが Task 8 の統合テストの副作用として `mark_dirty` を 3 回中 2 回しか呼ばないような細かい guard 動作は将来 regression があれば追試すればよい
- ⚠️ **Task 5 の判断:** cmd shell variant が現状 ShellChoice に無いので実装をスキップし comment のみに留めた。将来 cmd 追加時にこの Task を復活させる (executor はこの判断を理解した上で進めること)

---
