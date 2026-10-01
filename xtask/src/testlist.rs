//! Parses a libtest executable's `--list` output.

pub fn parse_list(out: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut count = None;
    for line in out.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(name) = line.strip_suffix(": test") {
            names.push(name.to_string());
        } else if let Some(c) = count_line(line) {
            count = Some(c);
        }
    }
    match count {
        Some(c) if c == names.len() => Ok(names),
        Some(c) => Err(format!(
            "--list printed {} names but reported {c} tests",
            names.len()
        )),
        None => Err("--list output has no `N tests, M benchmarks` line".into()),
    }
}

fn count_line(line: &str) -> Option<usize> {
    let (tests, rest) = line.split_once(", ")?;
    let n = tests
        .strip_suffix(" tests")
        .or_else(|| tests.strip_suffix(" test"))?;
    if !(rest.ends_with(" benchmarks") || rest.ends_with(" benchmark")) {
        return None;
    }
    n.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::parse_list;

    #[test]
    fn plural_and_singular_count_lines() {
        let many =
            "cli::tests::a: test\ncli::tests::b: test\nx::c: test\n\n3 tests, 0 benchmarks\n";
        assert_eq!(
            parse_list(many).unwrap(),
            vec!["cli::tests::a", "cli::tests::b", "x::c"]
        );
        let one = "ascii_lines_into_80x24: test\n\n1 test, 0 benchmarks\n";
        assert_eq!(parse_list(one).unwrap(), vec!["ascii_lines_into_80x24"]);
        assert!(parse_list("0 tests, 0 benchmarks\n").unwrap().is_empty());
    }

    #[test]
    fn crlf_list_parses() {
        assert_eq!(
            parse_list("a: test\r\n\r\n1 test, 0 benchmarks\r\n").unwrap(),
            vec!["a"]
        );
    }

    #[test]
    fn count_mismatch_or_missing_count_is_an_error() {
        assert!(parse_list("a: test\n\n2 tests, 0 benchmarks\n").is_err());
        assert!(parse_list("a: test\n").is_err());
    }

    #[test]
    fn main_thread_runner_list_parses() {
        let names = parse_list(include_str!("../tests/fixtures/macos_events_list.txt")).unwrap();
        assert_eq!(
            names,
            vec!["smoke::runner_runs_on_the_main_thread".to_string()]
        );
    }
}
