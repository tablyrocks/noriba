//! The result of a rehearsal run (#370): the `result.json` the controller
//! writes (spec section 5.7), the plain-text summary, and the parser the entry
//! command uses to read the file back.
//!
//! Pure: no process, no console, no file. The text a parser reads comes from
//! another process of ours, but it is still data: bad input is an `Err`,
//! never a panic.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::message::display_safe;
use super::scenario::StepResult;

/// How the run was started; `check` is the hermetic run, `demo` the paced one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Check,
    Demo,
}

/// The `schema` number of `result.json`.
const SCHEMA: u64 = 1;

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Demo => "demo",
        }
    }
}

/// What `parse_result` reads back from `result.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunResult {
    pub ok: bool,
    pub mode: Mode,
    pub elapsed_ms: u64,
    pub steps: Vec<StepRecord>,
    pub error: Option<String>,
    pub run_dir: Option<String>,
}

/// One step of a parsed `result.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepRecord {
    pub name: String,
    pub ok: bool,
    pub ms: u64,
    pub detail: String,
}

/// The `result.json` document of spec section 5.7.
pub(crate) fn result_json(
    mode: Mode,
    steps: &[StepResult],
    elapsed: Duration,
    error: Option<&str>,
    run_dir: Option<&Path>,
) -> Value {
    // An empty run proved nothing, so it is never ok.
    let ok = !steps.is_empty() && steps.iter().all(|s| s.ok) && error.is_none();
    let steps: Vec<Value> = steps
        .iter()
        .map(|s| {
            json!({
                "name": s.name.as_str(),
                "ok": s.ok,
                "ms": s.ms,
                "detail": s.detail,
            })
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "ok": ok,
        "mode": mode.as_str(),
        "noriba_cli": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "elapsed_ms": u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        "steps": steps,
        "error": error,
        "run_dir": run_dir.map(|p| p.display().to_string()),
    })
}

/// One line per step, then `PASS` or `FAIL`; plain text, no colour.
pub(crate) fn summary(steps: &[StepResult]) -> String {
    let mut out = String::new();
    for s in steps {
        if s.ok {
            out.push_str(&format!("  ok      {}  {} ms\n", s.name.as_str(), s.ms));
        } else {
            out.push_str(&format!(
                "  FAILED  {}  {}\n",
                s.name.as_str(),
                display_safe(&s.detail, 1, 200)
            ));
        }
    }
    let pass = !steps.is_empty() && steps.iter().all(|s| s.ok);
    out.push_str(if pass { "PASS\n" } else { "FAIL\n" });
    out
}

/// Reads what `result_json` writes; recomputes nothing. Unknown keys are
/// ignored so a later writer can add some.
pub(crate) fn parse_result(text: &str) -> Result<RunResult, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let root = doc.as_object().ok_or("the result is not a JSON object")?;
    let schema = field(root, "schema")?
        .as_u64()
        .ok_or("field `schema` is not a number")?;
    if schema != SCHEMA {
        return Err(format!(
            "unsupported result schema {schema}, expected {SCHEMA}"
        ));
    }
    let mode = match string(root, "mode")? {
        "check" => Mode::Check,
        "demo" => Mode::Demo,
        other => return Err(format!("unknown mode {other:?}")),
    };
    let steps = field(root, "steps")?
        .as_array()
        .ok_or("field `steps` is not an array")?
        .iter()
        .map(|v| {
            let step = v.as_object().ok_or("a step is not a JSON object")?;
            Ok(StepRecord {
                name: string(step, "name")?.to_string(),
                ok: boolean(step, "ok")?,
                ms: number(step, "ms")?,
                detail: string(step, "detail")?.to_string(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(RunResult {
        ok: boolean(root, "ok")?,
        mode,
        elapsed_ms: number(root, "elapsed_ms")?,
        steps,
        error: nullable_string(root, "error")?,
        run_dir: nullable_string(root, "run_dir")?,
    })
}

type Object = serde_json::Map<String, Value>;

fn field<'a>(o: &'a Object, key: &str) -> Result<&'a Value, String> {
    o.get(key).ok_or_else(|| format!("missing field `{key}`"))
}

fn string<'a>(o: &'a Object, key: &str) -> Result<&'a str, String> {
    field(o, key)?
        .as_str()
        .ok_or_else(|| format!("field `{key}` is not a string"))
}

fn boolean(o: &Object, key: &str) -> Result<bool, String> {
    field(o, key)?
        .as_bool()
        .ok_or_else(|| format!("field `{key}` is not a boolean"))
}

fn number(o: &Object, key: &str) -> Result<u64, String> {
    field(o, key)?
        .as_u64()
        .ok_or_else(|| format!("field `{key}` is not a non-negative integer"))
}

/// A string or `null`; a missing key is an error.
fn nullable_string(o: &Object, key: &str) -> Result<Option<String>, String> {
    match field(o, key)? {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(format!("field `{key}` is neither a string nor null")),
    }
}

#[cfg(test)]
mod tests;
