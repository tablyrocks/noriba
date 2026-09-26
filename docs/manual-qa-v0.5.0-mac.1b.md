# Manual QA: v0.5.0-mac.1b (macOS Render Abstraction)

This manual QA ensures that the massive `ID2D1DeviceContext` replacement with the OS-neutral `Canvas` trait caused absolutely zero rendering regressions or layout collapses on Windows.

## QA Checklist

- [ ] **1) Launch + all regions render**
  - **Steps**: Run `cargo run -p noriba-gui`.
  - **Expected**: Application launches without errors. Sidebar, PreviewCarousel, MainTerminal, ProjectHeaderBar all render correctly with their backgrounds and separators.

- [ ] **2) Hover fades on UI elements**
  - **Steps**: Move the mouse over sidebar rows, carousel left/right buttons, and tab close buttons.
  - **Expected**: Smooth alpha transition fades appear and disappear correctly exactly as in v0.4.12.

- [ ] **3) Cursor blink and focus states**
  - **Steps**: Focus the terminal (click inside), then defocus it (click on another window or another part of the UI).
  - **Expected**: When focused, the cursor blinks normally (block/underscore/bar). When unfocused, the Block cursor renders as a hollow rectangle.

- [ ] **4) IME composition overlay**
  - **Steps**: Activate MS-IME (and ATOK or Google IME if available) and type `nihongo` (日本語) followed by Space to convert, then Enter to commit.
  - **Expected**: Preedit overlay text, underline, and converted-segment highlights render exactly over the typed characters without layout shifting.

- [ ] **5) DPI move between monitors (100% ↔ 150%)**
  - **Steps**: Drag the application window from a 100% DPI monitor to a 150% DPI monitor, and vice-versa.
  - **Expected**: Text remains crisp (re-rasterized for the new DPI), shadows are correctly scaled, and no layout collapse or clipping occurs.

- [ ] **6) Terminal Settings live update**
  - **Steps**: Open settings (`Ctrl+,`). Change font family, font size, color scheme, and cursor style.
  - **Expected**: Changes apply immediately across all terminal sessions without visual glitches.

- [ ] **7) Scrollback & Mouse Wheel**
  - **Steps**: Output some text (e.g. `ls -R` or `dir /s`). Use `Shift+PgUp`/`PgDn` and the mouse wheel.
  - **Expected**: Viewport scrolls smoothly without tearing.

- [ ] **8) Modal fade animations**
  - **Steps**: Open and close every modal: New Project, Rename Project, Delete Project, Close Terminal, Exit, Shell Picker (`Ctrl+Shift+T`), and Settings (`Ctrl+,`).
  - **Expected**: The background scrim and modal dialog fade in and out smoothly.

- [ ] **9) Notifications (Crash & Completion toasts)**
  - **Steps**: 
    1. In one shell, run `exit 1`.
    2. In another shell, run `Start-Sleep 6; echo done` (PowerShell) or `sleep 6; echo done` (bash) and quickly click on the sidebar to make the terminal inactive.
  - **Expected**: 
    1. A crash toast with Reconnect/Delete options appears.
    2. A completion toast appears for the background task.

- [ ] **10) Minimize/Restore**
  - **Steps**: Click the minimize button, wait a few seconds, then click the taskbar icon to restore.
  - **Expected**: Window restores correctly. No stuck rendering or blank black screens.

- [ ] **11) `noriba-gallery` visual parity**
  - **Steps**: Run `cargo run -p noriba-gallery` and scroll through all pages (primitives, widgets, modals, showcase).
  - **Expected**: Visually identical to the v0.4.12 build.

- [ ] **12) Emoji / CJK / ZWJ output**
  - **Steps**: In a terminal, run `echo "👨‍👩‍👦 日本語"`.
  - **Expected**: The ZWJ sequence renders as a single family emoji. CJK characters render correctly in wide cells (2 columns) without cutting off or overlapping.

- [ ] **13) Truecolor stress (>1024 colors)**
  - **Steps**: Run a 24-bit color gradient script (e.g. `lolcat` or a custom script outputting more than 1024 unique colors on the screen).
  - **Expected**: Gradient renders smoothly with correct colors. The application does NOT crash (proving the brush cache eviction logic works).

- [ ] **14) AA probe verification**
  - **Steps**: Review the recorded probe line generated during the snapshot tests (e.g. `outside_layer_chroma=0 inside_layer_chroma=0 cleartype_level=0`) and compare the main terminal text visually with v0.4.12.
  - **Expected**: Text rendering antialiasing matches v0.4.12. No unintended shift to grayscale or different weight.
