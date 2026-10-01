//! Main-thread AppKit tests (v0.4.18 spec §3.4 / §3.5). `harness = false`:
//! `noriba_gui::test_runner` gives libtest-compatible output, so
//! `cargo test` and `cargo xtask qa` treat this binary like any other.
//! On every OS but macOS the table is empty.

#[cfg(target_os = "macos")]
mod smoke;

use noriba_gui::test_runner::{self, MainThreadTest};

#[cfg(target_os = "macos")]
const TESTS: &[MainThreadTest] = &[test_runner::test(
    "smoke::runner_runs_on_the_main_thread",
    smoke::runner_runs_on_the_main_thread,
)];

#[cfg(not(target_os = "macos"))]
const TESTS: &[MainThreadTest] = &[];

#[cfg(target_os = "macos")]
fn main() {
    // Each test in its own autorelease pool: the previous harness's
    // AppKit objects are released before the next one is built.
    test_runner::run_wrapped(TESTS, |f| objc2::rc::autoreleasepool(|_| f()));
}

#[cfg(not(target_os = "macos"))]
fn main() {
    test_runner::run(TESTS);
}
