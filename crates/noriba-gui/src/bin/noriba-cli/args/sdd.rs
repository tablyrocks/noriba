//! Parsing of `noriba-cli sdd ...` (#382).

use super::{Cli, Stop, no_positionals, spec, tokenize, unknown_sub};
use crate::usage::Group;

pub(super) fn parse_sdd(sub: &str, rest: &[String]) -> Result<Cli, Stop> {
    match sub {
        "hosts" => {
            let t = tokenize(spec(Group::Sdd, sub), rest)?;
            no_positionals("sdd", sub, &t)?;
            Ok(Cli::SddHosts)
        }
        other => Err(unknown_sub(Group::Sdd, other)),
    }
}
