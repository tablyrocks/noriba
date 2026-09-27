//! macOS binary entry point for noriba.

use std::fs::File;
use std::sync::Mutex;

pub(crate) fn main() -> anyhow::Result<()> {
    if let Ok(path) = std::env::var("NORIBA_TRACE_LOG") {
        let file = File::create(&path).expect("failed to create NORIBA_TRACE_LOG file");
        tracing_subscriber::fmt()
            .with_writer(Mutex::new(file))
            .with_ansi(false)
            .init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let config = noriba_config::Config::load_or_default();

    let exit_code = noriba_gui::platform::macos::event_loop::run_app(&config);
    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}
