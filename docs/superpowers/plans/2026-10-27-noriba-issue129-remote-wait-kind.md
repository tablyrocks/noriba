# リモート端末の待ち種別 (WaitKind) と `msg=` の通知 (Issue #129) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** リモートから見ている端末の OSC 7501 待ち種別 (✋ / ❓ / 🔑 / ✅ / ❌) を発行側と同じに表示し、OS 通知が「何を待っているか」(種別の定型文か OSC 7501 の `msg=`) を言い、種別の変化で再通知する。旧版 (<= 0.5.24) との混在で接続が切れない。

**Architecture:** 新しい `MirrorFrame::TerminalsV2 { all, kinds }` を末尾に足し、発行側は購読者の `Hello.app_version` が 0.5.25 以上のときだけそれを書く (旧い購読者は従来の `Terminals`)。見る側は `kinds` を `RemoteTerminal.wait_kind` と `AppState::attention` の kind に写し、同じ epoch の中の kind / text の変化を「更新」として扱う。通知 planner は「新しい待ち」の鍵を `(since, kind)` にし、本文のフォールバックを種別ごとの定型文にする。`Session::observe_attention` が OSC 7501 の `msg=` を `NotificationText` にして既存の経路に流す。

**Tech Stack:** Rust 1.98.1 (edition 2024)、postcard + serde (wire)、既存のテスト seam (`App::new_test_app`、`TestMirrorClient`、`FakePublisher`、`FakePty`)。

**Spec:** `docs/superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md` (決定 D1〜D14 は spec §9)

## Global Constraints

- ブランチ `feat/remote-wait-kind` (main 直コミット禁止)。push / PR / tag は洋一郎さんの明示指示を待つ。
- コミットメッセージ・ソースコメントは単一行英語 (`.agents/rules/process.md`)。既存のコメント / docstring は消さない。
- ファイルは ~1,000 行以内 (Directive 4)。`crates/noriba-gui/src/app/remote.rs` と `messaging/mirror_publish.rs` が上限に近いので、増えるなら behavior-neutral に分割してよい。
- 両 OS で型検査: 各 Task の最後に `cargo check-win` と `cargo check-mac` を通す。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`。
- `MIRROR_VERSION` は 1 のまま、`Hello` は不変、新しい variant は `MirrorFrame` の末尾 (tag 8)。旧 variant のバイト列は不変 (spec §2 アンチゴール)。
- `WAIT_KIND_MIN_VERSION = (0, 5, 25)`。`noriba-gui` / `noriba-messaging` / `noriba-viewer` の版は Task 0 で `0.5.25` に上げる (D3)。
- テストは実データに触らない (`cross-platform.md` hermetic 規約)。`noriba.exe` (洋一郎さんの GUI) には触らない。
- QA 行を足す / 変えたら `cargo xtask qa lint` を通す。新しい行の `introduced = "v0.5.25"`。
- 通知本文の定型文 (spec §4.4): Permission / 種別不明 → `Waiting for input`、Question → `Question`、Auth → `Sign-in required`、Done → `Turn complete`、Error → `Error`。
- ヘッダ文言 (既存 `main_terminal_status_label`): `✋ Action Required` / `❓ Question` / `🔑 Sign-in required` / `✅ Turn complete` / `❌ Error`、kind 無し → `✋ Waiting for input`。

## Review Focus

1. **同じ epoch の `Terminals` が繰り返し届く** (age だけ違う) → 通知は 1 回、`since` は動かない (R16)。Task 6 のテスト `the_same_epoch_with_the_same_kind_and_text_posts_once` で固定。
2. **旧い見る側 (`app_version` "0.5.24" / "test") に `TerminalsV2` が 1 フレームでも届く** → 接続が切れる。Task 2 の `an_old_subscriber_never_gets_terminals_v2` で固定。
3. **kind が変わっても `same_except_age` が真で republish されない** → 見る側が最初の kind で固まる。Task 3 の `a_kind_change_republishes_with_the_same_epoch` で固定。
4. **`hide_body` でエージェントの文章が漏れる** (`msg=` が新しい入口から入るため)。Task 4 の `hide_body_posts_the_kinds_fallback_never_the_text` と Task 5 の `osc_7501_msg_is_hidden_by_hide_body` で固定。
5. **kind が変わったのに前の kind の文章が通知に出る** (✋「Allow Bash?」→ ✅ で `msg=` 無し)。Task 5 の `a_kind_change_without_a_new_text_drops_the_old_wait_text` と Task 7 の end to end で固定。

---

### Task 0: ブランチと版の門

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml:3`, `crates/noriba-messaging/Cargo.toml:3`, `crates/noriba-viewer/Cargo.toml:3` (`version = "0.5.25"`)
- Modify: `Cargo.lock` (再生成)

- [ ] **Step 1: ブランチを切る**

Run: `git checkout -b feat/remote-wait-kind main`

- [ ] **Step 2: 3 crate の `version` を `0.5.25` にし、`cargo check -p noriba-gui` で `Cargo.lock` を更新する**

- [ ] **Step 3: 版を確認する**

Run: `grep -n '^version' crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml && grep -c 'version = "0.5.25"' Cargo.lock`
Expected: 3 行とも `0.5.25`、`Cargo.lock` に 3 回。

- [ ] **Step 4: Commit**

```bash
git add crates/noriba-gui/Cargo.toml crates/noriba-messaging/Cargo.toml crates/noriba-viewer/Cargo.toml Cargo.lock
git commit -m "chore: bump version to 0.5.25 for the remote wait kind gate (#129)"
```

---

### Task 1: wire — `WireWaitKind`、`TerminalsV2`、`supports_wait_kind`

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs` (型は `MirrorFrame` の直後、関数は `supports_input` の直後、テストは末尾の `tests` mod)

**Interfaces:**
- Produces:
  - `pub enum WireWaitKind { Permission, Question, Auth, Done, Error }` (`Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize`)
  - `pub type WaitKinds = Vec<(TerminalUuid, WireWaitKind)>;`
  - `MirrorFrame::TerminalsV2 { all: Vec<TerminalState>, kinds: WaitKinds }` — 末尾の variant、encode の先頭バイトは 8
  - `pub const WAIT_KIND_MIN_VERSION: (u64, u64, u64) = (0, 5, 25);`
  - `pub fn supports_wait_kind(app_version: &str) -> bool`
  - `fn version_at_least(app_version: &str, min: (u64, u64, u64)) -> bool` (private。`supports_input` も `INPUT_MIN_VERSION` でこれを呼ぶように書き換える。挙動は不変)
  - `mirror/mod.rs` は `pub use wire::*` なので再エクスポートは自動。

- [ ] **Step 1: 失敗するテストを書く** (`wire.rs` の `tests` mod)

```rust
#[test]
fn terminals_v2_round_trips_and_is_the_last_variant() {
    let f = MirrorFrame::TerminalsV2 {
        all: vec![state(10)],
        kinds: vec![([7; 16], WireWaitKind::Done), ([8; 16], WireWaitKind::Question)],
    };
    assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
    assert_eq!(f.encode()[0], 8);
    for k in [WireWaitKind::Permission, WireWaitKind::Question, WireWaitKind::Auth, WireWaitKind::Done, WireWaitKind::Error] {
        let f = MirrorFrame::TerminalsV2 { all: vec![], kinds: vec![([1; 16], k)] };
        assert_eq!(MirrorFrame::decode(&f.encode()).unwrap(), f);
    }
}

#[test]
fn supports_wait_kind_accepts_0_5_25_and_up() {
    for yes in ["0.5.25", "0.6.0", "0.5.25-rc1", "1.0.0"] {
        assert!(supports_wait_kind(yes), "{yes}");
    }
    for no in ["0.5.24", "0.5.17", "test", "", "0.5"] {
        assert!(!supports_wait_kind(no), "{no}");
    }
}
```

`existing_variants_keep_their_v0_5_16_bytes` に `Terminals { all: vec![] }` の **バイト列全体** が `vec![2, 0]` であることを足す (tag だけでなく中身も不変、D1)。

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-messaging mirror::wire -- --nocapture 2>&1 | tail -20`
Expected: コンパイルエラー (`TerminalsV2` / `WireWaitKind` / `supports_wait_kind` 未定義)。

- [ ] **Step 3: 実装する** — 上記 Interfaces のとおり。`version_at_least` は今の `supports_input` の本体を一般化したもの。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-messaging mirror::wire`
Expected: 全 PASS (既存 `supports_input_compares_numbers_only` と `input_frames_round_trip` を含む)。

- [ ] **Step 5: QA 行 MSG-038 を足す** (`docs/qa/messaging.toml` 末尾、MSG-037 の後)

```toml
[[item]]
id = "MSG-038"
title = "Mirror TerminalsV2 (#129): the wait kinds frame round-trips as the last variant (tag 8), the v0.5.16 variants' bytes are unchanged (Terminals with an empty list is still [2, 0]), and supports_wait_kind accepts 0.5.25+ only"
introduced = "v0.5.25"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-messaging[lib]::mirror::wire::tests::terminals_v2_round_trips_and_is_the_last_variant",
  "noriba-messaging[lib]::mirror::wire::tests::existing_variants_keep_their_v0_5_16_bytes",
  "noriba-messaging[lib]::mirror::wire::tests::supports_wait_kind_accepts_0_5_25_and_up",
]
```

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: Commit**

```bash
git add crates/noriba-messaging/src/mirror/wire.rs docs/qa/messaging.toml
git commit -m "feat(messaging): add the TerminalsV2 mirror frame with wait kinds and the 0.5.25 gate (#129)"
```

---

### Task 2: 発行側 (messaging) — 購読者の版で `Terminals` / `TerminalsV2` を出し分ける

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_publish.rs` (`PublishCmd` :67、`Shared` :102、`Subscriber` :153、`Registry` :161、`publish_terminals` :273、`publish_gone` :285、`register` :321、`farewell_all` :365 付近、`read_loop` :548 付近、`write_loop` :720、tests `shape` :816)
- Modify: `crates/noriba-gui/src/messaging/host.rs:782` (`publish_terminals`)
- Modify: `crates/noriba-gui/src/app/mirror_publish.rs:138` (呼び出しを `publish_terminals(all, Vec::new())` に、Task 3 で中身を入れる)
- Modify: `crates/noriba-gui/tests/remote_view_e2e.rs:80` (`publish_state` の呼び出しを 2 引数に)
- Test: `crates/noriba-gui/tests/messaging_mirror.rs`

**Interfaces:**
- Consumes: Task 1 の `WaitKinds`、`supports_wait_kind`、`MirrorFrame::TerminalsV2`
- Produces:
  - `PublishCmd::Terminals { all: Vec<TerminalState>, kinds: WaitKinds }` (タプル variant から struct variant へ)
  - `Shared.wait_kinds: AtomicBool` (購読者が `TerminalsV2` を読める。`read_loop` が `register` の前に `store(true)`)
  - `Subscriber.wait_kinds: bool`
  - `Registry.terminals: Option<(Vec<TerminalState>, WaitKinds)>`
  - `MirrorPublishers::publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds)`
  - `MessagingHost::publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds)`
  - `register(&self, instance, shared, wants, wait_kinds: bool) -> u64`
  - writer: `PublishCmd::Terminals { all, kinds }` → `shared.wait_kinds` が真なら `MirrorFrame::TerminalsV2 { all, kinds }`、偽なら `MirrorFrame::Terminals { all }`
  - `publish_gone` は `kinds` からも `id` を retain で外す。`farewell_all` は `Terminals { all: Vec::new(), kinds: Vec::new() }`。

- [ ] **Step 1: 失敗するテストを書く** (`tests/messaging_mirror.rs`。`state(id)` と `join_terminal` を使う)

```rust
fn is_terminals_v2(f: &MirrorFrame) -> bool { matches!(f, MirrorFrame::TerminalsV2 { .. }) }

#[test]
fn a_subscriber_that_says_0_5_25_gets_terminals_v2_with_the_kinds() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Done)]);
    let mut c = TestMirrorClient::connect_with_version(host.listener_port(), &key(), [7; 16], "0.5.25");
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => {
            assert_eq!(all.len(), 1);
            assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);
        }
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

#[test]
fn an_old_subscriber_never_gets_terminals_v2() {
    let (mut host, _) = host();
    let id = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Done)]);
    for version in ["test", "0.5.24"] {
        let mut c = TestMirrorClient::connect_with_version(host.listener_port(), &key(), [7; 16], version);
        assert!(c.wait_for(Duration::from_secs(3), |f| matches!(f, MirrorFrame::Terminals { .. })).is_some(), "{version}");
        host.publish_terminals(vec![state(id)], vec![(id, WireWaitKind::Error)]);
        assert!(c.wait_for(Duration::from_secs(3), |f| matches!(f, MirrorFrame::Terminals { .. })).is_some(), "{version}");
        // Every frame this subscriber ever saw: no TerminalsV2 among them.
        let mut seen = Vec::new();
        while let Some(f) = c.recv_timeout(Duration::from_millis(300)) { seen.push(f); }
        assert!(!seen.iter().any(is_terminals_v2), "{version}: {seen:?}");
    }
}

#[test]
fn gone_drops_the_kind_from_the_replayed_list() {
    let (mut host, _) = host();
    let a = join_terminal(&mut host, true);
    let b = join_terminal(&mut host, true);
    host.publish_terminals(vec![state(a), state(b)], vec![(a, WireWaitKind::Done), (b, WireWaitKind::Question)]);
    host.publish_gone(a);
    let mut c = TestMirrorClient::connect_with_version(host.listener_port(), &key(), [8; 16], "0.5.25");
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => {
            assert_eq!(all.iter().map(|s| s.id).collect::<Vec<_>>(), vec![b]);
            assert_eq!(kinds, vec![(b, WireWaitKind::Question)]);
        }
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}
```

`an_old_subscriber_never_gets_terminals_v2` の「`TerminalsV2` を 1 つも書かない」は、旧い `read_frame` が未知の variant で接続を切ることの証明 (spec §2 アンチゴール、v0.5.17 R1 と同型)。

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --test messaging_mirror terminals_v2 2>&1 | tail -20`
Expected: コンパイルエラー (`publish_terminals` の引数の数)。

- [ ] **Step 3: 実装する** — Interfaces のとおり。`read_loop` の `Hello` の match で `app_version` も束縛し、`shared.wait_kinds.store(supports_wait_kind(&app_version), Ordering::Release)` を `publishers.register(..)` の前に置く。writer は `shared.wait_kinds.load(Ordering::Acquire)` で分岐。`shape` テストのパターンを `PublishCmd::Terminals { .. } => "T"` に、`coalescing_*` の `PublishCmd::Terminals(Vec::new())` を struct 形に直す。`app/mirror_publish.rs:138` と `remote_view_e2e.rs:80` の呼び出しは `Vec::new()` を渡してコンパイルを通す。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --test messaging_mirror && cargo test -p noriba-gui --lib messaging::mirror_publish && cargo test -p noriba-gui --test remote_view_e2e`
Expected: 全 PASS。

- [ ] **Step 5: QA 行 MSG-025 を更新する** — title の末尾に「; a subscriber whose Hello says 0.5.25 or later gets TerminalsV2 with the wait kinds, an older one (test, 0.5.24) gets Terminals and never a TerminalsV2 frame, and Gone drops the terminal's kind from the list replayed to a new subscriber」を足し、`tests` に上の 3 つ (`noriba-gui[test:messaging_mirror]::...`) を足す。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: 両 OS の型検査**

Run: `cargo check-win && cargo check-mac`
Expected: どちらも警告なし。

- [ ] **Step 7: Commit**

```bash
git add crates/noriba-gui/src/messaging/mirror_publish.rs crates/noriba-gui/src/messaging/host.rs crates/noriba-gui/src/app/mirror_publish.rs crates/noriba-gui/tests/messaging_mirror.rs crates/noriba-gui/tests/remote_view_e2e.rs docs/qa/messaging.toml
git commit -m "feat(messaging): send TerminalsV2 only to subscribers that announce 0.5.25 or later (#129)"
```

---

### Task 3: 発行側 (UI スレッド) — kind を集め、kind / text の変化で republish する

**Files:**
- Modify: `crates/noriba-gui/src/app/mod.rs:268-281` (フィールド)
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs:311` 付近 (フィールドの初期化)
- Modify: `crates/noriba-gui/src/app/mirror_publish.rs` (`sync_mirror_publish` :72-178、`terminal_state_of` :183-215、`mirror_forget` :218、`test_set_waiting` :234)
- Test: `crates/noriba-gui/src/app/tests/mirror_publish.rs`

**Interfaces:**
- Consumes: Task 2 の `MessagingHost::publish_terminals(all, kinds)`、Task 1 の `WireWaitKind` / `WaitKinds`
- Produces:
  - `App.mirror_wait_epochs: HashMap<TerminalId, u64>` (text を凍結しない。D9)
  - `App.mirror_last_kinds: HashMap<TerminalId, WireWaitKind>` (最後に発行した kind)
  - `pub(crate) fn wire_wait_kind(attention: &Attention) -> Option<WireWaitKind>` (`app/mirror_publish.rs`、自由関数): `Attention::Waiting { source: AttentionSource::Osc7501, kind, .. }` のときだけ `Some` (D10)。`WaitKind` → `WireWaitKind` の写像はここ。
  - `terminal_state_of` の `Wait.text` = `info.share_screen.then(|| self.last_wait_text.get(&tid).cloned()).flatten()` (最新の文章、D9)
  - `sync_mirror_publish` の変化検出: `same_except_age` が真でも `wire_wait_kind(attention) != mirror_last_kinds.get(tid)` なら `changed = true`。`kinds` は joined 端末のうち `wire_wait_kind` が `Some` のものだけ (`--no-screen` も含む、D13)、`all` と同じく id 順。
  - `#[doc(hidden)] pub fn test_set_waiting_osc7501(&mut self, tid: TerminalId, kind: WaitKind, text: Option<&str>)`: `test_set_waiting` と同じだが `source: Osc7501`、`kind`。既に待っていれば `since` を保つ (tracker と同じ)。

- [ ] **Step 1: 失敗するテストを書く** (`app/tests/mirror_publish.rs`。`connect` の隣に `connect_v2(app)` = `TestMirrorClient::connect_with_version(.., [7; 16], "0.5.25")` と `is_terminals_v2` を足す)

```rust
fn next_v2(c: &mut TestMirrorClient) -> (Vec<TerminalState>, WaitKinds) {
    match c.wait_for(Duration::from_secs(3), is_terminals_v2) {
        Some(MirrorFrame::TerminalsV2 { all, kinds }) => (all, kinds),
        other => panic!("expected TerminalsV2, got {other:?}"),
    }
}

#[test]
fn a_kind_change_republishes_with_the_same_epoch() {
    let (mut app, tid, _fake) = fixture();
    let mut c = connect_v2(&app);
    wait_for_viewer(&app);
    app.sync_mirror_publish(Instant::now());
    let _ = next_v2(&mut c);
    let id = tid.into_uuid().into_bytes();

    app.test_set_waiting_osc7501(tid, WaitKind::Permission, Some("Allow Bash?"));
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(all[0].waiting.as_ref().unwrap().epoch, 1);
    assert_eq!(kinds, vec![(id, WireWaitKind::Permission)]);

    app.test_set_waiting_osc7501(tid, WaitKind::Done, None);
    app.sync_mirror_publish(Instant::now());
    let (all, kinds) = next_v2(&mut c);
    assert_eq!(all[0].waiting.as_ref().unwrap().epoch, 1, "a kind change is not a new wait");
    assert_eq!(kinds, vec![(id, WireWaitKind::Done)]);

    std::thread::sleep(Duration::from_millis(300));
    app.sync_mirror_publish(Instant::now());
    assert!(c.wait_for(Duration::from_millis(500), is_terminals_v2).is_none(), "age alone does not republish");
}

#[test]
fn a_text_change_in_the_same_epoch_republishes_the_latest_text() {
    // Permission "Allow Bash?" -> same kind, text "Allow Edit?" -> TerminalsV2 with epoch 1 and the new text.
}

#[test]
fn a_legacy_wait_has_no_kind_on_the_wire() {
    // test_set_waiting(tid, Some("x")) (source Notification) -> TerminalsV2 with all[0].waiting Some and kinds empty.
}

#[test]
fn a_no_screen_terminal_publishes_its_kind_but_no_text() {
    // join with share_screen: false (see a_terminal_that_does_not_share_its_screen_publishes_a_wait_without_text),
    // test_set_waiting_osc7501(tid, WaitKind::Question, Some("secret")) -> kinds == [(id, Question)], waiting.text == None.
}
```

2〜4 本目は 1 本目と同じ形で書く (コメントの筋書きどおり)。既存の `a_viewer_that_reconnects_mid_wait_sees_the_same_epoch_and_text` と `a_wait_publishes_one_epoch_with_its_text_and_age_changes_do_not_republish` は `connect` (旧版の購読者) のまま通り続けること。

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --lib app::tests::mirror_publish 2>&1 | tail -20`
Expected: コンパイルエラー (`test_set_waiting_osc7501` 未定義)。

- [ ] **Step 3: 実装する** — Interfaces のとおり。`mirror_wait_epochs` の型変更に伴い、epoch の作成は `insert(tid, seq)` だけ、`mirror_forget` は `mirror_last_kinds` も消す。`sync_mirror_publish` の冒頭の `last_wait_text.retain(..)` は残す (待ちが終われば文章も消える)。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --lib app::tests::mirror_publish`
Expected: 新旧 12 本すべて PASS。

- [ ] **Step 5: QA 行 MSG-025 の `tests` に 4 本を足し**、title の UI 側の文を「a wait is published once per epoch with its latest text (age changes do not republish, a kind change or a text change inside the epoch republishes with the same epoch, only an OSC 7501 wait carries a kind, a --no-screen terminal's wait carries its kind but no text, ...)」に直す。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: 両 OS の型検査** — `cargo check-win && cargo check-mac`

- [ ] **Step 7: Commit**

```bash
git add crates/noriba-gui/src/app/mod.rs crates/noriba-gui/src/app/lifecycle/mod.rs crates/noriba-gui/src/app/mirror_publish.rs crates/noriba-gui/src/app/tests/mirror_publish.rs docs/qa/messaging.toml
git commit -m "feat(app): publish OSC 7501 wait kinds and republish on a kind or text change (#129)"
```

---

### Task 4: 通知 planner — `(since, kind)` で再通知、種別の定型文

**Files:**
- Modify: `crates/noriba-gui/src/os_notify/text.rs` (`FALLBACK_BODY` :8、`body_for` :51、tests)
- Modify: `crates/noriba-gui/src/os_notify/planner.rs` (`seen` :39、`on_frame` :53-130、tests `World` :189)
- Modify: `docs/qa/os-notify.toml` (OSNOTIFY-002、OSNOTIFY-003)

**Interfaces:**
- Produces:
  - `pub fn fallback_body(kind: Option<WaitKind>) -> &'static str` (`text.rs`): Global Constraints の表。`FALLBACK_BODY` は Permission / None の値として残す。
  - `pub fn body_for(text: Option<&NotificationText>, kind: Option<WaitKind>, hide_body: bool) -> String`: `hide_body` なら常に `fallback_body(kind)`、それ以外は body → title → `fallback_body(kind)`。
  - `OsNotifyPlanner.seen: HashMap<TerminalId, (Instant, Option<WaitKind>)>`; 「新しい待ち」= `(since, kind)` が前回と違う端末。`updated` 経路 (この frame の text で本文が変わる) は不変。`posted` の本文比較は不変。
  - kind は `Attention::wait_kind()` で読む (source は見ない: 手元の legacy wait は `Permission` → "Waiting for input" で今までどおり)。

- [ ] **Step 1: 失敗するテストを書く**

`text.rs` tests:
```rust
#[test]
fn the_fallback_names_the_kind() {
    use noriba_gallery::widgets::WaitKind as K;
    assert_eq!(fallback_body(None), "Waiting for input");
    assert_eq!(fallback_body(Some(K::Permission)), "Waiting for input");
    assert_eq!(fallback_body(Some(K::Question)), "Question");
    assert_eq!(fallback_body(Some(K::Auth)), "Sign-in required");
    assert_eq!(fallback_body(Some(K::Done)), "Turn complete");
    assert_eq!(fallback_body(Some(K::Error)), "Error");
}
```
既存の `body_prefers_body_then_title_then_fallback` と `hide_body_always_uses_the_fallback` は新しいシグネチャ (`kind: None`) に直し、後者に `body_for(Some(&nt(None, Some("secret"))), Some(K::Done), true) == "Turn complete"` を足す。

`planner.rs` tests (`World` に `fn wait_kind(&mut self, tid, since, kind: WaitKind)` を足す。`source: AttentionSource::Osc7501`):
```rust
#[test]
fn a_kind_change_in_the_same_wait_posts_again_with_the_kinds_fallback() {
    let (mut w, mut p, t) = (World::new(), OsNotifyPlanner::new(), TerminalId::new());
    let since = Instant::now();
    w.wait_kind(t, since, WaitKind::Permission);
    assert_eq!(w.frame(&mut p), vec![post(t, "Waiting for input")]);
    w.wait_kind(t, since, WaitKind::Done);
    assert_eq!(w.frame(&mut p), vec![post(t, "Turn complete")]);
    assert!(w.frame(&mut p).is_empty(), "same since, kind and body: nothing");
}

#[test]
fn a_kind_change_with_a_text_in_the_same_frame_posts_the_text() {
    // Permission -> Done with w.text(t, "Edited main.rs") in the Done frame -> post "Edited main.rs".
}

#[test]
fn hide_body_posts_the_kinds_fallback_never_the_text() {
    // hide_body = true; wait_kind Question + text "secret" -> post "Question"; then kind Error + text "secret2" -> post "Error".
}
```

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --lib os_notify 2>&1 | tail -20`
Expected: コンパイルエラー (`fallback_body` 未定義、`body_for` の引数)。

- [ ] **Step 3: 実装する** — Interfaces のとおり。`on_frame` の `now_seen` を `(since, kind)` の map にし、`new_waits` の判定を `self.seen.get(t) != Some(s)` のまま型だけ変える (タプル比較)。`body_for` の呼び出し 2 か所に `input.waiting.get(&tid).and_then(Attention::wait_kind)` を渡す。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --lib os_notify && cargo test -p noriba-gui --test os_notify_pipeline`
Expected: 全 PASS (pipeline の既存テストは kind 無しの待ちなので本文は "Waiting for input" のまま)。

- [ ] **Step 5: QA 行を更新する** — OSNOTIFY-002 の title を「... then the kind's fallback (`Waiting for input` for a permission or legacy wait, `Question`, `Sign-in required`, `Turn complete`, `Error`), Hide Message always uses the kind's fallback ...」に、tests に `the_fallback_names_the_kind` を足す。OSNOTIFY-003 の title に「a kind change inside one wait posts again with the kind's fallback (or that frame's text), Hide Message posts only the kind's fallback」を足し、tests に planner の 3 本を足す。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: Commit**

```bash
git add crates/noriba-gui/src/os_notify/text.rs crates/noriba-gui/src/os_notify/planner.rs docs/qa/os-notify.toml
git commit -m "feat(os-notify): post again on a wait kind change and name the kind in the fallback body (#129)"
```

---

### Task 5: 手元の端末 — OSC 7501 `msg=` を通知本文に、kind 変化で点滅と文章の破棄

**Files:**
- Modify: `crates/noriba-gui/src/session.rs:582-613` (`observe_attention`)、tests mod (末尾)
- Modify: `crates/noriba-gui/src/app/attention.rs:62-125` (`sync_attention_events`)
- Modify: `docs/qa/os-notify.toml` (新しい行 OSNOTIFY-013)
- Test: `crates/noriba-gui/tests/attention_navigation.rs` (既存の `Fx` を使う)

**Interfaces:**
- Produces:
  - `Session::observe_attention`: `sync_program_status()` の後、この frame の `pending_program_status_events` のうち `state` が `Blocked` / `Done` / `Error` で `message.is_some()` の **最後** の 1 つを `self.notification_text = Some(NotificationText { title: ev.title.clone(), body: ev.message.clone() })` にする (OSC 9 / 777 / 99 の代入の後に置くので 7501 が勝つ。D7')。`Working` / `Idle` / `Clear` の `message` は無視。
  - `App::sync_attention_events`: 端末ごとに `prev_kind = self.state.attention.get(&tid).and_then(Attention::wait_kind)` を `insert` の前に取り、`prev_kind.is_some() && prev_kind != current_attention.wait_kind()` なら (a) `entered = true` (D12、タスクバー点滅)、(b) この frame の `texts` にその端末の項目が無ければ `self.last_wait_text.remove(&tid)` (D11)。

- [ ] **Step 1: 失敗するテストを書く**

`session.rs` tests (`session_with_fake` を使う。base64: `Allow Bash?` = `QWxsb3cgQmFzaD8=`、`Edited main.rs` = `RWRpdGVkIG1haW4ucnM=`、`Claude Code` = `Q2xhdWRlIENvZGU=`):
```rust
#[test]
fn osc_7501_msg_becomes_the_notification_text() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]7501;state=blocked:kind=permission:title=Q2xhdWRlIENvZGU=:msg=QWxsb3cgQmFzaD8=\x07");
    s.pump();
    s.observe_attention(0, false, Instant::now());
    let t = s.take_notification_text().expect("a text");
    assert_eq!(t.title.as_deref(), Some("Claude Code"));
    assert_eq!(t.body.as_deref(), Some("Allow Bash?"));
    assert!(s.take_notification_text().is_none(), "taken once");
}

#[test]
fn osc_7501_working_msg_is_not_a_notification_text() {
    // state=working:msg=... -> observe_attention -> take_notification_text() is None.
}

#[test]
fn osc_7501_msg_wins_over_osc_9_in_the_same_frame() {
    // push "\x1b]9;from osc 9\x07" then the blocked frame with msg=RWRpdGVkIG1haW4ucnM= -> body "Edited main.rs".
}
```

`tests/attention_navigation.rs` (`Fx::feed` で背景端末に流す。`f.app.set_window_active_for_test(false)`、通知は `f.app.window().test_os_notify_commands()`、点滅は `f.app.flash_taskbar_call_count()`):
```rust
#[test]
fn a_kind_change_without_a_new_text_drops_the_old_wait_text_and_flashes() {
    // feed blocked:kind=permission:msg=QWxsb3cgQmFzaD8= -> one Post with body "Allow Bash?"; flashes = 1
    // feed state=done (no msg) -> Post with body "Turn complete" (not "Allow Bash?"); flashes = 2
    // feed state=error:msg=RWRpdGVkIG1haW4ucnM= -> Post with body "Edited main.rs"
}

#[test]
fn osc_7501_msg_is_hidden_by_hide_body() {
    // os_notifications_hide_body = true (set it the way tests/os_notify_pipeline.rs does);
    // feed blocked:kind=question:msg=QWxsb3cgQmFzaD8= -> Post body "Question" and no "Allow Bash?" anywhere.
}
```

点滅は `flash_taskbar_call_count()` の **差分** で見る (feed の前後で +1)。

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --lib session::tests::osc_7501_msg && cargo test -p noriba-gui --test attention_navigation a_kind_change 2>&1 | tail -20`
Expected: 1 本目は `take_notification_text()` が `None` で panic、2 本目は本文が "Allow Bash?" のままで失敗。

- [ ] **Step 3: 実装する** — Interfaces のとおり。`sync_attention_events` では `texts` にその端末の項目があるかを `texts.iter().any(|(t, _)| *t == tid)` で見る (その端末の `take_notification_text` は直前に push 済み)。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --lib session && cargo test -p noriba-gui --test attention_navigation && cargo test -p noriba-gui --test os_notify_pipeline`
Expected: 全 PASS。

- [ ] **Step 5: QA 行 OSNOTIFY-013 を足す** (`docs/qa/os-notify.toml` 末尾)

```toml
[[item]]
id = "OSNOTIFY-013"
title = "OSC 7501 msg= is the notification text (#129, spec v0.5.21 D7): a blocked / done / error event's msg= (base64) becomes the body and its title= the title, a working event's msg= is ignored, a 7501 text wins over an OSC 9 text of the same frame, Hide Message shows only the kind's fallback; a kind change inside one wait flashes the taskbar and, without a new text, drops the old wait text so the next notification says the kind"
introduced = "v0.5.25"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-gui[lib]::session::tests::osc_7501_msg_becomes_the_notification_text",
  "noriba-gui[lib]::session::tests::osc_7501_working_msg_is_not_a_notification_text",
  "noriba-gui[lib]::session::tests::osc_7501_msg_wins_over_osc_9_in_the_same_frame",
  "noriba-gui[test:attention_navigation]::a_kind_change_without_a_new_text_drops_the_old_wait_text_and_flashes",
  "noriba-gui[test:attention_navigation]::osc_7501_msg_is_hidden_by_hide_body",
]
```

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: 両 OS の型検査** — `cargo check-win && cargo check-mac`

- [ ] **Step 7: Commit**

```bash
git add crates/noriba-gui/src/session.rs crates/noriba-gui/src/app/attention.rs crates/noriba-gui/tests/attention_navigation.rs docs/qa/os-notify.toml
git commit -m "feat(attention): feed the OSC 7501 msg text to notifications and treat a kind change as a new cue (#129)"
```

---

### Task 6: 見る側 — watcher、`RemoteTerminal.wait_kind`、同 epoch の更新、ヘッダ

**Files:**
- Modify: `crates/noriba-gui/src/messaging/mirror_watch.rs` (`InboxEvent::Terminals` :86、read loop :432-440)
- Modify: `crates/noriba-gui/src/state/remote.rs:41-66` (`RemoteTerminal`)、:215 (test ctor)
- Modify: `crates/noriba-gui/src/app/remote.rs` (`apply_event` :229、`apply_terminals` :262-385)
- Modify: `crates/noriba-gui/src/messaging/header.rs:52-75` (`remote_status_label`)、:89 (test ctor)
- Modify: `RemoteTerminal` のほかの構築箇所: `crates/noriba-gui/src/app/lifecycle/test_support.rs:911`、`crates/noriba-gui/src/widget_tree/build_sidebar_tests.rs:303`、`crates/noriba-gui/src/widget_tree/elsewhere.rs:255`
- Modify: `InboxEvent::Terminals { .. }` を組み立てているほかのテスト (`grep -rn "InboxEvent::Terminals {" crates/noriba-gui/src/app/tests/` で出る `remote_tree.rs` / `remote_select.rs` / `remote_input*.rs` など) に `kinds: Vec::new()` を足す
- Test: `crates/noriba-gui/tests/messaging_watch.rs` (`FakePublisher`)、`crates/noriba-gui/src/app/tests/remote_sync.rs`、`crates/noriba-gui/src/messaging/header.rs` tests
- Modify: `docs/qa/messaging.toml` (MSG-026、MSG-027)

**Interfaces:**
- Consumes: Task 1 の `WireWaitKind` / `WaitKinds` / `MirrorFrame::TerminalsV2`、Task 4 の planner (kind 変化で再通知)
- Produces:
  - `InboxEvent::Terminals { peer: PeerKey, all: Vec<TerminalState>, kinds: WaitKinds }`; watcher は `MirrorFrame::Terminals { all }` を `kinds: Vec::new()` で、`MirrorFrame::TerminalsV2 { all, kinds }` を同じ経路 (truncate、`known`、`current`) で積む。「peer ごとに最新の未 drain 一覧だけ残す」は `kinds` ごと置き換える。
  - `RemoteTerminal.wait_kind: Option<WaitKind>`、`RemoteTerminal.wait_text: Option<String>` (最後に `remote_texts` へ流した文章)
  - `pub fn wait_kind_from_wire(kind: WireWaitKind) -> WaitKind` (`state/remote.rs`、自由関数)
  - `App::apply_terminals(&mut self, pid, peer, all, kinds: WaitKinds, now)`: spec §4.3 の表のとおり。`kinds` は `all` の id ごとに引く (`all` に無い id は無視)。
    - 新しい epoch: `wait_kind = kinds の値`、attention `kind: wait_kind.unwrap_or(Permission)`、`wait_text = w.text`、text があれば `remote_texts` に push。
    - 同じ epoch で kind か text が違う: `wait_kind` 更新、attention の `kind` だけ差し替え (`since` / `source` 不変)、text が違えば `wait_text` 更新 + `remote_texts` に push。
    - 同じ epoch で同じ kind と text: 何もしない。
    - `None`: `wait_kind` / `wait_text` も消す。
  - `remote_status_label`: `main_terminal_status_label(&SessionStatus::Idle, remote.waiting_since, remote.wait_kind, now)`。

- [ ] **Step 1: 失敗するテストを書く**

`tests/messaging_watch.rs` (`FakePublisher::start("0.5.25")`、`fake.send(..)`、`watch(&fake)`、`state(id)`):
```rust
#[test]
fn terminals_v2_reaches_the_inbox_with_its_kinds() {
    let fake = FakePublisher::start("0.5.25");
    let (_b, inbox) = watch(&fake);
    let id = [3; 16];
    fake.send(MirrorFrame::TerminalsV2 { all: vec![state(id)], kinds: vec![(id, WireWaitKind::Auth)] });
    wait_until("TerminalsV2 in the inbox", Duration::from_secs(3), || {
        with_inbox(&inbox, |i| i.events.iter().any(|e| matches!(e, InboxEvent::Terminals { kinds, .. } if kinds == &vec![(id, WireWaitKind::Auth)])))
    });
}

#[test]
fn a_plain_terminals_frame_has_no_kinds() {
    // fake.send(MirrorFrame::Terminals { all: vec![state(id)] }) -> InboxEvent::Terminals { all: 1 item, kinds: empty }.
}
```

`app/tests/remote_sync.rs` (`terminals(..)` は `kinds: Vec::new()` を積むようにし、`terminals_with_kinds(inbox, p, all, kinds)` を足す。`posts(app)` は本文の列):
```rust
#[test]
fn a_wait_with_a_kind_enters_attention_with_that_kind_and_the_header_says_it() {
    let (mut app, pid, inbox) = fixture();
    app.set_window_active_for_test(false);
    let _ = app.window().test_os_notify_commands();
    let p = peer(1);
    hello(&inbox, &p, "penkichi");
    let wait = Wait { epoch: 1, age_ms: 120_000, text: None };
    terminals_with_kinds(&inbox, &p, vec![state([1; 16], "claude", Some(wait))], vec![([1; 16], WireWaitKind::Done)]);
    app.sync_remote_terminals(Instant::now());
    app.test_run_notification_syncs();
    let rt = app.state().remote.of_project(pid).next().unwrap();
    assert_eq!(rt.wait_kind, Some(WaitKind::Done));
    assert_eq!(app.state().attention.get(&rt.id).and_then(Attention::wait_kind), Some(WaitKind::Done));
    let label = remote_status_label(rt, true, Instant::now());
    assert!(label.text.starts_with("✅ Turn complete — 2m"), "{}", label.text);
    assert_eq!(label.tone, StatusTone::Success);
    assert_eq!(posts(&app), vec!["Turn complete".to_string()]);
}

#[test]
fn a_kind_change_in_the_same_epoch_replaces_the_kind_keeps_since_and_posts_again() {
    // epoch 1 kind Permission text "Allow Bash?" -> posts ["Allow Bash?"], since = s0
    // epoch 1 kind Done, same text -> attention kind Done, waiting_since == s0, posts += ["Turn complete"]
    //   (the text did not change, so it is not pushed again; the planner falls back to the kind)
    // epoch 1 kind Done again x3 -> no more posts
}

#[test]
fn a_text_change_in_the_same_epoch_reaches_the_notification_once() {
    // epoch 1 Permission "Allow Bash?" -> post; epoch 1 Permission "Allow Edit?" -> one more post "Allow Edit?"; repeat -> nothing.
}

#[test]
fn the_same_epoch_with_the_same_kind_and_text_posts_once() {
    // like a_wait_enters_attention_once_per_epoch_and_posts_one_notification but with kinds [(id, Question)] on all 10 pushes:
    // posts == ["Allow edit?"] (one), since constant, attention kind Question.
}

#[test]
fn a_wait_without_a_kind_is_a_plain_hand() {
    // kinds empty -> rt.wait_kind None, attention kind Permission, header starts with "✋ Waiting for input".
}

#[test]
fn a_kind_for_an_unlisted_terminal_is_ignored() {
    // kinds [([9; 16], Error)] while all lists [1; 16] only -> rt.wait_kind None, no panic, attention as a plain hand.
}
```

`header.rs` tests:
```rust
#[test]
fn a_remote_header_with_a_kind_uses_its_words_and_tone() {
    let now = Instant::now();
    let mut r = remote(now);
    r.waiting_since = Some(now - Duration::from_secs(150));
    r.wait_kind = Some(WaitKind::Done);
    let label = remote_status_label(&r, true, now);
    assert!(label.text.starts_with("✅ Turn complete — 2m · 🍎 penkichi-2860"), "{}", label.text);
    assert_eq!(label.tone, StatusTone::Success);
}
```

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --lib app::tests::remote_sync 2>&1 | tail -20`
Expected: コンパイルエラー (`wait_kind` フィールド、`InboxEvent::Terminals` の `kinds`)。

- [ ] **Step 3: 実装する** — Interfaces のとおり。`RemoteTerminal` の 6 つの構築箇所に `wait_kind: None, wait_text: None` を足す。`remote.rs` が 1,000 行を超えるなら、`apply_terminals` の待ちの規則を `fn apply_remote_wait(t: &mut RemoteTerminal, attention: &mut HashMap<TerminalId, Attention>, remote_texts: &mut Vec<..>, tid, waiting: Option<Wait>, kind: Option<WaitKind>, now)` として `app/remote_wait.rs` に出してよい。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --lib app::tests::remote && cargo test -p noriba-gui --lib messaging::header && cargo test -p noriba-gui --test messaging_watch && cargo test -p noriba-gui --lib widget_tree && cargo test -p noriba-gui --lib state::remote`
Expected: 全 PASS (既存の `a_wait_enters_attention_once_per_epoch_and_posts_one_notification` と `a_waiting_remote_header_leads_with_the_wait` は kind 無しのまま PASS)。

- [ ] **Step 5: QA 行を更新する** — MSG-026 の tests に watcher の 2 本を足し、title に「; TerminalsV2 fills the inbox event's kinds and a plain Terminals leaves them empty」。MSG-027 の title の「a remote wait enters attention once per epoch (one notification) and its end leaves attention」を「a remote wait enters attention once per epoch with the kind TerminalsV2 names (a plain hand without one, an unlisted id's kind is ignored), a kind change inside the epoch replaces the kind and posts again while since stays put, a text change inside the epoch reaches the notification once, the same epoch with the same kind and text posts once, the header says the kind's words and tone, and its end leaves attention」に直し、tests に remote_sync の 6 本と header の 1 本を足す。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: 両 OS の型検査** — `cargo check-win && cargo check-mac`

- [ ] **Step 7: Commit**

```bash
git add crates/noriba-gui/src/messaging/mirror_watch.rs crates/noriba-gui/src/state/remote.rs crates/noriba-gui/src/app/remote.rs crates/noriba-gui/src/messaging/header.rs crates/noriba-gui/src/app/lifecycle/test_support.rs crates/noriba-gui/src/widget_tree/build_sidebar_tests.rs crates/noriba-gui/src/widget_tree/elsewhere.rs crates/noriba-gui/tests/messaging_watch.rs crates/noriba-gui/src/app/tests/remote_sync.rs docs/qa/messaging.toml
git commit -m "feat(remote): show the publisher's wait kind on remote terminals and follow its changes (#129)"
```

(`app/remote_wait.rs` を切り出した場合はそれも `git add`。)

---

### Task 7: end to end (1 プロセス) — ✅ がリモートに届き、通知が `msg=` を言う

**Files:**
- Modify: `crates/noriba-gui/tests/remote_view_e2e.rs` (`Publisher::publish_state` :80、新しいテスト)
- Modify: `docs/qa/messaging.toml` (MSG-030)

**Interfaces:**
- Consumes: Task 2 の `publish_terminals(all, kinds)`、Task 6 の見る側
- Produces: `Publisher::publish_wait(&self, waiting: Option<Wait>, kind: Option<WireWaitKind>)` (`publish_state` はこれを `kind: None` で呼ぶ)

- [ ] **Step 1: 失敗するテストを書く** (既存 `a_remote_wait_raises_a_local_notification_and_leave_removes_the_row` の形で。見る側 B の自分の `Hello.app_version` は `CARGO_PKG_VERSION` = 0.5.25 なので発行側 A は `TerminalsV2` を書く = 版の門も通る)

```rust
#[test]
fn a_remote_done_shows_the_badge_and_a_notification_with_the_agents_text() {
    let mut a = Publisher::new("General");
    let (mut b, pid) = viewer(&a);
    b.set_window_active_for_test(false);
    frames_until(&mut b, "the remote row", APPEAR_WITHIN, |b| remote_ids(b, pid).len() == 1);
    let rid = remote_ids(&b, pid)[0];
    let _ = posts(&b);

    let wait = Wait { epoch: 1, age_ms: 0, text: Some("Allow Bash?".into()) };
    a.publish_wait(Some(wait.clone()), Some(WireWaitKind::Permission));
    // ... collect posts until one arrives (as the existing test does): body contains "Allow Bash?"
    assert_eq!(b.state().attention.get(&rid).and_then(Attention::wait_kind), Some(WaitKind::Permission));

    a.publish_wait(Some(Wait { text: Some("Edited main.rs".into()), ..wait.clone() }), Some(WireWaitKind::Done));
    // ... collect posts until a second arrives: body contains "Edited main.rs"
    assert_eq!(b.state().attention.get(&rid).and_then(Attention::wait_kind), Some(WaitKind::Done));
    let rt = b.state().remote.get(rid).unwrap();
    assert!(remote_status_label(rt, true, Instant::now()).text.starts_with("✅ Turn complete"));
    assert_eq!(seen.len(), 2, "{seen:?}");
}
```

- [ ] **Step 2: 失敗を確認する**

Run: `cargo test -p noriba-gui --test remote_view_e2e a_remote_done 2>&1 | tail -20`
Expected: コンパイルエラー (`publish_wait` 未定義)。

- [ ] **Step 3: 実装する** — `Publisher::publish_wait` を足し、`publish_state` をその上に置く。

- [ ] **Step 4: テストを通す**

Run: `cargo test -p noriba-gui --test remote_view_e2e`
Expected: 全 PASS。

- [ ] **Step 5: QA 行 MSG-030 を更新する** — title に「; a wait the publisher marks Done shows ✅ on the viewer's row and header and raises a second notification with the agent's text」を足し、tests に `noriba-gui[test:remote_view_e2e]::a_remote_done_shows_the_badge_and_a_notification_with_the_agents_text` を足す。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 6: Commit**

```bash
git add crates/noriba-gui/tests/remote_view_e2e.rs docs/qa/messaging.toml
git commit -m "test(remote): prove a remote Done reaches the viewer's badge, header and notification end to end (#129)"
```

---

### Task 8: 文書 — invariants、README、history、CLAUDE.md、手動 QA 行

**Files:**
- Modify: `.agents/rules/invariants.md` §11 (OS Notifications) と §13 (Terminal Messaging / Remote Terminal View)
- Modify: `README.md:15, 255-263`、`README.ja.md:11, 170-173`、`CLAUDE.md:7`
- Modify: `docs/history.md` (末尾に v0.5.25 の節)
- Modify: `docs/qa/attention.toml` (ATTN-012 の `expect`)、`docs/qa/messaging.toml` (MSG-031 の steps / expect)

- [ ] **Step 1: `invariants.md` を更新する**

§11 OS Notifications に 1 項目: 「**Wait Kind in the Planner (v0.5.25)**: a new wait is keyed by `(since, kind)`, so a kind change inside one wait posts again; the body falls back to the kind's words (`fallback_body`) and Hide Message shows only that fallback; OSC 7501 `msg=` enters as the session's `NotificationText` (Blocked / Done / Error only) and beats an OSC 9 text of the same frame; a kind change without a new text drops `last_wait_text`.」

§13 Terminal Messaging / Remote Terminal View に 2 項目: 「**Wait Kinds on the Wire (v0.5.25)**: `MirrorFrame::TerminalsV2` (last variant) carries the OSC 7501 kinds of the listed waits (`--no-screen` included, legacy waits absent); the publisher writes it only to a subscriber whose `Hello.app_version` passes `supports_wait_kind` (>= 0.5.25) and `Terminals` to every other, so an old viewer never sees an unknown variant; `Terminals` and `Wait` bytes stay as v0.5.16; `Wait.text` is the latest `last_wait_text`, not a snapshot.」と「**Viewer Wait Updates**: a remote wait is keyed by its epoch (`since` is computed once per epoch); inside one epoch a kind or text change updates `RemoteTerminal.wait_kind` / `wait_text` and the attention kind in place (never `since`), a text change is pushed to the planner once, a kind without a listed id is ignored, and an old publisher's wait is a plain hand (`wait_kind: None`).」

- [ ] **Step 2: README を更新する** — `README.md:15` / `README.ja.md:11` / `CLAUDE.md:7` の版を v0.5.25 にし、1 文で「remote viewers see the OSC 7501 wait kinds and notifications name what the agent waits for (#129)」(ja: 「リモートから見ている端末にも OSC 7501 の待ち種別が出て、通知が何を待っているかを言う (#129)」) を足す。OS 通知の節: Hide Message の説明を「shows only the kind of wait (`Waiting for input`, `Question`, `Sign-in required`, `Turn complete`, `Error`) instead of the agent's text」に、「To get the agent's message text ...」の段落の先頭に「An agent that speaks OSC 7501 (Claude Code 2.x) sends its text as `msg=` and needs no notification setting.」を足す (ja も同じ趣旨)。

- [ ] **Step 3: 手動 QA 行を更新する** — ATTN-012 の `expect` に「; a second noriba watching that terminal from another machine shows the same badges and its notifications carry the msg= text」。MSG-031 の steps に「4. Make Claude Code on the other machine ask for a permission, then let it finish」、expect に「the viewer's row and header show ✋ then ✅ with `Turn complete` / the agent's text in the notification」。

Run: `cargo xtask qa lint` → Expected: OK。

- [ ] **Step 4: `docs/history.md` に v0.5.25 の節を書く** — 見出し `## v0.5.25 remote wait kinds and OSC 7501 msg= notifications (issue #129) (2026-10-27)`。内容: 背景 (リモートが ✋ 一律、`msg=` 未配線は v0.5.21 D7 の取りこぼし)、方式 (`TerminalsV2` + 版の門、同 epoch の更新、planner の `(since, kind)`、`msg=` の配線、D10 / D13)、QA 行 (MSG-025 / 026 / 027 / 030 / 038、OSNOTIFY-002 / 003 / 013、ATTN-012 / MSG-031)。Gate 1 / Gate 2 の行は実施後に足す。v0.5.21 の節は書き換えない。

- [ ] **Step 5: 全体チェック**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo check-win && cargo check-mac && cargo xtask qa lint`
Expected: すべて OK。

- [ ] **Step 6: Commit**

```bash
git add .agents/rules/invariants.md README.md README.ja.md CLAUDE.md docs/history.md docs/qa/attention.toml docs/qa/messaging.toml
git commit -m "docs: record the remote wait kinds, the msg= notifications and their invariants for v0.5.25 (#129)"
```

---

### 完了後 (plan の外、process.md どおり)

- Gate 1: Windows で `cargo xtask qa run --record v0.5.25` (clean tree、`df` で空き確認)、macOS は `noriba-cli msg` で依頼。
- Gate 2: whole-branch review → `docs/superpowers/reviews/`。
- history に Gate 1 / Gate 2 を追記、`qa merge v0.5.25` / `qa status v0.5.25`。
- push / PR / tag は洋一郎さんの指示待ち。Issue #47 の対象リリースを v0.5.26 に (Issue コメントは洋一郎さんの指示で)。
