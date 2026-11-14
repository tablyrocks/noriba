//! The `WEBVIEW2_*` environment variables inherited from whatever launched
//! noriba change how a WebView2 environment is made
//! (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=...` would
//! open the profile that holds the user's logins to every program of the
//! user). They are set aside only while an environment is being made (and
//! while the runtime is probed), then put back as soon as its creation
//! completed. Terminals started in that window (hundreds of ms) do NOT get
//! `WEBVIEW2_*`: the child environment is copied from the process when the
//! command is built. Terminals started before or after do.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// How many creations are in flight, and the variables set aside.
struct State {
    depth: usize,
    saved: Vec<(OsString, OsString)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    depth: 0,
    saved: Vec::new(),
});

/// The `WEBVIEW2_*` entries of `vars` (Windows names are case-insensitive).
fn webview2_variables(
    vars: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.filter(|(name, _)| {
        name.to_string_lossy()
            .get(..9)
            .is_some_and(|p| p.eq_ignore_ascii_case("WEBVIEW2_"))
    })
    .collect()
}

/// One `begin`, to be ended exactly once: `Scrub::end` from the creation
/// handler and from the error path can both run and only the first counts,
/// so a second call can never put the variables back while another creation
/// is in flight.
#[derive(Clone)]
pub(in crate::platform::windows) struct Scrub(Arc<AtomicBool>);

impl Scrub {
    pub(in crate::platform::windows) fn end(&self) {
        if !self.0.swap(true, Ordering::AcqRel) {
            release();
        }
    }
}

/// Set the `WEBVIEW2_*` variables aside until the returned token is ended.
pub(in crate::platform::windows) fn begin() -> Scrub {
    set_aside();
    Scrub(Arc::new(AtomicBool::new(false)))
}

fn set_aside() {
    let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    st.depth += 1;
    for (name, value) in webview2_variables(std::env::vars_os()) {
        tracing::debug!(name = %name.to_string_lossy(), "webview: setting an inherited WebView2 variable aside");
        // SAFETY: `set_var` / `remove_var` are safe to call on Windows (the
        // process environment is guarded by the OS), and only this module
        // changes `WEBVIEW2_*` (serialised by `STATE`). A reader on another
        // thread sees a value either with or without it.
        unsafe { std::env::remove_var(&name) };
        st.saved.push((name, value));
    }
}

/// Put the variables back once the last creation in flight completed.
fn release() {
    let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    st.depth = st.depth.saturating_sub(1);
    if st.depth == 0 {
        for (name, value) in std::mem::take(&mut st.saved) {
            // SAFETY: as in `set_aside`.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_webview2_variables_are_picked_whatever_their_case() {
        let vars = [
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "webview2_user_data_folder",
            "WebView2_Release_Channel_Preference",
            "PATH",
            "WEBVIEW",
            "WEBVIEW2",
            "MY_WEBVIEW2_X",
        ]
        .map(|n| (OsString::from(n), OsString::from("x")));
        let got: Vec<OsString> = webview2_variables(vars.into_iter())
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(
            got,
            [
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "webview2_user_data_folder",
                "WebView2_Release_Channel_Preference"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn the_variables_are_gone_while_an_environment_is_made_and_back_after() {
        const NAME: &str = "WEBVIEW2_NORIBA_SCRUB_TEST_ONLY";
        // SAFETY: a name nothing else reads or writes.
        unsafe { std::env::set_var(NAME, "--remote-debugging-port=9222") };
        let first = begin();
        assert!(std::env::var_os(NAME).is_none(), "gone while it is made");
        let second = begin();
        second.end();
        second.end();
        assert!(
            std::env::var_os(NAME).is_none(),
            "still gone: another creation is in flight (a second end counts once)"
        );
        first.end();
        assert_eq!(
            std::env::var_os(NAME).as_deref(),
            Some(std::ffi::OsStr::new("--remote-debugging-port=9222")),
            "children spawned later keep the user's variable"
        );
        // SAFETY: as above.
        unsafe { std::env::remove_var(NAME) };
    }
}
