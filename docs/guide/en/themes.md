# Theme & Color Palette Guide (24 GUI Themes & 15 Terminal Color Schemes)

This visual reference documents all **24 GUI themes** (12 concepts × Light / Dark) and all **15 built-in Terminal color schemes** in noriba, showing how every color token is mapped to UI widgets and how active, hover, waiting, and idle states appear across themes.

- **GUI Theme definitions**: `crates/noriba-gallery/src/tokens/palette.rs` and `crates/noriba-gallery/src/tokens/themes/*.rs`
- **Terminal Color Scheme definitions**: `crates/noriba-config/src/color_scheme.rs`

---

## 1. All 24 GUI Themes — Sidebar Active vs. Inactive Visual Comparison

The board below compares the sidebar (`ProjectRail` active project tile `[Ac]` vs. inactive tile `[In]`, and `TerminalListItem` active row vs. hover row) across all 24 GUI themes side by side.

![All 24 GUI Themes Sidebar Comparison](themes/gui-active-comparison.svg)

### 1.1 Sidebar Active State Contrast Diagnostics

| Theme | Sidebar Surface (`surface`) | Active Fill (`surface_secondary_subtle`) | Active Fill vs. Surface | Active Border (`secondary_soft`) | Inactive Border (`primary_soft` vs. Surface) | Active Text (`on_primary_soft` vs. Fill) |
|---|---|---|---|---|---|---|
| **Dark Pro** (`pro-dark`) | `#2B2D30` | `#214B8A` | **1.60:1** (🟢 Clear) | `#63A4FF` (3.40:1 vs Fill) | `#233A63` (1.22:1) | `#D6E4FF` (6.73:1) |
| **Light Pro** (`pro-light`) | `#EEF1F6` | `#B0CFFF` | **1.40:1** (🟢 Clear) | `#245FD1` (3.64:1 vs Fill) | `#C6DAFA` (1.25:1) | `#0E2F6B` (8.07:1) |
| **Dark Sky** (`sky-dark`) | `#15203A` | `#5E3322` | **1.52:1** (🟢 Clear) | `#FF9E66` (5.24:1 vs Fill) | `#1E3561` (1.34:1) | `#D8E9FF` (8.63:1) |
| **Light Sky** (`sky-light`) | `#DCF0FF` | `#FFBA91` | **1.42:1** (🟢 Clear) | `#B84818` (3.19:1 vs Fill) | `#B8DCFA` (1.22:1) | `#0A2E5C` (8.14:1) |
| **Dark Ocean** (`ocean-dark`) | `#0B2532` | `#663028` | **1.52:1** (🟢 Clear) | `#FF8A73` (4.53:1 vs Fill) | `#0F4050` (1.41:1) | `#C7F3F8` (8.72:1) |
| **Light Ocean** (`ocean-light`) | `#D8F3F6` | `#FFB8AA` | **1.42:1** (🟢 Clear) | `#BA3922` (3.43:1 vs Fill) | `#B0DEE8` (1.25:1) | `#042E42` (8.60:1) |
| **Dark Mountain** (`mountain-dark`) | `#1E2428` | `#2A4D3C` | **1.66:1** (🟢 Clear) | `#7CC494` (4.58:1 vs Fill) | `#2B3D33` (1.36:1) | `#D9EEDF` (7.75:1) |
| **Light Mountain** (`mountain-light`) | `#E3EDE6` | `#AAD1B7` | **1.40:1** (🟢 Clear) | `#285239` (5.31:1 vs Fill) | `#BFD4C7` (1.30:1) | `#17291F` (9.11:1) |
| **Dark Meadow** (`meadow-dark`) | `#172417` | `#524312` | **1.67:1** (🟢 Clear) | `#F5C438` (5.91:1 vs Fill) | `#284A1F` (1.61:1) | `#DDF7D0` (8.43:1) |
| **Light Meadow** (`meadow-light`) | `#E5F7D6` | `#FACB3E` | **1.36:1** (🟢 Clear) | `#8C5A00` (3.82:1 vs Fill) | `#C2E8B0` (1.20:1) | `#163D0E` (8.01:1) |
| **Dark Cute** (`cute-dark`) | `#2A1B27` | `#662B45` | **1.55:1** (🟢 Clear) | `#FF8FC4` (5.00:1 vs Fill) | `#4E2540` (1.29:1) | `#FFE0EF` (8.60:1) |
| **Light Cute** (`cute-light`) | `#FFE6F0` | `#FFB0D2` | **1.44:1** (🟢 Clear) | `#B51C66` (3.73:1 vs Fill) | `#FFC4DF` (1.25:1) | `#5E1137` (7.69:1) |
| **Dark Cool** (`cool-dark`) | `#16181C` | `#681C28` | **1.51:1** (🟢 Clear) | `#FF5263` (3.72:1 vs Fill) | `#2A2E35` (1.30:1) | `#E1E4E9` (9.23:1) |
| **Light Cool** (`cool-light`) | `#E4E8EE` | `#FFB0BC` | **1.40:1** (🟢 Clear) | `#B0152C` (4.08:1 vs Fill) | `#C5CAD4` (1.34:1) | `#0B0C0E` (11.36:1) |
| **Dark Pop** (`pop-dark`) | `#1F1838` | `#114F61` | **1.86:1** (🟢 Clear) | `#22D3EE` (5.02:1 vs Fill) | `#4A1940` (1.21:1) | `#FFD6EA` (6.94:1) |
| **Light Pop** (`pop-light`) | `#FFF4C2` | `#8CD9FF` | **1.41:1** (🟢 Clear) | `#006891` (3.98:1 vs Fill) | `#FFC4DC` (1.34:1) | `#590626` (9.12:1) |
| **Dark 8-Bit** 🕹️ (`eightbit-dark`) | `#000000` | `#0000FF` | **2.44:1** (🟢 Clear) | `#00FFFF` (6.85:1 vs Fill) | `#0000FF` (2.44:1) | `#FFFF00` (8.00:1) |
| **Light 8-Bit** 🕹️ (`eightbit-light`) | `#FFFFFF` | `#00FF00` | **1.37:1** (🟢 Clear) | `#0000FF` (6.26:1 vs Fill) | `#00FFFF` (1.25:1) | `#000000` (15.30:1) |
| **Dark Green CRT** 🕹️ (`green-crt-dark`) | `#061308` | `#113B18` | **1.51:1** (🟢 Clear) | `#39FF14` (9.32:1 vs Fill) | `#143318` (1.37:1) | `#7CFF7C` (9.90:1) |
| **Light Green CRT** 🕹️ (`green-crt-light`) | `#D8E6C8` | `#A6CC8E` | **1.38:1** (🟢 Clear) | `#145922` (4.69:1 vs Fill) | `#9EBD8C` (1.59:1) | `#0B3614` (7.51:1) |
| **Dark Amber CRT** 🕹️ (`amber-crt-dark`) | `#160D03` | `#472804` | **1.44:1** (🟢 Clear) | `#FFB81C` (7.71:1 vs Fill) | `#362005` (1.25:1) | `#FFD56B` (9.52:1) |
| **Light Amber CRT** 🕹️ (`amber-crt-light`) | `#F5E2C4` | `#F2BC68` | **1.36:1** (🟢 Clear) | `#7A3B00` (4.96:1 vs Fill) | `#D6B485` (1.54:1) | `#421E00` (8.59:1) |
| **Dark Mono CRT** 🕹️ (`mono-crt-dark`) | `#0F1114` | `#2E343D` | **1.51:1** (🟢 Clear) | `#D8E0EB` (9.42:1 vs Fill) | `#252A32` (1.31:1) | `#FFFFFF` (12.54:1) |
| **Light Mono CRT** 🕹️ (`mono-crt-light`) | `#EAECEF` | `#B8C0CC` | **1.55:1** (🟢 Clear) | `#1E232A` (8.62:1 vs Fill) | `#B4BCC8` (1.62:1) | `#0B0D10` (10.61:1) |


---

## 2. How Every GUI Palette Token Is Used

| Token | Role | Widgets & States Using It |
|---|---|---|
| `canvas` | Window background | Root window background behind cards, settings preview backdrop |
| `surface` | Primary card surface | `Sidebar` card fill, modal windows, toasts, inactive pill buttons, halo behind `ProjectRail` running dot |
| `surface_subtle` | Tertiary-tinted subtle fill | `TerminalListItem` Hover (60% alpha) and Pressed (80% alpha) row fill, `IconButton`/`PillButton` hover fill, badge fill |
| `surface_secondary_subtle` | Secondary-tinted active fill | **Active `ProjectRail` tile fill**, **Active `TerminalListItem` row fill** |
| `primary` | Main brand accent | Primary filled buttons, `FocusRing`, focused `MainTerminalContainer`/`ViewerContainer` 2px border, `PreviewCard` gradient start |
| `primary_soft` | Soft primary tint | `Sidebar` card 1px border, **Inactive `ProjectRail` tile 1px border**, `PreviewCard` hover border |
| `on_primary` | Foreground on `primary` | Primary button label, **`ProjectRail` waiting badge count text (`1`..`9+`)** |
| `on_primary_soft` | Emphasized text on soft fill | **Active `ProjectRail` tile 2-letter label**, **Active `TerminalListItem` terminal name** |
| `secondary` | Secondary accent | **Active `PreviewCard` 2px border**, `PreviewCard` bottom gradient midpoint |
| `secondary_soft` | Soft secondary border/fill | **Active `ProjectRail` tile 1px border**, **Active `TerminalListItem` 1px border** |
| `tertiary` | Tertiary accent | `PreviewCard` bottom gradient end stop |
| `on_surface` | Primary text on `surface` | Project header title, idle/hover/waiting terminal row names, modal titles and labels |
| `on_surface_variant` | Muted text/icons on `surface` | **Inactive `ProjectRail` tile label**, section headers, secondary cwd/host labels, rail icon buttons (`+`, `*`, `<<`) |
| `outline` | Control border (≥ 3:1) | Text fields, outline buttons, toast/remote panel borders |
| `outline_variant` | Hairline divider | 1px divider between `ProjectRail` and `SidebarPanel`, rail bottom button separator, modal dividers |
| `terminal_bg` | Terminal card body | `MainTerminalContainer`, `PreviewCard`, and `ViewerContainer` body fill |
| `terminal_header` | Terminal card header strip | Header bar of main terminal, preview cards, and viewer |
| `terminal_border` | Idle terminal card border | 1px border on idle terminal cards |
| `terminal_fg` | Default text on terminal chrome | Idle preview card title, header text |
| `terminal_accent_1` | Mint terminal accent | **Active `PreviewCard` title text**, backdrop accent 1 |
| `terminal_accent_2` | Sky terminal accent | Backdrop accent 2 |
| `attention` | Amber waiting indicator | **`ProjectRail` waiting dot fill**, waiting row 3px left bar & wait-time text, waiting `PreviewCard` 2px border |
| `attention_soft` | Soft amber waiting fill | Waiting (inactive) `TerminalListItem` row fill (75% alpha) |
| `danger` / `error` | Destructive/error red | Destructive buttons, project header error text |
| `on_danger` | Foreground on `danger` | `#FFFFFF` in Light themes, `#1F0A0A` in Dark themes (`#000000` on pure 8-Bit `#FF0000`) |
| `status_running` / `status_success` / `status_failed` | Session status colors | `#3B82F6` (running dot on `ProjectRail`), `#22C55E` (success), `#EF4444` (failed) |

---

## 3. All 24 GUI Themes — Visual Previews & Swatches

### Pro Theme (Dark Pro / Light Pro)

Restrained IDE-like greys and blue (Source: `crates/noriba-gallery/src/tokens/themes/pro.rs`)

#### Dark Pro (`pro-dark`)

![Dark Pro palette and UI preview](themes/gui-pro-dark.svg)

#### Light Pro (`pro-light`)

![Light Pro palette and UI preview](themes/gui-pro-light.svg)
### Sky Theme (Dark Sky / Light Sky)

Pale sky blue, white clouds and sunrise peach (Source: `crates/noriba-gallery/src/tokens/themes/sky.rs`)

#### Dark Sky (`sky-dark`)

![Dark Sky palette and UI preview](themes/gui-sky-dark.svg)

#### Light Sky (`sky-light`)

![Light Sky palette and UI preview](themes/gui-sky-light.svg)
### Ocean Theme (Dark Ocean / Light Ocean)

Deep marine blue, coral and wave teal (Source: `crates/noriba-gallery/src/tokens/themes/ocean.rs`)

#### Dark Ocean (`ocean-dark`)

![Dark Ocean palette and UI preview](themes/gui-ocean-dark.svg)

#### Light Ocean (`ocean-light`)

![Light Ocean palette and UI preview](themes/gui-ocean-light.svg)
### Mountain Theme (Dark Mountain / Light Mountain)

Pine green, slate rock and earth brown (Source: `crates/noriba-gallery/src/tokens/themes/mountain.rs`)

#### Dark Mountain (`mountain-dark`)

![Dark Mountain palette and UI preview](themes/gui-mountain-dark.svg)

#### Light Mountain (`mountain-light`)

![Light Mountain palette and UI preview](themes/gui-mountain-light.svg)
### Meadow Theme (Dark Meadow / Light Meadow)

Young grass green, dandelion yellow and breeze blue (Source: `crates/noriba-gallery/src/tokens/themes/meadow.rs`)

#### Dark Meadow (`meadow-dark`)

![Dark Meadow palette and UI preview](themes/gui-meadow-dark.svg)

#### Light Meadow (`meadow-light`)

![Light Meadow palette and UI preview](themes/gui-meadow-light.svg)
### Cute Theme (Dark Cute / Light Cute)

Pink, peach and lilac pastels (Source: `crates/noriba-gallery/src/tokens/themes/cute.rs`)

#### Dark Cute (`cute-dark`)

![Dark Cute palette and UI preview](themes/gui-cute-dark.svg)

#### Light Cute (`cute-light`)

![Light Cute palette and UI preview](themes/gui-cute-light.svg)
### Cool Theme (Dark Cool / Light Cool)

Black and silver with a racing red accent (Source: `crates/noriba-gallery/src/tokens/themes/cool.rs`)

#### Dark Cool (`cool-dark`)

![Dark Cool palette and UI preview](themes/gui-cool-dark.svg)

#### Light Cool (`cool-light`)

![Light Cool palette and UI preview](themes/gui-cool-light.svg)
### Pop Theme (Dark Pop / Light Pop)

Vivid magenta, cyan and yellow (Source: `crates/noriba-gallery/src/tokens/themes/pop.rs`)

#### Dark Pop (`pop-dark`)

![Dark Pop palette and UI preview](themes/gui-pop-dark.svg)

#### Light Pop (`pop-light`)

![Light Pop palette and UI preview](themes/gui-pop-light.svg)
### 8-Bit Theme (Dark 8-Bit / Light 8-Bit) 🕹️ [1980s Retro]

[1980s Retro] True 3-bit Digital RGB palette using ONLY the 8 pure 00/FF colors (#000000, #0000FF, #FF0000, #FF00FF, #00FF00, #00FFFF, #FFFF00, #FFFFFF) across all 24 tokens (Source: `crates/noriba-gallery/src/tokens/themes/eightbit.rs`)

#### Dark 8-Bit (`eightbit-dark`)

![Dark 8-Bit palette and UI preview](themes/gui-eightbit-dark.svg)

#### Light 8-Bit (`eightbit-light`)

![Light 8-Bit palette and UI preview](themes/gui-eightbit-light.svg)
### Green CRT Theme (Dark Green CRT / Light Green CRT) 🕹️ [1980s Retro]

[1980s Retro] P1/P39 green phosphor CRT (Dark: glowing green phosphor on dark tube; Light: 80s reflective olive-sage LCD) (Source: `crates/noriba-gallery/src/tokens/themes/green_crt.rs`)

#### Dark Green CRT (`green-crt-dark`)

![Dark Green CRT palette and UI preview](themes/gui-green-crt-dark.svg)

#### Light Green CRT (`green-crt-light`)

![Light Green CRT palette and UI preview](themes/gui-green-crt-light.svg)
### Amber CRT Theme (Dark Amber CRT / Light Amber CRT) 🕹️ [1980s Retro]

[1980s Retro] P3 amber phosphor CRT (Dark: warm golden-amber phosphor on dark umber tube; Light: vintage amber sepia) (Source: `crates/noriba-gallery/src/tokens/themes/amber_crt.rs`)

#### Dark Amber CRT (`amber-crt-dark`)

![Dark Amber CRT palette and UI preview](themes/gui-amber-crt-dark.svg)

#### Light Amber CRT (`amber-crt-light`)

![Light Amber CRT palette and UI preview](themes/gui-amber-crt-light.svg)
### Mono CRT Theme (Dark Mono CRT / Light Mono CRT) 🕹️ [1980s Retro]

[1980s Retro] P4 white phosphor monochrome CRT (Dark: silver-white phosphor on carbon black; Light: classic paper-white monochrome workstation) (Source: `crates/noriba-gallery/src/tokens/themes/mono_crt.rs`)

#### Dark Mono CRT (`mono-crt-dark`)

![Dark Mono CRT palette and UI preview](themes/gui-mono-crt-dark.svg)

#### Light Mono CRT (`mono-crt-light`)

![Light Mono CRT palette and UI preview](themes/gui-mono-crt-light.svg)


---

## 4. All 15 Built-in Terminal Color Schemes

### 4.1 Terminal Color Scheme Contrast Summary

| Scheme (`id`) | Background (`default_bg`) | Foreground (`default_fg` & ratio) | Selection (`selection_bg` & ratio) | ANSI 8 (`BrBlack` & ratio) |
|---|---|---|---|---|
| **noriba Dark** (`noriba-dark`) | `#181818` | `#DCDCDC` (**12.95:1**) | `#3A5B8F` (**2.60:1**) | `#555555` (2.38:1) |
| **noriba Light** (`noriba-light`) | `#F8F9FA` | `#212529` (**14.63:1**) | `#B3D7FF` (**1.41:1**) | `#666666` (5.45:1) |
| **Campbell** (`campbell`) | `#0C0C0C` | `#CCCCCC` (**12.18:1**) | `#FFFFFF` (**19.56:1**) | `#767676` (4.31:1) |
| **Campbell PowerShell** (`campbell-powershell`) | `#012456` | `#CCCCCC` (**9.42:1**) | `#FFFFFF` (**15.13:1**) | `#767676` (3.33:1) |
| **One Half Dark** (`one-half-dark`) | `#282C34` | `#DCDFE4` (**10.48:1**) | `#474E5D` (**1.68:1**) | `#5C6370` (2.32:1) |
| **One Half Light** (`one-half-light`) | `#FAFAFA` | `#383A42` (**10.86:1**) | `#BFCEE9` (**1.52:1**) | `#4F525D` (7.46:1) |
| **Nord** (`nord`) | `#2E3440` | `#D8DEE9` (**9.25:1**) | `#434C5E` (**1.45:1**) | `#4C566A` (1.69:1) |
| **Dracula** (`dracula`) | `#282A36` | `#F8F8F2` (**13.36:1**) | `#44475A` (**1.56:1**) | `#6272A4` (3.03:1) |
| **Solarized Dark** (`solarized-dark`) | `#002B36` | `#839496` (**4.75:1**) | `#073642` (**1.15:1**) | `#002B36` (1.00:1) |
| **Solarized Light** (`solarized-light`) | `#FDF6E3` | `#657B83` (**4.13:1**) | `#EEE8D5` (**1.14:1**) | `#FDF6E3` (1.00:1) |
| **Monokai** (`monokai`) | `#272822` | `#F8F8F2` (**13.94:1**) | `#49483E` (**1.61:1**) | `#75715E` (3.03:1) |
| **Retro 8-Bit RGB** 🕹️ [1980s Retro] (`retro-8bit`) | `#000000` | `#FFFFFF` (**21.00:1**) | `#0000FF` (**2.44:1**) | `#00FFFF` (16.75:1) |
| **Green CRT (P1)** 🕹️ [1980s Retro] (`green-crt`) | `#030A04` | `#33FF33` (**14.77:1**) | `#144518` (**1.81:1**) | `#22992E` (5.40:1) |
| **Amber CRT (P3)** 🕹️ [1980s Retro] (`amber-crt`) | `#0D0702` | `#FFB000` (**10.93:1**) | `#4A2804` (**1.52:1**) | `#B36B00` (4.79:1) |
| **Mono CRT (P4)** 🕹️ [1980s Retro] (`mono-crt`) | `#08090B` | `#E2E8F0` (**16.16:1**) | `#2D3542` (**1.61:1**) | `#788394` (5.19:1) |


### 4.2 Visual Previews of All 15 Terminal Color Schemes

### noriba Dark (`noriba-dark`)

![noriba Dark terminal color scheme](themes/term-noriba-dark.svg)
### noriba Light (`noriba-light`)

![noriba Light terminal color scheme](themes/term-noriba-light.svg)
### Campbell (`campbell`)

![Campbell terminal color scheme](themes/term-campbell.svg)
### Campbell PowerShell (`campbell-powershell`)

![Campbell PowerShell terminal color scheme](themes/term-campbell-powershell.svg)
### One Half Dark (`one-half-dark`)

![One Half Dark terminal color scheme](themes/term-one-half-dark.svg)
### One Half Light (`one-half-light`)

![One Half Light terminal color scheme](themes/term-one-half-light.svg)
### Nord (`nord`)

![Nord terminal color scheme](themes/term-nord.svg)
### Dracula (`dracula`)

![Dracula terminal color scheme](themes/term-dracula.svg)
### Solarized Dark (`solarized-dark`)

![Solarized Dark terminal color scheme](themes/term-solarized-dark.svg)
### Solarized Light (`solarized-light`)

![Solarized Light terminal color scheme](themes/term-solarized-light.svg)
### Monokai (`monokai`)

![Monokai terminal color scheme](themes/term-monokai.svg)
### Retro 8-Bit RGB (`retro-8bit`) 🕹️ [1980s Retro]

![Retro 8-Bit RGB terminal color scheme](themes/term-retro-8bit.svg)
### Green CRT (P1) (`green-crt`) 🕹️ [1980s Retro]

![Green CRT (P1) terminal color scheme](themes/term-green-crt.svg)
### Amber CRT (P3) (`amber-crt`) 🕹️ [1980s Retro]

![Amber CRT (P3) terminal color scheme](themes/term-amber-crt.svg)
### Mono CRT (P4) (`mono-crt`) 🕹️ [1980s Retro]

![Mono CRT (P4) terminal color scheme](themes/term-mono-crt.svg)
