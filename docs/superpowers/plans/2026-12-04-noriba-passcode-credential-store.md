# Passcode Credential Store Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Keep each project's messaging passcode in the Windows Credential Manager / macOS login keychain instead of plain text in `workspace.toml`, migrating existing passcodes at startup (#332).

**Architecture:** A `PasscodeStore` trait in `noriba-gui` (Windows: one generic credential per project; macOS: one generic-password item holding a JSON table of every project) runs only on a dedicated worker thread. The UI thread sends jobs and picks the outcomes up in Phase A (`sync_passcode_store`, before `sync_messaging_hosts`). `Project.passcode` becomes a `ProjectPasscode` state (None / Loading / Set / Unreadable). `workspace.toml` keeps only a `passcode_in_store` marker. Tests always use `FakeStore`.

**Tech Stack:** Rust 1.98.1, `windows` =0.62.2 (`Win32_Security_Credentials`), `objc2-security` 0.3.2 (`SecItem`), `objc2-core-foundation` 0.3.2, `serde_json`, `uuid`.

**Spec:** [`docs/superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md`](../specs/2026-12-04-noriba-passcode-credential-store-design.md). Evidence: [`docs/superpowers/spikes/2026-12-04-keychain-prompt-spike.md`](../spikes/2026-12-04-keychain-prompt-spike.md)

**Security Review:** Required (Areas: storage and lifetime of the secret that the messaging key is derived from, the OS credential store, the workspace.toml migration). Gate 2 must check spec §4 criteria 1-7:
1. No passcode is left in `workspace.toml` (or its temp file) after migration.
2. Plain text is written only for a project whose migration has not succeeded yet. Nothing writes it after a denied or failed read.
3. No passcode or table appears in logs, notifications, CLI replies or crash reports. Errors carry only OS status codes and UUIDs.
4. A macOS table that was never read successfully is never overwritten.
5. Windows uses `CRED_PERSIST_LOCAL_MACHINE`.
6. Store names contain only UUIDs, never project names.
7. No test touches the real store.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#332)`, English comments.
- Source file size limit: ~1,000 lines (#77). `state/persist.rs` is already 947 lines: put the new passcode conversion code in a new file.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings, and `cargo fmt --all --check` must be clean.
- Hermetic tests: no test may call `WindowsCredentialStore` or `MacKeychainStore`. `App::new_test_app` must wire a `FakeStore`.
- Never touch the user's running `noriba.exe` or real data (`%APPDATA%\noriba`, the login keychain).
- Branch: `feature/issue-332-passcode-credential-store` (already has the spike doc and the spec).

## Decisions made while planning (small refinements of the spec)
- **D1 (spec §5.3)**: where the saved copy lives is tracked by `PasscodeHome`:
  - `File`: still plain text in the toml, migration pending or failed.
  - `Store`: in the credential store.
  - `Pending`: a write was sent and has no answer yet.
  - `SessionOnly`: the write failed, so the value is used until quit.

  The toml shows plain text only for `File`. Every other home is persisted as `passcode_in_store = true`, so after a restart a `SessionOnly` project shows up as `Unreadable` ("enter it again"). It never shows up as plain text.
- **D2 (spec §5.8)**: the "could not be read" hint is shown as the passcode field's **placeholder** (`Couldn't read from the OS credential store. Type it again`), and `Reading from the OS credential store…` while loading. No new widget is needed, so there is no gallery task. An empty field on a `Loading` / `Unreadable` project means "keep". Known limitation: such a passcode cannot be cleared from the dialog without first typing a new one. Delete the project, or set a new passcode and then clear it.
- **D3 (spec §5.7 / §5.8 notifications)**: app-level OS notifications reuse the reserved-terminal-id pattern of `BROWSER_DATA_TID` (`app/browser/mod.rs:201`), with a new `PASSCODE_STORE_TID` and group `"passcode_store"`. They are logged with `tracing::warn!` (UUID and code only) whether or not notifications are available.
- **D5 (2026-12-05, spec §5.6-5 revised)**: no boot cleanup. `PasscodeStore::retain`, `StoreJob::Boot.keep` and `FakeCall::Retain` are removed. A boot that did not restore `workspace.toml` (missing, broken or quarantined file) would otherwise have deleted every stored passcode. The store loses an entry only on an explicit clear or project delete (Task 9). Wherever the tasks below still mention `retain` / `keep`, D5 wins.
- **D4**: each project carries a write sequence number. An outcome is applied only when its `seq` equals the project's latest, so a slow answer to an old edit never overrides a newer one.

---

## Phase 1: Data model and the store layer

### Task 1: `passcode_in_store` marker in `PersistedProject`

**Files:**
- Modify: `crates/noriba-config/src/workspace.rs` (struct at line 33, default project at line 183, tests near line 389)

**Interfaces:**
- Produces: `PersistedProject.passcode_in_store: bool` (`#[serde(default, skip_serializing_if = "std::ops::Not::not")]`), placed right after `passcode`.

- [x] **Step 1: Write failing tests** in the existing `tests` module:
```rust
#[test]
fn passcode_in_store_marker_round_trips_without_plain_text() {
    let mut ws = sample_workspace(); // reuse the helper the passcode tests use
    ws.projects[0].passcode = None;
    ws.projects[0].passcode_in_store = true;
    let text = toml::to_string(&ws).unwrap();
    assert!(text.contains("passcode_in_store = true"), "{text}");
    assert!(!text.contains("passcode ="), "{text}");
    let parsed: WorkspaceState = toml::from_str(&text).unwrap();
    assert!(parsed.projects[0].passcode_in_store);
    assert_eq!(parsed.projects[0].passcode, None);
}

#[test]
fn missing_passcode_in_store_defaults_to_false_and_is_not_written() {
    let ws = sample_workspace();
    let text = toml::to_string(&ws).unwrap();
    assert!(!text.contains("passcode_in_store"), "{text}");
    // An old file (no marker) still loads.
    let parsed: WorkspaceState = toml::from_str(&text).unwrap();
    assert!(!parsed.projects[0].passcode_in_store);
}
```
  (Use whatever helper `passcode_round_trips_through_toml` uses. Read lines 380-415 first.)
- [x] **Step 2: Run** `cargo test -p noriba-config passcode` and confirm that it fails to compile (no field).
- [x] **Step 3: Implement** the field with the doc comment `/// #332: the passcode is kept in the OS credential store, not in this file.`, and add `passcode_in_store: false` to every struct literal (`grep -rn "PersistedProject {" crates`).
- [x] **Step 4: Verify** with `cargo test -p noriba-config`, `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and create the draft PR**
  - Commit: `feat(config): add passcode_in_store marker to persisted projects (#332)`
  - Push: `git push -u origin feature/issue-332-passcode-credential-store`
  - Create the PR:

    `gh pr create --draft --title "Messaging: keep project passcodes in the OS credential store (#332)" --body "Closes #332. Spec: docs/superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md. Plan: docs/superpowers/plans/2026-12-04-noriba-passcode-credential-store.md. Security Review: Required."`

### Task 2: `PasscodeStore` trait, errors, macOS table codec, `FakeStore`

**Files:**
- Create: `crates/noriba-gui/src/passcode_store/mod.rs`
- Create: `crates/noriba-gui/src/passcode_store/table.rs` (pure JSON codec, compiled on every OS)
- Create: `crates/noriba-gui/src/passcode_store/fake.rs`
- Modify: `crates/noriba-gui/src/lib.rs` (`pub mod passcode_store; // #332`)

**Interfaces:**
- Produces:
```rust
pub trait PasscodeStore: Send + 'static {
    /// Every passcode the store holds for `ids`. Missing entries are absent.
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError>;
    /// Store or replace one passcode.
    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError>;
    /// Remove one passcode; a missing entry is not an error.
    fn remove(&mut self, id: Uuid) -> Result<(), StoreError>;
    /// Drop every entry whose id is not in `keep` (orphans of deleted projects).
    fn retain(&mut self, keep: &[Uuid]) -> Result<(), StoreError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The user denied access (macOS errSecUserCanceled, -128).
    Denied,
    /// The stored table has a version this noriba does not know.
    UnknownFormat,
    /// The marker says "in the store" but the store has no entry.
    Missing,
    /// Any other OS failure, by status code (never the value).
    Os(i32),
}
impl StoreError { pub fn code_text(&self) -> String } // "denied" / "unknown format" / "missing" / "OS error <n>"

// table.rs
pub const TABLE_VERSION: u32 = 1;
pub fn encode_table(t: &HashMap<Uuid, String>) -> Vec<u8>;
pub fn decode_table(bytes: &[u8]) -> Result<HashMap<Uuid, String>, StoreError>; // unknown version / bad JSON -> UnknownFormat

// fake.rs: cloneable handle over Arc<Mutex<FakeInner>>
#[derive(Clone, Default)]
pub struct FakeStore { .. }
impl FakeStore {
    pub fn new() -> Self;
    /// Model the macOS single item: `set` / `remove` / `retain` re-run `load`
    /// first when the last `load` failed, and fail without writing if it fails again.
    pub fn single_item(self) -> Self;
    pub fn with_entry(self, id: Uuid, passcode: &str) -> Self;
    pub fn fail_next_load(&self, e: StoreError);
    pub fn fail_next_write(&self, e: StoreError);   // set / remove / retain
    pub fn entries(&self) -> HashMap<Uuid, String>;
    pub fn calls(&self) -> Vec<FakeCall>;           // Load(n_ids) / Set(id) / Remove(id) / Retain(n)
}
```
`StoreError` never holds a passcode. `Debug` on `FakeStore` must not print the values.

- [x] **Step 1: Write failing tests**:
  - `table.rs`:
    - `encode_then_decode_round_trips`.
    - `decode_rejects_unknown_version` (`{"version":2,"passcodes":{}}` → `UnknownFormat`).
    - `decode_rejects_garbage` (`b"not json"` → `UnknownFormat`).
    - `encoded_table_has_version_1` (contains `"version":1`).
  - `fake.rs`:
    - `fake_set_then_load`.
    - `fake_remove_missing_is_ok`.
    - `retain_drops_unknown_ids`.
    - `single_item_mode_reloads_before_writing_after_a_failed_load`: `fail_next_load(Denied)`, `load` gives `Err(Denied)`, then `set` gives `Ok` and `calls()` shows `[Load, Load, Set]`.
    - `single_item_mode_does_not_write_when_the_reload_fails`: fail two loads, `set` gives `Err(Denied)`, and `entries()` is unchanged.
- [x] **Step 2: Run** `cargo test -p noriba-gui passcode_store` and confirm the failures.
- [x] **Step 3: Implement.**
  - Table JSON shape: `{"version":1,"passcodes":{"<uuid>":"<passcode>"}}`.
  - Use `#[derive(Serialize, Deserialize)] struct Table { version: u32, passcodes: BTreeMap<Uuid, String> }`. Decode via `serde_json::Value` first, so an unknown version is detected before shape errors.
- [x] **Step 4: Verify** with `cargo test -p noriba-gui passcode_store`, `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): add PasscodeStore trait, table codec and FakeStore (#332)`
  - Push.
  - `gh pr comment <PR> --body "<review verdict>"`

### Task 3: `WindowsCredentialStore`

**Files:**
- Create: `crates/noriba-gui/src/passcode_store/windows.rs` (`#[cfg(windows)]`)
- Modify: `crates/noriba-gui/Cargo.toml` (add `"Win32_Security_Credentials"` to the `windows` features list at line 39, if missing)
- Modify: `crates/noriba-gui/src/passcode_store/mod.rs` (`#[cfg(windows)] mod windows; pub use ...`)

**Interfaces:**
- Produces:
  - `pub struct WindowsCredentialStore;`, which implements `PasscodeStore`.
  - `pub(crate) fn target_name(id: Uuid) -> String` (`"noriba/passcode/<uuid hyphenated lowercase>"`).
  - `pub(crate) fn id_from_target(name: &str) -> Option<Uuid>`.

- [x] **Step 1: Write failing unit tests**, pure, with no OS calls:
  - `target_name_is_prefix_plus_uuid`.
  - `id_from_target_parses_own_names_only`: rejects `"noriba/passcode/x"`, `"other/<uuid>"` and an upper-case prefix.
- [x] **Step 2: Run** `cargo test -p noriba-gui passcode_store::windows` and confirm it fails.
- [x] **Step 3: Implement** with the calls the spike measured (spike doc §2; the throwaway probe was not committed):
  - `set`: `CredWriteW` with `CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`, the blob being the UTF-8 bytes, and null `UserName` / `Comment`.
  - `load`: one `CredReadW` per id. On success copy the blob, then `CredFree`. `ERROR_NOT_FOUND` (HRESULT `0x80070490`) means absent. Any other error is `Os(code)`, and the whole load fails.
  - `remove`: `CredDeleteW`, with `ERROR_NOT_FOUND` treated as `Ok`.
  - `retain`: `CredEnumerateW(w!("noriba/passcode/*"), None, &mut count, &mut list)`. For each `TargetName` whose `id_from_target` is not in `keep`, call `CredDeleteW`. Finish with `CredFree(list)`. `ERROR_NOT_FOUND` from the enumerate means nothing to do.
  - Check the exact 0.62.2 signatures in `~/.cargo/registry/src/*/windows-0.62.2/src/Windows/Win32/Security/Credentials/mod.rs`.
  - A blob that is not UTF-8 is `Os(-1)` (log the UUID only).
  - Every `unsafe` block gets a `// SAFETY:` comment.
- [x] **Step 4: Verify** with `cargo test -p noriba-gui passcode_store`, `cargo check-win` and `cargo check-mac`. No test calls the real store.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): store passcodes in the Windows Credential Manager (#332)`

### Task 4: `MacKeychainStore`

**Files:**
- Create: `crates/noriba-gui/src/passcode_store/macos.rs` (`#[cfg(target_os = "macos")]`)
- Modify: `crates/noriba-gui/Cargo.toml`, macOS target deps: `objc2-security = { version = "0.3.2", default-features = false, features = ["std", "SecBase", "SecItem"] }`, plus the `objc2-core-foundation` features it needs (`CFData`, `CFDictionary`, `CFString`, `CFNumber`). Check with `cargo check-mac`.
- Modify: `crates/noriba-gui/src/passcode_store/mod.rs`

**Interfaces:**
- Produces:
  - `pub struct MacKeychainStore { table: Option<HashMap<Uuid, String>> }`, which implements `PasscodeStore`.
  - Constants: `SERVICE = "noriba"`, `ACCOUNT = "project-passcodes"`, `LABEL = "noriba project passcodes"`.
  - `pub(crate) fn status_to_error(status: i32) -> StoreError` (`-128` → `Denied`, others → `Os(status)`).
- Consumes: `table::{encode_table, decode_table}` (Task 2).

- [x] **Step 1: Write failing unit tests** in `mod.rs`, compiled on every OS. Move `status_to_error` and a pure `MacTableState` helper there:
  - `status_minus_128_is_denied`.
  - `status_other_is_os`.
  - `writes_require_a_known_table`: `MacTableState::new()` refuses `apply_set` until `loaded(..)` is called. This is the pure part of the single-item rule.
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement.**
  - The base query dictionary has `kSecClass = kSecClassGenericPassword`, `kSecAttrService`, `kSecAttrAccount`.
  - `load` (ids are ignored; the table holds every project):
    - `SecItemCopyMatching` with `kSecReturnData = true` and `kSecMatchLimit = kSecMatchLimitOne`.
    - `-25300` gives an empty table and `self.table = Some(empty)`.
    - Success decodes with `decode_table` and remembers the table.
    - An error sets `self.table = None` and returns `status_to_error`.
    - Return the table filtered to `ids`.
  - `set` / `remove` / `retain`:
    - If `self.table.is_none()`, call `self.load(&[])` first. On error, return it without writing (spec §5.4).
    - Otherwise mutate a copy of the table.
    - An empty table is deleted with `SecItemDelete` (`-25300` is ok).
    - A non-empty table is written with `SecItemUpdate(query, {kSecValueData})`. On `-25300`, `SecItemAdd` with the query plus `kSecAttrLabel` and `kSecValueData`.
    - Commit the copy to `self.table` only after the OS call succeeds.
  - Do not set `kSecUseDataProtectionKeychain` (spike M5).
  - Every `unsafe` block gets a `// SAFETY:` comment. Release CF objects through the objc2 `CFRetained` types.
- [x] **Step 4: Verify** with `cargo check-mac`, `cargo check-win` and `cargo test -p noriba-gui passcode_store`. A real-keychain run is only manual QA (Task 11).
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): store passcodes in one macOS keychain item (#332)`

### Task 5: Store worker thread

**Files:**
- Create: `crates/noriba-gui/src/passcode_store/worker.rs`

**Interfaces:**
- Produces:
```rust
pub enum StoreJob {
    /// Boot: load `load_ids` (skipped when empty), then migrate, then retain.
    Boot { load_ids: Vec<Uuid>, migrate: Vec<(Uuid, String)>, keep: Vec<Uuid> },
    Set { id: Uuid, seq: u64, passcode: String },
    Remove { id: Uuid, seq: u64 },
}
pub enum StoreOutcome {
    Loaded(Result<HashMap<Uuid, String>, StoreError>),
    Migrated(Vec<(Uuid, Result<(), StoreError>)>),
    Saved { id: Uuid, seq: u64, result: Result<(), StoreError> },
    Removed { id: Uuid, seq: u64, result: Result<(), StoreError> },
}
pub struct StoreWorker { tx: Sender<StoreJob>, rx: Receiver<StoreOutcome> }
impl StoreWorker {
    /// Spawn thread "noriba-passcode-store"; `wake` after every outcome.
    pub fn spawn(store: Box<dyn PasscodeStore>, wake: WakeFn) -> Self;
    pub fn send(&self, job: StoreJob);            // a dead worker is logged, never panics
    pub fn try_recv(&self) -> Option<StoreOutcome>;
}
```
- `Boot` order:
  1. `load` when `load_ids` is non-empty, sending `Loaded`.
  2. On macOS a failed load skips `migrate` and `retain`. The worker does not know the OS, so the rule is: skip both when `Loaded` was `Err`, on every OS.
  3. Otherwise `set` each migrate entry, then send `Migrated` (only when `migrate` is non-empty).
  4. Then `retain(keep)`; its error is only logged.

- [x] **Step 1: Write failing tests** with `FakeStore` and a counting `WakeFn`:
  - `boot_loads_then_migrates_then_retains_in_order` (check `calls()` order and that the wake count ≥ outcomes).
  - `boot_with_failed_load_skips_migration_and_retain`.
  - `boot_without_load_ids_does_not_call_load`.
  - `jobs_run_in_send_order` (`Set` id A seq 1, then `Remove` A seq 2, so the entry ends up absent).
  - `outcomes_never_contain_the_passcode` (format `Debug` of every outcome and check that the passcode string is absent; derive `Debug` by hand for `StoreJob` to redact).
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement** with `std::sync::mpsc` and `std::thread::Builder::new().name("noriba-passcode-store")`, as `messaging/startup.rs:33` does. A spawn failure keeps the `Sender` and answers each later job with `Os(-1)` outcomes, synchronously, through the same channel.
- [x] **Step 4: Verify** with tests and both checks.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): run passcode store calls on a worker thread (#332)`

---

## Phase 2: GUI integration

### Task 6: `ProjectPasscode` state and the toml conversion

**Files:**
- Modify: `crates/noriba-gui/src/state/project.rs` (`Project.passcode` at line 17)
- Create: `crates/noriba-gui/src/state/persist_passcode.rs` (conversion helpers; `persist.rs` is at 947 lines)
- Modify: `crates/noriba-gui/src/state/persist.rs` (`persisted_project` line 57, `project_from_persisted` line 192: call the helpers)
- Modify: `crates/noriba-gui/src/state/mod.rs` (module line)
- Modify: every `p.passcode = Some(..)` / `.passcode = None` / `.passcode` read (`grep -rn "\.passcode" crates/noriba-gui`), including the tests listed in `app/tests/*.rs` and `app/lifecycle/test_support.rs:184`.

**Interfaces:**
- Produces:
```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasscodeHome { File, Store, Pending, SessionOnly }

#[derive(Clone, PartialEq, Eq)]
pub enum ProjectPasscode {
    None,
    Loading,
    Set { value: String, home: PasscodeHome },
    Unreadable(StoreError),
}
impl ProjectPasscode {
    pub fn as_set(&self) -> Option<&str>;      // Some only for Set, trimmed-non-empty as today
    pub fn set_in_store(v: impl Into<String>) -> Self; // test / convenience
}
impl std::fmt::Debug for ProjectPasscode { /* never prints the value */ }

// persist_passcode.rs
pub(super) fn passcode_to_persisted(p: &ProjectPasscode) -> (Option<String>, bool); // (passcode, passcode_in_store)
pub(super) fn passcode_from_persisted(passcode: Option<&str>, in_store: bool) -> ProjectPasscode;
```
- Rules:
  - Persisting: `Set{File}` gives `(Some(v), false)`. Every other `Set`, `Loading` and `Unreadable` gives `(None, true)`. `None` gives `(None, false)`.
  - Restoring: a plain-text passcode wins and gives `Set{File}`, whatever the marker says. Otherwise the marker gives `Loading`, and no marker gives `None`.

- [x] **Step 1: Write failing tests** in `persist_passcode.rs`:
  - The conversion table above, both ways.
  - `pending_and_session_only_never_persist_plain_text`.
  - `debug_does_not_print_the_value`.
  - A snapshot test in `persist.rs`'s tests: a project with `Set{Store}` saves a toml (via the existing snapshot → `toml::to_string` path) that contains no passcode text and contains `passcode_in_store = true`.
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement.**
  - Replace the field type.
  - Update every use. Messaging reads `as_set()`, so `app/messaging.rs:323` becomes `p.passcode.as_set().map(str::to_string)`.
  - Tests that set `Some("x")` use `ProjectPasscode::set_in_store("x")`; tests that set `None` use `ProjectPasscode::None`.
- [x] **Step 4: Verify** with `cargo test -p noriba-gui` (the whole crate: messaging tests must stay green), `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `refactor(gui): track where a project's passcode lives (#332)`

### Task 7: Wire the worker into `App`: boot, migration, Phase A, notifications

**Files:**
- Create: `crates/noriba-gui/src/app/passcodes.rs` (`sync_passcode_store`, `start_passcode_store`, `notify_passcode_store`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (fields: `passcode_store: StoreWorker`, `passcode_seq: HashMap<ProjectId, u64>`)
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs` (`AppParts` gains `passcode_store: Box<dyn PasscodeStore>`; `from_parts` at line 125 spawns the worker with `wake_fn` and calls `start_passcode_store` after the workspace restore)
- Modify: `crates/noriba-gui/src/main_windows.rs` / `main_macos.rs` (pass `Box::new(WindowsCredentialStore)` / `Box::new(MacKeychainStore::default())`)
- Modify: `crates/noriba-gui/src/app/lifecycle/test_support.rs` (`new_test_app` passes `FakeStore`; add `#[doc(hidden)] pub fn new_test_app_with_store(store: FakeStore)` and `pub fn test_drain_passcode_store(&mut self)`, which blocks up to 2 s until the worker is idle and then runs `sync_passcode_store`)
- Modify: `crates/noriba-gui/src/app/render.rs:410` (call `self.sync_passcode_store();` right before `self.sync_messaging_hosts();`)
- Modify: `crates/noriba-gui/src/os_notify/planner.rs` (add `PASSCODE_STORE_TID` next to `BROWSER_DATA_TID`) and `os_notify/mod.rs` (re-export)
- Test: `crates/noriba-gui/src/app/tests/passcode_store.rs` (register it in `app/tests/mod.rs`)

**Interfaces:**
- Consumes: Tasks 2, 5 and 6.
- Produces:
  - `start_passcode_store` sends one `StoreJob::Boot`:
    - `load_ids` = projects in `Loading`.
    - `migrate` = projects in `Set{File}`.
    - `keep` = every project id that has `Loading` or `Set`.
  - `sync_passcode_store` drains outcomes:
    - `Loaded(Ok(map))`: each `Loading` becomes `Set{value, Store}`, or `Unreadable(Missing)` when it is not in the map.
    - `Loaded(Err(e))`: each `Loading` becomes `Unreadable(e)`.
    - `Migrated`: a success turns `Set{File}` into `Set{Store}` and calls `mark_dirty()`. Failures send one notification for the batch.
    - `Saved` / `Removed`: see Task 9 (implement the match arms there, with a `todo!()`-free stub now: log only).
  - Notification text: title `noriba`; body `Couldn't move project passcodes to the OS credential store. They stay in workspace.toml; noriba tries again at the next start.`

- [x] **Step 1: Write failing tests** (`app/tests/passcode_store.rs`, `FakeStore` only):
  - `plain_text_passcode_is_migrated_and_leaves_the_toml`: seed a project `Set{File}`, start, drain. The fake has the entry, the project is `Set{Store}`, the snapshot toml has no passcode text and has the marker.
  - `failed_migration_keeps_plain_text_and_messaging`: `fail_next_write(Os(5))`. The project stays `Set{File}`, the snapshot still has `passcode = "..."`, and `ensure_messaging_host` does not return `NO_PASSCODE`.
  - `marker_loads_then_messaging_starts`: a `Loading` project whose fake has the entry becomes `Set{Store}`, and `sync_messaging_hosts` builds the host only after the drain (check `messaging_hosts()` before and after).
  - `denied_load_marks_unreadable_and_never_writes_plain_text`: `fail_next_load(Denied)` gives `Unreadable(Denied)`, the snapshot has the marker and no passcode, and no `Set` call is made.
  - `no_marker_means_no_load_call`: the fake's `calls()` has no `Load`.
  - `retain_removes_orphans_at_boot`: the fake holds an unknown UUID, which is gone after the drain.
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement.** Keep `passcodes.rs` under ~400 lines. Notifications follow `notify_clear_failed` (`app/browser/mod.rs:201`): `tracing::warn!` with UUIDs and `code_text()` only, then post when available.
- [x] **Step 4: Verify** with `cargo test -p noriba-gui`, `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): load and migrate project passcodes through the store at startup (#332)`

### Task 8: `noriba-cli msg` replies for Loading / Unreadable

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs` (next to `MSG_STARTING`, line 19)
- Modify: `crates/noriba-gui/src/app/messaging.rs` (`ensure_messaging_host`, line 317)
- Modify: `crates/noriba-gui/src/app/tests/messaging_hosts.rs`

**Interfaces:**
- Produces:
```rust
pub const MSG_PASSCODE_LOADING: &str =
    "waiting for the passcode from the OS credential store (answer the keychain dialog), retry";
pub const MSG_PASSCODE_UNREADABLE: &str =
    "the passcode could not be read from the OS credential store; enter it again in the project settings";
```
- `ensure_messaging_host` returns `NO_PASSCODE` for `None`, `MSG_PASSCODE_LOADING` for `Loading` and `MSG_PASSCODE_UNREADABLE` for `Unreadable`, and drops the host in all three cases, as today. The CLI does **not** retry on these (`STARTING_RETRY_BUDGET` stays tied to `MSG_STARTING` only).

- [x] **Step 1: Write failing tests** in `messaging_hosts.rs`:
  - `a_loading_passcode_is_reported_as_waiting_for_the_store`.
  - `an_unreadable_passcode_is_reported_as_such_not_as_missing` (mirrors `a_host_that_cannot_start_is_reported_as_such_not_as_a_missing_passcode`, line 182).
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** with `cargo test -p noriba-gui messaging`, `cargo test -p noriba-viewer` and both checks.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): tell noriba-cli when a passcode is loading or unreadable (#332)`

### Task 9: Project dialog: save, clear, delete through the store

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/project_crud.rs` (`rename_project` takes `&ProjectPasscode` and sets the placeholder per D2)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (lines 596-655: NewProject / RenameProject commit; also the DeleteProject confirm path, `grep -n "DeleteProject" crates/noriba-gui/src/app/*.rs`)
- Modify: the caller of `Modal::rename_project` (`grep -rn "rename_project(" crates/noriba-gui/src`)
- Modify: `crates/noriba-gui/src/app/passcodes.rs` (`save_passcode(pid, Option<String>)`, `forget_passcode(pid)`, `Saved` / `Removed` arms)
- Test: `crates/noriba-gui/src/app/tests/passcode_store.rs`, plus the existing modal test at `messaging_hosts.rs:361`

**Interfaces:**
- Produces:
  - `App::save_passcode(pid, new: Option<String>)`:
    - `Some(v)`: the state becomes `Set{v, Pending}`, `seq += 1`, send `Set`.
    - `None`: the state becomes `None`, `seq += 1`, send `Remove`.
    - Both call `mark_dirty()`.
  - `Saved` with a matching seq:
    - `Ok` gives `Set{Store}` and `mark_dirty()`.
    - `Err` gives `Set{SessionOnly}`, `mark_dirty()` and a notification: `Couldn't save the passcode of a project to the OS credential store; it is used until noriba quits. Enter it again in the project settings.`
  - `Removed` with `Err`: log, plus a notification `Couldn't remove a project passcode from the OS credential store.`
  - Stale seqs are ignored (D4).
  - Deleting a project sends `Remove` (`seq` is dropped with the project).
- Rules:
  - The dialog's "unchanged" check compares `as_set()` with the trimmed field.
  - For `Loading` / `Unreadable`, an empty field is "unchanged" (D2).
  - A rename alone never sends a job (the key is the UUID).

- [x] **Step 1: Write failing tests**:
  - `setting_a_passcode_writes_the_store_and_marks_it_in_store`.
  - `a_failed_save_is_session_only_and_never_plain_text` (snapshot: marker, no text).
  - `clearing_a_passcode_removes_the_entry`.
  - `deleting_a_project_removes_its_entry`.
  - `renaming_only_sends_no_store_job` (`calls()` unchanged).
  - `empty_field_keeps_an_unreadable_passcode`.
  - `a_stale_save_outcome_is_ignored`: two saves; the first answer arrives after the second was sent. Use `FakeStore` delay is not needed: call `sync_passcode_store` with hand-made outcomes through a `#[cfg(test)]` injector `test_push_store_outcome`.
  - `unreadable_dialog_shows_the_placeholder` (`Modal::rename_project` with `Unreadable` gives a placeholder containing `Couldn't read`).
  - Update `creating_and_renaming_a_project_through_the_modal_writes_the_trimmed_passcode` to assert through `as_set()`.
- [x] **Step 2: Run** and confirm the failures.
- [x] **Step 3: Implement.** Keep `modal_ops.rs` (812 lines) growth small: the commit closures call `app.save_passcode(pid, passcode)` instead of assigning the field.
- [x] **Step 4: Verify** with `cargo test -p noriba-gui`, `cargo check-win` and `cargo check-mac`.
- [x] **Step 5: Commit, push and post a review comment.**
  - Commit: `feat(gui): save and remove project passcodes through the store (#332)`

---

## Phase 3: Documentation, QA and verification

### Task 10: Docs and rules

**Files:**
- Modify: `docs/guide/en/messaging.md` and `docs/guide/ja/messaging.md`:
  - §2: where the passcode is kept.
  - §9, line ~324: replace "stored in plain text" with the store, what it protects (copies or sharing of `workspace.toml`) and what it does not (other processes of the same user), and the macOS dialog (once for a signed release, at every rebuild for ad-hoc builds; "Always Allow").
  - The error table, line ~336: the two new replies.
  - A note that an older noriba does not see stored passcodes.
- Modify: `README.md` / `README.ja.md` (macOS signing section around line 243):
  - Recommend an Apple Development certificate (Xcode ▸ Settings ▸ Accounts ▸ Manage Certificates ▸ + Apple Development) over a self-signed one, and say why: a self-signed or ad-hoc build asks for the keychain at every rebuild.
  - The WWDR CA G3 intermediate fix.
  - `codesign -s "Apple Development: …" -f target/debug/noriba` for `cargo build` binaries.
- Modify: `.agents/rules/invariants.md` §13: add a **Passcode Store (#332)** bullet:
  - Plain text only for `PasscodeHome::File`.
  - Never write a macOS table that was not read.
  - Store calls only on `noriba-passcode-store`.
  - Outcomes applied by seq in Phase A before `sync_messaging_hosts`.
  - Logs carry UUIDs and codes only.
  - Tests use `FakeStore`.
- Modify: `docs/architecture.md`: the worker thread in the threads list.
- [x] Steps:
  1. Write the docs.
  2. Check that `cargo xtask qa lint` still passes (docs links).
  3. Commit `docs: describe the passcode credential store (#332)`, push, and post a review comment.

### Task 11: QA manifest

**Files:**
- Modify or create: `docs/qa/messaging.toml` (check how the existing messaging claims are laid out; create `docs/qa/passcode-store.toml` only if the manifest layout prefers one file per feature).

- [x] **Step 1:** Register the automated claims and point each at its test (Tasks 1, 2, 5, 6, 7, 8 and 9).
- [x] **Step 2:** Register the manual claims (spec §6):
  - Windows Credential Manager entries.
  - macOS ad-hoc dialog with Allow / Deny.
  - Apple Development signed rebuild with no dialog.
  - Migration from a plain-text toml.
- [x] **Step 3:** Run `cargo xtask qa lint`.
- [x] **Step 4:** Commit `test(qa): register passcode store claims (#332)`, push, and post a review comment.

### Task 12: Whole-branch verification

- [x] `cargo fmt --all --check`
- [x] `cargo check-win` and `cargo check-mac`
- [x] `cargo test --workspace` (aggregate with the awk one-liner from memory and compare against the main baseline)
- [x] `grep -rn "passcode" crates/noriba-gui/src | grep -i "tracing::\|log::\|println"`: no value is logged
- [x] Ask role `mac` to run `cargo test --workspace` and `cargo check-mac` on the branch, then report.
- [x] Post the summary to the PR, then hand over to `noriba-qa-manifest` / `noriba-doc-sync` / Gate 2 with the Security Review criteria from the header.
