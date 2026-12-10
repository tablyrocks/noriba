# ADR 0037: Messaging authenticates with our own CPace plus key confirmation, tickets take known peers out of the guess budget, and the passcode has a policy

**Status:** Accepted
**Date:** 2026-12-09
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, security reviews, implementation), Antigravity and Codex (ten rounds of security review of the design spec)
**Supersedes:** The mutual HMAC challenge and the HKDF session key of [ADR 0022](0022-messaging-security-model.md) (in part: the Argon2id master key, ChaCha20-Poly1305 and "no passcode given to the CLI" stay); the "grow only by adding" rule of [ADR 0025](0025-protocols-grow-additively.md) for the mirror Hello (in part: one exception, `listen_port`)

## Context

Issue #357 wants messaging to reach peers across the internet through a relay. The spike of 2026-12-09 found that the relay is feasible, and also that the cryptography under it is not fit for an untrusted network (design spec §1):

- The `ServerNonce` / `ClientProof = HMAC(MasterKey, nonce || label)` pair travels in clear, so a recorded handshake is an offline oracle for the passcode (the spike found a 6-candidate passcode in 552 ms).
- The TXT `project` value was derived from `MasterKey`, so anyone on the LAN could collect the same oracle from mDNS.
- A fake server collects client proofs without proving anything.
- The session key came from `MasterKey` and two nonces only (no forward secrecy), and message frames accepted replays and reflections.

The relay waits until these are fixed (decision of 2026-12-09). Item 2 of the Issue (per-device key pairs, a Noise handshake) was one way to fix them.

## Decision

**Replace the handshake of messages and of the mirror with CPace (draft-irtf-cfrg-cpace-21, ristretto255 + SHA-512, initiator-responder mode) and explicit key confirmation, keep the passcode as the only secret, and give peers that already proved the passcode a way around the guess budget.**

- **Our own CPace** (`noriba-messaging/src/cpace.rs`, about 250 lines on `curve25519-dalek`), checked against the draft's appendix B.3 vectors, the invalid-point vectors and a differential test against `pakery-cpace`. `pakery-cpace` is a dev-dependency only. Two differences from the draft are deliberate: the scalar is a 64-byte `OsRng` string reduced mod the group order (bias about 2^-259, so the draft's §8.3 sampling is not needed), and the `sid` is a random 16 bytes chosen by the initiator, so the draft's "sid is unique" assumption for composition rests on randomness.
- **Key schedule**: the confirmation tags, the two per-direction frame keys and the ticket id / secret come from the ISK under separate labels. The transcript carries the bytes as received, both endpoint addresses (see below) and any ticket exchange. Message frames use the mirror's per-direction key + counter nonce, so a replay or reflection fails to decrypt.
- **Endpoint binding**: each side writes the TCP endpoints it sees (the initiator's source, the responder's listening address) into the transcript. A relay that copies bytes between a victim and the real peer cannot make both views equal without being on the path, so it cannot pass CPace. Before dialling, the route is checked (the source address must belong to the interface whose subnet holds the destination); a failed check ends in `Io` with no guess counted.
- **Tickets in the style of TLS PSK resumption.** After a successful CPace on a mirror connection, both sides derive a ticket (id, secret, counter window of 64). A later connection offers it in msg1 with a proof bound to the sid and the counter; the responder either accepts, or refuses with a type byte (0x03) before writing Yb or Tb. A connection that proves a ticket does not use the guess budget. A refusal leaves no mark; up to 4 tickets are tried newest first, then one bare try. Tickets live in memory only for 24 hours after the mirror connection ends, never on disk. Authentication is still a full CPace every time; the ticket only decides which budget a connection spends.
- **Guess budgets.** A bare connection (one that cannot prove a ticket) spends one counted guess, per project, per side (send and receive), with the settlement table of spec 5.7: a burst of 5, then 144 a day, so about 150 guesses a day per project and side. A failed bare try stops that address (`BadTag` stops it for an hour, retried hourly and quiet on retry). The per-address backoff of a failed ticketed connection is kept by `MirrorWatcher` only: `msg send` does not wait it out, and so spends no budget doing so (a script that loops `msg send` against a tampered address dials it again at once; notices stay at one per 30 minutes). Admission is by a constant-time table lookup in the accept loop, and threads are created only for admitted connections. A handshake slot stays taken through the one message frame (as main's in-flight slot did), so an authenticated peer that withholds its frame cannot pile up unbounded threads. The state belongs to the project for the life of the app, so rebuilding a host does not reset it, and a credential epoch (name + normalized passcode) discards old connections and queued messages when it changes.
- **Passcode policy** (`noriba-config/src/passcode_policy.rs`): 10 characters or more after trimming and NFC, not a listed common password (10,000 words of 10+ characters taken from SecLists Common-Credentials, MIT), not containing the project name when that is 4+ characters. The project dialog gets a button that generates 20 random characters in groups of 5. A stored passcode that fails the policy stays in the OS store, gets no host and is told to the user once per run. Names and passcodes are normalized with `unicode-normalization` so macOS and Windows derive the same key and tag.
- **Dependencies**: `curve25519-dalek 4.1`, `unicode-normalization 0.1`, `if-addrs 0.15` and `socket2 0.6` in `noriba-messaging`; `zeroize` where secrets live. `if-addrs` and `socket2` already reached `noriba-messaging` through `mdns-sd` (the lock file shows them). `if-addrs` pulls `windows-sys`, not `windows-rs`, so the pure-Rust crate rule (no `windows-rs` / `objc2` in `noriba-messaging`) holds.
- **Exception to [ADR 0025](0025-protocols-grow-additively.md)**: the mirror `Hello` gains `listen_port`. `MirrorFrame` is postcard, so a field cannot be added with `#[serde(default)]`. The wire magic becomes `NRB2` and old versions do not talk to the new one at all (both directions fail before anything is counted).

## Alternatives considered

- **Per-device pairing with key pairs (Issue #357 item 2, a Noise handshake)**: not adopted. Plan B keeps the passcode as the only thing a person has to copy between PCs, and the CPace-with-passcode handshake runs on every connection. Pairing can be added later on top of it (a paired key as one more way to prove a known peer); the ticket mechanism already has the shape for it (spec §2, non-goals).
- **`pakery-cpace` in production** (spec §3.1 A): not adopted. One maintainer, and it brings about 20 RustCrypto crates of a newer generation. Used for differential tests only.
- **`pake-cpace`** (spec §3.1 C): not adopted. An older draft, no vectors, no key confirmation.
- **Take a recently authenticated IP out of the budget** (spec §3.5, third version): rejected by three reviewers together. An IP is not a secret; DHCP and NAT hand the same address to someone else, and a stranger in a cafe can hold the address of a home PC.
- **One host-wide budget plus a back-off per `SocketAddr`** (spec §3.5, second version): rejected. Someone without the passcode, or a passcode change itself, locks the user's own PCs out.
- **No exception at all** (spec §3.5): rejected. A flood of failed attempts would make the user's own, still running PCs wait.
- **A loopback exception for the same PC** (spec §3.6): rejected. Another process on the PC (another user, WSL2 in mirrored mode) would guess without limit. Same-process delivery avoids the network instead (ADR 0038).
- **Only an 8-character minimum** (spec §3.4): rejected. Human-chosen 8-character passcodes fall to a dictionary of 10^4 to 10^6 words, and the number of guesses grows with the number of PCs.

## Consequences

- Every PC must run the new version; NRB2 does not talk to older versions. Recorded material that older versions put on the LAN is not countered (a non-goal: the users are three people).
- **Legacy nonce note** (plan refinement 10): the spec allowed an old server's random 32-byte nonce to start with `NRB2 0x03` with probability 2^-40, which would be read as a refusal. An old server writes a fresh nonce for each connection, so the bare try ends in `Protocol` (`Io` only in the 2^-32 case `NRB2 0x01`). It never gives `BadTag`, counts nothing, notifies nothing and stops nothing; a test pins it.
- **Accepted risk next to spec §4 item 12**: the NFC step (`unicode-normalization`, a `String` per call) and the trimmed copy leave intermediate buffers that are not wiped. The final passcode, the `MasterKey` and every secret of the handshake are held in `Zeroizing`; the SHA-512 / HKDF / HMAC internal state cannot be wiped through the crates' APIs either. Both are accepted knowingly.
- **Later notes from the implementation (Task 28f)**: (1) A directory record that names this PC (the TXT host is ours, or an address of any family is one of our interface addresses) is dialled at `127.0.0.1:port`, as before this work, so a second noriba process on the same PC (another port) is reached; loopback addresses are not folded into the record, and our own listening port is never dialled. (2) `PeerTable` keeps an admitted IPv4 address when a record already holds four addresses by replacing a stored IPv6 one (after the per-IP cap of 16 records); a dual-stack peer with four or more IPv6 addresses was otherwise undialable. The two-PC case of (2) has no integration test and is covered by a QA note.
- **Out of scope here** (left to the relay spec): NAT and port forwarding; products that terminate TCP and reconnect (traffic-inspecting security software, transparent proxies), which fail the endpoint binding; VPN prefixes equal to or more specific than the LAN prefix, which route traffic out of the LAN. A ticket secret stolen with the process memory gives a slot until it expires, but the same memory holds the `MasterKey`.
- **Remaining risks** (spec §4 item 13): a PC with no ticket waits for its first connection while someone without the passcode keeps the budget empty (the failed attempts raise OS notifications, `msg list` shows the unauthenticated candidates); TXT `project` lets an observer confirm a guessed project name and follow a laptop across networks; instance ids and ticket ids travel in clear.

## References

- Issue #357, PR #369
- Design spec [`2026-12-09-noriba-issue357-cpace-handshake-design.md`](../superpowers/specs/2026-12-09-noriba-issue357-cpace-handshake-design.md) (§1, §2, §3.1, §3.4, §3.5, §4, §5.1-§5.3, §5.7, §5.8, §7)
- Plan [`2026-12-09-noriba-issue357-cpace-handshake.md`](../superpowers/plans/2026-12-09-noriba-issue357-cpace-handshake.md) (refinements, "As built" notes)
- Spike [`2026-12-09-relay-cpace-spike.md`](../superpowers/spikes/2026-12-09-relay-cpace-spike.md)
- [ADR 0022](0022-messaging-security-model.md), [ADR 0025](0025-protocols-grow-additively.md), [ADR 0038](0038-authenticated-peer-directory-and-in-process-delivery.md)
