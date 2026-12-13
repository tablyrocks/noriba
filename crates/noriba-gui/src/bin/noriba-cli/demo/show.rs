//! Display of the rehearsal's agents and controller (#370): colours, the
//! "thinking" spinner and step lines. It only writes ANSI SGR and `\r`
//! rewrites to the writer it is given and never asks the terminal anything.

use std::io::Write;
use std::time::Duration;

const RESET: &str = "\x1b[0m";

/// The colour of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// No colour.
    Plain,
    /// A received message.
    Cyan,
    /// Something is in progress or odd but not fatal.
    Yellow,
    /// A reply that went out.
    Green,
    /// A failure.
    Red,
    /// Side information.
    Dim,
}

impl Style {
    fn sgr(self) -> &'static str {
        match self {
            Style::Plain => "",
            Style::Cyan => "\x1b[36m",
            Style::Yellow => "\x1b[33m",
            Style::Green => "\x1b[32m",
            Style::Red => "\x1b[31m",
            Style::Dim => "\x1b[2m",
        }
    }
}

/// One line in `style`. `text` must already be display-safe: it may span
/// several lines but must hold no control character besides `\n`.
pub(crate) fn line(out: &mut dyn Write, style: Style, text: &str) {
    // A closed output has nothing left to tell, and the loop must go on.
    let _ = match style {
        Style::Plain => writeln!(out, "{text}"),
        _ => writeln!(out, "{}{text}{RESET}", style.sgr()),
    };
    let _ = out.flush();
}

const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// The time between two spinner frames (about 10 fps).
pub(crate) const SPINNER_STEP: Duration = Duration::from_millis(100);

/// Frame `index` of the yellow spinner: `\r` first, so each frame rewrites the line.
pub(crate) fn spinner_frame(index: usize) -> String {
    format!(
        "\r{}{} thinking...{RESET}",
        Style::Yellow.sgr(),
        SPINNER_FRAMES[index % SPINNER_FRAMES.len()]
    )
}

/// Shows the spinner for `total`, one frame per `step`, then wipes its line.
/// It sleeps for real, so a caller that must stay fast does not call it.
pub(crate) fn thinking(out: &mut dyn Write, total: Duration, step: Duration) {
    let frames = if step.is_zero() {
        0
    } else {
        (total.as_nanos() / step.as_nanos()) as usize
    };
    for i in 0..frames {
        let _ = write!(out, "{}", spinner_frame(i));
        let _ = out.flush();
        std::thread::sleep(step);
    }
    let _ = write!(out, "\r\x1b[2K");
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(buf: Vec<u8>) -> String {
        String::from_utf8(buf).expect("utf-8 output")
    }

    #[test]
    fn a_line_is_wrapped_in_its_colour_and_ends_the_colour() {
        let mut buf = Vec::new();
        line(&mut buf, Style::Green, "replied: x");
        assert_eq!(text(buf), "\x1b[32mreplied: x\x1b[0m\n");
    }

    #[test]
    fn a_plain_line_has_no_escape_at_all() {
        let mut buf = Vec::new();
        line(&mut buf, Style::Plain, "[demo-worker] waiting");
        assert_eq!(text(buf), "[demo-worker] waiting\n");
    }

    #[test]
    fn spinner_frames_rewrite_the_line_and_cycle() {
        let first = spinner_frame(0);
        assert!(first.starts_with("\r\x1b[33m"), "{first:?}");
        assert!(first.contains("thinking..."), "{first:?}");
        assert_ne!(first, spinner_frame(1));
        assert_eq!(first, spinner_frame(SPINNER_FRAMES.len()));
    }

    #[test]
    fn thinking_draws_one_frame_per_step_and_wipes_the_line() {
        let mut buf = Vec::new();
        thinking(
            &mut buf,
            Duration::from_millis(30),
            Duration::from_millis(10),
        );
        let shown = text(buf);
        assert_eq!(shown.matches("thinking...").count(), 3);
        assert!(shown.ends_with("\r\x1b[2K"), "{shown:?}");
    }

    #[test]
    fn thinking_with_no_time_only_wipes() {
        let mut buf = Vec::new();
        thinking(&mut buf, Duration::ZERO, SPINNER_STEP);
        assert_eq!(text(buf), "\r\x1b[2K");
    }
}
