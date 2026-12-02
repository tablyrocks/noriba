//! Windows SEH (Structured Exception Handling) top-level filter for crash
//! reports (v0.4.8, spec §4.2). Catches Access Violation / Stack Overflow /
//! etc. that a Rust panic hook never sees, sharing `CRASH_ONCE` with the
//! panic hook so a single crash produces exactly one report.

use noriba_config::crash_report::TriggerKind;
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_EXECUTE_HANDLER, EXCEPTION_POINTERS, SetUnhandledExceptionFilter,
};

use super::writer;

/// Installs the process-wide SEH top-level filter. Takes no arguments: the
/// filter reads the shared `panic_hook::cfg()` snapshot at fire time, same
/// as the panic hook itself (two-phase install contract).
pub fn install_seh_handler() {
    unsafe {
        SetUnhandledExceptionFilter(Some(seh_filter));
    }
}

/// The SEH top-level filter callback. Windows calls this with `*const
/// EXCEPTION_POINTERS` (see `LPTOP_LEVEL_EXCEPTION_FILTER`); it must return
/// `EXCEPTION_EXECUTE_HANDLER` so the process terminates without falling
/// back to WER (Windows Error Reporting).
unsafe extern "system" fn seh_filter(exception_info: *const EXCEPTION_POINTERS) -> i32 {
    // Shared with the Rust panic hook: guarantees a single crash produces
    // exactly one report, even if a panic fires during SEH cleanup or
    // vice versa.
    super::mark_crash_in_progress();
    super::panic_hook::run_in_crash_once(&super::panic_hook::CRASH_ONCE, || {
        let Some(cfg) = super::panic_hook::cfg() else {
            return;
        };
        let (code, fault_addr, ip, name) = unsafe { extract_exception_info(exception_info) };
        let trigger = TriggerKind::SehException {
            exception_code: code,
            exception_name: name,
            fault_address: fault_addr,
            instruction_pointer: ip,
            // The SEH stack is not reliably walkable here; the .dmp carries
            // the full stack for offline analysis instead.
            backtrace: Vec::new(),
        };
        // Best-effort: a writer failure must not stop the process from
        // terminating below.
        if let Ok(path) = writer::write_crash_report(&cfg, trigger, Some(exception_info as *mut _))
        {
            super::panic_hook::stash_last_report_path(path);
        }
    });
    EXCEPTION_EXECUTE_HANDLER
}

/// Extracts `(exception_code, fault_address, instruction_pointer,
/// exception_name)` from the raw `EXCEPTION_POINTERS`. x86_64 only —
/// `ContextRecord.Rip` does not exist on other architectures, and noriba
/// currently targets x86_64 exclusively.
unsafe fn extract_exception_info(
    ptr: *const EXCEPTION_POINTERS,
) -> (u32, Option<u64>, u64, String) {
    if ptr.is_null() {
        return (0, None, 0, "<null EXCEPTION_POINTERS>".to_string());
    }
    let ep = unsafe { &*ptr };
    let record = unsafe { &*ep.ExceptionRecord };
    let context = unsafe { &*ep.ContextRecord };

    let code = record.ExceptionCode.0 as u32;
    let name = exception_code_name(code);
    // EXCEPTION_ACCESS_VIOLATION's ExceptionInformation[1] is the fault
    // address (ExceptionInformation[0] is the read/write flag).
    let fault_addr = if code == 0xC0000005 {
        record.ExceptionInformation.get(1).map(|&v| v as u64)
    } else {
        None
    };
    let ip = context.Rip;
    (code, fault_addr, ip, name)
}

fn exception_code_name(code: u32) -> String {
    match code {
        0xC0000005 => "EXCEPTION_ACCESS_VIOLATION",
        0xC00000FD => "EXCEPTION_STACK_OVERFLOW",
        0xC000001D => "EXCEPTION_ILLEGAL_INSTRUCTION",
        0xC0000094 => "EXCEPTION_INT_DIVIDE_BY_ZERO",
        0xC0000096 => "EXCEPTION_PRIV_INSTRUCTION",
        _ => "<unknown>",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn install_seh_handler_compiles_and_returns() {
        // Just call install — subsequent tests may re-install fine.
        super::install_seh_handler();
    }

    #[test]
    fn exception_code_name_maps_known_codes() {
        assert_eq!(
            super::exception_code_name(0xC0000005),
            "EXCEPTION_ACCESS_VIOLATION"
        );
        assert_eq!(
            super::exception_code_name(0xC00000FD),
            "EXCEPTION_STACK_OVERFLOW"
        );
        assert_eq!(super::exception_code_name(0x0), "<unknown>");
    }
}
