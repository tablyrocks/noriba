//! Native PTY backend built on `portable-pty`'s cross-platform API:
//! ConPTY on Windows, `openpty` on unix (macOS / Linux). This file uses
//! no OS-specific calls itself — portable-pty owns `openpty`,
//! `TIOCSWINSZ` (inside `MasterPty::resize`) and `waitpid` (inside
//! `Child::wait`). The public API (`NativePty`, `PtySpec`, `WakeFn`, and
//! the `Pty` trait implementation) is stable across platforms.

use crate::traits::{ProcessExitStatus, Pty, PtyError};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

pub struct PtySpec {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub cols: u16,
    pub rows: u16,
    /// Working directory to launch the child process in. `None` inherits
    /// noriba's own cwd. WSL launches must leave this `None` and pass
    /// `--cd <path>` in `args` instead — the WSL init cwd is inside the
    /// distro, not on the Win32 side.
    pub cwd: Option<PathBuf>,
    /// Extra environment for the child, applied in order on top of
    /// noriba's own environment (which the child inherits as before). A key
    /// that already exists is overridden; a later duplicate wins. Empty =
    /// exactly the inherited environment (v0.5.0-mac.5a: every PowerShell
    /// and WSL launch keeps this empty; the macOS login shell uses it for
    /// `ZDOTDIR` / `NORIBA_BASH_LOGIN` / `TERM_PROGRAM`).
    pub env: Vec<(String, String)>,
}

/// Callback invoked by the reader thread every time a chunk of PTY output has
/// been enqueued for the consumer, AND by the child-waiter thread once the
/// shell process exits. Used by the GUI to nudge the message loop (e.g.
/// `PostMessage(WM_APP+1)`) so that repaints follow shell output — and shell
/// exits — even when the user is not typing.
///
/// `Arc` (rather than `Box`) so the same closure can be cloned into both the
/// reader thread and the waiter thread; `Sync` because both threads may fire
/// it concurrently on shell EOF.
pub type WakeFn = Arc<dyn Fn() + Send + Sync + 'static>;

/// Size of one read from the PTY master by the reader thread; each read
/// becomes at most one queued chunk.
const READ_CHUNK_BYTES: usize = 4096;

/// Upper bound on PTY output buffered inside noriba (queued chunks between
/// the reader thread and `read`). When the queue is full the reader thread
/// blocks in `send`, the kernel PTY buffer fills, and the child blocks on
/// write — standard terminal backpressure. Without it a flood (`yes`,
/// `ls -R`) piles up an unbounded backlog that keeps replaying long after
/// Ctrl+C killed the child. The chunk `read` is currently handing out and
/// the one the blocked reader thread holds add at most two more chunks.
const MAX_BUFFERED_BYTES: usize = 256 * 1024;

/// Capacity of the reader-thread queue, in chunks.
const QUEUE_CHUNKS: usize = MAX_BUFFERED_BYTES / READ_CHUNK_BYTES;

pub struct NativePty {
    /// Declared first so it drops first (fields drop in declaration
    /// order). A reader thread blocked in `send` on a full queue is then
    /// released before `master` drops. On Windows dropping `master` runs
    /// `ClosePseudoConsole`, which (before Windows 11 24H2) waits for
    /// conhost to flush its final output into the pipe — if nobody is
    /// draining that pipe the call never returns and the GUI thread hangs.
    reader_rx: Receiver<Vec<u8>>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    /// Chunk currently being handed out by `read`, consumed from
    /// `read_pos` on. Advancing an offset keeps `read` O(bytes copied)
    /// instead of memmoving the remaining backlog on every call.
    read_chunk: Vec<u8>,
    read_pos: usize,
    alive: Arc<AtomicBool>,
    exit_status: Arc<std::sync::Mutex<Option<ProcessExitStatus>>>,
}

fn io_err<E: std::fmt::Display>(msg: &str, e: E) -> PtyError {
    PtyError::Io(format!("{msg}: {e}"))
}

/// Recover the signal name from a portable-pty `ExitStatus`'s `Display`
/// output. portable-pty 0.8.1 keeps the `strsignal` text private and only
/// formats it as `"Terminated by {sig}"`; every other status prints
/// `"Success"` or `"Exited with code {code}"`, and the Windows backend never
/// produces a signal at all. Returns `None` when no (non-empty) signal name
/// is present.
pub fn signal_from_display(s: &str) -> Option<String> {
    s.strip_prefix("Terminated by ")
        .filter(|sig| !sig.is_empty())
        .map(str::to_owned)
}

impl NativePty {
    pub fn spawn(spec: PtySpec) -> Result<Self, PtyError> {
        Self::spawn_with_wake(spec, None)
    }

    /// Same as `spawn`, but takes an optional `wake` callback that is invoked
    /// from the reader thread whenever a fresh chunk of output has been made
    /// available. Callers that drive their own event loop can use this to
    /// schedule a redraw (e.g. `InvalidateRect` on Windows) so that
    /// background shell output is displayed without waiting for user input.
    pub fn spawn_with_wake(spec: PtySpec, wake: Option<WakeFn>) -> Result<Self, PtyError> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: spec.rows,
                cols: spec.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| io_err("openpty", e))?;

        let mut cmd = CommandBuilder::new(&spec.exe);
        for a in &spec.args {
            cmd.arg(a);
        }
        if let Some(cwd) = &spec.cwd {
            cmd.cwd(cwd);
        }
        for (key, value) in &spec.env {
            cmd.env(key, value);
        }
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| io_err("spawn_command", e))?;
        drop(pair.slave);

        let writer = pair
            .master
            .take_writer()
            .map_err(|e| io_err("take_writer", e))?;
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| io_err("try_clone_reader", e))?;

        let alive = Arc::new(AtomicBool::new(true));
        let alive_reader = alive.clone();
        let exit_status = Arc::new(std::sync::Mutex::new(None));
        // Reader and waiter both need to fire `wake` — reader on fresh
        // output, waiter on shell exit. Clone the `Arc` for the reader now
        // and move the original into the waiter thread below.
        let wake_reader = wake.as_ref().map(Arc::clone);
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(QUEUE_CHUNKS);
        // Optional PTY-side hex dump. If NORIBA_PTY_DUMP=<path> is set at spawn,
        // every chunk read from ConPTY is appended to that file in a two-line
        // "hex + ascii" format. Useful for /diff investigation where the
        // controlling app (Ink / tmux / vim) emits sequences we need to see
        // verbatim, not just as parsed events. File is owned by this thread
        // and dropped on shell exit so no explicit close is needed.
        let mut pty_dump: Option<BufWriter<File>> = std::env::var("NORIBA_PTY_DUMP")
            .ok()
            .and_then(|path| File::create(&path).ok())
            .map(BufWriter::new);
        thread::spawn(move || {
            let mut buf = [0u8; READ_CHUNK_BYTES];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Some(f) = pty_dump.as_mut() {
                            let hex: String = buf[..n]
                                .iter()
                                .map(|b| format!("{:02x}", b))
                                .collect::<Vec<_>>()
                                .join(" ");
                            let asc: String = buf[..n]
                                .iter()
                                .map(|b| {
                                    if (0x20..0x7f).contains(b) {
                                        *b as char
                                    } else {
                                        '.'
                                    }
                                })
                                .collect();
                            let _ = writeln!(f, "[{} bytes] hex: {}", n, hex);
                            let _ = writeln!(f, "            asc: {}", asc);
                            let _ = f.flush();
                        }
                        // Blocks while the queue is full (backpressure).
                        // `NativePty` drops `reader_rx` before `master`, so
                        // on drop a blocked `send` returns `Err` before the
                        // PTY itself is torn down.
                        if tx.send(buf[..n].to_vec()).is_err() {
                            // Windows: keep draining (and discarding) until
                            // ConPTY closes the pipe, so the concurrent
                            // `ClosePseudoConsole` in `master`'s drop can
                            // flush conhost's final output and return. Not
                            // on unix: this thread's dup of the master fd
                            // keeps the child's tty open, so draining there
                            // would never see EOF and would leak the thread
                            // and the child.
                            #[cfg(windows)]
                            while matches!(reader.read(&mut buf), Ok(n) if n > 0) {}
                            break;
                        }
                        if let Some(w) = wake_reader.as_ref() {
                            w();
                        }
                    }
                    Err(_) => break,
                }
            }
            alive_reader.store(false, Ordering::Relaxed);
            if let Some(w) = wake_reader.as_ref() {
                // Final wake so the consumer can observe the EOF/Closed state.
                w();
            }
        });

        // The waiter thread is the single exit-status path on every OS, and
        // blocks on the child process handle so a shell that exits cleanly
        // (`exit`, Ctrl-D, natural termination) still surfaces `alive =
        // false` promptly. On Windows this additionally guarantees the flip
        // happens fast: ConPTY does not always push EOF down the master pipe
        // when the child exits, so the reader thread's `read` can be slow to
        // unblock. Without this the App::render reap loop never sees the
        // session go dead and the terminal stays visible in the sidebar
        // forever after `exit`. Redundant when the reader thread wins the
        // race (both paths set `alive = false` and fire the wake); the
        // AtomicBool store is idempotent and one extra WM_NORIBA_WAKE causes
        // at most one extra paint, so a double-fire is harmless.
        let alive_waiter = alive.clone();
        let wake_waiter = wake;
        let exit_status_waiter = exit_status.clone();
        thread::spawn(move || {
            let st = match child.wait() {
                Ok(s) => ProcessExitStatus {
                    code: Some(s.exit_code()),
                    success: s.success(),
                    signal: signal_from_display(&s.to_string()),
                },
                Err(_) => ProcessExitStatus {
                    code: None,
                    success: false,
                    signal: None,
                },
            };
            if let Ok(mut lock) = exit_status_waiter.lock() {
                *lock = Some(st);
            }
            alive_waiter.store(false, Ordering::Relaxed);
            if let Some(w) = wake_waiter.as_ref() {
                w();
            }
        });

        Ok(Self {
            master: pair.master,
            writer,
            reader_rx: rx,
            read_chunk: Vec::new(),
            read_pos: 0,
            alive,
            exit_status,
        })
    }
}

/// Preserve Unicode text as synthetic character events at the ConPTY boundary.
/// Legacy UTF-8 input can produce unrelated virtual keys (e.g. ① becomes
/// VK_MENU / Alt on a Japanese Windows layout), which raw-input clients ignore.
/// Explicit Unicode key events avoid that keyboard-layout reverse mapping.
/// ConPTY translates these events back into UTF-8 for VT / WSL clients.
/// Supplementary scalars retain their original UTF-8 representation so
/// existing ConPTY surrogate handling is unchanged.
/// ASCII controls and escape sequences otherwise retain their representation.
/// An ESC immediately before encoded Unicode is also sent as a character event
/// so ConPTY does not consume it as an extra escape before the packet.
#[cfg(target_os = "windows")]
fn conpty_unicode_input(data: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;
    if data.is_ascii() {
        return Cow::Borrowed(data);
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return Cow::Borrowed(data);
    };
    let mut encoded = Vec::with_capacity(data.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let escaped_bmp = ch == '\x1b'
            && chars
                .peek()
                .is_some_and(|next| !next.is_ascii() && next.len_utf16() == 1);
        if (ch.is_ascii() && !escaped_bmp) || ch.len_utf16() == 2 {
            encoded.extend_from_slice(ch.encode_utf8(&mut [0u8; 4]).as_bytes());
        } else {
            for unit in ch.encode_utf16(&mut [0u16; 2]) {
                write!(&mut encoded, "\x1b[0;0;{unit};1;0;1_")
                    .expect("writing to an in-memory buffer");
            }
        }
    }
    Cow::Owned(encoded)
}

impl Pty for NativePty {
    fn write(&mut self, data: &[u8]) -> Result<(), PtyError> {
        if !self.alive.load(Ordering::Relaxed) {
            return Err(PtyError::Closed);
        }
        #[cfg(target_os = "windows")]
        let encoded = conpty_unicode_input(data);
        #[cfg(target_os = "windows")]
        let data = encoded.as_ref();
        self.writer
            .write_all(data)
            .map_err(|e| io_err("write", e))?;
        // Flush after every call so bracketed-paste markers (and the keys
        // pressed immediately after paste) reach the shell in one piece.
        // `portable-pty`'s master writer is buffered on Windows and previously
        // held onto the `ESC[201~` end-marker until the next write, which made
        // the shell think it was still inside a paste and echoed the Enter
        // key as `^M`. Harmless on unix, where the writer is an unbuffered fd.
        self.writer.flush().map_err(|e| io_err("flush", e))?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, PtyError> {
        // Copy out of the current chunk, pulling further chunks from the
        // reader thread only as `buf` has room, so queued output stays
        // inside the bounded channel instead of piling up here.
        //
        // An empty `buf` still polls the queue once, so it returns
        // `Err(Closed)` once the stream has ended and `Ok(0)` otherwise —
        // the same contract as `FakePty::read`.
        let mut n = 0;
        loop {
            if n > 0 && n == buf.len() {
                break;
            }
            if self.read_pos == self.read_chunk.len() {
                match self.reader_rx.try_recv() {
                    Ok(chunk) => {
                        self.read_chunk = chunk;
                        self.read_pos = 0;
                        continue;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if n == 0 && !self.alive.load(Ordering::Relaxed) {
                            return Err(PtyError::Closed);
                        }
                        break;
                    }
                }
            }
            if n == buf.len() {
                break;
            }
            let take = (self.read_chunk.len() - self.read_pos).min(buf.len() - n);
            buf[n..n + take].copy_from_slice(&self.read_chunk[self.read_pos..self.read_pos + take]);
            self.read_pos += take;
            n += take;
        }
        Ok(n)
    }

    fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| io_err("resize", e))?;
        Ok(())
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn exit_status(&self) -> Option<ProcessExitStatus> {
        self.exit_status.lock().ok().and_then(|guard| guard.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::signal_from_display;
    use portable_pty::ExitStatus;

    #[test]
    fn signal_from_display_extracts_the_strsignal_text() {
        let st = ExitStatus::with_signal("Segmentation fault: 11");
        assert_eq!(
            signal_from_display(&st.to_string()),
            Some("Segmentation fault: 11".to_string())
        );
    }

    #[test]
    fn signal_from_display_is_none_for_a_clean_exit() {
        let st = ExitStatus::with_exit_code(0);
        assert_eq!(st.to_string(), "Success");
        assert_eq!(signal_from_display(&st.to_string()), None);
    }

    #[test]
    fn signal_from_display_is_none_for_a_plain_exit_code() {
        let st = ExitStatus::with_exit_code(3);
        assert_eq!(signal_from_display(&st.to_string()), None);
    }

    #[test]
    fn signal_from_display_rejects_an_empty_signal_name() {
        assert_eq!(signal_from_display("Terminated by "), None);
        assert_eq!(signal_from_display(""), None);
    }
}
