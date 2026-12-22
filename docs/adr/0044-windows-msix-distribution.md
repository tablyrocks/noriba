# ADR 0044: Windows is distributed as a full-trust MSIX built by `cargo xtask bundle` (write virtualization disabled, package firewall rules for all profiles, package-identity keys, self-signed by default; Store submission deferred)

**Status:** Accepted
**Date:** 2026-12-18
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, spike, implementation)
**Supersedes:** [ADR 0020](0020-os-notifications-no-in-app-toasts.md) (D4 / §4.1 in part: for a packaged process the toast AUMID is the package's own and HKCU is not written; and the §4.1 clause that COM is not initialised for notifications, in part: the packaged toast activator has a COM apartment of its own) and [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md) (D12 in part: for a packaged process the instance key is the FNV-1a of `package:<PackageFamilyName>`). It also narrows three invariants and extends App Bundle Installation, see "Consequences".

## Context

Issue #399: Windows noriba could only be installed by building from source, while macOS has `cargo xtask bundle` ([ADR 0015](0015-macos-distribution-adhoc-signed-bundle.md)). `docs/vision.md` names a Windows Store installer as a long-term goal, and the Store takes MSIX. The [spike](../superpowers/spikes/2026-12-18-msix-packaging-spike.md) packaged the current noriba and found five things (design spec §1):

1. Writes by the package process to new folders under `%APPDATA%` / `%LOCALAPPDATA%` are redirected to `%LOCALAPPDATA%\Packages\<pfn>\LocalCache`, so a first-time user's settings, ConPTY and WebView2 data land in a copy no outside `noriba-cli` or unpackaged noriba can see.
2. Toasts posted under the HKCU AUMID `rocks.tably.noriba` are dropped without an error inside a package; the package's own AUMID works (spike H5).
3. A firewall rule binds to the versioned exe path (`WindowsApps\<name>_<version>_x64__<hash>\noriba.exe`), so every update showed the prompt again and left stale rules (H8).
4. The single-instance, tray GUID, notification group and IPC keys are built from the exe path, so they change with every package version (H7).
5. The prompt and Task Manager showed `noriba-gui`, the crate name, as the description.

## Decision

- **`cargo xtask bundle` builds an MSIX on Windows** (`xtask/src/bundle/msix/`: `manifest`, `sdk`, `cert`, `install`, and the driver in `mod.rs`), `target/bundle/noriba-<A.B.C>-x64.msix`. The manifest is assembled by a pure Rust function and pinned by unit tests, as `plist.rs` does for macOS. The only external tools are `makeappx` and `signtool` from the Windows SDK and PowerShell. `--install` sideloads with `Add-AppxPackage` and touches only the package `TablyRocks.noriba`: it refuses while that package runs, and while its certificate is not trusted. It never touches an unpackaged noriba.
- **Full trust, write virtualization off.** `runFullTrust` plus `unvirtualizedResources`, with `desktop6:RegistryWriteVirtualization` and `desktop6:FileSystemWriteVirtualization` disabled. The only reason is that noriba's own data stays in the real `%APPDATA%\noriba`, shared with an unpackaged noriba (not for the shells, which run outside the package anyway).
- **Firewall rules in the manifest.** `desktop2:FirewallRules` at the `Package` level (inside `Application` `makeappx` rejects it), for `noriba.exe` only, inbound, TCP and UDP, all profiles. They are keyed on the package, not the versioned path, so an update brings no prompt. The ports are not narrowed: the TCP port is chosen by the OS and the UDP lookup port is a setting ([ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)). The protection stays the CPace authentication of [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md), not the firewall.
- **Aliases keep today's names**: `noriba.exe` and `noriba-cli.exe` as execution aliases (one per `Application`, so `noriba-cli.exe` is a second hidden `Application` with `AppListEntry="none"`).
- **Keys follow the package identity** (`crates/noriba-gui/src/platform/identity.rs`). `instance_key(package_family, exe)` returns the exe-path key unchanged when unpackaged and an FNV-1a of `package:<PackageFamilyName>` when packaged; `this_instance_key()` is the one place the process key is decided and single instance, tray GUID, notification group and IPC endpoint use it. `package_family_name()` (`platform/windows/package.rs`, `GetCurrentPackageFamilyName`, asked once) is `None` in every unpackaged process and test.
- **Toasts follow the package identity.** `toast_identity(package_family)` gives `ToastIdentity { aumid, register_in_hkcu }`: unpackaged is `UNPACKAGED_AUMID` (`rocks.tably.noriba`) written to HKCU as before; packaged is `<PackageFamilyName>!noriba` (`PACKAGE_APP_ID`) and nothing is written to HKCU. `os_notify::init(instance_key, &ToastIdentity)` keeps the AUMID in its host state.
- **Self-signed certificate made by xtask.** The thumbprint comes from `--sign`, then `NORIBA_MSIX_CERT`, then the newest valid `noriba MSIX signing` certificate in `CurrentUser\My`, else xtask creates `CN=noriba self-signed`: `-Type Custom`, key usage `DigitalSignature`, only the code-signing EKU, Basic Constraints non-CA, `NonExportable`, 5 years, `CurrentUser\My`. The manifest Publisher is read back from the certificate so `signtool` matches. Only the public `.cer` is exported; no `.pfx` exists. xtask never writes `LocalMachine`: it prints the administrator `Import-Certificate` line for `LocalMachine\TrustedPeople`. PowerShell runs as Windows PowerShell 5.1 with `-NoProfile -NonInteractive` and a pinned `PSModulePath` (a PowerShell 7 parent otherwise hides the `Cert:` drive), a guard that the `Cert:` drive exists, and the console output encoding restored afterwards.
- **The CLI folder is the alias folder when packaged.** `SessionEnvBase::for_this_process` uses `%LOCALAPPDATA%\Microsoft\WindowsApps` (where the package's `noriba-cli.exe` alias lives) for the end of the child's `PATH` and for the WSL `NORIBA_CLI`, because WSL cannot execute files under `Program Files\WindowsApps` (`Permission denied`, measured) while the alias runs. Unpackaged it stays the exe's folder; without `LOCALAPPDATA` it falls back to the exe's folder (`cli_dir`).
- **A packaged toast click arrives through a COM toast activator.** A click on a packaged app's toast is delivered to the class named by `ToastNotificationActivation`, not to the toast's `Activated` event. The manifest declares `windows.toastNotificationActivation` and a `windows.comServer` `ExeServer` (`noriba.exe`, `Arguments="-ToastActivated"`) for CLSID `5BE4FBAB-4319-4E28-81E6-EE20C3FA2429` (no braces in the manifest, as the schema requires) (`identity::TOAST_ACTIVATOR_CLSID` and the xtask manifest, compared by a test). A packaged noriba registers the class at boot (`platform/windows/toast_activator.rs`: a thread of its own in the MTA, `CoRegisterClassObject` with `CLSCTX_LOCAL_SERVER` and `REGCLS_MULTIPLEUSE`), so `Activate` runs on a COM RPC thread of the running process. It accepts at most 64 UTF-16 units, accepts only a canonical `NotifyKey`, queues it and posts `WM_NORIBA_OS_NOTIFY` (the path of an in-process click), never touching `App`, and always returns S_OK. The class is callable by processes of the same user, so its effect is limited to what a click does. Unpackaged noriba registers nothing and keeps `Activated`. `windows-core` becomes a regular Windows dependency (the `#[implement]` macro expands to it).
- **Forwarding by `WM_COPYDATA` was tried and dropped.** A first version let the process Windows relaunches for a click forward the identifier to the running instance. In the packaged build a banner click came forward once, but later banner clicks and every Notification Center click only flashed the taskbar (foreground rights do not survive the relaunch), although the event log showed a `[LaunchProcess]` for each click. The COM activator gives the running process the click directly, as the unpackaged `Activated` does.
- **`FileDescription` and `ProductName` are `noriba`** in the exe resource (`build.rs`, unpackaged too). winres links the resource into `noriba.exe` only (as on main), so `noriba-cli.exe` has no version resource; `noriba-cli` never listens, so no firewall prompt names it.

## Alternatives considered

- **A zip of the exes**: rejected. It has no identity, no Store path, no firewall-by-package and no aliases (spec §1, §3.1).
- **MSI / Inno Setup**: not recorded as separately evaluated; MSIX was chosen in the Issue as the shortest path to the Store (spec §3.2).
- **A manifest template file with `{{VERSION}}`** (spec §3.1 option 2): rejected. A mismatch between template and substitution shows only at run time, and the command would differ per OS.
- **`cargo-packager` or a similar tool** (option 3): rejected. It adds a dependency, and it is not known to support `unvirtualizedResources`, `desktop6`, `desktop2:FirewallRules` or a second `Application`.
- **No firewall rules in the manifest**: rejected. The spike showed the prompt returns with every version and stale rules pile up (spike H8).
- **Private-profile-only rules**: rejected by Yoichiro. Windows 11's own prompt allows both profiles with one "Allow", and the guard is CPace, not the firewall (spec §3.2).
- **Differently named aliases** (such as `noriba-msix`): rejected. Skills and procedures call `noriba-cli`; with a `cargo install` copy on the PATH the earlier PATH entry wins, which the README says (spec §3.2).
- **A hand-made certificate (`openssl`, a `.pfx`)**: rejected. Letting xtask create the certificate guarantees the Publisher matches and keeps the private key non-exportable and out of any file (spec §3.2, §4).

## Consequences

- **Narrowed and extended invariants** (`.agents/rules/invariants.md` §11, §15): the HKCU AUMID is written only when unpackaged; "never initialise COM for notifications" now means never on the UI thread, because the packaged toast activator initialises the MTA on a thread of its own; "One Icon per Exe Path" is now per instance key; the single-instance key is the exe-path FNV-1a only when unpackaged; "App Bundle Installation" now covers the Windows `--install`.
- **Packaged and unpackaged noriba differ in key.** Both can run at once and both read the same `%APPDATA%\noriba`, so a user should run one at a time. A `cargo install` copy and the package both provide `noriba-cli`; the earlier PATH entry wins.
- **A second launch's arguments are still dropped**, except that a packaged noriba accepts `-ToastActivated` (the COM server launch, a normal launch with the single-instance check). If the class cannot be registered, or a click arrives while the main window does not exist yet, the click is dropped or only brings the running instance forward.
- **Certificate trust is a manual administrator step**, repeated when the 5-year certificate is replaced (the Publisher is unchanged, so the new certificate installs as an update once trusted).
- **Store submission is deferred** (own Issue with #365): the identity, Publisher and name are those of the sideload and change at Partner Center.
- **Updates keep the tray pin** by design (the GUID follows the package family); this is checked by hand (spec §6.2).
- **Known limits.** `noriba-cli.exe` has no version resource at all (winres links it into `noriba.exe` only, see above). The PowerShell dependency is Windows PowerShell 5.1; `makeappx` and `signtool` need the Windows SDK, which only `cargo xtask bundle` needs. MinVersion is 10.0.19045.0 but Windows 10 is not tried.
- [ADR 0012](0012-bundle-modern-conpty-host.md) (the bundled ConPTY host) is unchanged: it ran the same in the package (spike H2).

## References

- Issue #399
- Design spec [`2026-12-18-noriba-issue399-msix-packaging-design.md`](../superpowers/specs/2026-12-18-noriba-issue399-msix-packaging-design.md) (§1, §3, §4, §5, §7)
- Spike [`2026-12-18-msix-packaging-spike.md`](../superpowers/spikes/2026-12-18-msix-packaging-spike.md)
- Plan [`2026-12-18-noriba-issue399-msix-packaging.md`](../superpowers/plans/2026-12-18-noriba-issue399-msix-packaging.md)
- [ADR 0012](0012-bundle-modern-conpty-host.md), [ADR 0015](0015-macos-distribution-adhoc-signed-bundle.md), [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md), [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)

## Later changes

- 2026-12-22, [ADR 0047](0047-license-allow-list-and-third-party-notices.md) (#363): the package also carries `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.md` at its root.
