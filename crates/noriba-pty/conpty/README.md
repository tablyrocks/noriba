# Bundled Windows console host

noriba hosts its Windows sessions on Windows Terminal's console host instead of the
inbox `conhost.exe`, because the inbox host drops every terminal-to-client OSC
(`InputStateMachineEngine::ActionOscDispatch` returns `false`), which breaks
Claude Code's `OSC 7501 ; ?` probe (issue #124, v0.5.23). `src/conpty.rs` embeds
the two files below with `include_bytes!`, writes them to a version-stamped
directory at startup and pre-loads `conpty.dll` by full path, so `portable-pty`'s
`LoadLibraryW("conpty.dll")` resolves to the bundled host.

## Provenance

- Package: NuGet `Microsoft.Windows.Console.ConPTY` **1.25.260930003**
  (https://www.nuget.org/packages/Microsoft.Windows.Console.ConPTY/1.25.260930003)
- Project: https://github.com/microsoft/terminal — license MIT (`LICENSE` in this directory)
- `.nupkg` SHA-256: `02b07b349af66d801159bdf9e440d4a1ce78bb951f37fc8609731665afdae7ee` (1,763,391 B)

| File | Package path | Size | SHA-256 |
| :--- | :--- | ---: | :--- |
| `x64/conpty.dll` | `runtimes/win-x64/native/conpty.dll` | 119,608 | `feeef341d891643c62d30b6b07800bc70f0bc148f44cb8c3bee84aa557ae805a` |
| `x64/OpenConsole.exe` | `build/native/runtimes/x64/OpenConsole.exe` | 1,089,376 | `3d66b23d0a71bb8eed2b77edc8b9df9bf54ce6c8fb74c863a30e760997f80586` |
| `arm64/conpty.dll` | `runtimes/win-arm64/native/conpty.dll` | 116,024 | `151a02355227710c20c9f8f1eaf68ac4668aa09cdc921adc7ec661804d8eb1bf` |
| `arm64/OpenConsole.exe` | `build/native/runtimes/arm64/OpenConsole.exe` | 1,149,752 | `4313825a3ba634d113cc6ed3bc8ce735e3c19d360cecd985794787479469f91f` |

The x64 pair is the one measured on 2026-10-26 (OSC replies reach Node, PowerShell
and WSL clients). The arm64 pair is vendored untested: no arm64 Windows target or
machine is available to the project, and `cargo check-win` only compiles
`x86_64-pc-windows-msvc`.

The x86 files of the package are not vendored; noriba has no 32-bit target.

`NOTICE.md` is the one of microsoft/terminal release `v1.25.2733.0`, which attaches this
package version; its four binaries are byte-identical to the files here.

## Updating

1. Download the new `.nupkg` from nuget.org (a `.nupkg` is a zip) and unzip it into an
   empty directory.
2. Copy `runtimes/win-x64/native/conpty.dll`, `build/native/runtimes/x64/OpenConsole.exe`
   and the `arm64` pair over the files here.
3. Record the package version, the `.nupkg` hash and the four file hashes in this file.
4. Bump `HOST_VERSION` in `src/conpty.rs` to the package version; the install
   directory (`%LOCALAPPDATA%\noriba\conpty\<version>\`) changes with it.
5. Replace `NOTICE.md` with the one of the microsoft/terminal release that attaches the same
   `.nupkg` (it lists the third-party parts of Windows Terminal). Update `version` and `source`
   of the console host entry in `xtask/notices/assets.toml` and the release named in the
   provenance sentence above "Updating", then run `cargo xtask notices`.
6. Run `cargo test -p noriba-pty --tests` (the OSC 7501 round-trip test proves the new
   host still forwards OSC) and the Windows Gate 1.
