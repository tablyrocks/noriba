//! Spawns external commands with a timeout. Every command runs in its own
//! process-tree container (a Job Object on Windows, a process group on unix),
//! so a timeout, or leftovers after a normal exit, kill only what this runner
//! started, never an unrelated process such as a running noriba.exe.
//!
//! Unix caveat: portable-pty children call `setsid()`, so the shells a timed-out
//! test binary spawned through a PTY leave the process group and escape
//! `kill(-pgid)`; they may stay orphaned. This cannot hang the runner, because
//! those shells do not hold the output pipe.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    /// Terminated by a signal (unix) or without an exit code.
    Abnormal(Option<i32>),
    TimedOut,
}

impl Exit {
    pub fn success(&self) -> bool {
        *self == Exit::Code(0)
    }
}

#[derive(Debug, Clone)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

impl Cmd {
    pub fn new(program: impl Into<PathBuf>) -> Cmd {
        Cmd {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            timeout: Duration::from_secs(40 * 60),
        }
    }

    pub fn arg(mut self, a: impl Into<String>) -> Cmd {
        self.args.push(a.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Cmd
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Cmd {
        self.cwd = Some(dir.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Cmd {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn timeout(mut self, t: Duration) -> Cmd {
        self.timeout = t;
        self
    }

    pub fn display(&self) -> String {
        let mut s = self.program.display().to_string();
        for a in &self.args {
            s.push(' ');
            s.push_str(a);
        }
        s
    }
}

#[derive(Debug, Clone)]
pub struct Output {
    pub exit: Exit,
    pub text: String,
}

pub fn run(cmd: &Cmd) -> std::io::Result<Output> {
    let (mut reader, writer) = std::io::pipe()?;
    let mut command = Command::new(&cmd.program);
    command
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    if let Some(dir) = &cmd.cwd {
        command.current_dir(dir);
    }
    for (k, v) in &cmd.env {
        command.env(k, v);
    }
    let mut tree = platform::spawn(&mut command)?;
    // `Command` still owns our copies of the pipe's write end; drop them so
    // the reader sees EOF once the tree is gone.
    drop(command);
    let reader_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        buf
    });
    let started = Instant::now();
    let exit = loop {
        if let Some(status) = tree.child.try_wait()? {
            break exit_of(status);
        }
        if started.elapsed() >= cmd.timeout {
            tree.kill();
            let _ = tree.child.wait();
            break Exit::TimedOut;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // Kill whatever the child left behind so the pipe reaches EOF.
    tree.kill();
    let bytes = reader_thread.join().unwrap_or_default();
    Ok(Output {
        exit,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

fn exit_of(status: std::process::ExitStatus) -> Exit {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return Exit::Abnormal(Some(sig));
        }
    }
    match status.code() {
        Some(c) => Exit::Code(c),
        None => Exit::Abnormal(None),
    }
}

#[cfg(windows)]
mod platform {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows::Win32::System::Threading::{
        CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };
    use windows::core::PCWSTR;

    pub struct ProcessTree {
        pub child: Child,
        job: HANDLE,
    }

    /// Spawns suspended, puts the process in a fresh Job Object, then resumes
    /// it, so no grandchild can start outside the job.
    pub fn spawn(command: &mut Command) -> std::io::Result<ProcessTree> {
        command.creation_flags(CREATE_SUSPENDED.0);
        let mut child = command.spawn()?;
        let job = match unsafe { CreateJobObjectW(None, PCWSTR::null()) } {
            Ok(job) => job,
            Err(e) => {
                let _ = child.kill();
                return Err(std::io::Error::other(e));
            }
        };
        let tree = ProcessTree { child, job };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .map_err(std::io::Error::other)?;
            AssignProcessToJobObject(job, HANDLE(tree.child.as_raw_handle()))
                .map_err(std::io::Error::other)?;
        }
        resume_threads(tree.child.id())?;
        Ok(tree)
    }

    fn resume_threads(pid: u32) -> std::io::Result<()> {
        unsafe {
            let snap =
                CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).map_err(std::io::Error::other)?;
            let mut entry = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut resumed = 0u32;
            let mut more = Thread32First(snap, &mut entry).is_ok();
            while more {
                if entry.th32OwnerProcessID == pid
                    && let Ok(thread) = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)
                {
                    // u32::MAX means the resume itself failed.
                    if ResumeThread(thread) != u32::MAX {
                        resumed += 1;
                    }
                    let _ = CloseHandle(thread);
                }
                more = Thread32Next(snap, &mut entry).is_ok();
            }
            if resumed == 0 {
                let _ = CloseHandle(snap);
                return Err(std::io::Error::other(
                    "could not resume the suspended child process",
                ));
            }
            let _ = CloseHandle(snap);
        }
        Ok(())
    }

    impl ProcessTree {
        pub fn kill(&mut self) {
            unsafe {
                let _ = TerminateJobObject(self.job, 1);
            }
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            // A still-suspended child (error path) is not in the job yet.
            let _ = self.child.kill();
            unsafe {
                let _ = TerminateJobObject(self.job, 1);
                let _ = CloseHandle(self.job);
            }
        }
    }
}

#[cfg(unix)]
mod platform {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    pub struct ProcessTree {
        pub child: Child,
    }

    /// Spawns the child as the leader of a new process group.
    pub fn spawn(command: &mut Command) -> std::io::Result<ProcessTree> {
        command.process_group(0);
        Ok(ProcessTree {
            child: command.spawn()?,
        })
    }

    impl ProcessTree {
        pub fn kill(&mut self) {
            let pgid = self.child.id() as libc::pid_t;
            // SAFETY: plain syscall; a negative pid addresses our own group.
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            self.kill();
        }
    }
}
