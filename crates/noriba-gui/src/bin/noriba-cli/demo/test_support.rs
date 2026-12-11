//! Test doubles shared by the rehearsal's test modules (#370).

use std::cell::RefCell;
use std::collections::VecDeque;

use super::cli_ops::{CliOutput, CliRunner};

/// One scripted call: the expected args, the expected stdin and the answer.
pub(crate) type Call = (Vec<String>, Option<String>, CliOutput);

/// Expects an exact sequence of calls; panics on an unexpected one and checks it was drained.
pub(crate) struct FakeRunner {
    calls: RefCell<VecDeque<Call>>,
}

impl FakeRunner {
    pub(crate) fn new(calls: Vec<Call>) -> Self {
        Self {
            calls: RefCell::new(calls.into()),
        }
    }
}

impl CliRunner for FakeRunner {
    fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput {
        let (want_args, want_stdin, out) = self
            .calls
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected call: {args:?}"));
        assert_eq!(args, want_args.as_slice());
        assert_eq!(stdin, want_stdin.as_deref());
        out
    }
}

impl Drop for FakeRunner {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.calls.borrow().is_empty(), "scripted calls left over");
        }
    }
}

/// A path word that is not valid Unicode on this OS.
pub(crate) fn not_unicode() -> std::ffi::OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        // A lone high surrogate.
        std::ffi::OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xD800])
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![b'/', b'a', 0xff])
    }
}

/// Answers every call through a closure and records it, for loops whose
/// number of calls (for example the periodic `msg list`) is not fixed.
pub(crate) struct ScriptedRunner<F: Fn(&[String], Option<&str>) -> CliOutput> {
    answer: F,
    calls: RefCell<Vec<(Vec<String>, Option<String>)>>,
}

impl<F: Fn(&[String], Option<&str>) -> CliOutput> ScriptedRunner<F> {
    pub(crate) fn new(answer: F) -> Self {
        Self {
            answer,
            calls: RefCell::new(Vec::new()),
        }
    }

    /// Every call so far, in order.
    pub(crate) fn calls(&self) -> Vec<(Vec<String>, Option<String>)> {
        self.calls.borrow().clone()
    }
}

impl<F: Fn(&[String], Option<&str>) -> CliOutput> CliRunner for ScriptedRunner<F> {
    fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput {
        self.calls
            .borrow_mut()
            .push((args.to_vec(), stdin.map(str::to_string)));
        (self.answer)(args, stdin)
    }
}
