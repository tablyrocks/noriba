# ADR 0008: Save one TOML file per kind, each with its own schema_version, grow it only by adding fields, and write it atomically on a background thread

**Status:** Accepted
**Date:** 2026-09-15
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The first design spec [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §6.4 / §8.1, "one `workspaces/<name>.toml` per workspace + explicit save + autosave every 30 seconds" (replaced before it was built)

## Context

The first design spec put one `%APPDATA%\noriba\workspaces\<name>.toml` per project workspace, written by an explicit save (like `Ctrl+S`) and by an autosave every 30 seconds (§6.4 / §8.1). `schema_version` was there from the start (§7.3), and a broken config file was to be kept as `.broken.<timestamp>` (§9.2).

The v0.3.0 UI reset dropped tabs and workspaces and moved to a single "Project -> Terminals" screen ([ui-reset](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §1.2). v0.3.0 shipped with no saving, and v0.3.1 (P4) added persistence ([P4 persist](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §1; for all 8 questions, Yoichiro chose the recommended option). In v0.3.4, when the window position and size started to be saved, user-wide settings were split into a separate file ([v0.3.4](../superpowers/specs/2026-09-17-noriba-v0.3.4-window-geometry-design.md) §1.2).

## Decision

**Each kind of saved data gets one TOML file, and each file has its own `schema_version`. New items are only ever added as optional fields. A background thread writes the files atomically.**

- **Files** (under `paths::config_dir()`: `%APPDATA%\noriba\` on Windows, `~/Library/Application Support/noriba/` on macOS):
  - `config.toml`: settings the user writes by hand. noriba only reads it and never writes it.
  - `workspace.toml`: projects, terminals (`TerminalSpec`), and the selected UI state (P4 §2.2).
  - `settings.toml`: user-wide settings. At first it held the window position and size; terminal settings and appearance came later (v0.3.4 §1.2 / §3.3).
- **Separate versions** (P4 §4.3): `CURRENT_SCHEMA_VERSION` / `CURRENT_WORKSPACE_SCHEMA_VERSION` / `CURRENT_SETTINGS_SCHEMA_VERSION` are separate constants.
- **Grow only by adding** (P4 §2.5 / §4.3): a new field is added with `#[serde(default)]`, so old files still read as they are. The version is not bumped for this.
- **Never overwrite a broken file** (P4 §2.6 / §7.1, v0.3.4 §6.1): when `workspace.toml` / `settings.toml` cannot be read, or its `schema_version` differs, it is moved aside to `<file>.broken.<UTC-ISO>`, noriba starts with defaults and logs a WARN. `config.toml` is never written, so if it cannot be read noriba only warns and uses defaults.
- **Writes happen on a background thread** (P4 §2.3 / §2.8 / §5): the UI thread only builds a snapshot of the state and hands it over an mpsc channel (`mark_dirty`). The save thread waits 500 ms after the last change, then writes, and flushes on exit. The save thread is a type-agnostic `SaveHandle<T: Persistable>`, shared by `workspace.toml` and `settings.toml` (v0.3.4 Q1). It writes to a temp file and then renames it (P4 §5.3). The current code also calls `sync_all` before that (`workspace_io.rs` / `settings_io.rs`, added after P4). On failure it keeps the latest snapshot and tries again 500 ms later.

## Alternatives considered

- **One file per workspace + explicit save + autosave every 30 seconds** (design spec §6.4 / §8.1): replaced before it was built by one `workspace.toml` + a 500 ms debounce + a flush on exit. The UI reset removed the workspace as a unit, and a project became just a named group (ui-reset §1.2). The reasons P4 gives for the debounce are to merge a run of changes, such as a Splitter drag, into one write, and to lose at most 500 ms on a forced kill (§2.3). There is no record of a direct comparison with the 30-second option.
- **A new crate for persistence** (P4 §2.7): put it in `noriba-config` instead, because the loading code, the storage location and the `schema_version` approach of `noriba-config` could be reused as they are, it stays OS-neutral, and the build dependency graph stays clean.
- **Save on the UI thread / time it with `SetTimer`** (P4 §2.8): used a background thread so the render hot path is not affected, and to stay OS-neutral without `SetTimer`.
- **Silently overwrite a broken file / use only the readable part** (P4 §2.6 / §7.5): no silent overwrite, so no data is lost. The design spec §9.2 idea "skip only the broken tab" was not taken into P4; the whole file falls back to defaults (partial loading is a future improvement).
- **One save handle per type, or one merged handle** (v0.3.4 Q1): chose a type-agnostic `SaveHandle<T>` to avoid about 150 lines of duplication and to keep the two files behaving the same. There are still two separate handles, so a failed write of `workspace.toml` does not stop `settings.toml` (§5.2).

## Consequences

- **Good**: all three files are still at version 1. The v0.5.1 sidebar collapse, the v0.5.0 viewer, the #65 join, the #139 hide-previews setting and others were all added as optional fields. Old files still read as they are. Saving never blocks rendering.
- **Recoverable by hand**: a broken file stays as `.broken.*`, and the user can restore it by hand. noriba does not delete old `.broken.*` files.
- **Upper bound on loss**: when the OS kills the process, up to 500 ms of changes are lost (P4 §2.3).
- **Multiple processes**: P4 accepted last-writer-wins (§7.3). The v0.4.21 single instance removed double launches of the same exe, but the key is the exe path, so an installed build and a dev build can run side by side and write the same files, last writer wins.
- **Secrets moved out of the files**: in #332, the project passcode moved from `workspace.toml` to the OS credential store ([ADR 0026](0026-passcode-in-os-credential-store.md)). The file now keeps only `passcode_in_store = true`; plain text stays only while the migration has not finished (or has failed) (`invariants.md` §13 "Passcode Store"). The in-app browser also saves only the origin and path, not the query / fragment (`invariants.md` §18 "Secrets").
- **Not saved**: remote terminals ([ADR 0003](0003-gui-shows-remote-terminals.md)) and the sidebar list (`invariants.md` §19) are runtime-only state and are not written to `workspace.toml`.

## References

- [`2026-09-15-noriba-ui-reset-p4-persist-design.md`](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.3 / §2.5-§2.8 / §4.3 / §5.3 / §7
- [`2026-09-17-noriba-v0.3.4-window-geometry-design.md`](../superpowers/specs/2026-09-17-noriba-v0.3.4-window-geometry-design.md) §1.2 / §2 (Q1 / Q4) / §3.3 / §5.2 / §6
- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §6.4 / §7.3 / §8 / §9.2
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §1.2
- [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md)
- Later change: Issue #332 (passcode to the OS credential store, [ADR 0026](0026-passcode-in-os-credential-store.md))
