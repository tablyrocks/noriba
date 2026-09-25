# spike-04 portable-pty unix notes

## 実装メモ

- portable-pty version: **0.8.1** (resolved from `"0.8"` on 2026-09-25; crate
  itself pulls in `nix 0.25.1`, `filedescriptor 0.8.3`, `serial{,-core,-unix}
  0.4.0`, `termios 0.2.2` on the unix backend — none of these are direct
  deps of the spike, all transitive through `portable-pty`)
- Windows ConPTY との API 差 (既存 `crates/noriba-pty/src/conpty.rs` との比較):
  - `openpty(PtySize) -> PtyPair { master, slave }` は **identical** across
    both backends — `portable-pty`'s whole point is this unification.
    `PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }` behaves the
    same; unix backend ignores pixel dims same as Windows ConPTY does.
  - `spawn_command` is called on `pair.slave` on both platforms —
    symmetric. On unix this triggers a real `fork`+`exec` under the hood
    (via the `nix` crate); on Windows it's `CreateProcess` bound to the
    ConPTY handle. No spike-visible difference in call shape.
  - `drop(pair.slave)` in the parent after spawn is required on **both**
    platforms so the master observes EOF once the child (and descendants)
    exit — this spike confirms the unix side needs the exact same
    discipline as `WindowsPty::spawn_with_wake` already does.
  - `master.try_clone_reader()` / `master.take_writer()` — identical
    signatures, identical split-reader/writer ownership model on both
    backends. No unix-specific quirk observed.
  - **Difference actually observed**: SIGINT delivery. On Windows ConPTY,
    Ctrl+C has no raw-byte equivalent — the host process must call
    `GenerateConsoleCtrlEvent` (a `windows-rs` Win32 API) explicitly. On
    the unix backend, sending the raw `\x03` byte through `writer.write`
    is sufficient — the PTY line discipline (managed by the kernel, not
    portable-pty) intercepts `\x03`, maps it to the shell's foreground
    process group, and delivers `SIGINT` with zero portable-pty-specific
    code required. This is the single biggest asymmetry between the two
    backends: **unix PTY signal delivery is a kernel tty feature; Windows
    ConPTY signal delivery is an explicit Win32 API call.**
    `noriba-pty::unix`'s public API should NOT try to expose a
    `send_ctrl_c()` method that unix just forwards as a raw byte write —
    the existing `Pty::write(&[u8])` already covers it for free, whereas
    a Windows implementation needs a real extra method. Keep the trait
    surface asymmetric-aware: `Pty::write` handles Ctrl+C on unix,
    Windows needs a dedicated signal API.
- macOS default zsh 環境 (実測、TERM=xterm-256color / LANG=LC_ALL=en_US.UTF-8
  injected by the spike, everything else is this machine's real `~/.zshrc`):
  - **ZDOTDIR**: `[]` (unset/empty) — this machine does not override
    ZDOTDIR, so zsh reads dotfiles from `$HOME` (`~/.zshrc` etc.) as usual.
    `noriba-gui`'s existing WSL `ZDOTDIR=<hook>` injection pattern (from
    the Windows v0.4.6 shell-integration design) is therefore a clean,
    unused knob on macOS too — no conflict with a pre-existing user
    ZDOTDIR to worry about on a default install.
  - **HISTFILE**: `/Users/yoichiro/.zsh_history` — non-default value (a
    stock zsh with no `.zshrc` customization leaves `HISTFILE` unset,
    which defaults history persistence off unless something sets it).
    This confirms the local `.zshrc` (oh-my-zsh or a themed framework,
    given the prompt glyphs below) explicitly sets `HISTFILE`, matching
    common macOS dev-machine setups.
  - **Initial prompt**: a themed multi-segment prompt (`🍁 🌇 ./~ $`,
    turning red with a `💥` glyph after a non-zero exit code — visibly
    reacted to the SIGINT-from-Ctrl+C exit status, see transcript below).
    This is **not** the stock macOS Zsh prompt (`%` / `hostname:~ user$`)
    — it comes from this machine's shell framework/theme. A future
    `noriba-pty::unix` shell-integration spike (mirroring the Windows
    OSC 133 work) should assume real-world macOS zsh installs are
    commonly themed, not bare, and that PS1 content is not something
    noriba can rely on for parsing — consistent with why OSC 133/FTCS
    (not PS1 scraping) is the chosen approach on Windows already.
- waitpid 監視パターン: `child.wait()` (portable-pty's `Child` trait,
  backed by `waitpid(2)` on the unix backend) blocks the calling thread
  until the child exits, same shape as `WindowsPty`'s waiter thread
  pattern (`child.wait()` there blocks on the Win32 process handle
  instead). This spike calls `child.wait()` inline on the main thread
  after writing `exit` (single-threaded test driver, not a background
  waiter), but the existing `WindowsPty::spawn_with_wake` pattern of
  spawning `child.wait()` on its own thread that fires a `WakeFn` on
  completion should port to the unix backend unchanged — `Child` is the
  same trait object type, `wait()` has the same blocking semantics.
- TIOCSWINSZ による resize 連携 (spike ではテストしないが方法メモ):
  `portable-pty`'s `MasterPty::resize(PtySize)` already wraps the raw
  `ioctl(fd, TIOCSWINSZ, …)` call on the unix backend (vs.
  `ResizePseudoConsole` on Windows) — this is the same call surface
  `WindowsPty::resize` already uses (`self.master.resize(PtySize {..})`),
  so `noriba-pty::unix::resize` needs no unix-specific code, just the
  same one-line call through the trait.

## 実行状況

`session-transcript.log` — raw PTY byte stream captured via
`cargo run 2>&1 | tee session-transcript.log` (contains ANSI escape codes
from the themed prompt / bracketed paste mode markers, exactly as the real
terminal driver in `noriba-terminal` would receive them). An ANSI-stripped
copy (`session-transcript-clean.log`, via a `perl -pe 's/\x1b\[[0-9;?]*[a-zA-Z]//g'`
pass) is included below for readability:

```
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.23s
     Running `target/debug/spike-04-pty-unix`
🍁 🌇 ./~ $ ls
Applications/ Downloads/    Movies/       projects/
Desktop/      go/           Music/        Public/
Documents/    Library/      Pictures/
🍁 🌇 ./~ $ echo あいう
あいう
🍁 🌇 ./~ $ echo "ZDOTDIR=[$ZDOTDIR] HISTFILE=[$HISTFILE]"
ZDOTDIR=[] HISTFILE=[/Users/yoichiro/.zsh_history]
🍁 🌇 ./~ $ sleep 10
^C
🍁 🌇 ./~ 💥 $ exit

[spike-04] Session ended successfully
```

(Duplicate/echoed keystroke fragments from the shell's own line-editing
redraw were trimmed from this excerpt for readability; full raw bytes are
in `session-transcript.log` / `session-transcript-clean.log`.)

Each pass condition traced to a specific line above:
1. **zsh spawn**: the themed `🍁 🌇 ./~ $` prompt appears before any input
   is sent — this is zsh's own interactive prompt draw, not spike output.
2. **`ls` stdout**: the `Applications/ Downloads/ ...` directory listing
   is zsh's `ls` output relayed back through `master.try_clone_reader()`.
3. **UTF-8 round-trip**: `echo あいう` → `あいう` on the next line — the
   multibyte characters survived the write → PTY → shell → PTY → read
   round trip byte-for-byte (verified via `String::from_utf8_lossy`
   printing the correct glyphs, no replacement characters `�`).
4. **Ctrl+C interrupt**: `sleep 10` did NOT block for 10 seconds — `\x03`
   written ~500ms later produced `^C` echo and returned to a *new* prompt
   showing the `💥` error-state glyph (the shell's own exit-code-aware
   prompt reacting to the SIGINT exit status), well before the 10s sleep
   would have elapsed. Total wall-clock run time was ~4.5s (all `sleep`
   calls in `main.rs` summed), which only makes sense if `sleep 10` was
   actually interrupted rather than run to completion.

## 必達 pass 条件 verify

- [x] zsh spawn
- [x] ls stdout
- [x] UTF-8 round-trip (あいう)
- [x] Ctrl+C interrupt

## PIVOT trigger 発動状況

なし — `portable-pty` unix backend worked on the first pass with no
runtime surprises. No fallback to a self-rolled POSIX PTY wrapper needed.

## Findings への転記対象

- **portable-pty unix backend の安定性**: 4/4 pass 条件全て一発 pass、
  runtime エラー・crash・hang なし。`openpty`/`spawn_command`/
  `try_clone_reader`/`take_writer` の API 形状は Windows ConPTY backend と
  ほぼ symmetric — `noriba-pty` の既存 `Pty` trait 抽象はそのまま unix に
  拡張できる見込み。
- **macOS default zsh の癖**: 実機は stock zsh ではなくテーマ適用済み
  (絵文字プロンプト、exit code で色/絵文字が変化)。`noriba-terminal` 側の
  shell-integration 実装 (OSC 133 方式) は PS1 scraping に依存しない前提が
  正しいことをこの実測で裏付け。ZDOTDIR は未設定 (デフォルト `$HOME`)、
  HISTFILE は明示設定あり (`~/.zsh_history`) — どちらも `noriba-gui`
  side からの上書き注入 (v0.4.6 WSL ZDOTDIR パターンの macOS 版) と衝突
  しない。
- **Windows ConPTY との統合抽象化ポイント**: 唯一の非対称点は Ctrl+C/
  SIGINT 配送方法 — unix は生バイト `\x03` を書き込むだけで kernel の tty
  line discipline が処理する (portable-pty 側の特別な API 不要)。Windows
  は `GenerateConsoleCtrlEvent` を明示的に呼ぶ必要がある。`Pty` trait の
  `write()` は unix の Ctrl+C をカバーするが、Windows は専用メソッドが
  必要 — trait 設計時にこの非対称性を意識する必要あり (共通
  `send_interrupt()` メソッドを足すなら unix 実装は内部で `write(&[0x03])`
  に委譲すればよい)。
