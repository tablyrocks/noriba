# App Icon Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Integrate the application icon into `noriba` by generating a multi-resolution `.ico` from `noriba-1024.png`, embedding it into the executable PE resources via `winres`, and applying it to the window class (`WNDCLASSW.hIcon`) and runtime window messages (`WM_SETICON`).

**Architecture:** A master PNG (`noriba-1024.png`) and a generated multi-resolution icon (`noriba.ico` containing 16, 24, 32, 48, 64, 128, and 256px frames) are stored under `crates/noriba-gui/assets/`. `crates/noriba-gui/build.rs` uses `winres` to compile the icon into the executable as resource ID 1 (`IDI_APPLICATION`). At runtime, `crates/noriba-gui/src/window.rs` loads the icon using `LoadIconW(Some(hinstance), PCWSTR(1 as _))` and sets it on `WNDCLASSW` and sends `WM_SETICON` (`ICON_BIG` and `ICON_SMALL`) to the created `HWND`.

**Tech Stack:** Rust 1.98.1, `windows` crate `=0.62.2` (`Win32_UI_WindowsAndMessaging`), `winres = "0.1"`, PowerShell / .NET for initial asset generation.

**Spec:** [`docs/superpowers/specs/2026-09-17-noriba-app-icon-design.md`](../specs/2026-09-17-noriba-app-icon-design.md)

## Global Constraints

- Target OS: Windows 10 22H2 / Windows 11 only.
- Rust toolchain pinned to **1.98.1** (`rust-toolchain.toml`), edition 2024, `resolver = "3"`.
- `windows` crate pinned to **=0.62.2** — do NOT bump.
- Clippy warnings are errors: `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Comments in English only; commit messages one-line English.
- Feature branch: `feature/app-icon`. Do NOT commit implementation directly to `main`. Do NOT push unless the user explicitly asks.
- Preserve existing `#[cfg(target_os = "windows")]` gate discipline.

---

## File Structure

**New files:**
- `crates/noriba-gui/assets/noriba-1024.png` — master image asset copied from `C:\Users\yoichiro\Desktop\noriba-1024.png`.
- `crates/noriba-gui/assets/noriba.ico` — multi-resolution icon container (16x16, 24x24, 32x32, 48x48, 64x64, 128x128, 256x256).
- `crates/noriba-gui/build.rs` — build script compiling `noriba.ico` into `noriba.exe` resources via `winres`.
- `docs/manual-qa-app-icon.md` — manual QA checklist for Windows visual verification.

**Modified files:**
- `crates/noriba-gui/Cargo.toml` — add `[target.'cfg(windows)'.build-dependencies]` with `winres = "0.1"`.
- `crates/noriba-gui/src/window.rs` — load icon resource and set on `WNDCLASSW` + send `WM_SETICON`.

---

## Task List Overview

1. Create feature branch and prepare asset directory
2. Generate multi-resolution `noriba.ico` and copy master `noriba-1024.png`
3. Add `winres` dependency and `build.rs` to `crates/noriba-gui`
4. Wire runtime window icon in `crates/noriba-gui/src/window.rs`
5. Create manual QA checklist and perform verification

---

### Task 1: Create Feature Branch and Prepare Asset Directory

**Files:**
- Repository git branches

- [ ] **Step 1: Check out feature branch `feature/app-icon`**

Run:
```powershell
git checkout -b feature/app-icon
```

- [ ] **Step 2: Create `crates/noriba-gui/assets` directory**

Run:
```powershell
New-Item -ItemType Directory -Force -Path "crates/noriba-gui/assets"
```

---

### Task 2: Generate Multi-Resolution `noriba.ico` and Copy Master PNG

**Files:**
- Create: `crates/noriba-gui/assets/noriba-1024.png`
- Create: `crates/noriba-gui/assets/noriba.ico`

**Interfaces:**
- Produces: `crates/noriba-gui/assets/noriba.ico` containing 7 icon directory entries (16, 24, 32, 48, 64, 128, 256) with valid PNG frames.

- [ ] **Step 1: Copy master image from desktop**

Run:
```powershell
Copy-Item "C:\Users\yoichiro\Desktop\noriba-1024.png" "crates/noriba-gui/assets/noriba-1024.png"
```

- [ ] **Step 2: Generate multi-resolution `.ico` container**

Use a helper script using .NET `System.Drawing` with `HighQualityBicubic` interpolation to resize to 16, 24, 32, 48, 64, 128, 256 and encode PNG images into standard ICO format:

```powershell
Add-Type -AssemblyName System.Drawing
$srcPath = "crates/noriba-gui/assets/noriba-1024.png"
$dstPath = "crates/noriba-gui/assets/noriba.ico"
$src = [System.Drawing.Image]::FromFile((Resolve-Path $srcPath))
$sizes = @(16, 24, 32, 48, 64, 128, 256)
$pngBytesList = @()

foreach ($sz in $sizes) {
    $bmp = New-Object System.Drawing.Bitmap $sz, $sz
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.DrawImage($src, 0, 0, $sz, $sz)
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    $pngBytesList += ,$ms.ToArray()
    $ms.Dispose()
}
$src.Dispose()

# Build ICO binary
$fs = [System.IO.File]::Create((Resolve-Path -Path ".").Path + "/" + $dstPath)
$bw = New-Object System.IO.BinaryWriter $fs
$bw.Write([uint16]0) # Reserved
$bw.Write([uint16]1) # Type: 1 = ICO
$bw.Write([uint16]$sizes.Count) # Count: 7

$headerSize = 6
$entrySize = 16
$offset = $headerSize + ($entrySize * $sizes.Count)

for ($i = 0; $i -lt $sizes.Count; $i++) {
    $sz = $sizes[$i]
    $data = $pngBytesList[$i]
    $w = if ($sz -ge 256) { [byte]0 } else { [byte]$sz }
    $h = if ($sz -ge 256) { [byte]0 } else { [byte]$sz }
    $bw.Write($w) # Width
    $bw.Write($h) # Height
    $bw.Write([byte]0) # Colors
    $bw.Write([byte]0) # Reserved
    $bw.Write([uint16]1) # Planes
    $bw.Write([uint16]32) # BitCount
    $bw.Write([uint32]$data.Length) # BytesInRes
    $bw.Write([uint32]$offset) # ImageOffset
    $offset += $data.Length
}

for ($i = 0; $i -lt $sizes.Count; $i++) {
    $bw.Write($pngBytesList[$i])
}

$bw.Flush()
$fs.Close()
```

- [ ] **Step 3: Validate generated `.ico` format**

Verify that `crates/noriba-gui/assets/noriba.ico` exists and has a non-zero size, and reads 7 directory entries with expected sizes:

```powershell
$bytes = [System.IO.File]::ReadAllBytes("crates/noriba-gui/assets/noriba.ico")
$count = [BitConverter]::ToUInt16($bytes, 4)
if ($count -ne 7) { throw "Expected 7 entries, got $count" }
Write-Output "ICO valid with $count entries"
```

- [ ] **Step 4: Commit assets**

```bash
git add crates/noriba-gui/assets/noriba-1024.png crates/noriba-gui/assets/noriba.ico
git commit -m "assets: add noriba-1024.png master and noriba.ico multi-resolution icon"
```

---

### Task 3: Add `winres` Dependency and `build.rs` to `crates/noriba-gui`

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml`
- Create: `crates/noriba-gui/build.rs`

**Interfaces:**
- Consumes: `crates/noriba-gui/assets/noriba.ico`
- Produces: Compiled Windows resource table in `noriba.exe` with icon ID 1.

- [ ] **Step 1: Add `winres` to `crates/noriba-gui/Cargo.toml`**

Add to `crates/noriba-gui/Cargo.toml`:
```toml
[target.'cfg(windows)'.build-dependencies]
winres = "0.1"
```

- [ ] **Step 2: Create `crates/noriba-gui/build.rs`**

Write `crates/noriba-gui/build.rs`:
```rust
fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/noriba.ico");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=Failed to compile Windows resources: {}", e);
        }
    }
}
```

- [ ] **Step 3: Verify build succeeds and embeds resource**

Run:
```powershell
cargo check -p noriba-gui
```
Expected: PASS with no errors.

- [ ] **Step 4: Commit build configuration**

```bash
git add crates/noriba-gui/Cargo.toml crates/noriba-gui/build.rs
git commit -m "build(gui): embed noriba.ico resource into executable via winres"
```

---

### Task 4: Wire Runtime Window Icon in `crates/noriba-gui/src/window.rs`

**Files:**
- Modify: `crates/noriba-gui/src/window.rs:415-460`

**Interfaces:**
- Consumes: Windows resource ID 1 from module handle `HINSTANCE`.
- Produces: `WNDCLASSW.hIcon` set, `WM_SETICON` sent to `hwnd` with `ICON_BIG` and `ICON_SMALL`.

- [ ] **Step 1: Update `window.rs` imports if needed**

Ensure `LoadIconW`, `SendMessageW`, `WM_SETICON`, `ICON_BIG`, `ICON_SMALL`, and `HICON` are imported from `windows::Win32::UI::WindowsAndMessaging`.

- [ ] **Step 2: Update `Window::create` in `crates/noriba-gui/src/window.rs`**

In `Window::create`:
1. Load icon:
```rust
let icon = LoadIconW(Some(hinstance), PCWSTR(1 as *const u16)).ok();
```
2. Set `hIcon` on `wc`:
```rust
let wc = WNDCLASSW {
    style: CS_HREDRAW | CS_VREDRAW,
    lpfnWndProc: Some(wnd_proc),
    hInstance: hinstance,
    lpszClassName: class_name,
    hCursor: LoadCursorW(None, IDC_ARROW)
        .map_err(|e| WindowError::Class(e.to_string()))?,
    hIcon: icon.unwrap_or_default(),
    ..Default::default()
};
```
3. After `CreateWindowExW`, send `WM_SETICON` messages:
```rust
if let Some(hicon) = icon {
    let _ = SendMessageW(
        hwnd,
        WM_SETICON,
        WPARAM(ICON_BIG as usize),
        LPARAM(hicon.0 as isize),
    );
    let _ = SendMessageW(
        hwnd,
        WM_SETICON,
        WPARAM(ICON_SMALL as usize),
        LPARAM(hicon.0 as isize),
    );
}
```

- [ ] **Step 3: Run static verification (fmt, clippy, test)**

Run:
```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
Expected: All commands pass with 0 errors / 0 warnings.

- [ ] **Step 4: Commit window icon wiring**

```bash
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): set window class and runtime icon from embedded resource"
```

---

### Task 5: Manual QA Checklist and Visual Verification

**Files:**
- Create: `docs/manual-qa-app-icon.md`

- [ ] **Step 1: Write `docs/manual-qa-app-icon.md`**

Create `docs/manual-qa-app-icon.md` with verification items:
- [ ] 1. Explorer executable icon: `target\debug\noriba.exe` displays the noriba icon.
- [ ] 2. Window title bar: Running noriba displays the small icon on the top-left of the title bar.
- [ ] 3. Taskbar button: The running application button on the Windows taskbar displays the noriba icon.
- [ ] 4. Alt+Tab switcher: Switching between applications with Alt+Tab displays the noriba icon.
- [ ] 5. High-DPI scaling: Icon renders crisply without pixelation or distortion on standard and high DPI monitors.

- [ ] **Step 2: Commit manual QA checklist**

```bash
git add docs/manual-qa-app-icon.md
git commit -m "docs: add manual QA checklist for app icon"
```

- [ ] **Step 3: Run full verification build and smoke test**

Run:
```powershell
cargo build -p noriba-gui
```
Verify build finishes cleanly.
