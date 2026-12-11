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

/// The columns a step name gets in `summary`.
const NAME_COLS: usize = 40;

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Demo => "demo",
        }
    }
}

/// The verdict and every step of a run: what `result.json` holds. The
/// controller builds it with `new`, writes it with `result_json`; the entry
/// command reads it back with `parse_result` and prints it with `summary`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunResult {
    /// Decided once, in `new`: there are steps, every one passed and there is
    /// no error. `parse_result` reads it as written.
    pub ok: bool,
    pub mode: Mode,
    pub elapsed_ms: u64,
    pub steps: Vec<StepRecord>,
    /// Text from a file when parsed: print it through `display_safe`.
    pub error: Option<String>,
    /// The kept run directory; present only for a run that did not pass.
    pub run_dir: Option<String>,
}

/// One step of a run; `name` and `detail` are file data once parsed, so print
/// them through `display_safe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepRecord {
    pub name: String,
    pub ok: bool,
    pub ms: u64,
    pub detail: String,
}

impl RunResult {
    /// The one place that decides `ok`: an empty run proved nothing, so it is
    /// never ok. `run_dir` is kept only when the run did not pass (spec section
    /// 5.2: a passing run removes its directory; section 5.7: `run_dir` is
    /// written only for a failed run that kept it), so the caller passes it
    /// unconditionally and need not know the verdict first.
    pub(crate) fn new(
        mode: Mode,
        steps: &[StepResult],
        elapsed: Duration,
        error: Option<&str>,
        run_dir: Option<&Path>,
    ) -> Self {
        let ok = !steps.is_empty() && steps.iter().all(|s| s.ok) && error.is_none();
        Self {
            ok,
            mode,
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            steps: steps
                .iter()
                .map(|s| StepRecord {
                    name: s.name.as_str().to_string(),
                    ok: s.ok,
                    ms: s.ms,
                    detail: s.detail.clone(),
                })
                .collect(),
            error: error.map(str::to_string),
            run_dir: run_dir.filter(|_| !ok).map(|p| p.display().to_string()),
        }
    }
}

/// The `result.json` document of spec section 5.7.
pub(crate) fn result_json(result: &RunResult) -> Value {
    let steps: Vec<Value> = result
        .steps
        .iter()
        .map(|s| {
            json!({
                "name": s.name,
                "ok": s.ok,
                "ms": s.ms,
                "detail": s.detail,
            })
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "ok": result.ok,
        "mode": result.mode.as_str(),
        "noriba_cli": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "elapsed_ms": result.elapsed_ms,
        "steps": steps,
        "error": result.error,
        "run_dir": result.run_dir,
    })
}

/// One line per step, an `error` line when there is one, then `PASS` or
/// `FAIL` following `result.ok`; plain text, no colour. Every string in it is
/// file data once parsed, so each goes through `display_safe`.
pub(crate) fn summary(result: &RunResult) -> String {
    let mut out = String::new();
    for s in &result.steps {
        let name = display_safe(&s.name, 1, NAME_COLS);
        if s.ok {
            out.push_str(&format!("  ok      {name}  {} ms\n", s.ms));
        } else {
            out.push_str(&format!(
                "  FAILED  {name}  {}\n",
                display_safe(&s.detail, 1, 200)
            ));
        }
    }
    if let Some(error) = &result.error {
        out.push_str(&format!("  error   {}\n", display_safe(error, 1, 200)));
    }
    out.push_str(if result.ok { "PASS\n" } else { "FAIL\n" });
    out
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
/// Reads what `result_json` writes; recomputes nothing. Unknown keys are
/// ignored so a later writer can add some. Hand-written rather than
/// `#[derive(Deserialize)]` on purpose: derive turns a missing `Option` field
/// into `None`, which would accept a document without `error` / `run_dir`.
pub(crate) fn parse_result(text: &str) -> Result<RunResult, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
    let root = doc.as_object().ok_or("the result is not a JSON object")?;
    let schema = number(root, "schema")?;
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
        .enumerate()
        .map(|(i, v)| step_record(v).map_err(|e| format!("step {}: {e}", i + 1)))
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

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
fn step_record(v: &Value) -> Result<StepRecord, String> {
    let step = v.as_object().ok_or("not a JSON object")?;
    Ok(StepRecord {
        name: string(step, "name")?.to_string(),
        ok: boolean(step, "ok")?,
        ms: number(step, "ms")?,
        detail: string(step, "detail")?.to_string(),
    })
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
type Object = serde_json::Map<String, Value>;

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
fn field<'a>(o: &'a Object, key: &str) -> Result<&'a Value, String> {
    o.get(key).ok_or_else(|| format!("missing field `{key}`"))
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
fn string<'a>(o: &'a Object, key: &str) -> Result<&'a str, String> {
    field(o, key)?
        .as_str()
        .ok_or_else(|| format!("field `{key}` is not a string"))
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
fn boolean(o: &Object, key: &str) -> Result<bool, String> {
    field(o, key)?
        .as_bool()
        .ok_or_else(|| format!("field `{key}` is not a boolean"))
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
fn number(o: &Object, key: &str) -> Result<u64, String> {
    field(o, key)?
        .as_u64()
        .ok_or_else(|| format!("field `{key}` is not a non-negative integer"))
}

// Used by the entry command from Task 13; test-only until then.
#[cfg(test)]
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
