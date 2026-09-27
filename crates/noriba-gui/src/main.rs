//! noriba binary entry point. The Windows app lives in `main_windows.rs`;
//! the macOS app lives in `main_macos.rs`.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod main_windows;

#[cfg(target_os = "windows")]
fn main() -> anyhow::Result<()> {
    main_windows::main()
}

#[cfg(target_os = "macos")]
mod main_macos;

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    main_macos::main()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn main() {
    use std::io::Write;
    writeln!(
        std::io::stderr(),
        "noriba: this platform is not supported yet"
    )
    .ok();
    std::process::exit(1);
}
