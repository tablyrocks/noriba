//! What `noriba-cli msg send` prints and exits with once noriba has answered, or has not (spec 5.3).
//!
//! Exit code 3 means "delivery uncertain": the message may or may not have arrived, so a caller must not
//! resend it blindly. It is given for a single target whose frame may have left, for `--all` with at least one
//! such target, and for a request that was written to noriba but got no answer.

use noriba_viewer::protocol::{
    IpcResponse, NOT_RESPONDING, SANDBOX_HINT, TargetState, decode_response,
};

use crate::ipc::RoundTripError;

/// The exit code of an uncertain delivery.
pub(crate) const EXIT_UNCERTAIN: u8 = 3;

/// The text and exit code of a finished `msg send`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Verdict {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

/// The verdict of noriba's answer to a `msg send`.
pub(crate) fn send_verdict(resp: &IpcResponse) -> Verdict {
    let uncertain = resp
        .targets
        .iter()
        .any(|t| t.state == TargetState::Uncertain);
    if resp.ok {
        // `--all`: the summary line names the uncertain hosts; any of them makes the exit code 3.
        return Verdict {
            stdout: resp
                .data
                .as_ref()
                .map_or_else(String::new, |d| format!("{d}\n")),
            stderr: String::new(),
            code: if uncertain { EXIT_UNCERTAIN } else { 0 },
        };
    }
    let error = resp.error.as_deref().unwrap_or("refused");
    // noriba took the request and then did not answer: whether the message went out is not known.
    if error == NOT_RESPONDING {
        return no_reply_verdict(error);
    }
    Verdict {
        stdout: String::new(),
        stderr: format!("noriba-cli: {error}\n"),
        code: if uncertain { EXIT_UNCERTAIN } else { 1 },
    }
}

/// The verdict of a `msg send` whose request was written but whose answer never came (`why` is the I/O error).
pub(crate) fn no_reply_verdict(why: &str) -> Verdict {
    Verdict {
        stdout: String::new(),
        stderr: format!(
            "noriba-cli: delivery uncertain: noriba did not answer after the message was sent ({why}); it may or may not have arrived\n"
        ),
        code: EXIT_UNCERTAIN,
    }
}

/// What the CLI does with the result of the round trip to noriba.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// Print this and exit: a `msg send` answered or lost, or any command that could not reach noriba.
    Done(Verdict),
    /// A non-`msg send` command's answer line, still to be read by the caller.
    Answer(String),
}

/// One decision for every way a round trip can end (spec 5.3: a `msg send` whose request was written and got
/// no usable answer is uncertain, exit 3, and is never resent).
pub(crate) fn settle(result: Result<String, RoundTripError>, is_msg_send: bool) -> Settled {
    match result {
        Ok(answer) if !is_msg_send => Settled::Answer(answer),
        Ok(answer) => Settled::Done(match decode_response(answer.trim_end()) {
            Ok(r) => send_verdict(&r),
            // An answer that cannot be read says nothing about whether the message went out.
            Err(e) => no_reply_verdict(&format!("corrupted response: {e}")),
        }),
        Err(RoundTripError::NoReply(e)) if is_msg_send => {
            Settled::Done(no_reply_verdict(&e.to_string()))
        }
        // A permission error before the request was written is what an agent's sandbox looks like from here
        // (#444): say so, and name the guide. Nothing else changes.
        Err(RoundTripError::NotWritten(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            Settled::Done(Verdict {
                stdout: String::new(),
                stderr: format!(
                    "noriba-cli: cannot communicate with noriba: {e}\n{SANDBOX_HINT}\n"
                ),
                code: 1,
            })
        }
        Err(RoundTripError::NotWritten(e) | RoundTripError::NoReply(e)) => Settled::Done(Verdict {
            stdout: String::new(),
            stderr: format!("noriba-cli: cannot communicate with noriba: {e}\n"),
            code: 1,
        }),
    }
}

#[cfg(test)]
mod tests;
