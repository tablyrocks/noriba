# noriba v0.0.1 Manual QA Checklist

## Environment
- Windows: 11 Pro 10.0.26200
- Rust: 1.80.0 (pinned by `rust-toolchain.toml`)
- MSVC toolchain: 14.50.35717 (Visual Studio Community 2026, Native Desktop workload)
- PowerShell: default `powershell.exe` (Windows PowerShell 5.1)
- Font: Cascadia Mono 14pt (default)

## Test Items

- [x] `cargo run -p noriba-gui` opens a window
- [x] The PowerShell prompt appears within a few seconds
- [x] `echo hello<Enter>` echoes `hello`
- [x] `ls<Enter>` prints a directory listing
- [x] Ctrl+C interrupts a running command (fixed after initial pass — see below)
- [x] Arrow keys navigate PSReadLine history
- [x] Backspace deletes a single character (including wide characters)
- [x] Tab completes filenames
- [x] Japanese IME input renders correctly (fixed — UTF-8 console I/O, UTF-8 decoding in Terminal, wide-char cell reservation, wide-char DirectWrite layout rect)
- [x] Resizing the window resizes the PTY and terminal grid (fixed — swapchain resize hardened, `Terminal::resize` wired up)
- [x] Closing the window with ✕ terminates the process (verified in Task Manager: noriba.exe, powershell.exe, and conhost.exe all exit)
- [x] Three back-to-back start-and-quit cycles show no leaks or hangs

## Deviations from the Original Plan

- **ConPTY backend**: implemented on top of `portable-pty` (0.8) instead of raw
  Win32 ConPTY calls. The public API (`WindowsPty`, `PtySpec`, `Pty` trait) is
  unchanged, and a future revision can swap the backend for an in-house
  implementation modelled after wezterm without touching call sites.
- **Parser scope**: the plan targeted only basic CSI. During QA we saw
  PowerShell emit `ESC[?25h` (DECTCEM) and OSC title sequences, so the parser
  was extended to consume the CSI private-mode prefix (`? < = >`) and to
  swallow OSC sequences terminated by BEL or ST. Without this fix the
  sequence bodies leak into the grid as printable text.

## Post-QA Fixes

Two rounds of manual QA turned up issues that were fixed inside the v0.0.1
scope rather than deferred:

- **Ctrl+C reached PowerShell but was dropped by us.** `char_to_key_event`
  used to reject every byte below 0x20, which killed the WM_CHAR-delivered
  ETX (0x03). It now only drops NUL and the control chars WM_KEYDOWN
  already surfaces (BS/Tab/LF/CR/Esc/DEL), so Ctrl+letter passes straight
  through to the PTY.
- **Japanese IME input** required four coordinated fixes: the PowerShell shell
  is spawned with `-NoExit -Command "[Console]::InputEncoding = [Console]::OutputEncoding = [Text.Encoding]::UTF8"`
  so both sides agree on UTF-8; `Terminal` accumulates multi-byte UTF-8
  continuation bytes and only prints once a full scalar is decoded; East-Asian
  Wide characters reserve two grid cells (with the continuation cell blanked
  so no stale glyph is over-painted); and `TextEngine::draw_char` takes a
  `cell_span` so DirectWrite lays wide glyphs out across two cells instead of
  clipping them to one.
- **Terminal grid did not follow window resize.** The swap-chain resize path
  was hardened (the throw-away bitmap used while the old target is dropped
  now has a matching pixel format, so `ResizeBuffers` no longer fails);
  `Terminal::resize` was added (discards previous cells, clamps the cursor,
  keeps SGR state and scrollback); `App::resize` invokes both alongside the
  PTY resize; and `on_resize` now forces an immediate render.
- **Bottom grid row was hidden behind the title bar on startup.** `App::new`
  was seeded with the outer window size (title bar and borders included)
  that we passed to `CreateWindowExW`, which made the swap chain and grid
  taller than the actual client area. `Window::client_size` now returns the
  true client rectangle via `GetClientRect`, and `main` uses it to size the
  renderer at startup. `WM_SIZE` already delivered client-area dimensions,
  so the resize path was unaffected.

## Known Limitations (v0.0.1)

- Rendering is invoked from the message loop (WM_PAINT and after each key
  event) rather than driven by pending PTY output. Output that arrives while
  no input is happening is not shown until the next repaint. Deferred to v0.0.2
  along with a proper redraw signal fed by the PTY reader thread.
- `Terminal::resize` discards existing cell content; row-preserving reflow is
  a v0.0.2 concern.
- Only the 8+8 ANSI palette is supported; 256-color (`38;5`) and truecolor
  (`38;2`) SGR selectors are ignored. Deferred to v0.0.2.
- Scrollback lines are captured in a ring buffer but there is no UI to view
  them. Deferred to v0.0.2.
- IME composition preview (mid-composition drawing) is not implemented.
  Deferred to v0.0.3.
- A single window / single session per process; multiple tabs are v0.1.0.
- `noriba-gui`'s `WndProc` routes callbacks through a per-thread dispatcher
  slot because we could not carry a generic `H: WindowHandler` through the
  raw C ABI. Fine for one window; will be replaced with proper
  `GWLP_USERDATA`-based type erasure in v0.0.2.
