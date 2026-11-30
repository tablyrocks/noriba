# Bounded stdin wait for `msg send` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `noriba-cli msg send` without `<MSG>` gives up with a diagnostic and exit 2 when a non-TTY stdin delivers neither data nor EOF within 5 s, and `-` as `<MSG>` reads stdin with no bound.

**Architecture:** The parser turns the message positional into a `MessageSource` (`Text` / `StdinBounded` / `StdinToEof`). A new module `stdin_message` reads a `Read` on a reader thread and lets `main` wait for the first arrival with `recv_timeout`; after the first arrival the read is unbounded. `main` maps a timeout onto a two-line diagnostic that names the parsed target. No IPC, protocol or delivery code changes.

**Tech Stack:** Rust (std only: `std::thread`, `std::sync::mpsc`), crate `noriba-gui`, binary `noriba-cli`.

**Spec:** [`docs/superpowers/specs/2026-11-30-noriba-issue294-msg-send-stdin-hang-design.md`](../specs/2026-11-30-noriba-issue294-msg-send-stdin-hang-design.md)

**Security Review:** Not Required

**Issue / Branch:** #294, `feature/issue-294-msg-send-stdin-hang`

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. No OS-specific code and no `unsafe` in this change.
- Single-line English commit messages and English comments. Preserve existing comments and docstrings unless a step replaces them.
- Source file size limit: ~1,000 lines (#77). `tests/noriba_cli.rs` is 670 lines, so the new end-to-end tests go to a new file.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` must pass.
- Never `#[allow(...)]` a warning away.
- Tests are hermetic: no real shell, no user profile, no network. Every spawned `noriba-cli` child is killed when a test fails (kill-on-drop guard).
- No test-only hook in production code (no environment variable that shortens the 5 s wait).
- Do not touch a process named `noriba.exe`; it is the maintainer's running app.
- Run `cargo test` for one target at a time while iterating (`-p noriba-gui --bin noriba-cli`, `-p noriba-gui --test noriba_cli_msg_stdin`); the whole-workspace run belongs to the final check.

## Review Focus

- Every construction of `Cli::MsgSend` compiles with the new field type: `args.rs`, `args/tests.rs` (8 sites), `args/help_tests.rs` (1 site), `main.rs`. Find them with `grep -rn "MsgSend" crates/noriba-gui/src/bin/noriba-cli`.
- The test names `send_with_a_positional_message_never_needs_stdin` and `send_without_a_message_defers_to_stdin` stay as they are: `docs/qa/messaging.toml` (MSG-005) refers to them.
- A positional `<MSG>` never touches stdin (no thread, no `is_terminal` call).
- The timeout exits before any IPC connection: the fake server receives nothing.
- `usage/tests.rs` still passes: the child help of `msg send` keeps `read from stdin when omitted`, `(one trailing newline is dropped)`, the `--` advice, and every help line fits 80 columns.
- `tests/noriba_cli.rs` (existing end-to-end tests) still passes unchanged.

---

## Phase 1: Parser

### Task 1: `MessageSource` in the parser

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs` (the `Cli::MsgSend` variant near line 61, the `"send"` arm near line 306)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/help_tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (the `Cli::MsgSend` arm near line 169, imports)

**Interfaces:**
- Produces:
  ```rust
  /// Where the text of `msg send` comes from.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub(crate) enum MessageSource {
      /// Given as an argument: stdin is never read.
      Text(String),
      /// No <MSG>: stdin, waiting a bounded time for the first data or EOF.
      StdinBounded,
      /// <MSG> is `-`: stdin until EOF, however long it takes.
      StdinToEof,
  }
  ```
  and `Cli::MsgSend { message: MessageSource, .. }` (was `Option<String>`).

- [x] **Step 1: Write the failing tests** in `args/tests.rs`.

  Import `MessageSource` next to the existing `Cli` import of that file. Add after `send_without_a_message_defers_to_stdin`:

  ```rust
  #[test]
  fn a_dash_message_reads_stdin_to_its_end() {
      // `-` asks for stdin however long it takes; it is not a flag.
      assert_eq!(
          ok(&["msg", "send", "term-1", "-"]),
          Cli::MsgSend {
              target_id: Some("term-1".into()),
              target_role: None,
              message: MessageSource::StdinToEof,
              no_enter: false,
              all: false,
              wait_secs: None,
          }
      );
      assert_eq!(
          ok(&["msg", "send", "--role", "mac", "-"]),
          Cli::MsgSend {
              target_id: None,
              target_role: Some("mac".into()),
              message: MessageSource::StdinToEof,
              no_enter: false,
              all: false,
              wait_secs: None,
          }
      );
      // After `--` it means the same: the tokenizer does not keep the side.
      assert_eq!(
          ok(&["msg", "send", "--all", "--", "-"]),
          Cli::MsgSend {
              target_id: None,
              target_role: None,
              message: MessageSource::StdinToEof,
              no_enter: false,
              all: true,
              wait_secs: None,
          }
      );
  }
  ```

  In the same file and in `args/help_tests.rs`, change every existing `message: Some("<text>".into())` to `message: MessageSource::Text("<text>".into())` and the one `message: None` (in `send_without_a_message_defers_to_stdin`) to `message: MessageSource::StdinBounded`. Keep both existing test names.

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --bin noriba-cli args::`
  Expected: does not compile (`MessageSource` is not found in `args`).

- [x] **Step 3: Implement**

  In `args.rs`, add the enum from **Interfaces** above the `Cli` enum, and change the field:

  ```rust
      MsgSend {
          target_id: Option<String>,
          target_role: Option<String>,
          message: MessageSource,
          no_enter: bool,
          all: bool,
          wait_secs: Option<u64>,
      },
  ```

  (the old `/// `None`: read the message from stdin.` doc line goes away; the enum's own docs replace it). In the `"send"` arm replace `let message = positionals.next().cloned();` with:

  ```rust
              let message = match positionals.next() {
                  None => MessageSource::StdinBounded,
                  Some(m) if m == "-" => MessageSource::StdinToEof,
                  Some(m) => MessageSource::Text(m.clone()),
              };
  ```

  In `main.rs`, import `MessageSource` from `args` and keep today's behaviour for both stdin sources for now (Task 3 replaces this block):

  ```rust
              let message = match message {
                  MessageSource::Text(m) => m,
                  MessageSource::StdinBounded if atty_stdin() => {
                      err(
                          "noriba-cli msg send: missing message text (give it as an argument or pipe it on stdin)\n",
                      );
                      return ExitCode::from(2);
                  }
                  MessageSource::StdinBounded | MessageSource::StdinToEof => {
                      let mut raw = String::new();
                      let _ = std::io::stdin().read_to_string(&mut raw);
                      message_from_stdin(raw)
                  }
              };
  ```

  Keep the comment above the `match` (`// A message given as an argument is used as is, ...`).

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --bin noriba-cli`
  Expected: all pass, including `a_dash_message_reads_stdin_to_its_end`.
  Run: `cargo check-win` and `cargo check-mac` and `cargo fmt --all --check`
  Expected: no warnings, no diff.

- [x] **Step 5: Commit and create the Draft PR**

  Commit: `feat(cli): parse the msg send message into a MessageSource with - for stdin (#294)`
  Push: `git fetch && git push -u origin feature/issue-294-msg-send-stdin-hang`
  Create the draft PR (write the body to a scratch file and pass `--body-file`):
  `gh pr create --draft --title "msg: bound the stdin wait of noriba-cli msg send (#294)" --body-file <scratch>/pr-body.md`
  Body: `Closes #294`, a two-line summary, links to the spec and this plan, and a task checklist (Tasks 1-4, QA manifest, doc sync).

---

## Phase 2: Bounded read

### Task 2: `stdin_message::read_all`

**Files:**
- Create: `crates/noriba-gui/src/bin/noriba-cli/stdin_message.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (add `mod stdin_message;` and the module to the `//! Child modules:` list)

**Interfaces:**
- Produces:
  ```rust
  /// Nothing arrived on stdin within the wait: no data and no EOF.
  #[derive(Debug, PartialEq, Eq)]
  pub(crate) struct NoInput;

  pub(crate) fn read_all<R: Read + Send + 'static>(
      reader: R,
      first_wait: Option<Duration>,
  ) -> Result<Vec<u8>, NoInput>;
  ```

- [x] **Step 1: Write the failing tests.** Create `stdin_message.rs` with only the module doc, the two items of **Interfaces** (body of `read_all`: `todo!()`) and this test module:

  ```rust
  #[cfg(test)]
  mod tests {
      use std::collections::VecDeque;
      use std::io::Read;
      use std::sync::mpsc;
      use std::time::Duration;

      use super::{NoInput, read_all};

      /// Returns each chunk after its delay, then EOF.
      struct Script(VecDeque<(Duration, Vec<u8>)>);

      impl Script {
          fn new(steps: &[(u64, &str)]) -> Self {
              Script(
                  steps
                      .iter()
                      .map(|(ms, text)| (Duration::from_millis(*ms), text.as_bytes().to_vec()))
                      .collect(),
              )
          }
      }

      impl Read for Script {
          fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
              let Some((delay, bytes)) = self.0.pop_front() else {
                  return Ok(0);
              };
              std::thread::sleep(delay);
              buf[..bytes.len()].copy_from_slice(&bytes);
              Ok(bytes.len())
          }
      }

      /// An open pipe nobody writes to: blocks until the test lets go.
      struct Open(mpsc::Receiver<()>);

      impl Read for Open {
          fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
              let _ = self.0.recv();
              Ok(0)
          }
      }

      const WAIT: Option<Duration> = Some(Duration::from_millis(50));

      #[test]
      fn an_open_pipe_without_data_gives_up_after_the_wait() {
          let (release, held) = mpsc::channel();
          assert_eq!(read_all(Open(held), WAIT), Err(NoInput));
          drop(release);
      }

      #[test]
      fn an_immediate_end_is_an_empty_input() {
          assert_eq!(read_all(Script::new(&[]), WAIT), Ok(Vec::new()));
      }

      #[test]
      fn data_then_end_is_read_whole() {
          assert_eq!(
              read_all(Script::new(&[(0, "line1\n"), (0, "line2\n")]), WAIT),
              Ok(b"line1\nline2\n".to_vec())
          );
      }

      #[test]
      fn the_wait_only_bounds_the_first_arrival() {
          // The gap after the first chunk is four times the wait.
          assert_eq!(
              read_all(Script::new(&[(0, "a"), (200, "b")]), WAIT),
              Ok(b"ab".to_vec())
          );
      }

      #[test]
      fn without_a_wait_a_late_first_chunk_is_still_read() {
          assert_eq!(
              read_all(Script::new(&[(200, "late")]), None),
              Ok(b"late".to_vec())
          );
      }

      #[test]
      fn a_read_error_ends_the_input_like_eof() {
          struct Failing(bool);
          impl Read for Failing {
              fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                  if self.0 {
                      return Err(std::io::ErrorKind::BrokenPipe.into());
                  }
                  self.0 = true;
                  buf[0] = b'x';
                  Ok(1)
              }
          }
          assert_eq!(read_all(Failing(false), WAIT), Ok(b"x".to_vec()));
      }
  }
  ```

  Add `mod stdin_message;` to `main.rs` (alphabetical, after `mod paths;`).

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --bin noriba-cli stdin_message::`
  Expected: the six tests fail with `not yet implemented`.

- [x] **Step 3: Implement**

  ```rust
  //! Reading the message of `msg send` from stdin without waiting forever
  //! (#294). An agent harness may attach a pipe whose writer never writes and
  //! never closes; a plain `read_to_string` on it blocks until the harness
  //! gives up.

  use std::io::Read;
  use std::sync::mpsc::{self, RecvTimeoutError};
  use std::time::Duration;

  /// Nothing arrived on stdin within the wait: no data and no EOF.
  #[derive(Debug, PartialEq, Eq)]
  pub(crate) struct NoInput;

  enum Progress {
      /// The first read returned: data, EOF or an error.
      Arrived,
      Done(Vec<u8>),
  }

  /// Read the whole of `reader`. With `first_wait`, give up when neither data
  /// nor EOF arrives within it; after the first arrival the read is unbounded.
  /// A read error ends the input like EOF.
  ///
  /// On `NoInput` the reader thread is still blocked in its read; the caller
  /// is expected to exit the process, which ends the thread with it.
  pub(crate) fn read_all<R: Read + Send + 'static>(
      mut reader: R,
      first_wait: Option<Duration>,
  ) -> Result<Vec<u8>, NoInput> {
      let Some(wait) = first_wait else {
          return Ok(drain(&mut reader, || {}));
      };
      let (tx, rx) = mpsc::channel();
      std::thread::spawn(move || {
          let arrived = tx.clone();
          let all = drain(&mut reader, move || {
              let _ = arrived.send(Progress::Arrived);
          });
          let _ = tx.send(Progress::Done(all));
      });
      match rx.recv_timeout(wait) {
          Ok(Progress::Done(all)) => return Ok(all),
          Ok(Progress::Arrived) => {}
          Err(RecvTimeoutError::Timeout) => return Err(NoInput),
          // The reader thread died: nothing can be read any more.
          Err(RecvTimeoutError::Disconnected) => return Ok(Vec::new()),
      }
      loop {
          match rx.recv() {
              Ok(Progress::Done(all)) => return Ok(all),
              Ok(Progress::Arrived) => {}
              Err(_) => return Ok(Vec::new()),
          }
      }
  }

  /// Read to EOF, calling `on_first` once when the first read returns.
  fn drain(reader: &mut impl Read, on_first: impl FnOnce()) -> Vec<u8> {
      let mut all = Vec::new();
      let mut buf = [0u8; 8192];
      let mut on_first = Some(on_first);
      loop {
          let read = reader.read(&mut buf);
          if matches!(&read, Err(e) if e.kind() == std::io::ErrorKind::Interrupted) {
              continue;
          }
          if let Some(notify) = on_first.take() {
              notify();
          }
          match read {
              Ok(n) if n > 0 => all.extend_from_slice(&buf[..n]),
              _ => break,
          }
      }
      all
  }
  ```

  Add `stdin_message` to the `//! Child modules:` sentence at the top of `main.rs` (`` `stdin_message` (the bounded read of a piped message, #294) ``).

  `read_all` has no caller until Task 3, so the non-test build warns about dead code and `cargo check-win` / `cargo check-mac` (`-D warnings`) cannot pass at this commit. Do **not** add `#[allow(dead_code)]`. This task is verified by its unit tests only; the cross-target checks run in Task 3 Step 5, right after the caller exists.

- [x] **Step 4: Run tests**

  Run: `cargo test -p noriba-gui --bin noriba-cli stdin_message::`
  Expected: 6 passed.

- [x] **Step 5: Commit**

  Commit: `feat(cli): add a stdin read that bounds the wait for the first arrival (#294)`
  Do not push yet: the branch is pushed again in Task 3, once the checks pass.

### Task 3: Wire the bounded read and the diagnostic into `main`

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`
- Create: `crates/noriba-gui/tests/noriba_cli_msg_stdin.rs`

**Interfaces:**
- Consumes: `MessageSource` (Task 1), `stdin_message::{NoInput, read_all}` (Task 2).
- Produces (private to `main.rs`):
  ```rust
  /// How long `msg send` without <MSG> waits for stdin to start (#294).
  const STDIN_FIRST_WAIT: Duration = Duration::from_secs(5);
  fn text_from_stdin(raw: Vec<u8>) -> String;
  fn no_input_diagnostic(target_id: Option<&str>, target_role: Option<&str>) -> String;
  ```

- [x] **Step 1: Write the failing unit tests** in the `tests` module of `main.rs` (extend the `use super::{...}` line):

  ```rust
      #[test]
      fn the_no_input_diagnostic_names_the_parsed_target() {
          // A forgotten target shows up as the text the user meant to send.
          assert_eq!(
              no_input_diagnostic(Some("hello"), None),
              "noriba-cli msg send: no message arrived on stdin within 5 s (target: <ID> \"hello\")\n\
               give the message as an argument, or pass - as <MSG> to wait for stdin to end\n"
          );
          assert!(no_input_diagnostic(None, Some("mac")).contains("(target: --role mac)"));
          assert!(no_input_diagnostic(None, None).contains("(target: --all)"));
      }

      #[test]
      fn stdin_bytes_become_the_message_and_bad_utf8_becomes_empty() {
          assert_eq!(text_from_stdin(b"hello\n".to_vec()), "hello");
          assert_eq!(text_from_stdin("日本語\r\n".as_bytes().to_vec()), "日本語");
          assert_eq!(text_from_stdin(vec![0xff, 0xfe]), "");
      }
  ```

- [x] **Step 2: Write the failing end-to-end tests.** Create `crates/noriba-gui/tests/noriba_cli_msg_stdin.rs`:

  ```rust
  //! `noriba-cli msg send` against stdin pipes (#294). The real `noriba-cli`
  //! binary runs against an in-process `IpcServer` on a unique endpoint; it
  //! touches no user data. The GUI `noriba` is never launched.

  use std::io::{Read, Write};
  use std::process::{Child, Command, Stdio};
  use std::time::{Duration, Instant};

  use noriba_gui::viewer::ipc::IpcServer;
  use noriba_viewer::protocol::{IpcRequest, IpcResponse};

  fn unique_server() -> IpcServer {
      let key = format!("cli{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
      let name = noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id());
      let ep = if cfg!(windows) {
          name
      } else {
          std::env::temp_dir().join(name).display().to_string()
      };
      IpcServer::start(ep).unwrap()
  }

  fn cli_in(server: &IpcServer) -> Command {
      let mut c = Command::new(env!("CARGO_BIN_EXE_noriba-cli"));
      c.env_remove("WSL_DISTRO_NAME")
          .env("NORIBA_TERMINAL_ID", "tid-1")
          .env("NORIBA_IPC", server.endpoint())
          .stdin(Stdio::piped())
          .stdout(Stdio::piped())
          .stderr(Stdio::piped());
      c
  }

  fn answer(server: &IpcServer, r: IpcResponse) -> IpcRequest {
      for _ in 0..500 {
          if let Some(p) = server.try_recv() {
              let q = p.request.clone();
              p.reply(r);
              return q;
          }
          std::thread::sleep(Duration::from_millis(10));
      }
      panic!("cli never asked");
  }

  /// Kills the child when a failed assertion unwinds, so no test leaves a
  /// `noriba-cli` behind.
  struct Running(Child);

  impl Drop for Running {
      fn drop(&mut self) {
          let _ = self.0.kill();
          let _ = self.0.wait();
      }
  }

  impl Running {
      /// The exit code, or a panic when the child is still running at `limit`.
      fn exit_within(&mut self, limit: Duration) -> Option<i32> {
          let started = Instant::now();
          loop {
              if let Some(status) = self.0.try_wait().unwrap() {
                  return status.code();
              }
              assert!(started.elapsed() < limit, "noriba-cli is still running");
              std::thread::sleep(Duration::from_millis(20));
          }
      }

      fn stderr(&mut self) -> String {
          let mut text = String::new();
          let _ = self.0.stderr.take().unwrap().read_to_string(&mut text);
          text
      }
  }

  /// Shorter than the 5 s stdin wait: a command that ends within it did not
  /// wait for stdin.
  const PROMPT: Duration = Duration::from_secs(4);

  #[test]
  fn an_open_pipe_without_a_message_gives_up_after_five_seconds() {
      let server = unique_server();
      let started = Instant::now();
      // The forgotten-target form: "hello" is parsed as the target <ID>.
      let mut child = Running(cli_in(&server).args(["msg", "send", "hello"]).spawn().unwrap());
      // Hold the write end open and never write: no data, no EOF.
      let held = child.0.stdin.take().unwrap();
      assert_eq!(child.exit_within(Duration::from_secs(20)), Some(2));
      assert!(started.elapsed() >= Duration::from_secs(4), "it did not wait");
      let err = child.stderr();
      assert!(
          err.contains("no message arrived on stdin within 5 s (target: <ID> \"hello\")"),
          "{err}"
      );
      assert!(err.contains("pass - as <MSG>"), "{err}");
      assert!(server.try_recv().is_none(), "nothing may be sent");
      drop(held);
  }

  #[test]
  fn a_message_argument_never_waits_for_an_open_pipe() {
      let server = unique_server();
      let started = Instant::now();
      let mut child = Running(
          cli_in(&server)
              .args(["msg", "send", "--role", "mac", "hello"])
              .spawn()
              .unwrap(),
      );
      let held = child.0.stdin.take().unwrap();
      let req = answer(&server, IpcResponse::ok());
      assert!(
          matches!(&req, IpcRequest::MsgSend { message, .. } if message == "hello"),
          "{req:?}"
      );
      assert_eq!(child.exit_within(PROMPT), Some(0));
      assert!(started.elapsed() < PROMPT, "it waited for stdin");
      drop(held);
  }

  fn send_piped(args: &[&str], input: &str) -> IpcRequest {
      let server = unique_server();
      let mut child = Running(cli_in(&server).args(args).spawn().unwrap());
      let mut stdin = child.0.stdin.take().unwrap();
      stdin.write_all(input.as_bytes()).unwrap();
      drop(stdin);
      let req = answer(&server, IpcResponse::ok());
      assert_eq!(child.exit_within(PROMPT), Some(0));
      req
  }

  #[test]
  fn a_piped_message_is_sent_without_its_trailing_newline() {
      let req = send_piped(&["msg", "send", "--role", "mac"], "line1\nline2\n");
      assert!(
          matches!(&req, IpcRequest::MsgSend { message, target_role: Some(role), .. }
              if message == "line1\nline2" && role == "mac"),
          "{req:?}"
      );
  }

  #[test]
  fn a_dash_message_is_read_from_the_pipe() {
      let req = send_piped(&["msg", "send", "--role", "mac", "-"], "hello\n");
      assert!(
          matches!(&req, IpcRequest::MsgSend { message, .. } if message == "hello"),
          "{req:?}"
      );
  }

  #[test]
  fn an_empty_pipe_is_refused_at_once() {
      let server = unique_server();
      let mut child = Running(
          cli_in(&server)
              .args(["msg", "send", "--role", "mac"])
              .spawn()
              .unwrap(),
      );
      drop(child.0.stdin.take());
      assert_eq!(child.exit_within(PROMPT), Some(2));
      let err = child.stderr();
      assert!(err.contains("the message is empty"), "{err}");
      assert!(server.try_recv().is_none());
  }

  #[test]
  fn msg_list_ignores_an_open_pipe() {
      // Issue #294 item 3: the chained `msg list; msg send` has no other wait.
      let server = unique_server();
      let started = Instant::now();
      let mut child = Running(cli_in(&server).args(["msg", "list"]).spawn().unwrap());
      let held = child.0.stdin.take().unwrap();
      let req = answer(&server, IpcResponse::ok());
      assert!(matches!(req, IpcRequest::MsgList { .. }), "{req:?}");
      assert_eq!(child.exit_within(PROMPT), Some(0));
      assert!(started.elapsed() < PROMPT, "it waited for stdin");
      drop(held);
  }
  ```

- [x] **Step 3: Run to verify failure**

  Run: `cargo test -p noriba-gui --test noriba_cli_msg_stdin`
  Expected: `an_open_pipe_without_a_message_gives_up_after_five_seconds` fails after 20 s with `noriba-cli is still running` (the child is killed by the guard); the other five pass already (they pin behaviour that must not regress).
  Run: `cargo test -p noriba-gui --bin noriba-cli tests::`
  Expected: does not compile (`no_input_diagnostic`, `text_from_stdin` not found).

- [x] **Step 4: Implement** in `main.rs`.

  Imports: `use std::io::Write;` (drop `Read`), `use args::{Cli, HelpTopic, MessageSource, UsageError, parse_args};`, `use stdin_message::{NoInput, read_all};`.

  Next to `TIMEOUT_SLACK_SECS`:

  ```rust
  /// How long `msg send` without <MSG> waits for stdin to start (#294): a
  /// heredoc, a file or an `echo` arrives in milliseconds, while an agent
  /// harness may hold an open pipe that never delivers anything.
  const STDIN_FIRST_WAIT: Duration = Duration::from_secs(5);
  ```

  After `message_from_stdin`:

  ```rust
  /// The bytes read from stdin as a message. Text that is not UTF-8 becomes
  /// empty, which the caller refuses as an empty message.
  fn text_from_stdin(raw: Vec<u8>) -> String {
      message_from_stdin(String::from_utf8(raw).unwrap_or_default())
  }

  /// What to say when stdin delivered nothing within `STDIN_FIRST_WAIT`. The
  /// target is shown as it was parsed: a forgotten target makes the message
  /// text the <ID>, and seeing it there is what tells the user.
  fn no_input_diagnostic(target_id: Option<&str>, target_role: Option<&str>) -> String {
      let target = match (target_id, target_role) {
          (Some(id), _) => format!("<ID> {id:?}"),
          (None, Some(role)) => format!("--role {role}"),
          (None, None) => "--all".to_string(),
      };
      format!(
          "noriba-cli msg send: no message arrived on stdin within {} s (target: {target})\n\
           give the message as an argument, or pass - as <MSG> to wait for stdin to end\n",
          STDIN_FIRST_WAIT.as_secs()
      )
  }
  ```

  Replace the `let message = match message { ... };` block of Task 1 with:

  ```rust
              // A message given as an argument is used as is, whatever stdin
              // is: agents and scripts never have a TTY on stdin.
              let message = match message {
                  MessageSource::Text(m) => m,
                  MessageSource::StdinBounded if atty_stdin() => {
                      err(
                          "noriba-cli msg send: missing message text (give it as an argument or pipe it on stdin)\n",
                      );
                      return ExitCode::from(2);
                  }
                  // #294: a pipe nobody writes to and nobody closes must not
                  // hold the command forever.
                  MessageSource::StdinBounded => {
                      match read_all(std::io::stdin(), Some(STDIN_FIRST_WAIT)) {
                          Ok(raw) => text_from_stdin(raw),
                          Err(NoInput) => {
                              err(&no_input_diagnostic(
                                  target_id.as_deref(),
                                  target_role.as_deref(),
                              ));
                              return ExitCode::from(2);
                          }
                      }
                  }
                  // `-` asks for stdin however long it takes, a TTY included.
                  MessageSource::StdinToEof => {
                      text_from_stdin(read_all(std::io::stdin(), None).unwrap_or_default())
                  }
              };
  ```

- [x] **Step 5: Run tests and checks**

  Run: `cargo test -p noriba-gui --bin noriba-cli`
  Expected: all pass.
  Run: `cargo test -p noriba-gui --test noriba_cli_msg_stdin`
  Expected: 6 passed; the whole run takes a little over 5 s.
  Run: `cargo test -p noriba-gui --test noriba_cli`
  Expected: all pass, unchanged.
  Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`
  Expected: no warnings, no diff.
  Manual probe (Windows, Git Bash, from a noriba terminal is not needed; any endpoint value does): `sleep 8 | NORIBA_TERMINAL_ID=t NORIBA_IPC=nobody-294 target/debug/noriba-cli msg send hello; echo "exit=$?"` prints the diagnostic and `exit=2`.

- [x] **Step 6: Commit, push, and post the review comment to the PR**

  Commit: `fix(cli): give up on a msg send stdin that delivers nothing within 5 s (#294)`
  Push: `git fetch && git push origin feature/issue-294-msg-send-stdin-hang`
  Post review: `gh pr comment <PR> --body-file <scratch>/task3-review.md` (the task review verdict, the test counts, the manual probe output).

---

## Phase 3: Help text

### Task 4: `msg send --help` tells about `-` and the 5 s wait

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage/msg.rs` (the `send` row near line 102)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage/tests.rs`

**Interfaces:**
- Consumes: nothing new. The parser already accepts `-` (Task 1); no `FlagSpec` is added, so `table_and_parser_agree` is untouched.

- [x] **Step 1: Write the failing test** in `usage/tests.rs`:

  ```rust
  #[test]
  fn send_help_tells_about_the_stdin_wait_and_the_dash() {
      let send = render_command(command(Group::Msg, "send").unwrap());
      for fact in [
          "Without <MSG>, stdin must deliver its first data or end within 5 s.",
          "Pass `-` as <MSG> to wait for stdin however long it takes.",
          "slow-command | noriba-cli msg send --role mac -",
      ] {
          assert!(send.contains(fact), "{fact}\n{send}");
      }
      // The same notes reach the top-level help.
      let all = render_usage();
      assert!(all.contains("Pass `-` as <MSG>"), "{all}");
  }
  ```

  (use the imports the neighbouring tests of that file already use).

- [x] **Step 2: Run to verify failure**

  Run: `cargo test -p noriba-gui --bin noriba-cli usage::`
  Expected: `send_help_tells_about_the_stdin_wait_and_the_dash` fails on the first fact.

- [x] **Step 3: Implement** in the `send` row of `usage/msg.rs`:

  ```rust
          notes: &[
              "Put `--` before a message that starts with `-`.",
              "Without <MSG>, stdin must deliver its first data or end within 5 s.",
              "Pass `-` as <MSG> to wait for stdin however long it takes.",
          ],
  ```

  and

  ```rust
          examples: &[
              "noriba-cli msg send --role mac \"run the tests\"",
              "noriba-cli msg send 4c5ce1f8 < prompt.md",
              "slow-command | noriba-cli msg send --role mac -",
          ],
  ```

  Leave `args`, `usage_notes` and `exit` as they are.

- [x] **Step 4: Run tests and checks**

  Run: `cargo test -p noriba-gui --bin noriba-cli`
  Expected: all pass, including the existing 80-column and "child help does not repeat usage notes" tests. If a rendered line exceeds 80 columns, shorten the note text (and the test's expected string with it), never the limit.
  Run: `cargo test -p noriba-gui --test noriba_cli`
  Expected: all pass.
  Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.

- [x] **Step 5: Commit, push, and post the review comment to the PR**

  Commit: `docs(cli): describe the stdin wait and - in msg send --help (#294)`
  Push: `git fetch && git push origin feature/issue-294-msg-send-stdin-hang`
  Post review: `gh pr comment <PR> --body-file <scratch>/task4-review.md`, with the rendered `noriba-cli msg send --help` pasted in.

---

## After the tasks

- [ ] Whole-branch check: `cargo test --workspace`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`; whole-branch review against **Review Focus**; no stray `noriba-cli` / test processes left (`noriba.exe` itself is never touched).
- [ ] `noriba-qa-manifest`: new items in `docs/qa/messaging.toml` (spec §6.3) for the 5 s give-up, the open pipe with a message argument, `-`, and `msg list` under an open pipe; add `a_dash_message_reads_stdin_to_its_end` to MSG-005; `cargo xtask qa lint`.
- [ ] `noriba-doc-sync`: `.agents/rules/invariants.md` (noriba-cli Tool Invariants), `docs/guide/en/messaging.md` and `docs/guide/ja/messaging.md` (passing the message, error table), `README.md` / `README.ja.md` (the `msg send` comment), `skills/noriba-messaging/SKILL.md` plus the copy in `~/.dotfiles/claude/skills/noriba-messaging/` (spec §5.7); then mark the PR ready for review.
- [ ] macOS: the first run of `noriba_cli_msg_stdin` on macOS is the proof that the blocked reader thread does not hold the exit there (spec §1.1). Ask the mac terminal to run `cargo test -p noriba-gui --test noriba_cli_msg_stdin` before Gate 1.
