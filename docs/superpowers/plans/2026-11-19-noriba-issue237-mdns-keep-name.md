# mDNS Name Keeping and Periodic Re-query Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A joined terminal stays visible from other PCs: its mDNS names never change on a network change, and every browser re-queries every 5 minutes and right after a wake from sleep.

**Architecture:** All changes live in `crates/noriba-messaging/src/discovery.rs`. Registration turns probing off (`set_requires_probe(false)`) and uses a per-daemon SRV host `noriba-<hex8>.local.`, so mdns-sd's self-conflict rename cannot happen and no OS hostname is claimed. The existing browse thread re-issues `daemon.browse(SERVICE_TYPE)` (swapping its receiver, never `stop_browse`) when 5 minutes have passed since the last browse or when the wall clock stepped 30 s or more between two 150 ms turns (sleep).

**Tech Stack:** Rust, `mdns-sd` 0.21.5, `rand` 0.8 (already a dependency of `noriba-messaging`).

**Spec:** [`docs/superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md`](../specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md)

**Issue:** #237 (branch `feature/issue-237-mdns-keep-name`)

**Security Review:** Not Required

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon; the code is OS-neutral.
- Single-line English commit messages ending with `(#237)`, English comments.
- Source file size limit: ~1,000 lines (#77); `discovery.rs` is 487 lines today and ends near 700.
- `cargo check-win` and `cargo check-mac` pass with zero warnings; `cargo fmt --all --check` is clean.
- `noriba-gui` is not modified: `MessagingHost::new_with_discovery` keeps calling `browse_peers_continuous` and `register_terminal` with the same signatures.
- Keep §13 invariants: one browse per daemon, never `stop_browse`, the UI thread never waits on discovery.
- The tests use real mdns-sd daemons on the local host (like the existing `a_continuous_browse_survives_a_stop_browse_on_the_same_daemon`); they touch no user data.

---

## Phase 1: Registration

### Task 1: Register without probing under a noriba-only host label

**Files:**
- Modify: `crates/noriba-messaging/src/discovery.rs`
- Test: `crates/noriba-messaging/src/discovery.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces: `fn new_host_label() -> String` (private), `DiscoveryService { daemon, host_label: String }`, `terminal_service_info(project_hash, terminal_id, role, host_name, host_label, desc, port)` (private, gains `host_label: &str` after `host_name`). Public API unchanged.

- [x] **Step 1: Write the rename regression test (runs against today's code)**

Add to `mod tests`:

```rust
    /// #237: a probing registration renames itself when it hears another
    /// answer for its instance (mdns-sd also hears its own packets after a
    /// Wi-Fi reconnect that way). Without probing nothing is renamed.
    #[test]
    fn a_second_daemon_registering_the_same_instance_is_not_renamed() {
        const PROJECT: &str = "4444444444444444444444444444444444444444444444444444444444444444";
        let first = DiscoveryService::new().expect("daemon");
        let second = DiscoveryService::new().expect("daemon");
        let events = second
            .daemon
            .as_ref()
            .expect("enabled")
            .monitor()
            .expect("monitor");
        let a = first
            .register_terminal(PROJECT, "term-same", "dev", "host-a", None, 4400)
            .expect("register");
        // Let the first registration finish announcing before the second probes.
        std::thread::sleep(Duration::from_millis(1500));
        let b = second
            .register_terminal(PROJECT, "term-same", "dev", "host-b", None, 4400)
            .expect("register");
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut renamed = Vec::new();
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match events.recv_timeout(left) {
                Ok(mdns_sd::DaemonEvent::NameChange(change)) => renamed.push(format!("{change:?}")),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = first.unregister(&a);
        let _ = second.unregister(&b);
        assert!(renamed.is_empty(), "the second registration was renamed: {renamed:?}");
    }
```

- [x] **Step 2: Run it and verify it fails today**

Run: `cargo test -p noriba-messaging --lib discovery::tests::a_second_daemon_registering_the_same_instance_is_not_renamed`
Expected: FAIL with `the second registration was renamed: [DnsNameChange { ... }]`.
If it passes on today's code, STOP: the test does not reproduce the rename; report to the controller / human instead of going on.

- [x] **Step 3: Write the registration shape test and update the existing shape test**

Add:

```rust
    #[test]
    fn the_registered_service_skips_probing_and_uses_a_noriba_host_label() {
        let label = new_host_label();
        let hex = label
            .strip_prefix("noriba-")
            .and_then(|s| s.strip_suffix(".local."))
            .expect("noriba-<hex8>.local.");
        assert_eq!(hex.len(), 8, "{label}");
        assert!(hex.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "{label}");
        let info = terminal_service_info(HASH, "term-1", "dev", "my host", &label, None, 4000)
            .expect("service info");
        assert!(!info.requires_probe());
        assert_eq!(info.get_hostname(), label);
        assert_eq!(info.get_property_val_str("host"), Some("my host"));
    }
```

In `the_registered_service_carries_the_subtype_under_the_base_type`, call
`terminal_service_info(HASH, "term-1", "dev", "my host", "noriba-0000abcd.local.", None, 4000)`
and change the hostname assertion to `assert_eq!(info.get_hostname(), "noriba-0000abcd.local.");`.

- [x] **Step 4: Run and verify the new test fails to compile**

Run: `cargo test -p noriba-messaging --lib discovery::tests`
Expected: compile error, `new_host_label` not found and `terminal_service_info` takes 6 arguments.

- [x] **Step 5: Implement**

Add near `instance_name`:

```rust
/// The SRV host of one daemon (spec §5.1): `noriba-<8 hex>.local.`, random per
/// daemon, so it never claims the OS hostname (the OS's own mDNS responder
/// owns that) nor collides with a PC of the same name. TXT `host` keeps the
/// display name.
fn new_host_label() -> String {
    format!("noriba-{:08x}.local.", rand::random::<u32>())
}
```

Change `terminal_service_info` to take `host_label: &str` after `host_name`, pass it as the hostname to `ServiceInfo::new` (drop the `host_label` built from `host_name`), and turn probing off:

```rust
    let mut info = ServiceInfo::new(
        &subtype_domain(project_hash),
        &instance_name(terminal_id, port),
        host_label,
        "",
        port,
        properties,
    )?
    .enable_addr_auto();
    // #237: a probe makes mdns-sd 0.21.5 rename the service when it hears its
    // own announcement after a network change (it does not filter its own
    // packets), and a browser then loses the old name 120 s later. The
    // instance name carries the terminal UUID and the host label is random,
    // so there is nothing to defend by probing.
    info.set_requires_probe(false);
    Ok(info)
```

Add `host_label: String` to `DiscoveryService`, set it to `new_host_label()` in both `new()` and `disabled()`, and pass `&self.host_label` from `register_terminal`. Update the `DiscoveryService` doc / the `terminal_service_info` doc line to say the SRV host is the daemon's label.

- [x] **Step 6: Run the tests and the cross-target checks**

Run: `cargo test -p noriba-messaging` → all PASS (the two new tests, the existing stop_browse test, and the integration tests in `crates/noriba-messaging/tests/discovery.rs`).
Run: `cargo test -p noriba-gui --test messaging_loopback --test messaging_host` → PASS (discovery still works end to end; `messaging_host.rs:521` uses a real daemon).
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac` → clean.

- [x] **Step 7: Commit, push and create the draft PR**

Commit: `fix(messaging): register mDNS services without probing under a noriba-only host label (#237)`
Push: `git fetch && git push -u origin feature/issue-237-mdns-keep-name`
Draft PR:
`gh pr create --draft --title "Messaging: keep mDNS names across network changes and re-query every 5 minutes and after sleep" --body "Closes #237."` (body may add a short summary of the spec).

---

## Phase 2: Re-query

### Task 2: Re-issue the browse every 5 minutes and after a wall-clock jump

**Files:**
- Modify: `crates/noriba-messaging/src/discovery.rs`
- Test: `crates/noriba-messaging/src/discovery.rs`

**Interfaces:**
- Consumes: the browse thread of `browse_peers_continuous`.
- Produces:
  - `pub const REQUERY_EVERY: Duration` (5 min), `pub const CLOCK_JUMP: Duration` (30 s)
  - `pub(crate) struct BrowseTiming { requery_every: Duration, clock_jump: Duration, now_wall: Arc<dyn Fn() -> SystemTime + Send + Sync> }` with `Default`
  - `fn requery_reason(since_browse: Duration, wall_step: Option<Duration>, timing: &BrowseTiming) -> Option<&'static str>`
  - `pub(crate) fn browse_with(&self, project_hash: &str, table: Arc<PeerTable>, timing: BrowseTiming) -> Result<BrowseHandle, Box<dyn std::error::Error>>`
  - `BrowseHandle::requery_count(&self) -> u64`
  - `browse_peers_continuous` keeps its signature and calls `browse_with(.., BrowseTiming::default())`.

- [x] **Step 1: Write failing tests**

```rust
    fn timing(requery_every: Duration, offset: Arc<std::sync::atomic::AtomicI64>) -> BrowseTiming {
        BrowseTiming {
            requery_every,
            clock_jump: CLOCK_JUMP,
            now_wall: Arc::new(move || {
                let o = offset.load(Ordering::Relaxed);
                let now = std::time::SystemTime::now();
                if o >= 0 {
                    now + Duration::from_secs(o as u64)
                } else {
                    now - Duration::from_secs(o.unsigned_abs())
                }
            }),
        }
    }

    #[test]
    fn requery_reason_prefers_a_wake_and_ignores_a_clock_going_back() {
        let t = BrowseTiming::default();
        assert_eq!(requery_reason(Duration::ZERO, Some(Duration::from_millis(150)), &t), None);
        assert_eq!(requery_reason(REQUERY_EVERY, Some(Duration::from_millis(150)), &t), Some("interval"));
        assert_eq!(requery_reason(Duration::ZERO, Some(CLOCK_JUMP), &t), Some("wake"));
        assert_eq!(requery_reason(REQUERY_EVERY, Some(CLOCK_JUMP), &t), Some("wake"));
        // A clock set back gives no step at all.
        assert_eq!(requery_reason(Duration::ZERO, None, &t), None);
    }

    #[test]
    fn a_continuous_browse_requeries_after_the_interval_and_keeps_receiving() {
        const PROJECT: &str = "5555555555555555555555555555555555555555555555555555555555555555";
        let browser = DiscoveryService::new().expect("daemon");
        let table = PeerTable::new();
        let offset = Arc::new(std::sync::atomic::AtomicI64::new(0));
        let mut handle = browser
            .browse_with(PROJECT, Arc::clone(&table), timing(Duration::from_millis(300), offset))
            .expect("browse");
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && handle.requery_count() < 2 {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(handle.requery_count() >= 2, "requeries: {}", handle.requery_count());

        let registrar = DiscoveryService::new().expect("daemon");
        let instance = registrar
            .register_terminal(PROJECT, "term-after-requery", "dev", "h", None, 4326)
            .expect("register");
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline
            && !table.snapshot().iter().any(|p| p.terminal_id == "term-after-requery")
        {
            table.wait_for_change(Duration::from_millis(200));
        }
        handle.stop();
        registrar.unregister(&instance).expect("goodbye");
        assert!(
            table.snapshot().iter().any(|p| p.terminal_id == "term-after-requery"),
            "the re-issued browse still receives: {:?}",
            table.snapshot()
        );
    }

    #[test]
    fn a_wall_clock_jump_requeries_at_once_and_a_step_back_does_not() {
        const PROJECT: &str = "6666666666666666666666666666666666666666666666666666666666666666";
        let browser = DiscoveryService::new().expect("daemon");
        let offset = Arc::new(std::sync::atomic::AtomicI64::new(0));
        let mut handle = browser
            .browse_with(PROJECT, PeerTable::new(), timing(Duration::from_secs(3600), Arc::clone(&offset)))
            .expect("browse");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(handle.requery_count(), 0, "no requery before the jump");

        offset.store(3600, Ordering::Relaxed); // one hour of sleep
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline && handle.requery_count() == 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(handle.requery_count(), 1, "a wake re-issues the browse once");

        offset.store(-3600, Ordering::Relaxed); // the clock is set back
        std::thread::sleep(Duration::from_millis(600));
        handle.stop();
        assert_eq!(handle.requery_count(), 1, "a clock set back re-issues nothing");
    }
```

- [x] **Step 2: Run and verify failure**

Run: `cargo test -p noriba-messaging --lib discovery::tests`
Expected: compile errors (`BrowseTiming`, `browse_with`, `requery_count`, `requery_reason`, `CLOCK_JUMP` missing).

- [x] **Step 3: Implement**

Add the imports `std::sync::atomic::AtomicU64` and `std::time::{Instant, SystemTime}`, then:

```rust
/// The browse thread re-issues its browse when this long has passed since the
/// last one (#237 spec §5.2). mdns-sd's own re-query backs off to 3600 s, so
/// without it a peer whose announcements were lost can stay unseen for an hour.
pub const REQUERY_EVERY: Duration = Duration::from_secs(5 * 60);

/// A wall-clock step at least this large between two turns of the browse
/// loop (150 ms apart) means the process was suspended, i.e. the host slept:
/// the browse is re-issued at once. Same code on Windows and macOS.
pub const CLOCK_JUMP: Duration = Duration::from_secs(30);

/// When the browse thread re-issues its browse; tests shorten it.
#[derive(Clone)]
pub(crate) struct BrowseTiming {
    pub(crate) requery_every: Duration,
    pub(crate) clock_jump: Duration,
    pub(crate) now_wall: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

impl Default for BrowseTiming {
    fn default() -> Self {
        Self {
            requery_every: REQUERY_EVERY,
            clock_jump: CLOCK_JUMP,
            now_wall: Arc::new(SystemTime::now),
        }
    }
}

/// Why the loop re-issues the browse now, if it should: `wake` when the wall
/// clock stepped `clock_jump` or more since the previous turn (`None` = it went
/// back, which is no wake), else `interval` once `requery_every` has passed.
fn requery_reason(
    since_browse: Duration,
    wall_step: Option<Duration>,
    timing: &BrowseTiming,
) -> Option<&'static str> {
    if wall_step.is_some_and(|step| step >= timing.clock_jump) {
        Some("wake")
    } else if since_browse >= timing.requery_every {
        Some("interval")
    } else {
        None
    }
}
```

`BrowseHandle` gains `requeries: Arc<AtomicU64>` and:

```rust
    /// How many times the thread re-issued its browse (interval or wake).
    pub fn requery_count(&self) -> u64 {
        self.requeries.load(Ordering::Relaxed)
    }
```

Move the body of `browse_peers_continuous` into `browse_with(&self, project_hash, table, timing)`; `browse_peers_continuous` becomes `self.browse_with(project_hash, table, BrowseTiming::default())`. The disabled branch returns a handle with a zero counter. In the thread, before `recv_timeout`:

```rust
                let mut last_browse = Instant::now();
                let mut prev_wall = (timing.now_wall)();
                while !flag.load(Ordering::Relaxed) {
                    let wall = (timing.now_wall)();
                    let step = wall.duration_since(prev_wall).ok();
                    prev_wall = wall;
                    if let Some(reason) = requery_reason(last_browse.elapsed(), step, &timing) {
                        // A new browse replaces the daemon's listener for the
                        // type and restarts its query backoff; the old receiver
                        // is dropped, which ends its re-query chain. The cache
                        // is kept (no `stop_browse`).
                        tracing::debug!("mDNS browse re-issued ({reason})");
                        match daemon.browse(SERVICE_TYPE) {
                            Ok(next) => {
                                receiver = next;
                                last_browse = Instant::now();
                                requeries.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(e) => {
                                tracing::warn!("mDNS browse could not be re-issued: {e}");
                                break;
                            }
                        }
                    }
                    match receiver.recv_timeout(Duration::from_millis(150)) {
                        // ... the existing arms unchanged; in the `SearchStopped`
                        // arm also set `last_browse = Instant::now();` after the
                        // successful re-issue.
                    }
                }
```

Extend the doc comment of `browse_peers_continuous` with one paragraph: the thread re-issues the browse every `REQUERY_EVERY` and after a `CLOCK_JUMP`, by replacing its own receiver, so the one-browse-per-daemon rule still holds.

- [x] **Step 4: Run the tests and the checks**

Run: `cargo test -p noriba-messaging --lib discovery::tests` → all PASS; run it 3 times to check for flakes.
Run: `cargo test -p noriba-messaging` and `cargo test -p noriba-gui --test messaging_loopback --test messaging_host` → PASS.
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac` → clean.
Check: `wc -l crates/noriba-messaging/src/discovery.rs` stays under ~1,000.

- [x] **Step 5: Commit, push and post the review verdict**

Commit: `feat(messaging): re-issue the mDNS browse every 5 minutes and after a wake from sleep (#237)`
Push: `git fetch && git push origin feature/issue-237-mdns-keep-name`
Post review: `gh pr comment <PR> --body "### Task 2 Review Complete: ..."`

---

## Phase 3: Rules and QA

### Task 3: Invariant and QA manifest entries

**Files:**
- Modify: `.agents/rules/invariants.md` (§13 Discovery Registration & Browsing)
- Modify: `docs/qa/messaging.toml`

**Interfaces:**
- Consumes: the test names from Tasks 1 and 2.

- [x] **Step 1: Update the invariant**

Append to the `Discovery Registration & Browsing` bullet in §13:

> A terminal registers with `set_requires_probe(false)` under its daemon's SRV host `noriba-<hex8>.local.` (random per daemon; TXT `host` is the display name), because a probing registration renames itself on its own echoed packets after a network change (#237). The browse thread re-issues `browse` every `REQUERY_EVERY` (5 min) and after a wall-clock step of `CLOCK_JUMP` (30 s) between two turns, by replacing its own receiver (still one browse per daemon, never `stop_browse`).

- [x] **Step 2: Add QA items after MSG-050**

```toml
[[item]]
id = "MSG-051"
title = "mDNS registration never renames itself (#237): a terminal registers without probing under a random noriba-<hex8>.local. SRV host (TXT host keeps the display name), so a second answer for its instance, like its own packet echoed after a Wi-Fi reconnect, changes neither the instance nor the host name"
introduced = "v0.7.1"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-messaging[lib]::discovery::tests::the_registered_service_skips_probing_and_uses_a_noriba_host_label",
  "noriba-messaging[lib]::discovery::tests::a_second_daemon_registering_the_same_instance_is_not_renamed",
  "noriba-messaging[lib]::discovery::tests::the_registered_service_carries_the_subtype_under_the_base_type",
]

[[item]]
id = "MSG-052"
title = "mDNS browse re-query (#237): the continuous browse re-issues its query every 5 minutes and at once after a wall-clock jump of 30 s or more (wake from sleep), not when the clock is set back, and keeps receiving peers afterwards"
introduced = "v0.7.1"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-messaging[lib]::discovery::tests::requery_reason_prefers_a_wake_and_ignores_a_clock_going_back",
  "noriba-messaging[lib]::discovery::tests::a_continuous_browse_requeries_after_the_interval_and_keeps_receiving",
  "noriba-messaging[lib]::discovery::tests::a_wall_clock_jump_requeries_at_once_and_a_step_back_does_not",
  "noriba-messaging[lib]::discovery::tests::a_continuous_browse_survives_a_stop_browse_on_the_same_daemon",
]

[[item]]
id = "MSG-053"
title = "Two real machines (#237): turning a Mac's Wi-Fi off and on keeps its noriba mDNS instance and host names, and the Windows side lists it once and keeps it"
introduced = "v0.7.1"
os = ["windows", "macos"]
kind = "manual"
reason = "other"
recheck = "when-touched"
paths = [
  "crates/noriba-messaging/src/discovery.rs",
]
steps = """
1. On a Mac on Wi-Fi and a Windows PC in the same project, join one terminal on each (noriba-cli msg join --role mac / --role win).
2. On Windows, run noriba-cli msg list: the Mac terminal is listed once.
3. On the Mac, turn Wi-Fi off and on again (a few seconds), twice.
4. On Windows, send a PTR query for _noriba._tcp.local. (for example with a legacy-query script) and check the Mac's answer: the instance name has no ' (2)' suffix and the SRV host is still the same noriba-<hex8>.local. as before.
5. On Windows, run noriba-cli msg list again over the next 3 minutes: the Mac terminal stays listed and is never listed twice.
"""
```

- [x] **Step 3: Validate**

Run: `cargo xtask qa lint` → PASS.

- [x] **Step 4: Commit, push and post the review verdict**

Commit: `docs(qa): add MSG-051..053 and the discovery invariant for the mDNS rename fix and re-query (#237)`
Push: `git fetch && git push origin feature/issue-237-mdns-keep-name`
Post review: `gh pr comment <PR> --body "### Task 3 Review Complete: ..."`

---

## Review Focus

- `noriba-gui` callers of `DiscoveryService` (`messaging/host.rs`, `messaging/startup.rs`) and every test that builds one (`grep -rn "DiscoveryService::\|browse_peers_continuous" crates`) still compile and pass: `crates/noriba-messaging/tests/discovery.rs` (integration tests of the browse), `crates/noriba-gui/tests/messaging_host.rs` (real daemon at line 521) and `crates/noriba-gui/tests/messaging_loopback.rs` (the end-to-end check).
- No test or code path relies on the SRV hostname equalling the OS hostname (`grep -rn "get_hostname\|\.local\." crates`); the mirror endpoint key and `msg list` use TXT `host`.
- The re-query never runs on the UI thread and never calls `stop_browse`.
- After the release, the user guide's messaging troubleshooting text (doc-sync) mentions that a Wi-Fi reconnect no longer hides a peer.
