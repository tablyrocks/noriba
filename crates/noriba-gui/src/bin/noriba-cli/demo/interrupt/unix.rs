//! Unix side of `interrupt`: `sigaction` for SIGINT, SIGTERM and SIGHUP.
//!
//! The handler only loads a pointer and stores into an `AtomicBool`, which is
//! async-signal-safe. `cleaned` is unused here: a signal handler returns at
//! once and the entry's loop decides when to exit.

use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use libc::c_int;

/// The flag the handler sets: a `&'static AtomicBool` published by `install`
/// before any handler is registered.
static TARGET: AtomicPtr<AtomicBool> = AtomicPtr::new(std::ptr::null_mut());

extern "C" fn handler(_signal: c_int) {
    let target = TARGET.load(Ordering::SeqCst);
    if !target.is_null() {
        // SAFETY: `target` was stored from a `&'static AtomicBool` in
        // `install` and is never changed afterwards, so it is valid for the
        // life of the process; the store is async-signal-safe.
        unsafe { (*target).store(true, Ordering::SeqCst) };
    }
}

pub(super) fn install(flag: &'static AtomicBool, _cleaned: &'static AtomicBool) {
    TARGET.store(std::ptr::from_ref(flag).cast_mut(), Ordering::SeqCst);
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: `action` is fully initialised (zeroed, then the handler and
        // an empty mask) and `handler` is async-signal-safe (module docs). A
        // failed registration leaves the default behaviour (the signal ends
        // the process without cleanup); the result is ignored because nothing
        // useful can be done about it here.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as extern "C" fn(c_int) as libc::sighandler_t;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(sig, &action, std::ptr::null_mut());
        }
    }
}
