//! `run_app` pieces that do not need an `NSWindow`: the unsupported-flag
//! warning (CRASH-009).

use std::io::Write;
use std::sync::{Arc, Mutex};

use tracing_subscriber::fmt::MakeWriter;

use crate::cli::Cli;
use crate::platform::macos::event_loop::{SEH_TEST_WARNING, warn_unsupported_flags};

/// A `MakeWriter` that appends everything to a shared buffer.
#[derive(Clone, Default)]
struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for BufWriter {
    type Writer = BufWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[test]
fn seh_test_flag_warns_and_points_at_native_crash_test() {
    let cli = Cli::parse_from(["noriba", "--seh-test"]);
    let buf = BufWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .finish();
    let warning = tracing::subscriber::with_default(subscriber, || warn_unsupported_flags(&cli))
        .expect("a warning");
    assert_eq!(warning, SEH_TEST_WARNING);
    assert!(warning.contains("--native-crash-test"));

    // The warning is really logged, at WARN level, not just returned.
    let logged = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(logged.contains("WARN"), "log was: {logged}");
    assert!(logged.contains(SEH_TEST_WARNING), "log was: {logged}");
}

#[test]
fn no_flag_no_warning() {
    let cli = Cli::parse_from(["noriba"]);
    let buf = BufWriter::default();
    let subscriber = tracing_subscriber::fmt().with_writer(buf.clone()).finish();
    let warning = tracing::subscriber::with_default(subscriber, || warn_unsupported_flags(&cli));
    assert_eq!(warning, None);
    assert!(buf.0.lock().unwrap().is_empty());
}
