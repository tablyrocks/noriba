# noriba

English | [日本語](README.ja.md)

A terminal for Windows and macOS built around projects, sessions and AI coding agents.
Group your terminals into projects, see every session at a glance, know which agent is
waiting for you, read the Markdown, PDF and source files your agents write right next to the
terminal, and let terminals message, watch and answer each other across the LAN.

![noriba on Windows: Claude Code agents implement a feature together; the sidebar shows the task progress, the previews show the worker and the reviewer, and the plan is open in the viewer](docs/assets/readme-screenshot.png)

Built with Rust — `windows-rs` / Direct2D / DirectComposition / WebView2 on Windows,
`objc2` / AppKit / Metal / CoreText / WKWebView on macOS.

## Status

Currently at **v0.14.0**: terminal messaging now proves the passcode with a CPace handshake, so a recorded connection gives an attacker nothing to guess from offline; a passcode needs 10 or more characters and Edit Project can generate one, and every PC has to move to v0.14.0 together because it does not talk to older versions (#357); Settings ▸ Network lets you name your other PCs (a Tailscale MagicDNS name or a 100.x address) so messaging and the remote terminal view reach them outside the LAN (#375); `noriba-cli terminal peek` prints what another terminal of the project shows (#383); `noriba-cli sdd` helpers run subagent-driven development and `noriba-cli demo sdd` rehearses it (#382, #370); on Windows the shell picker greys out a shell this PC does not have, and a terminal that cannot start is reported in a small dialog (#359); the passcode field turns the input method off (#354); a project switch in progress is completed when the window loses the focus (#15, #352); and the macOS app declares its local network use (#373); previous v0.13.0: project passcodes for terminal messaging are kept in the OS credential store (Windows Credential Manager, the macOS login keychain) instead of in plain text in `workspace.toml`, and a passcode saved by an older noriba moves there at the next start (#332); on Windows AltGr+Shift+C / V no longer copy or paste (#11) and a held Alt+character is sent as many times as it repeats (#12); and a click on a part of the sidebar with no action of its own is no longer sent to a mouse-tracking app (#13); previous v0.12.0: `noriba-cli list set --display-only` shows a list in the sidebar whose rows open their file or web page but never type at the prompt, for progress and status lists (#318); a long message sent with `noriba-cli msg send` keeps its Enter in Codex terminals (#310); a message to a role reaches a live terminal of that role when an older one has gone away (#40); delivered messages lose hidden format characters (#42); clicking a link again while its confirmation fades asks again (#105); multi-part OSC 99 notifications keep every part (#38); the header's exit label goes away after 3 s also in an unfocused window (#160); and on Windows a crash inside the crash report no longer hangs (#23); previous v0.11.0: each terminal can show a list in the lower part of the sidebar, filled with `noriba-cli list set`; a click on a row opens its file or web page in the viewer, and the row's button types its target at the prompt (#298); `reset` / `tput reset` (RIS) now repairs a terminal left in mouse tracking, on the alternate screen or with a scroll region (#5); programs can read the noriba release version through XTVERSION (#7); the cursor stays on a wide character when the window is resized (#9); a message sent with `noriba-cli msg send` is submitted in Codex and Antigravity terminals too, and one sent right after `terminal open` is not lost (#288); and `msg send` gives up after 5 s on a stdin that sends nothing instead of waiting forever (#294); previous v0.10.0: a working agent's status dot now spins instead of bouncing, so it is easy to tell from an agent that is ready and idle; a wait still bounces (#272); and on Windows, a web page with no background of its own shows on white in the in-app browser, as in Chrome, Edge and Safari, instead of on the theme colour (#270); previous v0.9.1: on Windows, a web page in the in-app browser keeps the keyboard after you click it instead of handing your typing back to the terminal (#264); previous v0.9.0: a Christmas app theme (Light / Dark) with two matching terminal colour schemes (#254); escape strings such as Claude Code's Kitty graphics query at start-up are no longer printed as garbage (#4); and two agent skills: `noriba-guided-tour` walks you through code, documents, PDFs or web pages in the viewer one small stop at a time (#259), and the subagent-driven development skill now works in any project (#257); previous v0.8.0: reorder the projects in the sidebar rail by dragging a tile (the rail scrolls near its edges) or with View ▸ Move Project Up / Move Project Down, and the new order is saved and followed by Previous / Next Project (#239); previous v0.7.1: a terminal joined on another PC no longer drops out of `msg list` and the remote terminal view after its Wi-Fi reconnects or it wakes from sleep (#237), and the remote terminal view keeps a peer whose host name changed instead of dropping it or showing it as disconnected (#249); previous v0.7.0: tooltips with the full project name on the sidebar rail tiles and the names of the icon-only buttons (#238), sideways scrolling in the viewer with a Windows touchpad (#230), an in-app web browser in the viewer pane for dev servers, documentation and Google Docs (#169), per-command `noriba-cli <group> <command> --help` (#221), OS notifications and inline header recovery instead of in-app toasts (#213), 27 terminal colour schemes with repaired contrast (#207), reflow fixes for coloured rows and redrawn Ink output (#79, #81), WSL cwd shown with `~` (#93), `noriba-cli terminal open --background` (#210), OS Light/Dark theme following (#50), CLI terminal lifecycle (`noriba-cli terminal open`/`close`, #178), remote scrollback and join persistence (#174, #65), Mermaid diagram rendering in Markdown and standalone `.mmd` files (#138), unified status marks with theme-tuned colors and bouncing motion (#158, #92), system tray (Windows) and menu bar (macOS) status item with interactive popup (#144), standalone image viewer (#47), remote wait kinds (#129), zero-config real-time AI agent status via OSC 7501 Program Status Protocol (#112), bundled ConPTY console host (#124), 24 GUI themes (including 1980s retro concepts), 27 terminal schemes, visual theme guides, and LAN terminal messaging. Windows and macOS (Apple Silicon) are both supported. The AI agent launch profiles of v0.5.22 were removed in v0.5.24 (#127): start an agent from a plain shell in the directory it should own.

noriba is a personal project being developed towards an open-source release. Release
notes for every version are in [`docs/history.md`](docs/history.md).

## Features

### Projects and terminals
- Group terminal sessions into **projects**; create, rename and delete projects, and run
  any number of shells in parallel.
- **Sidebar** (v0.5.16): a rail with one tile per project next to the active project's
  terminals. Below them, **ELSEWHERE** lists the other projects' terminals that need you
  (waiting, failed, exited, bell, disconnected), waits showing their age. The rail and
  the list scroll on their own, and a tile opens the terminal you last used in that project.
  Hovering a tile shows the project's full name, and the icon buttons show their names, in a
  tooltip.
- **Status marks** (v0.5.32): every surface shows a terminal's status as one colored dot —
  amber waiting, green done, red error or failed, blue agent working, grey plain process — in
  colors tuned per theme, and everything else (messaging, exited, bell, viewer, disconnected,
  remote OS) as a monochrome icon. A wait that wants you bounces, and a working agent spins
  (v0.10.0, #272) so it never looks like a ready one; nothing else moves. The tray / menu bar
  dot uses the same colors and priority as the project rail.
- **Tray and menu bar status** (v0.5.28, #144): an always-on notification-area icon on Windows
  and menu bar item on macOS show calm, agent working (blue dot), or needs-you (amber/red dot with
  count). Clicking it opens a `StatusPopup` widget listing Waiting, Error, Done, Agent working and
  Other sessions across all projects and remote peers; selecting any row activates that terminal from
  the outside.
- **PreviewCarousel** with live previews of the other terminals, kept in sync with the
  sidebar row and the main terminal.
- **Hide the previews**: `Ctrl+Shift+P` / `⌘P`, the double-arrow button in the main terminal's header
  or View ▸ Toggle Previews hide the carousel of the current project and give its 140 px to the
  terminal and the viewer. A change in that project's terminals shows it again.
- **Collapsible sidebar**: `Ctrl+Shift+B` / `⌘B`, the `«` / `»` buttons or
  View ▸ Toggle Sidebar fold it into the rail alone; expanding restores the previous width.
- **Reorder projects** (#239): drag a tile up or down the rail. The tile you drag is dimmed, a
  copy of it follows the pointer and a line marks where it will land. The rail scrolls when
  you hold the tile near its top or bottom edge. Esc cancels the drag, and so does switching
  to another window. View ▸ Move Project Up / Move Project Down move the active project one
  place. These menu items have no shortcut, because `Alt` / `Option` belongs to the shell.
  The new order is saved, and Previous / Next Project follow it.
- Terminal names follow the current directory (OSC 7) or the title set by the running
  program, whichever changed last.
- Workspace (projects, terminals, open viewer files, layout) and window geometry are
  restored on the next launch; only one main window runs per executable (a second launch
  brings the running one to the front).
- **CLI terminal lifecycle** (v0.5.36, #178): `noriba-cli terminal open` opens a new terminal
  tab in the current project window (optionally running a command, specifying shell/directory,
  or joining messaging with `--role`) and returns its unique ID; `noriba-cli terminal close <id>`
  terminates the session and removes the tab.
- **Terminal peek** (#383): `noriba-cli terminal peek <id> [--lines N]` prints what another terminal
  of the same project on this PC shows, as plain text, so an agent can tell a helper that stopped
  from one that is busy; a terminal joined with `--no-screen` is refused.
- **Sidebar list** (#298): `noriba-cli list set` puts a list of files and links for the current
  terminal in the lower part of the sidebar panel, from lines piped on stdin (`ls`, `grep -n`,
  `gh issue list ...`); clicking a row opens it in that terminal's viewer, and the row's button types
  it at the prompt. `noriba-cli list clear` removes it. With `--display-only` (#318) the list only
  shows, e.g. progress: no buttons, no target found in a line without a tab, and its scroll is kept when
  another display-only list replaces it; `<label><TAB><target>` rows still open.

### File viewer and web browser (v0.5.0, PDF since v0.5.8, source code since v0.5.13, images since v0.5.26, Mermaid since v0.5.34, web pages since v0.6.0)
- `noriba-cli view open <file>` shows a Markdown, PDF, image, Mermaid or source code file to the right of the
  terminal it was run from; `noriba-cli view close` closes it. It works from PowerShell, WSL
  (including the non-interactive shells agents use) and macOS login shells.
- GitHub Flavored Markdown with local images and highlighted code blocks, a
  **Preview | Raw** switch, and colours and font size that follow the terminal's theme.
- **Live reload**: when an agent saves the file, the page updates in place (scroll
  position kept) and the header shows ✨ Updated.
- **Copy as a quote**: selecting text copies it as `README.md:12-15 "quoted text"`
  (or plain text) — paste it into the agent's prompt with a right click.
- **PDF** (v0.5.8, pdf.js): fit-width pages with selectable text, `p.N / M` page indicator
  in the header, zoom with `Ctrl` / `⌘` + wheel or `+` / `-` / `0`, annotation icons with
  hover / click popups, and quotes such as `spec.pdf p.3 "quoted text"` (`p.3-4` across
  pages). A saved change reloads at the same page, and the page and zoom are restored on
  the next launch.
- **Source code** (v0.5.13): any other text file (`src/main.rs`, `Cargo.toml`, `.gitignore`, …)
  opens with line numbers and syntax highlighting; binary files are refused.
- **Images** (v0.5.26): PNG, JPEG, GIF, WebP and SVG open on their own, fitted to the viewer,
  with zoom (`Ctrl` / `⌘` + wheel, pinch or `+` / `-` / `0`) and drag to pan.
- **Mermaid diagrams** (v0.5.34): ```` ```mermaid ```` blocks in Markdown are drawn as diagrams
  that fit the page width (click one to see it at full size), and `.mmd` / `.mermaid` files
  open on their own with the same zoom and pan as an image. The diagrams follow the light /
  dark theme, a syntax error shows the message next to the source, and the bundled
  mermaid.js works offline.
- **Web pages** (v0.6.0): `noriba-cli view open https://...` shows a web page (Google Docs, a dev server,
  documentation) in the same pane, with back / forward / reload and an address that always shows the real
  domain. Links you `Ctrl`/`Cmd`+click in a terminal, and `http(s)` links in Markdown and PDF, open there
  (`Ctrl`/`Cmd`+`Shift`+click on a terminal link opens your own browser instead; **Settings > Web Browser >
  Open links in** flips that, and Markdown and PDF links follow that setting). A link
  whose text and destination differ asks first. The page cannot reach noriba, cannot start other apps and is
  refused every permission; logins are kept in noriba's own profile and can be wiped with **Clear browser data**.
  A pane with a file and a page has a 📄 / 🌐 switch.
- **Jumps and search** (v0.5.14): `noriba-cli view goto 120` / `goto p.3`, `view find <text>`
  (`--next` / `--prev`), `view outline` (headings or PDF bookmarks) and `view status` let an
  agent point you at a place; `view open` also takes `file:12` or a whole copied quote, and
  `#` links in Markdown jump to their heading.
- One viewer per terminal; opening a file from a background terminal never steals the
  screen and shows a document icon instead.
- `Ctrl+Shift+E` / `⌘E` moves focus between the terminal and the viewer.

### Terminal messaging (v0.5.4)
- Terminals of one project message each other — on the same machine or across machines
  on a LAN — with no server: `noriba-cli msg join --role <role>` makes a terminal
  reachable, `msg send --role <role> "text"` pastes the text into it. Agents can ask each
  other for work (for example a Windows terminal asking a Mac terminal to run a build).
- Discovery over mDNS, or over Tailscale (or another VPN that gives each PC a /32 address) by naming the other
  PCs in Settings > Network; each connection is authenticated with the project's passcode
  (Argon2id-derived key, CPace handshake with key confirmation, ChaCha20-Poly1305 frames). Projects without
  a passcode never join.
- A delivered message is pasted after a sender line
  (`[noriba msg from <role>@<host> <id>]`, v0.5.7) so the receiving agent knows whom to
  answer. The receiver decides whether Enter is pressed (`--auto-enter`).
- Joined terminals show a bolt icon (deliveries are executed) or a pause icon (pasted only) on the sidebar
  row, the preview card and the main header. See [Terminal messaging](#terminal-messaging).
- **Persistent joins** (v0.5.35, #65): joined terminals and their roles are saved in `workspace.toml`
  and automatically restored when noriba launches or restores a project.

### Remote terminals (v0.5.15, typing since v0.5.17)
- Terminals that another machine's noriba joined to the same project (same passcode) appear
  in the local sidebar, PreviewCarousel and main area next to your own, with the host's OS
  icon. Their screens follow live, and their waits raise the waiting dot and a local OS
  notification; a lost machine shows a disconnected icon and is removed within about 2.5 minutes.
- The `⌨ Type` button in a remote terminal's header opens a small floating panel: a
  one-line text field (sent with Enter) and the keys ↑ ↓ ← → Enter Esc Tab Ctrl+C, enough to
  answer an agent's prompt or choice list. Replies are sent only from the GUI, never through
  `noriba-cli`, and only to noriba v0.5.17 or later.
- **Remote scrollback** (v0.5.35, #174): inspect past output on a remote session using `PageUp` / `PageDown`
  (sends PTY escape sequences for TUI agents like Claude Code), `Shift+PageUp` / `Shift+PageDown` and mouse
  wheel (scrolls the publisher's history buffer directly for stdout agents like Antigravity CLI and standard shells).
  The `⌨ Type` popover includes a second row of navigation keys (`PgUp`, `PgDn`, `Scroll ▲`, `Scroll ▼`).
  Scrolling does not clear waiting marks.
- Looking is seeing (v0.5.31): activating a remote terminal acknowledges its wait on the other
  machine exactly as activating a local one does. A Done / Error ring clears on both machines,
  while a permission, question or sign-in wait stays until it is answered. Needs noriba v0.5.31
  or later on the other machine.
- Otherwise a remote terminal is read-only (except for the Type panel and remote scrollback). A terminal joined with `--no-screen` is listed
  with its state only: no screen, no notification text and no replies.

### AI agents and notifications
- **Program Status Protocol (OSC 7501)** (v0.5.21): zero-config real-time detection of AI agent execution state (Antigravity CLI `agy`, Claude Code `claude`, etc.). noriba auto-replies to capability probes, injects `AGY_CLI_OSC7501=on` by default (v0.5.35, #114), and tracks execution state with detailed reasons (permission prompt, question prompt, auth sign-in, turn complete, error) shown as status dots and header labels across the sidebar, preview cards and the main header, and in OS notifications.
- **Waiting for input** (v0.4.23): a terminal whose agent (Claude Code, Codex, Gemini CLI,
  …) is at a permission prompt or done with its turn gets a bouncing status dot and a tinted row,
  with the waiting time in the header. `Ctrl+Shift+J` / `⌘J` jumps to the next waiting
  terminal. Detected from window titles, OSC 9 / 777 / 99 notifications, BEL and OSC 133.
- **OS notifications** (v0.5.2): when a background terminal (or noriba itself, while it is
  in the background) starts waiting, an OS notification shows `<project> / <terminal>` and
  the agent's message. Click it to jump to that terminal; it disappears when the wait ends.
  See [OS notifications](#os-notifications).
- **Shell integration** (OSC 133 / OSC 7) for PowerShell, WSL bash / zsh and macOS
  zsh / bash login shells, without changing your dotfiles' startup order: running state,
  OS notifications for background commands, and cwd tracking.
- **Bell**: sound, visual flash, taskbar flash / Dock bounce and an unread bell icon on
  background terminals (`All` / `Audible` / `Visual` / `Off`).
- **Crash recovery**: a shell that dies keeps its output and gets an exited icon and
  **Reconnect** / **Close** buttons in its header.

### Input
- Japanese / CJK IME with inline composition (IMM32 on Windows: MS-IME, ATOK, Google
  Japanese Input; `NSTextInputClient` on macOS).
- App shortcuts use `Ctrl+Shift` on Windows and `Cmd` on macOS, so `Alt` / `Option` and
  bare `Ctrl` keys belong to the shell (readline `Alt+B` / `Alt+F`, `Ctrl+R`, …).
- **Mouse-only copy / paste**: selecting copies, right click pastes (both can be turned off).
  Mouse-tracking apps (vim `mouse=a`, tmux `mouse on`) get the right click; `Shift`+right
  click pastes locally.
- Drag and drop files from Explorer / Finder to paste their quoted paths (optional WSL
  path translation); Enter is never sent automatically.
- **Clickable paths and URLs** (v0.5.19): `Ctrl`+click (`Cmd`+click on macOS) a file path (with an optional `:line`) or
  a URL in the terminal output; files open in the viewer, a URL opens in noriba's browser, and anything else asks for confirmation first
  (the system browser, via Shift-click or `open_links_in = "system"`, always asks; so does a link whose text and
  destination differ or whose host is an `xn--` name).
  A link that cannot be opened shows the reason in red in the main terminal's header for a few seconds.
- Bracketed paste, selection that survives shell output, and VT scroll regions so full-screen
  apps (vim, less, htop, tmux) behave.
- **`reset` / `tput reset` repair a terminal** (#5): when an app dies and leaves mouse tracking, the alternate
  screen, line-drawing characters or a scroll region behind, the full reset (RIS, `ESC c`) returns the screen,
  colours and modes to their initial state and the cursor to the shape chosen in Settings. It also clears the
  scrollback, as in xterm.
- **Programs can tell which noriba they run in** (#7): the XTVERSION query (`ESC [ > 0 q`) is answered with
  `noriba` and the release version, for example `noriba 0.14.0`.

### Look and desktop integration
- GPU-accelerated rendering (Direct2D + DirectWrite + DirectComposition / Metal + CoreText),
  wide-character and emoji aware cursor, enclosed alphanumerics (①, ❶) kept in one cell.
- **Settings** (`Ctrl+,` / `⌘,`): tabbed modal (Terminal, Appearance, Notifications, Web Browser) covering
  font family and size, cursor style and blink, 29 terminal colour schemes, 26 app themes, bell, and clipboard.
  See [Appearance](#appearance).
- Native dialogs: every modal is its own window on Windows and a sheet on macOS.
- Native menu bar (Windows: File / Edit / View / Help; macOS: noriba / Shell / Edit / View /
  Window) with an About box showing the version and commit.
- Power-aware: rendering pauses while minimized or covered, and background ticks slow down
  on battery / Low Power Mode.
- Crash reports (JSON + minidump on Windows, panics and fatal signals on macOS), with
  privacy-first defaults; list them with `noriba --crash-reports`.

## Requirements

- **Windows 10 22H2 or Windows 11** (x64) with the
  [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (built into
  Windows 11) for the file viewer, or **macOS 14+ on Apple Silicon**.
- **Rust 1.98.1** — pinned by [`rust-toolchain.toml`](rust-toolchain.toml), so `rustup`
  installs it automatically (edition 2024, `resolver = "3"`).
- **Windows**: Visual Studio 2022 or Build Tools with the "Desktop development with C++"
  workload. The Windows SDK is needed only to build the MSIX package (`cargo xtask bundle`).
- **macOS**: Xcode Command Line Tools.

## Getting started

### Run from source

```powershell
cargo build -p noriba-gui                     # builds both `noriba` and `noriba-cli`
cargo run -p noriba-gui                       # launch (PowerShell on Windows, your login shell on macOS)
cargo run -p noriba-gui -- --shell wsl        # Windows: start attached to the default WSL distro
cargo run -p noriba-gui -- --shell wsl -d Ubuntu
cargo run -p noriba-gui -- --help             # all options (--font, --font-size, --no-shell-integration, ...)
```

`noriba-cli` must sit next to the `noriba` executable; noriba adds that folder to the end
of each shell's `PATH`.

New terminals: the `+` button or `Ctrl+Shift+T` opens the shell picker on Windows
(PowerShell 5, PowerShell 7, WSL); a shell this PC does not have is greyed out with a note saying why,
and a terminal that cannot be started is reported in a small dialog. On macOS `⌘T` starts your login shell directly.

### macOS app bundle

```sh
cargo xtask bundle             # build target/bundle/noriba.app (release, signed, includes noriba-cli)
cargo xtask bundle --install   # ...and replace /Applications/noriba.app
```

- Signing: ad-hoc by default. macOS identifies an ad-hoc signed app by its hash, so every
  rebuild loses the privacy permissions you granted (Desktop / Documents access, Full Disk
  Access). Keychain access for the stored project passcodes (#332) depends on the signature
  too. To keep both, sign with an **Apple Development** certificate (free with an Apple ID):
  1. Xcode ▸ Settings ▸ Accounts ▸ add your Apple ID ▸ Manage Certificates ▸ + ▸ Apple Development.
  2. `export NORIBA_CODESIGN_IDENTITY="Apple Development: <name> (<id>)"` (or pass `--sign <name>`).

  macOS ties "Always Allow" for a keychain item to the team ID of an Apple-issued certificate,
  so it survives rebuilds. A self-signed or ad-hoc signature has no team ID, so the keychain
  asks again after every rebuild.

  - If `security find-identity -v -p codesigning` shows 0 valid identities right after you
    created the certificate, install the intermediate "Apple Worldwide Developer Relations
    Certification Authority G3" (`AppleWWDRCAG3.cer`, from apple.com/certificateauthority)
    into the login keychain.
  - Binaries from `cargo run` / `cargo build` are ad-hoc signed, so the keychain asks again
    after every rebuild. To avoid that, re-sign: `codesign -s "Apple Development: …" -f target/debug/noriba`.
  - A self-signed certificate keeps the privacy permissions only (not the keychain answer):
    1. Keychain Access ▸ Certificate Assistant ▸ Create a Certificate…
    2. Name it (e.g. `noriba Local Signing`), Identity Type "Self Signed Root",
       Certificate Type "Code Signing".
    3. `export NORIBA_CODESIGN_IDENTITY="noriba Local Signing"` (or pass `--sign <name>`).
- `--install` refuses to replace a running `/Applications/noriba.app` or an app with a
  different or unreadable bundle id. Quit noriba first.
- The app is not notarized. A copy moved to another Mac is blocked by Gatekeeper; allow it in
  System Settings ▸ Privacy & Security ▸ Open Anyway, or run
  `xattr -dr com.apple.quarantine /Applications/noriba.app`.
- Launched from Finder or the Dock, when none of `LANG` / `LC_ALL` / `LC_CTYPE` is set
  (launchd sets none), login shells get `LANG=<your region>.UTF-8`, falling back to
  `en_US.UTF-8` when that locale is not installed.

### Windows package (MSIX)

```powershell
cargo xtask bundle             # build, sign and write target\bundle\noriba-<version>-x64.msix (release, includes noriba-cli)
cargo xtask bundle --install   # ...and install it (Add-AppxPackage)
```

- Needs the **Windows SDK** (makeappx / signtool; the newest installed version is used). Only
  `cargo xtask bundle` needs it, not a normal build.
- Signing: self-signed. The first run creates `CN=noriba self-signed` (friendly name
  `noriba MSIX signing`: code signing only, private key not exportable, valid for 5 years) in
  `Cert:\CurrentUser\My`, writes its public half to `target\bundle\noriba-msix-signing.cer`, and
  prints one line to run in an **administrator** PowerShell that adds it to
  `Cert:\LocalMachine\TrustedPeople`. `--install` refuses until that is done, and while any
  process of the installed package runs. Use another certificate with `--sign <thumbprint>` or
  `NORIBA_MSIX_CERT`.
  - Trust in `LocalMachine\TrustedPeople` is machine-wide: every user of the PC will install
    packages signed by this certificate. The key cannot be exported, but any program running
    as you can sign with it.
  - To remove both: `Remove-Item Cert:\LocalMachine\TrustedPeople\<thumbprint>` in an
    administrator PowerShell, and the `noriba MSIX signing` certificate in
    `Cert:\CurrentUser\My`.
  - After 5 years run `cargo xtask bundle` again: a new certificate with the same Publisher is
    made, and after trusting it the package installs as an update.
- The package registers the execution aliases `noriba` and `noriba-cli`
  (`%LOCALAPPDATA%\Microsoft\WindowsApps`), inbound firewall rules for `noriba.exe` (so no
  firewall prompt appears for messaging), and its own toast identity. If `noriba-cli` stops
  working, check that its alias is on in Settings > Apps > Advanced app settings > App
  execution aliases. A `cargo install` copy on `PATH` earlier wins over the alias.
- The package and a `cargo install` noriba use the same settings and passcodes
  (`%APPDATA%\noriba`) but run as separate instances: run one at a time.
- Uninstall: Settings > Apps, or `Get-AppxPackage TablyRocks.noriba | Remove-AppxPackage`.

### Using the file viewer

Inside a noriba terminal:

```sh
noriba-cli view open README.md   # open (or replace) this terminal's viewer
noriba-cli view open spec.pdf    # PDFs open in the same viewer
noriba-cli view open src/main.rs:40-60   # source code, scrolled to lines 40-60
noriba-cli view open flow.mmd    # a Mermaid diagram, drawn like an image
noriba-cli view open https://example.com/docs   # a web page in the browser slot
noriba-cli view goto p.3         # move to a line, a line range or a PDF page
noriba-cli view find "TODO"      # jump to the first match (--next / --prev / --list / --nth <n>)
noriba-cli view outline          # headings (Markdown) or bookmarks (PDF)
noriba-cli view status           # which file and which line / page (or web page) is on screen
noriba-cli view close            # close it (--web / --file picks one when both are open)
```

- `noriba-cli open` / `noriba-cli close` are shortcuts for the same commands.
- `noriba-cli view <command> --help` (or `-h`) prints one command's flags and examples, and
  `noriba-cli view --help` lists the commands (the same for `msg`, `terminal` and `list`). Help works outside noriba.
- An argument that starts with `http://` or `https://` is a web page; anything else is a file. A page takes no
  `:line` or `p.N`, and `goto` / `find` / `outline` answer `not available for a web page` while the page is in
  front. `view status --web` prints `<origin><path> (Web, "<title>")`; `--web` / `--file` on `status` and
  `close` pick the slot (without a flag, the one in front).
- Markdown (`.md` / `.markdown`), images, Mermaid (`.mmd` / `.mermaid`) and source code up
  to 10 MB, PDF (`.pdf`) up to 50 MB.
  WSL paths (`/mnt/c/...`, `/home/...`) are translated automatically.
- Exit codes: `0` success, `1` refused / no answer from noriba, `2` usage error (also a URL `noriba-cli` itself
  refuses) or not run inside a noriba terminal.
- In the document viewer: `Esc` returns focus to the terminal (a web page keeps `Esc`; use `Ctrl+Shift+E` /
  `⌘E`), and `Ctrl+Shift+W` / `⌘W` closes the
  viewer while it has focus. `http(s)` links open in noriba's browser (or, when **Settings > Web Browser > Open
  links in** says so, your own browser after a confirmation; Shift-click is for terminal links only), and relative
  links to other Markdown or source files in the same folder (or below it) open in the viewer.
- Full guide: [`docs/guide/en/viewer.md`](docs/guide/en/viewer.md)
  (日本語: [`docs/guide/ja/viewer.md`](docs/guide/ja/viewer.md)).

### Terminal messaging

1. Give the project a passcode: **Passcode (optional)** in the New Project / Edit Project
   dialog. Use the same project name and passcode on every machine that should talk. The
   passcode needs 10 or more characters and must not be a common password or contain the
   project name; **Generate** makes a random one. `msg list` shows only terminals whose
   machine proved it knows the passcode.
2. In each terminal that should receive messages:

```sh
noriba-cli msg join --role mac                 # paste only (⏸️); --auto-enter also presses Enter (⚡)
noriba-cli msg join --role win --auto-enter
noriba-cli msg list                            # terminals of this project on the LAN
noriba-cli msg send --role mac "cargo test"    # or <id> / --all; reads stdin without a message (5 s to start; - waits)
noriba-cli msg status                          # this terminal's join state
noriba-cli msg leave
```

- `--no-enter` on `msg send` never presses Enter, whatever the receiver chose; `--wait <secs>`
  waits longer for discovery.
- Only a joined terminal receives messages, so join before expecting a reply. The sender
  line names the sender's role (`-` when the sender has not joined).
- A plain shell that runs delivered commands with `--auto-enter` should join with `--raw`,
  which pastes the text without the sender line.
- Joining also lets another machine's noriba of the same project show this terminal's screen and, since v0.5.17, type
  text and keys into it (text plus Enter, arrow keys, Esc, Tab, Ctrl+C) from its GUI; join with `--no-screen` to avoid both.
- noriba listens on IPv4 only. On a LAN, mDNS (multicast) must pass between the machines; across Tailscale, list every PC's
  MagicDNS name or `100.x` address in Settings > Network on each PC (same lookup port everywhere). See
  [Using noriba over Tailscale](docs/guide/en/messaging.md#9-using-noriba-over-tailscale).
- On macOS, noriba needs the Local Network permission (System Settings ▸ Privacy & Security ▸
  Local Network); without it `msg list` stays empty.
- `noriba-cli demo sdd` rehearses the multi-terminal agent workflow with scripted agents and no AI (`--check` for a quick pass / fail, `--json` for the result); it needs messaging with a passcode and never joins the terminal you run it in. See [Rehearse the workflow](docs/guide/en/messaging.md#63-rehearse-the-workflow).
- `noriba-cli sdd` is the set of helpers the `noriba-subagent-driven-development` skill uses (`open` / `send` / `close` for worker tabs, `wait` for a worker's status line, `plan` / `progress` for the sidebar progress list, `hosts`); it never runs git and calls no AI model itself (an `open` tab runs the `<launch>` command you give it). See [SDD helpers](docs/guide/en/messaging.md#64-sdd-helpers-noriba-cli-sdd).
- Full guide: [`docs/guide/en/messaging.md`](docs/guide/en/messaging.md)
  (日本語: [`docs/guide/ja/messaging.md`](docs/guide/ja/messaging.md)).

### Opening and closing terminals (v0.5.36)

Inside a noriba terminal, create and tear down terminal sessions in the current project window:

```sh
noriba-cli terminal open                                    # open a new terminal in current working directory
noriba-cli terminal open --background                       # open in the background without stealing focus (-b, --bg)
noriba-cli terminal open --cwd "src"                        # open in a specific directory
noriba-cli terminal open --shell wsl                        # open with a specific shell (pwsh, wsl, login)
noriba-cli terminal open --role worker -- cargo test        # run a command and join messaging bus with a role
noriba-cli terminal open --close-on-exit -- cargo build     # close the tab automatically when command finishes
noriba-cli terminal close <TERMINAL_ID>                     # close a terminal by full UUID or 8+ char prefix
noriba-cli terminal peek <TERMINAL_ID> --lines 20          # print the last 20 lines of another terminal's screen
```

- `noriba-cli term open`, `term close` and `term peek` are shortcuts for the same commands.
- `terminal open` prints the newly created terminal's unique 36-character UUID to stdout, making it easy to capture in scripts (`TID=$(noriba-cli terminal open ...)`).
- When `--role` is specified, the new terminal registers on the local messaging bus synchronously before returning, preventing message delivery races.
- Arguments after `--` are safely passed to the shell without loss of quotes or whitespace.
- `terminal peek` (#383) prints the live rows of a terminal of the caller's project on this PC as plain
  text, whatever the user's scroll position; `--lines N` keeps the last N lines after the blank rows at
  the bottom are dropped. Control and invisible format characters are removed, and reading it leaves no
  trace. Another project's terminal, another PC's terminal and an unknown ID all get `terminal not
  found`; a terminal joined with `--no-screen` is refused, so `terminal open --no-screen` needs `--role`.

### The sidebar list

Inside a noriba terminal, fill the list shown at the bottom of the sidebar panel for that terminal:

```sh
ls | noriba-cli list set                                    # each row finds the file named in it
grep -rn TODO src | noriba-cli list set --title TODO        # each row opens at its line
gh issue list --json number,title,url \
  --jq '.[] | "#\(.number) \(.title)\t\(.url)"' | noriba-cli list set --title Issues -
noriba-cli list clear                                       # remove the list
```

- One row per line. `<label><TAB><target>` says exactly what a click opens (an `http(s)` URL, or
  `<file>` / `<file>:<line>`). A line without a tab is shown whole, and its target is the URL or the
  existing file found in it; a line with neither is a plain-text row that opens nothing.
- Clicking a row opens its target in the terminal's viewer (a URL in the in-app browser); the button at
  the right of a row types the target at the prompt without Enter.
- `--display-only` (#318) makes a list that only shows, such as progress: no buttons, every row in the
  normal colour, no target found in a line without a tab (a `<label><TAB><target>` row still opens),
  and the scroll is kept when another display-only list replaces it.
- The list belongs to one terminal, holds at most 200 rows and is not saved across restarts.
  Without input, `list set` gives up after 5 seconds; `-` waits for stdin to end.
- Full guide: [`docs/guide/en/list.md`](docs/guide/en/list.md)
  (日本語: [`docs/guide/ja/list.md`](docs/guide/ja/list.md)).

### Agent skills

[`skills/`](skills/README.md) holds skills that teach an AI coding agent (Claude Code,
Codex CLI, Antigravity CLI) running in a noriba terminal to use `noriba-cli`:
`noriba-viewer` opens and closes the viewer when you ask ("open the plan in the viewer"),
`noriba-guided-tour` shows material in the viewer one small stop at a time, explains each stop
and waits for you before the next ("walk me through it"), `noriba-messaging` joins, lists,
sends to and replies to other terminals, `noriba-terminal` opens new terminal tabs to visibly
run builds, dev servers or auxiliary agents and closes them when finished, `noriba-list` puts
issues, changed files or search hits in the sidebar list, and
`noriba-subagent-driven-development` runs an implementation plan with worker and reviewer
agents in visible tabs. Install them in your agent's user skills directory (`~/.claude/skills/`,
`~/.agents/skills/` or `~/.gemini/config/skills/`); [`skills/README.md`](skills/README.md) has the commands.

### OS notifications

- Turn them on or off with **OS notifications** in Terminal Settings
  (`[notification] os_notifications`). **Hide Message** shows only the kind of wait (`Waiting for input`, `Question`, `Sign-in required`,
  `Turn complete`, `Error`) instead of the agent's text (`os_notifications_hide_body`).
- **macOS**: notifications work only from `noriba.app` (not `cargo run`). noriba asks for
  permission on the first wait. On macOS 26 the request appears as a banner: choose
  **Options > Allow**. If you declined, allow noriba in System Settings > Notifications.
- A plain shell command that runs at least `[notification] long_command_threshold_secs` (5 s by default) and
  finishes while its terminal is not in front shows `<command> finished (<exit code>) in <N>s` (#213).
  Clicking it selects that terminal; it disappears when you look at the terminal or start the next command.
  An AI agent's command (OSC 7501) does not notify on finish.
- When noriba starts after a crash, it shows `noriba: Crash report detected`; clicking it opens the crash reports folder.
- **Windows**: noriba registers itself for toasts automatically, per user.
- An agent that speaks OSC 7501 (Claude Code 2.x) sends its text as `msg=` and needs no notification setting.
  For other agents, to get the agent's message text, enable its terminal notifications: Claude Code
  `"preferredNotifChannel": "iterm2"`, Codex `[tui] notification_method = "osc9"`,
  Antigravity `notifications: true`. Without them the text is the kind of wait, such as `Waiting for input`.
  If Codex still does not notify, also set `notification_condition = "always"`.
- Known limitation (macOS): if two noriba apps with the same bundle id `rocks.tably.noriba` run at
  once (for example `target/bundle/noriba.app` next to `/Applications/noriba.app`), macOS may deliver
  a notification click to the other app, which then comes forward. Quit one of them.

### Appearance

- Open **Settings** (`Ctrl+,` / `⌘,`) and switch to the **Appearance** tab to choose the GUI theme.
- **13 Concepts × Light / Dark** (26 themes total; default is Sky Light):
  - **Sky**, **Ocean**, **Mountain**, **Meadow**, **Cute**, **Cool**, **Pro**, **Pop**, **8-Bit**, **Green CRT**, **Amber CRT**, **Mono CRT**, **Christmas**
- Dark themes automatically apply dark window chrome (DWM immersive dark mode on Windows, DarkAqua appearance on macOS).
- Themes apply on **Save**; Cancel / Esc discards edits.
- Stored under `[appearance]` in `settings.toml`:
  ```toml
  [appearance]
  theme = "sky"   # sky, ocean, mountain, meadow, cute, cool, pro, pop, eightbit, green-crt, amber-crt, mono-crt, christmas
  mode = "light"  # light, dark
  ```
- Visual catalog of all 26 GUI themes and 29 terminal colour schemes: [`docs/guide/en/themes.md`](docs/guide/en/themes.md)
  (日本語: [`docs/guide/ja/themes.md`](docs/guide/ja/themes.md)).

### Settings and data

| | Windows | macOS |
|---|---|---|
| Settings, workspace | `%APPDATA%\noriba\` (`settings.toml`, `workspace.toml`) | `~/Library/Application Support/noriba/` |
| Crash reports | `%APPDATA%\noriba\crash-reports\` | `~/Library/Application Support/noriba/crash-reports/` |

`noriba --crash-reports` lists the crash reports on both OSes.

The in-app browser keeps its logins, cookies and cache apart from the file viewer: in
`%LOCALAPPDATA%\noriba\browser` on Windows and in a noriba-only website data store on macOS (debug builds use
separate ones). **Settings** (`Ctrl+,` / `⌘,`) > **Web Browser** has two controls:

- **Open links in**: `noriba's browser` or `System browser`, stored as `[browser] open_links_in = "noriba"` (or
  `"system"`) in `settings.toml`. `Ctrl`/`Cmd`+`Shift`+click on a terminal link takes the other one (Markdown and
  PDF links follow this setting).
- **Clear browser data...**: after a confirmation, deletes every cookie, site data and cache, so you are signed
  out of every site.

## Keyboard shortcuts

Every app shortcut is `Ctrl+Shift+<key>` on Windows and `⌘<key>` on macOS. Arrows follow a
spatial mnemonic: left / right moves between terminals, up / down between projects.

### Terminal
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+Shift+1` … `Ctrl+Shift+9` | `⌘1` … `⌘9` | Activate the N-th terminal of the current project |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | `⌘←` / `⌘→` | Previous / next terminal (wraps around) |
| `Ctrl+Shift+T` | `⌘T` | New terminal (Windows: shell picker; macOS: login shell) |
| `Ctrl+Shift+W` | `⌘W` | Close the active terminal (with confirmation); closes the viewer when it has focus |
| `Ctrl+Shift+J` | `⌘J` | Jump to the next terminal waiting for input |

### Project
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+Shift+↑` / `Ctrl+Shift+↓` | `⌘↑` / `⌘↓` | Previous / next project (the tile above / below in the sidebar, wrapping) |
| `Ctrl+Shift+N` | `⌘N` | New project |
| `Ctrl+Shift+R` | `⌘R` | Rename the active project |
| `Ctrl+Shift+D` | `⌘D` | Delete the active project (with confirmation) |

To reorder projects, drag a rail tile or use View ▸ Move Project Up / Move Project Down (no shortcut).

### View, settings, clipboard
| Windows | macOS | Action |
|---|---|---|
| `Ctrl+Shift+B` | `⌘B` | Collapse / expand the sidebar |
| `Ctrl+Shift+P` | `⌘P` | Hide / show the preview carousel |
| `Ctrl+Shift+E` | `⌘E` | Move focus between the terminal and the file viewer |
| `Ctrl+,` | `⌘,` | Terminal Settings |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | `⌘C` / `⌘V` | Copy selection / paste |
| `Shift+PageUp` / `Shift+PageDown` | `Shift+PageUp` / `Shift+PageDown` | Scroll one screen through scrollback |

Notes:
- `Alt` (Windows) is never used by noriba, so readline bindings such as `Alt+B` / `Alt+F` /
  `Alt+D` / `Alt+.` reach the shell. On macOS the left `Option` key acts as Meta for the
  same bindings (Left / Both / Off in Terminal Settings, or `[keyboard] option_as_meta`
  in `settings.toml`; default Left).
- Bare `Ctrl+T`, `Ctrl+W`, `Ctrl+R` and `Ctrl+←/→` are deliberately not bound, so they keep
  working in PSReadLine / bash / zsh.
- The Windows menu bar is mouse-only: `Alt` and `F10` go to the shell.

## Architecture

A Cargo workspace of nine product crates (arrows point to dependencies):

```
noriba-gui       (bins `noriba` + `noriba-cli`; App state, shared InputRouter, taffy layout, per-OS platform layer)
  ├── noriba-gallery  (design tokens, primitives, composed widgets; `noriba-gallery` showcase bin)
  ├── noriba-render   (OS-neutral Canvas / FontLoader / RenderBackend; Direct2D on Windows, Metal + CoreText on macOS)
  ├── noriba-viewer   (pure Rust: Markdown to HTML, quote format, path resolution, IPC protocol, viewer page, bundled pdf.js)
  ├── noriba-messaging (pure Rust: passcode-derived key, CPace handshake, AEAD frames, mDNS discovery)
  ├── noriba-pty      (portable-pty: ConPTY on Windows, openpty on macOS; FakePty for tests)
  ├── noriba-input    (pure Rust: keyboard / mouse encoding)
  ├── noriba-config   (pure Rust: TOML settings / workspace schema, CLI overrides)
  └── noriba-terminal (pure Rust: VT parser, grid, scrollback, selection)
```

Only the direct dependencies of `noriba-gui` are shown (for example, `noriba-config`
and `noriba-pty` also depend on `noriba-terminal`). `noriba-terminal`, `noriba-input`,
`noriba-config`, `noriba-viewer` and `noriba-messaging` carry no OS dependency. A dev-only `xtask` member (the QA runner, the macOS bundler and the README screenshot kit) sits outside
this graph. See [`docs/architecture.md`](docs/architecture.md) for the message loop and
render pipeline.

## Development and testing

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings

# Cross-target type checks (no second host needed)
cargo check-mac   # aarch64-apple-darwin, from Windows
cargo check-win   # x86_64-pc-windows-msvc, from macOS

# Widget showcase
cargo run -p noriba-gallery

# QA runner
cargo xtask qa lint                  # validate the docs/qa/*.toml manifests
cargo xtask qa run                   # run every QA gate on this OS; report in target/qa/<run>/report.md
cargo xtask qa run --record <ver>    # same, and store docs/qa/results/<ver>-<os>.json (needs a clean tree)
cargo xtask qa merge <ver>           # verdict over the Windows + macOS records
cargo xtask qa status <ver>          # exit 0 when both OS records pass at the same code
cargo xtask qa bless                 # rewrite this OS's pixel baselines (stored outside the repo)
```

QA items live in per-area manifests ([`docs/qa/`](docs/qa/)) linked to real tests; OS
events are synthesized against the real window procedure (Windows) and the real
`NSApplication` / `NSWindow` (macOS), and pixel snapshots run on both Direct2D and Metal.
A release is complete when **Gate 1** (`qa run --record` passes on both OSes and
`qa status` exits 0) and **Gate 2** (a whole-branch code review) pass.

## Documentation

- Developer guide and invariants: [`CLAUDE.md`](CLAUDE.md)
- Release history: [`docs/history.md`](docs/history.md)
- Open work (bugs, features, performance): [GitHub Issues](https://github.com/tablyrocks/noriba/issues)
- Long-term ideas (Japanese): [`docs/vision.md`](docs/vision.md)
- Roadmap v2 (frozen on 2026-10-18, kept as history): [`docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md`](docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md)
- Core design: [`docs/superpowers/specs/2026-09-05-noriba-design.md`](docs/superpowers/specs/2026-09-05-noriba-design.md)
- UI architecture: [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md)
- macOS support: [`docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md`](docs/superpowers/specs/2026-09-23-noriba-macos-support-design.md)
- File viewer: [`docs/superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md`](docs/superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md)
- PDF viewer: [`docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md`](docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md)
- Source code view: [`docs/superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md`](docs/superpowers/specs/2026-10-19-noriba-v0.5.13-code-viewer-design.md)
- Viewer jumps and search: [`docs/superpowers/specs/2026-10-20-noriba-v0.5.14-viewer-goto-find-design.md`](docs/superpowers/specs/2026-10-20-noriba-v0.5.14-viewer-goto-find-design.md)
- Terminal messaging: [`docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](docs/superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md),
  sender header: [`docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](docs/superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md)
- Remote terminal view: [`docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md`](docs/superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md),
  remote input: [`docs/superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md`](docs/superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md),
  remote scrollback: [`docs/superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md`](docs/superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md)
- Sidebar rail: [`docs/superpowers/specs/2026-10-21-noriba-v0.5.16-sidebar-rail-design.md`](docs/superpowers/specs/2026-10-21-noriba-v0.5.16-sidebar-rail-design.md),
  sidebar motion: [`docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md`](docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md),
  status marks: [`docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md`](docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md)
- Tray status: [`docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md`](docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md)
- Standalone image viewer: [`docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md`](docs/superpowers/specs/2026-10-26-noriba-issue47-image-viewer-design.md)
- Mermaid diagram rendering: [`docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md`](docs/superpowers/specs/2026-11-02-noriba-mermaid-viewer-design.md)
- Terminal open and close CLI: [`docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md`](docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md)
- ADRs: [`docs/adr/`](docs/adr/)

## Roadmap

Planned work is tracked in [GitHub Issues](https://github.com/tablyrocks/noriba/issues) and
[GitHub Projects](https://github.com/orgs/tablyrocks/projects/3).

## License

MIT OR Apache-2.0

Windows builds embed Windows Terminal's console host (`conpty.dll` and `OpenConsole.exe`, MIT, Copyright (c) Microsoft Corporation; see `crates/noriba-pty/conpty/LICENSE`). noriba writes it to `%LOCALAPPDATA%\noriba\conpty\<version>\` on start and hosts its sessions on it, so terminal replies such as the OSC 7501 probe reach the programs you run. If that host cannot start on your machine (an AppLocker or antivirus rule on `%LOCALAPPDATA%`), set `NORIBA_INBOX_CONPTY=1` to use the inbox `conhost.exe` instead.
