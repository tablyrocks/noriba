//! The `WEBVIEW2_*` environment variables inherited from whatever launched
//! noriba change how a WebView2 environment is made
//! (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=...` would
//! open the profile that holds the user's logins to every program of the
//! user). They are taken out of the process while an environment is being
//! made, and put back as soon as its creation completed, so terminals that
//! start meanwhile and later keep the variables the user gave them.

use std::ffi::OsString;
use std::sync::{Mutex, PoisonError};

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

/// Set the `WEBVIEW2_*` variables aside. Every `begin` needs one `end`.
pub(in crate::platform::windows) fn begin() {
    let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    st.depth += 1;
    for (name, value) in webview2_variables(std::env::vars_os()) {
        tracing::debug!(name = %name.to_string_lossy(), "webview: setting an inherited WebView2 variable aside");
        // SAFETY: the process environment is only touched under `STATE`; no
        // other code of noriba reads or writes `WEBVIEW2_*`, and the only
        // concurrent readers are children being spawned, which read a
        // consistent set (either with or without them).
        unsafe { std::env::remove_var(&name) };
        st.saved.push((name, value));
    }
}

/// Put the variables back once the last creation in flight completed.
pub(in crate::platform::windows) fn end() {
    let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    st.depth = st.depth.saturating_sub(1);
    if st.depth == 0 {
        for (name, value) in std::mem::take(&mut st.saved) {
            // SAFETY: as in `begin`.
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
        begin();
        assert!(std::env::var_os(NAME).is_none(), "gone while it is made");
        begin();
        end();
        assert!(
            std::env::var_os(NAME).is_none(),
            "still gone: another creation is in flight"
        );
        end();
        assert_eq!(
            std::env::var_os(NAME).as_deref(),
            Some(std::ffi::OsStr::new("--remote-debugging-port=9222")),
            "children spawned later keep the user's variable"
        );
        // SAFETY: as above.
        unsafe { std::env::remove_var(NAME) };
    }
}
