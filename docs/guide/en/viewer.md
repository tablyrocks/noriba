# File viewer guide

How to use the file viewer (`noriba-cli view`), which shows Markdown, PDF, images, Mermaid diagrams and source code next to a noriba terminal. Markdown arrived in v0.5.0, PDF in v0.5.8, source code in v0.5.13, jumping and searching in v0.5.14, standalone images in v0.5.26, Mermaid diagrams in v0.5.34, and web pages in v0.6.0 (see "12. Web pages").

## 1. What the file viewer does

- It shows Markdown (`.md` / `.markdown`), PDF (`.pdf`), images (`.png`, `.jpg`, `.svg`, …), Mermaid diagrams (`.mmd`, `.mermaid`) and source code or other text files (`main.rs`, `Cargo.toml`, `.gitignore` and so on) to the right of the terminal.
- There is **one viewer per terminal**. Switching terminals switches to that terminal's viewer.
- When the file you are viewing is saved, the viewer **reloads it by itself**. There is no need to open it again.
- You can copy selected text as a quote that carries the file name and the line number (the page number for a PDF), and paste it straight to an AI agent to ask about it.
- In the other direction, an agent can move the viewer to a line, a page, a heading or a search match (`view goto` / `view find` / `view outline`), so it can show you the place it is talking about.

For example:

- Read a design or a plan that an agent wrote, right next to the terminal. When the agent rewrites it, the view updates by itself.
- Read a paper or a specification PDF and ask an agent about the passages you quote from it.
- Ask an agent to "jump to the chapter about X" or "show me where it says Y", and the place comes to the middle of the viewer, selected.
- Read the source file an agent just changed, with line numbers and colours.

## 2. Opening and closing

### 2.1 Commands

Open the viewer with `noriba-cli` from inside a noriba terminal (PowerShell, WSL, zsh or bash alike: noriba puts it on the `PATH`).

```sh
noriba-cli view open README.md     # open in this terminal's viewer (replaces the file shown)
noriba-cli view open spec.pdf      # PDFs open in the same viewer
noriba-cli view open src/main.rs   # so do source files
noriba-cli view open docs/plan.md:40-72   # open at lines 40-72
noriba-cli view open spec.pdf p.3  # open a PDF at page 3
noriba-cli view open https://example.com/docs   # a web page, in the browser slot (see "12. Web pages")
noriba-cli view status --web       # which page is shown
noriba-cli view close              # close the viewer (or the browser: see below)
```

- `noriba-cli open <file>` and `noriba-cli close` are shortcuts for `view open` and `view close`.
- `noriba-cli view <command> --help` (or `-h`) prints the flags and examples of one command, and `noriba-cli view --help` lists the commands. Help works anywhere, also outside noriba.
- A place after the file (`:12`, `:12-20`, or ` p.3` for a PDF) opens the file there, as `view goto` does (see "6. Jumping and searching"). A whole quote copied from the viewer works too, passed as one argument: `noriba-cli view open 'docs/plan.md:12 "## Overview"'` (the quoted text is ignored).
- A relative path is resolved against the shell's current directory.
- In WSL you can pass `/mnt/c/...` paths as well as paths inside WSL such as `/home/...`. noriba translates them to Windows paths.
- An argument that starts with `http://` or `https://` is a web page; anything else is a file. A web page takes no place (`:12`, `p.3`).
- A terminal has two slots, the file viewer and the web page. `view status` and `view close` take `--web` or `--file` to pick one; without a flag they act on the one in front.
- Running `view close` when no viewer is open is not an error.
- On success nothing is printed (with a place, the place it went to is printed).

### 2.2 Files you can open

| Kind | Extensions | Size limit |
|---|---|---|
| Markdown | `.md`, `.markdown` | 10 MB |
| PDF | `.pdf` | 50 MB |
| Image | `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg` | 10 MB |
| Mermaid diagram (v0.5.34) | `.mmd`, `.mermaid` | 10 MB |
| Source code and other text | anything else that is not an image or a Mermaid diagram, or no extension (`.rs`, `.toml`, `.yml`, `Makefile`, `.gitignore`, …) | 10 MB |

- The extension is matched in any letter case (`README.MD` opens too).
- Images (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`, up to 10 MB) open on their own, fitted to the viewer; zoom with `Ctrl` / `⌘` + wheel, pinch or `Ctrl` / `⌘` + `+` / `-` / `0`, and drag or swipe sideways with two fingers on a trackpad to pan. An image has no lines or pages, so `x.png:12`, `goto` and `find` are refused (`an image has no lines or pages to address`) and `outline` prints `no outline (image)`.
- A Mermaid diagram (`.mmd`, `.mermaid`, v0.5.34) is drawn and then shown like an image: fitted to the viewer, with the same zoom and pan, and `x.mmd:12`, `goto` and `find` are refused the same way (`outline` prints `no outline (Mermaid diagram)`). A syntax error shows `Mermaid syntax error: …` above the source instead.
- A file over its limit still opens, but the viewer shows `Too large (max 10 MB)` (for a PDF, `Too large (PDFs max 50 MB)`) instead of the document.
- A source or text file that looks binary (a NUL byte in its first 8 KiB, which includes UTF-16 text) opens with `Not a text file` instead of the content.

### 2.3 The layout

The viewer sits to the right of the terminal.

- **Width**: drag the divider between the terminal and the viewer. The ratio is saved and reused the next time. The terminal never gets narrower than 320 px. When the window is narrow the viewer gives way first (its usual minimum is 320 px, but it gets narrower when there is no room), and in a window narrower still the viewer is not shown.
- **Header**, from left to right:
  - `📄 file name`
  - for Markdown, the `Preview | Raw` switch; for a PDF, the page number (`p.3 / 12`); for source code, the language (`Rust`, `TOML`, `Text`)
  - `✨ Updated`, shown for 2 seconds right after a reload
  - `📋 Quote | Plain`, which picks the copy format (see "7. Copying selected text")
  - ✕, which closes the viewer
  - When the terminal has a web page too, a `📄 | 🌐` switch (next to ✕) brings the file or the page to the front. A web page's header is described in "12. Web pages".
- **Look**: the viewer's colours follow the terminal's colour scheme (light for a light scheme, dark for a dark one). The text size is the terminal's font size. PDF pages always stay white paper.

### 2.4 Switching terminals and restarting

- Each terminal's viewer (the open file, the scroll position, `Preview` / `Raw`, and a PDF's page and zoom) is saved and comes back the next time noriba starts.
- When a file is opened in a terminal you are not looking at, that terminal gets a `📄` badge, which clears when you open it.
- Closing a terminal closes its viewer too.

## 3. Reading Markdown

### 3.1 Supported syntax

Besides standard Markdown, the viewer supports:

- tables
- task lists (`- [x] done`)
- strikethrough (`~~text~~`)
- automatic links for URLs
- footnotes
- syntax highlighting in code blocks
- Mermaid diagrams in ```` ```mermaid ```` code blocks (v0.5.34): drawn to fit the page width; click a diagram to see it at its full size and click again to fit it back. Colours follow the light / dark scheme, and a block with a syntax error shows `Mermaid syntax error: …` above its source while the rest of the document still renders. The bundled mermaid.js needs no network.

Math is not supported. HTML written inside the Markdown is not shown; it is removed.

The `Preview | Raw` switch in the header toggles between the formatted view (`Preview`) and the source as it is, with line numbers (`Raw`).

### 3.2 Images

- Only images in **the document's folder or a folder below it** are shown (relative paths such as `![diagram](images/arch.png)`).
- The formats are PNG, JPEG, GIF, WebP and SVG, up to 10 MB per image.
- Images on the internet (`https://...`) and images outside the folder (`../x.png` or absolute paths) are not shown.
- A path with spaces, such as `![diagram](my image.png)`, works.

### 3.3 Links

| Link target | What happens |
|---|---|
| An anchor in the same document (`#...`), such as a footnote or a heading | Scrolls there. A link to a heading (such as `[Overview](#overview)`) scrolls the heading to the top of the pane (v0.5.14) |
| `http://` / `https://` | Opens in noriba's browser in this terminal (see "12. Web pages"). Which browser it opens in follows Settings > Web Browser > Open links in (with `System browser` it asks first and then opens your usual browser). Shift + click does not change that for a link in a document; it applies to terminal links only (`Ctrl` / `⌘` + `Shift` + click). If the text you clicked and the real destination differ (for example the link says `docs.google.com` but goes to another site), or the destination is an internationalised (`xn--`) host name, noriba first shows the destination host name and asks |
| A Markdown, PDF, image or source file in the same folder or below it | Opens in this viewer (a source file as code, v0.5.13; an image on its own, v0.5.26) |
| Anything else (files outside the folder, `file:` and so on) | Nothing happens |

### 3.4 Automatic reload

- When the file you are viewing is saved, the viewer reloads it at once. If the content did not change, nothing happens.
- The scroll position stays where it was.
- When the reload happens while that terminal is shown, `✨ Updated` appears in the header for 2 seconds.
- When the file is deleted, the viewer keeps showing the last content and shows `Deleted`.

## 4. Reading PDFs

### 4.1 Viewing and moving around

- All pages are laid out vertically; scroll to read on.
- At first the PDF is shown **at the zoom that fits the viewer's width**. Changing the viewer's width changes the zoom with it (once you zoom in or out yourself, the zoom stays where you put it).
- The header shows the page you are on as `p.3 / 12` (the page at the top of the view).
- Clicking the PDF's table of contents or a link to another page moves to that page. Links to the internet do not open.

### 4.2 Zooming

| Action | Result |
|---|---|
| Mouse wheel with `Ctrl` held (`⌘` on a Mac) | Zoom in or out a little |
| Trackpad pinch | Zoom in or out |
| `Ctrl` + `+` (`⌘` + `+` on a Mac) | Zoom in |
| `Ctrl` + `-` (`⌘` + `-` on a Mac) | Zoom out |
| `Ctrl` + `0` (`⌘` + `0` on a Mac) | Back to the zoom that fits the viewer's width |

- The zoom ranges from 0.25x to 5x.
- When the zoomed PDF is wider than the viewer, swipe sideways with two fingers on a trackpad to scroll horizontally (on Windows since v0.7.0).
- `+` or `-` without `Ctrl` / `⌘` does not zoom.
- These keys work while the viewer has the focus (see "8. Keyboard and focus").

### 4.3 Selecting text and annotations

- Select the text on a page by dragging over it (see "7. Copying selected text").
- **Annotations (comments)**: hovering over an annotation shows its content in a popup. Clicking pins the popup, so you can select and copy the text inside it.

### 4.4 Reloads and restarts

- When the PDF you are viewing is rewritten (for example when an agent writes annotations into it), the viewer reloads it, keeping the page and the zoom. It switches only once the new version opens, so the view does not break while the file is being written.
- The next time noriba starts, the PDF opens at the same page and zoom (from the top of that page).

### 4.5 PDFs that cannot be shown

- Password-protected PDFs cannot be opened; the viewer shows `Could not display: ...`.
- On macOS, showing PDFs needs a WebKit at the level of Safari 17.4 or later. With an older one the viewer shows `Showing PDFs needs a newer WebKit (Safari 17.4 or later)`. Update macOS or Safari.

## 5. Reading source code

- Every line has its line number on the left. Line numbers are never part of a selection or a copy.
- The language is chosen from the extension or the file name (such as `Makefile`) and shown in the header. Known languages are coloured; anything else is shown as plain `Text` with line numbers only. The language is never guessed from the content.
- Long lines wrap (there is no horizontal scrolling).
- Files over 512 KiB are shown without colours, so that they open quickly.
- When the file is saved, it reloads with the scroll position kept, as Markdown does. There is no `Preview | Raw` switch.
- A relative link in a Markdown document to a source file in the same folder (or below it) opens that file as code.

## 6. Jumping and searching

These commands work on the document already open in this terminal's viewer (open it first with `view open`). They are meant mostly for AI agents (see "9. Using it with AI agents"), but you can type them yourself as well.

```sh
noriba-cli view goto 120           # line 120 (Markdown, source code)
noriba-cli view goto 40-72         # lines 40 to 72
noriba-cli view goto p.3           # page 3 (PDF)
noriba-cli view find "error handling"     # search and jump to the first match
noriba-cli view find "error handling" --list   # only list the matches
noriba-cli view find "error handling" --nth 3  # jump to the 3rd match
noriba-cli view find --next        # next match of the last search (--prev: previous)
noriba-cli view outline            # list the headings (Markdown) or bookmarks (PDF)
noriba-cli view status             # which file and which lines / page are on screen
```

- **Places**: a Markdown or source file is addressed by line (`12`, `12-20`), a PDF by page (`p.3`; `p.3-5` goes to page 3). Mixing them is an error.
- **How a jump looks**: the target comes to about the middle of the viewer and is selected (a range of lines, or the matched text). `goto p.N` puts the top of the page at the top of the viewer and selects nothing. A jump never moves the keyboard focus, so your typing in the terminal is not disturbed. After a jump, the header's copy button copies the selected place as a quote.
- **Output**: `goto` prints where it went (`docs/plan.md:12 "## overview"`: the line's text in lower case, spaces squeezed). `find` prints the number of matches, one line per match (`<number>  <place>  <excerpt>`), and `jumped to #1 (<place>)` at the end. `outline` prints `<line>  ## Title` for Markdown and `p.<page>  Title` for a PDF. `status` prints `docs/plan.md:40-72 (Markdown, 120 lines)` or `paper.pdf p.3 of 120 (PDF)`.
- **Search** ignores letter case and differences in spaces and line breaks. In Markdown it searches the source text.
- **A terminal you are not looking at**: a jump in a terminal that is not shown is applied when you switch to it. `goto` and `view open` with a place say so by ending their output with ` (shown when this terminal is active)`.
- **PDF**: searching and listing the outline of a PDF happen in the viewer itself, so they need the PDF to be on screen (that terminal active, window visible). A first search of a large book can take a few seconds. A PDF without bookmarks prints `no outline (the PDF has no bookmarks)`; use `view find` with the chapter title instead.
- A source file has no outline (`no outline (source file)`), and neither has Markdown without headings (`no outline (no headings)`).

## 7. Copying selected text

When you select text in the viewer and copy it, the clipboard gets it in the format chosen with `📋 Quote | Plain` in the header.

### 7.1 How to copy

Any of these copies:

- `Ctrl` + `C` inside the viewer (`⌘` + `C` on a Mac)
- noriba's copy shortcut `Ctrl` + `Shift` + `C` (Windows)
- finishing a mouse selection, while `Copy on Select` in the Settings dialog (Terminal tab) is on (it is on by default)

### 7.2 Formats

| Format | Markdown / source code | PDF |
|---|---|---|
| `Quote` (default) | `docs/plan.md:12 "selected text"`, `src/main.rs:12-15 "…"` | `paper.pdf p.3 "selected text"`, `paper.pdf p.3-4 "…"` |
| `Plain` | The selected text as it is | The selected text as it is |

- In `Quote`, the number is the source line for Markdown and source code, and the page for a PDF. A selection across several lines or pages gives a range such as `12-15`.
- In `Quote`, line breaks and runs of spaces become one space, so the text is on one line.
- The file path is relative when the file is inside the terminal's current directory, and absolute otherwise. In a WSL terminal it is written as a WSL path such as `/home/...` or `/mnt/c/...`.
- The format you choose is saved and used from then on.

Paste a `Quote` to an agent as it is, and it knows which place of which document you mean (see "9. Using it with AI agents"). A `Quote` also works as the argument of `noriba-cli view open`, which opens the file at that place.

## 8. Keyboard and focus

| Action | Result |
|---|---|
| Click the viewer's body | The viewer takes the focus |
| `Ctrl` + `Shift` + `E` (`⌘` + `E` on a Mac) | Moves the focus between the terminal and the viewer |
| `Esc` (in the viewer) | Gives the focus back to the terminal |
| `Ctrl` + `Shift` + `W` (`⌘` + `W` on a Mac) | Closes the viewer while it has the focus (while the terminal has the focus, it closes the terminal) |

- While the viewer has the focus, the terminal's cursor is drawn hollow.
- Scroll as usual: mouse wheel, arrow keys, `PageUp` / `PageDown` and so on.
- noriba's shortcuts (`Ctrl` + `Shift` + … / `⌘` + …) keep working inside the viewer.
- While a web page has the focus, every key except noriba's shortcuts goes to the page, `Esc` included; use `Ctrl` + `Shift` + `E` (`⌘` + `E`) to return to the terminal. A page takes the focus only when you click it or switch to it, never by itself.
- The document viewer has no search box (`Ctrl` + `F`) and no right-click menu. To search, use `noriba-cli view find` (see "6. Jumping and searching") or ask an agent.

## 9. Using it with AI agents

### 9.1 Install the agent skill

[`skills/noriba-viewer`](../../../skills/noriba-viewer/SKILL.md) in the noriba repository is a skill that teaches an agent how to use the viewer. With it installed you can ask, for example:

- "open the design you just wrote in the viewer", "show this PDF in the viewer", "show main.rs in the viewer", "close the viewer"
- "jump to the chapter about error handling", "show me where it says retry", "the next one", "go to page 3", "where am I?"
- paste a `Quote` copied from the viewer and ask "what does this mean?"

An agent with the skill opens the viewer only when asked; it never switches what you are looking at on its own. When asked to jump, it finds the place with `view outline` / `view find` and moves there with `view goto` or `view find --nth`.

To have an agent show you something in order, one small piece at a time ("walk me through how this works", "explain it while showing it, step by step"), install [`skills/noriba-guided-tour`](../../../skills/noriba-guided-tour/SKILL.md) too. It first lists the stops, then shows one stop (about 20 lines, one page, an image or a web page) in the viewer, explains it in the chat, and asks whether to go on, see more detail or end; it waits for your answer, and you can type a question instead.

[`skills/README.md`](../../../skills/README.md) explains how to install them for Claude Code, Codex CLI and Antigravity CLI.

### 9.2 A handy flow

1. Have an agent write a design or a plan, and ask it to "open it in the viewer".
2. While reading, copy a passage with `Quote`, paste it to the agent, and ask a question or request a change.
3. When the agent rewrites the file, the viewer reloads it (`✨ Updated`).
4. Ask the agent to "show me the part you changed", and it jumps the viewer there.

The same flow works with PDFs. When an agent writes annotations into a PDF, the viewer shows them.

## 10. Safety restrictions

The viewer is built so that opening a document does not put your computer at risk:

- HTML and scripts inside Markdown are not run.
- Scripts and forms inside PDFs are not run.
- It loads only files built into noriba and images in the document's folder (and below). The document viewer does not connect to the internet.
- Internet links (`http://` / `https://`) in a document are never loaded inside the document viewer: they open in noriba's browser (a separate part, see "12. Web pages") or in your usual browser, after the checks described in "3.3 Links".
- The connection between `noriba-cli` and noriba accepts only processes of the same user.

## 11. Troubleshooting

### 11.1 `noriba-cli` errors

| Message | Cause and what to do |
|---|---|
| `run this inside a noriba terminal (...)` | You ran it outside noriba. Run it in a noriba terminal |
| `no such file: <path>` | There is no such file (a folder gives this too). Check the path |
| `an image has no lines or pages to address` | You gave an image a line or page (`x.png:12`), or ran `goto` / `find` on one. Open it without a place |
| `no file is open in the viewer` | `goto` / `find` / `outline` / `status` need an open document. Open it with `view open` first |
| `line 999 is beyond the end of the file (120 lines)` / `page 999 is beyond the last page (120)` | That place does not exist |
| `a PDF is addressed by page (p.3), not by line` / `a Markdown or source file is addressed by line (12), not by page` | Use the other form of the place |
| `the document is still loading, retry` | Wait a moment and run it again |
| `no matches for "<text>"` | Nothing matched. Try a shorter phrase or another wording (in a PDF, vertical text, ruby and split glyphs often keep a phrase from matching) |
| `match 7 does not exist (3 matches)` / `no previous find` / `no more matches (3 of 3)` / `already at the first match` | `--nth` is out of range, there was no earlier `find`, or you are at the end of the matches |
| `the PDF is not on screen (...)` | A PDF can be searched only while it is shown. Switch to this terminal and show the noriba window |
| `the viewer page did not answer` | The viewer did not answer in time (a very large PDF). Run it once more |
| ``this noriba does not support `view goto` (update noriba)`` / `this noriba ignored the location (update noriba)` | The running noriba is older than `noriba-cli`. Update noriba |
| `not available for a web page (the web pane is in front)` | `goto` / `find` / `outline` work on a document, and the web page is in front. Switch to the file with the `📄 \| 🌐` button, or close the page with `view close --web` |
| `no web page is open in the viewer` | `view status --web` found no page. Open one with `view open <URL>` |
| `cannot open the URL: ...` | noriba refused the URL it received (for example not http / https, userinfo, no host, or over the very generous length cap). The reason follows the colon |
| `noriba-cli: view open: <reason>` | `noriba-cli` itself refused the URL before asking noriba (not http / https, userinfo, no host, too long, ...). Exit code 2. Fix the URL |
| `unknown terminal` | noriba no longer knows this terminal. Reopen the terminal |
| `cannot communicate with noriba: ...` / `noriba is not responding` | noriba does not answer. It may have quit or be busy |
| `noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba ...` (a line after `cannot communicate with noriba`) | A permission error kept `noriba-cli` from noriba, and a sandbox around the agent may be the reason. See [Using noriba-cli from a sandboxed agent](sandbox.md) |
| `cannot encode the request (is the path valid UTF-8?): ...` | The path contains characters that cannot be handled |

`noriba-cli` exits with 0 on success, 2 on a usage error, when run outside noriba, or when it refuses a URL itself (before asking noriba), and 1 when noriba refused or did not answer.

### 11.2 Messages in the viewer

| Message | Meaning and what to do |
|---|---|
| `Loading…` | The PDF is loading |
| `Not found` | The file that was open when noriba last quit was gone at the next start |
| `Deleted` | The file being shown was deleted (the last content stays on screen) |
| `Too large (max 10 MB)` / `Too large (PDFs max 50 MB)` | The file is over its limit (see "2.2 Files you can open") |
| `Not a text file` | The source or text file looks binary (a NUL byte in its first 8 KiB; UTF-16 text counts too). The last content shown stays |
| `Could not display: ...` | Loading failed: a password-protected PDF, a broken file and so on |
| `Could not display` | The part that draws the viewer kept crashing, so the viewer gave up. Close the viewer and open it again |
| `WebView2 Runtime is required` | On Windows, the Microsoft Edge WebView2 runtime the viewer draws with was not found. Install the WebView2 runtime |
| `Viewer unavailable (could not create WebView2)` | On Windows, the Microsoft Edge WebView2 runtime the viewer draws with is not available. Install (or repair) the WebView2 runtime |
| `Viewer unavailable (could not create the WebView)` | On macOS, the WebView the viewer draws with could not be created. Restart noriba |
| `Update the WebView2 Runtime to use the browser` | On Windows, the web page browser needs a newer Microsoft Edge WebView2 runtime than the one installed. Update the WebView2 runtime |
| `Showing PDFs needs a newer WebKit (Safari 17.4 or later)` | The part that shows PDFs could not be loaded, usually because WebKit is too old. Update macOS or Safari |

### 11.3 Other problems

- **The viewer does not appear**: in a window that is too narrow, the viewer is not shown. Widen the window or collapse the sidebar.
- **The file changed but the view did not**: when a reload fails, the viewer keeps the previous content. Check that the file has been written completely and is not broken.
- **An image does not show**: check that the image is in the document's folder (or below it), is in a supported format (PNG / JPEG / GIF / WebP / SVG) and is 10 MB or smaller. Images on the internet are not shown.

## 12. Web pages

Since v0.6.0 a terminal can also show a web page, next to the file viewer, in the same pane. It is meant for the pages you read while working: documentation, a dev server, a Google Doc. It is not a general-purpose browser.

### 12.1 Opening a page

- `noriba-cli view open https://example.com/docs` shows the page. Opening a link from the terminal (`Ctrl` + click, `⌘` + click on a Mac) or from Markdown or a PDF does the same, unless you changed Settings > Web Browser > Open links in to `System browser`.
- When the terminal has both a file and a page, switch with the `📄 | 🌐` button in the header. The page is restored when noriba starts again (its address without the query and fragment).
- The header has back, forward and reload (which becomes stop while loading), the address, `↗` (open this page in your usual browser, after a confirmation), the `📄 | 🌐` switch and ✕. A small strip below the header tells you about a saved download or a blocked link. If the page's render process crashes, noriba reloads it once by itself; after a second crash within 30 seconds the page area shows "Page crashed" with a Reload button. If the whole browser process exits, the page area shows "Page crashed" at once (nothing is reloaded by itself): press Reload. A page that is only hung is not reloaded by itself either, because a busy page would lose its unsaved state.
- The address always shows the real domain in full (`accounts.google.com.verify-session.example.net` shows `example.net` in the normal colour; the rest is dimmed and may be shortened). Non-ASCII host names are shown in their `xn--` form. The lock appears only for `https` pages without a certificate error; `http` pages are marked Not secure. Click the address to copy it.

### 12.2 What works

- Login, Google Docs and similar sites, forms, `alert` / `confirm` / `prompt` (shown as noriba dialogs that name the page's domain; a page that keeps raising them can be muted), and the page's "Leave this page?" question on Windows.
- Choosing a file to upload (the system's file chooser).
- Downloads: saved into your Downloads folder under a cleaned-up name, never opened automatically. Programs and scripts (`.exe`, `.msi`, `.bat`, `.ps1`, `.app`, `.dmg` and so on) ask before they are saved. The strip then offers "Show in folder", which selects the file without opening it.
- Right-click menu with Cut, Copy, Paste, Select All, Copy link, Copy image, Back, Forward and Reload.
- Links that would open a new window (`target=_blank`, `window.open`) open in the same page.
- Your logins are kept between runs, apart from the file viewer: in `%LOCALAPPDATA%\noriba\browser` on Windows and in noriba's own website data store on a Mac (debug builds use separate ones, so a development build does not touch your usual logins).

### 12.3 What is blocked, on purpose

- A page cannot talk to noriba, cannot start other apps (`mailto:`, `ms-...:` and so on are cancelled with a notice) and cannot read the file viewer's files.
- Only `http`, `https` and `about:blank` can be opened as a page. `file:`, `javascript:` and custom schemes are cancelled. A `blob:` or `data:` address cannot be the whole page (inside a frame it works).
- Every permission request is refused: camera, microphone, location, notifications, clipboard reading, and so on. Screen sharing is blocked.
- A certificate error stops the page and cannot be clicked through. A development server with a self-signed `https` certificate does not open; use `http`, or a trusted certificate.
- Basic / Digest / NTLM sign-in prompts and client certificates are cancelled.
- Files cannot be dragged onto a page.
- The page's title and address never appear in the sidebar, the window title, the tray or menu bar, notifications, or the remote terminal list.

### 12.4 Clear browser data

**Settings** (`Ctrl` + `,`, `⌘` + `,`) > **Web Browser** > **Clear browser data...** deletes every cookie, site data and cache of noriba's browser after a confirmation. **You are signed out of every site.** It works even when no page is open. If it fails, noriba posts a notification (`Couldn't clear browser data`).

The same tab has **Open links in** (`noriba's browser` or `System browser`), saved as `[browser] open_links_in` in `settings.toml`.

### 12.5 Known limits

- **Sign-in popups**: sites that rely on `window.opener` (for example some "Sign in with Google" popups on other sites) open the popup in the same page, which can break them. Use `↗` to continue in your usual browser.
- **A hung page**: noriba does not reload a page that stops answering (Windows reports it as unresponsive): a busy Docs or Sheets page would lose its unsaved state. Wait for it, or press Reload.
- **Downloads from a page**: on Windows the browser's own rule applies: a page gets one download and is refused further ones until you go to another page ("Blocked a permission request"). On macOS a page's first download is saved; each further one needs a click or key press of yours in the page within a few seconds, and a page you are not looking at gets only its first. The rest are refused with a notice, and a page that reloads itself does not get a new first download; opening a page from noriba, or Reload / Back / Forward in the header, starts the count over.
- **Pop-ups**: a new window opens (in the same page) only for a click of yours and only from the page's own origin (the same scheme, host and port: `sub.site.example` is another origin). On Windows a script's pop-up is blocked by the browser itself, and a click inside a frame of another origin (an ad) is blocked with a notice; on macOS such pop-ups are refused without a message.
- `w = window.open('about:blank'); w.location = ...` does nothing, because a new window is opened in the same page.
- **Printing**: if a page calls `window.print()` the system's print screen can appear; you choose whether to print.
- **Clear browser data and open pages**: the open pages are reloaded right after the data is cleared. For a moment a page that is still running can write a cookie again (a timer or a background request); reload or close it if you need certainty.
- **Hidden pages**: a page in a terminal you switched away from keeps playing sound, running timers and using CPU. There is no indicator yet.
- **Where logins are stored, and who can read them**: when you sign in to a site in noriba's browser, the signed-in state (cookies) is saved on disk. Any program that runs under your user account can read those files, and that includes AI agents running in noriba's terminals. A program that reads them could use the site as you, signed in.
  - Windows encrypts the files (DPAPI), but any program running as the same user can decrypt them.
  - macOS does not encrypt them; file permissions keep other users out.

  When you run programs or agents you do not trust, do not sign in to important accounts, or wipe the data afterwards with **Clear browser data** in Settings > Web Browser.
- **Multi-line paste**: copying from a page and pasting into a neighbouring terminal that has bracketed paste off pastes every line at once (tracked separately).
- **macOS only**: there is no "Leave this page?" question, and no geolocation or notification permission question (the requests are refused); the right-click menu has no Cut or Select All (the keys `⌘` + `X` and `⌘` + `A` still work).
