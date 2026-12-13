# CPace Handshake, Tickets and Authenticated Directory Implementation Plan (#357 foundation)

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the HMAC messaging handshake with an own CPace (draft-21, ristretto255 + SHA-512) plus key confirmation and tickets, build the peer list from authenticated mirror connections, deliver same-noriba messages in-process, and enforce a passcode policy, so that the LAN messaging is safe to extend with a relay later.

**Architecture:** `noriba-messaging` gains pure, testable layers: `cpace.rs` (CPace), `handshake.rs` + `ticket.rs` (wire format, key schedule, tags, ticket proofs, replay window, `initiate` / `respond` behind an `AdmissionPolicy` trait), `frame.rs` (direction keys + counter nonces, length caps) and `route.rs` (address scope, longest-prefix route check, dialling). `noriba-gui` owns all policy and state per project for the app's lifetime: `messaging/guard/` (budgets, settlement, tickets table, backoff, attempt stop, hints, epoch, notification counts), `admission.rs` (pre-msg1 slots, reserve, two-tier handshake slots), `directory.rs` (authenticated roster) and `watch_targets.rs` (mirror dial candidates). `noriba-config` gets `passcode_policy.rs`. The four ~900-line messaging files are split first, behaviour-neutrally.

**Tech Stack:** Rust 1.98.1; new deps `curve25519-dalek 4.1` (features `zeroize`, `rand_core`), `if-addrs 0.15` and `socket2 0.6` (both already in `Cargo.lock` through `mdns-sd`), `unicode-normalization 0.1`, `rand 0.8` and `zeroize 1` in `noriba-config`; `zeroize 1` in `noriba-gui`; dev-deps `pakery-cpace` / `pakery-crypto` / `pakery-core` `=0.6.2`. Existing `sha2 0.10`, `hmac 0.12`, `hkdf 0.12`, `chacha20poly1305 0.10`, `zeroize 1`, `postcard 1`.

**Spec:** [`docs/superpowers/specs/2026-12-09-noriba-issue357-cpace-handshake-design.md`](../specs/2026-12-09-noriba-issue357-cpace-handshake-design.md) (approved, e570ccf2)

**Security Review:** Required (Areas: P2P crypto — CPace, key schedule, tickets, frames, secret lifetimes; mDNS discovery; messaging roster, destination choice and delivery; admission and budgets; OS notifications; project passcode policy). Audit criteria = spec §4 items 1–13. Every task that touches these areas gets a security-focused review verdict posted to the PR (not only a code review).

**Issue:** #357 — this PR is the foundation only (the relay comes in a later spec). Commit messages end with `(#357)`; the PR body starts with `Part of #357.` (never `Closes`, the relay remains).

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. No OS-specific code is expected except where noted; both `cargo check-win` and `cargo check-mac` pass with zero warnings; `cargo fmt --all --check`.
- Single-line English commit messages and English comments; keep existing comments and doc comments.
- Source file size limit: ~1,000 lines including in-file tests (#77). `host.rs` (906), `mirror_watch.rs` (921), `mirror_publish.rs` (915), `discovery.rs` (903) are split in Task 1 before any change. `state/modal/mod.rs` (961) and `app/modal_ops.rs` (865) get no new logic (call `passcode_policy` only). New modules carry their tests in sibling `*_tests.rs` / `tests/` files when they would pass ~700 lines.
- Hermetic tests: network tests use `127.0.0.1` with ephemeral ports and an injected `NetView` (interface table + route source); no test reads the real credential store, settings or workspace; wall-clock and `Instant` go through an injected `Clock`; budgets, slot counts and deadlines are shrunk only through constructors gated by `#[cfg(any(test, feature = "test-support"))]`, never through settings. `noriba-gui` gets a `test-support` cargo feature (off by default) that its own integration tests enable through `[dev-dependencies] noriba-gui = { path = ".", features = ["test-support"] }` (added in Task 13); `FakeClock`, the shrunk-limit constructors and the `ProjectGuard` / `Admission` test builders live behind it. The release build must not enable it (`cargo tree -p noriba-gui -e features` checked in Task 29). The handshake endpoint override in `noriba-messaging` stays `#[cfg(test)]` only.
- No `#[allow(dead_code)]`: each new piece is wired in the task that adds it, or is `pub` crate surface exercised by tests.
- Secrets: `Zeroizing` for scalar, generator, K, ISK, confirmation keys, direction keys, ticket secrets and the scalar seed; no `Debug` that prints secrets; logs carry error kinds only. `MessagingHost` and `messaging/startup.rs` hold the passcode as `Zeroizing<String>`.
- Explicit endpoint addresses can be passed to the handshake only under `#[cfg(test)]`.
- Rebuild of `target/` on Windows: before Gate-like full runs check free space on C: (memory: target/debug fills the disk); never stop 洋一郎さん's `noriba.exe`; kill only stray test binaries by test name.
- Provisional release: `introduced = "v0.14.0"` in QA items (the release gate fixes the number).

### Refinements to the spec recorded here (tell 洋一郎さん in the PR)

1. **Route check module.** The spec puts the scope and route check under 5.4 / `watch_targets.rs`; it must also run for `msg send`, so it lives in `noriba-messaging/src/route.rs` and is used by both. `if-addrs` is the interface source (prefix length per IPv4 address); it is added to ADR 0038 as an adopted dependency.
2. **`handshake_guard.rs` becomes `messaging/guard/`** (`mod.rs`, `budget.rs`, `tickets.rs`, `backoff.rs`, `notify.rs`) to stay under the size limit; same responsibilities as spec 5.7.
3. **Reviewer notes after the last review (review-v10c, Claude, non-blocking):**
   - N1: a VPN adapter whose own prefix equals or is more specific than the LAN's passes the longest-prefix check; recorded as out of LAN scope next to NAT in ADR 0038 and `invariants.md` (no code).
   - N2: "finish writing Hello + roster, then commit" and "replace the pending connection of the same instance" run under the same subscriber-table lock; a pending connection that already finished writing commits first and the newer one then replaces it as an ordinary replacement (Task 22).
   - N3: a connection the peer closes (EOF / RST) **before any msg1 byte** is closed without a stall strike for the first 4 such closes per IP in 10 s; further ones count as stalls (so connect-and-close loops still meet backoff). A connection that holds its pre-msg1 slot to the 1 s deadline, or sends a partial msg1, is always a stall. The initiator closes a route-mismatch connection with `SO_LINGER 0` (RST) (Tasks 6, 7 and 15).
   - N4: `msg status` uses distinct reasons: `route leaves the LAN` and `network interface list unavailable` (Task 25).
4. **Policy objects split in two.** The spec names one trait `AdmissionPolicy`. The plan uses `TicketPolicy` (per project: ticket lookup, window, used marks, epoch) and a per-connection `ResponderGate` (owns the connection's pre-msg1 slot and swaps it for a handshake slot plus the receive-budget hold under one lock, spec 5.7 "2 段の枠"). Same responsibilities, no state in `noriba-messaging`.
5. **Failures carry their context.** `initiate` / `respond` return `HandshakeFailure { error, ticketed, stage, tags_verified }` so the caller can settle backoff and notifications exactly as spec 5.7 says (ticketed `Abandoned` / `BadTag` add no backoff and are not counted; EOF before any msg1 byte is not a stall; a valid CPace before `SelfPeer` / `WrongPeer` still clears the source backoff).
6. **Every state update carries the credential epoch** it was produced under (`Session.epoch`, `PendingTicket.epoch`, and an `epoch` argument on every `ProjectGuard` update); updates of another epoch are dropped (spec 5.7 "状態の更新はすべて世代つきで").
7. **Two hint tables.** The reserve hint (spec 5.7: IP of any full CPace in either direction and kind; lives while a mirror with that IP is alive, else 24 h after the last mirror or the last CPace) and the dial hint (spec 5.4: inbound mirror IP + `Hello.listen_port`, in dial scope, ≤ 4 per peer) are separate tables in `guard/`. Verified listener addresses (cap 128, kept while the peer's tickets live) are also per-project `guard/` state, so `msg send` and the watcher share them.
8. **Interim states on the branch.** Between Task 9b and Task 23b, `msg send` dials mDNS candidates with `expect = None` (no directory yet); between Task 9b and Task 20b the hosts use an `OpenPolicy` with no tickets and open gates. Neither state is ever released (the release gate runs on the finished branch). Because `OpenPolicy` has no guessing limits, **branch builds between Task 9b and Task 20b must run only with a throwaway passcode** (stated in the PR body too).
9. **`passcode_policy::check` returns `Result<PolicyVerdict, PolicyError>`** (`NoPasscode` / `Ok`) instead of `Result<(), PolicyError>`, so the empty case is not a separate API.
10. **Legacy nonce wording.** Spec §6 says an old version's nonce never gives `Rejected`; spec 5.2 allows it with probability 2^-40 (`NRB2 0x03`) and says the bare try then ends in `Io`. A legacy server writes a fresh random nonce on every connection, so the bare try ends in `Protocol` (`Io` only on the 2^-32 `NRB2 0x01` accident). The plan tests that this path is harmless (no `BadTag`, no count, no notification, no stop).
11. **Frame constructors stay `pub`** (the test peer in `mirror_test_client.rs` and integration tests build frames directly); `DirectionKeys` / `derive_direction_keys` are removed as the spec says.
12. **`offer_plan` takes its (up to 4) counters at once** under the lock; an unused counter leaves a harmless gap in the receiver's window.
13. **`msg send` is composed in `noriba-gui`.** `noriba-messaging` offers `dial_lan`, `initiate` and `send_over`; `net_jobs.rs` runs `dial_lan` → `Registry::register` → `initiate` → epoch check → `send_over`, so every transport of every kind is registered before its first I/O and checks the epoch before each body / input / seen write (spec 5.7 "書き込みの区切り"; plan review B1).
14. **Every transport registers.** Inbound host connections (Task 20b), watcher streams (Task 21b), subscriber streams (Task 22) and `msg send` streams (Task 23b) register with the project's `Registry` before the first read or write and check `current(mark)` before every write.
15. **`sid` is 16 bytes.** Spec 5.1 fixes `sid` at 16 random bytes, so the length sweep of spec §6 ("いろいろな長さの prs / ci / sid / AD") covers prs, ci and AD only (Task 3).
16. **The responder reports its own refusal as `Rejected`.** Spec 5.2 lists `Rejected` for the initiator only; the responder returns `HandshakeError::Rejected` (ticketed) when it refuses an offer, because `Refused` would add backoff and a refusal must add nothing. The variant's doc and its side-neutral `Display` ("ticket offer refused") say so (Tasks 8, 9a, 15).
17. **A well-formed message target** is a 36-character hyphenated UUID `target_id` and a `target_role` that is absent or passes `discovery::validate_role` (invariants "Role Shape & Validation"); `receive_message` drops anything else before it is queued (Task 9a).
18. **`Unknown` and the next peer.** From Task 9b until Task 23c a role send without `--all` can still move on to the next peer and the #40 retry after an uncertain send; Task 23c stops it (spec §4 item 11). Listed with the other interim states in the PR body.

---

## Phase 0: Make room

### Task 1: Split the four ~900-line messaging files + Draft PR

**Files:**
- `crates/noriba-gui/src/messaging/host.rs` → move `NetContext` / `NetJob` / `NetReply` / `deliver_plan` / `send_can_stop` / `select_targets` / `candidate_addrs` / `plan_deliveries` / `deliver_first_reachable` / `format_peer_table` into `messaging/net_jobs.rs` (re-exported from `host.rs` with `pub use` so callers do not change); `InflightSlot` + `serve_peer` into `messaging/host_serve.rs`.
- `crates/noriba-gui/src/messaging/mirror_watch.rs` → `run_client` / `read_loop` / `write_loop` / `next_frame` / `apply_terminal_list` into `messaging/mirror_watch_client.rs`.
- `crates/noriba-gui/src/messaging/mirror_publish.rs` → `serve_subscriber` / `read_loop` / `write_loop` / `take_batch` / `coalesce_screens` / `screen_frame` into `messaging/mirror_publish_serve.rs`; move the in-file `mod tests` to `messaging/mirror_publish_tests.rs`.
- `crates/noriba-messaging/src/discovery.rs` → move the in-file `mod tests` to `discovery_tests.rs` (`#[cfg(test)] #[path = "discovery_tests.rs"] mod tests;`).

**Interfaces:** none change (pure moves; visibility widened only to `pub(super)` / `pub(crate)` where a moved item is used across the new files).

- [x] **Step 1: Baseline**: `cargo test -p noriba-messaging -p noriba-gui -q 2>&1 | awk '/^test result:/'` and keep the counts.
- [x] **Step 2: Move code** exactly (no edits beyond `use` lines and visibility). Keep doc comments with their items.
- [x] **Step 3: Check** every file is ≤ ~700 lines after the move (`wc -l`) so later tasks have room.
- [x] **Step 4: Run** the same tests (counts identical), `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 5: Commit and create the Draft PR**
  Commit: `refactor(messaging): split host, mirror watch, mirror publish and discovery before the CPace change (#357)`
  Push: `git push -u origin feature/issue-357-relay`
  Draft PR: `gh pr create --draft --title "Messaging: CPace handshake, tickets and an authenticated peer list (#357 foundation)" --body "Part of #357. ..."` (body: spec link, plan link, task checklist, the refinements above, "Security Review: Required").

---

## Phase 1: `noriba-messaging` crypto core

### Task 2: CPace (draft-21 vectors)

**Files:**
- Create: `crates/noriba-messaging/src/cpace.rs`, `crates/noriba-messaging/src/cpace/tests.rs`
- Modify: `crates/noriba-messaging/Cargo.toml` (`curve25519-dalek = { version = "4.1", features = ["zeroize", "rand_core"] }`), `src/lib.rs` (`pub mod cpace;`)

**Interfaces:**
```rust
pub const DSI: &[u8] = b"CPaceRistretto255";
pub const DSI_ISK: &[u8] = b"CPaceRistretto255_ISK";
pub const CI_LAN: &[u8] = b"noriba-cpace-lan/v1";
/// 64-byte intermediate shared secret, wiped on drop. No Debug output.
pub struct Isk(Zeroizing<[u8; 64]>);
impl Isk { pub fn as_bytes(&self) -> &[u8; 64]; }
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CpaceError { #[error("invalid point")] InvalidPoint, #[error("identity generator")] IdentityGenerator, #[error("identity shared point")] IdentityK }
pub struct Initiator { /* scalar: Zeroizing<Scalar>, ya: [u8; 32], ad_a, sid */ }
impl Initiator {
    pub fn start(prs: &[u8], ci: &[u8], sid: &[u8; 16], ad_a: &[u8]) -> Result<([u8; 32], Initiator), CpaceError>;
    pub fn finish(self, yb: &[u8], ad_b: &[u8]) -> Result<Isk, CpaceError>;
}
pub struct Responder;
impl Responder {
    pub fn respond(ya: &[u8], prs: &[u8], ci: &[u8], sid: &[u8; 16], ad_a: &[u8], ad_b: &[u8]) -> Result<([u8; 32], Isk), CpaceError>;
}
// private: prepend_len (LEB128), lv_cat streamed into Sha512, generator(), sample_scalar() (OsRng 64 B → from_bytes_mod_order_wide, retry on zero)
// #[cfg(test)] fn start_with_scalar / respond_with_scalar for the vectors only
```

- [x] **Step 1: Write failing tests** in `cpace/tests.rs`: a scalar source that yields zero first is retried (test seam on `sample_scalar`); draft-21 Appendix B.3 vectors (generator, Ya, Yb, K, ISK_IR) through the `#[cfg(test)]` scalar entry points; B.3.10 / B.3.11 invalid and non-canonical points → `InvalidPoint`; identity point → `InvalidPoint`; a forced identity generator → `IdentityGenerator`; a 31- and 33-byte point → `InvalidPoint`; `prepend_len` for 0, 127, 128, 16383, 16384; `len_zpad` for prs lengths around the 128-byte block.
- [x] **Step 2: Run** `cargo test -p noriba-messaging cpace` → fails to compile.
- [x] **Step 3: Implement** per spec 5.1: inputs streamed into `Sha512` part by part (no buffer), `RistrettoPoint::from_uniform_bytes`, `is_identity()` checks (never compare compressed bytes), `CompressedRistretto::decompress`, constant-time scalar multiplication, ISK = `SHA-512(lv_cat(DSI_ISK, sid, K) || lv_cat(Ya, ADa) || lv_cat(Yb, ADb))` with the received bytes as they are; scalar, `g`, K in `Zeroizing`.
- [x] **Step 4: Run** the tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post a security review verdict to the PR**
  Commit: `feat(messaging): add an own CPace implementation checked against the draft-21 vectors (#357)`

### Task 3: CPace differential tests against `pakery-cpace`

**Files:**
- Modify: `crates/noriba-messaging/Cargo.toml` (`[dev-dependencies] pakery-cpace = "=0.6.2"`, `pakery-crypto = "=0.6.2"`, `pakery-core = "=0.6.2"`), `src/cpace/tests.rs`

- [x] **Step 1: Write failing tests**: with a fixed RNG seed and prs / ci / sid / AD lengths 0, 1, 127, 128, 200 (block boundaries), own and `pakery-cpace` give the same Ya, Yb and ISK in both role pairings (own initiator × pakery responder and the reverse). Re-use the API shape found in the spike (`docs/superpowers/spikes/2026-12-09-relay-cpace-spike.md`).
- [x] **Step 2: Run** `cargo test -p noriba-messaging cpace::tests::diff` → fail (dep missing).
- [x] **Step 3: Add** the dev-deps and adapt calls; fix any encoding mismatch in `cpace.rs` (not in the test).
- [x] **Step 4: Run** tests; `cargo tree -p noriba-messaging -e normal | grep -c pakery` prints 0 (dev-only).
- [x] **Step 5: Commit, push, post review**
  Commit: `test(messaging): cross-check CPace against pakery-cpace in tests only (#357)`


### Task 4: Handshake types, key schedule, tags and ticket proofs (fixed vectors)

**Files:**
- Create: `crates/noriba-messaging/src/handshake.rs` (types, key schedule, transcript, tags), `crates/noriba-messaging/src/ticket.rs` (proofs, `OfferExt`, `ReplayWindow`), `crates/noriba-messaging/src/handshake/vectors.rs` (`#[cfg(test)]`)
- Modify: `src/lib.rs` (`pub mod handshake; pub mod ticket;`)

**Interfaces** (everything here is `pub` crate surface exercised by the vector tests, so no dead code arises before Task 7; Task 7 narrows `Keys`, `derive_keys`, `Transcript`, `tag_r`, `tag_i`, `verify_tag` to `pub(crate)` once `initiate` / `respond` use them):
```rust
// handshake.rs
pub const MAGIC: &[u8; 4] = b"NRB2";
#[repr(u8)] #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Kind { Message = 1, Mirror = 2 }
pub type InstanceId = [u8; 16];
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HandshakeError { BadTag, Abandoned, SelfPeer, WrongPeer, Rejected, Refused, NoBudget, Protocol, Io(std::io::ErrorKind) } // Display: kind only, never secrets
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Stage { BeforeMsg1Byte, PartialMsg1, AfterMsg1 }
/// Context the caller needs to settle backoff and notifications (spec 5.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandshakeFailure { pub error: HandshakeError, pub ticketed: bool, pub stage: Stage, pub tags_verified: bool }
/// Both TCP endpoints as one side sees them; built only from a TcpStream (tests: explicit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Endpoints { initiator: SocketAddrV4, responder: SocketAddrV4 }
impl Endpoints {
    pub fn of_initiator(s: &TcpStream) -> Result<Self, HandshakeError>;  // local_addr, peer_addr; v4-mapped → v4; other → Protocol
    pub fn of_responder(s: &TcpStream) -> Result<Self, HandshakeError>;  // peer_addr, local_addr of the accepted socket
    #[cfg(test)] pub fn explicit(initiator: SocketAddrV4, responder: SocketAddrV4) -> Self;
    pub fn encode(&self) -> ([u8; 6], [u8; 6]);
}
pub struct Keys { pub kc_i: Zeroizing<[u8; 64]>, pub kc_r: Zeroizing<[u8; 64]>, pub i2r: Zeroizing<[u8; 32]>, pub r2i: Zeroizing<[u8; 32]>, pub ticket_id: [u8; 16], pub ticket_secret: Zeroizing<[u8; 32]> } // no Debug
pub fn derive_keys(isk: &Isk) -> Keys;   // HKDF-SHA512, no salt; info "noriba-cpace/v1 kc-i" / "kc-r" / "i2r" / "r2i" / "ticket-id" / "ticket"
pub struct Transcript<'a> { pub offer: u8, pub msg2_type: u8, pub ends: Endpoints, pub ya: &'a [u8], pub ad_a: &'a [u8], pub yb: &'a [u8], pub ad_b: &'a [u8], pub offer_ext: &'a [u8], pub ack_proof: &'a [u8] }
pub fn tag_r(kc_r: &[u8; 64], t: &Transcript) -> [u8; 32];  // HMAC-SHA512(kc_r, "R" || transcript)[..32]
pub fn tag_i(kc_i: &[u8; 64], t: &Transcript) -> [u8; 32];
pub fn verify_tag(expected: &[u8; 32], got: &[u8]) -> bool;   // len == 32 and constant time
// ticket.rs
pub const OFFER_EXT_LEN: usize = 56;
pub struct OfferExt { pub ticket_id: [u8; 16], pub counter: u64, pub proof: [u8; 32] }  // counter big-endian on the wire
impl OfferExt { pub fn encode(&self) -> [u8; 56]; pub fn decode(b: &[u8; 56]) -> Self; }
pub fn offer_proof(secret: &[u8; 32], ci: &[u8], counter: u64, sid: &[u8; 16], ad_a: &[u8], ya: &[u8]) -> [u8; 32];
pub fn ack_proof(secret: &[u8; 32], ci: &[u8], offer_ext: &[u8], sid: &[u8; 16], ad_a: &[u8], ya: &[u8], ad_b: &[u8], yb: &[u8]) -> [u8; 32];
/// RFC 4303 §3.4.3 style, 64 entries, no clock.
#[derive(Default, Clone, Debug)] pub struct ReplayWindow { high: u64, bits: u64 }
impl ReplayWindow { pub fn check(&self, n: u64) -> bool; pub fn accept(&mut self, n: u64) -> bool; }
```

- [x] **Step 1: Write failing tests** (`handshake/vectors.rs`): from a fixed 64-byte ISK and fixed transcript fields, pin the hex of `kc_i`, `kc_r`, `i2r`, `r2i`, ticket id and secret, `Tb` / `Ta` for a type 0x01 transcript and for a type 0x02 transcript (with `offer_ext` and `ack_proof`), `offer_proof`, `ack_proof`. The expected hex comes from an independent script (Python `hmac` / `hashlib` / HKDF), pasted into the test with its inputs as a comment — never from running the code under test. `verify_tag` rejects 31 / 33 bytes. `Endpoints::encode` gives `addr4 || port BE`. `OfferExt` round-trips with a big-endian counter. `ReplayWindow`: 0 rejected; 1..=64 in any order accepted once; a duplicate rejected; after 200, 136 rejected and 137 accepted; a jump of ≥ 64 clears every mark; `check` never mutates. `HandshakeError`'s `Display` has no hex or byte content.
- [x] **Step 2: Run** `cargo test -p noriba-messaging handshake ticket` → fail.
- [x] **Step 3: Implement**; `lv` = the LEB128 length prefix of `cpace`.
- [x] **Step 4: Run** tests, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): add the CPace key schedule, transcript tags and ticket proofs with fixed vectors (#357)`

### Task 5: Frames move to `frame.rs` with length caps

**Files:**
- Create: `crates/noriba-messaging/src/frame.rs` (moved from `mirror/frame.rs`)
- Modify: `crates/noriba-messaging/src/mirror/frame.rs` (re-exports), `src/lib.rs`
- Modify every `FrameReader::new` caller to pass `MAX_MIRROR_FRAME`: `crates/noriba-gui/src/messaging/mirror_watch_client.rs` (was `mirror_watch.rs:319`), `mirror_publish_serve.rs` (was `mirror_publish.rs:550`), `messaging/mirror_test_client.rs:55`, `crates/noriba-gui/tests/messaging_watch.rs:453` (grep `FrameReader::new` to catch the rest)

**Interfaces:**
```rust
pub const TAG_LEN: usize = 16;
pub const MAX_MESSAGE_FRAME: usize = 256 * 1024;
pub const MAX_MIRROR_FRAME: usize = 4 * 1024 * 1024;
pub struct FrameWriter; impl FrameWriter { pub fn new(key: &[u8; 32]) -> Self; pub fn write<W: Write>(&mut self, w: &mut W, plaintext: &[u8]) -> io::Result<()>; }
pub struct FrameReader; impl FrameReader { pub fn new(key: &[u8; 32], max_len: usize) -> Self; pub fn read<R: Read>(&mut self, r: &mut R) -> io::Result<Vec<u8>>; }
```

- [x] **Step 1: Write failing tests**: a length < 16 rejected before allocation or decryption; a length > `max_len` rejected before allocating (a reader that panics if more than the 4-byte header is read); replay, reflection (frame of the other direction key) and reordering fail; a mirror reader still reads a 1 MiB frame.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Move and implement**; update the callers listed above.
- [x] **Step 4: Run** `cargo test -p noriba-messaging -p noriba-gui -q`, check-win / check-mac.
- [x] **Step 5: Commit, push, post review**
  Commit: `refactor(messaging): move the AEAD frames to frame.rs and cap frame lengths before allocation (#357)`

### Task 6: Address scope, longest-prefix route check and LAN dialling

**Files:**
- Create: `crates/noriba-messaging/src/route.rs`, `crates/noriba-messaging/src/route_tests.rs`
- Modify: `crates/noriba-messaging/Cargo.toml` (`if-addrs = "0.15"`, `socket2 = "0.6"`), `src/lib.rs`

**Interfaces:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct IfaceV4 { pub ip: Ipv4Addr, pub prefix: u8 }
pub trait NetView: Send + Sync {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>>;
    /// Source IP the OS would use for `dest` (UDP connect, no packet sent).
    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr>;
}
pub struct SystemNetView;        // if-addrs + UdpSocket::bind("0.0.0.0:0") + connect
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum DialTarget { Lan(SocketAddrV4), OwnPc(SocketAddrV4) } // OwnPc = 127.0.0.1:port
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ScopeRefusal { NotUnicast, OutsideOwnSubnets, OwnListener }
pub fn resolve_dial(candidate: SocketAddrV4, own_listen_port: u16, ifaces: &[IfaceV4]) -> Result<DialTarget, ScopeRefusal>;
pub fn in_dial_scope(ip: Ipv4Addr, ifaces: &[IfaceV4]) -> bool;   // used for dial hints (Task 15)
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum RouteError { LeavesLan, InterfacesUnavailable, SourceChanged }
/// Longest-prefix rule (ties allowed); OwnPc must use loopback. Returns the expected source.
pub fn check_route(target: DialTarget, ifaces: &[IfaceV4], view: &dyn NetView) -> Result<Ipv4Addr, RouteError>;
#[derive(Debug)] pub enum DialError { Scope(ScopeRefusal), Route(RouteError), Io(io::Error) }
/// Reads the interfaces now, resolves, checks the route, connects within `deadline`, then requires local_addr == expected source (else RST via SO_LINGER 0 and Route(SourceChanged)).
pub fn dial_lan(candidate: SocketAddrV4, own_listen_port: u16, view: &dyn NetView, deadline: Instant) -> Result<(TcpStream, DialTarget), DialError>;
```

- [x] **Step 1: Write failing tests** with a `FakeNetView` (table, source map, an "unavailable" switch, a connect counter seam): multicast, broadcast (subnet and 255.255.255.255), `0.0.0.0` → `NotUnicast`; an address outside every own subnet → `OutsideOwnSubnets`; own IP and `127.x` → `OwnPc(127.0.0.1:port)`; own IP with the own listener port → `OwnListener`; Wi-Fi + Ethernet on one /24 → accepted with either source (tie); VPN adapter `10.8.0.5/16` with LAN `10.8.1.0/24`, destination `10.8.1.20`, source = VPN IP → `LeavesLan`; source on an interface without the destination's subnet → `LeavesLan`; link-local with a link-local interface → accepted; a VPN /24 equal to the LAN → accepted (documented out-of-scope case, N1); `interfaces()` error → `InterfacesUnavailable`; no refusal opens TCP (connect counter 0). A real `dial_lan` to a `127.0.0.1` listener with `SystemNetView` succeeds (both OSes).
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement**. `SystemNetView::interfaces` maps IPv4 entries of `if_addrs::get_if_addrs()` to `IfaceV4` (prefix from the netmask). The source-changed path sets `socket2::SockRef::from(&stream).set_linger(Some(Duration::ZERO))` before dropping (N3; `std`'s `set_linger` is unstable).
- [x] **Step 4: Run** tests, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): add LAN address scope and a longest-prefix route check before dialling (#357)`

### Task 7: Handshake, bare path (no tickets)

**Files:**
- Modify: `crates/noriba-messaging/src/handshake.rs` (narrow the Task 4 items to `pub(crate)`)
- Create: `crates/noriba-messaging/src/handshake/tests_bare.rs`

**Interfaces:**
```rust
/// Initiator hold on the send budget: drop = refund; `spend` only on BadTag.
pub trait SendLease: Send { fn spend(self: Box<Self>); }
pub struct TicketCopy { pub id: [u8; 16], pub secret: Zeroizing<[u8; 32]>, pub peer: InstanceId }
pub enum OfferPlan { Ticketed { ticket: TicketCopy, counter: u64 }, Bare(Box<dyn SendLease>) }
pub struct PendingTicket { pub id: [u8; 16], pub secret: Zeroizing<[u8; 32]>, pub peer: InstanceId, pub epoch: u64 }
pub struct Session { pub send: FrameWriter, pub recv: FrameReader, pub peer_instance: InstanceId, pub kind: Kind, pub ticketed: bool, pub epoch: u64, pub ticket: Option<PendingTicket> }
/// Per project (implemented by noriba-gui's ProjectGuard; tests: a fake).
pub trait TicketPolicy: Send + Sync {
    fn epoch(&self) -> u64;
    /// Copy of a live ticket for `id` bound to `peer`, with the epoch it was read in.
    fn ticket_for_offer(&self, id: &[u8; 16], peer: &InstanceId) -> Option<(TicketCopy, u64)>;
    /// Under the lock: ticket still there, same epoch, window accepts `counter` → mark window and "used".
    fn accept_offer(&self, id: &[u8; 16], epoch: u64, counter: u64) -> bool;
    /// Initiator saw a valid ack_proof for `id`.
    fn mark_used(&self, id: &[u8; 16], epoch: u64);
}
/// Responder-side hold: drop after `msg2_write_started` without `succeed` = spend; before = refund.
pub trait ResponderLease: Send { fn msg2_write_started(&mut self); fn succeed(self: Box<Self>); }
/// Per connection (owns its pre-msg1 slot): step 4 swaps it for a handshake slot (+ receive-budget hold unless ticketed) under one lock.
pub trait ResponderGate { fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()>; }
pub fn initiate<S: Read + Write>(stream: &mut S, ends: Endpoints, key: &MasterKey, ci: &[u8], kind: Kind, own: InstanceId, expect: Option<InstanceId>, plan: OfferPlan, tickets: &dyn TicketPolicy) -> Result<Session, HandshakeFailure>;
pub fn respond<S: Read + Write>(stream: &mut S, ends: Endpoints, key: &MasterKey, ci: &[u8], accept: &[Kind], own: InstanceId, tickets: &dyn TicketPolicy, gate: &mut dyn ResponderGate) -> Result<Session, HandshakeFailure>;
```

- [x] **Step 1: Write failing tests** (`tests_bare.rs`, in-memory duplex pipe, `Endpoints::explicit`, fake policy and gate recording lease events): same passcode → paired `Session`s whose writer / reader interoperate both ways; different passcode → initiator `BadTag`, responder `Abandoned` (both `ticketed: false`); endpoints differing on either end → initiator `BadTag` (relay model); flipping any byte of sid / ADa / Ya / ADb / Yb / Tb / Ta / `offer` / type → failure, never success; msg2 bad magic → `Protocol` without reading type; `offer = 0` with type 0x02 / 0x03 / unknown → `Protocol`; ADb kind ≠ requested kind → initiator `Protocol`; EOF / timeout / partial write after msg2 → responder `Abandoned`; wrong AD length, unknown kind, kind not accepted, `offer = 2` → `Protocol`; **stage**: responder EOF before any msg1 byte → `Stage::BeforeMsg1Byte` (N3), EOF inside msg1 → `PartialMsg1`; self (same instance) → initiator sends Ta then `SelfPeer` with `tags_verified: true`, responder `SelfPeer`, lease `succeed`; `expect` differs → `WrongPeer` after Ta, `tags_verified: true`; a forged msg2 echoing the initiator's own instance → `BadTag`; settlement: initiator `Bare` lease spent only on `BadTag`, refunded on every other end; responder lease refunded before msg2, spent after `msg2_write_started` without valid Ta (also when 0 bytes were written), refunded on valid Ta; `gate.begin` failure → `Refused`, nothing written; the responder writes no encrypted frame before a valid Ta; `Session.epoch == tickets.epoch()` at start.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement** the responder order 1–8 and initiator order 0–5 of spec 5.2 (bare branch; `Ticketed` → `Protocol` until Task 8). Lengths come from `type` only. Keys: the initiator writes with `i2r` and reads with `r2i`; reader caps `MAX_MESSAGE_FRAME` (Message) / `MAX_MIRROR_FRAME` (Mirror). `PendingTicket` only for `Kind::Mirror`, after `SelfPeer` / `WrongPeer` checks.
- [x] **Step 4: Run** tests, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): add the NRB2 CPace handshake with key confirmation and endpoint binding (#357)`

### Task 8: Handshake, ticket path (offer, 0x02, 0x03)

**Files:** Modify `crates/noriba-messaging/src/handshake.rs`; create `crates/noriba-messaging/src/handshake/tests_ticket.rs`

- [x] **Step 1: Write failing tests** with a fake `TicketPolicy` holding tickets + windows: a valid offer → type 0x02, valid `ack_proof`, `Session.ticketed`, the gate called with `ticketed = true` (no budget hold), initiator `mark_used` before Tb, responder `accept_offer` before msg2; unknown id, expired (`None`), other instance, tampered proof, counter 0, below the window, replayed (two concurrent connections with the same counter: exactly one 0x02), an old counter after a 64+ jump → type 0x03, 5 bytes, then close, no Yb / Tb, no gate call, ticket not removed, a tampered proof does not move the window; `ticket_id` / `counter` changed on the wire → 0x03 (not `BadTag`). Initiator: bad `ack_proof` → `Protocol` without checking Tb; offer sent but type 0x01 → `Protocol` without Ta; type 0x03 → `Rejected`; failures report `ticketed: true`.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement** the offer branch: `offer_proof` checked outside any lock, then `accept_offer` under the policy lock; `Rejected` changes nothing.
- [x] **Step 4: Run** tests, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): offer tickets in msg1 and answer with an ack proof or a refusal (#357)`

### Task 9a: Message payloads over `Session`; legacy interop (`noriba-messaging` only)

**Files:** Modify `crates/noriba-messaging/src/net.rs` (add, beside the old code: `send_over`, `receive_message`, `SendOutcome`); create `crates/noriba-messaging/src/handshake/tests_legacy.rs`

**Interfaces:**
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum NotSentReason { Scope(ScopeRefusal), Route(RouteError), Connect, Handshake(HandshakeError), NoBudget, Paused }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SendOutcome { NotSent(NotSentReason), Unknown, Written }
/// Write one MessagePayload frame on an established session: Written, or Unknown once a byte may have left.
pub fn send_over<W: Write>(session: &mut Session, stream: &mut W, payload: &MessagePayload) -> SendOutcome;
/// Read one frame, reject unsupported `v` or a malformed target before returning.
pub fn receive_message(session: &mut Session, stream: &mut impl Read) -> Result<MessagePayload, ReceiveError>;
```
(No all-in-one send function: `noriba-gui` composes `dial_lan` → register → `initiate` → epoch check → `send_over`, refinement 13. The old `send_message` is deleted in Task 9c.)

- [x] **Step 1: Write failing tests**: a fake legacy server writing 32 random bytes first → `Protocol` or `Io`, never `BadTag`, no lease spent; first 5 bytes forced to `NRB2 0x03` → `Rejected` then the bare try ends in `Io` (no count, no stop — refinement 10); a fake legacy client waiting for a nonce → the responder times out with no lease spent; `send_over` returns `Written` after the frame; `Unknown` when the writer fails after the first payload byte (a writer that fails after N bytes); `NotSent` mapping helpers for each pre-frame failure (`NotSentReason::from(DialError)`, `from(HandshakeFailure)`); the receiver drops unsupported `v` and malformed targets.
- [x] **Step 2–4**: run → fail → implement → pass, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): write message payloads over a CPace session and report not-sent, unknown or written (#357)`

### Task 9b: Switch noriba-gui and every test to the new handshake (interim open policy)

**Files:**
- Create: `crates/noriba-gui/src/messaging/guard/mod.rs` with `pub struct OpenPolicy` (implements `TicketPolicy` with no tickets, a `ResponderGate` that always opens, and hands out a no-op `SendLease` for `OfferPlan::Bare`; doc comment: "interim until Task 20b; never released; branch builds use a throwaway passcode") and `pub mod guard;` in `messaging/mod.rs`
- Modify: `messaging/host.rs` / `host_serve.rs` (`respond`), `net_jobs.rs` (`dial_lan` → `initiate` → `send_over`, `expect = None` — refinement 8; the registry step joins in Task 23b), `mirror_watch_client.rs` / `mirror_publish_serve.rs` (`initiate` / `respond`; `Hello.instance != Session.peer_instance` → close), `messaging/mirror_test_client.rs` (`client_handshake_kind` / `derive_direction_keys` → `initiate`)
- Modify tests: `crates/noriba-gui/tests/messaging_host.rs` (`send_message` at :51 / :78 / :686), `tests/messaging_loopback.rs`, `tests/messaging_watch.rs`, `tests/messaging_mirror.rs`, `crates/noriba-gui/src/app/tests/messaging_inject.rs:90` (find every caller with `grep -rn "client_handshake\|server_handshake\|send_message\|derive_direction_keys\|derive_session_key" crates/noriba-gui`)

- [x] **Step 1: Update tests first** to the new API (they fail to compile).
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement** the switch.
- [x] **Step 4: Run** `cargo test --workspace -q 2>&1 | awk '/^test result:/'` (all green), check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): use the CPace handshake for messages and mirrors (#357)`

### Task 9c: Delete the HMAC handshake

**Files:** `crates/noriba-messaging/src/net.rs` (delete `server_handshake*`, `client_handshake*`, labels, `HandshakeKind`, old `send_message`), `src/protocol.rs` (delete `write_encrypted_frame` / `read_encrypted_frame`), `src/crypto.rs` (delete `compute_proof`, `verify_proof`, `generate_nonce`, `derive_session_key`), `src/frame.rs` (drop `DirectionKeys` / `derive_direction_keys`; Task 5 moved them there)

- [x] **Step 1: Delete**; **Step 2: Run** `grep -rn "compute_proof\|client_handshake\|server_handshake\|write_encrypted_frame\|derive_direction_keys" crates/` → nothing.
- [x] **Step 3: Run** workspace tests, check-win / check-mac, `wc -l crates/noriba-messaging/src/net.rs` (≈ 250).
- [x] **Step 4: Commit, push, post security review**
  Commit: `refactor(messaging): remove the HMAC handshake and the old message frames (#357)`

### Task 10: `project_tag` and NFC for TXT / subtype / key derivation

**Files:** Modify `crates/noriba-messaging/src/crypto.rs` (`project_tag`, `normalize_secret_input`; `MasterKey::derive` normalizes both inputs; delete `project_hash`), `src/discovery.rs` + `discovery_tests.rs` (`register_terminal`, `peer_from_resolved`, `subtype_domain` take the tag), `Cargo.toml` (`unicode-normalization = "0.1"`), callers in `noriba-gui` including `crates/noriba-gui/tests/remote_view_e2e.rs` (`grep -rn project_hash crates/`)

**Interfaces:**
```rust
/// Trim (char::is_whitespace) + NFC, no case folding: the form for keys and tags.
pub fn normalize_secret_input(s: &str) -> String;
/// hex(SHA-256("noriba-project-tag/v1" || normalize_secret_input(name))).
pub fn project_tag(project_name: &str) -> String;
```

- [x] **Step 1: Write failing tests**: a fixed `project_tag` vector (computed independently); NFC and NFD forms of `"プロジェクト"` / `"Café"` give the same tag and the same `MasterKey`; surrounding spaces (ASCII and U+3000) ignored; discovery filters by tag.
- [x] **Step 2–4**: run → fail → implement → pass, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(messaging): advertise a project-name tag instead of a passcode-derived hash and normalize inputs to NFC (#357)`

---

## Phase 2: Passcode policy (`noriba-config`)

### Task 11: `passcode_policy::check` and the blocklist

**Files:**
- Create: `crates/noriba-config/src/passcode_policy.rs`, `crates/noriba-config/src/passcode_blocklist.txt` (header: SecLists source path and commit, MIT license note, extraction command, original size, kept count), `crates/noriba-config/src/passcode_policy_tests.rs`
- Modify: `crates/noriba-config/Cargo.toml` (`unicode-normalization = "0.1"`, `rand = "0.8"`, `zeroize = "1"`), `src/lib.rs`

**Interfaces:**
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PolicyError { TooShort, Common, ContainsProjectName }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PolicyVerdict { NoPasscode, Ok }
/// Trim (char::is_whitespace) + NFC — must equal noriba-messaging's normalize_secret_input.
pub fn key_form(s: &str) -> String;
/// key_form + Unicode lowercase: the comparison form.
pub fn comparison_form(s: &str) -> String;
pub fn check(passcode: &str, project_name: &str) -> Result<PolicyVerdict, PolicyError>;
pub fn names_collide(a: &str, b: &str) -> bool;
pub const POLICY_CLI_ERROR: &str = "the project passcode does not meet the requirements (10+ characters, not a common password, not the project name); change it in the project settings";
```

- [x] **Step 1: Build the list**: SecLists `Passwords/Common-Credentials/10-million-password-list-top-1000000.txt` (or its current equivalent), keep entries with ≥ 10 Unicode scalar values after `comparison_form`, dedupe, cap ~10,000 by rank; embed with `include_str!` + `OnceLock<HashSet<&str>>`.
- [x] **Step 2: Write failing tests**: empty / spaces → `NoPasscode`; 9 chars → `TooShort`; 10 → `Ok`; a listed word in other case → `Common`; contains a ≥ 4-char project name → `ContainsProjectName`; a 3-char name may be contained; trimming before counting; NFD counted as NFC; `names_collide("Café", " CAFÉ ")` with mixed NFD / NFC is true.
- [x] **Step 3–4**: implement → pass, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(config): add a passcode policy with a length floor, a common-password blocklist and a project-name check (#357)`

### Task 12: Random passcode generator + cross-crate normalization test

**Files:** Modify `crates/noriba-config/src/passcode_policy.rs` (+ tests); create `crates/noriba-gui/src/messaging/normalize_tests.rs` (depends on both crates)

**Interfaces:** `pub fn generate_passcode() -> Zeroizing<String>;` — 20 chars from a 32-symbol alphabet (a const listing lowercase letters and digits without the confusable ones), a hyphen every 5, retried until `check` is `Ok`.

- [x] **Step 1: Tests**: length 23 with hyphens at 5 / 11 / 17; alphabet only; 1,000 samples pass `check`; two calls differ; `noriba_config::passcode_policy::key_form(x) == noriba_messaging::normalize_secret_input(x)` for ASCII, U+3000 and NFD inputs.
- [x] **Step 2–4**: run → fail → implement with `OsRng` + rejection sampling → pass, check-win / check-mac.
- [x] **Step 5: Commit, push, post review**
  Commit: `feat(config): generate random 20-character passcodes for the project dialog (#357)`

---

## Phase 3: `noriba-gui` messaging state (pure, no wiring yet)

### Task 13: `guard/` — clock, epoch, budgets and settlement

**Files:** Modify `crates/noriba-gui/src/messaging/guard/mod.rs` (add `ProjectGuard`, `Clock`, `SystemClock`, `FakeClock` behind `cfg(any(test, feature = "test-support"))`; `OpenPolicy` stays until Task 20b); create `guard/budget.rs`, `guard/tests/budget_tests.rs`; modify `crates/noriba-gui/Cargo.toml` (`zeroize = "1"`; `[features] test-support = []`; `[dev-dependencies] noriba-gui = { path = ".", features = ["test-support"] }`)

**Interfaces:**
```rust
pub trait Clock: Send + Sync { fn now(&self) -> Instant; fn wall(&self) -> SystemTime; }
/// Per-project, app-lifetime state (spec 5.7). Clone = same state.
#[derive(Clone)] pub struct ProjectGuard { inner: Arc<Mutex<GuardState>>, clock: Arc<dyn Clock> }
impl ProjectGuard {
    pub fn new(clock: Arc<dyn Clock>) -> Self;
    pub fn epoch(&self) -> u64;
    /// Bump the epoch; clear tickets, backoff, stops, hints, verified listeners, notification counts; refill both budgets.
    pub fn advance_epoch(&self) -> u64;
    pub fn try_send_lease(&self) -> Option<Box<dyn SendLease>>;               // epoch-tagged; a stale refund adds nothing
    /// Only for `ConnGate` (Task 16): a hold taken outside the two-tier slot swap would bypass the handshake-slot limit.
    pub fn hold_receive(&self, epoch: u64) -> Option<ReceiveHold>;
    #[cfg(any(test, feature = "test-support"))] pub fn budgets(&self) -> (u32, u32);
    #[cfg(any(test, feature = "test-support"))] pub fn drain_send_budget(&self);
}
```

- Every item Tasks 13–19 add and a later task first uses is `pub` (the `messaging` module is `pub` in `lib.rs`), never `pub(crate)`, so `clippy -D warnings` passes at each task.

- [x] **Step 1: Write failing tests** for every row of the spec 5.7 settlement lists (initiator: `BadTag` spends, every other end refunds; responder: before msg2 refund, after `msg2_write_started` without succeed spend — also with 0 bytes written — succeed refunds), each exactly once including drop on panic / cancel; 8 threads never exceed 5; +1 per 10 min with `FakeClock`, cap 5; `advance_epoch` refills, stale leases refund into nothing; dropping the last `ProjectGuard` clone frees the state (project deletion: a `Weak` check).
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): add per-project guess budgets with exactly-once settlement and credential epochs (#357)`

### Task 14: `guard/tickets.rs` — tickets, windows, verified listeners; `impl TicketPolicy`

**Files:** Create `guard/tickets.rs`, `guard/tests/ticket_tests.rs`; modify `guard/mod.rs`

**Interfaces:**
```rust
impl ProjectGuard {
    pub fn set_own_instance(&self, own: InstanceId);                   // a change drops every ticket
    pub fn install_ticket(&self, t: PendingTicket);                     // dropped unless t.epoch == epoch()
    pub fn mirror_alive(&self, epoch: u64, peer: InstanceId, ip: Ipv4Addr, alive: bool); // refcounts per peer and per IP
    /// ≤ 4: newest used first, then newest first; counters taken under the lock (refinement 12); skips counters at u64::MAX.
    pub fn offer_plan(&self, peer: &InstanceId) -> Vec<(TicketCopy, u64)>;
    pub fn record_verified_listener(&self, epoch: u64, peer: InstanceId, addr: SocketAddrV4); // cap 128, kept while the peer's tickets live
    pub fn verified_listeners(&self) -> Vec<(InstanceId, SocketAddrV4)>;
    pub fn sweep(&self);                                                 // every minute; eager, never revived
}
impl TicketPolicy for ProjectGuard { /* ... */ }
```

- [x] **Step 1: Write failing tests**: per-peer limit 4 (unused oldest first, never the newest used); project limit 128 (non-live peers first, then unused of live peers, never any peer's newest used); no expiry while a mirror is alive, 24 h after the last ends (wall clock), going back in time does not revive; own-instance change and epoch change drop all; `install_ticket` of an old epoch ignored; `accept_offer` checks presence + epoch + window; `mark_used` from both sides; a ticket at `u64::MAX` is not offered; 16 concurrent `offer_plan` calls never share a counter; a removed ticket's copy still completes; unauthenticated outcomes never remove tickets; verified listeners survive directory removal for the tickets' lifetime.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): keep in-memory tickets per peer with replay windows, used marks and mirror-bound expiry (#357)`

### Task 15: `guard/backoff.rs` — backoff, attempt stop, hourly retry, reserve hints, dial hints

**Files:** Create `guard/backoff.rs`, `guard/hints.rs`, `guard/tests/backoff_tests.rs`, `guard/tests/hint_tests.rs`

**Interfaces:**
```rust
impl ProjectGuard {
    /// Responder end, from HandshakeFailure (or Ok): ticketed Abandoned/BadTag and 0x03 add nothing; BeforeMsg1Byte is free for 4 per IP in 10 s, then a stall (N3, counter kept here); Refused → max(cur, now+1 s); stall / Abandoned / BadTag doubling 1 s..10 min.
    pub fn on_responder_end(&self, epoch: u64, ip: Ipv4Addr, end: Result<(), HandshakeFailure>);
    /// Initiator end. Ok or tags_verified clears the receiver source backoff for that IP and records a reserve hint.
    pub fn on_initiator_end(&self, epoch: u64, addr: SocketAddrV4, end: Result<(), HandshakeFailure>, hourly_retry: bool);
    /// A full CPace with `peer` (either direction): lifts the attempt stop on every address `peer` is verified at.
    pub fn on_peer_proved(&self, epoch: u64, peer: InstanceId);
    /// (Task 14 method) also lifts the attempt stop on `addr` when the record is kept.
    // pub fn record_verified_listener(&self, epoch: u64, peer: InstanceId, addr: SocketAddrV4);
    pub fn source_backoff(&self, ip: Ipv4Addr) -> Option<Instant>;
    pub fn address_paused(&self, addr: SocketAddrV4) -> Option<SystemTime>;   // bare tries only; resume time for the CLI
    pub fn address_backoff(&self, addr: SocketAddrV4) -> Option<Instant>;     // ticketed BadTag / bad ack 5 s..10 min; Io uses BACKOFF
    pub fn take_hourly_retry(&self, addr: SocketAddrV4) -> bool;              // shared by MirrorWatcher and msg send
    /// Reserve hint: IP of any full CPace in either direction / kind.
    pub fn is_reserve_hinted(&self, ip: Ipv4Addr) -> bool;
    pub fn mirror_alive_ip(&self, ip: Ipv4Addr) -> bool;
    /// Dial hint: inbound mirror IP + Hello.listen_port (≠ 0, in dial scope via route::in_dial_scope), ≤ 4 per peer; never overwrites another peer's verified listener.
    pub fn add_dial_hint(&self, epoch: u64, peer: InstanceId, ip: Ipv4Addr, listen_port: u16, ifaces: &[IfaceV4]);
    pub fn dial_hints(&self) -> Vec<(InstanceId, SocketAddrV4)>;
    /// For `msg status` (N4): the last route refusal per address and the epoch-discard counter.
    pub fn record_route_refusal(&self, epoch: u64, addr: SocketAddrV4, why: RouteError);
    pub fn add_epoch_discards(&self, n: usize);
    pub fn status(&self) -> GuardStatus;   // counts, route reasons, discards, paused addresses with resume times
}
```

- [x] **Step 1: Write failing tests**: every responder rule above; the receiver backoff is cleared only by a full CPace with that IP (responder `Ok` or initiator `Ok` / `tags_verified`), not by a valid offer proof alone; bare `BadTag` pauses the address for bare tries only; ticketed `BadTag` / bad ack → 5 s doubling to 10 min; pause lifted by epoch, by a verified-listener success, or once per hour (one shared retry right), never by an mDNS change; hourly-retry results are flagged for the notifier; caps (receiver 256, sender 256, verified 128, reserve hints 128) never drop an entry in backoff, and when a table is full of entries in backoff a new source is not inserted and is handled by the budgets only (ticketed connections unaffected); empty closes before any msg1 byte: 4 per IP in 10 s free, the 5th is a stall (N3); a 5th empty close inside 10 s starts the stall backoff; reserve hints live while a mirror with that IP is alive, else 24 h after the last mirror or last CPace; dial hints: port 0 and out-of-scope IPs ignored, ≤ 4 per peer, a new instance proving a `SocketAddr` drops older hints there; stale-epoch updates ignored.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): add source and address backoff, the one-strike attempt stop and authenticated address hints (#357)`

### Task 16: `admission.rs` — pre-msg1 slots, reserve, two-tier handshake slots

**Files:** Create `crates/noriba-gui/src/messaging/admission.rs`, `admission_tests.rs`; modify `messaging/mod.rs` (`pub mod admission;`)

**Interfaces:**
```rust
pub struct AdmissionLimits { pub normal: usize /*24*/, pub per_ip: usize /*2*/, pub reserve: usize /*8*/, pub handshake: usize /*32*/, pub handshake_ticketed: usize /*8*/, pub threads: usize /*64*/, pub msg1_deadline: Duration /*1 s*/ }
pub struct Admission { /* Mutex<Counts>, limits */ }
impl Admission {
    pub fn new(limits: AdmissionLimits) -> Arc<Self>;
    /// Constant-time lookups only; never waits; no crypto. Consults guard backoff / hints.
    pub fn admit(self: &Arc<Self>, ip: Ipv4Addr, guard: &ProjectGuard) -> Option<ConnGate>;
}
/// Per connection: owns the pre-msg1 slot; implements ResponderGate (swap for a handshake slot + receive hold under one lock).
pub struct ConnGate { /* Arc<Admission>, ProjectGuard, ip, epoch, slot state */ }
impl ResponderGate for ConnGate { fn begin(&mut self, ticketed: bool) -> Result<Box<dyn ResponderLease>, ()>; }
```

- [x] **Step 1: Write failing tests**: 2 per IP and 24 total; the reserve only for reserve-hinted IPs, 1 per IP; during a stall / `Abandoned` / `BadTag` backoff the reserve only if `mirror_alive_ip`; a non-hinted IP in backoff closed; the swap never exceeds either limit (16 threads, small limits); 8 handshake slots only for ticketed; threads ≤ 64; a stream of invalid-proof offers stays inside the admission and handshake limits; every path returns its counts (drop tests, panic in the middle).
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): admit inbound connections through per-IP and reserved pre-msg1 slots and two-tier handshake slots (#357)`

### Task 17: `directory.rs` — authenticated roster

**Files:** Create `crates/noriba-gui/src/messaging/directory.rs`, `directory_tests.rs`; modify `messaging/mod.rs` (`pub mod directory;`)

**Interfaces:**
```rust
pub enum EntryState { Connecting, Usable, Stale }
pub struct DirectoryEntry { pub session: u64, pub state: EntryState, pub addr: SocketAddrV4, pub host: String, pub terminals: Option<Vec<(TerminalUuid, String)>>, pub stale_since: Option<Instant>, pub connecting_since: Option<Instant> }
pub struct Directory { /* Mutex<HashMap<InstanceId, DirectoryEntry>>, generation + Condvar */ }
impl Directory {
    pub fn claim(&self, peer: InstanceId, addr: SocketAddrV4, host: &str) -> Result<u64, AlreadyConnected>;  // before our Hello
    pub fn set_terminals(&self, peer: InstanceId, session: u64, list: Vec<(TerminalUuid, String)>) -> bool; // → Usable (empty list too); false = not current, close the connection
    pub fn is_current(&self, peer: InstanceId, session: u64) -> bool;
    pub fn gone(&self, peer: InstanceId, session: u64, terminal: TerminalUuid);
    pub fn end(&self, peer: InstanceId, session: u64);                // Connecting → release; Usable → Stale
    pub fn remove_on_wrong_peer(&self, peer: InstanceId, session: u64);
    pub fn sweep(&self, now: Instant);                                // Stale > 150 s removed; ≤ 64 connecting + stale
    pub fn snapshot(&self) -> Vec<DirectoryRow>;
    pub fn has_other_pc(&self) -> bool;
    pub fn generation(&self) -> u64; pub fn wait_past(&self, seen: u64, timeout: Duration) -> bool;
}
```

- [x] **Step 1: Write failing tests** for every rule of spec 5.4 "書き換えの規則": only the same session writes; a Connecting end keeps the older entry's terminals / addr / expiry without extending it; the first list (also empty) → Usable; `Gone`; 256 terminals per entry; 150 s stale removal; 64 cap; host and roles sanitized with `clean_host` / `txt_value`; `wait_past` wakes on every change.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): add the authenticated peer directory fed by mirror sessions (#357)`

### Task 18: `watch_targets.rs` — mirror dial candidates; `PeerTable` caps

**Files:** Create `crates/noriba-gui/src/messaging/watch_targets.rs`, `watch_targets_tests.rs`; modify `messaging/mod.rs` (`pub mod watch_targets;`), `crates/noriba-messaging/src/peers.rs` (+ tests: caps)

**Interfaces:**
```rust
pub const MAX_CONNECTING: usize = 16;   // half kept for ticketed candidates
pub const MAX_SESSIONS: usize = 32;
pub struct WatchTargets { /* candidates ≤ 256 */ }
impl WatchTargets {
    /// Sources: directory addr, guard.verified_listeners() (24 h with tickets), guard.dial_hints(), mDNS IPv4 records.
    pub fn refresh(&mut self, directory: &[DirectoryRow], guard: &ProjectGuard, mdns: &[DiscoveredPeer]);
    /// ≤ MAX_CONNECTING; ≤ 1 per IP (+1 ticketed); round-robin over IPs; ≤ 1 per ticketed instance; never two dials to one SocketAddr; a candidate with no ticket and no send budget is skipped without taking a slot; stops at MAX_SESSIONS live sessions.
    pub fn next_dials(&mut self, now: Instant, guard: &ProjectGuard, live_sessions: usize) -> Vec<Dial>;
    pub fn on_silent(&mut self, addr: SocketAddrV4, now: Instant);   // connected, no msg2: 5 s doubling to 10 min
    pub fn on_unreachable(&mut self, addr: SocketAddrV4, now: Instant); // Io: mirror_watch::BACKOFF ladder
    pub fn on_proved(&mut self, addr: SocketAddrV4);                  // resets the silent / unreachable records
    pub fn set_live(&mut self, instance: InstanceId, live: bool);    // a live instance is never dialled
    pub fn remember_other_address(&mut self, addr: SocketAddrV4, instance: InstanceId); // skipped while that instance lives
}
// peers.rs: ≤ 1024 records, ≤ 16 per IP, ≤ 4 addresses per record; eviction spares records pointing at protected addresses (`PeerTable::set_protected(ProtectFn)`, installed by the host)
```

- [x] **Step 1: Write failing tests**: the four sources merged by `SocketAddr`; eviction keeps ticketed and directory addresses; silent addresses do not fill the connecting slots; `NoBudget` candidates take no slot; `MAX_SESSIONS`; many fake records on one IP stay within 16 and do not push out the directory's addresses.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): choose mirror dial candidates from the directory, tickets, hints and mDNS (#357)`

### Task 19: `guard/notify.rs` + project-scoped notification keys

**Files:** Create `guard/notify.rs` (+ tests); modify `crates/noriba-gui/src/os_notify/mod.rs` (`NotifyKey`), `app/os_notify.rs`, `platform/macos/os_notify.rs`, the Windows notification sender (key → identifier)

**Interfaces:**
```rust
pub enum NotifyKey { Terminal(TerminalId), PasscodeMismatch(ProjectId), PasscodePolicy(ProjectId) } // OsNotifyCommand::Post { key: NotifyKey, .. }
pub enum MismatchNotice { Verified { ip: Ipv4Addr, count: u32 }, Unverified { ip: Ipv4Addr, count: u32 } }
impl ProjectGuard { pub fn take_notice(&self) -> Option<MismatchNotice>; } // fed by on_responder_end / on_initiator_end
// As built (Task 19): on_responder_end / on_initiator_end now return bool = "a notice became due" (nothing qualified before, something does now, shown at once or held back by the 30 min; the caller wakes the UI, which takes it or arms a deadline at notice_ready_at; no second wake while already qualifying);
// ProjectGuard::{has_notice(), notice_ready_at() -> Option<Instant>} (Task 20b arms a frame deadline at it for a notice held back by the 30 min);
// os_notify::{NotifyKey::{identifier(), parse(), click_action()}, ClickAction, mismatch::{mismatch_text(), mismatch_command()}};
// App::on_os_notification_key_clicked(NotifyKey); PendingInput / DispatchOp / WindowHandler::on_os_notification_clicked carry a NotifyKey; pub consts NOTICE_INTERVAL, ABANDONED_NOTICE_COUNT, MISMATCH_TITLE; texts are English.
```

- [x] **Step 1: Write failing tests**: one bare `BadTag` (either side) → `Verified`; a **ticketed** `BadTag` is counted; an hourly-retry `BadTag` is not; a ticketed `Abandoned` is not; 2 `Abandoned` no, 3 yes → `Unverified`; at most once per 30 min, also across host rebuilds (same guard); keys of the new kinds never equal a terminal key and differ from each other (short prefixes `pm:<uuid>` / `pp:<uuid>`, ≤ 64 chars for the Windows toast `Tag`); a click on a project-scoped notification only brings the window forward on both OSes (`platform/windows/os_notify.rs` click handler, `platform/macos/os_notify.rs`), never looks up a terminal; texts go through `os_notify::text` sanitation and never contain the TXT `host`.
- [x] **Step 2–4**: run → fail → implement → pass, check-win / check-mac.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): count authentication failures per project and notify under project-scoped keys (#357)`

---

## Phase 4: Wiring

### Task 20a: Epoch registry and off-UI-thread host cleanup

**Files:** Create `crates/noriba-gui/src/messaging/registry.rs` (+ tests); modify `messaging/mod.rs` (`pub mod registry;`), `messaging/host.rs` (`Drop`)

**Interfaces:**
```rust
pub struct Registry { /* Mutex<{ epoch_mark, closed, transports: Vec<TcpStream clones> }> */ }
impl Registry {
    pub fn register(&self, s: &TcpStream) -> Result<RegistrationGuard, Closed>;  // before the first read / write
    pub fn cutover(&self);                                                       // under the lock: mark + close, then shutdown all
    pub fn current(&self, mark: u64) -> bool;                                    // checked before body / input / seen writes
}
```

- [x] **Step 1: Write failing tests**: registration after cutover fails; cutover shuts every registered transport; a write after cutover is refused; dropping `MessagingHost` returns on the UI thread in < 100 ms while the acceptor sleeps 2 s; the accept-thread join and the mDNS unregister (with its confirmation wait) run on a cleanup thread; if the cleanup thread cannot be spawned (test seam), the threads are detached and a log line is written; app exit waits for cleanup with a short bound.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): register live transports per credential epoch and clean hosts up off the UI thread (#357)`

### Task 20b: Host admission and `respond` through the project guard

**Files:** Modify `messaging/host.rs`, `host_serve.rs`, `app/messaging.rs` (the App keeps `HashMap<ProjectId, ProjectGuard>` created on first host start, dropped with the project — the epoch logic comes in Task 26); remove `OpenPolicy` and update the integration tests to build a `ProjectGuard` (it is `pub` from the `noriba-gui` lib)

- [x] **Step 1: Write failing tests** (`tests/messaging_host.rs` + unit): the accept loop never blocks and spawns no thread for refused connections (32 stalled IPs + one flooding IP); a ticketed mirror reconnect still passes during that; a same-PC host on `127.0.0.1` is an ordinary peer; msg1 must be complete within 1 s of accept (a split, late msg1 → closed + backoff); a peer closing before any byte → no backoff for the first 4 in 10 s, a stall after that (N3); the whole handshake deadline counts from accept; every accepted connection registers with the `Registry` before its first read (refused when closed); responder outcomes reach `on_responder_end` with their epoch. Existing integration tests that open many bare sessions at once (`tests/messaging_mirror.rs`, `tests/messaging_watch.rs`) build their guards with larger budgets through the `test-support` builders (tickets only arrive with Tasks 21b–23b).
- [x] **Step 2–4**: run → fail → implement (`MessagingHost::new` takes `ProjectGuard`, `Arc<Admission>`, `Arc<Directory>`, `Arc<dyn NetView>`, `Arc<Registry>`; passcode `Zeroizing<String>`) → pass; `grep -rn OpenPolicy crates/` → nothing.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): admit and authenticate inbound peers through the project guard (#357)`

### Task 21a: `Hello.listen_port`

**Files:** Modify `crates/noriba-messaging/src/mirror/wire.rs` (`Hello { .., listen_port: u16 }`, fixed-bytes test rewritten) and every `Hello` constructor: `messaging/mirror_publish.rs` (`hello_frame` takes `listen_port`), `messaging/mirror_watch_client.rs`, `messaging/mirror_test_client.rs`, `crates/noriba-gui/tests/messaging_mirror.rs` (`grep -rn "MirrorFrame::Hello\|hello_frame" crates/`); in the same commit `.agents/rules/invariants.md` (the "`Hello` は変えない" line → "NRB2 added `listen_port`; ADR 0038") as spec 5.3 requires

- [x] **Step 1: Tests**: new Hello fixed bytes (with `listen_port`); both sides send their listener port; a peer's `listen_port` is readable from the decoded Hello.
- [x] **Step 2–4**: run → fail → implement → pass, workspace builds, check-win / check-mac.
- [x] **Step 5: Commit, push, post review**
  Commit: `feat(messaging): add the listener port to the mirror Hello under NRB2 (#357)`

### Task 21b: Mirror watcher — tickets first, directory claims, subscriber ticket install

**Files:** Modify `messaging/mirror_watch.rs`, `mirror_watch_client.rs`

- [x] **Step 1: Write failing tests**: every watcher stream registers with the `Registry` before its first I/O and checks `current(mark)` before each input / seen write; per reconnect, the plan is fixed before dialing; 4 tickets (newest used first) + 1 bare inside one 6 s deadline; a non-refusal ending stops tickets at that address and moves to the next address; the bare fallback without `expect` learns a restarted peer; claim before our Hello (a second address of the same instance is closed and remembered while the first lives); first list within 10 s after Hello or close and release; ticket installed only after the publisher's Hello + first roster are read; `mirror_alive(.., true/false)` and `record_verified_listener` fed; `Hello.instance != peer_instance` closes; `mirror_watch_tests.rs` and `tests/messaging_watch.rs:343-368` rewritten (Goodbye no longer closes a live session).
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): dial mirrors with tickets first and record peers in the authenticated directory (#357)`
  As built: dialing lives in `mirror_watch_dial.rs`; a refusal-type end (ticketed BadTag / Protocol, all offers refused with no bare try, a bad Hello, an invalid frame) also climbs the watcher's `BACKOFF` ladder on top of the guard's address backoff (effective wait = the larger); a session that never lists backs its address off a fixed 5 s per reconnect; the roster row ends at once when the connection ends, and `WatchTargets` counts live sessions per instance; the watcher no longer emits `PeerGone` (the roster's 150 s Stale rule replaces it).

### Task 22: Mirror publisher — instance-keyed slots, atomic commit, initial roster, ticket install, hints

**Files:** Modify `messaging/mirror_publish.rs`, `mirror_publish_serve.rs`, `app/mirror_publish.rs` (keep the last roster even with no viewer; always send it once)

- [x] **Step 1: Write failing tests**: every subscriber stream registers with the `Registry` before reading Hello and checks `current(mark)` before each write; `MAX_MIRROR_PEERS = 32`; the slot is reserved by `peer_instance` before reading Hello (an existing instance pins its own slot; one pending replacement per instance, a newer one closes and replaces it; never two slots); **N2**: commit and replacement under one subscriber-table lock — a pending connection that finished writing commits first, then the newer one replaces it; the full roster is re-sent if the version advanced during the handoff (join / leave / role change / `Gone` not lost); 0 terminals → an empty list is sent; ticket installed at commit only; a dial hint (inbound IP + `listen_port`) and `mirror_alive` recorded at commit; with 32 subscribers a reconnect of one of them passes; ≤ 8 pre-Hello + provisional connections; a pre-Hello connection never evicts a subscriber.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): reserve subscriber slots per authenticated instance and commit them atomically with the first roster (#357)`
  As built: `MAX_PENDING_MIRROR` = 8 covers pre-Hello + provisional connections; `commit` checks the reservation, re-sends the list when its version advanced (through `queue_control`, so a full queue closes the subscriber) and swaps the old same-instance subscriber under one table lock; `record_commit` (ticket, dial hint, mirror-alive) runs only after a `current(mark)` check; the `RegistrationGuard` moves from `serve_peer` to the subscriber; host Drop (app exit, project delete) says `farewell_all` and cuts over on the cleanup thread after a flush of at most 500 ms (`FAREWELL_FLUSH_WAIT`), while a rebuild and a passcode change / clear cut over first with no farewell; the guard's owner is set at install (`adopt_instance`; the build only sets it when unset); `MirrorFrame::kind_name` in noriba-messaging names an unexpected frame for the log (no wire change); the publisher does not claim the directory.

### Task 23a: `msg list` from the directory

**Files:** Modify `messaging/net_jobs.rs` (`NetJob::List` carries the copied same-noriba table; `format_peer_table` `*` + footers), `app/messaging.rs:135/162` (job builders), `app/tests/messaging_hosts.rs:428`

- [x] **Step 1: Write failing tests**: rows = same-noriba table + directory Usable / Stale; forged mDNS rows never appear; columns unchanged; `*` before HOST for a remote row sharing a local UUID, plus its footer line; the unauthenticated-candidates footer with the breakdown (attempt stop a, budget wait b, connecting c) and the `100+` cap, separate from the table; `LIST_DISCOVERY_WAIT` applies only when the directory has no other PC and a connecting candidate exists, and ends early on a directory change.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): list only same-noriba and authenticated remote terminals (#357)`
  As built: rows and `format_peer_table` live in the new `messaging/list_view.rs` (`ListRow`, `format_list` = table + footers; an empty role prints `?`); the footers are `* the terminal shares an ID with a terminal of this noriba; it cannot be addressed by ID, send by role` and `N unauthenticated candidate(s) (attempt stop a, budget wait b, connecting c)` (`100+`), after one blank line; the footer counts come from a read-only `WatchTargets::unauthenticated_summary` that skips directory-held addresses and our own listener; the wait has its own predicate (any dial in flight other than our own listener, or a `Connecting` entry with no older data) and keeps waiting to the deadline while there is no row; tests set a longer wait through `set_list_wait`; `msg send` still reads the mDNS peers until 23b.

### Task 23b: `msg send` — directory destinations, registry, offer sequence and settlement

**Files:** Modify `messaging/net_jobs.rs` (`NetJob::Send` carries the copied table and the IPC acceptance `Instant`), `host.rs`

- Until Task 24 plumbs the real IPC acceptance time, `dispatch_ipc_request` fills `NetJob::Send`'s acceptance `Instant` with `Instant::now()` (the first-job deadline starts slightly late; harmless; Task 24 replaces it).

- [x] **Step 1: Write failing tests**: destinations only from directory rows, `expect` always the row's instance (ends refinement 8); the composition `dial_lan` → `Registry::register` → `initiate` → `current(mark)` → `send_over` (a cutover between handshake and body gives `NotSent`, no body written); **offer sequence**: newest used ticket first, then newest first, ≤ 4, a fresh connection after each refusal, then one bare try that keeps `expect` and returns `NoBudget` (not sent, no dial) when the budget is empty; the first non-refusal end stops tickets at that address; refusals are not remembered by the next send; the shared hourly retry (no second concurrent retry with the watcher); a live directory entry ignores the attempt stop; the tried record is keyed by `(instance, terminal UUID, addr)`; route refusals reach `record_route_refusal`.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): send through authenticated peers with tickets first under the epoch registry (#357)`
  As built: the send path lives in the new `messaging/net_send.rs` (`send_to`, `select_destinations`, `SendEnv` / `SendKit`); the per-step dial (`run_step` / `bare_step`: route refusal, register, endpoints, initiate, settle, `on_peer_proved`) moved behavior-neutrally from `mirror_watch_dial.rs` into the new `messaging/dial_step.rs` and is shared by the watcher and send; the offers of one destination share one 1.5 s `CONNECT_TIMEOUT`; `msg send` checks only the attempt stop before a bare try and records every end through `on_initiator_end` (it does not wait out the address backoff); message connections install no ticket and record no verified listener; `NetContext.peers` is gone; an oversized message is a local `NotSent` before any wait or dial; a same-noriba destination is not reachable until Task 24 (Step 0 also found the 23a probe's missing row was a bare host that never publishes a roster).

### Task 23c: `msg send` — outcomes, #40 retries, `--all` and ambiguity

**Files:** Modify `messaging/net_jobs.rs`; `tests/messaging_host.rs:972-1018` (#40 late peer) rewritten on the directory

- [x] **Step 1: Write failing tests**: `WrongPeer` / `BadTag` / `Io` do not touch live entries or mirrors; `WrongPeer` on a stale entry removes it; `Unknown` stops single-target sends and #40 retries; `--all` continues and reports per target; `NotSent` moves on without extending the first deadline; a paused address yields the reason with `HH:MM`; ambiguity rules of spec 5.4 (live over stale, prefix on both sides, two live rows).
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): stop on uncertain deliveries and report per-target outcomes for msg send (#357)`
  As built: `deliver_plan` returns a `PlanReport` of per-attempt `SendOutcome`s; a single-target send stops on `Unknown` (`SendFailure::Uncertain`, no #40 retry), `--all` goes on and answers `Message delivered to N terminal(s); delivery uncertain for M terminal(s) (<host>, <host>)`; every selection (id, role, `--all`, and the #40 retry, which computes live-held UUIDs from the unfiltered rows) drops a stale copy of a UUID a live row holds; a send's `Io` ends are recorded at that address in the watcher's `WatchTargets` (`on_unreachable` / `on_silent`, once per address per plan, never after a proof) and any end past the handshake (`Written` / `Unknown`, not `Cutover`) calls `on_proved`, all under the epoch check and without the send waiting a backoff out; a paused address's `HH:MM` reason is given for single-target sends only (`--all` with every target `NotSent` keeps the unchanged failure); exit codes and per-target IPC fields are Task 25.

### Task 24: Same-noriba delivery and bounded incoming queue

**Files:** Modify `crates/noriba-gui/src/viewer/ipc.rs` (`PendingRequest` gets `accepted_at: Instant`), `app/viewer.rs` (passes it on), `app/messaging.rs` (`dispatch_ipc_request(&mut self, req, accepted_at: Instant)`: a full UUID of a same-noriba terminal → deliver on the UI thread; `NetJob::Send` carries `accepted_at`), `messaging/host.rs` (`incoming_queue` cap 256 + dropped counter)

- [x] **Step 1: Write failing tests** (on `AppState`, the App cannot be built in `cargo test`): delivered without TCP through the same UUID / role / sanitation checks, `wake()` called; project Y terminals never listed or reached from project X (`--all` and `msg list`); a full UUID wins over a directory row with the same UUID; a blocked remote send does not delay it; a full queue → `NotSent`; an expired job is not delivered; a named invariant test `received_message_needs_exact_target_id_and_role`.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post review**
  Commit: `feat(gui): deliver same-noriba messages straight into the project queue (#357)`
  As built: `IncomingQueue` (cap 256, drop counter, wake on success, logs counts only) is the one receive path for network and same-noriba messages; a full UUID of a same-noriba terminal is delivered on the UI thread by `deliver_same_noriba_now` (deadline from `PendingRequest.accepted_at`, `payload_fits`, enqueue only); prefix / role / `--all` go to the worker, whose `select` returns `SameNoriba` / local targets that end the discovery wait at once and are queued by `deliver_local` before any dial; the sender's own joined terminal is reached by role / `--all` as on `main`; `--all` with a full UUID reaches both the local terminal and a remote row with that UUID.

### Task 25: IPC per-target results, `noriba-cli` exit 3, status reasons

**Files:** Modify `crates/noriba-viewer/src/protocol.rs` (additive `targets: Vec<TargetOutcome>` with `#[serde(default)]`), `crates/noriba-gui/src/bin/noriba-cli/main.rs` / `ipc.rs`, `msg status` text (dropped counts, epoch-discard counts, **N4** `route leaves the LAN` / `network interface list unavailable`)

- [x] **Step 1: Write failing tests**: exact CLI strings of spec 5.3 (uncertain single target, mixed `--all`, exit 3); no IPC reply after the request was written (timeout, EOF, reset, "not responding") → uncertain, exit 3, no resend; an old-format response prints the old text; the two route reasons are distinct.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post review**
  Commit: `feat(cli): report uncertain deliveries with exit code 3 and show route reasons in msg status (#357)`
  As built: `IpcResponse.targets` is additive (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`); the CLI decision is one pure function in `noriba-cli/send_result.rs` (`settle` / `send_verdict` / `no_reply_verdict`) and `ipc::exchange` splits a request that could not be written (exit 1, `cannot communicate`) from a lost reply after it was written (`msg send`: `delivery uncertain: noriba did not answer after the message was sent (<why>) ...`, exit 3, never resent; `NOT_RESPONDING` is a shared constant); `msg status` adds `Incoming-Dropped:`, `Epoch-Discards:` and one `Route-Refused:` line per address (`route leaves the LAN`, `network interface list unavailable`, `connection source address changed`), built by a pure `status_view`; the en / ja guides, the repo skill and `msg send --help` (`EXIT: 0 delivered, 1 not delivered, 2 usage error, 3 delivery uncertain`) document it.

### Task 26: App — epoch cutover, discards, notifications

**Files:** Modify `app/messaging.rs` (also `App::messaging_failed`'s stored passcode → `Zeroizing<String>`), `app/passcodes.rs`, `app/deliveries.rs`, `app/remote_input_apply.rs`, `app/delivery_queue.rs` (on cutover `drop_source(Message)` + `drop_source(RemoteReply)` for every terminal of the project, counted with `add_epoch_discards`; Enter of already pasted text still pressed), `messaging/host.rs` (`IncomingMessage.epoch`), `messaging/remote_input.rs` (`IncomingInput.epoch`), `app/os_notify.rs`, `messaging/startup.rs` (`Zeroizing<String>`)

- [x] **Step 1: Write failing tests**: a dialog save that changes passcode or name calls `advance_epoch` when the running settings switch (no wait for the credential store; store failure → "may revert after restart" notice); messaging off / passcode cleared / project deleted ends the epoch and drops the guard on deletion; the old host stops accepting and `Registry::cutover` runs before the new host starts; stale results ignored; `IncomingMessage` / `IncomingInput` of another epoch are dropped at queue insertion and at Phase A; a cutover during (a) a live mirror, (b) a pending subscriber handoff and (c) a `msg send` between the handshake and the body leaves no transport writing, and the send reports `NotSent` or `Unknown` as spec 5.7 says; discard counts in `msg status`; no plain `String` copy of the passcode stays on `App`; Phase A posts `PasscodeMismatch` respecting `os_notifications` and `OsNotifyAvailability`; background threads only bump counts and `wake()` on a state change; the IPC request enum has no variant that changes a passcode or project name (a test listing the variants).
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): cut credentials over atomically per project and notify authentication failures from the UI thread (#357)`
  As built: `app/messaging_epoch.rs` (`begin_messaging_epoch` / `end_messaging_epoch`): the epoch is the pair of `normalize_secret_input` name and passcode (`EpochCred`, `Zeroizing`); a switch takes the old host out, lets a starting builder go, cuts the old registry over, advances the guard, drains and counts what was queued, drops the old host and only then builds the new one; a rename-only rebuild is a new epoch with no farewell (spec 5.7 lines 333 / 336 / 337), a deleted project still says goodbye; `ProjectNet::host_parts()` hands each host a guard handle pinned to its epoch: a stale handle gets no send lease, no ticket plan (`offer_plan`), and `TicketPolicy` (`epoch`, `ticket_for_offer`, `accept_offer`, `mark_used`) answers with the pin and refuses on a stale handle; `IncomingQueue::push` and `Publishers::push_input` check the epoch and insert under one lock (queue / inputs -> guard; the guard is a leaf lock), Phase A drops another epoch's stamp, `drop_undelivered_of_project` drops `Message` + `RemoteReply` and keeps an already pasted Enter, all counted in `Epoch-Discards:`; `messaging_failed` keeps only the reason; an exhaustive match lists the IPC request variants (none changes a passcode or name).

### Task 27a: Project dialog — policy check and Generate button

**Files:** Create `crates/noriba-gui/src/state/modal/passcode_field.rs`; modify `state/modal/project_crud.rs`, the dialog view builder (error line under the field, "Generate" button that inserts and selects), one-line calls in `state/modal/mod.rs` / `app/modal_ops.rs`

- [x] **Step 1: Tests**: save blocked with the reason under the field for each `PolicyError`; Generate fills a compliant passcode and selects it; an empty field still means "no passcode".
- [x] **Step 2–4**: run → fail → implement → pass; `wc -l` shows `mod.rs` / `modal_ops.rs` grew by call lines only.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): enforce the passcode policy in the project dialog with a passcode generator (#357)`
  As built: `state/modal/passcode_field.rs` holds the logic; `Modal::passcode_policy_error` runs `passcode_policy::check` on the dialog's own text and Save is blocked (both `primary_enabled` and `commit_primary_action`) with a distinct reason line under the field per `PolicyError`; an empty field is `NoPasscode`; Generate is a fifth focus stop (`GENERATE_ORDINAL`; focus trap tests updated) that rolls `generate_passcode()` until it passes for the typed name, zeroizes the old text, inserts, selects all and focuses the field; the generated value is shown in clear (spec 5.8 'easy to copy') and any edit re-masks the field and refuses copy / cut again (ruling, progress.md), the reveal hash stays on `TextField` (documented: `text_field_mut` re-masks, `text_field` may report a stale `masked` until then); a click-path test goes through the hit map and the router.

### Task 27b: Project names that collide after normalization

**Files:** Modify `state/app_state.rs:471-479`, `app/modal_ops.rs:629-699` (compare with `names_collide`), boot (`app/boot.rs`)

- [x] **Step 1: Tests**: creating or renaming to a name that collides after trim + NFC + Unicode lowercase is refused; existing collisions at boot start messaging for none of them and notify like a policy failure; renaming one restores messaging.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post review**
  Commit: `feat(gui): refuse project names that collide after Unicode normalization (#357)`
  As built: one comparison, `passcode_policy::names_collide` (trim + NFC + Unicode lowercase), drives `AppState::project_name_conflict`, the dialog's `name_conflicts` (Save disabled, reason line) and the `commit_primary_action` re-check; Phase A computes the colliding set once (`sync_messaging_hosts_in` / `sync_name_collision_notices_in`): a colliding project gets no host (`NAME_COLLISION`, which comes before `NO_PASSCODE`; a running epoch ends through `end_messaging_epoch`) and one `NotifyKey::PasscodePolicy` notice per run on the UI thread, gated by `os_notifications` / `OsNotifyAvailability`; the colliding project's own rename dialog says messaging stays off until one is renamed; renaming one starts a new epoch for both (tested through a rendered frame).

### Task 27c: Stored non-compliant passcodes, CLI error, `msg leave` without a host

**Files:** Modify `app/passcodes.rs`, `app/messaging.rs:251-271`, the CLI error mapping for `msg list / send / status / join` and `terminal open --role` (`POLICY_CLI_ERROR`)

- [x] **Step 1: Tests**: a stored non-compliant passcode is kept in the store, messaging does not start, saved joins stay, one `PasscodePolicy` notification per app run, each CLI command returns the exact error and `noriba-cli` does not retry, `msg leave` works without a host and is saved.
- [x] **Step 2–4**: run → fail → implement → pass.
- [x] **Step 5: Commit, push, post security review**
  Commit: `feat(gui): keep non-compliant stored passcodes inactive with one notice and allow msg leave (#357)`
  As built: a stored passcode is judged trimmed; a non-compliant one stays in the OS store, gets no host (a running epoch ends through `end_messaging_epoch`), keeps the saved joins and comes back with a compliant passcode; `policy_notified` is keyed by (project, reason) (ruling), so the collision notice and the stored-passcode notice are each told once per project per run, the notice text fitting 200 graphemes with a 32-grapheme name; `msg list` / `send` (also the same-noriba UUID shortcut) / `status` / `join` and `terminal open --role` answer exactly `POLICY_CLI_ERROR` (exit 1, no retry; `terminal open --role` spawns nothing); `msg leave` clears and saves without a host; `commit_primary_action` hands the typed passcode on with `std::mem::take` instead of a copy; the en / ja guides and the messaging / terminal skills carry the row.

### Task 28: End-to-end availability scenarios (four commits)

**Files:** Create `crates/noriba-gui/tests/messaging_cpace_relay.rs`, `messaging_cpace_tickets.rs`, `messaging_cpace_restart.rs`, `messaging_cpace_limits.rs`: several `MessagingHost`s in one process with separate `ProjectGuard`s, injected `NetView`s, shrunk limits and `FakeClock` through the `test-support` builders. Each file is its own commit so a security reviewer reads one threat area at a time.

- [x] **28a relay and binding** (`messaging_cpace_relay.rs`): a byte-copying relay on `127.0.0.1` between A and B fails on both sides with and without tickets; the relay IP never becomes a hint, a directory addr or a verified address; A still reaches B directly; a relay keeping B's address towards A but not A's source port towards B fails on both sides; a same-PC process over loopback passes; a multi-IP responder (`127.0.0.2` on Windows; on macOS the host's own non-loopback IPv4 when present, else the test logs and returns, recorded in the QA item as Windows-proven) is tested **at the `initiate` / `respond` level on a raw `TcpStream` with `Endpoints::of_initiator`**, because `dial_lan` maps every `127.x` to `127.0.0.1`.
  Commit: `test(gui): cover relays and endpoint binding end to end (#357)`
  As built: no implementation change was needed; a byte-copying `Relay` (source IP `127.0.0.2`, on macOS the host's LAN IPv4) and a `RawResponder` handle are stopped and joined at the end of each test; bare relayed sends pause the relay's address and spend one guess on B, ticketed ones only back the address off and leave B's budget unchanged; the relay's address (on A) and its source IP (on B) never become a dial hint, a verified listener, a directory row or a reserve hint; A still reaches B directly; the multi-IP case runs at `initiate` / `respond` level with `Endpoints::of_initiator`.
- [x] **28b tickets and refusals** (`messaging_cpace_tickets.rs`): two forged refusals inside one send, then the next send is ticketed; a squatter on B's old address refusing forever while A's send budget is empty → A→B still ticketed; simultaneous A→B and B→A reconnects, then empty budgets → tickets still work; 20 ticketed sends without a refusal; 3–4 publisher-only tickets in a row, then a ticketed connect; a mirror lasting > 24 h then dropped → reconnect with tickets and the reserve still admits B's IP.
  Commit: `test(gui): cover tickets, forged refusals and long mirrors end to end (#357)`
  As built: no implementation change was needed; `tests/messaging_cpace_tickets.rs` + `messaging_cpace_tickets/harness.rs` (a `Forger` raw responder answering type 0x03, a `Subscriber`, the MasterKey derived once outside timed sections); three `test-support` reads were added in `guard/mod.rs`, `guard/tickets.rs` and `registry.rs`; a `settle` helper waits until the round's new tickets are installed on both sides (per-side eviction order may differ at the cap of 4); the flood case (Task 20b carry-over) waits for the A->B ticketed reconnect itself and proves it entered by B's reserve while B's receive budget is empty and the normal tier full; forged refusals leave no pause and no address backoff; a ticketed send makes exactly one connection.
- [x] **28c restarts and passcode changes** (`messaging_cpace_restart.rs`): B restarts at the same address → the mirror learns the new B while `msg send` stops with `WrongPeer` before the body; the passcode-change flow with 3 hosts and one typo (spec 5.7) reconnects within seconds; same name / other passcode stops after one try per address with one notification; a cutover during a live mirror and during a send leaves no old-epoch writes.
  Commit: `test(gui): cover peer restarts and passcode changes end to end (#357)`
  As built: no implementation change was needed; the 28a / 28b helpers moved first into `tests/messaging_cpace_common/` (behaviour-neutral commit); `MessagingHost::new_with_discovery_on_port` (test-support, loopback only) restarts B at its known address while production keeps `bind_dynamic_listener` through one `build`; the tests cover the restart (the mirror learns the new instance, `msg send` stops with `WrongPeer` before the body), the 3-host passcode change with one typo, same name / other passcode (one try per address, one notice) and cutovers during a live mirror and during a send (the old host dropped before the next one is built; no old-epoch writes).
- [x] **28f (added during execution) the flaky latecomer test** (`messaging_loopback.rs`): it failed about 45 % of runs alone. Its root causes were two regressions of this branch, both fixed with failing unit tests first.
  As built: (1) `WatchTargets` dials a record that names this PC (TXT host equal to ours, or an address, IPv4 or IPv6, from the interface table read through `route::own_ip_addrs` on the first record and every local refresh) at `127.0.0.1:port`, as main's `candidate_addrs` did (spec 5.4 '今と同じ: host.rs:382-384'); loopback addresses are not folded and our own listen port is never dialled. (2) `PeerTable` keeps an admitted IPv4 address when a record already holds 4 addresses: it replaces a stored IPv6 only after `admit_ip` accepts it (the per-IP 16-record cap and protected records unchanged), so a dual-stack peer with 4+ IPv6 addresses is no longer left undialable. Spec 5.4 has clarifications at the candidate-source line and the cap line. The latecomer test waits for the row and asserts that it is backed by an authenticated directory entry. The two-PC case has no integration test; it is noted for the QA of Gate 1.
- [x] **28d limits and fake peers** (`messaging_cpace_limits.rs`): a forged mDNS record pointing at B's other-project port does not stop A↔B; many fake peers on one IP's ports do not block A's ticketed reconnect to B; a zero-terminal peer gets an empty list and no 6 s redial loop; connect-and-close loops from one IP meet backoff after 4 free closes.
  Commit: `test(gui): cover admission limits and fake peers end to end (#357)`
  As built: no implementation change was needed; the 28b settle helpers moved to `tests/messaging_cpace_common/` (behaviour-neutral commit); a real other-project host stands in for the forged record (A pauses that address after one bare try, never B's); 20 silent 127.0.0.1 listeners fed as records hold A's bare dial while the ticketed reconnect to B passes with both receive budgets empty; a zero-terminal peer is live with an empty list and gets no new connection in a 14 s window (a 6 s redial mutation fails at that window); the 5th close of one IP starts a stall and the 6th is closed with no thread spawned.
- [x] **After each**: run it until green, fixing the implementation, not the tests; run it 5× for flakiness; `cargo test --workspace -q 2>&1 | awk '/^test result:/'`, check-win / check-mac; push and post a security review per commit.

---

## Phase 5: Documents and gates

### Task 29: ADRs, QA manifests, rules and skills

**Files:**
- Create: `docs/adr/0038-cpace-handshake-tickets-and-guess-budgets.md`, `docs/adr/0039-authenticated-peer-directory-and-in-process-delivery.md` (English, `docs/adr/README.md` format, linking the spec). 0038: own CPace vs `pakery-cpace` / `pake-cpace`, scalar sampling and random sid, endpoint binding, tickets in the TLS PSK-resumption style, budgets and settlement, epochs, passcode policy and `unicode-normalization`, `if-addrs` and `socket2`, the ADR 0025 exception for `Hello.listen_port`, out-of-scope paths (NAT, TCP-terminating products, VPN prefixes equal to or more specific than the LAN — N1), the legacy-nonce note (refinement 10), and that `if-addrs` pulls `windows-sys` (not `windows-rs`) and already reached `noriba-messaging` through `mdns-sd`, so the pure-Rust crate rule holds. 0039: TXT tag, directory, `MAX_MIRROR_PEERS` 32 and the 32-PC roster limit, in-process delivery ("same path" exception), `SendOutcome`, verified listener addresses.
- Modify: `docs/adr/0021-*.md`, `0022-*.md`, `0025-*.md` (Status + "Later changes"), `docs/adr/README.md` (index rows)
- Modify: `docs/qa/messaging.toml`, `docs/qa/os-notify.toml` (items per spec §6 "QA マニフェスト", `introduced = "v0.14.0"`, refs `noriba-messaging[lib]::...` / `noriba-gui[test:messaging_cpace_relay]::...` (and `_tickets`, `_restart`, `_limits`))
- Modify: `.agents/rules/invariants.md` (spec 5.10 list), `.claude/skills/noriba-messaging/SKILL.md` error table (policy error; delivery uncertain, exit 3), then sync to `~/.dotfiles/claude/skills/` (`cp` + `diff`, no push)
- Modify: user docs on `msg list` / passcodes (`grep -rn "passcode\|msg list" docs/*.md README*.md`)

- [x] **Step 1: Write** the ADRs and notes; **Step 2: Run** `cargo xtask qa lint` and fix every reference.
- [x] **Step 3: Run** `cargo xtask qa run --gates lint,build,test,link` (no WebView tests in parallel; check C: free space first) and `cargo tree -p noriba-gui -e features --no-dev-dependencies | grep test-support` (prints nothing: the release build does not enable it).
- [x] **Step 4: Commit, push, post review**
  Commit: `docs: add ADRs 0038 and 0039, QA items and rule updates for the CPace handshake (#357)`
  As built: also `refactor(gui)` b3322c6e (the producer-less `InboxEvent::PeerGone` removed, the gallery NameEntry gains Generate); QA items MSG-119..126 and OSNOTIFY-016 / 017 at v0.14.0 (MSG-142 / 121 Windows-only with a NOTE, the two-PC IPv4-at-cap case a NOTE above MSG-127); every Task 29 carry-over of the SDD ledger handled; `qa run --gates lint,build,test,link` on Windows: 521 items pass, 0 fail.
- [ ] **Step 5: Hand off** to `noriba-doc-sync` (PR Ready after a final whole-branch security review) and later `noriba-release-gate` when 洋一郎さん decides the release (every PC must be upgraded together: NRB2 does not talk to older versions).
