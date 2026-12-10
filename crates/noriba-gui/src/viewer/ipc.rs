//! IPC server for `noriba-cli` (spec §6.3): one thread accepts connections,
//! each connection reads one request line, queues the request for Phase A
//! and waits for the answer up to the request's own deadline
//! (`IpcRequest::reply_secs`: 5 s, 30 s for the requests the viewer page
//! answers, v0.5.14). Same-user only: a Windows
//! named pipe whose security descriptor admits only the owner and SYSTEM,
//! or a unix domain socket with mode 0600 in the per-user temp directory.
//! A client that stalls cannot pin a connection thread: unix sockets get
//! read / write timeouts of `IO_TIMEOUT`, and on Windows a watchdog cancels
//! the connection's blocking pipe I/O once `CONNECTION_DEADLINE` has passed.
//! Once a request is decoded both limits are moved to cover its reply
//! deadline plus `ANSWER_GRACE` (plus `WRITE_GRACE` to write the answer);
//! reading the request keeps the short limit.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_pty::WakeFn;
use noriba_viewer::protocol::{
    IpcRequest, IpcResponse, MAX_REQUEST_BYTES, NOT_RESPONDING, REPLY_SECS, decode_request,
    encode_response, ipc_endpoint_name,
};

/// How long a client waits for the GUI's answer to an ordinary request.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(REPLY_SECS);

/// How much longer than its reply deadline a connection waits for the
/// answer: a request parked for the viewer page gets its deadline from the
/// UI thread, which starts it later than the decode, and its "did not
/// answer" must still reach the client (v0.5.14). The CLI waits
/// `reply_secs() + 5`, so this plus `WRITE_GRACE` stays below 5 s.
const ANSWER_GRACE: Duration = Duration::from_secs(2);

/// Added to the answer wait for writing the answer.
const WRITE_GRACE: Duration = Duration::from_secs(1);

/// Unix: the read / write timeout of each connection.
#[cfg(unix)]
const IO_TIMEOUT: Duration = REPLY_TIMEOUT;

/// Windows: how long one connection may take in all (reading the request,
/// waiting for the answer, writing it and letting the client read it)
/// before its blocking pipe I/O is cancelled.
#[cfg(windows)]
const CONNECTION_DEADLINE: Duration = Duration::from_secs(16);

/// A request waiting for `App` (Phase A) to answer it.
pub struct PendingRequest {
    pub request: IpcRequest,
    /// When the IPC server decoded the request: a job's deadline counts from here, not from when Phase A gets to it.
    pub accepted_at: Instant,
    reply: SyncSender<IpcResponse>,
}

impl PendingRequest {
    /// A request and the receiver its answer arrives on.
    pub fn pair(request: IpcRequest) -> (PendingRequest, Receiver<IpcResponse>) {
        Self::pair_accepted_at(request, Instant::now())
    }

    /// `pair` with the acceptance time given (tests make an old request).
    pub fn pair_accepted_at(
        request: IpcRequest,
        accepted_at: Instant,
    ) -> (PendingRequest, Receiver<IpcResponse>) {
        let (reply, rx) = mpsc::sync_channel(1);
        (
            PendingRequest {
                request,
                accepted_at,
                reply,
            },
            rx,
        )
    }

    pub fn reply(self, r: IpcResponse) {
        let _ = self.reply.send(r);
    }
}

pub struct IpcServer {
    endpoint: String,
    queue: Receiver<PendingRequest>,
    wake: Arc<Mutex<Option<WakeFn>>>,
    stop: Arc<AtomicBool>,
}

/// How long a connection waits for the answer to `request`.
fn answer_wait(request: &IpcRequest) -> Duration {
    Duration::from_secs(request.reply_secs()) + ANSWER_GRACE
}

/// Read one request line (at most `MAX_REQUEST_BYTES`) and answer it.
/// `extend` is called once the request is decoded with the time its answer
/// may take, so the caller can move the connection's I/O limit past it.
/// Returns the stream so the caller can finish the connection.
fn serve<S: Read + Write>(
    stream: S,
    queue: &SyncSender<PendingRequest>,
    wake: &Mutex<Option<WakeFn>>,
    extend: &mut dyn FnMut(Duration),
) -> S {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let read = (&mut reader)
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_until(b'\n', &mut line);
    let response = match read {
        Ok(_) if line.len() > MAX_REQUEST_BYTES => IpcResponse::err("request too large"),
        Ok(_) => match std::str::from_utf8(&line)
            .map_err(|e| e.to_string())
            .and_then(|s| decode_request(s.trim_end()))
        {
            Ok(request) => {
                let wait = answer_wait(&request);
                extend(wait);
                let (pending, rx) = PendingRequest::pair(request);
                if queue.send(pending).is_err() {
                    IpcResponse::err("noriba is shutting down")
                } else {
                    if let Some(w) = wake.lock().ok().and_then(|g| g.clone()) {
                        w();
                    }
                    rx.recv_timeout(wait)
                        .unwrap_or_else(|_| IpcResponse::err(NOT_RESPONDING))
                }
            }
            Err(e) => IpcResponse::err(format!("bad request: {e}")),
        },
        Err(e) => IpcResponse::err(format!("read failed: {e}")),
    };
    let mut stream = reader.into_inner();
    let _ = stream.write_all(encode_response(&response).as_bytes());
    let _ = stream.flush();
    stream
}

/// The endpoint this process serves: the pipe name on Windows, the socket's
/// absolute path on unix.
pub fn endpoint_for_this_process() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = ipc_endpoint_name(
        &crate::platform::single_instance::instance_key_for_exe(&exe),
        std::process::id(),
    );
    if cfg!(windows) {
        name
    } else {
        endpoint_dir().join(name).display().to_string()
    }
}

#[cfg(target_os = "macos")]
fn endpoint_dir() -> std::path::PathBuf {
    crate::platform::macos::single_instance::user_temp_dir()
}

#[cfg(not(target_os = "macos"))]
fn endpoint_dir() -> std::path::PathBuf {
    std::env::temp_dir()
}

impl IpcServer {
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn set_wake(&self, wake: WakeFn) {
        if let Ok(mut g) = self.wake.lock() {
            *g = Some(wake);
        }
    }

    pub fn try_recv(&self) -> Option<PendingRequest> {
        self.queue.try_recv().ok()
    }

    pub fn start(endpoint: String) -> std::io::Result<IpcServer> {
        #[cfg(unix)]
        let limit = IO_TIMEOUT;
        #[cfg(windows)]
        let limit = CONNECTION_DEADLINE;
        Self::start_with_io_limit(endpoint, limit)
    }
}

/// The unix sockets of the servers alive in this process. AppKit ends the
/// process with `exit()` right after `applicationWillTerminate:`, so no
/// `IpcServer` is dropped then: that callback calls
/// `remove_sockets_at_exit` instead.
#[cfg(unix)]
static LIVE_SOCKETS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

/// Remove the socket of every live server (the process is about to exit
/// without dropping them). Touches no `App` state; a no-op on Windows,
/// whose pipes go away with the process.
pub fn remove_sockets_at_exit() {
    #[cfg(unix)]
    remove_live_sockets_where(|_| true);
}

/// `remove_sockets_at_exit` limited to the sockets `pick` selects (tests run
/// several servers at once and must not remove each other's).
#[cfg(unix)]
#[doc(hidden)]
pub fn remove_live_sockets_where(pick: impl Fn(&std::path::Path) -> bool) {
    let mut live = LIVE_SOCKETS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    live.retain(|p| {
        if pick(p) {
            let _ = std::fs::remove_file(p);
            false
        } else {
            true
        }
    });
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    impl IpcServer {
        /// `start` with another per-read / per-write timeout (tests).
        #[doc(hidden)]
        pub fn start_with_io_limit(
            endpoint: String,
            io_timeout: Duration,
        ) -> std::io::Result<IpcServer> {
            let mut path = std::path::PathBuf::from(&endpoint);
            if !path.is_absolute() {
                path = endpoint_dir().join(&endpoint);
            }
            // A stale socket of a crashed predecessor with the same pid.
            let _ = std::fs::remove_file(&path);
            let listener = UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            let (tx, rx) = mpsc::sync_channel::<PendingRequest>(64);
            let wake: Arc<Mutex<Option<WakeFn>>> = Arc::new(Mutex::new(None));
            let stop = Arc::new(AtomicBool::new(false));
            {
                let (wake, stop) = (wake.clone(), stop.clone());
                std::thread::Builder::new()
                    .name("noriba-viewer-ipc".into())
                    .spawn(move || {
                        for conn in listener.incoming() {
                            if stop.load(Ordering::SeqCst) {
                                break;
                            }
                            if let Ok(s) = conn {
                                // A client that never sends (or never reads
                                // the answer) must not pin a thread.
                                let _ = s.set_read_timeout(Some(io_timeout));
                                let _ = s.set_write_timeout(Some(io_timeout));
                                let (tx, wake) = (tx.clone(), wake.clone());
                                let _ = std::thread::Builder::new()
                                    .name("noriba-viewer-ipc-conn".into())
                                    .spawn(move || {
                                        // The timeouts are socket options: a
                                        // clone sets them for `s` as well.
                                        let control = s.try_clone().ok();
                                        let mut extend = |wait: Duration| {
                                            if let Some(c) = &control {
                                                let limit = Some(wait + WRITE_GRACE);
                                                let _ = c.set_read_timeout(limit);
                                                let _ = c.set_write_timeout(limit);
                                            }
                                        };
                                        serve(s, &tx, &wake, &mut extend);
                                    });
                            }
                        }
                    })?;
            }
            if let Ok(mut live) = LIVE_SOCKETS.lock() {
                live.push(path.clone());
            }
            Ok(IpcServer {
                endpoint: path.display().to_string(),
                queue: rx,
                wake,
                stop,
            })
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the blocked `accept`.
            let _ = UnixStream::connect(&self.endpoint);
            let _ = std::fs::remove_file(&self.endpoint);
            if let Ok(mut live) = LIVE_SOCKETS.lock() {
                let path = std::path::Path::new(&self.endpoint);
                live.retain(|p| p != path);
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    };
    use windows::Win32::System::IO::CancelSynchronousIo;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, NAMED_PIPE_MODE,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThreadId, OpenProcessToken, OpenThread, THREAD_TERMINATE,
    };
    use windows::core::{PCWSTR, PWSTR};

    /// The current user's SID as a string, from the process token. `OW`
    /// (OWNER RIGHTS) is not used: for an elevated process the default owner
    /// is BUILTIN\Administrators, which would admit other administrators.
    fn current_user_sid_string() -> std::io::Result<String> {
        let mut token = HANDLE::default();
        // SAFETY: a valid out pointer; the token handle is closed below.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let result = (|| {
            let mut len = 0u32;
            // SAFETY: the first call only reports the needed size.
            let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut len) };
            if len == 0 {
                return Err(std::io::Error::last_os_error());
            }
            // 8-byte aligned buffer for TOKEN_USER.
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            // SAFETY: `buf` is at least `len` bytes.
            unsafe {
                GetTokenInformation(
                    token,
                    TokenUser,
                    Some(buf.as_mut_ptr().cast()),
                    len,
                    &mut len,
                )
            }
            .map_err(|e| std::io::Error::other(e.to_string()))?;
            // SAFETY: the buffer now holds a TOKEN_USER.
            let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
            let mut wide = PWSTR::null();
            // SAFETY: `sid` points into `buf`, which outlives the call.
            unsafe { ConvertSidToStringSidW(sid, &mut wide) }
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            // SAFETY: a NUL-terminated string allocated with LocalAlloc.
            let text = unsafe { wide.to_string() };
            // SAFETY: freeing the allocation made by the conversion call.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(wide.0.cast())));
            }
            text.map_err(|e| std::io::Error::other(e.to_string()))
        })();
        // SAFETY: the token handle was opened above.
        unsafe {
            let _ = CloseHandle(token);
        }
        result
    }

    /// The current user and SYSTEM only (generic all); protected from inheritance.
    struct Descriptor(PSECURITY_DESCRIPTOR);

    // SAFETY: the descriptor is immutable heap memory owned by this value
    // and only read by `CreateNamedPipeW`.
    unsafe impl Send for Descriptor {}

    impl Descriptor {
        fn new() -> std::io::Result<Self> {
            let sddl = format!("D:P(A;;GA;;;{})(A;;GA;;;SY)", current_user_sid_string()?);
            let wide: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
            let mut psd = PSECURITY_DESCRIPTOR::default();
            // SAFETY: a valid NUL-terminated SDDL string and a valid out pointer.
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(wide.as_ptr()),
                    SDDL_REVISION_1,
                    &mut psd,
                    None,
                )
            }
            .map_err(|e| std::io::Error::other(e.to_string()))?;
            Ok(Self(psd))
        }
    }

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: allocated by the conversion call with LocalAlloc.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.0)));
            }
        }
    }

    fn create_instance(name: &[u16], sd: &Descriptor, first: bool) -> std::io::Result<HANDLE> {
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0.0,
            bInheritHandle: false.into(),
        };
        let mut open_mode = PIPE_ACCESS_DUPLEX;
        if first {
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let pipe_mode: NAMED_PIPE_MODE =
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: `name` is NUL-terminated and `sa` outlives the call.
        let h = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                open_mode,
                pipe_mode,
                PIPE_UNLIMITED_INSTANCES,
                65536,
                65536,
                0,
                Some(&sa),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        Ok(h)
    }

    struct SendHandle(HANDLE);
    // SAFETY: a kernel handle value may be used from any thread.
    unsafe impl Send for SendHandle {}

    /// A connected pipe instance on its way to its connection thread. If the
    /// thread is never started (spawn failure drops the closure), `Drop`
    /// disconnects and closes the instance so it does not leak.
    struct ConnectedPipe(HANDLE);
    // SAFETY: a kernel handle value may be used from any thread.
    unsafe impl Send for ConnectedPipe {}

    impl ConnectedPipe {
        fn into_raw(self) -> HANDLE {
            let h = self.0;
            std::mem::forget(self);
            h
        }
    }

    impl Drop for ConnectedPipe {
        fn drop(&mut self) {
            // SAFETY: we own the handle.
            unsafe {
                let _ = DisconnectNamedPipe(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// A thread handle closed on drop (also when the watchdog thread that
    /// owns it is never started).
    struct OwnedThread(HANDLE);
    // SAFETY: a kernel handle value may be used from any thread.
    unsafe impl Send for OwnedThread {}

    impl Drop for OwnedThread {
        fn drop(&mut self) {
            // SAFETY: we own the handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Cancels the calling thread's blocking pipe I/O once `deadline` has
    /// passed, and again every 100 ms until dropped, so a client that never
    /// sends its request or never reads the answer cannot pin the
    /// connection thread (`CancelSynchronousIo` makes the `ReadFile` /
    /// `WriteFile` / `FlushFileBuffers` fail). Dropping it joins the watchdog,
    /// so no cancel can reach the thread after the connection is done.
    struct IoWatchdog {
        done: Option<mpsc::Sender<()>>,
        thread: Option<std::thread::JoinHandle<()>>,
        /// When the cancelling starts; only ever moved later (`extend`).
        until: Arc<Mutex<Instant>>,
    }

    impl IoWatchdog {
        fn arm(deadline: Duration) -> Option<Self> {
            // SAFETY: opening the current thread; the handle is owned below.
            let target = OwnedThread(
                unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) }.ok()?,
            );
            let (done, rx) = mpsc::channel::<()>();
            let until = Arc::new(Mutex::new(Instant::now() + deadline));
            let thread = {
                let until = until.clone();
                std::thread::Builder::new()
                    .name("noriba-viewer-ipc-watchdog".into())
                    .spawn(move || {
                        let target = target;
                        loop {
                            let at = *until.lock().unwrap_or_else(|e| e.into_inner());
                            let left = at.saturating_duration_since(Instant::now());
                            let wait = if left.is_zero() {
                                // SAFETY: a valid thread handle with
                                // THREAD_TERMINATE; fails harmlessly when no
                                // I/O is pending.
                                unsafe {
                                    let _ = CancelSynchronousIo(target.0);
                                }
                                Duration::from_millis(100)
                            } else {
                                left
                            };
                            if !matches!(
                                rx.recv_timeout(wait),
                                Err(mpsc::RecvTimeoutError::Timeout)
                            ) {
                                break;
                            }
                        }
                    })
                    .ok()?
            };
            Some(Self {
                done: Some(done),
                thread: Some(thread),
                until,
            })
        }

        /// Start cancelling no earlier than `until` (never brings the
        /// deadline forward).
        fn extend(&self, until: Instant) {
            let mut at = self.until.lock().unwrap_or_else(|e| e.into_inner());
            if until > *at {
                *at = until;
            }
        }
    }

    impl Drop for IoWatchdog {
        fn drop(&mut self) {
            drop(self.done.take());
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    impl IpcServer {
        /// `start` with another connection deadline (tests).
        #[doc(hidden)]
        pub fn start_with_io_limit(
            endpoint: String,
            deadline: Duration,
        ) -> std::io::Result<IpcServer> {
            let name: Vec<u16> = endpoint.encode_utf16().chain(Some(0)).collect();
            let sd = Descriptor::new()?;
            // Fails with ERROR_ACCESS_DENIED when a pipe of that name exists.
            let first = SendHandle(create_instance(&name, &sd, true)?);
            let (tx, rx) = mpsc::sync_channel::<PendingRequest>(64);
            let wake: Arc<Mutex<Option<WakeFn>>> = Arc::new(Mutex::new(None));
            let stop = Arc::new(AtomicBool::new(false));
            {
                let (wake, stop) = (wake.clone(), stop.clone());
                std::thread::Builder::new()
                    .name("noriba-viewer-ipc".into())
                    .spawn(move || accept_loop(name, sd, first, tx, wake, stop, deadline))?;
            }
            Ok(IpcServer {
                endpoint,
                queue: rx,
                wake,
                stop,
            })
        }
    }

    fn accept_loop(
        name: Vec<u16>,
        sd: Descriptor,
        first: SendHandle,
        tx: SyncSender<PendingRequest>,
        wake: Arc<Mutex<Option<WakeFn>>>,
        stop: Arc<AtomicBool>,
        deadline: Duration,
    ) {
        let mut next = Some(first);
        loop {
            let handle = match next.take() {
                Some(h) => h.0,
                None => {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    match create_instance(&name, &sd, false) {
                        Ok(h) => h,
                        Err(e) => {
                            tracing::warn!(error = %e, "viewer IPC: cannot create a pipe instance");
                            std::thread::sleep(Duration::from_millis(200));
                            continue;
                        }
                    }
                }
            };
            // SAFETY: a valid pipe handle in blocking mode.
            let connected = match unsafe { ConnectNamedPipe(handle, None) } {
                Ok(()) => true,
                Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
            };
            if !connected || stop.load(Ordering::SeqCst) {
                // SAFETY: we own the handle.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                continue;
            }
            // Create the next listening instance BEFORE handing this one off,
            // so the name always has a listening instance: no window in which
            // another user could create the pipe or a concurrent client gets
            // "not found" / "busy". A failure is retried at the top of the loop.
            match create_instance(&name, &sd, false) {
                Ok(h) => next = Some(SendHandle(h)),
                Err(e) => {
                    tracing::warn!(error = %e, "viewer IPC: cannot create a pipe instance");
                }
            }
            let (tx, wake) = (tx.clone(), wake.clone());
            let owned = ConnectedPipe(handle);
            // A spawn failure drops the closure and with it `owned`, which
            // disconnects and closes the instance.
            let _ = std::thread::Builder::new()
                .name("noriba-viewer-ipc-conn".into())
                .spawn(move || {
                    let watchdog = IoWatchdog::arm(deadline);
                    if watchdog.is_none() {
                        tracing::warn!("viewer IPC: no watchdog for this connection");
                    }
                    let h = owned.into_raw();
                    // SAFETY: ownership of the handle moves into the File.
                    let file = unsafe { std::fs::File::from_raw_handle(h.0 as *mut _) };
                    let mut extend = |wait: Duration| {
                        if let Some(w) = &watchdog {
                            w.extend(Instant::now() + wait + WRITE_GRACE);
                        }
                    };
                    let file = serve(file, &tx, &wake, &mut extend);
                    // SAFETY: the handle is still open (owned by `file`).
                    unsafe {
                        // Let the client read the reply before the pipe goes away.
                        let _ = FlushFileBuffers(h);
                        let _ = DisconnectNamedPipe(h);
                    }
                    drop(watchdog);
                    drop(file);
                });
        }
    }

    impl Drop for IpcServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the blocked `ConnectNamedPipe`.
            let _ = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.endpoint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_viewer::protocol::PAGE_REPLY_SECS;

    /// A parked request's deadline starts on the UI thread after the
    /// decode, so the connection must wait past it for the "did not
    /// answer" (review fix, Task 4) and still answer before the CLI, which
    /// waits `reply_secs() + 5`, gives up.
    #[test]
    fn the_answer_wait_outlasts_the_park_deadline_and_ends_before_the_cli() {
        let find = IpcRequest::Find {
            terminal: "t".into(),
            query: "q".into(),
            list: false,
            nth: None,
        };
        assert!(answer_wait(&find) >= Duration::from_secs(PAGE_REPLY_SECS + 1));
        for req in [
            find,
            IpcRequest::Close {
                terminal: "t".into(),
                slot: None,
            },
        ] {
            let cli = Duration::from_secs(req.reply_secs() + 5);
            assert!(answer_wait(&req) + WRITE_GRACE < cli, "{req:?}");
        }
    }
}
