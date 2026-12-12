# ADR 0022: Messaging is protected by a master key derived from the passcode with Argon2id (mutual HMAC challenge, HKDF session key, ChaCha20-Poly1305, no passcode given to the CLI)

**Status:** Accepted (partly narrowed by [ADR 0026](0026-passcode-in-os-credential-store.md); the handshake and the TXT value were replaced by [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md) and [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md))
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (draft of the v0.5.4 design spec, spike), Claude Code (v0.5.4 Gate 2 review)
**Supersedes:** In the discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §5.2 / §5.5, `project_hash` = key = `HMAC-SHA256(ProjectName, Passcode)` (only the key derivation part; replaced in v0.5.4 Gate 2 C1) (in part)

## Context

Messaging runs P2P over the LAN ([ADR 0021](0021-messaging-p2p-inside-gui.md)). It had to be protected from port scans, impersonation and eavesdropping by third parties on the same LAN, and terminals of different projects must not mix (discussion memo §3.2 R1 / R2, §5.5). Delivered text enters the receiving terminal as keyboard input, so anyone who gets past authentication can type arbitrary commands.

On the other hand, we did not want a central server or certificate distribution. The only shared thing should be "the same project name and the same passcode" (v0.5.4 design spec §1.2 item 1).

## Decision

**Only the project passcode is secret. A key derived from it is used for mutual authentication and encryption. The passcode never appears on the network or in `noriba-cli` arguments** (discussion memo §5.5, v0.5.4 design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §3.2 / §3.3).

- **Master key (§3.2 item 1, revised 2026-10-12)**: `MasterKey = Argon2id(passcode, salt = "noriba-master-key/v1/" || ProjectName, m = 64 MiB, t = 3, p = 1)`. It can only be created with `MasterKey::derive(project_name, passcode)`, so the type prevents swapped arguments. `Debug` is redacted, and the key is zeroized on drop.
- **Broadcast value (§3.2 item 1)**: the mDNS TXT `project` is `hex(HMAC-SHA256(MasterKey, "noriba-project-hash/v1"))`, derived one-way from the master key.
- **Mutual authentication (§3.2 item 2)**: server and client each send 32 random bytes and verify `HMAC(MasterKey, nonce || "CLIENT" / "SERVER")` against each other in constant time. On mismatch the connection is dropped at once.
- **Session key and encryption (§3.2 item 3, §3.3)**: a 32-byte key is derived with HKDF-SHA256 from `(MasterKey, ServerNonce, ClientNonce)`, and every frame is encrypted with ChaCha20-Poly1305.
- **Not given to the CLI (discussion memo §5.5 item 6)**: the passcode is a project attribute, entered in the GUI's project dialog and held by the GUI. `noriba-cli` does not accept a passcode.

## Alternatives considered

- **Public keys / certificates**: we chose a form that needs only hash computations and 1.5 round trips, with no public-key math and no certificate validation (discussion memo §5.5 item 2, "ultra-light, low latency").
- **Using the same HMAC value as both the hash and the key** (the original form in discussion memo §5.5, `HMAC-SHA256(ProjectName, Passcode)`; the implementation was an HMAC keyed by the passcode, v0.5.4 §3.2): in the Gate 2 review, the reviewer's PoC showed that the broadcast TXT value was the master key itself, so a key obtained just by hex-decoding the TXT could pass the handshake and deliver text (C1, `docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md`).
- **A single HMAC with no stretching as key derivation**: the broadcast hash becomes a lead for offline brute force, and short passcodes are broken at GPU speed (residual risk in the same review, C1). The review recommended Argon2id or PBKDF2. The reason for choosing Argon2id over PBKDF2 was not recorded.
- **A `--passcode` argument**: it stays in plain text in process lists, shell history and agent logs (CWE-214, discussion memo §5.5 item 6).
- **Plain text after authentication**: we encrypt to prevent eavesdropping on the same LAN (leaks of source code or instructions) (discussion memo §5.5 item 3).

## Consequences

- **Good**: the only settings are the project name and the passcode, and not one byte of the passcode goes on the network. Each connection uses fresh random values, so replaying past traffic does not work.
- **Remaining risk (§3.2 item 1)**: the broadcast hash and an eavesdropped `(ServerNonce, ClientProof)` can be used for offline brute force of the passcode. Argon2id makes each attempt expensive, but short passcodes are still at risk. We only recommend a random passcode of 8 or more characters; no minimum length is enforced (deferred to roadmap §5.3). Derivation runs once when the host is created and takes about 100 ms in a release build.
- **Deferred** (`docs/history.md` v0.5.4): channel binding, and zeroizing the passcode string (still a non-goal in #332).
- **TXT is not authenticated**: anyone can claim any `id` / `role` / `host` / `desc`, so control characters are removed and lengths are cut before use. A role-addressed send puts the requested role in the payload, and the receiver checks it against the role it joined with (Gate 2 re-review). The sender header is also treated as the sender's own claim (v0.5.7).
- **Built on the same key**: the v0.5.15 mirror connection uses the same handshake with different labels (`MIRROR-CLIENT` / `MIRROR-SERVER`), derives per-direction keys from the session key with HKDF, and uses counter nonces ([ADR 0003](0003-gui-shows-remote-terminals.md)).
- **Where the passcode is stored changed later**: v0.5.4 saved it in plain text in `workspace.toml` (§5.1). #332 (v0.13.0) moved it to the OS credential store ([ADR 0026](0026-passcode-in-os-credential-store.md)). Key derivation and the protocol did not change.
- **Rules**: `.agents/rules/invariants.md` §13 Master Key & Passcode Security, Mirror Protocol & Transport, Passcode Store.

## Later changes (added 2026-12-11, Issue #357)

- **The handshake is CPace now** ([ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md)). The mutual HMAC challenge and the HKDF session key from `MasterKey` and two nonces are gone. CPace with the passcode (ristretto255, key confirmation, endpoint binding) runs on every connection, and message frames use per-direction keys with counter nonces, like the mirror. Argon2id, the master key, ChaCha20-Poly1305 and "no passcode to the CLI" are unchanged.
- **The "Broadcast value" is gone** ([ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md)). TXT `project` is a hash of the project name only, so a recorded mDNS value is no offline oracle for the passcode.
- **The passcode has a policy** (10+ characters after NFC and trimming, not a common password, not the project name; a generate button), and wrong guesses are counted per project, with tickets for peers that already proved the passcode ([ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md)).

## References

- Discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§3.2, §5.2, §5.5)
- Design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2, §3.1-§3.3, §5.1)
- Gate 2 review record `docs/superpowers/reviews/2026-10-12-noriba-v0.5.4-terminal-messaging-review.md` (C1)
- Spike [`2026-10-11-terminal-messaging-spike-findings.md`](../superpowers/spikes/2026-10-11-terminal-messaging-spike-findings.md)
- Design spec [`2026-12-04-noriba-passcode-credential-store-design.md`](../superpowers/specs/2026-12-04-noriba-passcode-credential-store-design.md)
- `docs/history.md` v0.5.4, v0.5.15, v0.13.0
