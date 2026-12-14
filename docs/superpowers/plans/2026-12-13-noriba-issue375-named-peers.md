# Named Peers over Tailscale Implementation Plan (#375)

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let messaging and the remote terminal view reach this user's own PCs that mDNS cannot find (Tailscale / WireGuard-style /32 tunnels), by naming them in a new Settings > Network tab. Each PC runs one UDP lookup port that maps a project tag to that project's listener port. Dials to the named IPs pass the route check only through a /32 tunnel interface.

**Architecture:** `noriba-config` gets `network.rs` (`NetworkSettings` + validation). `noriba-messaging` gets three things:
- `lookup.rs`: the wire codec, plus the pure responder / asker logic with an injected clock.
- `named.rs`: the `NamedScope` snapshot, the `Resolver` trait and the wake detector.
- in `route.rs`: `DialTarget::Named`, the tunnel-source check and `listener_for_tag`.

`noriba-gui` gets `messaging/named/`:
- `hub.rs`: `NamedHub`, the process-wide shared state. It holds the scope, the answers per tag, the name states, the proved instances and a session-end hook.
- `service.rs`: `NamedPeers`, which runs the resolve thread and the UDP thread over a `Datagram` trait.

`HostParts` / `ProjectNet` carry an `Arc<NamedHub>`. `DialEnv` passes the scope to `dial_lan`, and the watcher gets a 5th candidate source, `NAMED`, from `watch_targets_named.rs`. `App` owns `NamedPeers`, starts it from `settings.network` and reconfigures it on Settings Save. The Network tab follows the #169 Web Browser tab pattern: the gallery mockup comes first, then the state, input and draw code.

**Tech Stack:** Rust 1.98.1. No new crates in the tree.
- `noriba-gui` moves `socket2 0.6` from dev-dependencies to dependencies (it is already in `Cargo.lock`).
- `noriba-gui` adds the `Win32_Networking_WinSock` feature of its existing `windows` dependency for `SO_EXCLUSIVEADDRUSE` (socket2 0.6 has no setter for it).
- `noriba-messaging` makes the lookup nonces with its own `rand 0.8` (noriba-gui has no `rand`) and stays free of `windows-rs` / `objc2`.
- Also used: `if-addrs 0.15`, `sha2`, and `std::net::ToSocketAddrs` for name resolution on a worker thread.

**Spec:** [`docs/superpowers/specs/2026-12-13-noriba-issue375-named-peers-design.md`](../specs/2026-12-13-noriba-issue375-named-peers-design.md) (v2, approved, 3ee44894)

**Security Review:** Required. Areas:
- the dial-scope exception and the tunnel-source route check
- the new UDP lookup protocol and its responder
- name resolution
- a new inbound port

The audit criteria are spec §4 items 0–8. Every task marked 🔐 gets a security-focused review verdict posted to the PR, not only a code review.

**Issue:** #375. Commit messages end with `(#375)`, and the PR body starts with `Closes #375.` Item 6 of the Issue (finding peers from `tailscale status --json`) is a separate Backlog Issue and is not part of this plan.

## Global Constraints

- **Platforms:** Windows 10/11 and macOS Apple Silicon. Both `cargo check-win` and `cargo check-mac` pass with zero warnings, and `cargo fmt --all --check` passes. The only OS-specific code is the lookup socket option: `SO_EXCLUSIVEADDRUSE` under `cfg(windows)`.
- **Language:** single-line English commit messages and English comments. Keep existing comments and doc comments.
- **Size limit (#77):** ~1,000 lines per file. `noriba-config/src/settings.rs` is already 1,025 lines, so `NetworkSettings` goes into a new `network.rs` and `settings.rs` only gains the field. Other files near the limit:

  | File | Lines | Rule for this plan |
  |---|---|---|
  | `watch_targets.rs` | 862 | gains a call only; the merge goes in `watch_targets_named.rs` |
  | `net_send.rs` | 975 | needs `named` in three `SendEnv` / `DialEnv` literals; Task 7 first moves the `SendEnv` → `DialEnv` conversion into a helper in a new `net_send_env.rs` (behaviour-neutral) |
  | `modal_ops.rs` | 874 | one commit block only |
  | `state/modal/mod.rs` | 989 | nothing; `with_network` is an `impl` block in `terminal_settings/network.rs` |
  | `terminal_settings/mod.rs` | 592 | — |
  | `terminal_settings/input.rs` | 569 | the Network tab's state and input go in `terminal_settings/network.rs` |
- **Hermetic tests:**
  - No real DNS, no real lookup port, no real settings file. Name resolution goes through a `Resolver` trait and the UDP socket through a `Datagram` trait.
  - Time goes through the guard's `Clock` (`FakeClock` behind `test-support`). Tunnels go through a fake `NetView` that returns a /32 interface.
  - The TCP connect of a `Named` dial goes through a connector seam (Task 4). This plan adds a `test-support` cargo feature to `noriba-messaging` that exposes `route::dial_lan_via`.
    - Its connector returns **the stream and the local IP to check**: `io::Result<(TcpStream, Ipv4Addr)>`. Production returns the real `local_addr`.
    - So a test can map `100.120.19.84:p` → `127.0.0.1:p` and still pass the `SourceChanged` check with the fake tunnel IP.
    - `Endpoints` keeps reading the real socket. Both ends see `127.0.0.1`, so CPace agrees.
    - `DialEnv` carries `#[cfg(feature = "test-support")] connector: Option<Arc<Connector>>`, filled from `HostParts`. `noriba-gui`'s `test-support` feature enables the messaging one.
  - In tests, the fake `NetView`s return `Err` from `source_for` for 127.x. This refuses `OwnPc`, so the loopback dial hints (`Hello.listen_port` at `127.0.0.1`) cannot reach the peer before the `Named` dial does.
  - Release builds must not enable it: Task 18 checks `cargo tree -p noriba-gui -e features`.
- **No `#[allow(dead_code)]`:** each new piece is wired in the task that adds it, or it is `pub` crate surface exercised by tests.
- **Behaviour-neutral when unused:** with `peers = []`, no UDP socket is bound, `NamedScope` is empty and every dial behaves exactly as on `main`. Task 4 proves this by running the whole existing route / watcher / net_send suites unchanged.
- **Disk on Windows:** check free space on C: before full runs (memory: `target/debug` fills the disk). Never stop 洋一郎さん's `noriba.exe`; kill stray test binaries only by test name.
- **Provisional release:** QA items use `introduced = "v0.14.0"`; the release gate fixes the number.

### Refinements to the spec recorded here (tell 洋一郎さん in the PR)

1. **The hub is process-wide, the answers are per tag.** Spec 5.3 says the lookup thread "hands answers to the project's watcher". Here the thread writes them into `NamedHub.answers[tag]` with a generation number, and each watcher reads its own tag on its next turn (at most 500 ms later, spec 5.4). The lookup thread holds no host references.
2. **`Connected` is computed on the UI thread.** The hub stores, per name, the instances proved through answers from that name (recorded by the watcher's `attempt` on `Ok`). When the Network tab is open, the UI marks a name `Connected` if any project's directory has a `Usable` row with one of those instances. The hub never reads directories.
3. **`RouteError::LeavesTunnel` is a new variant.** `msg status` shows it as `Route-Refused: route leaves the tunnel`. It settles like `LeavesLan`: no guess, no stop, no notice.
4. **The lookup port bind is retried** at 5 / 10 / 20 / 60 s while the port is taken (spec 5.3). The retries run on the UDP thread, never on the UI thread.
5. **The session-end hook is `Drop for Roster`.** Spec 5.3 calls it `on_end`, but no function has that name; the session end lives in `mirror_watch_client.rs:88`.
6. **The test connector reports a local IP.** The `SourceChanged` check compares the IP the connector reports; production reports the real `local_addr`. Without this, a test cannot reach the `Named` path on one machine.

7. **Spec v3 (2026-12-13, 洋一郎さん's decision after Task 4's quality review): the named-IP route order.** `resolve_dial` decides a scope IP in this order:
   - NotUnicast, OwnPc and OwnListener are decided as before.
   - If `tunnel_source` passes, the IP is `Named`, whatever the subnets.
   - Otherwise an IP in 100.64.0.0/10 gives `LeavesTunnel`, even inside an own subnet.
   - Otherwise an IP in an own subnet is `Lan`, and any other IP gives `LeavesTunnel`.
   
   `route::named_route(ip, ifaces, view, scope)` exposes this decision. The asker (Task 9) sends a query only to IPs that it returns as `Named` or `Lan`. The fix goes into Task 4 as a fix round.

Plan review v1 (Claude subagent, against the code): two blockers (B1, the e2e `SourceChanged`; B2, both responders answering with the same process-wide port) and eleven should-fix items. All of them are folded into Tasks 3, 4, 5, 7, 8, 9, 10, 11, 13 and 17 above.

---

## Phase 0: Foundation (pure crates)

### Task 1: `NetworkSettings` and validation + Draft PR

**Files:**
- Create: `crates/noriba-config/src/network.rs` (with `#[cfg(test)] mod tests` in-file)
- Modify: `crates/noriba-config/src/lib.rs` (`pub mod network;`), `crates/noriba-config/src/settings.rs` (field only)

**Interfaces:**
```rust
// network.rs
pub const DEFAULT_LOOKUP_PORT: u16 = 41100;
pub const MAX_PEERS: usize = 32;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings { pub peers: Vec<String>, pub lookup_port: u16 }
impl Default for NetworkSettings { /* peers: [], lookup_port: DEFAULT_LOOKUP_PORT */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerNameError { Empty, TooLong, BadLabel, Ipv6, Duplicate, TooMany }
pub fn validate_peer_name(name: &str, existing: &[String]) -> Result<String, PeerNameError>; // trims, lowercases a host name; IPv4 dotted decimal or LDH labels (1..=63 each, total <= 253), no leading/trailing hyphen
pub fn validate_lookup_port(port: u16) -> bool; // 1024..=65535
impl NetworkSettings { pub fn sanitized(self) -> Self; } // drops invalid / duplicate / beyond MAX_PEERS entries, resets a bad port to the default; logs only the dropped count and lengths
// settings.rs: SettingsState gains `#[serde(default)] pub network: crate::network::NetworkSettings,`
```

- [x] **Step 1: Write failing tests** in `network.rs`:
  - a round trip through `toml`
  - an old `settings.toml` with no `[network]` section loads with the defaults (add the case to the existing settings round-trip test module, or call `SettingsState` deserialisation directly)
  - names that pass: `home-pc`, `home-pc.tail1234.ts.net`, `100.120.19.84`
  - names that fail: `""`, `-a`, `a-`, `a..b`, a 64-character label, a 254-character name, `::1`, `fe80::1`, `[::1]`, `a b`, a duplicate (case-insensitive), the 33rd entry
  - ports: 1023 fails; 1024 and 65535 pass
  - `sanitized()` drops the bad entries and keeps the order
- [x] **Step 2: Run** `cargo test -p noriba-config network` → fails (module missing).
- [x] **Step 3: Implement** `network.rs` and the field.
- [x] **Step 4: Run** `cargo test -p noriba-config`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push and create the Draft PR**
  - Commit: `feat(config): add [network] settings with peer name and lookup port validation (#375)`
  - Push: `git push -u origin feature/issue-375-named-peers`
  - Create: `gh pr create --draft --title "Messaging: reach named peers over Tailscale without mDNS (#375)" --body "Closes #375. ..."`. The body lists the spec, this plan, the refinements above and the security review areas.

### Task 2: Lookup wire codec 🔐

**Files:**
- Create: `crates/noriba-messaging/src/lookup.rs` (codec only in this task), `crates/noriba-messaging/src/lookup_tests.rs`
- Modify: `crates/noriba-messaging/src/lib.rs` (`pub mod lookup;`)

**Interfaces:**
```rust
pub const LOOKUP_MAGIC: &[u8; 4] = b"NRBL";
pub const LOOKUP_VERSION: u8 = 1;
pub const QUERY_LEN: usize = 96;
pub const ANSWER_LEN: usize = 48;
pub type Tag = [u8; 32];
pub fn tag_bytes(project_tag_hex: &str) -> Option<Tag>;            // the 64-hex `crypto::project_tag` back to bytes
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Query { pub nonce: [u8; 8], pub tag: Tag }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Answer { pub nonce: [u8; 8], pub tag: Tag, pub port: u16 }
impl Query { pub fn encode(&self) -> [u8; QUERY_LEN]; pub fn decode(b: &[u8]) -> Option<Self>; }   // kind 0x01, 50 zero bytes of padding (non-zero padding is still accepted)
impl Answer { pub fn encode(&self) -> [u8; ANSWER_LEN]; pub fn decode(b: &[u8]) -> Option<Self>; } // kind 0x02; port 0 → None
```

- [x] **Step 1: Write failing tests:**
  - encode/decode round trips
  - a fixed byte vector for one query and one answer (so the layout is pinned)
  - `decode` returns `None` for: a wrong magic, version 2, an unknown kind, every length from 0 to 200 except the exact one, and an answer with port 0
  - `ANSWER_LEN < QUERY_LEN` (a const assertion)
  - `tag_bytes` of `crypto::project_tag("x")` round trips; non-hex or a wrong length gives `None`
- [x] **Step 2: Run** `cargo test -p noriba-messaging lookup` → fails.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run** the tests and both cross-target checks.
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `feat(messaging): add the NRBL lookup query and answer codec (#375)`

### Task 3: `listener_for_tag` with registration order 🔐

**Files:**
- Modify: `crates/noriba-messaging/src/route.rs` (`OWN_LISTENERS` entries gain a sequence number), `route_tests.rs`

**Interfaces:**
```rust
// OWN_LISTENERS: Mutex<Vec<(u16, String, u64)>>, with a static AtomicU64 sequence; OwnListenerPort keeps its seq for Drop
pub fn listener_for_tag(tag: &crate::lookup::Tag) -> Option<u16>; // the newest registration whose project_tag(name) matches
pub fn own_listener_tags() -> Vec<crate::lookup::Tag>;            // the distinct tags of this process's listeners (what the asker asks for)
```

- [x] **Step 1: Write failing tests:**
  - two registrations of the same project (a hand-over) return the newer port, including after the older one drops
  - a `swap_remove` of a third entry does not change which registration is the newest
  - an unknown tag gives `None`
  - another project's tag gives that project's port only
  - `own_listener_tags` lists each project once, even during a hand-over
  - `is_other_project_listener` behaviour is unchanged (existing tests stay green)
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** Compare tags in constant time (`subtle` is not a dependency; a byte loop without early return over 32 bytes is enough here, and the comment says why).
- [x] **Step 4: Run** `cargo test -p noriba-messaging route` and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(messaging): find this process's listener port by project tag, newest registration first (#375)`

### Task 4: `NamedScope`, `DialTarget::Named` and the tunnel-source route check 🔐

**Files:**
- Create: `crates/noriba-messaging/src/named.rs` (the `NamedScope` type only in this task)
- Modify:
  - `crates/noriba-messaging/src/route.rs` (`resolve_dial`, `check_route`, `dial_with`, `dial_lan`, new `dial_lan_via` behind `test-support`, module docs lines 1–13)
  - `route_tests.rs`, `crates/noriba-messaging/Cargo.toml` (`[features] test-support = []`)
  - `crates/noriba-gui/Cargo.toml` (`test-support = ["noriba-messaging/test-support", ...]`)
  - `crates/noriba-gui/src/messaging/dial_step.rs` (`DialEnv.named`)
  - `mirror_watch_dial.rs:90`, `net_send.rs:629` (the two `DialEnv` literals pass an empty scope and `connector: None` for now)
  - `messaging/host_parts.rs` (`#[cfg(feature = "test-support")] pub connector: Option<Arc<Connector>>` on `ProjectNet` / `HostParts`, copied into `DialEnv`)
  - `status_view.rs:12` (`route_reason`, the only exhaustive match of `RouteError`) and the other `LeavesLan` matches (`grep -rn LeavesLan crates`)
  - every other caller of `dial_lan` (`grep -rn "dial_lan(" crates`). `resolve_dial` / `dial_with` have one production caller, `dial_step.rs:83`.

**Interfaces:**
```rust
// named.rs
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedScope { ips: BTreeSet<Ipv4Addr> }
impl NamedScope {                                        // callers with no scope use `NamedScope::default()`
    pub fn new(ips: impl IntoIterator<Item = Ipv4Addr>) -> Self;
    pub fn contains(&self, ip: Ipv4Addr) -> bool;
    pub fn is_empty(&self) -> bool;
}
// route.rs
pub enum DialTarget { Lan(SocketAddrV4), OwnPc(SocketAddrV4), Named(SocketAddrV4) }
pub enum RouteError { LeavesLan, InterfacesUnavailable, SourceChanged, LeavesTunnel }
pub fn resolve_dial(candidate, own_listen_port, ifaces, named: &NamedScope) -> Result<DialTarget, ScopeRefusal>; // OutsideOwnSubnets && named.contains(ip) → Named
pub fn tunnel_source(dest: SocketAddrV4, ifaces: &[IfaceV4], view: &dyn NetView) -> Result<Ipv4Addr, RouteError>; // source_for(dest) must equal the ip of an own non-loopback iface with prefix == 32, else LeavesTunnel
// check_route: Named(dest) => tunnel_source(dest, ifaces, view)
pub fn dial_lan(candidate, own_listen_port, view, named: &NamedScope, deadline) -> Result<(TcpStream, DialTarget), DialError>;
/// The connect step; returns the stream and the local IP the SourceChanged check compares (production: the real local_addr).
pub type Connector = dyn Fn(SocketAddrV4, Duration) -> io::Result<(TcpStream, Ipv4Addr)> + Send + Sync;
#[cfg(any(test, feature = "test-support"))]
pub fn dial_lan_via(candidate, own_listen_port, view, named, deadline, connect: &Connector) -> Result<(TcpStream, DialTarget), DialError>;
// dial_step.rs: DialEnv gains `pub named: &'a NamedScope` and `#[cfg(feature = "test-support")] pub connector: Option<Arc<Connector>>`; run_step uses dial_lan_via when it is Some
```

- [x] **Step 1: Write failing tests** in `route_tests.rs`, using a fake `NetView`:
  - setup: interfaces `192.168.1.10/24` and `100.68.250.16/32`, scope `{100.120.19.84}`
  - `100.120.19.84` resolves to `Named`
  - `100.99.0.1` (not in the scope) gives `OutsideOwnSubnets`
  - `192.168.1.20` in the scope stays `Lan`
  - a multicast address or `0.x` in the scope is still `NotUnicast`
  - `check_route(Named)` accepts the source `100.68.250.16`
  - `check_route(Named)` gives `LeavesTunnel` for these sources:
    - `192.168.1.10` (Tailscale down: the default route)
    - `100.70.0.5` on a `100.64.0.0/10` Wi-Fi interface (carrier-grade NAT)
    - `127.0.0.1`
    - an IP that is not on any interface
  - `dial_lan_via` with a connector that reports a local IP other than the expected source gives `SourceChanged` and an RST
  - `dial_lan_via` with a connector that maps `100.120.19.84:p` to a loopback listener and reports `100.68.250.16` connects as `Named`
  - an empty scope gives byte-for-byte the old results: the existing table-driven tests run with `&NamedScope::default()`
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.**
  - Thread `named` through every caller. Callers that have no scope yet pass an empty one.
  - Map `LeavesTunnel` everywhere `LeavesLan` is matched: `guard.record_route_refusal`, and the `msg status` reason text `route leaves the tunnel`. Find these with `grep -rn LeavesLan crates`.
  - Update the `route.rs` module docs.
- [x] **Step 4: Run** the whole workspace test suite. With empty scopes, nothing else may change. Then run the cross-target checks.
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `feat(messaging): dial named IPs only through a /32 tunnel source (#375)`

### Task 5: Responder and asker logic (pure, injected clock) 🔐

**Files:**
- Modify: `crates/noriba-messaging/src/lookup.rs` (add `Responder`, `Asker`), `lookup_tests.rs`

**Interfaces:**
```rust
pub struct Responder { buckets: HashMap<Ipv4Addr, Bucket> } // token bucket: capacity 32, refill 8 / s
impl Responder {
    pub fn new() -> Self;
    /// `None` = stay silent. Answers only when `scope.contains(src)`, the bucket has a token and `port_of(tag)` is Some.
    pub fn decide(&mut self, src: Ipv4Addr, datagram: &[u8], scope: &NamedScope, port_of: &dyn Fn(&Tag) -> Option<u16>, now: Instant) -> Option<[u8; ANSWER_LEN]>;
    /// Drops buckets of IPs that left the scope (keeps the table <= 32 names × 4 IPs).
    pub fn retain(&mut self, scope: &NamedScope);
}
pub struct Asker { /* pending: HashMap<(Ipv4Addr, Tag), (nonce, sent_at)>, schedule per (ip, tag) */ }
pub enum AskerEvent { Answered { ip: Ipv4Addr, tag: Tag, port: u16 }, }
impl Asker {
    pub fn new() -> Self;
    /// Due queries for this turn, at most one per IP per 50 ms. Backoff 2,4,8..60 s while `connected(ip, tag)` is false, 300 s while true.
    /// Nonces come from `OsRng` (noriba-messaging's `rand 0.8`); `due_with` takes a nonce source for the tests.
    pub fn due(&mut self, now: Instant, targets: &[(Ipv4Addr, Tag)], connected: &dyn Fn(Ipv4Addr, &Tag) -> bool) -> Vec<(Ipv4Addr, [u8; QUERY_LEN])>;
    pub fn due_with(&mut self, now: Instant, targets: &[(Ipv4Addr, Tag)], connected: &dyn Fn(Ipv4Addr, &Tag) -> bool, nonce: &mut dyn FnMut() -> [u8; 8]) -> Vec<(Ipv4Addr, [u8; QUERY_LEN])>;
    /// Drops the schedule and pending entries of targets that are gone (a name removed, a tag no longer served).
    pub fn retain(&mut self, targets: &[(Ipv4Addr, Tag)]);
    /// Accepts an answer only from `src_ip:lookup_port` for a pending (ip, tag) with the same nonce; clears that pending entry.
    pub fn accept(&mut self, src: SocketAddrV4, lookup_port: u16, datagram: &[u8]) -> Option<AskerEvent>;
    /// Ask again now: on Save, a scope change, a wake or a lost session of `ip`.
    pub fn poke(&mut self, ip: Option<Ipv4Addr>);
}
```

- [x] **Step 1: Write failing tests:**
  - responder:
    - silent for a source outside the scope
    - silent for an unknown tag
    - answers a known tag, with the same nonce and tag
    - a 33rd query within one instant is dropped; after 1 s, 8 more pass
    - `retain` shrinks the table
    - a malformed datagram gets silence
  - asker:
    - the first `due` asks every (ip, tag) at once but spaces queries to the same IP 50 ms apart
    - the backoff sequence is 2, 4, 8, 16, 32, 60, 60 s
    - connected targets are asked every 300 s
    - `poke(Some(ip))` resets that IP only; `poke(None)` (a scope change, a wake, Save) resets all
    - `retain` drops pending entries of removed targets, so a late answer for them is refused
    - `accept` refuses: a wrong source IP, a wrong source port, a wrong nonce, an answer that was not asked for, and a second answer to the same nonce
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** Pass `Instant` in from the caller; there is no clock inside.
- [x] **Step 4: Run** the tests and the cross-target checks.
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `feat(messaging): add the lookup responder with per-IP token buckets and the paced asker (#375)`

### Task 6: Resolver, name states and wake detector

**Files:**
- Modify: `crates/noriba-messaging/src/named.rs`
- Create: `crates/noriba-messaging/src/named_tests.rs`

**Interfaces:**
```rust
pub trait Resolver: Send + Sync { fn resolve_v4(&self, name: &str) -> io::Result<Vec<Ipv4Addr>>; }
pub struct SystemResolver; // (name, 0).to_socket_addrs(), IPv4 only, dedup, first 4; an IPv4 literal skips DNS
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameState { Resolving, NotFound, ThisPc, Resolved(Vec<Ipv4Addr>) }
pub struct NameBook { /* per name: last good ips + when, and the iface set they were resolved under */ }
impl NameBook {
    pub fn new() -> Self;
    /// Resolves every name; a failure keeps the previous good result for 10 min only while `own_ips` equals the set it was resolved under.
    pub fn refresh(&mut self, names: &[String], resolver: &dyn Resolver, own_ips: &BTreeSet<Ipv4Addr>, now: Instant) -> (NamedScope, Vec<(String, NameState)>);
}
pub struct WakeDetector { last_wall: SystemTime, last_mono: Instant }
impl WakeDetector { pub fn new(wall: SystemTime, mono: Instant) -> Self; pub fn observe(&mut self, wall: SystemTime, mono: Instant) -> bool; } // true when |Δwall − Δmono| >= 30 s
```

- [x] **Step 1: Write failing tests** with a fake `Resolver`:
  - IPv4 only, capped at 4 per name
  - an IP literal never calls the resolver
  - a name that resolves to one of `own_ips` gives `ThisPc` and stays out of the scope
  - a failure inside 10 min on the same interface set keeps the old IPs
  - a failure after an interface-set change gives `NotFound`, and the scope drops the old IPs
  - a failure after 10 min gives `NotFound`
  - `WakeDetector`:
    - a 30 s wall jump with 5 s mono gives `true`
    - 5 s / 5 s gives `false`
    - a backwards wall step of 40 s gives `true`
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run** the tests and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(messaging): resolve named peers to IPv4 with a bounded keep and detect wakes by wall vs monotonic time (#375)`

---

## Phase 1: GUI wiring

### Task 7: `NamedHub` in `HostParts`; `DialEnv` reads the real scope 🔐

**Files:**
- Create: `crates/noriba-gui/src/messaging/named/mod.rs`, `named/hub.rs`, `named/hub_tests.rs`
- Modify:
  - `messaging/mod.rs`
  - `messaging/host_parts.rs` (`ProjectNet.named: Arc<NamedHub>`, `HostParts.named`, `ProjectNet::with_named(hub)`; `Default` gets a disabled hub)
  - `mirror_watch_dial.rs` (`DialEnv.named: &*parts.named.scope()`)
  - `msg send` path: first move the `SendEnv` → `DialEnv` conversion into a helper in a new `net_send_env.rs` (behaviour-neutral, its own commit). Then `SendEnv` / `SendKit` gain the hub (literals at `net_send.rs:488`, `:581`, `:894` and `tests/messaging_cpace_common/mod.rs:190`), and `NetContext` gets it from `host.rs:231/274` (`net_jobs.rs:68`). `net_send.rs` must end below its current 975 lines.
  - `tests/messaging_host_admission.rs:518` (struct update of `HostParts`)

**Interfaces:**
```rust
pub struct NamedHub { /* Mutex<Arc<NamedScope>>, Mutex<HashMap<Tag, (u64 gen, Vec<(SocketAddrV4, String)>)>>, Mutex<Vec<(String, NameState, LookupNameState)>>, Mutex<HashMap<String, HashSet<InstanceId>>>, lost: Mutex<Vec<SocketAddrV4>>, wake: Option<WakeFn> */ }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum LookupNameState { Pending, NoTunnel, NoAnswer, Answered }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PortState { Off, Listening, Unavailable }
impl NamedHub {
    pub fn disabled() -> Arc<Self>;
    pub fn new(wake: WakeFn) -> Arc<Self>;
    pub fn scope(&self) -> Arc<NamedScope>;                      // cheap clone of the current snapshot
    pub fn set_scope(&self, scope: NamedScope);
    pub fn set_answers(&self, tag: Tag, answers: Vec<(SocketAddrV4, String)>); // bumps the generation of that tag
    pub fn answers_for(&self, tag: &Tag) -> (u64, Vec<(SocketAddrV4, String)>);
    pub fn name_for(&self, addr: SocketAddrV4, tag: &Tag) -> Option<String>;
    pub fn record_proved(&self, name: &str, instance: InstanceId);
    pub fn session_lost(&self, addr: SocketAddrV4);              // queued for the lookup thread's poke
    pub fn take_lost(&self) -> Vec<SocketAddrV4>;
    pub fn set_states(&self, states: Vec<NameStatus>, port: PortState); // wakes the UI only when they changed
    pub fn states(&self) -> (Vec<NameStatus>, PortState);
}
```

- [x] **Step 1: Write failing tests:**
  - hub: setting the scope, answers and states; the generation increments; `set_states` with an unchanged value does not call the wake
  - in `net_send_tests.rs` (the fake net): a directory row whose IP is in the hub's scope is dialled as `Named` through a /32 fake view and the Task 4 test connector (mapped to a loopback listener, so no real 100.x connect); the same row with an empty scope gives `OutsideOwnSubnets`; with a non-/32 source it gives `LeavesTunnel`
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** `App` still uses `ProjectNet::default()` (a disabled hub) until Task 11.
- [x] **Step 4: Run** `cargo test -p noriba-gui messaging` and the cross-target checks.
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `feat(gui): share a process-wide NamedHub through HostParts and dial with its scope (#375)`

### Task 8: Watcher candidates from lookup answers (`Sources::NAMED`)

**Files:**
- Create: `crates/noriba-gui/src/messaging/watch_targets_named.rs`, `watch_targets_named_tests.rs`
- Modify:
  - `watch_targets.rs`: `Sources::NAMED = Sources(16)`; `refresh(..., named: &[SocketAddrV4])` calls into `watch_targets_named::merge`; protection treats `NAMED` like roster or ticketed candidates; update the module doc "four sources" → "five sources"
  - `mirror_watch.rs`: `OwnHost` / `WatchCtx` gain the project `tag` (set in `host.rs` from `project_tag` at `host.rs:207`); each turn reads `parts.named.answers_for(&tag)`
  - `mirror_watch_dial.rs`: on `Ok` → `hub.record_proved(name, session.peer_instance)` when `name_for(addr, tag)` is Some
  - `mirror_watch_client.rs`: the session end is `Drop for Roster` (`mirror_watch_client.rs:88`, which holds `addr`) → `hub.session_lost(addr)`
  - existing `refresh` callers in tests pass `&[]` (51 call sites, 42 of them in `watch_targets_tests.rs`)

**Interfaces:**
```rust
// watch_targets_named.rs
pub(super) fn merge(add: &mut dyn FnMut(SocketAddrV4, Sources, Option<(InstanceId, u32)>), named: &[SocketAddrV4]);
```

- [x] **Step 1: Write failing tests:**
  - a named answer becomes a candidate with the `NAMED` bit
  - the same address coming from mDNS too carries both bits
  - a `NAMED` candidate survives the 256-cap eviction while unprotected mDNS ones go
  - an answer that disappears leaves no new candidate on the next refresh
  - port 0 never arrives (the codec drops it), and a test asserts that `merge` skips port 0 defensively
  - in `mirror_watch_dial_tests.rs`: a proved dial records the instance for the name, and a session end queues the address in `take_lost`
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** Keep `watch_targets.rs` under 900 lines (`wc -l`).
- [x] **Step 4: Run** `cargo test -p noriba-gui watch_targets mirror_watch` and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(gui): add lookup answers as a fifth mirror watcher candidate source (#375)`

### Task 9: `NamedPeers` service: resolve thread and UDP thread 🔐

**Files:**
- Create: `crates/noriba-gui/src/messaging/named/service.rs`, `named/datagram.rs`, `named/service_tests.rs`

**Interfaces:**
```rust
// datagram.rs
pub trait Datagram: Send + Sync {
    fn send_to(&self, buf: &[u8], to: SocketAddrV4) -> io::Result<()>;
    fn recv_from(&self, buf: &mut [u8], timeout: Duration) -> io::Result<Option<(usize, SocketAddrV4)>>;
}
pub struct UdpDatagram(UdpSocket); // bind 0.0.0.0:port via socket2; Windows: SO_EXCLUSIVEADDRUSE through windows::Win32::Networking::WinSock::setsockopt before bind; never SO_REUSEADDR / SO_REUSEPORT
pub trait Bind: Send + Sync { fn bind(&self, port: u16) -> io::Result<Arc<dyn Datagram>>; }
// service.rs
pub struct NamedConfig { pub peers: Vec<String>, pub lookup_port: u16 }
pub struct NamedSeams { pub resolver: Arc<dyn Resolver>, pub net: Arc<dyn NetView>, pub bind: Arc<dyn Bind>, pub own_tags: Arc<dyn Fn() -> Vec<Tag> + Send + Sync>, pub port_of: Arc<dyn Fn(&Tag) -> Option<u16> + Send + Sync> }
pub struct NamedPeers { /* hub, config: Mutex<NamedConfig>, shutdown: Arc<AtomicBool>, threads detached */ }
impl NamedPeers {
    pub fn start(hub: Arc<NamedHub>, config: NamedConfig, seams: NamedSeams) -> Self; // empty peers → no bind, hub states Off
    pub fn reconfigure(&self, config: NamedConfig);   // re-resolves now, rebinds when the port changed, pokes the asker
}
impl Drop for NamedPeers { /* set shutdown; never join (UI thread) */ }
```

Behaviour of the two threads (spec 5.3):

- **Resolve thread:**
  - wakes every 5 s
  - re-resolves at start, on `reconfigure`, every 5 min, on a `WakeDetector` hit, and when the interface IP set changes
  - writes `hub.set_scope`
- **UDP thread:**
  - binds through `seams.bind`, retrying at 5 / 10 / 20 / 60 s while the port is taken (`PortState::Unavailable`)
  - loops on `recv_from(…, 50 ms)` and hands each datagram to `Responder::decide` (with `port_of` = `route::listener_for_tag` in production) or `Asker::accept`
  - each turn:
    - reads `hub.take_lost()` → `poke`
    - computes the targets: scope IPs × `own_tags()` (`route::own_listener_tags` in production), skipping `ThisPc` names and IPs that `route::named_route` does not give as `Named` / `Lan` (state `NoTunnel`)
    - calls `Asker::retain` and `Responder::retain`, and drops the answers of IPs that left the scope from `hub.set_answers`
    - sends `Asker::due`
  - `poke(None)` on a scope change and on the resolve thread's wake signal
  - writes `hub.set_answers` for each tag and `hub.set_states`
  - when the last name is removed: closes the socket (drops the `Datagram`), clears the scope and the answers, and reports `PortState::Off`
- The `Answered` state carries the latest `Route-Refused` reason of that IP, if any (from the guard's route refusal record), for the row's note (spec 5.5).

- [x] **Step 1: Write failing tests** using an in-memory `Datagram` pair (a channel-backed fake that maps `100.120.19.84:41100` ↔ the other service), a fake resolver, a fake /32 `NetView` and `FakeClock`-driven `Instant`s where the logic allows (the threads use real time with shrunk intervals behind `test-support`):
  - empty peers → `bind` is never called and the state is `Off`
  - two services that name each other exchange answers, and each hub has `answers_for(tag)` with the other's port
  - a service that does not name the other gets no answer (`NoAnswer`)
  - the fake view returns a non-/32 source → `NoTunnel` and nothing is sent
  - `bind` fails twice, then succeeds → `Unavailable` and then `Listening`
  - `reconfigure` with a new port rebinds
  - `reconfigure` that removes a name: its answers are dropped and no new query goes to it
  - `reconfigure` to an empty list: the socket closes, the scope and answers empty, `PortState::Off`
  - a scope change (the fake resolver returns a new IP) and a wake signal both trigger an immediate query
  - `Drop` returns at once while a thread is mid-sleep
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** The `test-support` constructor `NamedPeers::start_with_intervals` shrinks the 5 s / 5 min / backoff timers. The settings never do.
- [x] **Step 4: Run** the tests and the cross-target checks (`UdpDatagram` compiles on both OSes; the Windows-only socket option sits under `cfg(windows)`).
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `feat(gui): run the named-peer resolve and lookup threads behind seams (#375)`

### Task 10: End-to-end test without mDNS 🔐

**Files:**
- Create: `crates/noriba-gui/tests/named_peers_e2e.rs`

- [x] **Step 1: Write the failing test.** Two `MessagingHost`s in one process:
  - built with `DiscoveryService::disabled()`, the same project name, and `ProjectNet::with_named(hub_a / hub_b)`
  - the `NetView` gives A `100.68.250.16/32` and B `100.120.19.84/32`; `source_for` returns the own /32 IP for the other's 100.x and `Err` for 127.x (so no `OwnPc` dial through a loopback hint)
  - the `HostParts.connector` (Task 4) maps `100.120.19.84:p` → `127.0.0.1:p` and reports `100.68.250.16` as the local IP (and the mirror image for B); it counts its dials
  - the in-memory `Datagram` links the two `NamedPeers`
  - `port_of` / `own_tags` are injected per service (`|t| (*t == tag).then(|| b_listener_port)`), because `OWN_LISTENERS` is process-wide and would give both services the newest registration of the shared project name
  - each side names the other
  - B joins a terminal; A's directory gets a `Usable` row for B's instance within 10 s, `hub_a.record_proved` holds B's instance, and the connector counted at least one dial to `100.120.19.84`

  Variants:
  - a wrong passcode on B → A stays `Answered` with no row, and A's guard records exactly one bare `BadTag` as the initiator at `100.120.19.84:p` (B's responder-side count is not asserted)
  - B never names A → B stays silent, and A ends `NoAnswer` (a name removed after a session is up does not cut the session, spec 5.4, so this variant starts without the name)
  - A gets its answers first, then A's view switches to a non-/32 source and the session is dropped → no new dial; `Route-Refused: route leaves the tunnel` is in `msg status`
- [x] **Step 2: Run** `cargo test -p noriba-gui --test named_peers_e2e` → fails.
- [x] **Step 3: Implement** any missing wiring found by the test.
- [x] **Step 4: Run** the test 5 times in a row (catches flakes) and the full `cargo test -p noriba-gui`.
- [x] **Step 5: Commit, push, post the review (security)**
  - Commit: `test(gui): named peers reach each other end to end without mDNS through a /32 tunnel (#375)`

### Task 11: `App` owns `NamedPeers`; boot and Save apply `settings.network`

**Files:**
- Modify:
  - `crates/noriba-gui/src/app/lifecycle/mod.rs`: build `NamedHub::new(wake)` and `NamedPeers::start(..., settings.network.clone().sanitized())` at boot, off the UI thread's critical path (`start` only spawns)
  - `app/messaging.rs:548`: `entry(pid).or_insert_with(|| ProjectNet::with_named(self.named_hub.clone()))`
  - `app/boot.rs`: `settings.network = settings.network.sanitized()` right after the settings load, so invalid names never reach the tab or the threads (spec 5.1)
  - `app/modal_ops.rs`: the Settings commit block calls `self.named_peers.reconfigure(...)` when `network_to_commit()` differs from `self.settings.network`
  - an empty peer list starts no threads at all (so `App` tests spawn nothing)
- Create: `crates/noriba-gui/src/app/named_status.rs`: `fn named_status_view(&self) -> Vec<NamedRowView>`, which combines `hub.states()` with every project's `Directory` `Usable` instances → `Connected (n projects)`
- Test: `crates/noriba-gui/tests/settings_persistence.rs` (a `[network]` round trip through Save), plus a unit test of `named_status_view` on `AppState`-level data (memory: `App::new` cannot be built in `cargo test`; put the combine logic in a pure function `combine(states, usable_by_project) -> Vec<NamedRowView>` and test that)

- [x] **Step 1: Write failing tests:**
  - `combine` maps proved instances that are `Usable` in 2 projects to `Connected(2)`
  - `Answered` with no `Usable` row stays `Answered`
  - `ThisPc`, `NotFound` and `NoTunnel` pass through
  - persistence: a saved `[network]` loads back sanitized
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** When the Settings modal is open on the Network tab, the hub's wake marks the modal dirty (the same path as other modal redraws).
- [x] **Step 4: Run** the tests and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(gui): start named peers from settings and reconfigure them on Save (#375)`

---

## Phase 2: Network tab UI

### Task 12: Gallery mockup of the Network tab

**Files:**
- Create: `crates/noriba-gallery/src/viewer/modal_sections/terminal_settings_network.rs`
- Modify: `modal_sections/mod.rs`, `settings_tabs.rs` (a 5th tab label), `modal_sections/tests.rs`

- [x] **Step 1: Write a failing test**: the gallery section list contains "Settings — Network", and the tab strip draws 5 labels without overlap at the modal's minimum width.
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement the mockup** (spec 5.6):
  - a list with one row per state: Looking up / Name not found / This PC / Not through a tunnel / No answer / Found, not connected / Connected (2 projects), each with its resolved IPs in small text and a ✕ button
  - an unsaved row ("Not saved")
  - the field + Add, with a validation error shown under it
  - the Lookup port field with `Listening` / `In use`
  - Cancel / Save
- [x] **Step 4: Run** `cargo run -p noriba-gallery` and look at both themes (Light / Dark). Run `cargo xtask qa bless` only for the new baselines (memory: `qa bless --help` blesses; check hashes outside the repo).
- [x] **Step 5: Commit, push, post the review.** Ask 洋一郎さん to look at the mockup screenshot in the PR before Task 13.
  - Commit: `feat(gallery): add the Network settings tab mockup with every peer state (#375)`

### Task 13: Network tab state and input

**Files:**
- Create: `crates/noriba-gui/src/state/modal/terminal_settings/network.rs`
- Modify:
  - `terminal_settings/mod.rs`: `TerminalSettingsFocus` gains `PeerList, PeerRemove(u8), PeerField, PeerAdd, LookupPort`; the state holds a `NetworkTabState`; `network_to_commit()`. `with_network(...)` is an `impl` block in `terminal_settings/network.rs`, not in `state/modal/mod.rs` (989 lines)
  - `tabs.rs`: `SettingsTab::Network` appended to `ALL`, label "Network", focus order per spec 5.6
  - `input.rs`: route keys to `network.rs`
  - `app/modal_ops.rs`: `.with_network(self.settings.network.clone())` when the modal opens
- Test: `crates/noriba-gui/tests/settings_tabs.rs`; create `tests/modal_terminal_settings_network.rs`. Update the tests that #169 (8dd8a128) also had to touch: `modal_terminal_settings_browser.rs:99` (the tab labels), `mouse_clipboard_router.rs:554` (the Ctrl+Shift+Tab wrap), `modal_terminal_settings.rs`

**Interfaces:**
```rust
pub struct NetworkTabState { pub peers: Vec<String>, pub saved: Vec<String>, pub field: TextField, pub port_field: TextField, pub error: Option<PeerNameError>, pub selected: Option<usize> }
impl NetworkTabState {
    pub fn add_from_field(&mut self) -> bool;     // validate_peer_name; on error keeps the text and sets `error`
    pub fn remove(&mut self, i: usize);
    pub fn port(&self) -> Option<u16>;            // None while the field is invalid; Save is disabled then
    pub fn to_commit(&self) -> NetworkSettings;
}
```

- [x] **Step 1: Write failing tests:**
  - the five tab labels fit the 540-wide modal (`state/modal/mod.rs` `(540.0, 600.0)`) without overlap, measured in the GUI layout too, not only in the gallery
  - Tab / Shift+Tab order on the Network tab
  - Left / Right on the strip reaches Network and wraps
  - Enter in the field adds, and a bad name shows the error and adds nothing
  - Delete on a selected row, or activating ✕, removes the row
  - a port of 80 disables Save
  - Cancel leaves `settings.network` unchanged; Save commits it
  - (spec v4) with 12 names the list keeps 8 visible rows; selecting row 10 by keyboard scrolls it into view; the wheel and the scroll offset clamp at both ends
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement.** Keep `input.rs` and `mod.rs` under 1,000 lines.
- [x] **Step 4: Run** the tests and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(gui): add the Network settings tab state, focus order and input (#375)`

### Task 14: Network tab drawing, widget ids and live states

**Files:**
- Create: `crates/noriba-gui/src/widget_tree/draw/settings_network.rs`
- Modify: `widget_tree/draw/terminal_settings.rs` (dispatch), `widget_tree/draw/modal.rs`, `state/modal/view_build.rs`, `widget_id.rs` (`ModalNetworkPeerRemove(u8)`, `ModalNetworkPeerAdd`, …), `widget_tree/node.rs`, `app/widget_dispatch.rs`, `dispatch.rs`
- Test: `crates/noriba-gui/tests/pixel_snapshots.rs` (Network tab, light and dark), `tests/modal_terminal_settings_network.rs` (clicking ✕ / Add by widget id)

- [x] **Step 1: Write failing tests:**
  - clicking the ✕ of row 1 removes it
  - clicking Add adds the field's text
  - each row shows the state text from `named_status_view`, or "Not saved" when the name is not in `saved`
  - pixel snapshots match the gallery look
  - (spec v4) with more than 8 names the list clips to its frame, shows a scrollbar, scrolls by the wheel and by dragging the scrollbar (the Terminal tab's font / scheme list pattern)
- [x] **Step 2: Run** → fails.
- [x] **Step 3: Implement** to match the Task 12 mockup.
  - (user request 2026-12-13) The gallery must show every look of the real tab: add a third Network section with 12 names, scrolled part-way, with the scrollbar visible (spec v4), and keep the gallery mockup in step with any drawing change made here. Render the gallery PNGs (light / dark) for the user before the review.
- [x] **Step 4: Run** the tests, `cargo xtask qa run --gates lint,build,test` and the cross-target checks.
- [x] **Step 5: Commit, push, post the review**
  - Commit: `feat(gui): draw the Network settings tab with live peer states (#375)`

---

## Phase 3: Docs, decisions and QA

### Task 15: ADR 0040, later-change notes, invariants, module docs

**Files:**
- Create: `docs/adr/0040-named-peers-lookup-port-and-tunnel-scope.md` (English, the README format, links the spec)
- Modify:
  - `docs/adr/README.md` (index)
  - ADRs 0021, 0038 and 0039 ("Later changes"; 0038 also gets the out-of-scope list: subnet routers and TCP-terminating VPNs, for named peers too)
  - `.agents/rules/invariants.md` §13: "Endpoint Binding & Route Check" gains the `Named` / `LeavesTunnel` rule, and "Discovery Registration & Browsing" gains the lookup. Add a new bullet "Named Peers & Lookup" covering: the responder answers only scope IPs, the token bucket, no bind with an empty list, answers smaller than queries, no `Hello` hint widening.
  - `docs/architecture.md` (threads: the resolve and lookup threads)
  - the `CLAUDE.md` invariant count, if it changes

- [x] **Step 1:** Write the ADR. Cover the decision, the rejected options A / C, the `CI_LAN` reuse, and the /32 tunnel rule with the CGNAT reasoning.
- [x] **Step 2:** Update the other docs.
- [x] **Step 3:** Commit and push.
  - Commit: `docs: add ADR 0040 for named peers and amend invariants (#375)`

### Task 16: User guide (en / ja)

**Files:**
- Modify: `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md`

- [x] **Step 1:** Add a section "Using noriba over Tailscale" covering:
  - install Tailscale on both PCs
  - put the full MagicDNS names (`home-pc.<tailnet>.ts.net`) or the `100.x` addresses in Settings > Network on each PC, including the PC itself (it shows "This PC")
  - use the same lookup port everywhere
  - Windows: the Tailscale network is Private; if noriba was allowed only on Public, allow it on Private too
  - macOS: nothing extra; security software such as ESET can block an unsigned build
  - what each status means
- [x] **Step 2:** Extend §2 Requirements and §10 Troubleshooting (`Route-Refused: route leaves the tunnel`, `NoAnswer` checklist, subnet routers not supported). Add a developer note: a `NORIBA_DEV_PROFILE` build on another lookup port is not found by the other PCs.
- [x] **Step 3:** Commit and push.
  - Commit: `docs: add a guide section on using messaging over Tailscale (#375)`

### Task 17: QA manifest items

**Files:**
- Modify: `docs/qa/messaging.toml` (MSG-150 onward), `docs/qa/persistence.toml` (the `[network]` round trip)

- [x] **Step 1:** Use the `noriba-qa-manifest` skill. Each claim of spec §4 and §5 gets an item whose proof is a test from Tasks 1–14.
- [x] **Step 2:** Add manual items for two real PCs over Tailscale:
  - `msg list` / `send` / roles
  - the remote terminal view
  - sleep and wake
  - one side restarting (a new port is found within 60 s)
  - Tailscale stopped → "Not through a tunnel", then started → "Connected"
  - macOS: whether the Local Network permission (`NSLocalNetworkUsageDescription`) is asked for or needed on utun (spec 5.8)
- [x] **Step 3:** Run `cargo xtask qa lint` → passes.
- [x] **Step 4:** Commit and push.
  - Commit: `docs(qa): register named peer claims (#375)`

### Task 18: Whole-branch verification

- [ ] **Step 1:** `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac` (the Mac side on the Mac).
- [ ] **Step 2:** `cargo test --workspace`; sum the results with awk over `^test result:` (memory).
- [ ] **Step 3:** `cargo tree -p noriba-gui -e features --no-default-features` and the release profile show that `test-support` is off.
- [ ] **Step 4:** `wc -l` on every touched file; none over ~1,000.
- [ ] **Step 5:** Run the whole-branch code review and the security review (Claude subagent + another model's tab, as in #357), and post the verdicts to the PR. Then hand over to `noriba-doc-sync`.

---

## Phase 4: Spec v7: a tagless probe, and per-project peer status beside the project

Spec v7 (bd0147fc), §4 items 9–10, §5.2, §5.3, §5.5, §5.6, §5.9, §6. The user decided (2026-12-14):
- B: per-project status sits beside the project
- 3: the Edit project modal plus a sidebar mark
- a: a tagless probe
- i: the mark only when something needs fixing
- α: named PCs and LAN (mDNS) PCs
- x: passcode mismatch is shown apart from other failures
- P: the work stays in PR #378

Security Review: Required again for Tasks 19–21 (the probe, the responder, the outcome record).

### Task 19: Probe and probe answer in the lookup codec and the pure responder / asker 🔐

**Files:**
- Modify: `crates/noriba-messaging/src/lookup.rs` (`KIND_PROBE` 0x03 / `KIND_PROBE_ANSWER` 0x04, encode / decode, a `kind_of(&[u8])` helper), `crates/noriba-messaging/src/lookup_peer.rs` (`Responder::decide` answers a probe; `Asker` tracks probe nonces; `AskerEvent::ProbeAnswered`)
- Test: in the same files' test modules

- [ ] **Step 1: Write failing tests:**
  - probe = 96 bytes, kind 0x03, the tag all zero
  - probe answer = 48 bytes, kind 0x04, the tag and the port all zero, smaller than the probe
  - a probe answer is not accepted as an answer, and vice versa
  - the responder answers a probe only from a `NamedScope` IP, spends the same token bucket and needs no own tag
  - the asker accepts a probe answer only from the asked IP:lookup port with the matching nonce
- [ ] **Step 2: Run** → fails. **Step 3: Implement.** **Step 4: Run** `cargo test -p noriba-messaging`, check-win / check-mac.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(messaging): add a tagless lookup probe and its answer (#375)`

### Task 20: The lookup thread probes every named IP and publishes the PC and per-tag states 🔐

**Files:**
- Modify: `crates/noriba-gui/src/messaging/named/lookup_thread.rs` (`handle` switches on kind as well as length; the probe is sent per IP under the same route check, pacing and back-off; `NotThere` per (name, tag)), `named/hub.rs` (`NameStatus` gains the PC state `Probing / NoAnswer / Reachable` and `tags: Vec<(Tag, TagLookup)>` with `Answered / NotThere / Pending`), `app/named_status.rs` (`NamedRowState` becomes the PC layer only: `Resolving, NotFound, ThisPc, NoTunnel, Probing, NoAnswer, Reachable`)
- Test: `named/service_tests.rs`, `named/lookup_thread` tests, `app/named_status.rs` tests

- [ ] **Step 1: Write failing tests:**
  - with no own tags, a resolved routable name gets probes and turns `Reachable` when answered, `NoAnswer` after 2 silent probes (the "Looking up forever" bug of 2026-12-14)
  - a probe from outside the scope gets no answer
  - a probe is not sent when the route check fails
  - with the probe answered and one tag unanswered twice, that (name, tag) is `NotThere`, and the other answered tag is `Answered`
  - the old `Answered` / `Connected(n)` row states are gone from the Network tab
- [ ] **Step 2–4:** Run → fails; implement; run `cargo test -p noriba-gui` (lib + `named_peers_e2e`), check-win / check-mac. Keep `lookup_thread.rs` under 1,000 lines; split the probe part into its own file if needed.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gui): probe named PCs without a project and split the PC state from per-tag states (#375)`

### Task 21: Each host keeps the last handshake outcome per address 🔐

**Files:**
- Create: `crates/noriba-gui/src/messaging/link_outcomes.rs` (`LinkOutcome { kind: OutcomeKind, at: Instant }`, `OutcomeKind::{Proved, BadTag, NoBudget, Paused, Refused, Unreachable, Silent, RouteRefused(RouteError), Other}`, a table keyed by `SocketAddrV4`, capped at 256, with a "consecutive failures" count)
- Modify: `mirror_watch_dial.rs` (record before `classify_failure` folds the result into `DialEnd`), `dial_step.rs` if the error kind is needed there, the host's shared state so the App can read a snapshot without blocking
- Test: `link_outcomes.rs` tests; one watcher-level test

- [ ] **Step 1: Write failing tests:**
  - `BadTag` → `BadTag`, `NoBudget` / `Paused` → their kinds
  - a later success resets the failure count
  - the 257th address evicts the oldest
  - a rebuilt host starts empty
  - no bytes or keys are stored (type-level: only the enums and `Instant`)
- [ ] **Step 2–4:** Run → fails; implement; run the tests, check-win / check-mac.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gui): keep the last handshake outcome per address for each project host (#375)`

### Task 22: Build the per-project peer list (`PeerLink`) and the sidebar mark condition

**Files:**
- Create: `crates/noriba-gui/src/app/peer_links.rs` (pure: `fn peer_links(project, named: &[NameStatus], proved, directory, mdns: &[DiscoveredPeer], outcomes) -> Vec<PeerLinkRow>`; `fn needs_attention(&[PeerLinkRow]) -> bool`)
- Test: `peer_links.rs` tests (`AppState`-level, no `App::new`)

- [ ] **Step 1: Write failing tests** (spec 5.5 project layer, 5.9):
  - a named PC that is not `Reachable` passes the PC state through, dimmed
  - a reachable PC whose tag is `NotThere` → `NotThere`
  - an answered address with `BadTag` → `PasscodeMismatch`
  - `NoBudget` → `CannotConnect("waiting after too many tries")`
  - a proved, live instance → `Connected`
  - an mDNS peer advertising this project's tag is listed by its TXT `host` with "on this LAN"
  - a named row and an mDNS row merge after a handshake proves them the same PC
  - `needs_attention` is true for `PasscodeMismatch`, true for `CannotConnect` only after 2 consecutive failures, false for `NotThere` and for PC-layer states
- [ ] **Step 2–4:** Run → fails; implement; run, check-win / check-mac.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gui): build each project's peer links and its attention mark (#375)`

### Task 23: Gallery mockups for spec v7

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/modal_sections/terminal_settings_network.rs` (the PC-layer states: Looking up / Name not found / This PC / Not through a tunnel / Checking / No answer / Reachable)
- Modify: `modal_sections/mod.rs` (an "Edit project" section: 4 project-layer states, the dimmed PC-layer row, the empty list, a scrolled list)
- Modify: `widgets/project_rail.rs` and `widgets/sidebar_panel.rs` (a ⚠ mark on a rail tile and after the panel heading; the gallery's sidebar section shows both)
- Test: `modal_sections/tests.rs`, gallery widget tests

- [ ] **Step 1: Write failing tests:**
  - the section list has "Edit project — Other PCs" (and its variants)
  - the ⚠ on a rail tile does not overlap the waiting / error / done marks
  - the heading ⚠ leaves the name truncation intact
- [ ] **Step 2–3:** Run → fails; implement (spec 5.5, 5.6, 5.9 mockup).
- [ ] **Step 4:** Render the gallery PNGs (light / dark) into the scratchpad and show them to 洋一郎さん. **Wait for his OK on the look before Task 24.** Do not bless yet.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gallery): mock up per-project peer status, the Edit project list and the sidebar mark (#375)`

### Task 24: Network tab PC states and the Edit project modal in the GUI

**Files:**
- Modify: `state/modal/terminal_settings/network.rs` and `widget_tree/draw/settings_network.rs` (the PC-layer states)
- Modify: `state/modal/mod.rs` (`RenameProject` → title "Edit project", larger size, a `PeerListState` with scroll; keep `mod.rs` under 1,000 lines: the new state goes in `state/modal/project_peers.rs`)
- Modify: `widget_tree/draw/modal.rs` (or a new `widget_tree/draw/project_peers.rs`), `widget_id.rs` (`ModalProjectPeerRow(u8)`), `app/modal_ops.rs` (live rows on each paint while the modal is open; repaint when they change)
- Test: `tests/modal_project_peers.rs`, `tests/pixel_snapshots.rs` (the Edit project scenes, light / dark), the existing rename / passcode tests

- [ ] **Step 1: Write failing tests:**
  - focus order `Name → Passcode → PeerList → Cancel → Save`
  - rows come from `peer_links`
  - the empty-list text
  - more than 4 rows scroll inside the frame (wheel, scrollbar drag, keyboard)
  - the New project modal has no list
  - rename / passcode save still work
  - the Network tab shows `● Reachable` / `◌ Checking…` and no `Connected`
- [ ] **Step 2–4:** Run → fails; implement to match the Task 23 mockups; run the tests, `cargo xtask qa run --gates lint,build,test`, check-win / check-mac.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gui): show per-project peer status in the Edit project modal and PC reachability in the Network tab (#375)`

### Task 25: The sidebar ⚠ mark

**Files:**
- Modify: `widget_tree/build.rs` and `widget_tree/node.rs` (`RailTileRow` and the panel heading carry `needs_attention`), the draw code, `widget_id.rs` (`SidebarHeadingAttention`), `app/widget_dispatch.rs` (click → open the Edit project modal of that project), the tile tooltip text
- Test: sidebar / rail tests, `tests/pixel_snapshots.rs` (a tile and a heading with the mark)

- [ ] **Step 1: Write failing tests:**
  - the mark appears only when `needs_attention`
  - clicking the heading mark opens Edit project for that project
  - the tile tooltip reads "1 PC can't connect — open the project to see why" (and the plural)
  - the collapsed sidebar still shows the tile mark
- [ ] **Step 2–4:** Run → fails; implement; run, check-win / check-mac.
- [ ] **Step 5: Commit, push, post the review.** Commit: `feat(gui): mark a project in the sidebar when one of its PCs cannot connect (#375)`

### Task 26: End-to-end tests for spec v7 🔐

**Files:**
- Modify: `crates/noriba-gui/tests/named_peers_e2e.rs`

- [ ] **Step 1: Write failing tests** (spec §6, v7):
  - two hosts with different passcodes → the project layer `PasscodeMismatch` and `needs_attention`
  - a project the other side lacks → `NotThere`
  - no project with a passcode on one side → its Network row is still `Reachable`
- [ ] **Step 2–4:** Run → fails or passes as each feature lands; fix what fails; run the e2e suite.
- [ ] **Step 5: Commit, push, post the review.** Commit: `test(gui): end-to-end checks for the probe and per-project peer status (#375)`

### Task 27: Docs and QA for spec v7

**Files:**
- Modify: ADR 0040 (the probe and the two status layers in its body; it ships in this PR), `.agents/rules/invariants.md` §13 (the probe answers only the named scope; outcome records hold kinds only), `docs/architecture.md`
- Modify: `docs/guide/{en,ja}/messaging.md` §9 and Troubleshooting (Reachable vs Connected, where to see per-project status, the ⚠ mark, "Passcode doesn't match?")
- Modify: `docs/qa/messaging.toml` (retitle the MSG items that named Connected / Found, not connected; add items for Tasks 19–26), `README.md` if a line names the Network tab's Connected
- Modify: `skills/noriba-messaging/SKILL.md` if it describes the Network tab states

- [ ] **Step 1:** Use `noriba-qa-manifest` for the items. **Step 2:** `cargo xtask qa lint` passes. **Step 3:** Commit and push. Commit: `docs: describe the probe and per-project peer status (#375)`

### Task 28: Whole-branch verification for spec v7

- [ ] **Step 1:** fmt, check-win, check-mac, lib-only clippy for both targets, `cargo test --workspace` (sum with awk), `wc -l` on touched files.
- [ ] **Step 2:** Security review of Tasks 19–21 and the v7 diff (Claude subagent + agy tab). Then the whole-branch review of the v7 diff.
- [ ] **Step 3:** Ask 洋一郎さん before `cargo xtask qa bless` (the Network tab, Edit project and sidebar scenes change), check hashes, view the changed baselines.
- [ ] **Step 4:** Update the PR body and hand over to `noriba-doc-sync` again.
