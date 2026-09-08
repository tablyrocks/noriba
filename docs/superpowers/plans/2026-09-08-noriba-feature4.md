# noriba 絵文字 cell 幅整合 実装プラン (v0.2.0 Feature 4)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude Code の出力を含む絵文字テキストを noriba 上で正しく表示できるようにする — grapheme cluster 単位の Cell モデル導入 (`unicode-segmentation` + `unicode-properties` の `emoji` feature)、`\E[6n` (CPR) / `\E[5n` (DSR) 応答インフラ追加、renderer の cluster-aware 描画への切り替え。

**Architecture:** Layered incremental の 4 stage。Stage 1 は Terminal→PTY 応答パスを新設して `\E[6n`/`\E[5n` に応答 (症状 (f) 解消)。Stage 2 は `unicode-segmentation` 導入と `Cell` 型に `text: Option<Arc<str>>` 追加、`print_cluster` API と cluster width 判定を実装 (grid 内モデル整備、視覚挙動は不変)。Stage 3 は renderer を cluster-aware に切り替え (症状 (b)(c)(d) 解消)。Stage 4 は docs + manual QA。各 stage は独立 commit で `cargo test/clippy` 全緑を保つ。

**Tech Stack:** Rust 1.80.0 / `windows-rs =0.58.0` / Direct2D / ConPTY / `unicode-segmentation` / `unicode-properties` (with `emoji` feature) / `unicode-width` (既存)

**Spec:** `docs/superpowers/specs/2026-09-08-noriba-feature4-design.md`

## Global Constraints

- Rust edition 2021、rustc 1.80 (rust-toolchain.toml で pin)
- `windows-rs = "=0.58.0"` に固定
- `noriba-terminal` / `noriba-input` は OS 非依存を維持 (`windows` クレート依存を持ち込まない)
- Feature 全体を `feature/emoji-cluster-width` ブランチで開発、完了時に main へ fast-forward マージ
- 各タスク末尾で以下 3 コマンドがすべて緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
- clippy warnings は CI で errors 扱い (`-D warnings`) — 常にゼロを維持
- ロジック追加はまず OS 非依存 crate (`noriba-terminal`) に、Windows API 依存は `noriba-render` / `noriba-gui` に限定
- コミットメッセージは英語 1 行、Conventional Commits スタイル (`feat(scope):`, `refactor(scope):`, `fix(scope):`, `docs:`, `test:`) を踏襲
- コード内コメントは英語で記述
- 依存 crate バージョン: `unicode-segmentation = "1.11"` (1.x major stability)、`unicode-properties = { version = "0.1", features = ["emoji"] }` (0.x で API 安定、feature-gated で emoji 判定関数群を有効化)、`unicode-width = "0.1"` (既存維持)
- **Non-goals:** 症状 (a)(e)(g) は Q1 の哲学上 Feature 4 対象外 / `\E[?6n` (DECXCPR)、primary/secondary DA (`\E[c`, `\E[>c`)、DECRQM、XTGETTCAP は v0.3+ 送り / DirectWrite advance-based 動的 width は未導入 / config schema 変更なし — spec §2 参照

---

## Task 実行順序と全体像

15 タスクで完結。Stage 1 (3 tasks) は `\E[6n` 応答インフラ、Stage 2 (8 tasks) は grapheme cluster 導入、Stage 3 (2 tasks) は renderer 切り替え、Stage 4 (2 tasks) は docs + QA。

| # | Stage | タスク | 触る crate |
|---|---|---|---|
| 1 | 1 | `Terminal::out_buffer` + `drain_out` API | noriba-terminal |
| 2 | 1 | `handle_csi` に DSR/CPR (`b'n'`) 節追加 | noriba-terminal |
| 3 | 1 | `Session::drain_terminal_out` + `App::pump_pty` 配線 | noriba-gui |
| 4 | 2 | workspace + crate deps に unicode-segmentation / unicode-properties 追加 | Cargo.toml |
| 5 | 2 | Pure helpers: `cluster_cell_width` + `is_regional_indicator_pair` | noriba-terminal |
| 6 | 2 | `Cell` に `text: Option<Arc<str>>` 追加、`Copy` 削除 | noriba-terminal |
| 7 | 2 | Cell 借用置き換え (file 単位 sub-steps) | noriba-terminal / noriba-render |
| 8 | 2 | `Terminal::print_cluster` 実装 | noriba-terminal |
| 9 | 2 | `handle_print_byte` を graphemes iteration + UTF-8 buffer 継続ロジック | noriba-terminal |
| 10 | 2 | `extract_row_slice` を cluster-aware に | noriba-terminal |
| 11 | 2 | `Terminal::cell_at` test API + `emoji_cluster.rs` integration tests | noriba-terminal |
| 12 | 3 | `TextEngine::draw_cluster` 追加 + smoke test | noriba-render |
| 13 | 3 | `Renderer::draw` の fg pass + cursor pass 分岐 | noriba-render |
| 14 | 4 | `emoji-test.txt` を docs 配下に移動 + `manual-qa-v0.2.0.md` に Feature 4 セクション追加 | docs |
| 15 | 4 | v0.2.0 plan の Feature 4 状態を「✅ 完了」に更新 | docs |

---

## Stage 1: Terminal→PTY 応答インフラ + `\E[6n` 応答

**Deliverable**: shell から `\E[6n` を受けたら正しく応答を返す。既存絵文字挙動は不変。

---

## Task 1: `Terminal::out_buffer` + `drain_out` API

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Produces: `Terminal` に `out_buffer: Vec<u8>` field (private) を追加
- Produces: `pub fn drain_out(&mut self) -> Vec<u8>` — 応答 bytes を吸い出す (mem::take で高速化、呼び出し側は結果を pty.write に渡す)
- Produces: `const OUT_BUFFER_CAP: usize = 4096` — 応答無制限成長防止のためのソフト上限
- Preserves: 既存 Terminal public API シグネチャ (drain_out は追加のみ)

- [ ] **Step 1: Write failing test for empty drain**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` に追加:

```rust
// ---------- DSR / CPR response infrastructure ----------

#[test]
fn drain_out_returns_empty_when_no_response_pending() {
    let mut t = Terminal::new(80, 24);
    assert!(t.drain_out().is_empty());
    assert!(t.drain_out().is_empty()); // idempotent
}
```

- [ ] **Step 2: Run test to verify it fails**

```powershell
cargo test -p noriba-terminal terminal::tests::drain_out_returns_empty_when_no_response_pending
```

Expected: FAIL — `no method named 'drain_out' found for struct 'Terminal'`.

- [ ] **Step 3: Add out_buffer field and drain_out API**

`crates/noriba-terminal/src/terminal.rs` の `Terminal` struct と `impl Terminal`:

```rust
/// Soft upper bound on how many response bytes may queue between
/// `drain_out` calls. Serves two purposes: prevents pathological
/// growth if the caller never drains (e.g. pty crashed silently),
/// and gives us a place to `warn!` when we start dropping so the
/// symptom is visible in logs rather than a mysterious hang.
const OUT_BUFFER_CAP: usize = 4096;

pub struct Terminal {
    // ...existing fields...

    /// Response bytes queued for the caller to drain and write back to
    /// the PTY. Filled by DSR/CPR handling and any future terminal→host
    /// response paths (DA, DECRQM, XTGETTCAP …). Drained by
    /// `App::pump_pty` after each parse pass so replies land in the
    /// pty as soon as the next event loop tick fires.
    out_buffer: Vec<u8>,
}
```

`Terminal::new` を更新して `out_buffer: Vec::new()` を追加。ほか `impl Terminal` block に:

```rust
impl Terminal {
    /// Drain queued host-response bytes (DSR/CPR replies for now, more
    /// VT responses later). Returns an owned `Vec<u8>` via `mem::take`
    /// so the caller can hand it straight to `pty.write` without a
    /// second copy. Idempotent — calling twice yields empty the second
    /// time.
    pub fn drain_out(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out_buffer)
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

```powershell
cargo test -p noriba-terminal terminal::tests::drain_out_returns_empty_when_no_response_pending
```

Expected: PASS.

- [ ] **Step 5: Run full crate + fmt + clippy**

```powershell
cargo test -p noriba-terminal
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green (既存全 test 緑 + 新規 1 test)。

- [ ] **Step 6: Create branch and commit**

```powershell
git checkout -b feature/emoji-cluster-width
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): add out_buffer and drain_out for host-response bytes"
```

---

## Task 2: `handle_csi` に DSR/CPR (`b'n'`) 節追加

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Consumes: Task 1 の `Terminal::out_buffer` + `OUT_BUFFER_CAP`
- Produces: `handle_csi` の match に `b'n'` 節 — param 6 で CPR (`\E[<row>;<col>R`)、param 5 で DSR OK (`\E[0n`)
- Produces: `Terminal::write_cpr(&mut self)` private helper (座標を 1-based に変換して push)
- Produces: `Terminal::push_response(&mut self, bytes: &[u8])` private helper (cap check + warn を集約)

- [ ] **Step 1: Write failing tests for CPR responses**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` に追加:

```rust
#[test]
fn cpr_at_origin_reports_1_1() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[6n");
    assert_eq!(t.drain_out(), b"\x1b[1;1R".to_vec());
}

#[test]
fn cpr_after_cup_reports_new_position() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[10;20H\x1b[6n");
    assert_eq!(t.drain_out(), b"\x1b[10;20R".to_vec());
}

#[test]
fn cpr_after_printing_reports_advanced_col() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"hello\x1b[6n");
    // 5 chars printed → cursor at col 5 (0-based) → CPR reports 6 (1-based)
    assert_eq!(t.drain_out(), b"\x1b[1;6R".to_vec());
}

#[test]
fn dsr_5_reports_ok() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[5n");
    assert_eq!(t.drain_out(), b"\x1b[0n".to_vec());
}

#[test]
fn unknown_dsr_variant_is_silently_dropped() {
    let mut t = Terminal::new(80, 24);
    // param=99 is not a known DSR selector; must not emit a bogus reply
    t.feed(b"\x1b[99n");
    assert!(t.drain_out().is_empty());
}

#[test]
fn private_dsr_is_silently_dropped() {
    let mut t = Terminal::new(80, 24);
    // \E[?6n = DECXCPR (private CPR variant) — Feature 4 scope-out
    t.feed(b"\x1b[?6n");
    assert!(t.drain_out().is_empty());
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal terminal::tests::cpr_at_origin_reports_1_1
```

Expected: FAIL — `assertion 'left == right' failed. left: [], right: [27, 91, 49, 59, 49, 82]`.

- [ ] **Step 3: Add push_response helper**

`crates/noriba-terminal/src/terminal.rs` の `impl Terminal`:

```rust
/// Queue response bytes for the host. Caps at `OUT_BUFFER_CAP` and
/// warns once when the cap is hit — we drop rather than block, since
/// a wedged `drain_out` caller is a symptom the user needs to see in
/// logs, not something we can transparently recover from.
fn push_response(&mut self, bytes: &[u8]) {
    if self.out_buffer.len() + bytes.len() > OUT_BUFFER_CAP {
        tracing::warn!(
            queued = self.out_buffer.len(),
            incoming = bytes.len(),
            "terminal out_buffer at cap; dropping response"
        );
        return;
    }
    self.out_buffer.extend_from_slice(bytes);
}
```

- [ ] **Step 4: Add write_cpr helper**

```rust
/// Emit the CPR reply for the *current* active-screen cursor. Row/col
/// are converted from 0-based (internal) to 1-based (VT100 spec).
/// Uses `write!` into a small stack buffer via `format!` — the reply
/// is bounded to ~10 bytes so allocation cost is negligible and the
/// resulting string never needs escaping.
fn write_cpr(&mut self) {
    let screen = self.active_screen();
    let live_top = self.live_top();
    let row_1based = screen
        .cursor_row
        .saturating_sub(live_top)
        .saturating_add(1);
    let col_1based = (screen.cursor_col as usize).saturating_add(1);
    let bytes = format!("\x1b[{};{}R", row_1based, col_1based).into_bytes();
    self.push_response(&bytes);
}
```

- [ ] **Step 5: Extend handle_csi with the `b'n'` node**

`crates/noriba-terminal/src/terminal.rs` の `handle_csi` の `match final_byte` に追加。private-mode 分岐 (`intermediates == [b'?']`) の後、既存の `b'A' b'B' ...` の match の中で新規 case を追加:

```rust
fn handle_csi(&mut self, params: &[u16], intermediates: &[u8], final_byte: u8) {
    // Private-mode CSIs — unchanged.
    if intermediates == [b'?'] {
        self.handle_private_mode(params, final_byte);
        return;
    }
    // DECSCUSR — unchanged.
    if intermediates == [b' '] && final_byte == b'q' {
        // ...existing body...
        return;
    }
    // (existing viewport / cursor variables set up here)
    // ...

    match final_byte {
        // ...existing b'A' / b'B' / b'C' / b'D' / b'H' / b'f' / b'J' / b'K' / b'm' nodes...

        b'n' => {
            // DSR — Device Status Report. Public (no intermediates)
            // variants we answer today:
            //   [5n → device status; reply "OK" = \E[0n
            //   [6n → CPR (cursor position report)
            // Private variants (`\E[?6n` DECXCPR, `\E[?15n`,
            // `\E[?25n`, `\E[?26n`) are Feature 4 scope-out and hit
            // the private-mode branch above, so this arm doesn't
            // need to gate them again.
            let sel = Self::param_or_default(params, 0, 0);
            match sel {
                5 => self.push_response(b"\x1b[0n"),
                6 => self.write_cpr(),
                _ => {
                    tracing::debug!(sel, "unsupported DSR selector");
                }
            }
        }

        _ => {}
    }
}
```

**Note**: 既存の `Self::param_or_default(params, 0, 1)` は default=1 だが、DSR は「param 無し = 何もしない」の意味論なので default=0 にする (未知 sel 扱いになり silent drop)。

- [ ] **Step 6: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal terminal::tests::cpr_
cargo test -p noriba-terminal terminal::tests::dsr_
cargo test -p noriba-terminal terminal::tests::unknown_dsr_variant_is_silently_dropped
cargo test -p noriba-terminal terminal::tests::private_dsr_is_silently_dropped
```

Expected: all PASS.

- [ ] **Step 7: Run full workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green.

- [ ] **Step 8: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): reply to DSR/CPR (\\E[5n and \\E[6n) via out_buffer"
```

---

## Task 3: `Session::drain_terminal_out` + `App::pump_pty` 配線

**Files:**
- Modify: `crates/noriba-gui/src/session.rs`
- Modify: `crates/noriba-gui/src/app.rs`

**Interfaces:**
- Consumes: Task 1 の `Terminal::drain_out`
- Produces: `Session::drain_terminal_out(&mut self) -> Vec<u8>` — Terminal::drain_out に委譲
- Effect: `App::pump_pty` の末尾で drain し、空でなければ `pty.write(bytes)` する。書き込みエラー (Broken pipe など) は `tracing::warn!` してログ継続 (spec §10.2.3)

- [ ] **Step 1: Locate current pump_pty structure**

`crates/noriba-gui/src/app.rs` を grep で確認:

```powershell
grep -n "fn pump_pty" crates/noriba-gui/src/app.rs
grep -n "pty.write\|session.write" crates/noriba-gui/src/session.rs crates/noriba-gui/src/app.rs
```

現在の pump_pty は `session.feed_from_pty()` (or 同等) で PTY → Terminal に流し込むループ。この末尾に「Terminal→PTY drain」を挟む。

- [ ] **Step 2: Add Session::drain_terminal_out**

`crates/noriba-gui/src/session.rs` の `impl Session`:

```rust
/// Drain any response bytes the terminal has queued for the host
/// (DSR/CPR replies, later DA/DECRQM). Delegates to
/// `Terminal::drain_out`; the caller writes the result back into the
/// PTY on the very next event-loop tick so shell readline sees replies
/// with near-zero latency.
pub fn drain_terminal_out(&mut self) -> Vec<u8> {
    self.terminal.drain_out()
}
```

- [ ] **Step 3: Wire the drain into App::pump_pty**

`crates/noriba-gui/src/app.rs` の `App::pump_pty` (or 同等の関数) 末尾に追加:

```rust
pub fn pump_pty(&mut self) {
    // ...existing loop that reads chunks from the PTY channel and
    //     calls self.session.feed(chunk)...

    // After every feed pass, forward any queued host-response bytes
    // (DSR/CPR replies, etc.) back into the PTY. Kept at the tail of
    // the pump so all events from *this* wake are folded into a single
    // response burst — one syscall per pump rather than one per DSR.
    let response = self.session.drain_terminal_out();
    if !response.is_empty() {
        if let Err(err) = self.session.write(&response) {
            tracing::warn!(?err, "failed to forward terminal response to pty");
        }
    }
}
```

**Note**: 既存の `session.write(bytes)` (user 入力用) をそのまま流用。バッチ書き込みなので複数レスポンスが 1 syscall にまとまる。

- [ ] **Step 4: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green (unit test は Task 1/2 で追加済み、Task 3 は wiring のみ)。

- [ ] **Step 5: Manual smoke test — WSL bash readline**

```powershell
cargo run -p noriba-gui -- --shell wsl
```

期待:
- Task 実施前は WSL bash で `G3: ❤️☂️✂️★️|` を貼ると「G3: G3:」のようにプロンプトが二重描画される (症状 (f))
- Task 実施後は二重描画が消える (readline が CPR で正しい cursor 位置を得るため)
- 少なくとも「文字入力すると同じ文字群が追加される」現象が起きなければ OK

**Note**: 症状 (a)(b)(c)(d) は Stage 3 完了まで残る (Stage 1 の目的は (f) のみ)。

- [ ] **Step 6: Commit**

```powershell
git add crates/noriba-gui/src/session.rs crates/noriba-gui/src/app.rs
git commit -m "feat(gui): forward terminal DSR/CPR replies to pty via drain_terminal_out"
```

---

**Stage 1 完了ゲート**:
- `cargo test --workspace` 全緑 (既存 + CPR unit tests 6 件)
- `cargo clippy --workspace -- -D warnings` 緑
- WSL 起動時、`\E[6n` 応答が readline に正しく届く (Step 5 の smoke)
- 絵文字挙動は Stage 0 と同一 (症状 (b)(c)(d) は残る、Stage 3 で解決予定)

---

## Stage 2: unicode-segmentation 導入 + Cell 型拡張

**Deliverable**: `Cell` が `text: Option<Arc<str>>` を保持できるようになり、`handle_print_byte` が grapheme cluster 単位で `print_cluster` を呼ぶ。**renderer は未更新なので視覚挙動は Stage 1 と同一** (中間状態としての「悪化しない」保証、spec §8.1)。

---

## Task 4: workspace + crate deps に unicode-segmentation / unicode-properties 追加

**Files:**
- Modify: `Cargo.toml` (workspace root)
- Modify: `crates/noriba-terminal/Cargo.toml`

**Interfaces:**
- Produces: `unicode-segmentation = "1.11"` を `[workspace.dependencies]` に登録
- Produces: `unicode-properties = { version = "0.1", features = ["emoji"] }` を `[workspace.dependencies]` に登録
- Produces: `noriba-terminal` が上記 2 crate を pull

**Note (2026-09-08 ledger ruling)**: 当初 plan は `unicode-emoji = "0.5"` を指定していたが、この crate は crates.io に存在しない。 同機能を提供する `unicode-properties` (同じ unicode-rs 組織、`emoji` feature ゲート) に変更。 副産物として `is_regional_indicator` / `is_zwj` / `is_emoji_presentation_selector` などのヘルパー関数も crate から提供され、Task 5/9 でハンドコーディング量が減る。

- [ ] **Step 1: Add crates to workspace deps**

`Cargo.toml` (repo root) の `[workspace.dependencies]` セクションに追加:

```toml
[workspace.dependencies]
# ...existing entries...
unicode-segmentation = "1.11"
unicode-properties = { version = "0.1", features = ["emoji"] }
```

- [ ] **Step 2: Add crates to noriba-terminal**

`crates/noriba-terminal/Cargo.toml` の `[dependencies]` に追加:

```toml
[dependencies]
# ...existing entries (unicode-width = ...) ...
unicode-segmentation = { workspace = true }
unicode-properties = { workspace = true }
```

- [ ] **Step 3: Verify resolution**

```powershell
cargo build -p noriba-terminal
```

Expected: build 成功、`Cargo.lock` に `unicode-segmentation-1.11.*` と `unicode-properties-0.1.*` のエントリが追加される。

- [ ] **Step 4: Run test/fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green (crate 追加のみ、コード変更なし)。

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml Cargo.lock crates/noriba-terminal/Cargo.toml
git commit -m "chore(deps): add unicode-segmentation and unicode-properties to noriba-terminal"
```

---

## Task 5: Pure helpers — `cluster_cell_width` + `is_regional_indicator_pair`

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Consumes: Task 4 の `unicode_properties` crate (`UnicodeEmoji` trait + `EmojiStatus` enum via `emoji` feature)
- Produces: `fn is_regional_indicator(c: char) -> bool` — U+1F1E6..=U+1F1FF 判定 (hand-written、crate の同名関数も存在するがローカル定義で `is_regional_indicator_pair` / `is_cluster_potentially_incomplete` からの参照を単純化)
- Produces: `fn is_regional_indicator_pair(cluster: &str) -> bool` — cluster が RI 2 個かつ他文字なしなら true
- Produces: `fn cluster_cell_width(cluster: &str) -> u16` — spec §7.4 の 5 段階判定 (VS15/VS16/emoji_presentation/regional/fallback)
- Preserves: 既存 `char_cell_width` は残す (fallback で使う)

**Note**: このタスクは pure functions のみ追加、既存挙動には影響なし (呼び出し側 = Task 8/9 で導入予定)。

- [ ] **Step 1: Write failing tests for is_regional_indicator_pair**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` の末尾 or 新しい `mod cluster_tests` に追加:

```rust
// ---------- Grapheme cluster helpers ----------

#[test]
fn regional_indicator_scalar_is_recognised() {
    assert!(is_regional_indicator('\u{1F1EF}')); // 🇯
    assert!(is_regional_indicator('\u{1F1F5}')); // 🇵
    assert!(!is_regional_indicator('A'));
    assert!(!is_regional_indicator('🌈'));
}

#[test]
fn regional_indicator_pair_matches_two_ri() {
    assert!(is_regional_indicator_pair("🇯🇵"));
    assert!(is_regional_indicator_pair("🇺🇸"));
    // Single RI should not count as a pair
    assert!(!is_regional_indicator_pair("\u{1F1EF}"));
    // RI + non-RI should not count
    assert!(!is_regional_indicator_pair("\u{1F1EF}A"));
    // Empty
    assert!(!is_regional_indicator_pair(""));
    // 3 RI (not a real flag, but defensive) — should still not match
    // the strict-pair definition
    assert!(!is_regional_indicator_pair("\u{1F1EF}\u{1F1F5}\u{1F1EF}"));
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal regional_indicator_scalar_is_recognised
```

Expected: FAIL — `cannot find function 'is_regional_indicator'`.

- [ ] **Step 3: Add is_regional_indicator[_pair] helpers**

`crates/noriba-terminal/src/terminal.rs` (既存 `char_cell_width` 近くに追加):

```rust
/// Whether `c` is a Unicode regional indicator symbol (U+1F1E6..=U+1F1FF).
/// A flag emoji is formed by pairing two of these (e.g. 🇯 + 🇵 = 🇯🇵).
/// Kept as a free function so `cluster_cell_width` and any future
/// flag-aware code share the same predicate.
fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Whether `cluster` is exactly two regional indicator scalars (i.e. a
/// flag). Strict pair check — a single RI is not a flag, and 3+ RI
/// clusters (which `unicode-segmentation` won't produce for well-formed
/// text but which defensive code should reject) are also not flags.
fn is_regional_indicator_pair(cluster: &str) -> bool {
    let mut it = cluster.chars();
    match (it.next(), it.next(), it.next()) {
        (Some(a), Some(b), None) => is_regional_indicator(a) && is_regional_indicator(b),
        _ => false,
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal regional_indicator
```

Expected: PASS.

- [ ] **Step 5: Write failing tests for cluster_cell_width**

`crates/noriba-terminal/src/terminal.rs` の same test module に追加:

```rust
#[test]
fn cluster_cell_width_ascii_letter_is_1() {
    assert_eq!(cluster_cell_width("a"), 1);
    assert_eq!(cluster_cell_width("Z"), 1);
}

#[test]
fn cluster_cell_width_cjk_full_is_2() {
    assert_eq!(cluster_cell_width("あ"), 2);
    assert_eq!(cluster_cell_width("漢"), 2);
    assert_eq!(cluster_cell_width("全"), 2);
}

#[test]
fn cluster_cell_width_eaw_wide_emoji_is_2() {
    assert_eq!(cluster_cell_width("🌈"), 2); // U+1F308
    assert_eq!(cluster_cell_width("🐈"), 2); // U+1F408
}

#[test]
fn cluster_cell_width_bmp_presentation_emoji_is_2() {
    // These are the trap cases — unicode-width returns 1 for the base
    // scalar but the actual glyph is emoji-wide. unicode-properties'
    // EmojiStatus::EmojiPresentation* variants must catch them.
    assert_eq!(cluster_cell_width("✨"), 2); // U+2728
    assert_eq!(cluster_cell_width("❤"), 2); // U+2764 (may or may not need VS16)
}

#[test]
fn cluster_cell_width_vs16_forces_emoji_wide() {
    // Explicit emoji presentation via U+FE0F
    assert_eq!(cluster_cell_width("❤\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("☂\u{FE0F}"), 2);
    assert_eq!(cluster_cell_width("★\u{FE0F}"), 2);
}

#[test]
fn cluster_cell_width_vs15_forces_text_narrow() {
    // Explicit text presentation via U+FE0E must WIN over any
    // default-emoji classification on the base scalar.
    assert_eq!(cluster_cell_width("❤\u{FE0E}"), 1);
    assert_eq!(cluster_cell_width("☂\u{FE0E}"), 1);
}

#[test]
fn cluster_cell_width_zwj_family_is_2() {
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧"), 2);
    assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧\u{200D}👦"), 2);
}

#[test]
fn cluster_cell_width_skin_tone_modifier_is_2() {
    assert_eq!(cluster_cell_width("👋\u{1F3FB}"), 2); // 👋🏻
    assert_eq!(cluster_cell_width("👋\u{1F3FD}"), 2); // 👋🏽
    assert_eq!(cluster_cell_width("👋\u{1F3FF}"), 2); // 👋🏿
}

#[test]
fn cluster_cell_width_regional_indicator_pair_is_2() {
    assert_eq!(cluster_cell_width("🇯🇵"), 2);
    assert_eq!(cluster_cell_width("🇺🇸"), 2);
}

#[test]
fn cluster_cell_width_control_char_falls_back_to_1() {
    // Control chars are unusual clusters (unicode-segmentation may or
    // may not treat them as their own grapheme), but the fallback
    // must always return at least 1 to keep grid arithmetic sane.
    assert_eq!(cluster_cell_width("\u{0007}"), 1);
}

#[test]
fn cluster_cell_width_empty_is_1_defensively() {
    // handle_print_byte should never send an empty cluster, but the
    // helper must not panic if one arrives.
    assert_eq!(cluster_cell_width(""), 1);
}
```

- [ ] **Step 6: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal cluster_cell_width_ascii_letter_is_1
```

Expected: FAIL — `cannot find function 'cluster_cell_width'`.

- [ ] **Step 7: (Confirmed API) unicode-properties 0.1 の emoji API**

`unicode-properties` 0.1.x は `emoji` feature 有効時、以下を提供 (2026-09-08 ledger ruling で確認済み):

- **`UnicodeEmoji` trait**: `char` に impl されており、`fn emoji_status(self) -> EmojiStatus` を提供
- **`EmojiStatus` enum**: バリアント `EmojiPresentation` / `EmojiPresentationAndModifierBase` / `EmojiPresentationAndEmojiComponent` / `EmojiPresentationAndModifierAndEmojiComponent` の 4 種類が `Emoji_Presentation=Yes` に該当 (他バリアント: `NonEmoji` / `EmojiOther` / `EmojiOtherAndEmojiComponent` は width=1 の text 扱い)
- **Free helpers** (`unicode_properties::emoji::*`): `is_regional_indicator`, `is_emoji_presentation_selector` (VS16), `is_text_presentation_selector` (VS15), `is_zwj`, `is_tag_character`

このタスクでは `EmojiStatus` の 4 プレゼンテーションバリアントを matches! で判定する形で `cluster_cell_width` に組み込む。 crate のバージョン確認は build 時 `Cargo.lock` の `unicode-properties-0.1.*` エントリで OK。

- [ ] **Step 8: Add cluster_cell_width helper**

`crates/noriba-terminal/src/terminal.rs` の `is_regional_indicator_pair` の下に追加:

```rust
/// Cell width for a grapheme cluster (see spec §7.4). Cascades through:
///   1. Cluster contains U+FE0E (VS15) — forces text presentation → 1
///   2. Cluster contains U+FE0F (VS16) — forces emoji presentation → 2
///   3. First scalar has emoji_presentation=Yes per Unicode TR#51
///      (`unicode_properties::UnicodeEmoji::emoji_status`) → 2
///   4. Cluster is a regional-indicator pair (flag) → 2
///   5. Fallback to unicode-width on the first scalar (via
///      `char_cell_width`) — preserves the pre-Feature-4 behavior for
///      any cluster that doesn't match an emoji rule.
///
/// The VS scans run against `cluster[first_char.len_utf8()..]` (i.e.
/// everything *after* the first scalar) so a raw VS16/VS15 as the sole
/// scalar doesn't false-trigger a wide judgement — such a cluster is
/// pathological, but we err on the side of narrow to avoid gobbling
/// two cells for what will render as nothing.
fn cluster_cell_width(cluster: &str) -> u16 {
    let first = match cluster.chars().next() {
        Some(c) => c,
        None => return 1, // defensive: never expect empty, don't panic
    };
    let rest = &cluster[first.len_utf8()..];
    if rest.contains('\u{FE0E}') {
        return 1;
    }
    if rest.contains('\u{FE0F}') {
        return 2;
    }
    if matches!(
        first.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
    ) {
        return 2;
    }
    if is_regional_indicator_pair(cluster) {
        return 2;
    }
    char_cell_width(first)
}
```

- [ ] **Step 9: Add `use` for unicode_segmentation and unicode_properties at top of terminal.rs**

`crates/noriba-terminal/src/terminal.rs` の既存 `use unicode_width::UnicodeWidthChar;` の下に追加:

```rust
use unicode_properties::{EmojiStatus, UnicodeEmoji};
use unicode_segmentation::UnicodeSegmentation;
```

**Note**: `first.emoji_status()` は `UnicodeEmoji` trait method なので trait を use する必要がある。 `EmojiStatus` は enum バリアントを matches! で使うので合わせて use する。

- [ ] **Step 10: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal cluster_cell_width
```

Expected: all PASS.

- [ ] **Step 11: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。 `unused_imports` warning が `UnicodeSegmentation` に出たら Task 9 で消える (今は allow で放置ではなく、そのまま use を残しておく。clippy に警告されたら `#[allow(unused_imports)]` を暫定追加、Task 9 で除去)。

- [ ] **Step 12: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): add cluster_cell_width and regional indicator helpers"
```

---

## Task 6: `Cell` に `text: Option<Arc<str>>` 追加、`Copy` 削除

**Files:**
- Modify: `crates/noriba-terminal/src/cell.rs`

**Interfaces:**
- Modified: `Cell` から `Copy` derive を削除 (`Clone` は保持)
- Modified: `Cell` に `pub text: Option<Arc<str>>` field 追加
- Preserves: `ch`, `fg`, `bg`, `attrs` field と `Cell::default()` は既存挙動 (text は None にデフォルト)

**Note**: このタスクは **cell.rs 単体の変更のみ**。 他 file の借用置き換えは Task 7 で。 build がここでは通らない (呼び出し側の Cell 値渡し箇所で type error) が、それは想定通り。 Task 6 単独 commit の代わりに Task 6+7 を組で commit する運用にしても良い (実装時判断)。

- [ ] **Step 1: Write failing test for Cell::default having text=None**

`crates/noriba-terminal/src/cell.rs` の `mod tests` (無ければ新設) に追加:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_cell_has_no_cluster_text() {
        let c = Cell::default();
        assert_eq!(c.ch, ' ');
        assert!(c.text.is_none());
    }

    #[test]
    fn cell_is_cloneable() {
        let c1 = Cell {
            ch: '❤',
            text: Some(std::sync::Arc::<str>::from("❤\u{FE0F}")),
            fg: Color::default_fg(),
            bg: Color::default_bg(),
            attrs: Attrs::empty(),
        };
        let c2 = c1.clone();
        assert_eq!(c1.ch, c2.ch);
        assert_eq!(c1.text.as_deref(), c2.text.as_deref());
        // Arc pointer equality — clone must share the same allocation
        assert!(std::sync::Arc::ptr_eq(
            c1.text.as_ref().unwrap(),
            c2.text.as_ref().unwrap()
        ));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

```powershell
cargo test -p noriba-terminal cell::tests::default_cell_has_no_cluster_text
```

Expected: FAIL — `no field 'text' on struct 'Cell'`.

- [ ] **Step 3: Update Cell struct**

`crates/noriba-terminal/src/cell.rs`:

```rust
use std::sync::Arc;

/// A single terminal grid cell.
///
/// `ch` holds the leading Unicode scalar for the cluster the cell
/// represents. For single-scalar cells (ASCII, CJK, single-code-point
/// emoji, continuation cells) this is the only content and `text` is
/// `None`. For clusters that combine multiple scalars (VS16/VS15,
/// ZWJ sequences, skin-tone modifiers, regional-indicator pairs) the
/// full cluster is retained in `text` while `ch` keeps the first
/// scalar for cursor / SGR / hit-testing paths that only need one
/// character to reason about.
///
/// `text` is `Arc<str>` because the grid is cloned wholesale on
/// reflow/resize; the reference-count bump keeps cluster clones
/// zero-copy on that hot path. `Option` skips the allocation entirely
/// for the ASCII/CJK common case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub text: Option<Arc<str>>,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            text: None,
            fg: Color::default_fg(),
            bg: Color::default_bg(),
            attrs: Attrs::empty(),
        }
    }
}
```

**Note**: `Copy` derive は削除。以前 `#[derive(Clone, Copy, Debug, PartialEq, Eq)]` だったのを `#[derive(Clone, Debug, PartialEq, Eq)]` にする。

- [ ] **Step 4: Run cell tests to verify they pass**

```powershell
cargo test -p noriba-terminal cell::tests
```

Expected: PASS (cell.rs 内では build 通る)。 workspace 全体は Task 7 で修復されるまで通らない。

- [ ] **Step 5: Confirm workspace fails as expected (no commit yet)**

```powershell
cargo build -p noriba-terminal 2>&1 | Select-Object -First 40
```

Expected: 複数 error (`cell` moved / `cell` cannot be Copy'd) が terminal.rs, screen.rs, grid.rs, selection.rs, renderer.rs で出る。 これらは Task 7 で修復。

**Do not commit yet** — 次の Task 7 とセットで 1 commit にする。

---

## Task 7: Cell 借用置き換え (file 単位 sub-steps)

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Modify: `crates/noriba-terminal/src/screen.rs`
- Modify: `crates/noriba-terminal/src/grid.rs`
- Modify: `crates/noriba-terminal/src/selection.rs`
- Modify: `crates/noriba-render/src/renderer.rs`

**Interfaces:**
- Consumes: Task 6 の `Cell: !Copy`
- Preserves: 全既存挙動、既存 test は全緑

**Strategy**: 各 file について
1. `cargo check -p noriba-terminal` (or noriba-render) で error 箇所を列挙
2. Cell 値渡し (`let cell = cells[i];`) → 借用 (`let cell = &cells[i];`)
3. Cell 代入 (`cells[i] = Cell { ... };`) はそのまま (move-in なので Copy 不要)
4. Cell clone が必要な reflow 経路は明示的に `.clone()` を挿入

- [ ] **Step 1: Fix noriba-terminal/src/terminal.rs**

`cargo check -p noriba-terminal` で error を列挙して修正。想定される変更 (spec Phase A grep 結果より):

- Line 1214 (`row.cells[col as usize] = Cell { ch, fg, bg, attrs };`):
  ```rust
  // was:
  row.cells[col as usize] = Cell { ch, fg, bg, attrs };
  // now:
  row.cells[col as usize] = Cell { ch, text: None, fg, bg, attrs };
  ```
- Line 1670 (`cells[col as usize] = cell;`) — cell が borrow なら `cell.clone()` に変更
- Line 1672 (`cells[(col + 1) as usize] = Cell::default();`) — OK (default は Copy 不要)
- Line 1733 (`let cell = cells[i];`) — 借用に変更 (`let cell = &cells[i];`)、後続 `.ch` / `.text` は借用のまま OK
- Line 1735 (`i += UnicodeWidthChar::width(cell.ch)...`) — cell が借用でも `.ch` は Copy なので OK

- [ ] **Step 2: Fix noriba-terminal/src/screen.rs**

`cargo check -p noriba-terminal` で残る error を列挙して修正。 typically Row 型の内部で Cell を回すループのみ。 借用に置き換え。

- [ ] **Step 3: Fix noriba-terminal/src/grid.rs**

同上。特に `Row::blank(cols)` 内の `vec![Cell::default(); cols as usize]` は `vec![]` マクロが `Copy` 依存だが、`Cell` 非 Copy 版では `std::iter::repeat_with(Cell::default).take(cols as usize).collect()` に書き換え。

```rust
impl Row {
    pub fn blank(cols: u16) -> Self {
        Self {
            cells: std::iter::repeat_with(Cell::default)
                .take(cols as usize)
                .collect(),
            wrapped: false,
        }
    }
}
```

- [ ] **Step 4: Fix noriba-terminal/src/selection.rs**

`extract_row_slice` 周りの Cell 値渡しを借用に。 spec §Phase A では:
- Line 1733 (`let cell = cells[i];`) → `let cell = &cells[i];`
- Line 1735 は `.ch` 参照のみなので OK

- [ ] **Step 5: Fix noriba-render/src/renderer.rs**

`cargo check -p noriba-render` で error を列挙:
- Line 402 (`let cell = row.cells[c as usize];`) → `let cell = &row.cells[c as usize];`
- Line 461 (`let cell = row.cells[col as usize];`) → 同上
- 続く `.ch` / `.fg` / `.bg` / `.attrs` の参照はそのまま (`Copy` なフィールドは borrow でも OK)

- [ ] **Step 6: Confirm workspace builds**

```powershell
cargo build --workspace
```

Expected: all green (Copy 依存が全部借用に置き換わった状態)。

- [ ] **Step 7: Run all existing tests to confirm no regression**

```powershell
cargo test --workspace
```

Expected: all green。 既存 test 全数 (~220) が Cell 型変更後も通ることを確認。

- [ ] **Step 8: Run fmt + clippy**

```powershell
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。 clippy が `Cell` clone を提案してくる箇所が出るかも (e.g. `needless_pass_by_value`) — 中身を確認して合理的なら適用、そうでなければ `#[allow(clippy::needless_pass_by_value)]` で justification コメントを付ける。

- [ ] **Step 9: Commit (Task 6 + Task 7 を組で)**

```powershell
git add crates/noriba-terminal/src/cell.rs crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/src/screen.rs crates/noriba-terminal/src/grid.rs crates/noriba-terminal/src/selection.rs crates/noriba-render/src/renderer.rs
git commit -m "refactor(terminal,render): add Cell.text: Option<Arc<str>> and switch Cell to !Copy"
```

---

## Task 8: `Terminal::print_cluster` 実装

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Consumes: Task 5 の `cluster_cell_width`; Task 6 の `Cell.text` field
- Produces: `fn print_cluster(&mut self, cluster: &str)` — cluster を 1 leader cell に格納 (2 cell 幅なら continuation cell も blank に)
- Preserves: 既存 `Terminal::print(char)` は残す (Task 9 で ASCII fast path 用に使う)

- [ ] **Step 1: Write failing test for single-scalar cluster (ASCII)**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` に追加:

```rust
#[test]
fn print_cluster_ascii_stores_no_text() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("A");
    let cell = t.cell_at_test(0, 0);
    assert_eq!(cell.ch, 'A');
    assert!(cell.text.is_none());
    assert_eq!(t.cursor_col(), 1);
}
```

**Note**: `cell_at_test` (テスト用 accessor) は Task 11 で追加予定。 このタスクでは仮 API として:

```rust
// テスト用 accessor: 実装は Task 11 でリファクタするが暫定的に導入
#[cfg(test)]
impl Terminal {
    pub(crate) fn cell_at_test(&self, screen_row: u16, col: u16) -> &Cell {
        let screen = self.active_screen();
        let row_idx = self.live_top() + screen_row as usize;
        &screen.buffer[row_idx].cells[col as usize]
    }

    pub(crate) fn cursor_col(&self) -> u16 {
        self.active_screen().cursor_col
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

```powershell
cargo test -p noriba-terminal print_cluster_ascii_stores_no_text
```

Expected: FAIL — `no method named 'print_cluster' found`.

- [ ] **Step 3: Write more failing tests**

```rust
#[test]
fn print_cluster_wide_cjk_reserves_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("あ");
    let leader = t.cell_at_test(0, 0);
    let cont = t.cell_at_test(0, 1);
    assert_eq!(leader.ch, 'あ');
    assert!(leader.text.is_none()); // single-scalar cluster
    assert_eq!(cont.ch, ' ');       // continuation blank
    assert!(cont.text.is_none());
    assert_eq!(t.cursor_col(), 2);
}

#[test]
fn print_cluster_multiscalar_stores_full_text_in_leader() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("❤\u{FE0F}");
    let leader = t.cell_at_test(0, 0);
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_col(), 2); // VS16 → wide
}

#[test]
fn print_cluster_family_zwj_occupies_2_cells() {
    let mut t = Terminal::new(80, 24);
    t.print_cluster("👨\u{200D}👩\u{200D}👧");
    let leader = t.cell_at_test(0, 0);
    assert_eq!(leader.ch, '👨');
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_col(), 2);
}

#[test]
fn print_cluster_wraps_at_right_edge_when_2_wide() {
    let mut t = Terminal::new(3, 24);
    t.print_cluster("A");
    t.print_cluster("B");
    // cursor now at col 2, one cell of headroom
    t.print_cluster("🌈"); // width 2 — must wrap to next row
    assert_eq!(t.cursor_col(), 2);
    let new_leader = t.cell_at_test(1, 0);
    assert_eq!(new_leader.ch, '🌈');
}
```

- [ ] **Step 4: Implement print_cluster**

`crates/noriba-terminal/src/terminal.rs` の `fn print` の下に追加:

```rust
/// Print a full grapheme cluster into one leader cell. When the
/// cluster is a single scalar (ASCII / CJK / a bare emoji code point)
/// we skip the `Arc<str>` allocation and store only `ch` — matching
/// what `print(char)` would do — so the common path stays cheap. For
/// multi-scalar clusters (VS16/VS15, ZWJ sequences, skin-tone
/// modifiers, regional-indicator pairs) the full cluster text is
/// materialised into an `Arc<str>` on the leader cell, and the
/// continuation cell (if width==2) is blanked so a later renderer
/// doesn't stamp stale glyphs.
///
/// Wrap semantics mirror `print(char)`: a cluster that would overflow
/// the right edge advances the line first (with `wrapped=true`) so
/// reflow later rebuilds the logical line correctly.
fn print_cluster(&mut self, cluster: &str) {
    if cluster.is_empty() {
        return; // defensive; handle_print_byte should never send empty
    }
    let cols = self.cols;
    // Clamp width to cols per spec §10.2.1 — a pathological cols=1
    // grid with a width=2 cluster would otherwise let cursor_col
    // sit at 2 (out of range) between calls, and every subsequent
    // print would waste a row wrapping. Clip lets the cluster
    // occupy the whole degenerate row instead.
    let width = cluster_cell_width(cluster).min(cols).max(1);
    if self.active_screen().cursor_col + width > cols {
        self.active_screen_mut().cursor_col = 0;
        self.advance_line(true);
    }
    let fg = self.current_fg;
    let bg = self.current_bg;
    let attrs = self.current_attrs;
    let first_char = cluster.chars().next().unwrap_or(' ');
    let mut chars = cluster.chars();
    chars.next();
    let is_multiscalar = chars.next().is_some();
    let text = if is_multiscalar {
        Some(Arc::<str>::from(cluster))
    } else {
        None
    };
    let screen = self.active_screen_mut();
    let col = screen.cursor_col;
    let row = &mut screen.buffer[screen.cursor_row];
    row.cells[col as usize] = Cell {
        ch: first_char,
        text,
        fg,
        bg,
        attrs,
    };
    if width == 2 && col + 1 < cols {
        row.cells[(col + 1) as usize] = Cell::default();
    }
    screen.cursor_col += width;
}
```

**Note**: `Arc` の `use` は Task 6 で `cell.rs` に入れた `use std::sync::Arc;` を terminal.rs にも追加が必要:

```rust
use std::sync::Arc;
```

- [ ] **Step 5: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal print_cluster_
```

Expected: PASS。

- [ ] **Step 6: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。 このタスクでは `print_cluster` は導入したが `handle_print_byte` はまだ呼んでない ので、実運用で cluster モードは使われず既存 `print(char)` パスが動き続ける (regression なし)。

- [ ] **Step 7: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): add print_cluster API storing multi-scalar text in leader cell"
```

---

## Task 9: `handle_print_byte` を graphemes iteration + UTF-8 buffer 継続ロジック

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`

**Interfaces:**
- Consumes: Task 5 の `cluster_cell_width` と `is_regional_indicator`; Task 8 の `print_cluster`
- Modified: `handle_print_byte` が `chars().for_each(print)` から `graphemes(true)` iteration + 末尾未完 cluster buffering に切り替わる
- Produces: `fn is_cluster_potentially_incomplete(cluster: &str) -> bool` — spec §10.1 pragmatic 判定 (末尾が ZWJ / 単独 RI ならば true)
- Modified: `utf8_buf` の cap を 4 → 32 に拡張 (spec §10.1)

**Note**: これは Feature 4 の中で **最も慎重に扱うべき edge case** (spec §10.1 Critical)。 ZWJ / regional indicator の途中で PTY chunk が切れると grapheme cluster が早期分割される問題を回避する。

- [ ] **Step 1: Write failing tests for cluster-boundary-preserving buffering**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` に追加:

```rust
#[test]
fn is_cluster_potentially_incomplete_detects_trailing_zwj() {
    assert!(is_cluster_potentially_incomplete("👨\u{200D}"));
    // Bare ZWJ (nothing before) also counts — degenerate but defensive
    assert!(is_cluster_potentially_incomplete("\u{200D}"));
}

#[test]
fn is_cluster_potentially_incomplete_detects_lone_regional_indicator() {
    assert!(is_cluster_potentially_incomplete("\u{1F1EF}")); // 🇯 alone
    // A pair is complete — no need to keep buffering
    assert!(!is_cluster_potentially_incomplete("🇯🇵"));
}

#[test]
fn is_cluster_potentially_incomplete_returns_false_for_complete_clusters() {
    assert!(!is_cluster_potentially_incomplete("A"));
    assert!(!is_cluster_potentially_incomplete("あ"));
    assert!(!is_cluster_potentially_incomplete("🌈"));
    assert!(!is_cluster_potentially_incomplete("❤\u{FE0F}"));
    assert!(!is_cluster_potentially_incomplete("👋\u{1F3FD}"));
    assert!(!is_cluster_potentially_incomplete("👨\u{200D}👩\u{200D}👧"));
}

#[test]
fn feed_split_zwj_sequence_across_bytes_reassembles_correctly() {
    let mut t = Terminal::new(80, 24);
    // 👨‍👩‍👧 (family) split byte-by-byte to simulate PTY chunking
    let bytes = "👨\u{200D}👩\u{200D}👧".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at_test(0, 0);
    // If the family is reassembled correctly, the leader should hold
    // the full cluster text — not just the first emoji.
    assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
    assert_eq!(t.cursor_col(), 2);
}

#[test]
fn feed_split_regional_indicator_across_bytes_becomes_flag() {
    let mut t = Terminal::new(80, 24);
    // 🇯🇵 split byte-by-byte
    let bytes = "🇯🇵".as_bytes();
    for b in bytes {
        t.feed(&[*b]);
    }
    let leader = t.cell_at_test(0, 0);
    assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
    assert_eq!(t.cursor_col(), 2);
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal is_cluster_potentially_incomplete
```

Expected: FAIL — `cannot find function 'is_cluster_potentially_incomplete'`.

- [ ] **Step 3: Add is_cluster_potentially_incomplete helper**

`crates/noriba-terminal/src/terminal.rs` (Task 5 で追加した `cluster_cell_width` の直下):

```rust
/// Whether `cluster` might grow when the *next* byte arrives from the
/// PTY. Kept intentionally pragmatic (rather than a full Unicode
/// break-analysis) because a false negative merely means we split a
/// cluster early — recoverable, visible as symptom (c) — while a
/// false positive holds bytes hostage indefinitely if the shell
/// never sends a continuation. Only two cases stall the flush:
///
///   1. Cluster ends in a Zero-Width Joiner (U+200D). A ZWJ is only
///      meaningful as glue between emoji, so seeing one at the tail
///      strongly implies "more emoji coming".
///   2. Cluster is a lone regional indicator (single scalar in
///      U+1F1E6..=U+1F1FF). Flags are two RIs; one alone is either
///      the first half of a flag or (rarely) a leftover — we assume
///      the former.
///
/// Anything else — VS-precedable base emoji without VS, skin-tone-
/// eligible base emoji without a modifier, etc. — flushes immediately.
/// Those cases are theoretically extensible but in practice shells
/// emit them as a single chunk; waiting on them would freeze normal
/// text output.
fn is_cluster_potentially_incomplete(cluster: &str) -> bool {
    let Some(last_char) = cluster.chars().last() else {
        return false;
    };
    if last_char == '\u{200D}' {
        return true;
    }
    if is_regional_indicator(last_char) && cluster.chars().count() == 1 {
        return true;
    }
    false
}
```

- [ ] **Step 4: Rewrite handle_print_byte to use graphemes with tail-buffering**

`crates/noriba-terminal/src/terminal.rs` の既存 `fn handle_print_byte` を全置換:

```rust
/// Feed one printable byte into the character-assembly pipeline.
///
/// ASCII bytes short-circuit into `print(char)` for latency — the
/// common case for ordinary text should not pay for grapheme
/// segmentation. Everything else accumulates in `utf8_buf` until we
/// hold a complete UTF-8 sequence *and* the final grapheme cluster
/// isn't obviously incomplete (see `is_cluster_potentially_incomplete`).
/// Complete clusters are dispatched via `print_cluster`; the last
/// cluster is held back if it could still grow, so ZWJ / regional-
/// indicator sequences that arrive one byte at a time reassemble
/// correctly.
///
/// The buffer cap is 32 bytes — enough for a family emoji with skin
/// tones (~20 bytes) plus headroom, but bounded so a malformed stream
/// can't accumulate indefinitely.
fn handle_print_byte(&mut self, b: u8) {
    // ASCII fast path — bypass UTF-8 buffer and cluster iteration.
    if b < 0x80 && self.utf8_buf.is_empty() {
        self.print(b as char);
        return;
    }
    self.utf8_buf.push(b);
    match std::str::from_utf8(&self.utf8_buf) {
        Ok(s) => {
            let graphemes: Vec<&str> = s.graphemes(true).collect();
            if graphemes.is_empty() {
                self.utf8_buf.clear();
                return;
            }
            // All clusters except the last one are unambiguously
            // complete (a following char would have started a new
            // cluster already).
            for g in &graphemes[..graphemes.len() - 1] {
                self.print_cluster(g);
            }
            let last = graphemes[graphemes.len() - 1];
            if is_cluster_potentially_incomplete(last) {
                // Retain only the trailing cluster; drop everything
                // that's already been printed.
                let consumed = s.len() - last.len();
                self.utf8_buf.drain(..consumed);
            } else {
                self.print_cluster(last);
                self.utf8_buf.clear();
            }
        }
        Err(e) => {
            if e.error_len().is_some() || self.utf8_buf.len() >= 32 {
                self.utf8_buf.clear();
            }
        }
    }
}
```

**Note**: `Vec::with_capacity(4)` で初期化されている `utf8_buf` は 32 に押し上げる必要なし (`push` で resize)、cap は「これ以上溜まったらリセット」の判定値のみ。

- [ ] **Step 5: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal is_cluster_potentially_incomplete
cargo test -p noriba-terminal feed_split_zwj
cargo test -p noriba-terminal feed_split_regional_indicator
```

Expected: all PASS。

- [ ] **Step 6: Confirm no regression in existing UTF-8 tests**

```powershell
cargo test -p noriba-terminal
```

Expected: all green (既存の UTF-8 サロゲート pair / CJK / 制御文字 test 全数緑)。

- [ ] **Step 7: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。 Task 5 で追加した `use unicode_segmentation::UnicodeSegmentation;` の `#[allow(unused_imports)]` があれば削除 (今 use 済み)。

- [ ] **Step 8: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): iterate graphemes with tail-buffering for ZWJ and RI sequences"
```

---

## Task 10: `extract_row_slice` を cluster-aware に

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs` (or `selection.rs`; spec Phase A では terminal.rs:1723 に定義)

**Interfaces:**
- Modified: `extract_row_slice` が leader cell の `text` を優先して使う (無ければ従来 `ch` を使う)
- Preserves: selection copy が cluster を保持したままクリップボードに渡る

- [ ] **Step 1: Write failing test for cluster-preserving selection extract**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` に追加:

```rust
#[test]
fn extract_row_slice_returns_full_cluster_text_for_multiscalar_leader() {
    let mut t = Terminal::new(80, 24);
    t.feed("A❤\u{FE0F}B".as_bytes());
    // Cell 0 = 'A', Cells 1..=2 = ❤️ (leader + continuation), Cell 3 = 'B'
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 3);
    assert_eq!(extracted, "A❤\u{FE0F}B");
}

#[test]
fn extract_row_slice_returns_full_family_cluster() {
    let mut t = Terminal::new(80, 24);
    t.feed("👨\u{200D}👩\u{200D}👧".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 1);
    assert_eq!(extracted, "👨\u{200D}👩\u{200D}👧");
}

#[test]
fn extract_row_slice_still_works_for_single_scalar_cells() {
    let mut t = Terminal::new(80, 24);
    t.feed("hello".as_bytes());
    let row = &t.active_screen().buffer[t.live_top()];
    let extracted = extract_row_slice(row, 0, 4);
    assert_eq!(extracted, "hello");
}
```

- [ ] **Step 2: Run tests to verify they fail**

```powershell
cargo test -p noriba-terminal extract_row_slice_returns_full_cluster_text
```

Expected: FAIL — 現状 `.ch` だけ push しているので、cluster 全体ではなく先頭 scalar `❤` だけが取れる。

- [ ] **Step 3: Update extract_row_slice to prefer cluster text**

`crates/noriba-terminal/src/terminal.rs:1723` (spec Phase A で特定した location):

```rust
/// Collect the characters in `row.cells[start_col..=end_col_inclusive]`
/// into a `String`, honouring cluster leaders (which carry the full
/// grapheme cluster text in `Cell.text`) and skipping over wide-cell
/// continuation cells so we don't emit spurious extra spaces.
fn extract_row_slice(row: &Row, start_col: u16, end_col_inclusive: u16) -> String {
    let cells = &row.cells;
    if cells.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let last_idx = cells.len() - 1;
    let end = (end_col_inclusive as usize).min(last_idx);
    let mut i = start_col as usize;
    while i <= end {
        let cell = &cells[i];
        // Cluster leaders carry the full grapheme text; single-scalar
        // cells fall back to the leading char. Continuation cells
        // (which follow wide leaders) will have text=None and ch=' '
        // — they're skipped implicitly because we advance `i` by the
        // cluster's cell span below.
        if let Some(text) = cell.text.as_deref() {
            out.push_str(text);
        } else {
            out.push(cell.ch);
        }
        // Advance by the cluster's true cell span so we skip over the
        // continuation cell without emitting its blank char.
        let advance = cell
            .text
            .as_deref()
            .map(cluster_cell_width)
            .unwrap_or_else(|| char_cell_width(cell.ch));
        i += advance.max(1) as usize;
    }
    out
}
```

- [ ] **Step 4: Run tests to verify they pass**

```powershell
cargo test -p noriba-terminal extract_row_slice_
```

Expected: PASS。

- [ ] **Step 5: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green (既存 selection tests 全数緑)。

- [ ] **Step 6: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs
git commit -m "feat(terminal): preserve grapheme clusters in extract_row_slice for selection copy"
```

---

## Task 11: `Terminal::cell_at` test API + `emoji_cluster.rs` integration tests

**Files:**
- Modify: `crates/noriba-terminal/src/terminal.rs`
- Create: `crates/noriba-terminal/tests/emoji_cluster.rs`

**Interfaces:**
- Produces: `pub fn cell_at(&self, screen_row: u16, col: u16) -> &Cell` — 外部 integration test 用の accessor (プロダクション code は使わない、ただし `pub(crate)` gate だと integration test から見えないので `pub` にする)
- Produces: `pub fn cursor_screen_position(&self) -> (u16, u16)` — active screen cursor の (row, col) を live viewport 相対で返す
- Removes: Task 8 で暫定追加した `#[cfg(test)] impl Terminal { cell_at_test / cursor_col }` — proper API に置き換え

- [ ] **Step 1: Add public cell_at + cursor_screen_position on Terminal**

`crates/noriba-terminal/src/terminal.rs` の `impl Terminal` block に追加、Task 8 の `#[cfg(test)]` impl は削除:

```rust
/// Read-only accessor for a specific cell in the active screen's live
/// viewport. Intended for integration tests that assert on grid state
/// after feeding byte sequences; production code should route through
/// higher-level APIs (renderer's `viewport_rows`, selection, etc.).
///
/// `screen_row` is 0-based relative to the top of the live viewport;
/// `col` is 0-based column. Both are clamped so callers can pass
/// past-the-edge values without panicking.
pub fn cell_at(&self, screen_row: u16, col: u16) -> &Cell {
    let screen = self.active_screen();
    let cols = self.cols.max(1);
    let viewport_rows = self.viewport_rows.max(1);
    let row_off = (screen_row as usize).min(viewport_rows as usize - 1);
    let col_idx = (col as usize).min(cols as usize - 1);
    let row_idx = (self.live_top() + row_off).min(screen.buffer.len() - 1);
    &screen.buffer[row_idx].cells[col_idx]
}

/// Current cursor position in the active screen, expressed as
/// (screen_row, col) with `screen_row` relative to the live viewport
/// top (0-based). Same intent as `cell_at`: integration tests only.
pub fn cursor_screen_position(&self) -> (u16, u16) {
    let screen = self.active_screen();
    let row = screen.cursor_row.saturating_sub(self.live_top()) as u16;
    (row, screen.cursor_col)
}
```

- [ ] **Step 2: Migrate Task 8/9 tests off cell_at_test to cell_at**

`crates/noriba-terminal/src/terminal.rs` の `mod tests` 内で:

```rust
// Replace: let cell = t.cell_at_test(0, 0);
// With:    let cell = t.cell_at(0, 0);
// Replace: t.cursor_col()
// With:    t.cursor_screen_position().1
```

Remove the `#[cfg(test)] impl Terminal { ... }` block added in Task 8 Step 1.

- [ ] **Step 3: Verify unit tests still pass after migration**

```powershell
cargo test -p noriba-terminal
```

Expected: all green (behavior 変わらず accessor 名だけ変更)。

- [ ] **Step 4: Create emoji_cluster.rs integration test**

`crates/noriba-terminal/tests/emoji_cluster.rs` (新規):

```rust
//! Integration tests for grapheme-cluster-aware print / grid storage.
//!
//! Feed byte sequences into a `Terminal` and assert on the resulting
//! cell state. Deliberately keeps assertions to grid-visible facts
//! (leader `ch`, `text`, cursor position) so the tests survive any
//! internal refactor that preserves the observable model.

use noriba_terminal::Terminal;

fn fresh(cols: u16, rows: u16) -> Terminal {
    Terminal::new(cols, rows)
}

#[test]
fn feeds_ascii_leaves_text_none() {
    let mut t = fresh(80, 24);
    t.feed(b"hello");
    for (i, expected) in b"hello".iter().enumerate() {
        let cell = t.cell_at(0, i as u16);
        assert_eq!(cell.ch, *expected as char);
        assert!(cell.text.is_none(), "ASCII cell {} should not carry cluster text", i);
    }
    assert_eq!(t.cursor_screen_position(), (0, 5));
}

#[test]
fn feeds_cjk_reserves_2_cells_per_glyph() {
    let mut t = fresh(80, 24);
    t.feed("あい".as_bytes());
    assert_eq!(t.cell_at(0, 0).ch, 'あ');
    assert_eq!(t.cell_at(0, 1).ch, ' '); // continuation
    assert_eq!(t.cell_at(0, 2).ch, 'い');
    assert_eq!(t.cell_at(0, 3).ch, ' '); // continuation
    assert_eq!(t.cursor_screen_position(), (0, 4));
}

#[test]
fn feeds_vs16_stores_cluster_in_leader() {
    let mut t = fresh(80, 24);
    t.feed("❤\u{FE0F}".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '❤');
    assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_family_zwj_occupies_2_cells_with_leader_text() {
    let mut t = fresh(80, 24);
    t.feed("👨\u{200D}👩\u{200D}👧\u{200D}👦".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👨');
    assert_eq!(
        leader.text.as_deref(),
        Some("👨\u{200D}👩\u{200D}👧\u{200D}👦")
    );
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_skin_tone_modifier_stays_one_cluster() {
    let mut t = fresh(80, 24);
    t.feed("👋\u{1F3FD}".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.ch, '👋');
    assert_eq!(leader.text.as_deref(), Some("👋\u{1F3FD}"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_regional_indicator_pair_is_one_flag() {
    let mut t = fresh(80, 24);
    t.feed("🇯🇵".as_bytes());
    let leader = t.cell_at(0, 0);
    assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
    assert_eq!(t.cursor_screen_position(), (0, 2));
}

#[test]
fn feeds_mixed_text_survives_reassembly() {
    let mut t = fresh(80, 24);
    // Simulates a Claude-like message with a mix of ASCII + kanji +
    // emoji + emoji + VS16 + ZWJ family.
    t.feed("hi 🌈 やっほー 👨\u{200D}👩\u{200D}👧 ❤\u{FE0F}".as_bytes());
    // Just spot-check a few landmarks — full layout is UI-visible
    // enough that manual QA will catch drift.
    assert_eq!(t.cell_at(0, 0).ch, 'h');
    assert_eq!(t.cell_at(0, 1).ch, 'i');
    // Emoji "🌈" starts at col 3 (after "hi ").
    assert_eq!(t.cell_at(0, 3).ch, '🌈');
    // cursor should have advanced past the final ❤️ cluster.
    let (row, col) = t.cursor_screen_position();
    assert_eq!(row, 0);
    assert!(col > 20, "cursor should be well past column 20, got {}", col);
}
```

- [ ] **Step 5: Run integration tests**

```powershell
cargo test -p noriba-terminal --test emoji_cluster
```

Expected: all PASS。

- [ ] **Step 6: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。

- [ ] **Step 7: Commit**

```powershell
git add crates/noriba-terminal/src/terminal.rs crates/noriba-terminal/tests/emoji_cluster.rs
git commit -m "test(terminal): add cell_at accessor and grapheme-cluster integration tests"
```

---

**Stage 2 完了ゲート**:
- `cargo test --workspace` 全緑 (既存 + cluster width table + emoji_cluster.rs)
- `cargo clippy --workspace -- -D warnings` 緑
- noriba GUI で絵文字が **Stage 1 と同じ視覚挙動** (grid には cluster 情報が入るが renderer 未使用 → 視覚 regression なし)

---

## Stage 3: Renderer cluster-aware 化

**Deliverable**: renderer が leader cell を検出して `text` を DirectWrite で描画。**ここで初めて視覚的に (b)(c)(d) 解消**。

---

## Task 12: `TextEngine::draw_cluster` 追加 + smoke test

**Files:**
- Modify: `crates/noriba-render/src/text.rs`
- Modify: `crates/noriba-render/tests/device_smoke.rs`

**Interfaces:**
- Produces: `pub fn draw_cluster(&self, ctx: &ID2D1DeviceContext, text: &str, x: f32, y: f32, brush: &ID2D1SolidColorBrush, cell_span: u16)` — 既存 `draw_char` と類似だが引数が `&str`

- [ ] **Step 1: Add draw_cluster implementation**

`crates/noriba-render/src/text.rs` の `impl TextEngine` に追加 (既存 `draw_char` の下):

```rust
/// Draw a full grapheme cluster into the layout rect defined by
/// `(x, y)` and `cell_span * cell_width`. Mirrors `draw_char` but
/// takes a `&str` so multi-scalar clusters (VS16/VS15, ZWJ
/// sequences, skin-tone modifiers, regional-indicator pairs) reach
/// DirectWrite's shaper as one run and get shaped as a single glyph
/// where the font supports it.
///
/// `cell_span` is the number of grid cells this cluster occupies (as
/// judged by `cluster_cell_width` on the terminal side); DirectWrite
/// uses that to size the layout rect so the glyph gets the right
/// amount of horizontal room without spilling into the next cell.
pub fn draw_cluster(
    &self,
    context: &ID2D1DeviceContext,
    text: &str,
    x: f32,
    y: f32,
    brush: &ID2D1SolidColorBrush,
    cell_span: u16,
) {
    let s = HSTRING::from(text);
    let wide = s.as_wide();
    let span = cell_span.max(1) as f32;
    let left = snap_to_pixel(x);
    let top = snap_to_pixel(y);
    unsafe {
        context.DrawText(
            wide,
            &self.format,
            &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                left,
                top,
                right: left + self.cell_width * span,
                bottom: top + self.cell_height,
            },
            brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
    let _ = D2D_POINT_2F::default();
}
```

- [ ] **Step 2: Add a smoke test that draw_cluster does not panic**

`crates/noriba-render/tests/device_smoke.rs` (既存 test file を確認、smoke test 用の setup helper が既にあるはず):

```rust
#[cfg(target_os = "windows")]
#[test]
fn draw_cluster_family_emoji_does_not_panic() {
    let (device, mut renderer) = /* 既存 setup helper */;
    // Take the text engine and a brush from the renderer's normal path.
    // The exact accessor depends on device_smoke.rs's current helpers;
    // pattern-match to whichever existing smoke test already grabs
    // these (e.g. `renderer.text_engine()` + `renderer.default_fg()`).
    let text_engine = renderer.text_engine();
    let brush = renderer.default_fg();
    let d2d_context = /* obtain via existing helper */;
    // Just call the API — verify no panic, no HRESULT error escape.
    text_engine.draw_cluster(
        d2d_context,
        "👨\u{200D}👩\u{200D}👧",
        0.0,
        0.0,
        brush,
        2,
    );
    text_engine.draw_cluster(d2d_context, "❤\u{FE0F}", 0.0, 20.0, brush, 2);
    text_engine.draw_cluster(d2d_context, "🇯🇵", 0.0, 40.0, brush, 2);
}
```

**Note**: `device_smoke.rs` の setup pattern は既存 test を参照して合わせる (device 初期化 + swap chain の flow を再利用)。 accessor がなければ Task 中で `pub(crate) fn text_engine(&self) -> &TextEngine` などを追加。

- [ ] **Step 3: Run smoke test on Windows**

```powershell
cargo test -p noriba-render --test device_smoke draw_cluster_family_emoji_does_not_panic
```

Expected: PASS on Windows (Direct2D device 初期化が成功する環境)。

- [ ] **Step 4: Run workspace + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。

- [ ] **Step 5: Commit**

```powershell
git add crates/noriba-render/src/text.rs crates/noriba-render/tests/device_smoke.rs
git commit -m "feat(render): add TextEngine::draw_cluster for grapheme cluster shaping"
```

---

## Task 13: `Renderer::draw` の fg pass + cursor pass 分岐

**Files:**
- Modify: `crates/noriba-render/src/renderer.rs`

**Interfaces:**
- Consumes: Task 12 の `TextEngine::draw_cluster`; Task 6-11 の `Cell.text` field
- Modified: `Renderer::draw` の fg pass (line ~407) と cursor pass (line ~463) が cluster / char 分岐
- Removed: `UnicodeWidthChar::width` の再計算箇所は grid-side の cluster 情報から span 計算に置き換え (`cell.text.as_deref().map(cluster_cell_width).unwrap_or_else(|| char_cell_width(cell.ch))`)

**Note**: `cluster_cell_width` は `noriba-terminal` にあるため、renderer から呼ぶには (a) `noriba-terminal` に pub export を追加、または (b) renderer 側で同等 helper を持つ、の 2 択。 (a) の方が truth source が単一になるので推奨。

- [ ] **Step 1: Export cluster_cell_width and char_cell_width from noriba-terminal**

`crates/noriba-terminal/src/lib.rs`:

```rust
// Add these re-exports (near existing `pub use ...`):
pub use terminal::{char_cell_width, cluster_cell_width};
```

`crates/noriba-terminal/src/terminal.rs` の `fn cluster_cell_width` と `fn char_cell_width` に `pub(crate)` を付けて lib.rs から re-export できるようにする。または最初から `pub` にする:

```rust
/// (doc unchanged)
pub fn cluster_cell_width(cluster: &str) -> u16 { /* ... */ }

pub fn char_cell_width(ch: char) -> u16 { /* ... */ }
```

- [ ] **Step 2: Import in renderer.rs**

`crates/noriba-render/src/renderer.rs` の `use` block に追加:

```rust
use noriba_terminal::{char_cell_width, cluster_cell_width};
```

既存の `use unicode_width::UnicodeWidthChar;` は残す (別 crate なので renderer 側で直接使う箇所があれば維持、なければ後で削除)。

- [ ] **Step 3: Update fg pass to dispatch cluster vs char**

`crates/noriba-render/src/renderer.rs:399-411` (spec Phase A で特定した location) を書き換え:

```rust
// Foreground pass.
for r in 0..lines {
    let row = rows[r as usize];
    for c in 0..cols {
        let cell = &row.cells[c as usize];
        if cell.ch == ' ' && cell.text.is_none() {
            // Blank cell (either a genuine space or a continuation cell)
            continue;
        }
        let brush = self.brush_for_fg(&cell.fg);
        if let Some(text) = cell.text.as_deref() {
            let span = cluster_cell_width(text);
            self.text
                .draw_cluster(ctx, text, c as f32 * cw, r as f32 * ch, brush, span);
        } else {
            let span = char_cell_width(cell.ch);
            self.text
                .draw_char(ctx, cell.ch, c as f32 * cw, r as f32 * ch, brush, span);
        }
    }
}
```

- [ ] **Step 4: Update cursor pass re-stamp to dispatch cluster vs char**

`crates/noriba-render/src/renderer.rs:461-466` (cursor re-stamp region):

```rust
// Re-stamp the underlying glyph in the background colour so the
// character stays legible under the reverse-video block.
let cell = &row.cells[col as usize];
if cell.ch != ' ' || cell.text.is_some() {
    if let Some(text) = cell.text.as_deref() {
        let span = cluster_cell_width(text);
        self.text
            .draw_cluster(ctx, text, left, top, &self.default_bg, span);
    } else {
        let span = char_cell_width(cell.ch);
        self.text
            .draw_char(ctx, cell.ch, left, top, &self.default_bg, span);
    }
}
```

- [ ] **Step 5: Confirm no lingering direct UnicodeWidthChar usage in renderer**

```powershell
Select-String -Path crates/noriba-render/src/renderer.rs -Pattern 'UnicodeWidthChar'
```

Expected: 0 hits (両 pass ともに `char_cell_width` / `cluster_cell_width` 経由に置き換え済み)。 もし他 use が残っていて必要ないなら `use` も削除。

- [ ] **Step 6: Run tests + fmt + clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green。

- [ ] **Step 7: Manual smoke test — Claude 出力パターンでの視覚検証**

```powershell
cargo run -p noriba-gui
```

期待:
- ✨ / ❤ / ⭐ 等の BMP presentation emoji が **隣接文字に spill しない** (症状 (b) 解消)
- `❤️` (VS16) が 2 cell で 1 個の絵文字として描かれる (症状 (d) 解消)
- `👨‍👩‍👧‍👦` が 2 cell で 1 個の家族絵文字として描かれる (症状 (c) 解消)
- `👋🏽` が 2 cell で hand + skin tone として描かれる (症状 (c) 解消)
- `🇯🇵` が 2 cell で 1 個の flag として描かれる (症状 (c) 解消)
- ASCII / 全角 / CJK 通常字が Stage 0 と同じく破綻なし

**Note**: 症状 (a)(e)(g) は spec §5 の通り Feature 4 対応外なので残っていて OK。

- [ ] **Step 8: Commit**

```powershell
git add crates/noriba-terminal/src/lib.rs crates/noriba-terminal/src/terminal.rs crates/noriba-render/src/renderer.rs
git commit -m "feat(render): draw grapheme clusters via TextEngine::draw_cluster branch"
```

---

**Stage 3 完了ゲート**:
- `cargo test --workspace` 全緑
- `cargo clippy --workspace -- -D warnings` 緑
- noriba GUI で emoji-test.txt の G2/G3/G5/G6/G7 が視覚的に正しく描画 (Task 13 Step 7)

---

## Stage 4: Testing + Manual QA polish

**Deliverable**: emoji-test.txt を repo に取り込み、manual-qa v0.2.0 に Feature 4 セクション追加、v0.2.0 plan の Feature 4 状態を「✅ 完了」に更新。

---

## Task 14: `emoji-test.txt` を docs 配下に移動 + `manual-qa-v0.2.0.md` に Feature 4 セクション追加

**Files:**
- Create: `docs/emoji-test.txt`
- Modify: `docs/manual-qa-v0.2.0.md`

**Interfaces:**
- Produces: repo に永続化した emoji-test.txt (Phase B で使ったものと同一の 9 group)
- Produces: `docs/manual-qa-v0.2.0.md` に Feature 4 セクション (27 セル QA テーブル + Regression QA)

- [ ] **Step 1: Move emoji-test.txt from scratchpad to docs**

scratchpad 版 `emoji-test.txt` の内容をベースに `docs/emoji-test.txt` を作成 (path が変わるだけ、内容は Phase B で使ったものと同一)。 scratchpad は session-local なので同一内容を repo 側に複製する形。

`docs/emoji-test.txt`:

```text
# Feature 4 emoji width dynamic test strings
# noriba GUI で PS7 / WSL (bash) / PS5 を起動して各行を cat / echo する用。
#
# 使い方 (PowerShell):
#   Get-Content docs/emoji-test.txt | ForEach-Object { Write-Host $_ }
#
# 使い方 (bash / WSL):
#   cat docs/emoji-test.txt
#
# 各行末の `|` は「カーソル/次文字位置ズレ検知用マーカー」。
# 正しく描画されていれば `|` は行末に 1 個だけ、視覚的に整列している状態。
# カーソルドリフトが起きていれば `|` の左に余分な空白 or 隣文字への食い込み。
# --------------------------------------------------------------------
# G1  EAW=W emoji (unicode-width が 2 と判定する系)
G1: 🌈🌟🍎🐈🎉|

# G2  BMP 単一 codepoint presentation emoji (unicode-width が 1 と返すが glyph は ~2 cell 幅)
G2: ✨❤★☂✂|

# G3  VS16 強制 emoji presentation (base + U+FE0F)
G3: ❤️☂️✂️★️|

# G4  VS15 強制 text presentation (base + U+FE0E)
G4: ❤︎☂︎✂︎★︎|

# G5  ZWJ sequence (家族絵文字・職業絵文字)
G5: 👨‍👩‍👧‍👦 👨‍💻 👩‍🚀|

# G6  Skin tone modifier
G6: 👋🏻👋🏼👋🏽👋🏾👋🏿|

# G7  Regional indicator pair (flag)
G7: 🇯🇵🇺🇸🇬🇧🇩🇪|

# G8  CJK 全角 (既知動作、reference)
G8: あいうえお漢字全角|

# G9  Mix (実運用に近い例)
G9: hello 🌈 world ✨ こんにちは 👨‍👩‍👧|
```

- [ ] **Step 2: Add Feature 4 section to manual-qa-v0.2.0.md**

`docs/manual-qa-v0.2.0.md` の末尾 (or Feature 3/5 の下) に追加:

```markdown
## Feature 4 — 絵文字 cell 幅整合 + DSR/CPR

**Test setup**:
- `cargo run -p noriba-gui -- --shell powershell7` (PS7)
- `cargo run -p noriba-gui -- --shell powershell5` (PS5)
- `cargo run -p noriba-gui -- --shell wsl` (WSL bash)
- 各 shell で `docs/emoji-test.txt` を cat または各行を Write-Host で貼り付け、visual を確認

### 絵文字 QA (27 セル)

| Group | 内容 | PS7 期待 | PS7 結果 | PS5 期待 | PS5 結果 | WSL 期待 | WSL 結果 |
|---|---|---|---|---|---|---|---|
| G1 | EAW=W emoji `🌈🌟🍎🐈🎉|` | 各絵文字 2 cell、`|` は行末で整列 | ? | shell 側で判定差、OK ならまま | ? | 2 cell 整列 | ? |
| G2 | BMP presentation `✨❤★☂✂|` | 各絵文字 2 cell、隣接文字に spill しない | ? | 同上 | ? | 同上 | ? |
| G3 | VS16 `❤️☂️✂️★️|` | 各 1 emoji=2 cell、VS16 が独立描画されない | ? | 同上 | ? | 同上 + プロンプト重複なし | ? |
| G4 | VS15 `❤︎☂︎✂︎★︎|` | text presentation で 1 cell、VS15 独立描画なし | ? | 同上 | ? | 同上 + プロンプト重複なし | ? |
| G5 | ZWJ `👨‍👩‍👧‍👦` | 1 グラフェム = 2 cell (爆散しない) | ? | 同上 | ? | 同上 | ? |
| G6 | Skin tone `👋🏻👋🏼👋🏽👋🏾👋🏿|` | 各 hand+skin tone = 2 cell、色パレット独立描画なし | ? | 同上 | ? | 同上 | ? |
| G7 | Flag `🇯🇵🇺🇸🇬🇧🇩🇪|` | 各 flag = 2 cell、prompt 越境なし | ? | 同上 | ? | 同上 | ? |
| G8 | CJK 全角 `あいうえお漢字全角` | 各 2 cell、regression なし | ? | 同上 | ? | 同上 | ? |
| G9 | Mix `hello 🌈 world ✨ こんにちは 👨‍👩‍👧` | 全解消 (レイアウト崩れなし) | ? | 同上 | ? | 同上 | ? |

**判定記号**:
- ✅ 期待通り
- ⚠️ 一部残る (Feature 4 スコープ外の症状 (a)(e)(g) は許容)
- ❌ regression / 期待外れ

### Regression QA (Feature 1-3, 5 の既存挙動)

| Feature | 検証項目 | 結果 |
|---|---|---|
| 1 (固定 grid + --zoom) | `--cols 80 --rows 24 --zoom 1.5` で起動、layout 保持 | ? |
| 2 (DECTCEM) | vim 起動時に cursor 表示/非表示切替が動く | ? |
| 3 (TUI) | vim / less / claude で alt screen + mouse tracking 動作 | ? |
| 5 (PS 5/7) | `--shell powershell5` と `--shell powershell7` 両方起動成功 | ? |
```

- [ ] **Step 3: Run test/fmt/clippy (docs 追加のみだが workspace CI に影響ないこと確認)**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: all green (docs 変更のみ、code 影響なし)。

- [ ] **Step 4: Commit**

```powershell
git add docs/emoji-test.txt docs/manual-qa-v0.2.0.md
git commit -m "docs: add emoji-test.txt and Feature 4 QA section to manual-qa-v0.2.0"
```

---

## Task 15: v0.2.0 plan の Feature 4 状態を「✅ 完了」に更新

**Files:**
- Modify: `docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md`

**Interfaces:**
- Modified: Feature 4 の roadmap 表の状態を「⏳ 別 plan (TBD)」から「✅ 完了」に変更、plan link を追加

**Prerequisite**: 洋一郎さんが Task 14 の QA table を全 27 セル + Regression 全埋めて全て緑 (or 許容範囲) と判定してから実施。

- [ ] **Step 1: Verify all Feature 4 QA cells are filled and passing**

`docs/manual-qa-v0.2.0.md` の Feature 4 QA table (Task 14 Step 2) と Regression QA table が完全に埋まっている、かつ全項目が ✅ or 「⚠️ (Feature 4 スコープ外の (a)(e)(g) 症状のみ)」であることを目視確認。 ❌ がある場合はこのタスクを実施せず、原因調査 → 該当 Stage に戻る。

- [ ] **Step 2: Update v0.2.0 plan Feature 4 row**

`docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md` の roadmap 表 (line ~23-27):

```markdown
| # | 機能 | 状態 |
|---|---|---|
| **1** | 固定グリッド + `--zoom` CLI (寸法モデル反転) | ✅ 完了 (`866299e` + QA fix `b88fd2d`) |
| **2** | DECTCEM カーソル可視制御 (`?25h` / `?25l`) | ✅ 完了 (`3eed70e`) |
| **3** | TUI アプリ対応 (Alt Screen + Mouse Tracking + `?2026`) | ✅ 実装完了 (2026-09-08 manual QA 全 15 シナリオ緑) → [plan](2026-09-07-noriba-tui-support.md) |
| **4** | 絵文字 cell 幅整合 (Grapheme Cluster + DSR/CPR) | ✅ 完了 (<commit-hash>, 2026-<MM-DD> manual QA 27 セル + Regression 全緑) → [plan](2026-09-08-noriba-feature4.md) |
| **5** | PowerShell 5 / 7 shell 選択 (`"powershell"` → `"powershell5"` rename + `"powershell7"` 追加) | ✅ 完了 (`a3dd969` + QA rows `770942b` + `$PROFILE` fix `9b3622b`, 2026-09-08 manual QA 全 15 シナリオ緑) |
```

`<commit-hash>` は最終 commit の short SHA、`<MM-DD>` は QA 完了日で置換。

- [ ] **Step 3: Run fmt (docs 変更のみだが念のため)**

```powershell
cargo fmt --all --check
```

Expected: OK。

- [ ] **Step 4: Commit**

```powershell
git add docs/superpowers/plans/2026-09-07-noriba-v0.2.0.md
git commit -m "docs: mark v0.2.0 Feature 4 (emoji cluster width + DSR/CPR) complete"
```

- [ ] **Step 5: Merge feature branch to main**

```powershell
git checkout main
git merge --ff-only feature/emoji-cluster-width
git branch -d feature/emoji-cluster-width
```

Expected: fast-forward merge 成功 (Feature 4 の全 commit が main に着地)、feature branch 削除完了。

- [ ] **Step 6 (optional): Push**

```powershell
git push origin main
```

洋一郎さんの明示指示があった場合のみ実施 (CLAUDE.md ルール準拠)。

---

**Stage 4 完了ゲート = Feature 4 完了ゲート**:
- 全 15 Task が緑
- Feature 4 QA table 27 セル + Regression 全緑
- `feature/emoji-cluster-width` branch が main に fast-forward merge 済み
- v0.2.0 plan の Feature 4 状態が「✅ 完了」に更新済み

---

## 補足: Stage 間依存と中間状態の保証 (spec §8.1 再掲)

| Stage | 中間状態の視覚挙動 | 「悪化しない」保証 |
|---|---|---|
| Stage 1 完了 (Task 3 後) | 絵文字挙動 = Stage 0 と同一、WSL で (f) 解消 | 追加のみ、既存 print/render パス touch なし |
| Stage 2 完了 (Task 11 後) | 絵文字挙動 = Stage 1 と同一 (renderer 未更新)、grid 内に cluster 情報保持 | cluster 情報は grid にあるが renderer 未使用、既存 char パスで描画継続 |
| Stage 3 完了 (Task 13 後) | 症状 (b)(c)(d) 解消、視覚的大幅改善 | Stage 2 の cluster 情報を使うのみ、regression なし |
| Stage 4 完了 (Task 15 後) | 変化なし (docs + tests のみ) | — |

各 Stage 独立して main に merge しても既存挙動を壊さないので、Stage 1 → main → Stage 2 → main のようなインクリメンタルリリースも可能 (実装時判断)。

---

## 参考: 依存 crate のバージョン確認

Task 4 で追加した crate の実 API 確認:

```powershell
cargo doc -p unicode-segmentation --no-deps --open
cargo doc -p unicode-properties --no-deps --open
```

**unicode-properties 0.1.x (`emoji` feature 有効)** の関連 API (2026-09-08 ledger ruling で確認済み):

```rust
use unicode_properties::{EmojiStatus, UnicodeEmoji};

// trait method on char
let status: EmojiStatus = c.emoji_status();

// Emoji_Presentation=Yes 判定は以下 4 variant のいずれか
match c.emoji_status() {
    EmojiStatus::EmojiPresentation
    | EmojiStatus::EmojiPresentationAndModifierBase
    | EmojiStatus::EmojiPresentationAndEmojiComponent
    | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent => { /* wide */ }
    _ => { /* narrow */ }
}

// 他バリアント (width=1 の text 扱い): NonEmoji, EmojiOther, EmojiOtherAndEmojiComponent など

// Free helpers (unicode_properties::emoji::*)
unicode_properties::emoji::is_regional_indicator(c);           // U+1F1E6..=U+1F1FF
unicode_properties::emoji::is_emoji_presentation_selector(c);  // U+FE0F (VS16)
unicode_properties::emoji::is_text_presentation_selector(c);   // U+FE0E (VS15)
unicode_properties::emoji::is_zwj(c);                          // U+200D (ZWJ)
```

**Task 5/9 での選択**: `is_regional_indicator` は plan では hand-written wrapper として定義 (crate の同名関数を直接使ってもよいが、テストと呼び出し側のコードが少しシンプルになる)。 VS16/VS15/ZWJ 判定は現在の plan では `char == '\u{FE0F}'` などの直接比較を使っている — crate の predicate に置換しても同等 (可読性の好み、実装時に判断)。
