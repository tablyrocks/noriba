//! Windows side of `raw_input`: console modes through `windows-rs`.

use std::io;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
    GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode,
};

/// The console modes found at entry.
pub(super) struct Saved {
    input: HANDLE,
    input_mode: CONSOLE_MODE,
    /// None when stdout is not a console (redirected): nothing to restore.
    output: Option<(HANDLE, CONSOLE_MODE)>,
}

fn mode_of(handle: HANDLE) -> io::Result<CONSOLE_MODE> {
    let mut mode = CONSOLE_MODE(0);
    // SAFETY: `handle` came from GetStdHandle and `mode` is a live local the
    // call writes through; a non-console handle makes the call fail, not UB.
    unsafe { GetConsoleMode(handle, &mut mode) }.map_err(io::Error::other)?;
    Ok(mode)
}

/// True while stdin is a console (a lost console, a pipe or a file is not).
pub(super) fn stdin_is_console() -> bool {
    // SAFETY: GetStdHandle has no preconditions.
    unsafe { GetStdHandle(STD_INPUT_HANDLE) }
        .ok()
        .is_some_and(|h| mode_of(h).is_ok())
}

fn set_mode(handle: HANDLE, mode: CONSOLE_MODE) -> io::Result<()> {
    // SAFETY: `handle` is a standard handle of this process; the call only
    // changes console flags and reports failure through its Result.
    unsafe { SetConsoleMode(handle, mode) }.map_err(io::Error::other)
}

pub(super) fn enter() -> io::Result<Saved> {
    // SAFETY: GetStdHandle has no preconditions.
    let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.map_err(io::Error::other)?;
    let input_mode = mode_of(input)?;
    // SAFETY: GetStdHandle has no preconditions.
    let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
        .ok()
        .and_then(|h| mode_of(h).ok().map(|m| (h, m)));

    let raw = (input_mode & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
        | ENABLE_VIRTUAL_TERMINAL_INPUT;
    set_mode(input, raw)?;
    let saved = Saved {
        input,
        input_mode,
        output,
    };
    if let Some((handle, mode)) = output
        && let Err(e) = set_mode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING)
    {
        restore(&saved);
        return Err(e);
    }
    Ok(saved)
}

pub(super) fn restore(saved: &Saved) {
    // Best effort: the console may already be closed.
    let _ = set_mode(saved.input, saved.input_mode);
    if let Some((handle, mode)) = saved.output {
        let _ = set_mode(handle, mode);
    }
}
