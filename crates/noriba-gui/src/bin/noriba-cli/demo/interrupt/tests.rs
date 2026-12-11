use super::*;

#[cfg(windows)]
mod windows_events {
    use super::super::windows::{CLOSE_WAIT, handle_event};
    use ::windows::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    const WAIT: Duration = Duration::from_millis(150);
    /// Long enough that returning before it is over cannot be a scheduling accident.
    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn ctrl_c_and_ctrl_break_set_the_flag_and_return_at_once() {
        for event in [CTRL_C_EVENT, CTRL_BREAK_EVENT] {
            let (flag, cleaned) = (AtomicBool::new(false), AtomicBool::new(false));
            let started = Instant::now();
            assert!(handle_event(event, &flag, &cleaned, LONG), "{event}");
            assert!(flag.load(Ordering::SeqCst), "{event}");
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "{event} waited for the cleanup"
            );
        }
    }

    #[test]
    fn close_logoff_and_shutdown_wait_for_the_cleanup_signal_up_to_the_limit() {
        for event in [CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT] {
            let (flag, cleaned) = (AtomicBool::new(false), AtomicBool::new(false));
            let started = Instant::now();
            assert!(handle_event(event, &flag, &cleaned, WAIT), "{event}");
            assert!(flag.load(Ordering::SeqCst), "{event}");
            assert!(started.elapsed() >= WAIT, "{event} did not wait");
        }
    }

    #[test]
    fn a_close_event_returns_as_soon_as_the_cleanup_is_signalled() {
        let (flag, cleaned) = (AtomicBool::new(false), AtomicBool::new(true));
        let started = Instant::now();
        assert!(handle_event(
            CTRL_CLOSE_EVENT,
            &flag,
            &cleaned,
            Duration::from_secs(5)
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(flag.load(Ordering::SeqCst));
    }

    #[test]
    fn the_close_wait_is_below_the_limit_windows_ends_the_process_at() {
        // Windows ends the process about 5 s after a close event, handler or not.
        assert!(CLOSE_WAIT < Duration::from_secs(5), "{CLOSE_WAIT:?}");
        assert!(CLOSE_WAIT >= Duration::from_secs(1), "{CLOSE_WAIT:?}");
    }

    #[test]
    fn a_cleanup_signalled_from_another_thread_ends_the_wait_well_before_the_limit() {
        let (flag, cleaned) = (AtomicBool::new(false), AtomicBool::new(false));
        let pause = Duration::from_millis(100);
        let started = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(pause);
                cleaned.store(true, Ordering::SeqCst);
            });
            assert!(handle_event(CTRL_CLOSE_EVENT, &flag, &cleaned, CLOSE_WAIT));
        });
        let took = started.elapsed();
        // It waited for the signal, and did not sit out the whole limit.
        assert!(took >= pause, "{took:?}");
        assert!(took < CLOSE_WAIT / 2, "{took:?}");
    }

    #[test]
    fn an_event_it_does_not_know_is_left_to_the_next_handler() {
        let (flag, cleaned) = (AtomicBool::new(false), AtomicBool::new(false));
        assert!(!handle_event(99, &flag, &cleaned, WAIT));
        assert!(!flag.load(Ordering::SeqCst));
    }
}

#[cfg(unix)]
#[test]
fn a_raised_sigint_sets_the_flag_instead_of_ending_the_process() {
    let flag = install_interrupt_flag();
    flag.store(false, Ordering::SeqCst);
    // SAFETY: raise(3) has no preconditions; the handler is installed above,
    // so the signal sets the flag and does not end the test process.
    assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
    assert!(flag.load(Ordering::SeqCst));
    flag.store(false, Ordering::SeqCst);
}

// Installs the real handler in the test binary: a Ctrl+C typed on `cargo test`
// then sets a flag nobody reads and the test run goes on to its end.
#[test]
fn installing_twice_gives_the_same_flag() {
    assert!(std::ptr::eq(
        install_interrupt_flag(),
        install_interrupt_flag()
    ));
}
