# Threat model

This page says what an attacker can and cannot do against noriba, mainly against terminal messaging and the remote terminal view. It describes the design of v1.0.0. It is an explanation, not a guarantee; the reasons behind each point are in the linked ADRs. To report a vulnerability, see [`SECURITY.md`](../../SECURITY.md).

## What is protected

- **Input to your terminals.** A delivered message enters the receiving terminal as a paste, the same as keyboard input ([ADR 0023](../adr/0023-messages-arrive-as-keyboard-input.md)). Whoever can send a message to a terminal can type commands into it.
- **The screens of your terminals**, which the remote terminal view shows on other PCs ([ADR 0003](../adr/0003-gui-shows-remote-terminals.md)), and their sidebar lists ([ADR 0052](../adr/0052-mirror-sidebar-lists-view-only.md)).
- **The project passcode**, the only secret of messaging.

## Trust boundary

- Messaging exists only for a project that has a passcode, and only for terminals that joined it (`noriba-cli msg join`). A project without a passcode opens no network listener.
- **PCs that hold the same project name and passcode trust each other completely.** There are no per-PC keys and no per-terminal permissions ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md), [ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md)).
- **Processes of the same OS user are inside the boundary.** `noriba-cli` drives the app over a local IPC endpoint that any process of that user can use ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md)).

## Someone on the same network who does not know the passcode

The messaging port listens on all IPv4 interfaces, so this also covers another user of the same PC who connects over the network.

| | |
| :--- | :--- |
| **Can** | See that noriba runs on a PC and on which port, and read the PC's host name and each joined terminal's ID, role and description (`--desc`): these are in the mDNS record in clear. Do not put anything secret in a role or a description. |
| | Confirm a guess of a project name, and follow a laptop from network to network: the mDNS record carries a hash of the project name (the name only, never the passcode). |
| | See instance ids and ticket ids, which travel in clear. |
| | Guess the passcode online: 5 guesses at once, then one more every 10 minutes (about 150 a day), per project, per direction and per PC. Repeated failed guesses raise an OS notification (at most one per 30 minutes per project, and only when OS notifications are on); a slow guesser, about two guesses per 30 minutes, raises none. |
| | Delay the first connection of a PC that holds no ticket yet, by keeping that guess budget empty. PCs that already connected keep working until one of them restarts noriba or they stay unconnected for 24 hours. |
| **Cannot** | Test passcode guesses offline against a recorded handshake or against mDNS records. |
| | Read, change, replay or reflect messages and screen contents. |
| | Add a terminal to `msg list` or take over a destination: the list is built only from authenticated connections ([ADR 0039](../adr/0039-authenticated-peer-directory-and-in-process-delivery.md)). |
| | Pass authentication by copying bytes between a victim and a real peer without being on the network path: both sides bind the TCP endpoints they see into the handshake. |

The handshake is CPace (a balanced PAKE) with explicit key confirmation, and frames use ChaCha20-Poly1305 with per-direction keys. The passcode must be 10 characters or more, must not be a listed common password and must not contain the project name when that name is 4 characters or more ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md)). The implementation of CPace is noriba's own and has not had an external audit.

## Someone who knows the passcode

Trusted completely, by design. Such a person can:

- send text to any joined terminal of the project. For a message, whether Enter is pressed is decided by the receiving terminal (`--auto-enter`), never by the sender ([ADR 0023](../adr/0023-messages-arrive-as-keyboard-input.md));
- read the screen of every joined terminal, except one joined with `--no-screen` (its name, role and status are still listed) ([ADR 0003](../adr/0003-gui-shows-remote-terminals.md));
- read the sidebar list title and row text of every terminal that shares its screen (since v1.2.0), also text that never appeared on the screen. Text written in a row (a path, a URL, an issue title) is therefore visible. What a row opens and what its button types are not sent as such. `--no-screen` keeps the list on this PC ([ADR 0052](../adr/0052-mirror-sidebar-lists-view-only.md));
- type a one-line reply, which is always followed by Enter, and the keys Enter, arrows, Esc, Tab, Ctrl+C, Backspace, Delete, Home, End and the page / scroll keys, into any joined terminal that shares its screen. `--auto-enter` does not limit this; `--no-screen` does ([ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md));
- resize a joined terminal that shares its screen (since v1.2.0) to fit the viewing PC, within the host layout and a 40×10 floor. The publisher requires the terminal to be joined, sharing, alive and in that subscriber's `Wants`; resizes are capped at once per 200 ms per terminal; old-epoch fits are rejected; stopping sharing or leaving restores the size at once, and a dropped connection restores it after a 10 s grace ([ADR 0053](../adr/0053-last-operating-pc-sizes-a-terminal.md)).

**Give the passcode only to people and machines you would give a shell on that PC.** A terminal that never joined is not listed, shown or reachable.

## Another process of the same OS user

Not defended. Such a process can use the local IPC: open a terminal with any command, close terminals, send messages as any local terminal, and read the screens of local terminals ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md), [ADR 0041](../adr/0041-terminal-peek-reads-local-screens-over-ipc.md)). The limits of `terminal peek` (the caller's project, no `--no-screen` terminal) are a courtesy, not a defence. Two things have no IPC entry: replies to a remote terminal, which can be sent only from the app's window ([ADR 0004](../adr/0004-gui-sends-replies-to-remote-terminals.md)), and reading or changing a passcode or a project name.

## Another OS user of the same PC

- **Cannot** use the local IPC: the Windows named pipe allows only the user's SID and SYSTEM and rejects remote clients; the macOS socket is mode 0600 in the user's temp folder ([ADR 0017](../adr/0017-noriba-cli-drives-gui-over-local-ipc.md)).
- **Cannot** read the passcode through noriba: it is kept in Windows Credential Manager or the macOS login keychain, not in a configuration file ([ADR 0026](../adr/0026-passcode-in-os-credential-store.md)). One exception: a passcode whose move to the OS store failed stays in `workspace.toml` in plain text until the move succeeds, and an OS notification says so.
- Over the network, this user is the attacker of the table above. An administrator or root is not defended against.

## A PC found by name (VPN, Tailscale)

A PC that mDNS cannot find can be written by name in Settings > Network ([ADR 0040](../adr/0040-named-peers-lookup-port-and-tunnel-scope.md)).

- The UDP lookup port answers only addresses resolved from the names you wrote, and only says where to connect. Authentication is the same handshake as on the LAN.
- With no names written, the lookup port is not opened. The port belongs to the PC, not to a project: once a name is written it is open even when no project has a passcode.
- An address in 100.64.0.0/10 is used only through a tunnel interface whose own address is in that range.
- **Known limit:** a cellular adapter that itself holds such an address cannot be told from the tunnel. The handshake and the guess budget still apply.

## Other parts

- **Links in a terminal**: nothing is executed. Everything that leaves noriba (the OS browser, a folder, an OS app) asks first, and other files open only from an allowlist of view-only types ([ADR 0019](../adr/0019-links-deny-by-default.md)). A web link opens in noriba's own browser; that asks first only when the link's shown text and its destination differ, when the host is a punycode (`xn--`) name, or for a link in a PDF.
- **In-app browser**: a page has no channel to noriba, cannot start an OS app, and gets every permission request refused; downloads go only to the Downloads folder with the OS's download mark kept ([ADR 0018](../adr/0018-in-app-browser-separate-subsystem.md)). It is the OS WebView (WebView2, WKWebView), so its own security follows the OS component.
- **Crash reports**: written to local files only; nothing is sent anywhere. The JSON report includes terminal output and the action history only when you turn that on. A panic message built at run time is not written to the report, the log or the error dialog; only a fixed text is ([ADR 0050](../adr/0050-panic-hook-records-only-static-messages.md)). The location of a panic is the source path at build time, so in a build you made yourself it can hold the name of your home folder. On Windows a minidump (`.dmp`) is written beside it; it holds thread stacks and global data, which can contain pieces of what was in memory, so look at it before you attach it to an issue ([ADR 0014](../adr/0014-local-in-process-crash-diagnostics.md)).

## Not defended, and known limits

- Malware running as your OS user, an administrator, or anyone who can read the process memory (it holds the passcode and the key derived from it).
- Handshakes recorded from versions before v0.14.0: their protocol allowed offline guessing, and nothing done now changes what was already sent. Change the passcode if that matters to you.
- The passcode itself, while it is typed, leaves copies in memory that are not all wiped ([ADR 0038](../adr/0038-cpace-handshake-tickets-and-guess-budgets.md)).
- Products that end a TCP connection and open a new one (traffic-inspecting security software, transparent proxies, some VPN routers): messaging fails to connect through them rather than connecting unsafely.
- Reaching a PC across the internet (NAT traversal, relays) is not implemented.
- noriba publishes no signed binaries. A package you build with `cargo xtask bundle` is ad-hoc signed on macOS and signed with a self-signed certificate on Windows, unless you give your own identity ([ADR 0015](../adr/0015-macos-distribution-adhoc-signed-bundle.md), [ADR 0044](../adr/0044-windows-msix-distribution.md)).
- The firewall rule of the Windows MSIX package allows inbound TCP and UDP to `noriba.exe` on every network profile; the protection is the handshake, not the firewall ([ADR 0044](../adr/0044-windows-msix-distribution.md)).
