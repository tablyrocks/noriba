# noriba

A Windows-native terminal application focused on high-quality session and tab management.

## Status

v0.0.1 skeleton PoC. Runs a single interactive PowerShell session inside a
Direct2D-rendered Win32 window. Keyboard input is routed through a ConPTY
backend and the terminal grid, cursor movement, colors, and scrollback are
implemented in pure Rust.

See:
- Design: `docs/superpowers/specs/2026-09-05-noriba-design.md`
- Plan: `docs/superpowers/plans/2026-09-05-noriba-v0.0.1.md`
- Manual QA: `docs/manual-qa-v0.0.1.md`

## Prerequisites

- Windows 10 22H2 or Windows 11
- Rust 1.80 (pinned by `rust-toolchain.toml`; `rustup` will install it on first build)
- MSVC build tools (Visual Studio 2022 or later, or Build Tools for Visual
  Studio with the "Desktop development with C++" / Native Desktop workload)

## Run

```powershell
cargo run -p noriba-gui
```

Close the window with ✕ to terminate the shell and exit.

## Development

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

## License

MIT OR Apache-2.0
