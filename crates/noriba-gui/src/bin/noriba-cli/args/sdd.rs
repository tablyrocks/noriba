//! Parsing of `noriba-cli sdd ...` (#382).

use std::path::PathBuf;

use super::{Cli, SddState, Stop, Tokens, no_positionals, spec, stop_err, tokenize, unknown_sub};
use crate::usage::Group;

/// `--dir <DIR>`, required by `plan` and `progress`.
fn dir_of(sub: &str, t: &Tokens) -> Result<PathBuf, Stop> {
    match t.value("--dir") {
        Some(d) if !d.trim().is_empty() => Ok(PathBuf::from(d)),
        _ => Err(stop_err(format!(
            "sdd {sub}: missing required flag --dir <DIR>"
        ))),
    }
}

/// `todo`, `done`, `stopped` or `work:<stage>`.
fn parse_state(word: &str) -> Result<SddState, Stop> {
    match word {
        "todo" => Ok(SddState::Todo),
        "done" => Ok(SddState::Done),
        "stopped" => Ok(SddState::Stopped),
        _ => match word.strip_prefix("work:") {
            Some(stage) if !stage.trim().is_empty() => Ok(SddState::Work(stage.trim().to_string())),
            _ => Err(stop_err(format!(
                "sdd progress: unknown state {word:?} (todo, work:<stage>, done, stopped)"
            ))),
        },
    }
}

pub(super) fn parse_sdd(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "hosts" => {
            let t = tokenize(spec(Group::Sdd, sub), rest)?;
            no_positionals("sdd", sub, &t)?;
            Ok(Cli::SddHosts)
        }
        "plan" => {
            let t = tokenize(spec(Group::Sdd, sub), rest)?;
            no_positionals("sdd", sub, &t)?;
            Ok(Cli::SddPlan {
                dir: dir_of(sub, &t)?,
            })
        }
        "progress" => {
            let t = tokenize(spec(Group::Sdd, sub), rest)?;
            let dir = dir_of(sub, &t)?;
            let [n, state] = t.positionals.as_slice() else {
                return Err(stop_err(
                    "sdd progress: expected <N> <state> (todo, work:<stage>, done, stopped)",
                ));
            };
            let n = match n.parse::<usize>() {
                Ok(n) if n >= 1 => n,
                _ => {
                    return Err(stop_err(format!(
                        "sdd progress: <N> must be a row number of 1 or more, not {n:?}"
                    )));
                }
            };
            let state = parse_state(state)?;
            let url = t.value("--url").map(str::to_string);
            let reason = t.value("--reason").map(str::to_string);
            if url.is_some() && state != SddState::Done {
                return Err(stop_err(
                    "sdd progress: --url goes only with the state done",
                ));
            }
            if reason.is_some() && state != SddState::Stopped {
                return Err(stop_err(
                    "sdd progress: --reason goes only with the state stopped",
                ));
            }
            Ok(Cli::SddProgress {
                dir,
                n,
                state,
                url,
                reason,
            })
        }
        other => Err(unknown_sub(Group::Sdd, other)),
    }
}
