# Noriba Crate Architecture & Dependency Graph

This document details the workspace crate structure, dependency relationships, platform boundaries, and subsystem responsibilities across the **noriba** codebase.

---

## 1. Workspace Dependency Graph

All crate dependencies strictly flow **downward**. A crate never depends on one located above it in the hierarchy.

```mermaid
flowchart TD
    subgraph AppLayer["Application Layer (Entry Points)"]
        GUI["noriba-gui<br/><code>bin: noriba, noriba-cli</code>"]
    end

    subgraph ShowcaseLayer["Presentation & Showcase Layer"]
        GALLERY["noriba-gallery<br/><code>lib + bin: noriba-gallery</code>"]
    end

    subgraph CoreSubsystems["Core Subsystems"]
        RENDER["noriba-render<br/><code>Direct2D / Metal / CoreText</code>"]
        CONFIG["noriba-config<br/><code>TOML Schema & CLI Overrides</code>"]
        MESSAGING["noriba-messaging<br/><code>P2P Bus & mDNS Discovery</code>"]
        VIEWER["noriba-viewer<br/><code>IPC & Document Viewer Engine</code>"]
        PTY["noriba-pty<br/><code>ConPTY / openpty Abstraction</code>"]
    end

    subgraph BasePrimitives["Base Primitives"]
        INPUT["noriba-input<br/><code>Key & Mouse Escape Encoding</code>"]
        TERMINAL["noriba-terminal<br/><code>VT Parser & Screen Grid Buffer</code>"]
        DIRS["noriba-dirs<br/><code>Per-User Folders</code>"]
    end

    subgraph ToolingLayer["Dev & Release Automation (Out of Product Graph)"]
        XTASK["xtask<br/><code>QA, Release Automation & Screenshot Kit</code>"]
    end

    %% Dependency Edges
    GUI --> GALLERY
    GUI --> RENDER
    GUI --> CONFIG
    GUI --> MESSAGING
    GUI --> VIEWER
    GUI --> PTY
    GUI --> INPUT
    GUI --> TERMINAL
    GUI --> DIRS

    GALLERY --> RENDER
    GALLERY --> CONFIG
    GALLERY --> TERMINAL

    RENDER --> CONFIG
    RENDER --> TERMINAL

    CONFIG --> TERMINAL
    CONFIG --> DIRS

    MESSAGING --> TERMINAL

    PTY --> TERMINAL

    XTASK --> CONFIG
    XTASK --> DIRS

    %% Styling & Classes
    classDef appNode fill:#3b2d54,stroke:#a855f7,stroke-width:2px,color:#f8fafc;
    classDef galleryNode fill:#1e3a5f,stroke:#38bdf8,stroke-width:2px,color:#f8fafc;
    classDef coreNode fill:#1e293b,stroke:#64748b,stroke-width:2px,color:#f8fafc;
    classDef baseNode fill:#0f172a,stroke:#334155,stroke-width:2px,color:#f8fafc;
    classDef toolNode fill:#18181b,stroke:#71717a,stroke-width:1px,stroke-dasharray: 4 4,color:#d4d4d8;

    class GUI appNode;
    class GALLERY galleryNode;
    class RENDER,CONFIG,MESSAGING,VIEWER,PTY coreNode;
    class INPUT,TERMINAL,DIRS baseNode;
    class XTASK toolNode;
```

---

## 2. Platform Purity & Boundaries

Noriba maintains strict separation between OS-independent pure-Rust crates and platform-adapted subsystems.

```mermaid
flowchart LR
    subgraph PureRust["Pure Rust Crates (OS-Independent)"]
        direction TB
        C_TERM["noriba-terminal<br/><i>VT emulation & cell grid</i>"]
        C_INP["noriba-input<br/><i>Key/mouse escape encodings</i>"]
        C_CFG["noriba-config<br/><i>Config parser & TOML schema</i>"]
        C_VIEW["noriba-viewer<br/><i>Viewer IPC & markdown quote</i>"]
        C_MSG["noriba-messaging<br/><i>Argon2id, CPace, AEAD, mDNS</i>"]
    end

    subgraph PlatformSpecific["Platform-Specific Implementations"]
        direction TB
        C_DIRS["noriba-dirs<br/><i>Known Folders (Win) / home directory (macOS)</i>"]
        C_PTY["noriba-pty<br/><i>ConPTY (Win) / openpty (macOS)</i>"]
        C_RND["noriba-render<br/><i>Direct2D (Win) / Metal & CoreText (macOS)</i>"]
        C_GAL["noriba-gallery<br/><i>D2D / AppKit visual widgets</i>"]
        C_GUI["noriba-gui<br/><i>Win32 / Cocoa event loops & windows</i>"]
    end

    PureRust -.->|"Integrated by"| PlatformSpecific

    classDef pure fill:#064e3b,stroke:#10b981,stroke-width:2px,color:#ecfdf5;
    classDef plat fill:#431407,stroke:#f97316,stroke-width:2px,color:#fff7ed;

    class C_TERM,C_INP,C_CFG,C_VIEW,C_MSG pure;
    class C_DIRS,C_PTY,C_RND,C_GAL,C_GUI plat;
```

### Architectural Isolation Invariants
- **Zero OS dependencies**: `noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, and `noriba-messaging` carry no direct `windows-rs` or `objc2` dependencies and compile on any standard Rust target. The OS calls that find the per-user folders live only in `noriba-dirs` (ADR 0046).
- **`noriba-gallery` target independence**: Pure data structs, theme tokens, and layout schemas compile everywhere. OS-specific Direct2D and AppKit render methods are isolated behind `#[cfg(target_os = ...)]`.
- **Single Source of Truth**: UI layout is exclusively computed via Taffy within `noriba-gui`, utilizing metrics provided by `noriba-render`.

---

## 3. Detailed Crate Catalog

| Crate | Kind | Primary Roles & Key Responsibilities |
| :--- | :--- | :--- |
| **`noriba-gui`** | `bin` + `lib` | Application entry point (`noriba` binary) and companion CLI (`noriba-cli`: `view`, `msg`, `terminal` and `list` subcommands over the local IPC endpoint). Manages reactive UI state, native Win32/Cocoa window loops, `InputRouter` event routing, Taffy layout computation, and session lifecycles. |
| **`noriba-gallery`** | `bin` + `lib` | Design system tokens, color palettes, visual primitives (Sidebar, Preview Carousel, Splitter, Tabs), and standalone showcase runner (`cargo run -p noriba-gallery`). |
| **`noriba-render`** | `lib` | OS-neutral render traits (`Canvas`, `FontLoader`, `RenderBackend`), font metrics, and cell grid painter. Implements Direct2D/DirectWrite on Windows and Metal/CoreText on macOS. |
| **`noriba-viewer`** | `lib` | Built-in file viewer and `noriba-cli` IPC protocol (`IpcRequest` / `IpcResponse`, including `TerminalOpen` / `TerminalClose` and `ListSet` / `ListClear`), the sidebar list's row types and checks (`list`), document kind detection (Markdown, PDF, image, Mermaid, source code), Markdown resolution, document quote formatters, and the `web` module of the in-app browser (`WebUrl` parser and display, the link URL gate shared with `noriba-cli`, download file-name rules; depends on the `url`, `psl` and `unicode-width` crates). Embeds bundled viewer assets (HTML/CSS/JS), the modern PDF.js distribution, and `mermaid.min.js`. |
| **`noriba-messaging`** | `lib` | P2P encrypted terminal bus. Derives project keys via Argon2id, runs CPace handshakes with key confirmation, transmits AEAD encrypted frames, discovers local peers using mDNS (`mdns-sd`), and defines the remote terminal view's mirror wire format (`MirrorFrame`, `WireStatus`, `InputKey`). |
| **`noriba-pty`** | `lib` | Platform PTY abstractions wrapping `portable-pty` (Windows ConPTY, macOS openpty) with bounded backpressure flow control and an in-memory `FakePty` for hermetic testing. |
| **`noriba-config`** | `lib` | Pure-Rust configuration TOML schema, file loader, validation, and command-line argument overrides. |
| **`noriba-dirs`** | `lib` | The config, local data, home and downloads folders (Windows Known Folders, macOS from the home directory) without the `dirs` crate; an empty or relative path is `None`. |
| **`noriba-input`** | `lib` | Pure-Rust keyboard, mouse, and ANSI/VT escape sequence encoder. Transforms semantic events into terminal byte streams. |
| **`noriba-terminal`** | `lib` | Pure-Rust terminal emulation core: VT/ANSI parser, screen grid buffer, cursor positioning, selection ranges, and scrollback history. |
| **`xtask`** | `bin` | Internal developer tool and QA automation runner (outside product graph). Drives automated test matrices, dual-gate release verifications, visual baseline blessing, macOS app and MSIX bundling, third-party notices (`cargo xtask notices`), and the README screenshot kit (`cargo xtask screenshot`, which depends on `noriba-config` to write the demo profile). |

---

## 4. End-to-End Data & Event Pipeline

The diagram below illustrates how user input and PTY terminal output flow across the crate boundaries:

```mermaid
sequenceDiagram
    autonumber
    actor User as User / OS
    participant GUI as noriba-gui
    participant Input as noriba-input
    participant PTY as noriba-pty
    participant Term as noriba-terminal
    participant Render as noriba-render

    %% Input sequence
    User->>GUI: Key / Mouse Event (Win32 / Cocoa)
    GUI->>Input: Translate to semantic event & encode
    Input-->>GUI: VT escape sequence bytes
    GUI->>PTY: Write bytes to PTY stream

    %% PTY to Screen update
    PTY-->>GUI: Background thread reads output chunk (WakeFn)
    GUI->>Term: Terminal::feed(bytes)
    Term->>Term: VT Parser updates screen grid & cursor
    GUI->>Render: Frame render trigger (WM_PAINT / CVDisplayLink)
    Render->>Term: Read cell grid contents & attributes
    Render->>GUI: Paint cells to native surface (D2D / Metal)
    GUI-->>User: Screen presentation (DXGI / CAMetalLayer)
```
