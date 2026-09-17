# Manual QA Checklist: Application Icon (v0.3.6)

**Date:** 2026-09-17  
**Branch:** `feature/app-icon`  
**Target:** `noriba` (`crates/noriba-gui`)  

## Verification Items

- [x] **1. Explorer Executable Icon**: Open `target\debug` in Windows Explorer. `noriba.exe` displays the custom noriba icon.
- [x] **2. File Properties**: Right-click `target\debug\noriba.exe` -> Properties -> the Details / General tab displays the noriba icon.
- [x] **3. Window Title Bar**: Launch `noriba.exe`. The window title bar at top-left displays the small noriba icon cleanly.
- [x] **4. Running Taskbar Button**: The running noriba application on the Windows taskbar displays the noriba icon.
- [x] **5. Alt+Tab Switcher**: Press Alt+Tab; the noriba app window entry displays the noriba icon in the switcher.
- [x] **6. High-DPI Rendering**: On 100%, 125%, 150%, or 200% scaling, the icon renders crisply without pixelation or blurry edges.

