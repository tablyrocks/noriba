//! Parsing of `noriba-cli sdd ...` (#382).

use std::path::PathBuf;

use noriba_messaging::discovery::validate_role;

use super::{
    Cli, SddCloseTarget, SddMessage, SddState, Stop, Tokens, no_positionals, spec, stop_err,
    tokenize, unknown_sub,
};
use crate::demo::tid::normalise_tid;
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

impl SddState {
    /// `todo`, `done`, `stopped` or `work:<stage>`; the one reading of the
    /// words, shared by the command line and the stored rows. A stage is
    /// trimmed and not empty.
    pub(crate) fn from_word(word: &str) -> Option<SddState> {
        match word {
            "todo" => Some(SddState::Todo),
            "done" => Some(SddState::Done),
            "stopped" => Some(SddState::Stopped),
            _ => match word.strip_prefix("work:") {
                Some(stage) if !stage.trim().is_empty() => {
                    Some(SddState::Work(stage.trim().to_string()))
                }
                _ => None,
            },
        }
    }

    /// The word `from_word` reads back.
    pub(crate) fn word(&self) -> String {
        match self {
            SddState::Todo => "todo".to_string(),
            SddState::Work(stage) => format!("work:{stage}"),
            SddState::Done => "done".to_string(),
            SddState::Stopped => "stopped".to_string(),
        }
    }
}

fn parse_state(word: &str) -> Result<SddState, Stop> {
    SddState::from_word(word).ok_or_else(|| {
        stop_err(format!(
            "sdd progress: unknown state {word:?} (todo, work:<stage>, done, stopped)"
        ))
    })
}

/// `--message-file <FILE>` or a lone `-`, exactly one of them. The positionals
/// of `t` may hold nothing else.
fn message_of(sub: &str, t: &Tokens) -> Result<SddMessage, Stop> {
    if let Some(extra) = t.positionals.iter().find(|p| *p != "-") {
        return Err(stop_err(format!(
            "sdd {sub}: unexpected argument {extra:?}"
        )));
    }
    let stdin = t.positionals.len();
    match (t.value("--message-file"), stdin) {
        (Some("-"), _) => Err(stop_err(format!(
            "sdd {sub}: --message-file - is a file named -; use a lone - for stdin"
        ))),
        (Some(f), 0) if !f.trim().is_empty() => Ok(SddMessage::File(PathBuf::from(f))),
        (None, 1) => Ok(SddMessage::Stdin),
        (None, 0) => Err(stop_err(format!(
            "sdd {sub}: give the message as --message-file <FILE> or - (stdin)"
        ))),
        _ => Err(stop_err(format!(
            "sdd {sub}: give the message once, as --message-file <FILE> or - (stdin)"
        ))),
    }
}

/// `--handoff <FILE>` when given.
fn handoff_of(t: &Tokens) -> Option<PathBuf> {
    t.value("--handoff").map(PathBuf::from)
}

fn parse_open(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    // The first bare `--` starts the launch command, which is kept word for
    // word and never read as flags.
    let (head, launch) = match rest.iter().position(|w| w == "--") {
        Some(i) => (&rest[..i], Some(rest[i + 1..].to_vec())),
        None => (rest, None),
    };
    let t = tokenize(spec(Group::Sdd, sub), head)?;
    let dir = dir_of(sub, &t)?;
    let role = match t.value("--role") {
        Some(r) => r.to_string(),
        None => return Err(stop_err("sdd open: missing required flag --role <ROLE>")),
    };
    if let Err(reason) = validate_role(&role) {
        return Err(stop_err(format!("sdd open: invalid --role: {reason}")));
    }
    let message = message_of(sub, &t)?;
    let launch = match launch {
        None => {
            return Err(stop_err(
                "sdd open: the launch command goes after `--`: sdd open ... -- <launch>...",
            ));
        }
        Some(l) if l.is_empty() => {
            return Err(stop_err("sdd open: `--` needs a launch command after it"));
        }
        Some(l) => l,
    };
    let item = match t.value("--item") {
        None => None,
        Some(v) => match v.parse::<usize>() {
            Ok(n) if n >= 1 => Some(n),
            _ => {
                return Err(stop_err(format!(
                    "sdd open: --item must be a row number of 1 or more, not {v:?}"
                )));
            }
        },
    };
    let stage = t.value("--stage").map(|s| s.trim().to_string());
    match (&item, &stage) {
        (Some(_), None) => return Err(stop_err("sdd open: --item needs --stage <STAGE>")),
        (None, Some(_)) => return Err(stop_err("sdd open: --stage needs --item <N>")),
        (Some(_), Some(s)) if s.is_empty() => {
            return Err(stop_err("sdd open: --stage must not be empty"));
        }
        _ => {}
    }
    let handoff = handoff_of(&t);
    let fresh = t.switch("--fresh");
    if fresh && handoff.is_none() {
        return Err(stop_err("sdd open: --fresh needs --handoff <FILE>"));
    }
    Ok(Cli::SddOpen {
        dir,
        role,
        desc: t.value("--desc").map(str::to_string),
        item,
        stage,
        handoff,
        fresh,
        message,
        launch,
    })
}

fn parse_send(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    let t = tokenize(spec(Group::Sdd, sub), rest)?;
    let dir = dir_of(sub, &t)?;
    let Some(raw) = t.value("--tid") else {
        return Err(stop_err("sdd send: missing required flag --tid <ID>"));
    };
    let Some(tid) = normalise_tid(raw) else {
        return Err(stop_err(format!(
            "sdd send: --tid must be a terminal ID, not {raw:?}"
        )));
    };
    Ok(Cli::SddSend {
        dir,
        tid,
        handoff: handoff_of(&t),
        message: message_of(sub, &t)?,
    })
}

fn parse_close(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    let t = tokenize(spec(Group::Sdd, sub), rest)?;
    let dir = dir_of(sub, &t)?;
    let all = t.switch("--all");
    let target = match (t.positionals.as_slice(), all) {
        ([], true) => SddCloseTarget::All,
        ([_], true) => return Err(stop_err("sdd close: give a terminal ID or --all, not both")),
        ([], false) => {
            return Err(stop_err("sdd close: give one terminal ID (<ID>) or --all"));
        }
        ([raw], false) => match normalise_tid(raw) {
            Some(tid) => SddCloseTarget::Tid(tid),
            None => {
                return Err(stop_err(format!(
                    "sdd close: <ID> must be a terminal ID, not {raw:?}"
                )));
            }
        },
        (_, _) => {
            return Err(stop_err(
                "sdd close: give one terminal ID (<ID>) or --all, not several",
            ));
        }
    };
    Ok(Cli::SddClose { dir, target })
}

/// A positive whole number (`--idle`, `--max-minutes`) when the flag is given.
fn minutes_of(t: &Tokens, flag: &str) -> Result<Option<u32>, Stop> {
    match t.value(flag) {
        None => Ok(None),
        Some(v) => match v.parse::<u32>() {
            Ok(n) if n >= 1 => Ok(Some(n)),
            _ => Err(stop_err(format!(
                "sdd wait: {flag} must be a whole number of minutes, 1 or more, not {v:?}"
            ))),
        },
    }
}

fn parse_wait(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    let t = tokenize(spec(Group::Sdd, sub), rest)?;
    no_positionals("sdd", sub, &t)?;
    let dir = dir_of(sub, &t)?;
    let file = match t.value("--file") {
        Some(f) if !f.trim().is_empty() => PathBuf::from(f),
        _ => return Err(stop_err("sdd wait: missing required flag --file <FILE>")),
    };
    let status = match t.value("--status") {
        Some(s) if !s.trim().is_empty() => s.to_string(),
        _ => {
            return Err(stop_err(
                "sdd wait: missing required flag --status <PREFIX> (not blank)",
            ));
        }
    };
    let Some(raw) = t.value("--tid") else {
        return Err(stop_err("sdd wait: missing required flag --tid <ID>"));
    };
    let Some(tid) = normalise_tid(raw) else {
        return Err(stop_err(format!(
            "sdd wait: --tid must be a terminal ID, not {raw:?}"
        )));
    };
    Ok(Cli::SddWait {
        dir,
        file,
        status,
        tid,
        idle: minutes_of(&t, "--idle")?,
        max_minutes: minutes_of(&t, "--max-minutes")?,
    })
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
        "open" => parse_open(sub, rest),
        "send" => parse_send(sub, rest),
        "close" => parse_close(sub, rest),
        "wait" => parse_wait(sub, rest),
        other => Err(unknown_sub(Group::Sdd, other)),
    }
}
