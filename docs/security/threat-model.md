# Threat model

This page says what an attacker can and cannot do against noriba, mainly against terminal messaging and the remote terminal view. It describes the design as of v0.14.0. It is an explanation, not a guarantee; the reasons behind each point are in the linked ADRs. To report a vulnerability, see [`SECURITY.md`](../../SECURITY.md).

## What is protected

- **Input to your terminals.** A delivered message enters the receiving terminal as a paste, the same as keyboard input ([ADR 0023](../adr/0023-messages-arrive-as-keyboard-input.md)). Whoever can send a message to a terminal can type commands into it.
- **The screens of your terminals**, which the remote terminal view shows on other PCs ([ADR 0003](../adr/0003-gui-shows-remote-terminals.md)).
- **The project passcode**, the only secret of messaging.

## Trust boundary

- Messaging exists only for a project that has a passcode, and only for terminals that joined it (`noriba-cli msg join`). A project without a passcode opens no network listener.
- **PCs that hold the same project name and passcode trust each other completely.** There are no per-PC keys and no per-terminal permissions ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md), [ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md)).
- **Processes of the same OS user are inside the boundary.** `noriba-cli` drives the app over a local IPC endpoint that any process of that user can use ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md)).

## Someone on the same network who does not know the passcode

The messaging port listens on all IPv4 interfaces, so this also covers another user of the same PC who connects over the network.

| | |
| :--- | :--- |
| **Can** | See that noriba runs on a PC and on which port (mDNS). |
| | Confirm a guess of a project name, and follow a laptop from network to network: the mDNS record carries a hash of the project name (the name only, never the passcode). |
| | See instance ids and ticket ids, which travel in clear. |
| | Guess the passcode online: 5 guesses at once, then one more every 10 minutes (about 150 a day), per project and per direction. Failed guesses raise an OS notification. |
| | Delay the first connection of a PC that holds no ticket yet, by keeping that guess budget empty. PCs that already connected keep working. |
| **Cannot** | Test passcode guesses offline against a recorded handshake or against mDNS records. |
| | Read, change, replay or reflect messages and screen contents. |
| | Add a terminal to `msg list` or take over a destination: the list is built only from authenticated connections ([ADR 0039](../adr/0039-authenticated-peer-directory-and-in-process-delivery.md)). |
| | Pass authentication by copying bytes between a victim and a real peer without being on the network path: both sides bind the TCP endpoints they see into the handshake. |

The handshake is CPace (a balanced PAKE) with explicit key confirmation, and frames use ChaCha20-Poly1305 with per-direction keys. The passcode must be 10 characters or more, must not be a listed common password and must not contain the project name ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md)). The implementation of CPace is noriba's own and has not had an external audit.

## Someone who knows the passcode

Trusted completely, by design. Such a person can:

- send text to any joined terminal of the project. Whether Enter is pressed is decided by the receiving terminal (`--auto-enter`), never by the sender ([ADR 0023](../adr/0023-messages-arrive-as-keyboard-input.md));
- read the screen of every joined terminal, except one joined with `--no-screen` ([ADR 0003](../adr/0003-gui-shows-remote-terminals.md));
- type replies and a small set of keys into a terminal they are watching ([ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md)).

**Give the passcode only to people and machines you would give a shell on that PC.** A terminal that never joined is not listed, shown or reachable.

## Another process of the same OS user

Not defended. Such a process can use the local IPC: open and close terminals, send messages as any terminal, and read the screen of any local terminal ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md), [ADR 0041](../adr/0041-terminal-peek-reads-local-screens-over-ipc.md)). The project limit of `terminal peek` is a courtesy, not a defence. Replies to a remote terminal are the one thing with no IPC entry: they can be sent only from the app's window ([ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md)).

## Another OS user of the same PC

- **Cannot** use the local IPC: the Windows named pipe allows only the user's SID and SYSTEM and rejects remote clients; the macOS socket is mode 0600 in the user's temp folder ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md)).
- **Cannot** read the passcode through noriba: it is kept in Windows Credential Manager or the macOS login keychain, not in a configuration file ([ADR 0026](../adr/0026-passcode-in-os-credential-store.md)). One exception: a passcode whose move to the OS store failed stays in `workspace.toml` in plain text until the move succeeds, and the user is told.
- Over the network, this user is the attacker of the table above. An administrator or root is not defended against.

## A PC found by name (VPN, Tailscale)

A PC that mDNS cannot find can be written by name in Settings > Network ([ADR 0040](../adr/0040-named-peers-lookup-port-and-tunnel-scope.md)).

- The UDP lookup port answers only addresses resolved from the names you wrote, and only says where to connect. Authentication is the same handshake as on the LAN.
- With no names written, the lookup port is not opened.
- An address in 100.64.0.0/10 is used only through a tunnel interface whose own address is in that range.
- **Known limit:** a cellular adapter that itself holds such an address cannot be told from the tunnel. The handshake and the guess budget still apply.

## Other parts

- **Links in a terminal**: nothing is executed; everything that leaves the viewer asks first; other files open only from an allowlist of view-only types ([ADR 0019](../adr/0019-links-deny-by-default.md)).
- **In-app browser**: a page has no channel to noriba, cannot start an OS app, and gets every permission request refused; downloads go only to the Downloads folder with the OS's download mark kept ([ADR 0018](../adr/0018-in-app-browser-separate-subsystem.md)). It is the OS WebView (WebView2, WKWebView), so its own security follows the OS component.
- **Crash reports**: written to local files only; nothing is sent anywhere, and terminal output is included only when you turn that on ([ADR 0014](../adr/0014-local-in-process-crash-diagnostics.md)).

## Not defended, and known limits

- Malware running as your OS user, an administrator, or anyone who can read the process memory (it holds the key derived from the passcode).
- Handshakes recorded from versions before v0.14.0: their protocol allowed offline guessing, and nothing done now changes what was already sent. Change the passcode if that matters to you.
- The passcode itself, while it is typed, leaves copies in memory that are not all wiped ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md)).
- Products that end a TCP connection and open a new one (traffic-inspecting security software, transparent proxies, some VPN routers): messaging fails to connect through them rather than connecting unsafely.
- Reaching a PC across the internet (NAT traversal, relays) is not implemented.
- Builds are not signed by a public authority: the macOS app is ad-hoc signed and the Windows MSIX uses a self-signed certificate ([ADR 0015](../adr/0015-macos-distribution-adhoc-signed-bundle.md), [ADR 0044](../adr/0044-windows-msix-distribution.md)). Build from source, or check where a binary came from.
- The MSIX firewall rule allows inbound TCP and UDP to `noriba.exe` on every network profile; the protection is the handshake, not the firewall ([ADR 0044](../adr/0044-windows-msix-distribution.md)).
