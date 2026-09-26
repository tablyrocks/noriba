//! noriba binary entry point. The Windows app lives in `main_windows.rs`;
//! other targets get a stub until v0.5.0-mac.2 wires the AppKit event loop.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod main_windows;

#[cfg(target_os = "windows")]
fn main() -> anyhow::Result<()> {
    main_windows::main()
}

#[cfg(not(target_os = "windows"))]
fn main() {
    use std::io::Write;
    writeln!(
        std::io::stderr(),
        "noriba: this platform is not supported yet (macOS support lands in v0.5.0-mac.2)"
    )
    .ok();
    std::process::exit(1);
}
