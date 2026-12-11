//! Parsing of `noriba-cli demo ...` (#370). The words arrive as UTF-8 `String`s
//! (`utf8_words`), so a `--run-dir` that is not valid UTF-8 is a usage error,
//! like the paths of `terminal open --cwd`.

use std::path::PathBuf;

use super::{AgentKind, Cli, Stop, Tokens, no_positionals, spec, stop_err, tokenize, unknown_sub};
use crate::demo::tid::normalise_tid;
use crate::usage::Group;

/// The smallest and largest `--timeout` of `demo sdd`, in seconds.
pub(super) const TIMEOUT_RANGE: std::ops::RangeInclusive<u64> = 10..=600;
pub(super) const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// A flag the command cannot run without.
fn required<'a>(t: &'a Tokens, sub: &str, flag: &str) -> Result<&'a str, Stop> {
    match t.value(flag) {
        None => Err(stop_err(format!(
            "demo {sub}: missing required flag {flag}"
        ))),
        Some("") => Err(stop_err(format!("demo {sub}: {flag} must not be empty"))),
        Some(v) => Ok(v),
    }
}

/// A terminal ID flag: parsed as a UUID and kept hyphenated lowercase, so no
/// text that is not an ID reaches a later command line.
fn terminal_id(t: &Tokens, sub: &str, flag: &str) -> Result<String, Stop> {
    let raw = required(t, sub, flag)?;
    normalise_tid(raw).ok_or_else(|| {
        stop_err(format!(
            "demo {sub}: {flag} must be a terminal ID, got {raw:?}"
        ))
    })
}

fn parse_timeout(t: &Tokens) -> Result<u64, Stop> {
    let Some(raw) = t.value("--timeout") else {
        return Ok(DEFAULT_TIMEOUT_SECS);
    };
    match raw.parse::<u64>() {
        Ok(n) if TIMEOUT_RANGE.contains(&n) => Ok(n),
        _ => Err(stop_err(format!(
            "demo sdd: --timeout must be a whole number of seconds from {} to {}",
            TIMEOUT_RANGE.start(),
            TIMEOUT_RANGE.end()
        ))),
    }
}

/// `--origin-pid`: the process of the `demo sdd` command, a positive `u32`.
fn origin_pid(t: &Tokens) -> Result<u32, Stop> {
    let raw = required(t, "controller", "--origin-pid")?;
    match raw.parse::<u32>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(stop_err(format!(
            "demo controller: --origin-pid must be a process ID above 0, got {raw:?}"
        ))),
    }
}

pub(super) fn parse_demo(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "sdd" => {
            let t = tokenize(spec(Group::Demo, sub), rest)?;
            no_positionals("demo", sub, &t)?;
            Ok(Cli::DemoSdd {
                check: t.switch("--check"),
                json: t.switch("--json"),
                timeout_secs: parse_timeout(&t)?,
            })
        }
        "controller" => {
            let t = tokenize(spec(Group::Demo, sub), rest)?;
            no_positionals("demo", sub, &t)?;
            Ok(Cli::DemoController {
                run_dir: PathBuf::from(required(&t, sub, "--run-dir")?),
                origin: terminal_id(&t, sub, "--origin")?,
                origin_pid: origin_pid(&t)?,
                check: t.switch("--check"),
            })
        }
        "agent" => {
            let t = tokenize(spec(Group::Demo, sub), rest)?;
            no_positionals("demo", sub, &t)?;
            let kind = match required(&t, sub, "--kind")? {
                "worker" => AgentKind::Worker,
                "reviewer" => AgentKind::Reviewer,
                other => {
                    return Err(stop_err(format!(
                        "demo agent: --kind must be worker or reviewer, got {other:?}"
                    )));
                }
            };
            Ok(Cli::DemoAgent {
                kind,
                run_dir: PathBuf::from(required(&t, sub, "--run-dir")?),
                controller: terminal_id(&t, sub, "--controller")?,
                check: t.switch("--check"),
            })
        }
        other => Err(unknown_sub(Group::Demo, other)),
    }
}
