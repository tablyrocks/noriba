# ADR 0026: Project passcodes are kept in the OS credential store, with a dedicated worker calling the OS APIs directly (no plain-text fallback, no boot cleanup)

**Status:** Accepted
**Date:** 2026-12-04
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, keychain investigation spike)
**Supersedes:** The passcode storage part of [ADR 0022](0022-messaging-security-model.md) (the plain text in `workspace.toml` of v0.5.4 design spec §5.1) (in part)

## Context

The project passcode is the source of the messaging key ([ADR 0022](0022-messaging-security-model.md)). Since v0.5.4 it was written in plain text in `workspace.toml`. Backing up that file, copying it to another PC or opening it during a screen share leaked the passcode with it (design spec [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §1).

The memo panel to be built next (#333) encrypts memos with a key derived from this passcode. If the passcode sits in a plain-text file next to them, the encryption is pointless. #332 is a prerequisite for #333 / #334 (§1).

The investigation (spike [`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md)) found that the macOS keychain can show a permission dialog on every read, and that the read blocks until a person answers (§2 goals 3 / 4).

## Decision

**The passcode is kept in Credential Manager on Windows and in the login keychain on macOS, and is not written to `workspace.toml`. Calls to the OS credential store go directly to the OS APIs, from a dedicated worker** (design spec §2 / §3 / §5).

- **Shape (§5.1)**: on Windows, one entry per project, `noriba/passcode/<uuid>` (`CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`). On macOS, one item for all projects (service `noriba` / account `project-passcodes`) holding a versioned JSON table. Names contain only the UUID, never the project name (§4 item 6).
- **OS APIs directly (§3 option 1)**: `CredWriteW` / `CredReadW` / `CredDeleteW` on Windows, `SecItem*` from `objc2-security` on macOS.
- **Off the UI thread (§5.5)**: every call to the OS credential store runs in order on a single `noriba-passcode-store` thread, and results reach `sync_passcode_store` in Phase A through `WakeFn`.
- **Migration (§5.6 / §5.7)**: at boot, projects whose passcode is still in plain text in the toml are moved to the OS credential store. Ones that could not be moved stay in plain text, the user is told with an OS notification, and the move is retried at the next boot.
- **No return to plain text (§2 goal 5, §4 item 2)**: if a read is denied or fails, messaging for that project stops and the reason is shown (`Unreadable`). The only path that keeps plain text is "migration failed, so it stays in the toml".
- **No boot cleanup (§5.6 item 5, decided 2026-12-05)**: entries are removed from the OS credential store only when the passcode is cleared and when the project is deleted.

## Alternatives considered

- **The `keyring` crate**: putting everything into one item on macOS needs our own workaround, the extra dependency risks `windows` / `security-framework` version drift, and the crate's error type folds denied (-128) and not found (-25300) together (§3 option 2).
- **Only a key in the OS credential store, with the passcode table in an encrypted file**: the key still comes out of the OS credential store, so the protection is the same, and keeping a file and the store in sync adds more ways to break (§3 option 3).
- **One item per project on macOS**: with one combined item, the dialog appears only once per launch (§2 goal 3, table in §3).
- **The macOS data protection keychain**: it needs an entitlement (investigation M5: -34018), and `xtask bundle` is ruled not to add entitlements (`invariants.md` §15) (§2 non-goals).
- **A plain-text bypass of the OS credential store for development**: rejected so that no plain-text path remains. We accept that ad-hoc signed development builds show the dialog after every rebuild, and recommend an Apple Development certificate (§2 non-goals, §5.9 option c).
- **Deleting entries that belong to no project at boot**: when booting fresh because `workspace.toml` could not be read, or after restoring an old backup, this would delete the passcodes of all other projects (§5.6 item 5).

## Consequences

- **Good**: copying or sharing `workspace.toml` does not leak the passcode. The prerequisite for encrypting memos in #333 is in place.
- **What is protected (§2 non-goals)**: other processes of the same user are not defended against. Windows Credential Manager can be read by any process of the same user, and on macOS any app given "Always Allow" can read it. The passcode in memory is still a `String` and is not zeroized.
- **Marker in the toml (§5.2)**: a project whose passcode is in the OS credential store writes only `passcode_in_store = true`. An older noriba opening it sees no passcode, and messaging for that project stops.
- **New replies (§5.3; applying them to `terminal open --role` and "no retry in either case" are in `docs/history.md` v0.13.0)**: `noriba-cli msg` and `terminal open --role` return two messages, "still loading from the OS credential store" and "cannot be read from the OS credential store", and the CLI does not retry in either case.
- **Handling the single macOS item (§5.4)**: never write to a table that has not been read, and re-read before writing. A table of an unknown version is not overwritten.
- **Added during implementation and the Gates** (`docs/history.md` v0.13.0): states for a write in progress or failed (plan D1: `Pending` / `SessionOnly`); write results (`Saved` / `Removed`) are applied only for the latest seq of that project; macOS boot migration stops after one Deny and does not call the OS credential store again.
- **Open issues**: on Windows, one unreadable entry makes the whole boot load fail (#340). Developer ID signing and notarization of release builds (#338).
- **Rules**: `.agents/rules/invariants.md` §13 Passcode Store. Tests use only `FakeStore` (§6).

## References

- Design spec [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) (§1-§5)
- Spike [`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md) (W1, M1-M10)
- Design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§5.1)
- Gate 2 review record `docs/superpowers/reviews/2026-12-05-v0.13.0-review.md`
- `docs/history.md` v0.13.0
