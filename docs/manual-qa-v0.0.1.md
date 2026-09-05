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
- [ ] Ctrl+C interrupts a running command
- [ ] Arrow keys navigate PSReadLine history
- [ ] Backspace deletes a single character
- [ ] Tab completes filenames
- [ ] Japanese IME input renders correctly
- [ ] Resizing the window resizes the PTY
- [ ] Closing the window with ✕ terminates the process (verify in Task Manager)
- [ ] Three back-to-back start-and-quit cycles show no leaks or hangs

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

## Known Limitations (v0.0.1)

- Terminal grid resize is not wired up. Resizing the window resizes the swap
  chain and PTY (rows/cols), but the `Terminal` grid keeps its initial 80×24
  layout. Deferred to v0.0.2.
- Rendering is invoked from the message loop (WM_PAINT and after each key
  event) rather than driven by pending PTY output. Output that arrives while
  no input is happening is not shown until the next repaint. Deferred to v0.0.2
  along with a proper redraw signal fed by the PTY reader thread.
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
