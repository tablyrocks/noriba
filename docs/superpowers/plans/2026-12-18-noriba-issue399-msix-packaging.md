# Windows MSIX packaging Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo xtask bundle` builds a self-signed, Store-ready `noriba-<A.B.C>-x64.msix` on Windows (and `--install` sideloads it), and a packaged noriba keeps working like an unpackaged one (data in the real AppData, toasts, no firewall prompt per update, stable instance keys).

**Architecture:** noriba-gui learns whether it runs packaged (`GetCurrentPackageFamilyName`, cached) and derives one instance key (`this_instance_key`) and one toast identity (`toast_identity`) from it; every former `instance_key_for_exe(current_exe)` call site and every AUMID use goes through them. xtask gets a `bundle/msix/` module: pure functions (manifest, version, SDK pick, certificate order, install gate) with unit tests that run on every OS, and a thin Windows-only driver that calls `cargo`, PowerShell, `makeappx` and `signtool`.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2` (`Win32_Storage_Packaging_Appx`), winres 0.1.12, Windows SDK 10.0.26100 (`makeappx.exe`, `signtool.exe`), Windows PowerShell 5.1 (`New-SelfSignedCertificate`, `Get-AppxPackage`, `Add-AppxPackage`), serde_json.

**Spec:** [`docs/superpowers/specs/2026-12-18-noriba-issue399-msix-packaging-design.md`](../specs/2026-12-18-noriba-issue399-msix-packaging-design.md) (spike: [`2026-12-18-msix-packaging-spike.md`](../spikes/2026-12-18-msix-packaging-spike.md))

**Security Review:** Required (Areas: Windows Firewall inbound rules, code signing key and trust, the `unvirtualizedResources` restricted capability, PATH execution aliases). Audit criteria: spec §4 items 1–7.

**Issue / Branch:** #399, `feature/issue-399-msix-packaging` (In Progress on the board).

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. macOS behaviour of `cargo xtask bundle` and of the instance key must not change.
- Single-line English commit messages ending in `(#399)`, English comments. Preserve every existing comment and docstring (Directive 2).
- Source file size limit: ~1,000 lines (#77). `crates/noriba-gui/src/platform/windows/mod.rs` is already 1,646 lines: add only `mod package;` / one `pub use` there.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings after every task.
- Tests never touch the user's data: no real `Add-AppxPackage`, no certificate creation, no registry writes in tests. PowerShell is always `powershell.exe -NoProfile -NonInteractive`.
- Do not run `cargo xtask bundle` (a real build + certificate) outside Task 11.
- Never stop or touch the user's own `noriba.exe` (`~/.cargo/bin`). Stop only processes this work started, by id.

## Review Focus (for every task reviewer)

- Every former `instance_key_for_exe(current_exe)` call site and every `AUMID` use is covered (grep `instance_key_for_exe`, `AUMID`, `current_exe` in `crates/` and `crates/noriba-gui/tests/`).
- Unpackaged behaviour is unchanged: `instance_key(None, exe) == instance_key_for_exe(exe)`, `toast_identity(None)` keeps `rocks.tably.noriba` + HKCU registration.
- Integration tests that build `Host` literals or call `init_os_notifications` still compile (`os_notify.rs` tests build `Host { .. }` directly).
- `docs/qa/app-bundle.toml` BUNDLE-007 no longer lists `bundle_is_macos_only_elsewhere`.

---

## Phase 1: noriba-gui — package identity

### Task 1: Pure identity functions (`instance_key`, `toast_identity`)

**Files:**
- Create: `crates/noriba-gui/src/platform/identity.rs`
- Modify: `crates/noriba-gui/src/platform/mod.rs` (add `pub mod identity;` and re-exports)

**Interfaces:**
- Produces:
  ```rust
  pub const UNPACKAGED_AUMID: &str = "rocks.tably.noriba";
  pub const PACKAGE_APP_ID: &str = "noriba"; // AppxManifest <Application Id>
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct ToastIdentity { pub aumid: String, pub register_in_hkcu: bool }
  pub fn instance_key(package_family: Option<&str>, exe: &Path) -> String;
  pub fn toast_identity(package_family: Option<&str>) -> ToastIdentity;
  ```

- [x] **Step 1: Write the failing tests** in `identity.rs`:

```rust
//! Which identity this noriba process runs under: the canonical exe path
//! when unpackaged, the MSIX PackageFamilyName when packaged (#399, spec §5.5).

use std::path::Path;

use super::single_instance::{fnv1a_64, instance_key_for_exe};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpackaged_key_is_the_exe_path_key() {
        let exe = Path::new(r"C:\noriba-test-identity\noriba.exe");
        assert_eq!(instance_key(None, exe), instance_key_for_exe(exe));
    }

    #[test]
    fn packaged_key_ignores_the_exe_path_and_differs_from_unpackaged() {
        let pfn = "TablyRocks.noriba_abc123";
        let a = Path::new(r"C:\Program Files\WindowsApps\TablyRocks.noriba_0.14.0.0_x64__abc123\noriba.exe");
        let b = Path::new(r"C:\Program Files\WindowsApps\TablyRocks.noriba_0.14.1.0_x64__abc123\noriba.exe");
        assert_eq!(instance_key(Some(pfn), a), instance_key(Some(pfn), b));
        assert_ne!(instance_key(Some(pfn), a), instance_key(None, a));
        assert_ne!(instance_key(Some(pfn), a), instance_key(Some("Other_abc123"), a));
    }

    #[test]
    fn packaged_key_is_16_hex_digits() {
        let k = instance_key(Some("TablyRocks.noriba_abc123"), Path::new("x"));
        assert_eq!(k.len(), 16, "{k}");
        assert!(k.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{k}");
    }

    #[test]
    fn toast_identity_unpackaged_registers_the_fixed_aumid() {
        assert_eq!(
            toast_identity(None),
            ToastIdentity { aumid: "rocks.tably.noriba".into(), register_in_hkcu: true }
        );
    }

    #[test]
    fn toast_identity_packaged_uses_the_package_aumid_without_hkcu() {
        assert_eq!(
            toast_identity(Some("TablyRocks.noriba_abc123")),
            ToastIdentity { aumid: "TablyRocks.noriba_abc123!noriba".into(), register_in_hkcu: false }
        );
    }
}
```

- [x] **Step 2: Run to verify failure:** `cargo test -p noriba-gui --lib platform::identity` → compile errors (`instance_key` / `toast_identity` / `ToastIdentity` not found).

- [x] **Step 3: Implement** above the tests module:

```rust
/// The AUMID an unpackaged noriba registers in HKCU (same id as the macOS bundle).
pub const UNPACKAGED_AUMID: &str = "rocks.tably.noriba";
/// The `<Application Id>` of `noriba.exe` in the MSIX manifest (xtask `bundle::msix::manifest`).
pub const PACKAGE_APP_ID: &str = "noriba";

/// The AUMID toasts are posted under, and whether noriba registers it in HKCU itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastIdentity {
    pub aumid: String,
    pub register_in_hkcu: bool,
}

/// The single-instance / tray / notification / IPC key. Unpackaged: the
/// canonical exe path key (unchanged). Packaged: FNV-1a of
/// `package:<family name>`, which stays the same across package versions
/// while the exe path (`WindowsApps\<name>_<version>_...`) does not.
pub fn instance_key(package_family: Option<&str>, exe: &Path) -> String {
    match package_family {
        Some(pfn) => format!("{:016x}", fnv1a_64(format!("package:{pfn}").as_bytes())),
        None => instance_key_for_exe(exe),
    }
}

/// Packaged toasts must use the package's own AUMID: a custom AUMID is
/// dropped silently inside a package (spike H5).
pub fn toast_identity(package_family: Option<&str>) -> ToastIdentity {
    match package_family {
        Some(pfn) => ToastIdentity { aumid: format!("{pfn}!{PACKAGE_APP_ID}"), register_in_hkcu: false },
        None => ToastIdentity { aumid: UNPACKAGED_AUMID.to_string(), register_in_hkcu: true },
    }
}
```

In `platform/mod.rs` add `pub mod identity;` next to `pub mod single_instance;` and `pub use identity::{instance_key, toast_identity, ToastIdentity};`. `fnv1a_64` is already `pub(crate)`.

- [x] **Step 4: Run tests and cross-target checks:** `cargo test -p noriba-gui --lib platform::identity` (5 pass), `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.

- [x] **Step 5: Commit, push, create the draft PR**
  Commit: `feat(gui): derive the instance key and toast identity from the MSIX package when packaged (#399)`
  Push: `git push -u origin feature/issue-399-msix-packaging`
  Draft PR: `gh pr create --draft --title "Windows: package noriba as an MSIX (#399)" --body-file -` with body starting `Closes #399.`, a summary of the spec, links to the spike / spec / plan, and `Security Review: Required` with the spec §4 checklist.

### Task 2: `package_family_name` and `this_instance_key`, wired into every call site

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/package.rs`
- Modify: `crates/noriba-gui/Cargo.toml` (windows feature `Win32_Storage_Packaging_Appx`)
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (`mod package;` + `pub use package::package_family_name;`)
- Modify: `crates/noriba-gui/src/platform/identity.rs` (`this_instance_key`)
- Modify: `crates/noriba-gui/src/platform/single_instance.rs:99-102`, `crates/noriba-gui/src/main_windows.rs:163-166`, `crates/noriba-gui/src/main_macos.rs:97-100`, `crates/noriba-gui/src/platform/windows/status_item.rs:149-157`, `crates/noriba-gui/src/viewer/ipc.rs:145-147`

**Interfaces:**
- Consumes: `instance_key` (Task 1)
- Produces: `pub fn package_family_name() -> Option<String>` (Windows), `pub fn this_instance_key() -> String` (both OSes)

- [x] **Step 1: Write the failing tests**

In `package.rs`:

```rust
#[cfg(test)]
mod tests {
    #[test]
    fn a_test_process_is_not_packaged() {
        assert_eq!(super::package_family_name(), None);
    }
}
```

In `identity.rs` tests:

```rust
    #[test]
    fn this_instance_key_is_the_exe_key_in_an_unpackaged_test_process() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(this_instance_key(), instance_key_for_exe(&exe));
    }
```

- [x] **Step 2: Run to verify failure:** `cargo test -p noriba-gui --lib platform::` → compile errors.

- [x] **Step 3: Implement**

`Cargo.toml`: add `"Win32_Storage_Packaging_Appx",` to the noriba-gui `windows` feature list (keep the list sorted as it is).

`package.rs`:

```rust
//! Whether this process runs from an MSIX package (#399, spec §5.5).

use std::sync::OnceLock;

use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

/// `PACKAGE_FAMILY_NAME_MAX_LENGTH` (64) plus the terminating NUL.
const BUF_LEN: usize = 65;

/// The PackageFamilyName of this process, or `None` when it is not packaged.
/// Asked once per process.
pub fn package_family_name() -> Option<String> {
    static PFN: OnceLock<Option<String>> = OnceLock::new();
    PFN.get_or_init(query).clone()
}

fn query() -> Option<String> {
    let mut len = BUF_LEN as u32;
    let mut buf = [0u16; BUF_LEN];
    let rc = unsafe { GetCurrentPackageFamilyName(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr()))) };
    if rc == ERROR_SUCCESS {
        let n = (len as usize).saturating_sub(1).min(BUF_LEN);
        Some(String::from_utf16_lossy(&buf[..n]))
    } else {
        if rc != APPMODEL_ERROR_NO_PACKAGE {
            tracing::warn!(?rc, "GetCurrentPackageFamilyName failed; running as unpackaged");
        }
        None
    }
}
```

(Check the exact `windows 0.62.2` signature in `~/.cargo/registry/src/*/windows-0.62.2/src/Windows/Win32/Storage/Packaging/Appx/mod.rs` and adapt the call; keep behaviour.)

`identity.rs`:

```rust
/// This process's key (see `instance_key`), computed once. Falls back to
/// `"unknown"` when the exe path cannot be read and the process is not packaged.
pub fn this_instance_key() -> String {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        let pfn = current_package_family();
        match std::env::current_exe() {
            Ok(exe) => instance_key(pfn.as_deref(), &exe),
            Err(_) => pfn.map_or_else(|| "unknown".to_string(), |p| instance_key(Some(&p), Path::new(""))),
        }
    })
    .clone()
}

fn current_package_family() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        crate::platform::windows::package_family_name()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}
```

Re-export `this_instance_key` from `platform/mod.rs`. Replace the call sites:
- `single_instance.rs` `acquire_single_instance`: `let key = crate::platform::identity::this_instance_key();` (drop the `current_exe()?`; keep the docstring).
- `main_windows.rs` / `main_macos.rs`: `let notify_key = noriba_gui::platform::this_instance_key();`
- `status_item.rs` `this_tray_guid`: `let key = crate::platform::this_instance_key();` and update the comment at :141 to say "the instance key (`this_instance_key`): stable across launches of one path, or of one package across versions".
- `viewer/ipc.rs` `endpoint_for_this_process`: `ipc_endpoint_name(&crate::platform::this_instance_key(), ...)` (keep the pid part). Remove the now-unused `exe` binding only if nothing else uses it.
- Comment in `platform/macos/os_notify.rs:60`: name `platform::this_instance_key`.

- [x] **Step 4: Run tests and checks:** `cargo test -p noriba-gui --lib platform::`, `cargo test -p noriba-gui --lib status_item`, `cargo test -p noriba-gui --lib viewer::ipc`, then `grep -rn "instance_key_for_exe(&std::env::current_exe\|current_exe().*instance_key_for_exe" crates` (expect no hits), `cargo check-win`, `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): key single instance, tray, notifications and IPC on the package family when packaged (#399)`

### Task 3: Toasts under the package identity

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/os_notify.rs`
- Modify: `crates/noriba-gui/src/main_windows.rs` (pass the identity)

**Interfaces:**
- Consumes: `ToastIdentity`, `toast_identity`, `package_family_name` (Tasks 1–2)
- Produces: `pub fn init(instance_key: &str, identity: &ToastIdentity)` (still re-exported as `init_os_notifications` on Windows; macOS keeps `set_instance_key(&str)`)

- [x] **Step 1: Write the failing tests** in the `os_notify.rs` tests module:

```rust
    #[test]
    fn a_packaged_identity_is_registered_without_touching_hkcu() {
        let id = crate::platform::toast_identity(Some("TablyRocks.noriba_abc123"));
        let mut called = false;
        assert!(registration(&id, || {
            called = true;
            false
        }));
        assert!(!called, "a packaged noriba never writes the HKCU AUMID");
    }

    #[test]
    fn an_unpackaged_identity_is_registered_only_when_hkcu_succeeds() {
        let id = crate::platform::toast_identity(None);
        assert!(registration(&id, || true));
        assert!(!registration(&id, || false));
    }
```

Update the existing `Host { .. }` literal in `test_windows_never_reach_the_host` (around :507) to add `aumid: "rocks.tably.noriba".into(),`.

- [x] **Step 2: Run to verify failure:** `cargo test -p noriba-gui --lib os_notify` → `registration` not found / `aumid` field unknown.

- [x] **Step 3: Implement**
  - Remove `pub const AUMID` (keep its doc comment's meaning on `UNPACKAGED_AUMID` in identity.rs, which already says it). Add `aumid: String` to `Host`.
  - Add:
    ```rust
    /// Whether toasts can be posted under `identity`. A packaged identity needs
    /// no registration (the package declares it); an unpackaged one is
    /// registered in HKCU by `register` on every boot.
    fn registration(identity: &ToastIdentity, register: impl FnOnce() -> bool) -> bool {
        !identity.register_in_hkcu || register()
    }
    ```
  - `init(instance_key: &str, identity: &ToastIdentity)`: `let registered = registration(identity, || match write_icon() { ... set_reg(&identity.aumid, "DisplayName", "noriba") ... })`, keeping today's logging. `set_reg(aumid, value, data)` takes the AUMID for the key path. `remove_group(&group, &identity.aumid)`; build `Host { group, aumid: identity.aumid.clone(), registered, .. }`. Update the doc comment of `init` to say a packaged noriba skips the registration.
  - `remove_group(group: &str, aumid: &str)`; `shutdown` passes `&host.aumid`.
  - `refresh_availability`, `apply_one` (`RemoveGroupedTagWithId`), `show` (`CreateToastNotifierWithId`): use `host.aumid`.
  - `main_windows.rs`: `noriba_gui::window::init_os_notifications(&notify_key, &noriba_gui::platform::toast_identity(noriba_gui::platform::package_family_name().as_deref()));`
  - `grep -n "AUMID" crates/noriba-gui/src` → only `UNPACKAGED_AUMID` and comments remain.

- [x] **Step 4: Run tests and checks:** `cargo test -p noriba-gui --lib os_notify`, `cargo test -p noriba-gui --lib platform::`, `cargo check-win`, `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `fix(gui): post toasts under the package AUMID when packaged instead of a silently dropped custom one (#399)`

### Task 4: exe version resource says `noriba`

**Files:**
- Modify: `crates/noriba-gui/build.rs:3-4`

- [x] **Step 1: Record the current value (the "failing" check):** `cargo build -p noriba-gui` then `powershell.exe -NoProfile -NonInteractive -Command "(Get-Item target\debug\noriba.exe).VersionInfo | Select FileDescription,ProductName,FileVersion"` → `noriba-gui`, `noriba-gui`, `0.14.0`.
- [x] **Step 2: Implement:** after `res.set_icon(...)`:
  ```rust
        // #399: the firewall prompt and Task Manager show these, not the crate name.
        res.set("FileDescription", "noriba");
        res.set("ProductName", "noriba");
  ```
- [x] **Step 3: Verify:** rebuild, re-run the PowerShell line for `noriba.exe` → `noriba`, `noriba`, `0.14.0`. `noriba-cli.exe` has no version resource (winres links it into `noriba.exe` only, as on main; `noriba-cli` never listens, so no firewall prompt names it): all three values are empty there. `cargo check-win`, `cargo check-mac`.
- [x] **Step 4: Commit, push, post the review verdict to the PR**
  Commit: `build(gui): name the Windows exes noriba in their version resource (#399)`

---

## Phase 2: xtask — `cargo xtask bundle` on Windows

### Task 5: MSIX version and manifest (pure)

**Files:**
- Create: `xtask/src/bundle/msix/mod.rs` (module root: `pub mod manifest;` for now)
- Create: `xtask/src/bundle/msix/manifest.rs`
- Modify: `xtask/src/bundle/mod.rs` (`pub mod msix;`)

**Interfaces:**
- Produces:
  ```rust
  pub const IDENTITY_NAME: &str = "TablyRocks.noriba";
  pub struct ManifestInput<'a> { pub version: &'a str, pub publisher: &'a str }
  pub fn msix_version(cargo_version: &str) -> Result<String, String>; // "0.14.0" -> "0.14.0.0"
  pub fn appx_manifest(input: &ManifestInput) -> String;
  ```

- [x] **Step 1: Write the failing tests** (`manifest.rs`, `#[cfg(test)] mod tests`):

```rust
    fn m() -> String {
        appx_manifest(&ManifestInput { version: "0.14.0.0", publisher: "CN=noriba self-signed" })
    }

    #[test]
    fn version_maps_semver_to_four_parts() {
        assert_eq!(msix_version("0.14.0").unwrap(), "0.14.0.0");
        assert_eq!(msix_version("0.14.0-rc.1").unwrap(), "0.14.0.0");
        assert_eq!(msix_version("1.2.3+build").unwrap(), "1.2.3.0");
    }

    #[test]
    fn version_rejects_what_msix_cannot_hold() {
        for bad in ["1.2", "a.b.c", "65536.0.0", "1.2.3.4", ""] {
            assert!(msix_version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn identity_and_properties() {
        let m = m();
        assert!(m.contains(r#"<Identity Name="TablyRocks.noriba" Publisher="CN=noriba self-signed" Version="0.14.0.0" ProcessorArchitecture="x64" />"#), "{m}");
        assert!(m.contains("<DisplayName>noriba</DisplayName>"));
        assert!(m.contains("<PublisherDisplayName>tablyrocks</PublisherDisplayName>"));
        assert!(m.contains(r"<Logo>Assets\StoreLogo.png</Logo>"));
        assert!(m.contains(r#"<Resource Language="en-us" />"#));
        assert!(m.contains(r#"<TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19045.0" MaxVersionTested="10.0.26100.0" />"#));
    }

    #[test]
    fn write_virtualization_is_off_for_files_and_registry() {
        let m = m();
        assert!(m.contains("<desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>"));
        assert!(m.contains("<desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>"));
        assert!(m.contains(r#"<rescap:Capability Name="unvirtualizedResources" />"#));
        assert!(m.contains(r#"<rescap:Capability Name="runFullTrust" />"#));
        assert!(m.contains(r#"<Capability Name="internetClientServer" />"#));
        assert!(m.contains(r#"<Capability Name="privateNetworkClientServer" />"#));
        assert!(m.contains(r#"IgnorableNamespaces="uap uap3 desktop desktop2 desktop6 rescap""#));
    }

    #[test]
    fn two_applications_each_with_one_alias() {
        let m = m();
        assert_eq!(m.matches("<Application ").count(), 2);
        assert_eq!(m.matches("windows.appExecutionAlias").count(), 2);
        assert!(m.contains(r#"<Application Id="noriba" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">"#));
        assert!(m.contains(r#"<Application Id="cli" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">"#));
        assert!(m.contains(r#"<desktop:ExecutionAlias Alias="noriba.exe" />"#));
        assert!(m.contains(r#"<desktop:ExecutionAlias Alias="noriba-cli.exe" />"#));
        assert_eq!(m.matches(r#"AppListEntry="none""#).count(), 1, "only the CLI is hidden from Start");
    }

    #[test]
    fn firewall_rules_sit_under_package_extensions_for_noriba_exe_only() {
        let m = m();
        let apps_end = m.find("</Applications>").unwrap();
        let fw = m.find("windows.firewallRules").unwrap();
        assert!(fw > apps_end, "makeappx rejects firewallRules inside <Application>");
        assert!(m.contains(r#"<desktop2:FirewallRules Executable="noriba.exe">"#));
        assert!(m.contains(r#"<desktop2:Rule Direction="in" IPProtocol="TCP" Profile="all" />"#));
        assert!(m.contains(r#"<desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" />"#));
        assert_eq!(m.matches("<desktop2:Rule ").count(), 2);
    }

    #[test]
    fn publisher_is_escaped() {
        let m = appx_manifest(&ManifestInput { version: "1.0.0.0", publisher: r#"CN="a & b", O=<x>"# });
        assert!(m.contains(r#"Publisher="CN=&quot;a &amp; b&quot;, O=&lt;x&gt;""#), "{m}");
    }

    #[test]
    fn manifest_tags_balance() {
        // Every non-self-closing open tag has its close tag, in order.
        let m = m();
        let mut stack: Vec<String> = Vec::new();
        for raw in m.split('<').skip(1) {
            let tag = raw.split('>').next().unwrap();
            if tag.starts_with('?') || tag.starts_with('!') || tag.ends_with('/') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                assert_eq!(stack.pop().as_deref(), Some(name.trim()), "{m}");
            } else {
                stack.push(tag.split_whitespace().next().unwrap().to_string());
            }
        }
        assert!(stack.is_empty(), "{stack:?}");
    }
```

- [x] **Step 2: Run to verify failure:** `cargo test -p xtask --lib bundle::msix::manifest` → compile errors.

- [x] **Step 3: Implement** `msix_version` (reuse `super::super::plist::bundle_version` to drop the suffix, then require exactly 3 `u16`-parsable parts and append `.0`) and `appx_manifest` producing exactly the spike's final manifest without the probe applications, with the spec §5.2 values (DisplayName `noriba` / `noriba-cli`, Description the same, PublisherDisplayName `tablyrocks`). Add a private `xml_attr_escape` that escapes `& < > "`. Write the document as one `format!` raw string so the layout stays reviewable.

- [x] **Step 4: Run tests and checks:** `cargo test -p xtask --lib bundle::msix` (8 pass), `cargo check-win`, `cargo check-mac`.

- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(xtask): generate the MSIX manifest and version (#399)`

### Task 6: Windows SDK lookup

**Files:**
- Create: `xtask/src/bundle/msix/sdk.rs`; add `pub mod sdk;` to `msix/mod.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct SdkTools { pub makeappx: PathBuf, pub signtool: PathBuf }
  pub fn pick_sdk_version(candidates: &[(String, bool)]) -> Option<String>; // (dir name, has both tools)
  #[cfg(windows)] pub fn find_sdk() -> Result<SdkTools, String>;
  ```

- [x] **Step 1: Failing tests:**

```rust
    fn c(v: &str, ok: bool) -> (String, bool) { (v.to_string(), ok) }

    #[test]
    fn newest_complete_version_wins_numerically() {
        let got = pick_sdk_version(&[c("10.0.9600.0", true), c("10.0.26100.0", true), c("10.0.22621.0", true)]);
        assert_eq!(got.as_deref(), Some("10.0.26100.0"));
    }

    #[test]
    fn incomplete_and_non_version_dirs_are_skipped() {
        let got = pick_sdk_version(&[c("10.0.26100.0", false), c("10.0.22621.0", true), c("arm64", true), c("x64", true)]);
        assert_eq!(got.as_deref(), Some("10.0.22621.0"));
    }

    #[test]
    fn nothing_usable_is_none() {
        assert_eq!(pick_sdk_version(&[c("10.0.26100.0", false)]), None);
        assert_eq!(pick_sdk_version(&[]), None);
    }
```

- [x] **Step 2: Verify failure:** `cargo test -p xtask --lib bundle::msix::sdk`.
- [x] **Step 3: Implement** `pick_sdk_version` (keep names starting with `10.` whose dot-separated parts all parse as `u32`, compare as `Vec<u32>`, require the flag) and `find_sdk` (read `%ProgramFiles(x86)%\Windows Kits\10\bin`, flag = `x64\makeappx.exe` and `x64\signtool.exe` both exist; error text: `Windows SDK not found under <dir>: install the Windows SDK with "MSIX Packaging Tools" and "Signing Tools"`).
- [x] **Step 4: Run tests and checks** (`cargo check-win`, `cargo check-mac`).
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(xtask): find makeappx and signtool in the newest Windows SDK (#399)`

### Task 7: Signing certificate

**Files:**
- Create: `xtask/src/bundle/msix/cert.rs`; add `pub mod cert;` to `msix/mod.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const CERT_ENV: &str = "NORIBA_MSIX_CERT";
  pub const FRIENDLY_NAME: &str = "noriba MSIX signing";
  pub const SUBJECT: &str = "CN=noriba self-signed";
  #[derive(Debug, PartialEq, Eq)] pub enum CertSource { Thumbprint(String), FriendlyName, Create }
  pub fn cert_source(flag: Option<&str>, env: Option<&str>, found_by_name: bool) -> CertSource;
  #[derive(Debug, serde::Deserialize, PartialEq, Eq)] pub struct Cert { pub thumbprint: String, pub subject: String }
  pub fn parse_cert_json(text: &str) -> Result<Cert, String>; // last line starting with '{'
  pub fn trust_command(cer: &Path) -> String;
  #[cfg(windows)] pub fn resolve(flag: Option<&str>) -> Result<Cert, String>;
  #[cfg(windows)] pub fn export_cer(cert: &Cert, cer: &Path) -> Result<(), String>;
  #[cfg(windows)] pub fn is_trusted(cert: &Cert) -> Result<bool, String>;
  ```

- [x] **Step 1: Failing tests:**

```rust
    #[test]
    fn flag_then_env_then_friendly_name_then_create() {
        assert_eq!(cert_source(Some("AB"), Some("CD"), true), CertSource::Thumbprint("AB".into()));
        assert_eq!(cert_source(None, Some("CD"), true), CertSource::Thumbprint("CD".into()));
        assert_eq!(cert_source(None, None, true), CertSource::FriendlyName);
        assert_eq!(cert_source(None, None, false), CertSource::Create);
    }

    #[test]
    fn blank_values_count_as_absent() {
        assert_eq!(cert_source(Some("  "), Some(""), false), CertSource::Create);
    }

    #[test]
    fn json_is_read_from_the_last_object_line() {
        let out = "WARNING: noise\n{\"thumbprint\":\"A1B2\",\"subject\":\"CN=noriba self-signed\"}\n";
        assert_eq!(parse_cert_json(out).unwrap(), Cert { thumbprint: "A1B2".into(), subject: "CN=noriba self-signed".into() });
        assert!(parse_cert_json("no json").is_err());
    }

    #[test]
    fn trust_command_targets_local_machine_trusted_people() {
        let cmd = trust_command(Path::new(r"C:\r\target\bundle\noriba-msix-signing.cer"));
        assert!(cmd.contains(r"Import-Certificate -FilePath 'C:\r\target\bundle\noriba-msix-signing.cer'"), "{cmd}");
        assert!(cmd.contains(r"-CertStoreLocation Cert:\LocalMachine\TrustedPeople"), "{cmd}");
    }
```

- [x] **Step 2: Verify failure:** `cargo test -p xtask --lib bundle::msix::cert`.
- [x] **Step 3: Implement.** Pure parts as tested (thumbprints are trimmed and upper-cased). Windows parts run `powershell.exe -NoProfile -NonInteractive -Command <script>` through `crate::exec::Cmd` with a 120 s timeout and end each script with `| ConvertTo-Json -Compress`:
  - by thumbprint: `Get-Item Cert:\CurrentUser\My\<tp>`; refuse when missing or when `EnhancedKeyUsageList.ObjectId` lacks `1.3.6.1.5.5.7.3.3`.
  - by friendly name: newest `NotAfter` among `Get-ChildItem Cert:\CurrentUser\My | ? { $_.FriendlyName -eq 'noriba MSIX signing' -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey }`.
  - create: the spec §5.4 `New-SelfSignedCertificate` line (`-KeyExportPolicy NonExportable -NotAfter (Get-Date).AddYears(5)`), printing `created signing certificate <thumbprint> (CN=noriba self-signed)`.
  - `export_cer`: `Export-Certificate -Cert Cert:\CurrentUser\My\<tp> -FilePath <cer> -Type CERT`.
  - `is_trusted`: `Test-Path Cert:\LocalMachine\TrustedPeople\<tp>` or `Cert:\LocalMachine\Root\<tp>`.
  - Before writing these, run `powershell.exe -NoProfile -NonInteractive -Command "Get-Command New-SelfSignedCertificate,Export-Certificate | Select -Expand Source"` once; if 5.1 cannot load the PKI module, switch the program to `pwsh.exe` and note it in the commit body.
- [x] **Step 4: Run tests and checks.**
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(xtask): resolve or create the MSIX signing certificate (#399)`

### Task 8: Logos

**Files:**
- Create: `crates/noriba-gui/assets/msix/StoreLogo.png` (50×50), `Square44x44Logo.png` (44×44), `Square150x150Logo.png` (150×150), `README.md`

- [x] **Step 1: Generate once** from `crates/noriba-gui/assets/noriba-1024.png` with a throwaway script in the scratchpad (System.Drawing, `HighQualityBicubic`), as in the spike.
- [x] **Step 2: Verify** sizes: `powershell.exe -NoProfile -Command "Add-Type -A System.Drawing; Get-ChildItem crates\noriba-gui\assets\msix\*.png | % { $i=[Drawing.Image]::FromFile($_.FullName); '{0} {1}x{2}' -f $_.Name,$i.Width,$i.Height; $i.Dispose() }"`.
- [x] **Step 3: Write `README.md`** (2 lines): the three files are the MSIX logos copied by `cargo xtask bundle`, resized once from `../noriba-1024.png`; regenerate them by hand if the icon changes.
- [x] **Step 4: Commit, push**
  Commit: `assets: add the MSIX logos (#399)`

### Task 9: The Windows `bundle` driver and the install gate

**Files:**
- Modify: `xtask/src/bundle/msix/mod.rs` (driver)
- Modify: `xtask/src/bundle/mod.rs` (dispatch; delete `bundle_is_macos_only_elsewhere`; the non-macOS-non-Windows stub)
- Modify: `xtask/src/main.rs` (usage line)
- Modify: `docs/qa/app-bundle.toml` (drop `bundle_is_macos_only_elsewhere` from BUNDLE-007)

**Interfaces:**
- Consumes: Tasks 5–8
- Produces:
  ```rust
  pub fn install_gate(running: bool, trusted: bool, trust_cmd: &str) -> Result<(), String>;
  pub fn msix_file_name(version4: &str) -> String; // "0.14.0.0" -> "noriba-0.14.0-x64.msix"
  #[cfg(windows)] pub fn bundle(root: &Path, opts: &BundleOptions) -> Result<u8, String>;
  ```

- [x] **Step 1: Failing tests** (`msix/mod.rs`):

```rust
    #[test]
    fn install_is_refused_while_the_package_runs() {
        let e = install_gate(true, true, "cmd").unwrap_err();
        assert!(e.contains("quit noriba"), "{e}");
    }

    #[test]
    fn install_is_refused_until_the_certificate_is_trusted() {
        let e = install_gate(false, false, "Import-Certificate ...").unwrap_err();
        assert!(e.contains("Import-Certificate ..."), "{e}");
    }

    #[test]
    fn install_goes_ahead_when_stopped_and_trusted() {
        assert!(install_gate(false, true, "x").is_ok());
    }

    #[test]
    fn file_name_drops_the_fourth_part() {
        assert_eq!(msix_file_name("0.14.0.0"), "noriba-0.14.0-x64.msix");
    }
```

- [x] **Step 2: Verify failure:** `cargo test -p xtask --lib bundle::msix`.
- [x] **Step 3: Implement**
  - `install_gate`: running → `Err("noriba (MSIX) is running; quit noriba and run again")`; untrusted → `Err(format!("the signing certificate is not trusted on this PC; run this in an administrator PowerShell, then run again:\n  {trust_cmd}"))`.
  - `bundle` (Windows) follows spec §5.1 steps 1–10 in order: `sdk::find_sdk` → `plist::read_gui_version` + `manifest::msix_version` → `cargo build --release -p noriba-gui --target-dir <root>/target` (same as macOS) → `cert::resolve(opts.sign)` → recreate `target/bundle/msix/` and copy `noriba.exe`, `noriba-cli.exe`, `crates/noriba-gui/assets/msix/*.png` into `Assets/`, write `AppxManifest.xml` → `makeappx pack /o /d <layout> /p <msix>` → `signtool sign /fd SHA256 /sha1 <tp> /s My <msix>` → `cert::export_cer` to `target/bundle/noriba-msix-signing.cer` → `cert::is_trusted`; print `bundle: <msix>` and, when untrusted, the trust command → with `--install`: query `Get-AppxPackage -Name TablyRocks.noriba` + `Get-Process noriba,noriba-cli` whose `Path` is under its `InstallLocation` for `running`, run `install_gate`, then `Add-AppxPackage <msix>`. Each failing step prints `bundle: <message>` and returns `Ok(1)` like macOS.
  - `bundle/mod.rs`: `#[cfg(target_os = "windows")] pub fn bundle(root, opts) -> Result<u8, String> { msix::bundle(root, opts) }`; change the stub to `#[cfg(not(any(target_os = "macos", target_os = "windows")))]` with message `cargo xtask bundle runs on macOS and Windows only`; delete the `bundle_is_macos_only_elsewhere` test (it would now run a release build on Windows).
  - `main.rs` usage: `cargo xtask bundle [--install] [--sign <identity | thumbprint>]   (macOS: .app, Windows: .msix)`.
  - `docs/qa/app-bundle.toml`: remove the `bundle_is_macos_only_elsewhere` line from BUNDLE-007.
- [x] **Step 4: Run** `cargo test -p xtask`, `cargo xtask qa lint`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(xtask): build, sign and sideload the Windows MSIX with cargo xtask bundle (#399)`

---

## Phase 3: Records

### Task 10: ADR 0044 and the invariants

**Files:**
- Create: `docs/adr/0044-windows-msix-distribution.md` (English, the format of `docs/adr/README.md`)
- Modify: `docs/adr/README.md` (index row)
- Modify: `.agents/rules/invariants.md` §11 (Windows Notification Requirements, One Icon per Exe Path) and §15 (Single Instance Enforcement, App Bundle Installation)

- [x] **Step 1: Write ADR 0044**: Status Accepted, Date 2026-12-18, Deciders Yoichiro, Consulted Claude Code; Context (spec §1, spike), Decision (spec §3.1 / §3.2 / §5.1–§5.5), Alternatives (zip, MSI / Inno, a manifest template file, `cargo-packager`, no firewall rules, Private-only rules, renamed aliases, hand-made certificates), Consequences (packaged keys, Store deferred, certificate trust, PATH clash with `cargo install`, invariants narrowed), References (spec, spike, ADR 0012, 0015, 0038).
- [x] **Step 2: Update invariants**:
  - §11: "The HKCU AUMID `rocks.tably.noriba` is written on every boot **when unpackaged; a packaged noriba (MSIX) never writes it and posts under its package AUMID `<PackageFamilyName>!noriba` (`platform::toast_identity`)**".
  - §11 One Icon per Exe Path → "One Icon per Instance Key: the tray `guidItem` derives from `this_instance_key` (the exe path when unpackaged, the PackageFamilyName when packaged) ...".
  - §15: "The key is `this_instance_key`: a fixed FNV-1a of the canonical exe path (never `DefaultHasher`) when unpackaged, of `package:<PackageFamilyName>` when packaged ...".
  - §15 App Bundle Installation: add "On Windows, `--install` sideloads only `TablyRocks.noriba` and refuses while that package runs or while its certificate is untrusted."
- [x] **Step 3: Verify** `cargo xtask qa lint` and that every changed invariant names a function that exists (`grep -rn "fn this_instance_key\|fn toast_identity" crates`).
- [x] **Step 4: Commit, push**
  Commit: `docs: record ADR 0044 and the packaged-identity invariants for the Windows MSIX (#399)`

### Task 11: Build, sideload and look (Windows, with the user)

This task changes what a user sees, so it ends with a look at the real app. A release MSIX ignores `NORIBA_DEV_PROFILE` (debug builds only) and would read the user's real `%APPDATA%\noriba`, so the look runs in two parts.

- [x] **Step 1: Release MSIX, install only (no launch yet):** `cargo xtask bundle` → the user runs the printed `Import-Certificate` line in an administrator PowerShell → `cargo xtask bundle --install`. Expect: `Get-AppxPackage TablyRocks.noriba` shows the version `0.14.0.0` and `SignatureKind Developer`; `Get-NetFirewallApplicationFilter -Program '<InstallLocation>\noriba.exe' | Get-NetFirewallRule` shows two inbound Allow rules (TCP, UDP) before any launch; `noriba-cli --help` from a fresh PowerShell resolves through `%LOCALAPPDATA%\Microsoft\WindowsApps` only when it comes first on PATH (on this PC `~/.cargo/bin` wins: check `Get-Command noriba-cli -All`).
- [x] **Step 2: Ask the user before launching the release package.** It shares `%APPDATA%\noriba` and the Credential Manager passcodes with the user's own noriba; its instance key differs, so both would run at once and both would write `workspace.toml`. Offer: (a) the user quits their own noriba for the duration, or (b) skip the launch and check spec §6.2 items 2–6 only with the debug check in Step 3. Wait for the answer.
- [x] **Step 3: Debug check with an isolated profile** (only if the user chose (b) or after (a)): copy `target\debug\noriba.exe`/`noriba-cli.exe` over the layout in `target\bundle\msix`, re-pack and re-sign with the same steps the driver printed (or temporarily via the spike scripts), install, and launch through the alias with `NORIBA_DEV_PROFILE=<scratchpad>\profile` and `NORIBA_TRACE_LOG=<scratchpad>\trace.log` as in the spike. Then, with the user watching:
  1. `noriba-cli view open README.md` in a noriba PowerShell tab shows the README; the same from a WSL tab (`NORIBA_CLI` is the alias folder `/mnt/c/Users/<user>/AppData/Local/Microsoft/WindowsApps/noriba-cli.exe`, run through the `noriba-cli` wrapper).
  2. OSC 9 after 5 s with the focus elsewhere shows a toast (the `CreateToastNotifierWithId("<pfn>!noriba")` path, spec §5.5); clicking it brings noriba forward. If no toast shows, stop and report: the fallback is `CreateToastNotifier()` without an id.
  3. `%LOCALAPPDATA%\Packages\TablyRocks.noriba_*\LocalCache` has no `noriba` folder.
  4. Messaging with the other PC (project `msix-check`, a generated passcode): no firewall prompt, `msg send` arrives.
  5. Pin the tray icon ("always show"), bump the package to `0.14.0.1` (re-pack), reinstall, launch: the icon is still shown.
- [x] **Step 4: Clean up** what this task created: stop only the packaged processes it started (by id), `Remove-AppxPackage` the package, delete the scratchpad profile, the `msix-check` passcode (`cmdkey /delete:noriba-dev/passcode/<uuid>`), and give the user the administrator line to remove the certificate from `LocalMachine\TrustedPeople` if they do not want to keep it. The `CN=noriba self-signed` certificate in `CurrentUser\My` stays (it is reused by the next `cargo xtask bundle`) unless the user asks.
- [x] **Step 5: Post the results to the PR** (`gh pr comment`), including anything that differed from the spec.

---

## After the plan

- `noriba-qa-manifest`: register the new tests (spec §6.3: `app-bundle.toml`, `startup-exit.toml`, `status-item.toml`, `os-notify.toml`) and the manual items of Task 11.
- `noriba-doc-sync`: README "Windows package (MSIX)" section (build, trust, install, uninstall, certificate renewal after 5 years, the PATH clash with `cargo install`), `docs/guide` if it describes installation, `.agents/rules/cross-platform.md` (the Windows SDK is needed only for `cargo xtask bundle`).
