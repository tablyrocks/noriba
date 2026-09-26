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

pub struct NativePty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    reader_rx: Receiver<Vec<u8>>,
    read_buf: Vec<u8>,
    alive: Arc<AtomicBool>,
    exit_status: Arc<std::sync::Mutex<Option<ProcessExitStatus>>>,
}

fn io_err<E: std::fmt::Display>(msg: &str, e: E) -> PtyError {
    PtyError::Io(format!("{msg}: {e}"))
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
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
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
            let mut buf = [0u8; 4096];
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
                        if tx.send(buf[..n].to_vec()).is_err() {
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

        // The waiter thread is the single exit-status path on every OS.
        // On Windows it additionally guarantees `alive = false` promptly,
        // because ConPTY does not always push EOF down the master pipe
        // when the child exits.
        // Waiter thread — blocks on the child process handle so a shell that
        // exits cleanly (`exit`, Ctrl-D, natural termination) still surfaces
        // `alive = false` even when Windows ConPTY does not push EOF down the
        // master pipe fast enough for the reader thread's `read` to unblock.
        // Without this the App::render reap loop never sees the session go
        // dead and the terminal stays visible in the sidebar forever after
        // `exit`. Redundant when the reader thread wins the race (both paths
        // set `alive = false` and fire the wake); the AtomicBool store is
        // idempotent and one extra WM_NORIBA_WAKE causes at most one extra
        // paint, so a double-fire is harmless.
        let alive_waiter = alive.clone();
        let wake_waiter = wake;
        let exit_status_waiter = exit_status.clone();
        thread::spawn(move || {
            let st = match child.wait() {
                Ok(s) => ProcessExitStatus {
                    code: Some(s.exit_code()),
                    success: s.success(),
                },
                Err(_) => ProcessExitStatus {
                    code: None,
                    success: false,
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
            read_buf: Vec::new(),
            alive,
            exit_status,
        })
    }
}

impl Pty for NativePty {
    fn write(&mut self, data: &[u8]) -> Result<(), PtyError> {
        if !self.alive.load(Ordering::Relaxed) {
            return Err(PtyError::Closed);
        }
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
        // Drain any pending chunks from the reader thread into our internal buffer.
        loop {
            match self.reader_rx.try_recv() {
                Ok(mut chunk) => self.read_buf.append(&mut chunk),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.read_buf.is_empty() && !self.alive.load(Ordering::Relaxed) {
                        return Err(PtyError::Closed);
                    }
                    break;
                }
            }
        }
        let n = self.read_buf.len().min(buf.len());
        buf[..n].copy_from_slice(&self.read_buf[..n]);
        self.read_buf.drain(..n);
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
        self.exit_status.lock().ok().and_then(|guard| *guard)
    }
}
