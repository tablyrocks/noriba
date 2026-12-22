# ADR 0046: A new crate, `noriba-dirs`, resolves the per-user folders, and the `dirs` crate is not used

**Status:** Accepted
**Date:** 2026-12-22
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, implementation, reviews)
**Supersedes:** —

## Context

The license audit of Issue #363 wants one allow list with no exception ([ADR 0047](0047-license-allow-list-and-third-party-notices.md)).
Going by the licenses that crates declare, only one crate in the dependency tree did not fit: `option-ext` 0.2.0 (MPL-2.0), pulled in by `dirs` 6 through `dirs-sys` 0.5.
noriba uses `dirs` for the config, local data, home and downloads folders. `noriba-config`, called a pure Rust crate, already
reached the Windows API through `dirs` → `dirs-sys` → `windows-sys`.

## Decision

- A tenth product crate, **`noriba-dirs`**, at the bottom of the graph, owns the OS calls behind `config_dir`,
  `data_local_dir`, `home_dir` and `download_dir`. `noriba-config`, `noriba-gui` and `xtask` use it, and `dirs` is gone.
- **Windows:** `SHGetKnownFolderPath` for `FOLDERID_RoamingAppData` / `LocalAppData` / `Profile` / `Downloads`, with no flags
  and no token as `dirs-sys` asks, through the pinned `windows` crate. The returned string is freed with `CoTaskMemFree`.
- **macOS:** built from `std::env::home_dir()` (`$HOME`, else `getpwuid_r`): `Library/Application Support` (config and
  local data) and `Downloads`. Other systems share this code only so that the crate compiles everywhere.
- **An empty or relative path is `None`.** This is a deliberate difference from `dirs`, so that this crate never returns a path
  below the current working directory. What a caller does with `None` is its own choice: `noriba-config` keeps its older
  `./noriba` fallback for a missing config folder, which this ADR does not change.
- Before the switch the four values were compared with `dirs` 6.0.0 on both OSes. They were equal, including a Downloads
  folder relocated to another drive on Windows.

## Alternatives considered

The reasons are those of design spec §3.2.

- **An exception for `option-ext` in `deny.toml`:** rejected. The maintainer wanted no exception.
- **MPL-2.0 in the allow list:** rejected. Any later MPL crate would pass without notice.
- **No `dirs`, only environment variables and the standard library** (`%APPDATA%`, `%LOCALAPPDATA%`, home, "home\Downloads"):
  rejected. The path would be wrong for a Windows user who moved the Downloads folder.
- **No `dirs`, environment variables for config and data, and `SHGetKnownFolderPath` for downloads only, in `noriba-gui`:**
  rejected. Only one of the four would be guaranteed to equal what `dirs` returned.

## Consequences

- The rule for the OS-independent crates is reworded: they have no **direct** `windows-rs` / `objc2` dependency, and the OS
  calls that find the per-user folders live only in `noriba-dirs`.
- The product graph has ten crates.
- A change to these functions moves users' settings and data. Three of the four values are pinned by tests against the
  environment variables Windows sets (and against `$HOME` on macOS); on Windows the Downloads folder is only checked to be an
  absolute path.

## References

- Issue #363
- Design spec [`2026-12-22-noriba-issue363-third-party-notices-design.md`](../superpowers/specs/2026-12-22-noriba-issue363-third-party-notices-design.md) (§3.2, §4, §5.1, §5.2)
- [ADR 0047](0047-license-allow-list-and-third-party-notices.md)
