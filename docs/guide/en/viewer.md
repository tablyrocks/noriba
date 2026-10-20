# File viewer guide

How to use the file viewer (`noriba-cli view`), which shows Markdown and PDF next to a noriba terminal. Markdown arrived in v0.5.0 and PDF in v0.5.8.

## 1. What the file viewer does

- It shows Markdown (`.md` / `.markdown`) and PDF (`.pdf`) to the right of the terminal.
- There is **one viewer per terminal**. Switching terminals switches to that terminal's viewer.
- When the file you are viewing is saved, the viewer **reloads it by itself**. There is no need to open it again.
- You can copy selected text as a quote that carries the file name and the line number (the page number for a PDF), and paste it straight to an AI agent to ask about it.

For example:

- Read a design or a plan that an agent wrote, right next to the terminal. When the agent rewrites it, the view updates by itself.
- Read a paper or a specification PDF and ask an agent about the passages you quote from it.

## 2. Opening and closing

### 2.1 Commands

Open the viewer with `noriba-cli` from inside a noriba terminal (PowerShell, WSL, zsh or bash alike: noriba puts it on the `PATH`).

```sh
noriba-cli view open README.md     # open in this terminal's viewer (replaces the file shown)
noriba-cli view open spec.pdf      # PDFs open in the same viewer
noriba-cli view close              # close the viewer
```

- `noriba-cli open <file>` and `noriba-cli close` are shortcuts for `view open` and `view close`.
- A relative path is resolved against the shell's current directory.
- In WSL you can pass `/mnt/c/...` paths as well as paths inside WSL such as `/home/...`. noriba translates them to Windows paths.
- Running `view close` when no viewer is open is not an error.
- On success nothing is printed.

### 2.2 Files you can open

| Kind | Extensions | Size limit |
|---|---|---|
| Markdown | `.md`, `.markdown` | 10 MB |
| PDF | `.pdf` | 50 MB |

- The extension is matched in any letter case (`README.MD` opens too).
- Other kinds of files cannot be opened (`not a viewable file (.md / .markdown / .pdf)` is printed).
- A file over its limit still opens, but the viewer shows `大きすぎます (10 MB まで)` ("too large, up to 10 MB"; for a PDF, `大きすぎます (PDF は 50 MB まで)`) instead of the document.

### 2.3 The layout

The viewer sits to the right of the terminal.

- **Width**: drag the divider between the terminal and the viewer. The ratio is saved and reused the next time. The terminal never gets narrower than 320 px. When the window is narrow the viewer gives way first (its usual minimum is 320 px, but it gets narrower when there is no room), and in a window narrower still the viewer is not shown.
- **Header**, from left to right:
  - `📄 file name`
  - for Markdown, the `Preview | Raw` switch; for a PDF, the page number (`p.3 / 12`)
  - `✨ Updated`, shown for 2 seconds right after a reload
  - `📋 Quote | Plain`, which picks the copy format (see "5. Copying selected text")
  - ✕, which closes the viewer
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

Math and Mermaid diagrams are not supported. HTML written inside the Markdown is not shown; it is removed.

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
| `http://` / `https://` | Opens in your usual browser |
| A `.md` / `.markdown` / `.pdf` file in the same folder or below it | Opens in this viewer |
| Anything else (other kinds of files, outside the folder, `file:` and so on) | Nothing happens |

### 3.4 Automatic reload

- When the file you are viewing is saved, the viewer reloads it at once. If the content did not change, nothing happens.
- The scroll position stays where it was.
- When the reload happens while that terminal is shown, `✨ Updated` appears in the header for 2 seconds.
- When the file is deleted, the viewer keeps showing the last content and shows `削除されました` ("deleted").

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
- `+` or `-` without `Ctrl` / `⌘` does not zoom.
- These keys work while the viewer has the focus (see "6. Keyboard and focus").

### 4.3 Selecting text and annotations

- Select the text on a page by dragging over it (see "5. Copying selected text").
- **Annotations (comments)**: hovering over an annotation shows its content in a popup. Clicking pins the popup, so you can select and copy the text inside it.

### 4.4 Reloads and restarts

- When the PDF you are viewing is rewritten (for example when an agent writes annotations into it), the viewer reloads it, keeping the page and the zoom. It switches only once the new version opens, so the view does not break while the file is being written.
- The next time noriba starts, the PDF opens at the same page and zoom (from the top of that page).

### 4.5 PDFs that cannot be shown

- Password-protected PDFs cannot be opened; the viewer shows `表示できませんでした: ...` ("could not show: ...").
- On macOS, showing PDFs needs a WebKit at the level of Safari 17.4 or later. With an older one the viewer shows `PDF の表示には WebKit (Safari 17.4 以降相当) の更新が必要です` ("WebKit at the level of Safari 17.4 or later is needed to show PDFs"). Update macOS or Safari.

## 5. Copying selected text

When you select text in the viewer and copy it, the clipboard gets it in the format chosen with `📋 Quote | Plain` in the header.

### 5.1 How to copy

Any of these copies:

- `Ctrl` + `C` inside the viewer (`⌘` + `C` on a Mac)
- noriba's copy shortcut `Ctrl` + `Shift` + `C` (Windows)
- finishing a mouse selection, while `Copy on Select` in the Settings dialog (Terminal tab) is on (it is on by default)

### 5.2 Formats

| Format | Markdown | PDF |
|---|---|---|
| `Quote` (default) | `docs/plan.md:12 "selected text"`, `docs/plan.md:12-15 "…"` | `paper.pdf p.3 "selected text"`, `paper.pdf p.3-4 "…"` |
| `Plain` | The selected text as it is | The selected text as it is |

- In `Quote`, the number is the source line for Markdown and the page for a PDF. A selection across several lines or pages gives a range such as `12-15`.
- In `Quote`, line breaks and runs of spaces become one space, so the text is on one line.
- The file path is relative when the file is inside the terminal's current directory, and absolute otherwise. In a WSL terminal it is written as a WSL path such as `/home/...` or `/mnt/c/...`.
- The format you choose is saved and used from then on.

Paste a `Quote` to an agent as it is, and it knows which place of which document you mean (see "7. Using it with AI agents").

## 6. Keyboard and focus

| Action | Result |
|---|---|
| Click the viewer's body | The viewer takes the focus |
| `Ctrl` + `Shift` + `E` (`⌘` + `E` on a Mac) | Moves the focus between the terminal and the viewer |
| `Esc` (in the viewer) | Gives the focus back to the terminal |
| `Ctrl` + `Shift` + `W` (`⌘` + `W` on a Mac) | Closes the viewer while it has the focus (while the terminal has the focus, it closes the terminal) |

- While the viewer has the focus, the terminal's cursor is drawn hollow.
- Scroll as usual: mouse wheel, arrow keys, `PageUp` / `PageDown` and so on.
- noriba's shortcuts (`Ctrl` + `Shift` + … / `⌘` + …) keep working inside the viewer.
- The viewer has no text search (`Ctrl` + `F`) and no right-click menu.

## 7. Using it with AI agents

### 7.1 Install the agent skill

[`skills/noriba-viewer`](../../../skills/noriba-viewer/SKILL.md) in the noriba repository is a skill that teaches an agent how to use the viewer. With it installed you can ask, for example:

- "open the design you just wrote in the viewer", "show this PDF in the viewer", "close the viewer"
- paste a `Quote` copied from the viewer and ask "what does this mean?"

An agent with the skill opens the viewer only when asked; it never switches what you are looking at on its own.

[`skills/README.md`](../../../skills/README.md) explains how to install it for Claude Code, Codex CLI and Antigravity CLI.

### 7.2 A handy flow

1. Have an agent write a design or a plan, and ask it to "open it in the viewer".
2. While reading, copy a passage with `Quote`, paste it to the agent, and ask a question or request a change.
3. When the agent rewrites the file, the viewer reloads it (`✨ Updated`).

The same flow works with PDFs. When an agent writes annotations into a PDF, the viewer shows them.

## 8. Safety restrictions

The viewer is built so that opening a document does not put your computer at risk:

- HTML and scripts inside Markdown are not run.
- Scripts and forms inside PDFs are not run.
- It loads only files built into noriba and images in the document's folder (and below). It does not connect to the internet.
- Internet links (`http://` / `https://`) are not opened inside the viewer; they are handed to your usual browser.
- The connection between `noriba-cli` and noriba accepts only processes of the same user.

## 9. Troubleshooting

### 9.1 `noriba-cli` errors

| Message | Cause and what to do |
|---|---|
| `run this inside a noriba terminal (...)` | You ran it outside noriba. Run it in a noriba terminal |
| `no such file: <path>` | There is no such file (a folder gives this too). Check the path |
| `not a viewable file (.md / .markdown / .pdf): <path>` | This kind of file cannot be opened |
| `unknown terminal` | noriba no longer knows this terminal. Reopen the terminal |
| `cannot communicate with noriba: ...` / `noriba is not responding` | noriba does not answer. It may have quit or be busy |
| `cannot encode the request (is the path valid UTF-8?): ...` | The path contains characters that cannot be handled |

`noriba-cli` exits with 0 on success, 2 on a usage error or when run outside noriba, and 1 when noriba refused or did not answer.

### 9.2 Messages in the viewer

The viewer's own messages are in Japanese for now.

| Message | Meaning and what to do |
|---|---|
| `読み込み中…` ("loading…") | The PDF is loading |
| `見つかりません` ("not found") | The file that was open when noriba last quit was gone at the next start |
| `削除されました` ("deleted") | The file being shown was deleted (the last content stays on screen) |
| `大きすぎます (10 MB まで)` / `大きすぎます (PDF は 50 MB まで)` ("too large") | The file is over its limit (see "2.2 Files you can open") |
| `表示できませんでした: ...` ("could not show: ...") | Loading failed: a password-protected PDF, a broken file and so on |
| `表示できませんでした` ("could not show") | The part that draws the viewer kept crashing, so the viewer gave up. Close the viewer and open it again |
| `ビューアを表示できません (WebView2 を作れませんでした)` ("cannot show the viewer: could not create WebView2") | On Windows, the Microsoft Edge WebView2 runtime the viewer draws with is not available. Install (or repair) the WebView2 runtime |
| `ビューアを表示できません (WebView を作れませんでした)` ("cannot show the viewer: could not create the WebView") | On macOS, the WebView the viewer draws with could not be created. Restart noriba |
| `PDF の表示には WebKit (Safari 17.4 以降相当) の更新が必要です` ("WebKit needs an update to show PDFs") | The part that shows PDFs could not be loaded, usually because WebKit is too old. Update macOS or Safari |

### 9.3 Other problems

- **The viewer does not appear**: in a window that is too narrow, the viewer is not shown. Widen the window or collapse the sidebar.
- **The file changed but the view did not**: when a reload fails, the viewer keeps the previous content. Check that the file has been written completely and is not broken.
- **An image does not show**: check that the image is in the document's folder (or below it), is in a supported format (PNG / JPEG / GIF / WebP / SVG) and is 10 MB or smaller. Images on the internet are not shown.
