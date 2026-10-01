use objc2_foundation::MainThreadMarker;

pub fn runner_runs_on_the_main_thread() {
    assert!(
        MainThreadMarker::new().is_some(),
        "macos_events tests must run on the main thread"
    );
}
