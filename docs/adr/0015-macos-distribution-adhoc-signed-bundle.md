# ADR 0015: macOS is distributed as a `.app` built by `cargo xtask bundle` (ad-hoc signed with Hardened Runtime by default, no Sandbox, no entitlements; Developer ID and notarization deferred to v1.0)

**Status:** Accepted
**Date:** 2026-10-06
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The original plan in the macOS overall design [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §3.3 (Developer ID signing + notarization, a 6-key `entitlements.plist`) and the CI in §4 Phase 4 (in part; "no Sandbox" is unchanged)

## Context

The original plan in the macOS overall design §3.3 was this. Add Hardened Runtime and minimal entitlements, sign with Developer ID Application, notarize with the Apple Notary Service, and pass Gatekeeper without a Sandbox.

On 2026-09-29, at Yoichiro's instruction, Developer ID signing and notarization were deferred to v1.0.0. Until then, noriba is distributed with an ad-hoc signature (`codesign --sign -`) (the 2026-09-29 addendum to §3.3).

The goal of mac.6 (2026-10-06) was to let noriba be launched every day as `/Applications/noriba.app` from Finder / Dock / Spotlight instead of `cargo run`. The scope was limited to building the `.app` locally ([`2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md) §0).

## Decision

**The `.app` is built with `cargo xtask bundle [--install] [--sign <identity>]`. The default signature is ad-hoc, with Hardened Runtime (`--options runtime`). App Sandbox is not used, and no entitlements are attached. Developer ID signing and notarization are deferred to v1.0.0**

- **How it is built**: xtask does the release build, the assembly (`Info.plist`, icon), signing and verification. No external tools are used (mac.6 §0 item 4, §1.2).
- **Signing identity**: chosen in this order: `--sign` -> the environment variable `NORIBA_CODESIGN_IDENTITY` -> ad-hoc (`-`) (mac.6 §0 item 5, §1.1).
- **No entitlements**: the Hardened Runtime exception keys and `get-task-allow` are the same as false when absent. `com.apple.security.inherit` has no meaning for an app without a Sandbox (mac.6 §1.4, the 2026-10-06 addendum to §3.3).
- **No Sandbox**: noriba launches arbitrary commands in a PTY, so it cannot coexist with App Sandbox (macos-support §3.3, §6).
- `--install` replaces `/Applications/noriba.app` safely. It does not break an app it cannot confirm is noriba, or an app that is running (mac.6 §3).

## Alternatives considered

- **App Sandbox / App Store distribution**: rejected. It is fatal for running commands in a PTY. It would need exception entitlements to be requested, and passing review is uncertain. Terminal.app and iTerm2 also ship without a Sandbox (macos-support §3.3, §6).
- **Developer ID signing + notarization now**: deferred to v1.0.0 (2026-09-29, §3.3 addendum). The reason for not joining the Apple Developer Program in mac.0 was that $99 a year could wait until after a GO verdict, and the cost would not be wasted if the work stopped (mac.0 spec §2 A4). The reason for the 2026-09-29 deferral itself was not recorded. The follow-up is #338.
- **A 6-key `entitlements.plist`**: rejected. Each key either gave the same state when absent or had no meaning (mac.6 §1.4).
- **A bash script (option B) / `cargo-bundle` (option C)**: not adopted (mac.6 §0 item 4). The spec does not give the reason. The only thing on record is that the spike-07 procedure was complete without external tools, so `cargo-bundle` and the like were not needed ([spike-07](../superpowers/spikes/mac-poc-notes/spike-07-app-bundle.md)).
- **Signing and notarization in CI**: mac.6 did not build CI at all and put it in the Backlog (mac.6 §0 item 1). Handling of certificates and Secrets will be decided in v1.0.0 (macos-support §5.3).

## Consequences

- **Gatekeeper stops it on other Macs**: it is not notarized, so until v1.0.0 a manual open procedure is needed (mac.6 §7 R5).
- **Privacy permissions**: an ad-hoc signed app is identified by its cdhash. So a rebuild means the privacy permissions (TCC) must be granted again. mac.6 recommended a self-signed certificate (mac.6 §0, §7 R3).
- **Keychain (v0.13.0, #332)**: with no entitlements, the data protection keychain cannot be used (-34018). The passcodes are kept in one item in the login keychain. With an ad-hoc signature, the keychain dialog appears at launch after every rebuild. It also appears with a self-signed certificate. So the recommendation became to use an Apple Development certificate, which Xcode creates for free, through `--sign` or `NORIBA_CODESIGN_IDENTITY`. With that, the dialog appears only the first time ([`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §2 non-goals, §5.9, [ADR 0026](0026-passcode-in-os-credential-store.md)).
- **Rules**: "never attach entitlements (`verify` rejects them)" and the `--install` safety rules are written in `.agents/rules/invariants.md` §15.
- **Later additions**: since v0.5.0, the `.app` also contains a separately signed `noriba-cli` (the CLI is signed first, and `--deep` is not used). Installation happens only after confirming that the CLI runs under Hardened Runtime (`xtask/src/bundle/sign.rs`, `mod.rs`).

## References

- macOS overall design: [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §3.3 (2026-09-29 / 2026-10-06 addenda), §5.3, §6
- `.app` bundling: [`2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md) §0 / §1.4 / §7
- PoC: [`2026-09-25-noriba-v0.5.0-mac.0-poc-design.md`](../superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md) §2 A4, [spike-07](../superpowers/spikes/mac-poc-notes/spike-07-app-bundle.md)
- Effect on the keychain: [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §2 / §5.9, [`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md)
- Bundling `noriba-cli`: [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)

## Later changes

- 2026-12-22, [ADR 0047](0047-license-allow-list-and-third-party-notices.md) (#363): the app also carries `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.md` in `Contents/Resources`, copied before signing.
- 2026-12-24, v1.0.0 release: Developer ID signing and notarization are no longer part of v1.0.0. v1.0.0 is the first open-source release and ships the ad-hoc signed `.app` described here, so the manual open procedure on other Macs stays after v1.0.0. No version is set for signing and notarization; the work is tracked in #338. Read "deferred to v1.0.0" in the title and the text above as "deferred, with no version set".
