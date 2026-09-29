//! Records a full-screen application's PTY output for noriba-terminal's
//! golden tests (`crates/noriba-terminal/tests/vt_golden.rs`).
//!
//! Usage (unix only):
//!   cargo run -p noriba-pty --example vt_record -- <script> <out.bin> -- <cmd> [args...]
//!
//! The child runs in an 80x24 PTY whose cwd and `$HOME` are a fresh
//! temporary directory holding `lines.txt` ("line 001" .. "line 200").
//! Output is fed through a `noriba_terminal::Terminal` and its replies
//! (DSR / CPR / XTVERSION) are written back, as noriba would.
//!
//! Script lines (blank lines and `#` comments are ignored):
//!   sleep <ms>          wait, draining output
//!   keys <text>         send text; escapes: \e \r \n \t \\ \xHH
//!   repeat <n> <text>   send text n times, 20 ms apart
//!   snapshot            wait 300 ms, then write every byte received so far to <out.bin>
//! After the script, the recorder waits up to 10 s for the child to exit.

#[cfg(unix)]
fn main() {
    unix::main();
}

#[cfg(not(unix))]
fn main() {
    eprintln!("vt_record is unix-only");
    std::process::exit(1);
}

#[cfg(unix)]
mod unix {
    use noriba_pty::{NativePty, Pty, PtyError, PtySpec};
    use noriba_terminal::Terminal;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use std::{env, fs, process, thread};

    const COLS: u16 = 80;
    const ROWS: u16 = 24;

    struct Recorder {
        pty: NativePty,
        term: Terminal,
        out: Vec<u8>,
    }

    impl Recorder {
        /// Drain available output; false once the stream has closed.
        fn pump(&mut self) -> bool {
            let mut buf = [0u8; 8192];
            loop {
                match self.pty.read(&mut buf) {
                    Ok(0) => return true,
                    Ok(n) => {
                        self.out.extend_from_slice(&buf[..n]);
                        self.term.feed(&buf[..n]);
                        let reply = self.term.drain_out();
                        if !reply.is_empty() {
                            let _ = self.pty.write(&reply);
                        }
                    }
                    Err(PtyError::Closed) => return false,
                    Err(e) => {
                        eprintln!("read error: {e:?}");
                        return false;
                    }
                }
            }
        }

        fn wait(&mut self, ms: u64) {
            let end = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < end {
                if !self.pump() {
                    return;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn send(&mut self, bytes: &[u8]) {
            self.pty.write(bytes).expect("write to pty");
            self.wait(20);
        }
    }

    fn unescape(s: &str) -> Vec<u8> {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] != b'\\' || i + 1 == b.len() {
                out.push(b[i]);
                i += 1;
                continue;
            }
            match b[i + 1] {
                b'e' => out.push(0x1b),
                b'r' => out.push(b'\r'),
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'\\' => out.push(b'\\'),
                b'x' if i + 4 <= b.len() => {
                    let hex = &s[i + 2..i + 4];
                    out.push(u8::from_str_radix(hex, 16).expect("bad \\x escape"));
                    i += 4;
                    continue;
                }
                other => panic!("unknown escape \\{}", other as char),
            }
            i += 2;
        }
        out
    }

    fn usage() -> ! {
        eprintln!("usage: vt_record <script> <out.bin> -- <cmd> [args...]");
        process::exit(2);
    }

    pub fn main() {
        let args: Vec<String> = env::args().skip(1).collect();
        let sep = args
            .iter()
            .position(|a| a == "--")
            .unwrap_or_else(|| usage());
        if sep != 2 || sep + 1 >= args.len() {
            usage();
        }
        let script = fs::read_to_string(&args[0]).expect("read script");
        let out_path = PathBuf::from(&args[1]);
        let cmd = &args[sep + 1..];

        let home = env::temp_dir().join(format!("noriba-vt-record-{}", process::id()));
        fs::create_dir_all(&home).expect("create temp home");
        let lines: String = (1..=200).map(|n| format!("line {n:03}\n")).collect();
        fs::write(home.join("lines.txt"), lines).expect("write lines.txt");

        let spec = PtySpec {
            exe: cmd[0].clone().into(),
            args: cmd[1..].iter().map(Into::into).collect(),
            cols: COLS,
            rows: ROWS,
            cwd: Some(home.clone()),
            env: vec![
                ("TERM".into(), "xterm-256color".into()),
                ("LANG".into(), "en_US.UTF-8".into()),
                ("LC_ALL".into(), "en_US.UTF-8".into()),
                ("HOME".into(), home.display().to_string()),
                ("LESS".into(), String::new()),
                ("LESSHISTFILE".into(), "-".into()),
            ],
        };
        let pty = NativePty::spawn(spec).expect("spawn child");
        let mut rec = Recorder {
            pty,
            term: Terminal::new(COLS, ROWS),
            out: Vec::new(),
        };

        let mut snapshotted = false;
        for (lineno, line) in script.lines().enumerate() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (op, rest) = line.split_once(' ').unwrap_or((line, ""));
            match op {
                "sleep" => rec.wait(rest.parse().expect("sleep <ms>")),
                "keys" => rec.send(&unescape(rest)),
                "repeat" => {
                    let (n, text) = rest.split_once(' ').expect("repeat <n> <text>");
                    let bytes = unescape(text);
                    for _ in 0..n.parse::<usize>().expect("repeat count") {
                        rec.send(&bytes);
                    }
                }
                "snapshot" => {
                    rec.wait(300);
                    fs::write(&out_path, &rec.out).expect("write output");
                    snapshotted = true;
                    eprintln!(
                        "snapshot: {} bytes -> {}",
                        rec.out.len(),
                        out_path.display()
                    );
                }
                other => panic!("script line {}: unknown op {other:?}", lineno + 1),
            }
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while rec.pty.is_alive() && Instant::now() < deadline {
            rec.wait(50);
        }
        let _ = fs::remove_dir_all(&home);
        if !snapshotted {
            eprintln!("script has no `snapshot` line; nothing written");
            process::exit(1);
        }
    }
}
