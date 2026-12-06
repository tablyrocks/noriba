# ADR 0015: macOS の配布は `cargo xtask bundle` で作る `.app` にする (既定は ad-hoc 署名 + Hardened Runtime、Sandbox なし、entitlements なし。Developer ID と公証は v1.0 まで延ばす)

**Status:** Accepted
**Date:** 2026-10-06
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** macOS 全体設計 [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §3.3 の当初の案 (Developer ID 署名 + 公証、6 キーの `entitlements.plist`) と §4 Phase 4 の CI (一部。Sandbox なしは変えない)

## Context

macOS 全体設計 §3.3 の当初の計画はこうだった。Hardened Runtime と最小限の entitlements を付け、Developer ID Application で署名し、Apple Notary Service で公証して、Sandbox なしで Gatekeeper を通す。

2026-09-29 に洋一郎さんの指示で、Developer ID 署名と公証を v1.0.0 まで延ばした。それまでは ad-hoc 署名 (`codesign --sign -`) で配布する (§3.3 の 2026-09-29 追記)。

mac.6 (2026-10-06) の目的は、noriba を `cargo run` ではなく `/Applications/noriba.app` として Finder / Dock / Spotlight から毎日起動できるようにすることだった。対象はローカルでの `.app` 化だけにした ([`2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md) §0)。

## Decision

**`.app` は `cargo xtask bundle [--install] [--sign <identity>]` で作る。署名の既定は ad-hoc で、Hardened Runtime (`--options runtime`) を付ける。App Sandbox は使わず、entitlements は付けない。Developer ID 署名と公証は v1.0.0 まで延ばす**

- **作り方**: xtask の中で release ビルド、組み立て (`Info.plist`、アイコン)、署名、確認まで行う。外部ツールは使わない (mac.6 §0 の 4、§1.2)。
- **署名の identity**: `--sign` → 環境変数 `NORIBA_CODESIGN_IDENTITY` → ad-hoc (`-`) の順で決める (mac.6 §0 の 5、§1.1)。
- **entitlements なし**: Hardened Runtime の例外キーと `get-task-allow` は、付けなければ false と同じになる。`com.apple.security.inherit` は Sandbox なしのアプリでは意味がない (mac.6 §1.4、§3.3 の 2026-10-06 追記)。
- **Sandbox なし**: PTY で任意のコマンドを起動するので、App Sandbox とは両立しない (macos-support §3.3、§6)。
- `--install` は `/Applications/noriba.app` を安全に置き換える。noriba と確認できないアプリや、起動中のアプリは壊さない (mac.6 §3)。

## Alternatives considered

- **App Sandbox / App Store 配布**: 退けた。PTY での実行に致命的に効く。例外の entitlements を申請する必要があり、審査を通るかも不確か。Terminal.app や iTerm2 も Sandbox なしで出している (macos-support §3.3、§6)。
- **今すぐ Developer ID 署名 + 公証にする**: v1.0.0 まで延ばした (2026-09-29、§3.3 追記)。mac.0 で Apple Developer Program に登録しなかった理由は、年 $99 は GO と判定した後で十分で、やめたときに費用が無駄にならないから (mac.0 spec §2 A4)。2026-09-29 に延ばしたこと自体の理由は記録されていない。後続は #338。
- **6 キーの `entitlements.plist`**: 退けた。付けなくても同じ状態になるか、意味がないキーだった (mac.6 §1.4)。
- **bash スクリプト (案 B) / `cargo-bundle` (案 C)**: 採らなかった (mac.6 §0 の 4)。採らなかった理由は spec に書かれていない。記録にあるのは、spike-07 の手順が外部ツールなしで完結し、`cargo-bundle` などは要らなかったということだけ ([spike-07](../superpowers/spikes/mac-poc-notes/spike-07-app-bundle.md))。
- **CI での署名・公証**: mac.6 では CI 自体を作らず、Backlog に入れた (mac.6 §0 の 1)。証明書と Secrets の扱いは v1.0.0 で決める (macos-support §5.3)。

## Consequences

- **ほかの Mac では Gatekeeper に止められる**: 公証していないので、v1.0.0 までは手で開く手順が要る (mac.6 §7 R5)。
- **プライバシーの許可**: ad-hoc 署名のアプリは cdhash で見分けられる。そのため、ビルドし直すとプライバシーの許可 (TCC) を取り直すことになる。mac.6 では自己署名の証明書を勧めた (mac.6 §0、§7 R3)。
- **キーチェーン (v0.13.0、#332)**: entitlements を付けないので、データ保護キーチェーンは使えない (-34018)。パスコードはログインキーチェーンの 1 項目に置く。ad-hoc 署名では、ビルドし直すたびに、起動時のキーチェーンのダイアログが出る。自己署名の証明書でも出る。そこで、Xcode で無料で作れる Apple Development 証明書を `--sign` か `NORIBA_CODESIGN_IDENTITY` で使うことを勧めるようにした。これなら最初の 1 回で済む ([`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §2 非ゴール、§5.9、[ADR 0026](0026-passcode-in-os-credential-store.md))。
- **規則**: 「entitlements は決して付けない (`verify` が拒む)」と `--install` の安全規則を `.agents/rules/invariants.md` §15 に書いた。
- **後からの追加**: v0.5.0 から、`.app` には別に署名した `noriba-cli` も入る (先に CLI に署名し、`--deep` は使わない)。CLI が Hardened Runtime の下で動くことを確かめてからインストールする (`xtask/src/bundle/sign.rs`、`mod.rs`)。

## References

- macOS 全体設計: [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §3.3 (2026-09-29 / 2026-10-06 追記)、§5.3、§6
- `.app` 化: [`2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md) §0 / §1.4 / §7
- PoC: [`2026-09-25-noriba-v0.5.0-mac.0-poc-design.md`](../superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md) §2 A4、[spike-07](../superpowers/spikes/mac-poc-notes/spike-07-app-bundle.md)
- キーチェーンへの影響: [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md) §2 / §5.9、[`2026-12-04-keychain-prompt-spike.md`](../superpowers/spikes/2026-12-04-keychain-prompt-spike.md)
- `noriba-cli` の同梱: [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)
