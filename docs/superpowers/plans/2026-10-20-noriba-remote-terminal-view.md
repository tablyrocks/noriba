# リモート端末の表示 (Issue #87) 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 別マシンの noriba で `msg join` した端末を、手元の noriba のサイドバー / PreviewCarousel / メイン領域にローカル端末と同じ列で読み取り専用に映し、その入力待ちをバッジと OS 通知 (相手の通知文つき) で知らせる。

**Architecture:** 既存の messaging (passcode → `MasterKey`、mDNS、TCP) の上に、見る側が繋ぐ**長生きするミラー接続** (別ラベルのハンドシェイク、方向別鍵 + カウンタ nonce、postcard の行差分) を足す。発見は host ごとの**常時 browse → `PeerTable`** に一本化し、`msg list` / `send` もそこから答える。見る側は `AppState.remote` (`RemoteHub`、Session を持たない) に端末を置き、widget tree を組むときにローカル端末と合流させ、`GridPainter::paint` に行データをそのまま渡して描く。

**Tech Stack:** Rust 1.98.1 (edition 2024)、mdns-sd 0.21.5、hkdf 0.12 / chacha20poly1305 0.10 (既存)、postcard 1 (新規、`noriba-messaging` のみ)、taffy widget tree、`GridPainter` / `ScaledTerminalRenderer`。

**Spec:** `docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md` (以下「spec」。D = 決定事項、R = リスク)。

## Global Constraints

- `noriba-terminal` / `noriba-messaging` / `noriba-config` / `noriba-viewer` に `windows-rs` を足さない。`noriba-messaging` は `noriba-terminal` に依存してよい (下向き)。`noriba-terminal` に serde を足さない (spec §2.1)。
- 新しいファイルは 1,000 行未満。`app/render.rs` (992 行) と `messaging/host.rs` (797 行) には**新しい関数本体を足さない** (accept の分岐と数行の呼び出しだけ)。新しい経路は新しいファイルへ (spec R15)。
- 各タスクの終わりに `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check-mac`、`cargo check-win` が clean。Windows 専用コードは `#[cfg(target_os = "windows")]`、`#[allow(dead_code)]` で黙らせない。
- テストの seam は `#[doc(hidden)]` で、テストが有効にしない限り inert。`App::new_test_app()` は mDNS off (`DiscoveryService::disabled()`)。実 mDNS daemon を使うテストは `tests/discovery.rs` / `tests/messaging_loopback.rs` の既存ファイルに限る。
- ミラーの定数 (spec D13〜D16、§2.1): `MAX_MIRROR_PEERS = 8`、`MAX_MIRROR_FRAME = 4 * 1024 * 1024`、`MIRROR_HEARTBEAT = 5 s`、`MIRROR_STALE = 15 s`、`MIRROR_MIN_INTERVAL = 100 ms`、`MIRROR_VERSION: u16 = 1`、ラベル `"MIRROR-CLIENT"` / `"MIRROR-SERVER"`、HKDF info `"noriba-mirror-c2s"` / `"noriba-mirror-s2c"`、バックオフ 5 → 10 → 20 → 60 秒 (相手が古ければ 60 秒固定)。
- 見る側で変わる文言: ヘッダ `{icon} {host} · {name} · 読み取り専用 · 最終更新 {N} 秒前`、`msg status` の `Screen: shared | off` と `Viewers: N`、バッジ 🍎 / 🪟 / 🐧 / 🔌。
- `WIRE_VERSION` (1) と `PROTOCOL_VERSION` (1) は上げない: 追加は `#[serde(default)]` で。
- コミットメッセージは英語 1 行。`skills/noriba-messaging/SKILL.md` を変えたら同じコミットで `~/.dotfiles/claude/skills/noriba-messaging/SKILL.md` に `cp` (diff で一致確認)。

## Review Focus

1. **同じ相手が 2 つのアドレスで見つかる** (loopback と LAN、mdns-sd はインターフェースごとに `ServiceResolved` を返す): 行は 1 つ、接続も 1 本でなければならない → Task 9 `two_records_of_one_peer_make_one_connection`。
2. **相手が表示中にグリッドを変える** (A のウィンドウを縮める): `full` フレームが来て B の行数・桁数が入れ替わり、古い行が残らない → Task 7 `apply_diff_replaces_everything_when_the_size_changes` と Task 11 `a_full_screen_with_new_dimensions_replaces_the_rows`。
3. **相手の noriba が再起動する** (同じ端末 UUID、新しい instance): 古い行は Stale → Gone、新しい行が 1 つ、重複なし → Task 11 `a_restarted_peer_replaces_its_rows_without_duplicates`。
4. **状態より先に画面が届く** (`Screen` が `Terminals` より前、または `Gone` の後): 捨てて落ちない → Task 11 `a_screen_for_an_unknown_terminal_is_ignored`。
5. **見る側で passcode が変わる / 消える**: その project のリモート行と attention と通知が全部消える → Task 11 `rebuilding_or_dropping_the_host_forgets_its_remote_terminals`。

---

## Phase 1: 発見と host の寿命

### Task 1: `PeerTable` と止めない browse (`noriba-messaging`)

**Files:**
- Create: `crates/noriba-messaging/src/peers.rs`
- Modify: `crates/noriba-messaging/src/discovery.rs:177-296` (`browse_peers` / `browse_peers_until` を削除、`peer_from_resolved` を抽出、`browse_peers_continuous` を追加), `crates/noriba-messaging/src/lib.rs` (`pub mod peers; pub use peers::*;`)
- Test: `crates/noriba-messaging/src/peers.rs` (unit), `crates/noriba-messaging/tests/discovery.rs:67-180` (3 テストを書き直す)

**Interfaces:**
- Produces:
  ```rust
  // peers.rs
  pub struct PeerTable { /* Mutex<BTreeMap<String /* fullname */, DiscoveredPeer>> + Condvar */ }
  pub enum PeerEvent { Resolved(DiscoveredPeer), Removed { fullname: String } }
  impl PeerTable {
      pub fn new() -> Arc<Self>;
      pub fn apply(&self, event: PeerEvent);            // Resolved: 同じ fullname はアドレスを合併 (v0.5.6)、Removed: 削除。どちらも notify_all
      pub fn snapshot(&self) -> Vec<DiscoveredPeer>;    // fullname 順
      pub fn wait_for_change(&self, timeout: Duration) -> bool; // 変化で true、タイムアウトで false
      pub fn generation(&self) -> u64;                  // apply ごとに +1
  }
  // discovery.rs
  pub(crate) fn peer_from_resolved(info: &mdns_sd::ServiceInfo, project_hash: &str) -> Option<DiscoveredPeer>; // 今の browse_peers_until の変換 (TXT project 不一致は None、txt_value を通す)
  pub struct BrowseHandle { /* stop: Arc<AtomicBool>, thread: Option<JoinHandle<()>> */ }
  impl BrowseHandle { pub fn stop(&mut self); }        // フラグを立てて join。daemon.stop_browse は呼ばない
  impl DiscoveryService {
      pub fn browse_peers_continuous(&self, project_hash: &str, table: Arc<PeerTable>) -> Result<BrowseHandle, Box<dyn std::error::Error>>;
      // disabled なら何もしないハンドル。スレッド名 "noriba-mdns-browse"。recv_timeout(150 ms) ループ、ServiceResolved → apply(Resolved)、ServiceRemoved → apply(Removed)、Disconnected か stop で終了
  }
  ```

- [ ] **Step 1: `peers.rs` の unit テストを書く**

```rust
#[test] fn resolved_twice_merges_addresses_under_one_fullname()   // 同じ fullname、addresses [10.0.0.5] と [127.0.0.1] → snapshot().len()==1、addresses に両方
#[test] fn removed_drops_the_record_and_bumps_the_generation()    // apply(Removed) → snapshot 空、generation +1
#[test] fn wait_for_change_returns_true_on_apply_and_false_on_timeout() // 別スレッドで 50 ms 後に apply → true; 何もしないと 100 ms で false
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-messaging peers` → コンパイルエラー (`PeerTable` 未定義)
- [ ] **Step 3: `peers.rs` を実装し、`discovery.rs` から `peer_from_resolved` を抽出して `browse_peers_continuous` を実装、`browse_peers` / `browse_peers_until` を削除する**
- [ ] **Step 4: `tests/discovery.rs` の 3 テストを書き直す** (同じ性質を table で証明する):
  - `register_then_browse_finds_the_terminal_and_goodbye_removes_it` → 別 daemon の `browse_peers_continuous` + `wait_for_change` を最大 5 s ループして `snapshot()` に terminal_id が出る、`unregister` 後に消える
  - `a_terminal_of_another_project_is_not_browsed` → 他 project の hash の table は 2 s 待っても空
  - `a_terminal_registered_by_another_daemon_is_browsed` → MSG-019 の形 (join から 4 s 待ってから daemon を作る) を保つ
- [ ] **Step 5: 通す** — `cargo test -p noriba-messaging` → 全 PASS (`browse_peers_until` を参照する `noriba-gui` は Task 2 まで壊れるので、このタスクでは `-p noriba-messaging` だけ。clippy は Task 2 の後にまとめて確認する)
- [ ] **Step 6: Commit** — `feat(messaging): PeerTable fed by a continuous mDNS browse (#87)`

### Task 2: `msg list` / `msg send` を `PeerTable` から答える

**Files:**
- Modify: `crates/noriba-gui/src/messaging/host.rs:105-216` (`NetContext` に `peers: Arc<PeerTable>`、`run(List)`、`send`), `:458-575` (`MessagingHost` に `peers`, `browse: Option<BrowseHandle>`; `new_with_discovery` で `browse_peers_continuous` を起動), `:674-709` (`Drop` で `browse.stop()` を `shutdown` の後に)
- Test: `crates/noriba-gui/tests/messaging_host.rs`, `crates/noriba-gui/tests/messaging_loopback.rs`, `docs/qa/messaging.toml` (MSG-016 / 018 / 019 / 020 の `tests`)

**Interfaces:**
- Consumes: Task 1 の `PeerTable` / `browse_peers_continuous`。
- Produces: `MessagingHost::peers(&self) -> Arc<PeerTable>` (Task 9 の watcher が読む)。`LIST_DISCOVERY_WAIT` (500 ms) は「表が空のときだけ待つ上限」に意味が変わる。`send` は `discovery_wait(wait_secs)` を期限に、`snapshot()` → `select_targets` → `send_can_stop` (アドレスのある対象) が真になるまで `wait_for_change(remaining)` を回す。`browse_peers_until` の `stop` closure と `daemon.stop_browse` 呼び出しは消える。

- [ ] **Step 1: `tests/messaging_host.rs` にテストを足す** (`host()` は `DiscoveryService::disabled()` なので表に手で入れる):

```rust
#[test] fn list_answers_from_the_peer_table_without_waiting()       // peers().apply(Resolved(peer)) → NetJob::List 実行 50 ms 未満、表に role / id
#[test] fn an_empty_table_makes_list_wait_at_most_the_list_wait()    // 表が空 → 450〜700 ms で空の表を返す
#[test] fn send_waits_for_the_table_to_fill_then_delivers()          // 300 ms 後に別スレッドが apply(Resolved(受信側 host の peer)) → delivered 1
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-gui --test messaging_host list_answers` → `peers` 未定義でコンパイルエラー
- [ ] **Step 3: `host.rs` を実装する** (`run(List)`: `snapshot()` が空なら `wait_for_change(LIST_DISCOVERY_WAIT)` を 1 回; `send`: ループ)
- [ ] **Step 4: `tests/messaging_loopback.rs` を直す**: `a_send_to_a_peer_on_another_host_never_stops_browsing_before_it_has_an_ipv4_address` (:270) は生の `browse_peers_until` を使っているので、`browse_peers_continuous` + `PeerTable` で「最初の `Resolved` にアドレスが無くても `send_can_stop` が偽のまま、合併後に真」を証明する形に書き直す。他 3 テストは `submit` 経由なので変更なしで通ることを確認する。
- [ ] **Step 5: `docs/qa/messaging.toml` を直す**: MSG-019 の `noriba-messaging[test:discovery]::a_terminal_registered_by_another_daemon_is_browsed` はそのまま、MSG-020 の loopback テスト名が変われば追従。新規 `MSG-022` (auto、title: "msg list / send answer from the host's continuous PeerTable: list without a wait when the table has peers, at most LIST_DISCOVERY_WAIT when empty; send waits for the table to fill within discovery_wait")、tests = Step 1 の 3 本。`cargo xtask qa lint`。
- [ ] **Step 6: 通す** — `cargo test -p noriba-gui --test messaging_host --test messaging_loopback`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check-mac`、`cargo check-win` → clean
- [ ] **Step 7: Commit** — `refactor(messaging): answer msg list / send from the continuous PeerTable (#87)`

### Task 3: host を起動時に、UI スレッドの外で作る (#74)

**Files:**
- Create: `crates/noriba-gui/src/messaging/startup.rs`
- Modify: `crates/noriba-gui/src/app/messaging.rs:268-350` (`ensure_messaging_host`, `sync_messaging_hosts`), `crates/noriba-gui/src/app/mod.rs:111-119` (フィールド追加), `crates/noriba-gui/src/app/lifecycle/test_support.rs:100,143` (`messaging_sync_start = true`), `crates/noriba-gui/src/bin/noriba-cli.rs:597-603` (STARTING の再試行), `crates/noriba-gui/src/messaging/mod.rs`
- Test: `crates/noriba-gui/src/app/tests/messaging_hosts.rs`, `crates/noriba-gui/tests/noriba_cli.rs`

**Interfaces:**
- Produces:
  ```rust
  // startup.rs
  pub(crate) const STARTING: &str = "messaging is starting, retry";
  pub(crate) struct HostBuilder { rx: Receiver<Result<MessagingHost, String>>, pub name: String, pub passcode: String }
  pub(crate) fn spawn_host_builder(name: String, passcode: String, wake: WakeFn, mdns: bool) -> HostBuilder; // スレッド "noriba-messaging-start": MasterKey::derive + DiscoveryService::new() + MessagingHost::new_with_discovery
  impl HostBuilder { pub fn try_take(&self) -> Option<Result<MessagingHost, String>>; }
  // App
  messaging_starting: HashMap<ProjectId, HostBuilder>,
  #[doc(hidden)] messaging_sync_start: bool,   // true なら今までどおり同期で作る (テスト用、new_test_app で true)
  ```
- `ensure_messaging_host(pid)`: host があり名前・passcode が同じなら `Ok`; 無ければ builder を起動して `Err(STARTING)` (`messaging_sync_start` なら同期で作って `Ok`); builder 中なら `Err(STARTING)`。
- `sync_messaging_hosts` (Phase A): (a) passcode が空でない**すべての** project について `ensure_messaging_host(pid)` を呼ぶ (今は既存 host だけ)、(b) `messaging_starting` の各 builder を `try_take` し、`Ok(host)` なら古い host の joins を新 host に `join` し直してから差し替え、`Err` は `tracing::warn!` して捨てる (次フレームで再試行はしない: 次に passcode が変わるまで `messaging_failed: HashMap<ProjectId, String>` に理由を持ち、`ensure_messaging_host` はその理由を返す)。
- noriba-cli: 応答が `ok == false` で `error == STARTING` なら 100 ms 待って送り直す、合計 5 s まで (`a_busy_pipe_is_retried_until_it_is_free` と同じ構え)。

- [ ] **Step 1: テストを書く** (`app/tests/messaging_hosts.rs`、`fixture()` は同期モード):

```rust
#[test] fn a_project_with_a_passcode_gets_its_host_in_phase_a_without_any_msg_request() // passcode を設定 → app.sync_messaging_hosts() → messaging_hosts().contains_key(pid)
#[test] fn an_async_start_answers_starting_then_ok()   // app.test_set_messaging_async_start(); handle_ipc_request(MsgStatus) → err(STARTING); sync_messaging_hosts を 2 s まで 20 ms ごと → ok
#[test] fn a_rename_during_startup_keeps_the_joins()   // 非同期で起動中に join → 完了後 get_info(tid).is_some()
```
`tests/noriba_cli.rs`: `a_starting_host_is_retried_until_it_answers` (in-process IpcServer が 3 回 STARTING を返してから ok → exit 0、1 回の CLI 呼び出し)。

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-gui --lib messaging_hosts::a_project_with_a_passcode` → FAIL (host が無い)
- [ ] **Step 3: `startup.rs`、`ensure_messaging_host` / `sync_messaging_hosts`、CLI の再試行を実装する**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib messaging_hosts`、`cargo test -p noriba-gui --test noriba_cli`、clippy / check-mac / check-win clean。既存 `clearing_the_passcode_drops_the_host_in_phase_a` / `renaming_the_project_rebuilds_the_host_and_keeps_the_join` が同期モードで通る。
- [ ] **Step 5: `docs/qa/messaging.toml` に `MSG-023` (auto: "A project with a passcode gets its messaging host at boot, built off the UI thread; a noriba-cli request during startup is answered 'messaging is starting, retry' and the CLI retries") を足し、`qa lint`。
- [ ] **Step 6: Commit** — `feat(messaging): start project hosts at boot off the UI thread (#87, closes #74)`

## Phase 2: ミラーのプロトコル (純粋な Rust)

### Task 4: ハンドシェイクの種類

**Files:**
- Modify: `crates/noriba-messaging/src/net.rs:71-134`
- Test: `crates/noriba-messaging/src/net.rs` (`mod tests`)

**Interfaces:**
- Produces:
  ```rust
  pub const LABEL_CLIENT: &str = "CLIENT"; pub const LABEL_SERVER: &str = "SERVER";
  pub const LABEL_MIRROR_CLIENT: &str = "MIRROR-CLIENT"; pub const LABEL_MIRROR_SERVER: &str = "MIRROR-SERVER";
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum HandshakeKind { Message, Mirror }
  pub fn server_handshake_any<S: Read + Write>(stream: &mut S, key: &MasterKey) -> Result<([u8; 32], HandshakeKind), Box<dyn Error>>; // 証明を CLIENT → MIRROR-CLIENT の順に照合、合った方のサーバ側ラベルで返す
  pub fn client_handshake_kind<S: Read + Write>(stream: &mut S, key: &MasterKey, kind: HandshakeKind) -> Result<[u8; 32], Box<dyn Error>>;
  // 既存 server_handshake / client_handshake は Message 専用のまま残す (旧 noriba の振る舞いをテストで演じるため)
  ```

- [ ] **Step 1: テストを書く**

```rust
#[test] fn a_mirror_client_is_recognised_by_a_server_that_accepts_any_kind()  // client_handshake_kind(Mirror) ↔ server_handshake_any → Ok((k, Mirror))、両端の鍵が一致
#[test] fn a_message_client_still_yields_the_message_kind()                 // client_handshake ↔ server_handshake_any → Message
#[test] fn an_old_server_rejects_a_mirror_client()                          // client_handshake_kind(Mirror) ↔ server_handshake (旧) → 両方 Err
```

- [ ] **Step 2: 失敗を確認** — `cargo test -p noriba-messaging net::tests` → コンパイルエラー
- [ ] **Step 3: 実装** (`server_handshake` は `server_handshake_any` を呼んで `Mirror` なら Err にする、で重複を避ける)
- [ ] **Step 4: 通す** — `cargo test -p noriba-messaging`
- [ ] **Step 5: Commit** — `feat(messaging): handshake kind (message / mirror) by proof label (#87)`

### Task 5: `Row: PartialEq` と `Terminal::live_rows()` (`noriba-terminal`)

**Files:**
- Modify: `crates/noriba-terminal/src/grid.rs:33` (`#[derive(Debug, Clone, PartialEq)]`), `crates/noriba-terminal/src/terminal/mod.rs:567-580` の近く
- Test: `crates/noriba-terminal/src/terminal/mod.rs` の既存 `mod tests` か `crates/noriba-terminal/tests/`

**Interfaces:**
- Produces: `pub fn live_rows(&self) -> impl Iterator<Item = &Row> + '_` (`live_top()..live_top()+viewport_rows` の行。ユーザーのスクロール位置に依らない)。`Row: PartialEq` (`wrapped` と `cells` の比較)。

- [ ] **Step 1: テスト** — `live_rows_ignore_the_user_scroll_position` (30 行出力して `scroll_by(-5)` した後も `live_rows()` の最終行が最後の出力行; `visible_row(viewport_rows-1)` は違う行) と `rows_compare_by_cells_and_wrap_flag`
- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-terminal`
- [ ] **Step 5: Commit** — `feat(terminal): Row equality and a live_rows accessor for screen mirroring (#87)`

### Task 6: ミラーのフレーム (方向別鍵、カウンタ nonce)

**Files:**
- Create: `crates/noriba-messaging/src/mirror/mod.rs`, `crates/noriba-messaging/src/mirror/frame.rs`
- Modify: `crates/noriba-messaging/src/lib.rs` (`pub mod mirror;`)
- Test: `frame.rs` の `mod tests`

**Interfaces:**
- Produces:
  ```rust
  pub const MAX_MIRROR_FRAME: usize = 4 * 1024 * 1024;
  pub struct DirectionKeys { pub c2s: [u8; 32], pub s2c: [u8; 32] }
  pub fn derive_direction_keys(session_key: &[u8; 32]) -> DirectionKeys; // HKDF-SHA256(salt None, ikm = session_key), info "noriba-mirror-c2s" / "noriba-mirror-s2c"
  pub struct FrameWriter { /* ChaCha20Poly1305, counter: u64 */ }
  impl FrameWriter { pub fn new(key: &[u8; 32]) -> Self; pub fn write<W: Write>(&mut self, w: &mut W, plaintext: &[u8]) -> io::Result<()>; }
  pub struct FrameReader { /* cipher, counter: u64 */ }
  impl FrameReader { pub fn new(key: &[u8; 32]) -> Self; pub fn read<R: Read>(&mut self, r: &mut R) -> io::Result<Vec<u8>>; }
  // wire: [4B len BE][ciphertext]; nonce = [0u8; 4] ++ counter.to_be_bytes(); 復号失敗 → io::ErrorKind::InvalidData、len > MAX_MIRROR_FRAME → InvalidData (確保前に判定)
  ```

- [ ] **Step 1: テスト**

```rust
#[test] fn direction_keys_differ_and_are_deterministic()
#[test] fn a_hundred_frames_round_trip_in_order()
#[test] fn a_replayed_frame_fails_to_decrypt()            // 1 フレームのバイト列を 2 回読ませる → 2 回目 Err(InvalidData)
#[test] fn swapped_frames_fail_to_decrypt()               // 2 フレームを逆順に
#[test] fn a_frame_written_c2s_cannot_be_read_as_s2c()    // 反射
#[test] fn an_oversized_length_is_refused_before_allocating() // len = MAX+1 のヘッダだけ → Err、残りを読まない
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-messaging mirror::frame`
- [ ] **Step 5: Commit** — `feat(messaging): mirror stream framing with per-direction keys and counter nonces (#87)`

### Task 7: ミラーの wire 型、行の変換と差分 (postcard)

**Files:**
- Create: `crates/noriba-messaging/src/mirror/wire.rs`, `crates/noriba-messaging/src/mirror/rows.rs`
- Modify: `crates/noriba-messaging/Cargo.toml` (`postcard = { version = "1", default-features = false, features = ["alloc"] }`, `noriba-terminal = { path = "../noriba-terminal" }`), `mirror/mod.rs`
- Test: `wire.rs` / `rows.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 5 の `Row: PartialEq`。
- Produces (spec §2.1 の型をそのまま。全部 `Serialize + Deserialize + Debug + Clone + PartialEq`):
  ```rust
  pub const MIRROR_VERSION: u16 = 1;
  pub type TerminalUuid = [u8; 16];
  pub enum HostOs { Windows, MacOs, Linux, Other }
  pub enum WireStatus { Unknown, Idle, Running, Finished, Dead }
  pub struct Wait { pub epoch: u64, pub age_ms: u64, pub text: Option<String> }
  pub struct TerminalState { pub id: TerminalUuid, pub name: String, pub role: String, pub cols: u16, pub lines: u16, pub status: WireStatus, pub waiting: Option<Wait>, pub shares_screen: bool }
  pub enum WireColor { Default, Indexed(u8), Rgb(u8, u8, u8) }
  pub struct WireCell { pub text: String, pub fg: WireColor, pub bg: WireColor, pub attrs: u8 } // bit0 bold, bit1 italic, bit2 underline, bit3 reverse
  pub struct WireRow { pub cells: Vec<WireCell>, pub wrapped: bool }
  pub struct WireCursor { pub col: u16, pub row: u16, pub visible: bool, pub style: u8 }   // 0 Block, 1 Underscore, 2 Bar
  pub enum MirrorFrame { Hello { v: u16, instance: [u8; 16], host: String, os: HostOs, app_version: String }, Wants { terminals: Vec<TerminalUuid> }, Terminals { all: Vec<TerminalState> }, Gone { terminal: TerminalUuid }, Screen { terminal: TerminalUuid, generation: u64, cols: u16, lines: u16, full: bool, rows: Vec<(u16, WireRow)>, cursor: WireCursor }, Heartbeat }
  impl MirrorFrame { pub fn encode(&self) -> Vec<u8>; pub fn decode(bytes: &[u8]) -> Result<Self, postcard::Error>; }
  impl TerminalState { pub fn same_except_age(&self, other: &Self) -> bool; }   // Task 10 の変化判定 (age_ms を無視)
  // rows.rs
  pub fn wire_row(row: &Row) -> WireRow;  pub fn row_from_wire(w: &WireRow) -> Row;   // WireCell.text は cell.text (cluster) か ch
  pub fn diff_rows(prev: &[Row], next: &[Row]) -> Vec<(u16, WireRow)>;              // prev と違う行だけ (長さが違えば全部)。空 = 変化なし
  pub fn apply_screen(target: &mut Vec<Row>, cols: u16, lines: u16, full: bool, rows: &[(u16, WireRow)]); // full か寸法変化なら target を lines 行の blank(cols) に作り直してから当てる、範囲外の行番号は無視
  ```

- [ ] **Step 1: テスト**

```rust
#[test] fn every_frame_variant_round_trips_through_postcard()
#[test] fn a_frame_from_a_newer_version_with_an_unknown_variant_is_an_error_not_a_panic() // 手で作った variant index 99 のバイト列
#[test] fn rows_round_trip_with_clusters_wide_glyphs_colours_and_attrs()   // "👨‍👩‍👧" の cluster、全角、Rgb、bold+reverse
#[test] fn diff_rows_lists_only_changed_rows_and_is_empty_when_equal()
#[test] fn apply_diff_replaces_everything_when_the_size_changes()          // Review Focus 2
#[test] fn apply_ignores_rows_beyond_lines()
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装** (`cargo check-mac` / `check-win` で postcard の alloc 構成が両ターゲットで通ることを確認)
- [ ] **Step 4: 通す** — `cargo test -p noriba-messaging`、clippy clean
- [ ] **Step 5: Commit** — `feat(messaging): mirror wire frames, row conversion and row diffs (#87)`

## Phase 3: host のスレッド

### Task 8: 公開側 (`MirrorPublisher`) と `share_screen`

**Files:**
- Create: `crates/noriba-gui/src/messaging/mirror_publish.rs`, `crates/noriba-gui/src/messaging/mirror_test_client.rs` (`#[doc(hidden)]`)
- Modify: `crates/noriba-gui/src/messaging/host.rs:58-67` (`TerminalMessagingInfo.share_screen: bool`), `:597` (`join(.., share_screen: bool)`), `:511-536` (accept 後、`serve_peer` の中でハンドシェイクの種類で分岐; ミラーは `MAX_MIRROR_PEERS` の別カウンタ), `:458-471` (`publishers: Arc<MirrorPublishers>`, `instance: [u8; 16]`), `crates/noriba-gui/src/messaging/mod.rs`, `crates/noriba-gui/src/app/messaging.rs:177-254` (`MsgJoin` が `share_screen` を渡す。IPC の変更は Task 16。ここでは `true`)
- Test: `crates/noriba-gui/tests/messaging_host.rs`

**Interfaces:**
- Consumes: Task 4 `server_handshake_any`、Task 6 `FrameReader/Writer`、Task 7 の型。
- Produces:
  ```rust
  // mirror_publish.rs
  pub const MAX_MIRROR_PEERS: usize = 8; pub const MIRROR_HEARTBEAT: Duration = 5 s; pub const MIRROR_STALE: Duration = 15 s;
  pub struct ScreenSnapshot { pub id: TerminalUuid, pub generation: u64, pub cols: u16, pub lines: u16, pub rows: Vec<Row>, pub cursor: WireCursor }
  pub(crate) struct MirrorPublishers { /* Mutex<Vec<Subscriber>>; Subscriber { instance, tx: SyncSender<PublishCmd>, wants: Arc<Mutex<HashSet<TerminalUuid>>> } */ }
  pub(crate) enum PublishCmd { Terminals(Vec<TerminalState>), Gone(TerminalUuid), Screen(Arc<ScreenSnapshot>), Close }
  pub(crate) fn serve_subscriber(stream: TcpStream, session_key: [u8; 32], publishers: Arc<MirrorPublishers>, hello: MirrorFrame /* 自分の Hello */, shutdown: Arc<AtomicBool>, slot: MirrorSlot);
  // reader thread "noriba-mirror-pub-rx": Hello (別 instance でなければ閉じる、同じ instance の既存購読者は Close) → Wants / Heartbeat を読む、MIRROR_STALE 無音で閉じる
  // writer thread "noriba-mirror-pub-tx": rx.recv_timeout(MIRROR_HEARTBEAT) → Heartbeat / PublishCmd をエンコードして書く。Screen は購読者の wants にある端末だけ、last_sent: HashMap<TerminalUuid, Vec<Row>> と diff_rows で差分 (初回・寸法変化は full)
  // MessagingHost
  pub fn instance(&self) -> [u8; 16];
  pub fn viewers(&self) -> usize;
  pub fn mirror_wants(&self) -> HashSet<TerminalUuid>;          // 購読者全員の和
  pub fn publish_terminals(&self, all: Vec<TerminalState>);
  pub fn publish_gone(&self, id: TerminalUuid);
  pub fn publish_screen(&self, snapshot: Arc<ScreenSnapshot>);
  // mirror_test_client.rs (#[doc(hidden)])
  pub struct TestMirrorClient { /* stream, reader, writer, received: Vec<MirrorFrame> */ }
  impl TestMirrorClient { pub fn connect(port: u16, key: &MasterKey, instance: [u8; 16]) -> Self; pub fn send(&mut self, f: &MirrorFrame); pub fn recv_timeout(&mut self, d: Duration) -> Option<MirrorFrame>; pub fn wait_for(&mut self, d: Duration, pred: impl Fn(&MirrorFrame) -> bool) -> Option<MirrorFrame>; }
  ```

- [ ] **Step 1: テスト** (`tests/messaging_host.rs`):

```rust
#[test] fn a_mirror_client_gets_hello_then_terminals_and_counts_as_a_viewer()  // join 1 端末 → connect → Hello(v=1, instance=host.instance()) → Terminals に 1 件、host.viewers()==1
#[test] fn a_screen_is_sent_only_for_wanted_terminals_and_first_as_full()      // Wants{[]} で publish_screen → 1 s 何も来ない; Wants{[id]} → Screen{full:true}; 1 行変えて publish → Screen{full:false, rows.len()==1}
#[test] fn a_second_connection_from_the_same_instance_replaces_the_first()     // viewers() は 1 のまま、最初の client の次の recv が None
#[test] fn the_ninth_mirror_peer_is_refused_and_message_peers_are_unaffected() // 8 本接続後の 9 本目は閉じられる; その間に send_message は届く
#[test] fn a_silent_subscriber_is_dropped_after_mirror_stale()                 // Heartbeat を送らない client → 15〜17 s で viewers()==0 (このテストは #[ignore] を付けず 20 s 以内)
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装** (`serve_peer` は `server_handshake_any` の結果で分岐するだけ。`InflightSlot` と同型の `MirrorSlot` は `mirror_publish.rs` に)
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --test messaging_host`、既存 `peers_beyond_the_inflight_cap_are_refused_at_once` が通る、clippy / check-mac / check-win clean。`host.rs` が 1,000 行を超えないこと (`wc -l`)。
- [ ] **Step 5: Commit** — `feat(messaging): mirror publisher threads and share_screen on join (#87)`

### Task 9: 見る側 (`MirrorWatcher` / `MirrorClient` / `RemoteInbox`)

**Files:**
- Create: `crates/noriba-gui/src/messaging/mirror_watch.rs`
- Modify: `crates/noriba-gui/src/messaging/host.rs` (`watcher: Option<MirrorWatcher>` を `new_with_discovery` で起動、`Drop` で stop), `crates/noriba-gui/src/messaging/mod.rs`
- Test: `crates/noriba-gui/tests/messaging_host.rs`

**Interfaces:**
- Consumes: Task 2 `MessagingHost::peers()`、Task 4 `client_handshake_kind(Mirror)`、Task 6 / 7、Task 8 の publisher (相手役)。
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq, Hash)] pub struct PeerKey { pub instance: [u8; 16] }   // Hello 後に確定。接続前の仮キーは (port, candidate_addrs) の組
  pub enum InboxEvent { Hello { peer: PeerKey, host: String, os: HostOs }, Terminals { peer: PeerKey, all: Vec<TerminalState> }, Gone { peer: PeerKey, terminal: TerminalUuid }, PeerLost { peer: PeerKey }, PeerStale { peer: PeerKey, stale: bool } }
  pub struct ScreenUpdate { pub rows: Vec<Row>, pub cols: u16, pub lines: u16, pub cursor: WireCursor, pub generation: u64 }
  pub struct RemoteInbox { pub events: Vec<InboxEvent>, pub screens: HashMap<(PeerKey, TerminalUuid), ScreenUpdate> } // screens は最新優先で上書き
  pub struct MirrorWatcher { /* thread "noriba-mirror-watch", clients: HashMap<PeerKey, ClientHandle>, inbox: Arc<Mutex<RemoteInbox>> */ }
  impl MirrorWatcher {
      pub fn start(peers: Arc<PeerTable>, key: MasterKey, own_instance: [u8; 16], hostname: String, wake: WakeFn, shutdown: Arc<AtomicBool>) -> Self;
      pub fn inbox(&self) -> Arc<Mutex<RemoteInbox>>;
      pub fn set_wants(&self, peer: &PeerKey, terminals: Vec<TerminalUuid>);   // 変わったときだけ Wants を送る
      pub fn stop(&mut self);
  }
  pub const BACKOFF: [Duration; 4] = [5 s, 10 s, 20 s, 60 s]; pub const OLD_PEER_BACKOFF: Duration = 60 s;
  ```
- 動き: 500 ms ごとに `peers.snapshot()` を `(port, candidate_addrs(peer, hostname))` でまとめ、未接続のものに `MirrorClient` スレッド ("noriba-mirror-client") を立てる。接続 → `client_handshake_kind(Mirror)` (Err でハンドシェイク不一致なら OLD_PEER_BACKOFF) → Hello を送り Hello を受ける (`instance == own_instance` なら閉じて二度と繋がない) → 以後フレームを inbox に (Screen は `apply_screen` で自分の `current: HashMap<id, Vec<Row>>` に当てて全行を `ScreenUpdate` に)。心拍 5 s 送信、15 s 無音で `PeerStale{stale:true}` を入れて再接続、切断で `PeerLost`。どのイベントも `wake()`。

- [ ] **Step 1: テスト** (`tests/messaging_host.rs`、A = publisher host (join 済み)、B = watcher host、どちらも `DiscoveryService::disabled()`、B の `peers()` に A の peer を `apply(Resolved)` で入れる):

```rust
#[test] fn a_watcher_connects_to_a_table_peer_and_fills_its_inbox()     // 3 s 以内に inbox.events に Hello → Terminals (1 件、role 一致)
#[test] fn wants_bring_the_screen_and_diffs_arrive_as_full_rows()        // set_wants → A.publish_screen (full) → screens に rows.len()==lines; 差分 publish → rows 更新、他行そのまま
#[test] fn two_records_of_one_peer_make_one_connection()                 // Review Focus 1: 同じ port、addresses 127.0.0.1 と 10.0.0.9 の 2 record → A.viewers()==1
#[test] fn a_watcher_never_connects_to_its_own_instance()                // B.peers に B 自身の peer → 2 s 後 B.viewers()==0、inbox 空
#[test] fn an_old_peer_is_retried_only_after_the_old_peer_backoff()      // 旧 server (server_handshake のみ) を演じる listener → 接続試行が 2 s 以内に 1 回だけ
#[test] fn losing_the_publisher_reports_peer_lost_then_reconnects()      // drop(A) → PeerLost; A を同じ port で作り直す (bind 失敗なら新 port を表に入れ直す) → Hello が再び
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --test messaging_host`、`dropping_a_host_with_a_job_in_flight_returns_at_once_and_the_job_still_answers` が通る (Drop は join しない)、clippy / check-mac / check-win clean
- [ ] **Step 5: Commit** — `feat(messaging): mirror watcher connects to peers and fills a remote inbox (#87)`

### Task 10: 公開側の Phase A (`sync_mirror_publish`)

**Files:**
- Create: `crates/noriba-gui/src/app/mirror_publish.rs`
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs:28-40` (`DeadlineKind::Mirror` + slot), `crates/noriba-gui/src/app/render.rs:455` (`sync_messaging_incoming` の後に `self.sync_mirror_publish(now)` 1 行), `crates/noriba-gui/src/app/attention.rs:52-100` (`sync_attention_events` が返す `texts` を `App.last_wait_text` にも入れる 1 行), `crates/noriba-gui/src/app/mod.rs` (フィールド), `crates/noriba-gui/src/app/messaging.rs` (join / leave の後に `publish_terminals` / `publish_gone`)
- Test: `crates/noriba-gui/src/app/tests/mirror_publish.rs` (+ `app/tests/mod.rs` に `mod mirror_publish;`)

**Interfaces:**
- Consumes: Task 5 `live_rows()`、Task 8 の `MessagingHost` API と `ScreenSnapshot`、Task 7 `TerminalState::same_except_age`。
- Produces:
  ```rust
  // App
  mirror_last_state: HashMap<TerminalId, TerminalState>, mirror_last_screen: HashMap<TerminalId, (u64 /* generation */, Instant)>,
  mirror_wait_epochs: HashMap<TerminalId, (u64, Option<String>)>, last_wait_text: HashMap<TerminalId, String>,
  pub(crate) fn sync_mirror_publish(&mut self, now: Instant);
  pub(crate) fn terminal_state_of(&self, tid: TerminalId, now: Instant) -> Option<TerminalState>;  // display_name / role / cols / lines / SessionStatus→WireStatus / attention→Wait (epoch, age, text) / share_screen
  pub fn snapshot_of(session: &Session, id: TerminalUuid) -> ScreenSnapshot;   // 自由関数 (Task 17 の e2e も使う): live_rows().cloned()、cursor()、cursor_visible()、cursor_style()
  ```
- 規則 (spec §2.2): host の `viewers() == 0` なら何もしない。joined 端末ごとに `terminal_state_of` を前回と `same_except_age` で比べ、違えば `publish_terminals(全件)`。epoch は `attention` が `Waiting` に**入った**フレームで +1 (前フレームは None、今 Some)、`text` はそのときの `last_wait_text`。`mirror_wants()` に入り `share_screen` な端末で `content_generation` が前回送信と違い、前回送信から `MIRROR_MIN_INTERVAL` 以上なら `publish_screen(Arc::new(snapshot_of(..)))`; 100 ms 未満なら `arm_frame_deadline(DeadlineKind::Mirror, last + MIRROR_MIN_INTERVAL)`。

- [ ] **Step 1: テスト** (`App::new_test_app()` + `test_seed_fake_session` + `handle_ipc_request(MsgJoin)`、観測は `TestMirrorClient`):

```rust
#[test] fn nothing_is_published_without_viewers()                                 // test_pump 数回 → client を繋がずに host の publish 回数 seam 無し: 代わりに client を後から繋いで Terminals が 1 回だけ
#[test] fn a_screen_follows_the_session_output_at_most_every_100ms()              // Wants → 5 回 test_push_session_bytes を 10 ms 間隔 → Screen は 1〜2 フレーム、最後のバイトが rows に含まれる、arm された deadline は Mirror
#[test] fn a_wait_publishes_one_epoch_with_its_text_and_age_changes_do_not_republish() // set_session_status + 通知テキスト seam で Waiting に → Terminals (waiting.epoch==1, text==Some) 1 回; 500 ms 後にもう 1 フレーム → 新しい Terminals は来ない
#[test] fn leave_publishes_gone()
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib mirror_publish`、`cargo test -p noriba-gui --test preview_refresh` など frame_deadlines を使う既存テストが通る、clippy / check-mac / check-win
- [ ] **Step 5: Commit** — `feat(app): publish terminal state and screens to mirror subscribers in Phase A (#87)`

## Phase 4: GUI (見る側)

### Task 11: `RemoteHub` と `sync_remote_terminals`

**Files:**
- Create: `crates/noriba-gui/src/state/remote.rs`, `crates/noriba-gui/src/app/remote.rs`
- Modify: `crates/noriba-gui/src/state/app_state.rs:25-84` (`pub remote: RemoteHub`), `:332` (`forget_terminal_notifications` を `pub(crate)` に), `crates/noriba-gui/src/state/mod.rs`, `crates/noriba-gui/src/app/frame_policy.rs:35` (`note_external_change`), `crates/noriba-gui/src/app/render.rs:450` (`run_notification_syncs` の**前**に `self.sync_remote_terminals(now)`), `crates/noriba-gui/src/app/messaging.rs:268-340` (host を落とす / 作り直すとき `state.remote.forget_project(pid)` + attention 掃除)
- Test: `crates/noriba-gui/src/app/tests/remote_sync.rs`

**Interfaces:**
- Consumes: Task 9 `RemoteInbox` / `InboxEvent` / `ScreenUpdate` / `MirrorWatcher::set_wants`、Task 7 の型。
- Produces:
  ```rust
  // state/remote.rs (spec §2.4)
  #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum LinkState { Live, Stale }
  pub struct RemoteTerminal { pub id: TerminalId, pub remote_id: TerminalUuid, pub project: ProjectId, pub peer: PeerKey, pub host: String, pub os: HostOs, pub role: String, pub name: String, pub cols: u16, pub lines: u16, pub status: WireStatus, pub waiting_since: Option<Instant>, pub wait_epoch: Option<u64>, pub shares_screen: bool, pub rows: Vec<Row>, pub cursor: WireCursor, pub generation: u64, pub last_frame: Instant, pub link: LinkState }
  #[derive(Default)] pub struct RemoteHub { pub terminals: HashMap<TerminalId, RemoteTerminal>, ids: HashMap<(PeerKey, TerminalUuid), TerminalId> }
  impl RemoteHub {
      pub fn id_for(&mut self, peer: &PeerKey, remote: TerminalUuid) -> TerminalId;   // 無ければ TerminalId::new() (D21)
      pub fn of_project(&self, pid: ProjectId) -> impl Iterator<Item = &RemoteTerminal>;  // host, name 順
      pub fn get(&self, tid: TerminalId) -> Option<&RemoteTerminal>;
      pub fn remove(&mut self, tid: TerminalId) -> Option<RemoteTerminal>;
      pub fn forget_project(&mut self, pid: ProjectId) -> Vec<TerminalId>;
      pub fn forget_peer(&mut self, peer: &PeerKey) -> Vec<TerminalId>;
      pub fn set_peer_link(&mut self, peer: &PeerKey, link: LinkState);
  }
  // frame_policy.rs
  pub fn note_external_change(&mut self);   // = force_full_next = true (PTY 以外の理由の画面変化)
  // app/remote.rs
  pub(crate) fn sync_remote_terminals(&mut self, now: Instant);
  pub(crate) fn remote_wants(&self) -> HashMap<PeerKey, Vec<TerminalUuid>>;  // 今 Carousel に出ている (active project の) + active_terminal のリモート端末
  #[doc(hidden)] pub fn test_remote_inbox(&self, pid: ProjectId) -> Arc<Mutex<RemoteInbox>>;
  ```
- 規則 (spec §2.4): host ごとに inbox を drain。`Hello` → peer の host/os を記録。`Terminals{all}` → その peer の既知の端末で `all` に無いものを `remove` (+ `forget_terminal_notifications`)、各 `TerminalState` を upsert (`id_for`)。`waiting`: `Some(w)` で `wait_epoch != Some(w.epoch)` のときだけ `waiting_since = now - age_ms`、`attention.insert(tid, Waiting{since, source: Notification})`、`w.text` を `App.remote_texts: Vec<(TerminalId, NotificationText)>` に 1 回積む (次の `run_notification_syncs` が `attention.rs:52` の `texts` に連結して `sync_os_notifications` に渡し、空にする); `None` → `attention.remove`。`Gone` → remove + forget。`PeerLost` → `set_peer_link(Stale)` (行は残す、D11)。`PeerStale{stale}` → link。`screens` → `rows/cols/lines/cursor/generation/last_frame` を上書き (未知の端末は無視)。何か変われば `frame_policy.note_external_change()` + `invalidate` 不要 (この関数は render の中)。最後に `remote_wants()` を前回と比べ、変わった peer に `set_wants`。

- [ ] **Step 1: テスト** (`app/tests/remote_sync.rs`: `fixture()` = `new_test_app` + passcode + `sync_messaging_hosts`、`inbox = app.test_remote_inbox(pid)` に直接 push して `app.sync_remote_terminals(now)`):

```rust
#[test] fn terminals_from_the_inbox_appear_in_the_hub_with_local_ids()           // 2 件 → hub.of_project(pid).count()==2、id != remote uuid、name/role/os/host 一致
#[test] fn a_wait_enters_attention_once_per_epoch_and_posts_one_notification()   // 同じ epoch の Terminals を 10 回 → attention に 1 件、since 不変、OsNotifyPlanner の post 1 回 (set_window_active_for_test(false)、enabled)
#[test] fn a_wait_ending_leaves_attention()
#[test] fn a_screen_for_an_unknown_terminal_is_ignored()                          // Review Focus 4
#[test] fn a_full_screen_with_new_dimensions_replaces_the_rows()                 // Review Focus 2 (hub 側): 80x24 → 60x20 → rows.len()==20、各 cells.len()==60
#[test] fn a_restarted_peer_replaces_its_rows_without_duplicates()               // Review Focus 3: PeerLost → Stale; 新 instance の Hello+Terminals (同じ uuid) → 旧 peer の行は Gone 相当で消え 1 件
#[test] fn rebuilding_or_dropping_the_host_forgets_its_remote_terminals()        // Review Focus 5: passcode を None に → sync_messaging_hosts → hub 空、attention 空
#[test] fn wants_follow_the_visible_cards_and_the_active_terminal()              // remote_wants() が active project のリモートだけ
#[test] fn a_remote_update_forces_a_full_frame()                                 // frame_policy.must_be_full() が true
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib remote_sync`、既存 `app::tests::messaging_hosts` と `frame_policy` のテスト、clippy / check-mac / check-win
- [ ] **Step 5: Commit** — `feat(app): RemoteHub fed from the mirror inbox, attention injection and wants (#87)`

### Task 12: リモートも引ける選択・通知の helper

**Files:**
- Modify: `crates/noriba-gui/src/state/app_state.rs:199-300` (`project_of_any`, `display_name_of_any`, `set_active_terminal`, `ensure_preview_visible`, `set_active_project`), `crates/noriba-gui/src/app/os_notify.rs:15-24, 62-80` (label closure / click), `crates/noriba-gui/src/app/attention.rs:132` (`jump_to_next_waiting` は `waiting_terminals` 経由で既にリモートを含む: 選択が通ることを確認するだけ)
- Test: `crates/noriba-gui/src/app/tests/remote_select.rs`

**Interfaces:**
- Produces:
  ```rust
  impl AppState {
      pub fn project_of_any(&self, tid: TerminalId) -> Option<ProjectId>;      // find_project_of か remote.get(tid).project
      pub fn display_name_of_any(&self, tid: TerminalId) -> Option<String>;    // TerminalSpec::display_name か RemoteTerminal.name
      pub fn is_remote(&self, tid: TerminalId) -> bool;
      pub fn terminal_rows(&self, pid: ProjectId) -> Vec<TerminalId>;           // ローカル (project.terminals 順) + リモート (of_project 順)。build.rs / ensure_preview_visible の唯一の並び
  }
  ```
- `set_active_terminal` は `project_of_any` を使う。`ensure_preview_visible` は `terminal_rows(pid)` の index。`set_active_project` の「端末を選ぶ」も `terminal_rows`。os_notify の label は `project_of_any` + `display_name_of_any` (リモートは `terminal` を `{icon} {host} · {name}` に)、click は `project_of_any` が Some なら進む。

- [ ] **Step 1: テスト**

```rust
#[test] fn a_remote_terminal_can_become_active()                       // hub に 1 件 → app.set_active_terminal(rid) → state().active_terminal==Some(rid)、active_project==pid
#[test] fn a_remote_wait_notification_has_a_label_and_its_click_selects_it() // planner の post の label.terminal が "🍎 penkichi · claude (mac)"; on_os_notification_clicked(rid) → active
#[test] fn preview_visibility_counts_remote_rows()                     // ローカル 3 + リモート 2、visible_count 2、set_active_terminal(remote #2) → preview_scroll_offset == 3
#[test] fn jump_to_next_waiting_reaches_a_remote_terminal()
```

- [ ] **Step 2: 失敗を確認** → FAIL (`active_terminal` が変わらない)
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib remote_select`、`cargo test -p noriba-gui --test sidebar_collapse --test os_notify_windows` (Windows) など既存の選択・通知テスト
- [ ] **Step 5: Commit** — `feat(state): remote-aware terminal selection and notification labels (#87)`

### Task 13: widget tree とバッジ

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs` (`BadgeKind::{RemoteMac, RemoteWindows, RemoteLinux, RemoteStale}` + glyph 🍎 🪟 🐧 🔌), `crates/noriba-gallery/src/widgets/terminal_list_item.rs:22-67` (`TerminalBadges.remote: Option<BadgeKind>`, `.stale: bool`; `stack()` で remote アイコンを**最初** (右端) に、🔌 をその隣), `crates/noriba-gallery/src/widgets/preview_card.rs` (同じ `TerminalBadges` を使うので変更なし。✕ は `is_remote` で描かない: `with_closable(bool)` を足す), `crates/noriba-gui/src/widget_tree/node.rs:31-80` (`TerminalRow.remote: Option<RemoteMark>`, `PreviewCardLayout.remote`), `crates/noriba-gui/src/widget_tree/build.rs:265-445` (`build_project_rows` / `build_rail_rows` / `build_preview_carousel` が `state.terminal_rows(pid)` を回し、リモートは `remote_row(state, &RemoteTerminal, rect)`), `crates/noriba-gui/src/widget_tree/draw/sidebar.rs:127-150` / `draw/preview.rs:141-149` (badges に remote / stale), `crates/noriba-gui/src/app/render.rs:74-126` (`apply_session_badges` に `remote: &RemoteHub` を渡し、Session が無ければ remote から `is_running` / dead を埋める; 8 行以内)
- Test: `crates/noriba-gui/src/widget_tree/build.rs` の `mod tests`、`crates/noriba-gallery/src/widgets/terminal_list_item.rs` の tests、`crates/noriba-gui/src/app/tests/remote_tree.rs`

**Interfaces:**
- Produces: `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct RemoteMark { pub os: HostOs, pub stale: bool }` (`widget_tree/node.rs`)、`pub fn badge_for_os(os: HostOs) -> BadgeKind` (`state/remote.rs`)。ローカル行が `remote: None`。

- [ ] **Step 1: テスト**

```rust
// gallery terminal_list_item tests
#[test] fn remote_and_stale_badges_come_first_in_the_stack()           // stack()[0]==RemoteMac, [1]==RemoteStale
// build.rs tests
#[test] fn remote_terminals_follow_local_ones_in_rows_rail_and_cards()  // ローカル 2 + リモート 1 → project_rows[0].terminals.len()==3、[2].remote.is_some(); rail も 3 セル; cards.len()==3
// app/tests/remote_tree.rs
#[test] fn a_waiting_remote_terminal_shows_attention_and_its_os_icon()  // tree の TerminalRow.is_waiting && remote.os==MacOs; card 同じ
#[test] fn a_stale_remote_terminal_shows_the_unplugged_badge()
#[test] fn a_remote_card_has_no_close_button()                          // hit map に CloseTerminal(rid) が無い
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gallery`、`cargo test -p noriba-gui --lib widget_tree remote_tree`、Windows なら `cargo test -p noriba-gui --test layout_tree --test hit_test --test dispatch_matrix`、`cargo run -p noriba-gallery --release -- --compare target/pixel-baseline/gallery` に差分なし (バッジの絵文字だけ増え、既存の場面は変わらない)
- [ ] **Step 5: Commit** — `feat(ui): remote terminals in the sidebar, rail and carousel with OS / stale badges (#87)`

### Task 14: 描画 (メイン領域とカード、ヘッダの帯)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs:54` (`draw_with_cursor(.., cursor: Option<(u16, u16, CursorStyle)>, focused: bool)`; 既存 `draw` はそれを `None, false` で呼ぶ), `crates/noriba-gui/src/widget_tree/draw/mod.rs:86` (`GridDrawContext.remote: &'a RemoteHub`), `crates/noriba-gui/src/app/render.rs:314-321` (`split_for_draw` が渡す), `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs:74-140` (Session が無く `remote.get(tid)` があれば `paint_remote_grid`), `crates/noriba-gui/src/widget_tree/draw/preview.rs:218-250` (同様), `crates/noriba-gui/src/messaging/header.rs` (`remote_status_label(&RemoteTerminal, now) -> StatusLabel`), `crates/noriba-gui/src/app/render.rs:107-118` (`apply_session_badges` の header: Session が無くリモートなら `remote_status_label`; 表示中は `arm_frame_deadline(DeadlineKind::Mirror, now + 1 s)` を `sync_remote_terminals` 側で)
- Create: `crates/noriba-gui/src/widget_tree/draw/remote.rs` (`paint_remote_grid(canvas, grid, remote: &RemoteTerminal, area: Rect) -> bool`: `scale = min(1, area.w / (cols*cw), area.h / (lines*ch))`、1:1 なら左上、縮小なら `ScaledTerminalRenderer::draw_with_cursor`、カーソルは `visible` なら `(col, row, CursorStyle::Block)` と `focused = false`)
- Test: `crates/noriba-gui/tests/pixel_snapshots.rs` (場面 `remote-terminal`)、`crates/noriba-gui/src/widget_tree/draw/remote.rs` の tests (scale の純粋関数 `remote_scale(area, cols, lines, cell) -> f32`)、`crates/noriba-gui/src/messaging/header.rs` tests

**Interfaces:**
- Consumes: Task 11 `RemoteHub`、Task 13 の `remote` 情報。
- Produces: `pub fn remote_scale(area: Rect, cols: u16, lines: u16, cell: (f32, f32)) -> f32`、`pub fn remote_status_label(remote: &RemoteTerminal, now: Instant) -> StatusLabel` (text = `"{icon} {host} · {name} · 読み取り専用 · 最終更新 {secs} 秒前"`, tone = Stale なら `Failed` それ以外 `Running`; attention 中は `main_terminal_status_label` と同じ `✋ Waiting for input — Nm` を `·` で前に付ける)。

- [ ] **Step 1: テスト**

```rust
#[test] fn remote_scale_never_exceeds_one_and_fits_the_larger_grid()   // 80x24 in 大きな area → 1.0; 200x50 in 小さな area → <1、cols*cw*scale <= area.w
#[test] fn the_remote_header_names_host_terminal_read_only_and_age()   // "🍎 penkichi-2860 · claude (mac) · 読み取り専用 · 最終更新 3 秒前"
#[test] fn a_stale_remote_header_uses_the_failed_tone()
// pixel_snapshots.rs: scene "remote-terminal" = scene_base + hub に 1 件 (80x24、数行の色つき文字、cursor visible) を active に
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー / pixel harness が場面を知らない
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib draw::remote header`、pixel: baseline のコピーに新場面を足してから `NORIBA_SNAPSHOT_BASELINE=... cargo test -p noriba-gui --release --test pixel_snapshots -- --ignored --nocapture` で既存場面 0 差分、新場面を `cargo xtask qa bless` (両 OS、Gate 1 のとき)
- [ ] **Step 5: Commit** — `feat(render): paint remote screens read-only with a host / freshness header (#87)`

### Task 15: 入力の遮断

**Files:**
- Modify: `crates/noriba-gui/src/app/input/keyboard.rs:110-170` (`handle_key` / `send_key_repeated` の入口: `state.is_remote(active)` なら `KeySent { sent: false, local_change: false }` を返し `schedule_frame_after_key` を呼ばない), `:277, :324` (IME begin / commit も no-op), `crates/noriba-gui/src/app/input/dnd.rs:63-81` (`send_as_paste` / `paste_into` は false), `crates/noriba-gui/src/app/input/mouse.rs:275-480` (`route_mouse` がリモートなら `ClickRoute::Ignored` 相当、wheel は `WheelOutcome::NoOp`; 選択開始もしない)
- Test: `crates/noriba-gui/src/app/tests/remote_input.rs`

- [ ] **Step 1: テスト** (hub に 1 件、`set_active_terminal(rid)`):

```rust
#[test] fn keys_chars_and_ime_to_a_remote_terminal_go_nowhere_and_ask_no_frame() // test_send_user_input / handle_char / commit_composition → fake PTY (無い) は当然、Windows: window().test_invalidation_counts() 不変、両 OS: frame_deadlines の EchoFallback が未 arm
#[test] fn paste_and_right_click_to_a_remote_terminal_do_nothing()
#[test] fn mouse_press_drag_wheel_on_a_remote_body_select_nothing_and_send_nothing()
#[test] fn shortcuts_still_work_while_a_remote_terminal_is_active()   // Ctrl+Shift+B (サイドバー) で sidebar_collapsed が反転
```

- [ ] **Step 2: 失敗を確認** → FAIL (invalidation が増える)
- [ ] **Step 3: 実装**
- [ ] **Step 4: 通す** — `cargo test -p noriba-gui --lib remote_input`、既存 `key_frames` / `mouse_route` / `wheel_noop` のテスト
- [ ] **Step 5: Commit** — `feat(input): drop keys, paste and mouse while a remote terminal is active (#87)`

### Task 16: CLI、IPC、スキル

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs:54-63` (`MsgJoin { .., #[serde(default = "default_true")] share_screen: bool }`), `crates/noriba-gui/src/bin/noriba-cli.rs:38-52, 101-106, 224-244, 529-575` (`--no-screen` switch → `share_screen: false`; usage), `crates/noriba-gui/src/app/messaging.rs:177-254` (`join(.., share_screen)`; status に `\nScreen: {shared|off}\nViewers: {n}`), `skills/noriba-messaging/SKILL.md:61-69, 159-163`, `C:\Users\yoichiro\.dotfiles\claude\skills\noriba-messaging\SKILL.md` (cp)
- Test: `crates/noriba-viewer/src/protocol.rs` tests, `noriba-cli.rs` `mod tests`, `crates/noriba-gui/src/app/tests/messaging_hosts.rs`

- [ ] **Step 1: テスト**

```rust
// protocol.rs
#[test] fn a_join_without_share_screen_reads_as_sharing()           // v0.5.14 の JSON → share_screen == true
// noriba-cli.rs
#[test] fn join_takes_no_screen_as_a_switch()                        // ["msg","join","--role","mac","--no-screen"] → share_screen false; 無ければ true
// messaging_hosts.rs
#[test] fn status_reports_screen_sharing_and_the_viewer_count()      // "Screen: shared\nViewers: 0"; --no-screen → "Screen: off"
```

- [ ] **Step 2: 失敗を確認** → コンパイルエラー
- [ ] **Step 3: 実装**。SKILL.md: 項目 3 の後に `**Joining publishes this terminal's screen** (read-only) and its waiting notification text to the other machines' noriba of the same project; pass \`--no-screen\` when the user does not want that.` を足し、"Reading the result" の status 行に `` `Screen: shared|off`, `Viewers: N` `` を加える。`cp skills/noriba-messaging/SKILL.md ~/.dotfiles/claude/skills/noriba-messaging/SKILL.md && diff` で空。
- [ ] **Step 4: 通す** — `cargo test -p noriba-viewer`、`cargo test -p noriba-gui --bin noriba-cli`、`cargo test -p noriba-gui --lib messaging_hosts`、`cargo test -p noriba-gui --test noriba_cli`
- [ ] **Step 5: Commit** — `feat(cli): msg join --no-screen and Screen / Viewers lines in msg status; skill updated (#87)` (dotfiles は別リポジトリなので push せず、変更済みであることを報告)

### Task 17: end-to-end、QA manifest、文書

**Files:**
- Create: `crates/noriba-gui/tests/remote_view_e2e.rs`, `docs/adr/00NN-gui-shows-remote-terminals.md` (番号は `docs/adr/` の次)
- Modify: `docs/qa/messaging.toml` (MSG-024 以降), `docs/qa/sidebar.toml` (SIDEBAR-013), `docs/qa/render.toml` (RENDER-033), `docs/qa/os-notify.toml` (1 行), `docs/history.md` (リリースの節、番号は D20 の決定後に), `CLAUDE.md` (Terminal messaging の不変条件に 4 行: ミラー接続は別ラベル・別上限・カウンタ nonce / `RemoteHub` は Session を持たず id は手元で振る / リモートの attention は注入で手元の tracker は触らない / 常時 browse に `stop_browse` を呼ばない、`msg list` / `send` は `PeerTable` から), Issue #87 (完了時に閉じる、#74 も)

- [ ] **Step 1: e2e テスト** (`tests/remote_view_e2e.rs`、A = `MessagingHost` (disabled discovery) + `session_with_fake(80, 24)` を `snapshot_of` で手で publish、B = `App::new_test_app()` に passcode + `sync_messaging_hosts` + B の `peers()` に A を `apply(Resolved)`):

```rust
#[test] fn a_joined_terminal_on_another_host_appears_is_shown_and_follows_output() // 5 s 以内に B の tree に行とカード; set_active_terminal → remote_wants に id → A.publish_screen → B の RemoteHub.rows に "hello"; A が 1 行追加 → 差分で追従
#[test] fn a_remote_wait_raises_a_local_notification_and_leave_removes_the_row()   // A.publish_terminals(waiting epoch 1, text) → B の planner post 1 件 (window inactive); A.leave → B の行が消える
```

- [ ] **Step 2: 失敗を確認** → FAIL (A の publish 側に `publish_*` を手で呼ぶ経路が揃うまで)
- [ ] **Step 3: 通す** — `cargo test -p noriba-gui --test remote_view_e2e`
- [ ] **Step 4: QA manifest** — 各 Task のテストを `auto` 行に紐づける (MSG-024 mirror handshake / framing, MSG-025 publisher, MSG-026 watcher, MSG-027 RemoteHub + attention, MSG-028 CLI `--no-screen` / status, SIDEBAR-013 remote rows and badges, RENDER-033 remote grid + header + pixel scene, OS-NOTIFY に remote label 1 行)。`manual` 行 2 本: "two real machines: remote wait toast click selects the remote terminal" (reason = "other", recheck = "when-touched") と "Wi-Fi off: 🔌 after 15 s, row gone within ~2 min" (同)。`cargo xtask qa lint`。
- [ ] **Step 5: 文書** — ADR (D19: 議論メモ §6 からの方向転換、1 ページ)、`CLAUDE.md` の 4 行、`docs/history.md` の節 (リリース番号が決まってから)、spec の「状態」行に実装完了を追記。
- [ ] **Step 6: 全体ゲート** — `cargo test --workspace` (集計: `grep -E "^test result:"`)、`cargo fmt --all --check`、clippy、`cargo check-mac`、`cargo check-win`。実機 2 台 (Windows + mac) で成功の基準 1〜7 を一度通す (Gate 1 の `qa run --record` は D20 の番号が決まってから両 OS で)。
- [ ] **Step 7: Commit** — `test(e2e): remote terminal view end to end, QA manifests, ADR and invariants (#87)`

---

## Self-review のメモ (書いたあとに spec と照合)

- spec §0 成功の基準 1〜8 → Task 9/11/13 (1)、Task 14 (2)、Task 10/11/12 (3)、Task 17 (4)、Task 9/11/13/14 (5)、対称性は OS 非依存のコード + Task 7 `HostOs` (6)、Task 9 (7)、Task 6/7/11/12/15/17 (8)。
- D7 `--no-screen` → Task 8 (`share_screen`) + Task 16 (CLI)。D10 → Task 11 (手元の tracker は触らない: `acknowledge_newly_seen_wait` は Session 経由なのでリモートを自然に飛ばす、テストは Task 12 の通知テストで確認)。D11 → Task 9 (PeerLost / Stale) + Task 11 + Task 13 (🔌)。D17 → Task 1〜3。D21 → Task 11 `id_for`。D22 → Task 7 `Wait.text` + Task 10 + Task 11。D23 → Task 8 `viewers()` + Task 16。
- 型の一致: `TerminalUuid = [u8; 16]` (Task 7) を Task 8〜11 で使う。`PeerKey` は Task 9 で定義し Task 11 で使う。`ScreenSnapshot` は Task 8 で定義し Task 10 の `snapshot_of` と Task 17 が使う。`DeadlineKind::Mirror` は Task 10 で足し Task 14 が使う。
- Review Focus 1〜5 はそれぞれ Task 9 / 7+11 / 11 / 11 / 11 のテスト名に対応。
