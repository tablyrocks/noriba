//! IPC server for `noriba-cli` (spec §6.3): one thread accepts connections,
//! each connection reads one request line, queues the request for Phase A
//! and waits up to `REPLY_TIMEOUT` for the answer. Same-user only: a Windows
//! named pipe whose security descriptor admits only the owner and SYSTEM,
//! or a unix domain socket with mode 0600 in the per-user temp directory.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_pty::WakeFn;
use noriba_viewer::protocol::{
    IpcRequest, IpcResponse, MAX_REQUEST_BYTES, decode_request, encode_response, ipc_endpoint_name,
};

/// How long a client waits for the GUI's answer.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// A request waiting for `App` (Phase A) to answer it.
pub struct PendingRequest {
    pub request: IpcRequest,
    reply: SyncSender<IpcResponse>,
}

impl PendingRequest {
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

/// Read one request line (at most `MAX_REQUEST_BYTES`) and answer it.
/// Returns the stream so the caller can finish the connection.
fn serve<S: Read + Write>(
    stream: S,
    queue: &SyncSender<PendingRequest>,
    wake: &Mutex<Option<WakeFn>>,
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
                let (tx, rx) = mpsc::sync_channel(1);
                if queue.send(PendingRequest { request, reply: tx }).is_err() {
                    IpcResponse::err("noriba is shutting down")
                } else {
                    if let Some(w) = wake.lock().ok().and_then(|g| g.clone()) {
                        w();
                    }
                    rx.recv_timeout(REPLY_TIMEOUT)
                        .unwrap_or_else(|_| IpcResponse::err("noriba is not responding"))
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
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    impl IpcServer {
        pub fn start(endpoint: String) -> std::io::Result<IpcServer> {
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
                                // A client that never sends must not pin a thread.
                                let _ = s.set_read_timeout(Some(REPLY_TIMEOUT));
                                let (tx, wake) = (tx.clone(), wake.clone());
                                let _ = std::thread::Builder::new()
                                    .name("noriba-viewer-ipc-conn".into())
                                    .spawn(move || {
                                        serve(s, &tx, &wake);
                                    });
                            }
                        }
                    })?;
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
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, NAMED_PIPE_MODE,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
        PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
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

    impl IpcServer {
        pub fn start(endpoint: String) -> std::io::Result<IpcServer> {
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
                    .spawn(move || accept_loop(name, sd, first, tx, wake, stop))?;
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
                    let h = owned.into_raw();
                    // SAFETY: ownership of the handle moves into the File.
                    let file = unsafe { std::fs::File::from_raw_handle(h.0 as *mut _) };
                    let file = serve(file, &tx, &wake);
                    // SAFETY: the handle is still open (owned by `file`).
                    unsafe {
                        // Let the client read the reply before the pipe goes away.
                        let _ = FlushFileBuffers(h);
                        let _ = DisconnectNamedPipe(h);
                    }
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
