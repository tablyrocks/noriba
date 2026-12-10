//! What a `msg send` came to (spec 5.3 "配送の結果"): the per-destination outcomes of a plan, and the words the
//! IPC answer uses for them.
//!
//! `SendOutcome` is three-valued. `NotSent` means no byte of the body left, so another candidate or a #40
//! retry may try. `Unknown` means the frame may have left, so a single-target send stops there and says it
//! cannot tell; `--all` goes on with the other destinations and reports each. `Written` is a whole frame.

use std::fmt;
use std::time::SystemTime;

use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_viewer::protocol::{TargetOutcome, TargetState};

use super::net_send::Destination;
use crate::messaging::status_view::route_reason;

/// One destination of a plan and what its attempt came to.
#[derive(Debug, Clone)]
pub struct Attempt {
    pub dest: Destination,
    pub outcome: SendOutcome,
}

/// The attempts of one `deliver_plan`, in the order they were made. A destination the plan never reached (a
/// delivery that ended it, an uncertain one, the budget) has no attempt.
#[derive(Debug, Clone, Default)]
pub struct PlanReport {
    pub attempts: Vec<Attempt>,
}

impl PlanReport {
    /// How many destinations took the whole frame.
    pub fn written(&self) -> usize {
        self.attempts
            .iter()
            .filter(|a| a.outcome == SendOutcome::Written)
            .count()
    }

    /// The destinations whose frame may or may not have arrived, in attempt order.
    pub fn uncertain(&self) -> Vec<&Destination> {
        self.attempts
            .iter()
            .filter(|a| a.outcome == SendOutcome::Unknown)
            .map(|a| &a.dest)
            .collect()
    }

    /// The first destination whose address is paused after an authentication failure.
    pub fn paused(&self) -> Option<&Destination> {
        self.attempts
            .iter()
            .find(|a| a.outcome == SendOutcome::NotSent(NotSentReason::Paused))
            .map(|a| &a.dest)
    }

    /// The per-destination results of the IPC answer, in attempt order. A paused address's reason is the time it
    /// resumes (`paused_until` looks it up for a destination), a refused route's is its words (N4).
    pub fn targets(
        &self,
        paused_until: impl Fn(&Destination) -> Option<SystemTime>,
    ) -> Vec<TargetOutcome> {
        self.attempts
            .iter()
            .map(|a| {
                let (state, reason) = match a.outcome {
                    SendOutcome::Written => (TargetState::Written, None),
                    SendOutcome::Unknown => (TargetState::Uncertain, None),
                    SendOutcome::NotSent(NotSentReason::Paused) => {
                        (TargetState::NotSent, paused_until(&a.dest).map(paused_text))
                    }
                    SendOutcome::NotSent(NotSentReason::Route(why)) => {
                        (TargetState::NotSent, Some(route_reason(why).to_string()))
                    }
                    SendOutcome::NotSent(_) => (TargetState::NotSent, None),
                };
                TargetOutcome {
                    host: a.dest.host.clone(),
                    state,
                    reason,
                }
            })
            .collect()
    }
}

/// What a `msg send` came to: the result the CLI text is made from, and the per-destination results that go
/// beside it in the IPC answer.
#[derive(Debug, Clone)]
pub struct SendAnswer {
    pub result: Result<SendReport, SendFailure>,
    pub targets: Vec<TargetOutcome>,
}

impl SendAnswer {
    /// A failure with no destination results (nothing was tried).
    pub fn failed(failure: SendFailure) -> Self {
        Self::failed_with(failure, Vec::new())
    }

    pub fn failed_with(failure: SendFailure, targets: Vec<TargetOutcome>) -> Self {
        Self {
            result: Err(failure),
            targets,
        }
    }

    pub fn reported(report: SendReport, targets: Vec<TargetOutcome>) -> Self {
        Self {
            result: Ok(report),
            targets,
        }
    }
}

/// The reason of a paused address: the CLI shows it after `failed to send message: ` and a per-destination
/// result carries it alone.
pub fn paused_text(until: SystemTime) -> String {
    format!(
        "address paused after an authentication failure; retrying after {}",
        local_hhmm(until)
    )
}

/// A send that delivered to at least one terminal, or may have (`--all` reports both counts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReport {
    pub written: usize,
    /// The hosts of the destinations whose delivery is uncertain, each once, in attempt order.
    pub uncertain_hosts: Vec<String>,
    /// How many destinations are uncertain (a host may hold several).
    pub uncertain: usize,
}

/// Why a send did not deliver anything the caller can rely on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFailure {
    /// The message does not fit one frame.
    TooLarge(usize),
    /// The messaging host is being dropped.
    ShuttingDown,
    /// No destination matched (nobody joined, a wrong role or id, an ambiguous prefix).
    NoDestination,
    /// Destinations were found and none took the message. `paused_until` is the resume time of the first
    /// destination that was not tried because its address is paused.
    NotDelivered { paused_until: Option<SystemTime> },
    /// A single-target send's frame may have left and the connection broke: the message may or may not have
    /// arrived, and nothing else was tried.
    Uncertain { host: String },
}

/// `HH:MM` of `at` on this PC's clock (local time, the zone in force at `at`).
pub fn local_hhmm(at: SystemTime) -> String {
    let secs = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    hhmm(secs + utc_offset_secs(secs))
}

/// `HH:MM` of a count of seconds since midnight UTC of the epoch day, shifted by the caller to local time.
pub fn hhmm(local_secs: i64) -> String {
    let day = local_secs.rem_euclid(86_400);
    format!("{:02}:{:02}", day / 3600, day % 3600 / 60)
}

#[cfg(unix)]
fn utc_offset_secs(unix_secs: i64) -> i64 {
    // SAFETY: `localtime_r` writes only into the `tm` we pass and reads the `time_t` we pass.
    unsafe {
        let t: libc::time_t = unix_secs as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff as i64
    }
}

#[cfg(windows)]
fn utc_offset_secs(unix_secs: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // FILETIME counts 100 ns from 1601-01-01; the Unix epoch is 11 644 473 600 s later.
    let ticks = ((unix_secs + 11_644_473_600).max(0) as u64) * 10_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: both calls read their inputs and write only the `SYSTEMTIME` we pass.
    let ok = unsafe {
        FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    if !ok {
        return 0;
    }
    let minutes = |t: &SYSTEMTIME| i64::from(t.wHour) * 60 + i64::from(t.wMinute);
    // The two clocks are at most a day apart: fold the difference into (-12 h, 12 h].
    let mut diff = minutes(&local) - minutes(&utc);
    if diff > 12 * 60 {
        diff -= 24 * 60;
    } else if diff <= -12 * 60 {
        diff += 24 * 60;
    }
    diff * 60
}

impl fmt::Display for SendFailure {
    /// The text after `noriba-cli: ` for a failed send. `Uncertain` has no `failed to send message:` prefix: it
    /// is not a failure but "we cannot tell" (spec 5.3).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(max) => write!(
                f,
                "failed to send message: message too large to send (an encoded message is at most {max} bytes)"
            ),
            Self::ShuttingDown => {
                f.write_str("failed to send message: messaging host is shutting down")
            }
            Self::NoDestination => {
                f.write_str("failed to send message: no matching destination terminals found")
            }
            Self::NotDelivered {
                paused_until: Some(at),
            } => write!(f, "failed to send message: {}", paused_text(*at)),
            Self::NotDelivered { paused_until: None } => {
                f.write_str("failed to send message: failed to deliver message to target terminals")
            }
            Self::Uncertain { host } => write!(
                f,
                "delivery uncertain: the connection to {host} broke while the message was being sent; it may or may not have arrived"
            ),
        }
    }
}

impl SendReport {
    /// The success text. With nothing uncertain it is the line the CLI has always printed.
    pub fn text(&self) -> String {
        if self.uncertain == 0 {
            return format!("Message delivered to {} terminal(s)", self.written);
        }
        format!(
            "Message delivered to {} terminal(s); delivery uncertain for {} terminal(s) ({})",
            self.written,
            self.uncertain,
            self.uncertain_hosts.join(", ")
        )
    }
}
