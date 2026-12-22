//! Fatal-signal crash reports on unix (v0.5.0-mac.5a, spec §3-1).
//!
//! Catches SIGSEGV / SIGBUS / SIGILL / SIGFPE / SIGABRT / SIGTRAP (arm64
//! `brk` is SIGTRAP; an uncaught `NSException` ends in SIGABRT), writes a
//! `crash-{ISO8601}.json` report that deserializes as the ordinary
//! `CrashReport`, then chains to the previously installed handler (Rust
//! std's stack-overflow reporter) and finally re-raises with `SIG_DFL` so
//! the OS crash reporter still produces its `.ips` and the exit status is
//! signal-derived.
//!
//! Async-signal-safety: the handler never allocates, locks, runs serde,
//! touches `std::io` (errno is read via libc directly), or logs. It reads the `PreparedCrashContext`
//! (pre-rendered JSON fragments behind an `AtomicPtr`), formats the JSON
//! into a fixed stack buffer with [`SliceWriter`], and uses only
//! `clock_gettime` / `mkdir` / `open` / `write` / `close` / `unlink` /
//! `sigaction` / `raise`. No state snapshot (action history / PTY output)
//! is included, since collecting one needs locks. Rotation cannot run in the
//! handler either; `main_macos` rotates at the next startup
//! (`crash::rotate_reports_on_startup`), right after `detect_previous_crash`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use libc::{c_int, siginfo_t};
use noriba_config::crash_report::filename::{
    ISO8601_LEN, filename_body_fixed, format_iso8601_fixed,
};

use super::prepared::{PreparedCrashContext, load_prepared};

/// The fatal signals the handler reports.
pub const HANDLED_SIGNALS: [c_int; 6] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGILL,
    libc::SIGFPE,
    libc::SIGABRT,
    libc::SIGTRAP,
];

/// Stack buffer the report JSON is rendered into. A context with 16
/// monitors renders to well under 4 KiB (see the tests).
pub const REPORT_BUF_LEN: usize = 8 * 1024;
/// Stack buffer for `<reports_dir>/crash-<ts>.json\0`.
const PATH_BUF_LEN: usize = 1024;
/// `O_EXCL` collisions tolerated before giving up (each retry moves the
/// timestamp 1 ms forward so the name stays parseable by `list_pairs`).
const MAX_NAME_ATTEMPTS: u32 = 16;
/// Alternate signal stack for the installing thread, when it has none.
const ALT_STACK_LEN: usize = 128 * 1024;

/// What the handler knows about one signal, fed to [`render_signal_report`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalInfo {
    pub signal: i32,
    pub fault_address: Option<u64>,
    pub instruction_pointer: Option<u64>,
    /// `YYYY-MM-DDTHH:MM:SS.mmmZ`, the same value the file name encodes.
    pub timestamp: [u8; ISO8601_LEN],
}

/// `"SIGSEGV"` etc. for the handled signals, `"<unknown>"` otherwise
/// (same placeholder as the SEH filter's `exception_code_name`).
pub fn signal_name(sig: i32) -> &'static str {
    match sig {
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGBUS => "SIGBUS",
        libc::SIGILL => "SIGILL",
        libc::SIGFPE => "SIGFPE",
        libc::SIGABRT => "SIGABRT",
        libc::SIGTRAP => "SIGTRAP",
        _ => "<unknown>",
    }
}

/// Allocation-free writer over a byte slice. Once a write does not fit,
/// `overflowed` latches and every later write is dropped.
pub struct SliceWriter<'a> {
    buf: &'a mut [u8],
    len: usize,
    overflowed: bool,
}

impl<'a> SliceWriter<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self {
        Self {
            buf,
            len: 0,
            overflowed: false,
        }
    }

    pub fn bytes(&mut self, b: &[u8]) {
        if self.overflowed || self.buf.len() - self.len < b.len() {
            self.overflowed = true;
            return;
        }
        self.buf[self.len..self.len + b.len()].copy_from_slice(b);
        self.len += b.len();
    }

    pub fn u64(&mut self, mut v: u64) {
        let mut digits = [0u8; 20];
        let mut i = digits.len();
        loop {
            i -= 1;
            digits[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.bytes(&digits[i..]);
    }

    pub fn i64(&mut self, v: i64) {
        if v < 0 {
            self.bytes(b"-");
        }
        self.u64(v.unsigned_abs());
    }

    pub fn opt_u64(&mut self, v: Option<u64>) {
        match v {
            Some(v) => self.u64(v),
            None => self.bytes(b"null"),
        }
    }

    /// A JSON string literal: quotes, `\"` / `\\`, and `\u00XX` for
    /// control bytes. Non-ASCII UTF-8 passes through unchanged.
    pub fn json_str(&mut self, s: &str) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        self.bytes(b"\"");
        for &b in s.as_bytes() {
            match b {
                b'"' => self.bytes(b"\\\""),
                b'\\' => self.bytes(b"\\\\"),
                0x00..=0x1f => self.bytes(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    HEX[(b >> 4) as usize],
                    HEX[(b & 0xf) as usize],
                ]),
                _ => self.bytes(&[b]),
            }
        }
        self.bytes(b"\"");
    }

    /// Bytes written so far, or `None` if anything overflowed.
    pub fn finish(self) -> Option<usize> {
        (!self.overflowed).then_some(self.len)
    }
}

/// Renders one signal crash report into `buf` and returns its length, or 0
/// when it does not fit. Pure and allocation-free; the output parses as
/// `noriba_config::crash_report::CrashReport` (pinned by the tests).
pub fn render_signal_report(
    buf: &mut [u8],
    ctx: &PreparedCrashContext,
    info: &SignalInfo,
) -> usize {
    let mut w = SliceWriter::new(buf);
    w.bytes(b"{\"schema_version\":1,\"timestamp\":\"");
    w.bytes(&info.timestamp);
    w.bytes(b"\",\"noriba_version\":");
    w.bytes(ctx.noriba_version_json.as_bytes());
    w.bytes(b",\"rust_toolchain\":");
    w.bytes(ctx.rust_toolchain_json.as_bytes());
    w.bytes(b",\"trigger\":{\"kind\":\"signal\",\"signal\":");
    w.i64(info.signal as i64);
    w.bytes(b",\"signal_name\":");
    w.json_str(signal_name(info.signal));
    w.bytes(b",\"fault_address\":");
    w.opt_u64(info.fault_address);
    w.bytes(b",\"instruction_pointer\":");
    w.opt_u64(info.instruction_pointer);
    w.bytes(b",\"backtrace\":[]},\"system_env\":");
    w.bytes(ctx.system_env_json.as_bytes());
    w.bytes(b",\"state_snapshot\":null,\"minidump_filename\":null}\n");
    w.finish().unwrap_or(0)
}

/// Writes `<dir>/crash-<body>.json\0` into `buf`; `None` if it does not fit.
pub fn build_report_path(
    buf: &mut [u8],
    dir: &[u8],
    timestamp: &[u8; ISO8601_LEN],
) -> Option<usize> {
    let mut w = SliceWriter::new(buf);
    w.bytes(dir);
    if !dir.ends_with(b"/") {
        w.bytes(b"/");
    }
    w.bytes(b"crash-");
    w.bytes(&filename_body_fixed(timestamp));
    w.bytes(b".json\0");
    w.finish()
}

/// Allocation-free `mkdir -p`: creates `dir` and each missing ancestor
/// (EEXIST and other errors are ignored; the later `open` reports failure).
pub fn mkdir_all(dir: &[u8]) {
    let mut buf = [0u8; PATH_BUF_LEN];
    if dir.is_empty() || dir.len() >= buf.len() {
        return;
    }
    buf[..dir.len()].copy_from_slice(dir);
    for end in 1..=dir.len() {
        if end == dir.len() || dir[end] == b'/' {
            // `buf[end]` is the byte after the prefix; NUL-terminate there.
            let saved = buf[end];
            buf[end] = 0;
            // SAFETY: `buf[..=end]` is a NUL-terminated path prefix.
            unsafe { libc::mkdir(buf.as_ptr().cast(), 0o755) };
            buf[end] = saved;
        }
    }
}

/// `(secs, millis)` one millisecond later.
pub fn next_millisecond(secs: u64, millis: u32) -> (u64, u32) {
    if millis >= 999 {
        (secs + 1, 0)
    } else {
        (secs, millis + 1)
    }
}

// ---- Darwin arm64 `ucontext_t` (libc 0.2 does not define it for Apple) ----
//
// Mirrors <sys/_types/_ucontext.h> and <mach/arm/_structs.h>; offsets
// verified with clang on Darwin 25.3 (sizeof(ucontext_t) = 56,
// offsetof(uc_mcontext) = 48, offsetof(__darwin_mcontext64, __ss.__pc) = 272)
// and pinned by the layout tests below.

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[repr(C)]
pub(crate) struct DarwinUcontext {
    pub uc_onstack: c_int,
    pub uc_sigmask: libc::sigset_t,
    pub uc_stack: libc::stack_t,
    pub uc_link: *mut DarwinUcontext,
    pub uc_mcsize: usize,
    /// On Darwin this is a pointer, not an inline struct.
    pub uc_mcontext: *const DarwinMcontext64Head,
}

/// The leading `__es` (exception state) and `__ss` (thread state) of
/// `__darwin_mcontext64`; the NEON state that follows is never read.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[repr(C)]
pub(crate) struct DarwinMcontext64Head {
    pub es_far: u64,
    pub es_esr: u32,
    pub es_exception: u32,
    pub ss_x: [u64; 29],
    pub ss_fp: u64,
    pub ss_lr: u64,
    pub ss_sp: u64,
    pub ss_pc: u64,
    pub ss_cpsr: u32,
    pub ss_pad: u32,
}

/// The faulting pc from the handler's `ucontext` argument.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
unsafe fn instruction_pointer(uctx: *mut c_void) -> Option<u64> {
    let uc = uctx.cast::<DarwinUcontext>();
    if uc.is_null() {
        return None;
    }
    // SAFETY: the kernel passes a valid ucontext_t to SA_SIGINFO handlers.
    let mc = unsafe { (*uc).uc_mcontext };
    if mc.is_null() {
        return None;
    }
    // SAFETY: as above; uc_mcontext points at the thread's saved state.
    Some(unsafe { (*mc).ss_pc })
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
unsafe fn instruction_pointer(_uctx: *mut c_void) -> Option<u64> {
    None
}

/// `si_addr` for the hardware-fault signals; `None` for SIGABRT (a
/// software signal with no meaningful address) and a null `info`.
unsafe fn fault_address(sig: c_int, info: *mut siginfo_t) -> Option<u64> {
    if sig == libc::SIGABRT || info.is_null() {
        return None;
    }
    // SAFETY: the kernel passes a valid siginfo_t to SA_SIGINFO handlers.
    Some(unsafe { (*info).si_addr() } as u64)
}

/// Previous dispositions, indexed like [`HANDLED_SIGNALS`]. Written once
/// by `install_signal_handler` before any handler is registered.
struct PreviousActions([libc::sigaction; HANDLED_SIGNALS.len()]);

static PREVIOUS: AtomicPtr<PreviousActions> = AtomicPtr::new(std::ptr::null_mut());
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Installs the handler for every [`HANDLED_SIGNALS`] entry (idempotent).
/// Call after `crash::apply_settings`, like the Windows SEH filter; a
/// signal before the first `refresh_prepared_context` only chains.
pub fn install_signal_handler() {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    ensure_alt_stack();
    // SAFETY: zeroed `sigaction`s are valid out-params for sigaction(2).
    let mut previous: PreviousActions = PreviousActions(unsafe { std::mem::zeroed() });
    let handler: extern "C" fn(c_int, *mut siginfo_t, *mut c_void) = handle_fatal_signal;
    for (i, &sig) in HANDLED_SIGNALS.iter().enumerate() {
        // SAFETY: querying the current disposition only.
        unsafe { libc::sigaction(sig, std::ptr::null(), &mut previous.0[i]) };
    }
    PREVIOUS.store(Box::into_raw(Box::new(previous)), Ordering::Release);
    for &sig in HANDLED_SIGNALS.iter() {
        // SAFETY: `action` is fully initialised; the handler is
        // async-signal-safe (module docs).
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(sig, &action, std::ptr::null_mut());
        }
    }
}

/// Gives the calling thread an alternate signal stack when it has none
/// (Rust std already installs one on the main thread and on the threads it
/// spawns), so a stack overflow can still run the handler.
fn ensure_alt_stack() {
    // SAFETY: querying the current alternate stack only.
    let mut current: libc::stack_t = unsafe { std::mem::zeroed() };
    if unsafe { libc::sigaltstack(std::ptr::null(), &mut current) } != 0 {
        return;
    }
    if current.ss_flags & libc::SS_DISABLE == 0 {
        return;
    }
    let stack: &'static mut [u8] = Box::leak(vec![0u8; ALT_STACK_LEN].into_boxed_slice());
    let alt = libc::stack_t {
        ss_sp: stack.as_mut_ptr().cast(),
        ss_size: stack.len(),
        ss_flags: 0,
    };
    // SAFETY: `alt` describes a leaked, never-freed buffer.
    unsafe { libc::sigaltstack(&alt, std::ptr::null_mut()) };
}

extern "C" fn handle_fatal_signal(sig: c_int, info: *mut siginfo_t, uctx: *mut c_void) {
    // 1 crash -> 1 report: a panic hook / SEH filter that already started
    // (e.g. panic -> abort) owns the report; only chain in that case.
    if super::claim_crash_in_progress()
        && let Some(ctx) = load_prepared()
        && ctx.enabled
    {
        // SAFETY: `info` / `uctx` come straight from the kernel.
        let (fault, pc) = unsafe { (fault_address(sig, info), instruction_pointer(uctx)) };
        write_signal_report(ctx, sig, fault, pc);
    }
    // SAFETY: re-dispatching the same kernel-provided arguments.
    unsafe {
        chain_to_previous(sig, info, uctx);
        reset_default_and_raise(sig);
    }
}

fn write_signal_report(
    ctx: &PreparedCrashContext,
    sig: c_int,
    fault: Option<u64>,
    pc: Option<u64>,
) {
    let (mut secs, mut millis) = now_realtime();
    mkdir_all(ctx.reports_dir.as_bytes());
    let mut path = [0u8; PATH_BUF_LEN];
    for _ in 0..MAX_NAME_ATTEMPTS {
        let info = SignalInfo {
            signal: sig,
            fault_address: fault,
            instruction_pointer: pc,
            timestamp: format_iso8601_fixed(secs, millis),
        };
        if build_report_path(&mut path, ctx.reports_dir.as_bytes(), &info.timestamp).is_none() {
            return;
        }
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC;
        // SAFETY: `path` is NUL-terminated by `build_report_path`.
        let fd = unsafe { libc::open(path.as_ptr().cast(), flags, 0o644 as libc::c_uint) };
        if fd >= 0 {
            let mut buf = [0u8; REPORT_BUF_LEN];
            let len = render_signal_report(&mut buf, ctx, &info);
            let complete = len > 0 && write_all(fd, &buf[..len]);
            // SAFETY: `fd` is ours; `path` is still NUL-terminated.
            unsafe {
                libc::close(fd);
                if !complete {
                    libc::unlink(path.as_ptr().cast());
                }
            }
            return;
        }
        if errno() != libc::EEXIST {
            return;
        }
        (secs, millis) = next_millisecond(secs, millis);
    }
}

/// The calling thread's `errno`, read straight from libc (no `std::io`).
#[cfg(target_os = "macos")]
fn errno() -> c_int {
    // SAFETY: `__error` returns the thread-local errno slot.
    unsafe { *libc::__error() }
}

/// The calling thread's `errno`, read straight from libc (no `std::io`).
#[cfg(not(target_os = "macos"))]
fn errno() -> c_int {
    // SAFETY: `__errno_location` returns the thread-local errno slot.
    unsafe { *libc::__errno_location() }
}

fn write_all(fd: c_int, mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        // SAFETY: `bytes` is a valid readable slice.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            return false;
        }
        bytes = &bytes[n as usize..];
    }
    true
}

/// `CLOCK_REALTIME` as `(secs, millis)`; the epoch on failure.
fn now_realtime() -> (u64, u32) {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid out-param; clock_gettime is async-signal-safe.
    if unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) } != 0 || ts.tv_sec < 0 {
        return (0, 0);
    }
    (ts.tv_sec as u64, (ts.tv_nsec / 1_000_000) as u32)
}

/// Calls the disposition that was installed before ours, if it is a real
/// handler (not `SIG_DFL` / `SIG_IGN`).
unsafe fn chain_to_previous(sig: c_int, info: *mut siginfo_t, uctx: *mut c_void) {
    let Some(previous) = (unsafe { PREVIOUS.load(Ordering::Acquire).as_ref() }) else {
        return;
    };
    let Some(i) = HANDLED_SIGNALS.iter().position(|&s| s == sig) else {
        return;
    };
    let prev = &previous.0[i];
    if prev.sa_sigaction == libc::SIG_DFL || prev.sa_sigaction == libc::SIG_IGN {
        return;
    }
    if prev.sa_flags & libc::SA_SIGINFO != 0 {
        // SAFETY: SA_SIGINFO means sa_sigaction holds a 3-argument handler.
        let f: extern "C" fn(c_int, *mut siginfo_t, *mut c_void) =
            unsafe { std::mem::transmute(prev.sa_sigaction) };
        f(sig, info, uctx);
    } else {
        // SAFETY: without SA_SIGINFO it is a plain `void (*)(int)`.
        let f: extern "C" fn(c_int) = unsafe { std::mem::transmute(prev.sa_sigaction) };
        f(sig);
    }
}

/// Restores `SIG_DFL` and re-raises, so the process dies from `sig` itself
/// (the OS writes its `.ips`; the parent sees a signal exit status). The
/// raised signal stays pending until this handler returns.
unsafe fn reset_default_and_raise(sig: c_int) {
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = libc::SIG_DFL;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(sig, &action, std::ptr::null_mut());
        libc::raise(sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash::prepared::tests::{sample_cfg, sample_env};
    use noriba_config::crash_report::{CrashReport, TriggerKind};

    const TS: [u8; ISO8601_LEN] = *b"2026-09-29T10:11:12.345Z";

    fn render(ctx: &PreparedCrashContext, info: &SignalInfo) -> CrashReport {
        let mut buf = [0u8; REPORT_BUF_LEN];
        let len = render_signal_report(&mut buf, ctx, info);
        assert!(len > 0, "report did not fit");
        let json = std::str::from_utf8(&buf[..len]).unwrap();
        serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"))
    }

    #[test]
    fn render_signal_report_round_trips_as_crash_report() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(2));
        let info = SignalInfo {
            signal: libc::SIGSEGV,
            fault_address: Some(0),
            instruction_pointer: Some(0x1_0000_4a2c),
            timestamp: TS,
        };
        let expected = CrashReport {
            schema_version: 1,
            timestamp: "2026-09-29T10:11:12.345Z".into(),
            noriba_version: env!("CARGO_PKG_VERSION").into(),
            rust_toolchain: option_env!("RUSTC_VERSION").unwrap_or("unknown").into(),
            trigger: TriggerKind::Signal {
                signal: libc::SIGSEGV,
                signal_name: "SIGSEGV".into(),
                fault_address: Some(0),
                instruction_pointer: Some(0x1_0000_4a2c),
                backtrace: Vec::new(),
            },
            system_env: sample_env(2),
            state_snapshot: None,
            minidump_filename: None,
        };
        assert_eq!(render(&ctx, &info), expected);
    }

    #[test]
    fn render_signal_report_writes_null_for_missing_addresses() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(0));
        let info = SignalInfo {
            signal: libc::SIGABRT,
            fault_address: None,
            instruction_pointer: None,
            timestamp: TS,
        };
        let report = render(&ctx, &info);
        assert_eq!(
            report.trigger,
            TriggerKind::Signal {
                signal: libc::SIGABRT,
                signal_name: "SIGABRT".into(),
                fault_address: None,
                instruction_pointer: None,
                backtrace: Vec::new(),
            }
        );
    }

    #[test]
    fn render_signal_report_handles_u64_max_addresses() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(0));
        let info = SignalInfo {
            signal: libc::SIGBUS,
            fault_address: Some(u64::MAX),
            instruction_pointer: Some(u64::MAX - 1),
            timestamp: TS,
        };
        match render(&ctx, &info).trigger {
            TriggerKind::Signal {
                fault_address,
                instruction_pointer,
                ..
            } => {
                assert_eq!(fault_address, Some(u64::MAX));
                assert_eq!(instruction_pointer, Some(u64::MAX - 1));
            }
            other => panic!("unexpected trigger {other:?}"),
        }
    }

    #[test]
    fn render_signal_report_returns_zero_when_the_buffer_is_too_small() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(1));
        let info = SignalInfo {
            signal: libc::SIGSEGV,
            fault_address: None,
            instruction_pointer: None,
            timestamp: TS,
        };
        let mut small = [0u8; 64];
        assert_eq!(render_signal_report(&mut small, &ctx, &info), 0);
    }

    #[test]
    fn sixteen_monitors_fit_in_the_report_buffer() {
        let ctx = PreparedCrashContext::new(&sample_cfg("/tmp/r"), sample_env(16));
        let info = SignalInfo {
            signal: libc::SIGSEGV,
            fault_address: Some(1),
            instruction_pointer: Some(2),
            timestamp: TS,
        };
        let mut buf = [0u8; REPORT_BUF_LEN];
        let len = render_signal_report(&mut buf, &ctx, &info);
        assert!(len > 0 && len < REPORT_BUF_LEN / 2, "len = {len}");
    }

    #[test]
    fn json_str_escapes_quotes_backslashes_and_controls() {
        let mut buf = [0u8; 64];
        let mut w = SliceWriter::new(&mut buf);
        w.json_str("a\"b\\c\nd\u{1}é");
        let len = w.finish().unwrap();
        let back: String = serde_json::from_slice(&buf[..len]).unwrap();
        assert_eq!(back, "a\"b\\c\nd\u{1}é");
    }

    #[test]
    fn slice_writer_numbers_match_std_formatting() {
        for v in [0u64, 7, 10, 1234567890, u64::MAX] {
            let mut buf = [0u8; 32];
            let mut w = SliceWriter::new(&mut buf);
            w.u64(v);
            let len = w.finish().unwrap();
            assert_eq!(std::str::from_utf8(&buf[..len]).unwrap(), v.to_string());
        }
        for v in [-11i64, 0, 11, i64::MIN] {
            let mut buf = [0u8; 32];
            let mut w = SliceWriter::new(&mut buf);
            w.i64(v);
            let len = w.finish().unwrap();
            assert_eq!(std::str::from_utf8(&buf[..len]).unwrap(), v.to_string());
        }
    }

    #[test]
    fn signal_name_maps_every_handled_signal() {
        let names: Vec<_> = HANDLED_SIGNALS.iter().map(|&s| signal_name(s)).collect();
        assert_eq!(
            names,
            [
                "SIGSEGV", "SIGBUS", "SIGILL", "SIGFPE", "SIGABRT", "SIGTRAP"
            ]
        );
        assert_eq!(signal_name(libc::SIGTERM), "<unknown>");
    }

    #[test]
    fn build_report_path_matches_the_writer_file_name() {
        let mut buf = [0u8; PATH_BUF_LEN];
        let len = build_report_path(&mut buf, b"/tmp/reports", &TS).unwrap();
        assert_eq!(
            &buf[..len],
            b"/tmp/reports/crash-2026-09-29T10-11-12-345Z.json\0"
        );
        let len = build_report_path(&mut buf, b"/tmp/reports/", &TS).unwrap();
        assert_eq!(
            &buf[..len],
            b"/tmp/reports/crash-2026-09-29T10-11-12-345Z.json\0"
        );
        let long = [b'a'; PATH_BUF_LEN];
        assert!(build_report_path(&mut buf, &long, &TS).is_none());
    }

    /// Review Focus: `reports_dir` comes from `noriba-dirs` and may hold
    /// multibyte UTF-8 (a Japanese account name). Its bytes are copied
    /// verbatim — never re-encoded, escaped or cut mid-character.
    #[test]
    fn build_report_path_is_byte_exact_for_a_multibyte_dir() {
        let dir = "/Users/洋一郎/Library/Application Support/noriba/crash-reports";
        let mut buf = [0u8; PATH_BUF_LEN];
        let len = build_report_path(&mut buf, dir.as_bytes(), &TS).expect("fits");
        let expected = format!("{dir}/crash-2026-09-29T10-11-12-345Z.json\0");
        assert_eq!(&buf[..len], expected.as_bytes());
        let with_slash = format!("{dir}/");
        let len = build_report_path(&mut buf, with_slash.as_bytes(), &TS).expect("fits");
        assert_eq!(&buf[..len], expected.as_bytes());
    }

    /// The fit boundary: exactly `PATH_BUF_LEN` bytes (NUL included) fits,
    /// one more byte is `None` — never a truncated path — also when the
    /// cut would land inside a multibyte character.
    #[test]
    fn build_report_path_is_none_once_the_path_exceeds_the_buffer() {
        const NAME: &[u8] = b"/crash-2026-09-29T10-11-12-345Z.json\0";
        let fit = PATH_BUF_LEN - NAME.len();
        let mut dir = "/Users/洋一郎/".as_bytes().to_vec();
        dir.resize(fit, b'a');
        let mut buf = [0u8; PATH_BUF_LEN];
        assert_eq!(build_report_path(&mut buf, &dir, &TS), Some(PATH_BUF_LEN));
        assert!(buf.ends_with(NAME));

        dir.push(b'a');
        assert_eq!(build_report_path(&mut buf, &dir, &TS), None);

        // Overflow by a multibyte tail: the last character (`洋`, 3 bytes)
        // straddles the limit.
        let mut dir = b"/Users/".to_vec();
        dir.resize(fit - 2, b'a');
        dir.extend_from_slice("洋".as_bytes());
        assert_eq!(dir.len(), fit + 1);
        assert_eq!(build_report_path(&mut buf, &dir, &TS), None);
    }

    /// Review Focus: when the report path cannot fit, the handler body
    /// opens nothing and writes nothing, and simply returns — so
    /// `handle_fatal_signal` still runs its unconditional
    /// `chain_to_previous` + `reset_default_and_raise` tail (exercised end
    /// to end by `crash_signal_unix::an_unfittable_reports_dir_writes_nothing_and_still_dies_by_the_signal`).
    #[test]
    fn write_signal_report_writes_nothing_when_the_path_does_not_fit() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = too_long_reports_dir(tmp.path());
        let ctx = PreparedCrashContext::new(&sample_cfg(&dir), sample_env(0));
        write_signal_report(&ctx, libc::SIGSEGV, Some(0), None);
        // `mkdir_all` still ran (the dir itself is short enough) ...
        assert!(std::path::Path::new(&dir).is_dir());
        // ... but no report — not even an empty or partial file — exists.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    /// A reports dir under `base` that `mkdir_all` can create (shorter than
    /// `PATH_BUF_LEN`, every component under NAME_MAX) but whose report path
    /// does not fit in `PATH_BUF_LEN`.
    fn too_long_reports_dir(base: &std::path::Path) -> String {
        let mut dir = base.to_str().expect("utf-8 temp dir").to_owned();
        let target = PATH_BUF_LEN - 16;
        while dir.len() < target {
            let k = (target - dir.len() - 1).clamp(1, 200);
            dir.push('/');
            dir.push_str(&"d".repeat(k));
        }
        assert!(
            dir.len() < PATH_BUF_LEN && dir.len() + 37 > PATH_BUF_LEN,
            "len {}",
            dir.len()
        );
        dir
    }

    #[test]
    fn mkdir_all_creates_missing_ancestors() {
        use std::os::unix::ffi::OsStrExt as _;
        let tmp = tempfile::TempDir::new().unwrap();
        let deep = tmp.path().join("a").join("b c").join("crash-reports");
        mkdir_all(deep.as_os_str().as_bytes());
        assert!(deep.is_dir());
        // Idempotent, and a trailing slash is fine.
        let mut with_slash = deep.as_os_str().as_bytes().to_vec();
        with_slash.push(b'/');
        mkdir_all(&with_slash);
        assert!(deep.is_dir());
    }

    #[test]
    fn next_millisecond_carries_into_seconds() {
        assert_eq!(next_millisecond(5, 998), (5, 999));
        assert_eq!(next_millisecond(5, 999), (6, 0));
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn darwin_ucontext_layout_matches_the_sdk_headers() {
        assert_eq!(std::mem::size_of::<DarwinUcontext>(), 56);
        assert_eq!(std::mem::offset_of!(DarwinUcontext, uc_mcontext), 48);
        assert_eq!(std::mem::offset_of!(DarwinMcontext64Head, ss_pc), 272);
    }
}
