# noriba v0.3.3 Manual QA — Modal Foundation + Project CRUD + Delete Confirmations

**Instructions:** run `cargo run -p noriba-gui` and walk through each check in order. Tick the box once verified. Any failure = block the release. Record failures inline as `- [ ] blocked: <describe>` and fix before proceeding.

**Environment:** Windows 10 22H2 or Windows 11, with Google IME, MS-IME, and (optionally) ATOK installed for QA-2 IME coverage.

---

## 3-Gate Completion Criteria

v0.3.3 release requires **all three gates to be green:**

1. **Automated:** `cargo test --workspace` PASS + `cargo clippy --workspace --all-targets -- -D warnings` PASS + `cargo fmt --all --check` PASS
2. **Code Review:** superpowers:code-review feedback addressed + fork adversarial verification complete
3. **Manual QA:** all checkboxes in this document (`docs/manual-qa-v0.3.3.md`) completed and verified

---

## QA-1: Modal Open/Close Basics

### New Project Modal
- [ ] Sidebar "+ New" button click → New Project modal appears with fade+scale animation
- [ ] Modal is centered on screen with white background and rounded corners
- [ ] Modal title reads "New Project"
- [ ] TextField is focused (blue border, cursor visible)
- [ ] Placeholder text shows "Project name" or similar
- [ ] "Create" button is primary style (accent blue), "Cancel" button is secondary style (border)
- [ ] Create button is disabled when TextField is empty
- [ ] Create button becomes enabled when text is typed

### Rename Project Modal
- [ ] Sidebar Edit button (pencil icon) on any project row → Rename modal appears with animation
- [ ] Modal title reads "Rename Project"
- [ ] TextField is pre-filled with current project name
- [ ] TextField text is fully selected on open (ready to type over)
- [ ] Rename button is primary style, Cancel is secondary

### Delete Project Modal
- [ ] Sidebar Delete button (trash icon) on any non-General project row → Delete modal appears with animation
- [ ] Modal title reads "Delete Project"
- [ ] Modal shows project name and child terminal count:
  - [ ] 0 terminals: body reads `"<name>" has no terminals.` and `This cannot be undone.`
  - [ ] 1 terminal: body reads `"<name>" will be removed along with 1 running terminal.` and `This cannot be undone.`
  - [ ] 5 terminals: body reads `"<name>" will be removed along with 5 running terminals.` and `This cannot be undone.`
- [ ] Cancel button is focused by default (for safety)
- [ ] Delete button is destructive style (red)
- [ ] General project row has NO Delete button visible

### Close Terminal Modal
- [ ] Main terminal close button (✕) or preview card close button (✕) click → Close Terminal modal appears with animation
- [ ] Modal title reads "Close Terminal"
- [ ] Modal shows terminal name: `Confirm closing "<name>"?` and `This terminal will be terminated.`
- [ ] Cancel button is focused by default
- [ ] Close button is destructive style (red)

### Exit App Modal
- [ ] Window title bar ✕ button (Alt+F4 / WM_CLOSE) with 0 running terminals → no modal, app exits
- [ ] Window title bar ✕ button with 1+ running terminals → Exit App modal appears with animation
- [ ] Modal title reads "Exit noriba"
- [ ] Modal shows terminal count: `You have N running terminals.` and `Are you sure?`
- [ ] Cancel button is focused by default
- [ ] Exit button is destructive style (red)

### Animation and Interaction
- [ ] New Project modal opens: scale animates from 0.96 to 1.0, opacity fades in over ~140ms
- [ ] New Project modal closes: scale animates from 1.0 to 0.96, opacity fades out over ~100ms
- [ ] Pressing Escape in any modal → modal closes (Cancel action)
- [ ] Pressing Enter in NameEntry modal (New/Rename) with valid text → modal closes (Create/Rename action)
- [ ] Pressing Enter in Confirm modal (Delete/Close/Exit) → modal closes (Confirm action)
- [ ] Clicking Scrim (dark background) in non-destructive modals (New/Rename) → modal closes
- [ ] Clicking Scrim in destructive modals (Delete/Close/Exit) → no action (scrim is dark and unresponsive)
- [ ] Focus returns to previous widget when modal closes (e.g., Sidebar if "+ New" was clicked)

---

## QA-2: TextField / IME

### Basic Text Input
- [ ] Type ASCII characters (a-z, 0-9, space, punctuation) → text appears in real-time
- [ ] Type Japanese via Google IME → composition text appears and preview in caret position
- [ ] Complete Google IME composition (Space / Enter) → text commits to TextField
- [ ] Type Japanese via MS-IME → composition text appears
- [ ] Complete MS-IME composition → text commits
- [ ] Type Japanese via ATOK (if installed) → composition text appears
- [ ] Complete ATOK composition → text commits

### Candidate Window Behavior
- [ ] Google IME with 複数候補 (multiple candidates) → candidate window appears below caret
- [ ] Candidate window does not occlude the caret or TextField border
- [ ] Candidate window position updates when caret moves (Home / End / arrow keys)
- [ ] DPI change (150% → 100% or vice versa) while IME candidates open → candidate window repositions correctly

### Text Selection and Editing
- [ ] Home key → cursor moves to start of text
- [ ] End key → cursor moves to end of text
- [ ] Shift+Right arrow (or Shift+Left) → selection grows one character at a time, respects UTF-8 boundaries
- [ ] Shift+Ctrl+Right → selection extends to next word (or char boundary for non-ASCII)
- [ ] Typing while selection is active → selection is deleted, new character inserted
- [ ] Backspace (at start of text) → no-op
- [ ] Backspace (at cursor position) → deletes previous character (respects UTF-8 multibyte)
- [ ] Delete key (at end of text) → no-op
- [ ] Delete key (at cursor position) → deletes character under cursor

### Clipboard Operations
- [ ] Ctrl+A → all text selected (selection highlight visible)
- [ ] Ctrl+C (with selection) → text copied to system clipboard
- [ ] Ctrl+X (with selection) → text cut (deleted from field, copied to clipboard)
- [ ] Ctrl+V (with copied/cut text) → text pasted at cursor position, respects max_len
- [ ] Ctrl+V with newline in clipboard → newline converted to space
- [ ] Ctrl+V with control chars (\t / \0 / etc) in clipboard → control chars stripped
- [ ] Ctrl+V with text exceeding max_len (64 chars) → pasted text truncated, no beep

### Max Length Constraint
- [ ] Project name field max length is 64 characters
- [ ] Typing 65 characters → 65th char rejected silently
- [ ] Pasting 100-char string → truncated to 64 chars

### IME Edge Cases
- [ ] Open Google IME composition, then press Esc → composition is cancelled, TextField text unchanged
- [ ] Open Google IME composition, then press Tab (move focus away) → composition cancelled, focused widget changes
- [ ] Open Google IME, move cursor with arrow keys while composing → composition still active until commit/cancel

---

## QA-3: Project CRUD

### New Project
- [ ] Enter project name "my-project" + click Create → new project appears in Sidebar
- [ ] New project is immediately active (highlighted in Sidebar)
- [ ] New project appears in project list and can have terminals
- [ ] Empty name (or only whitespace) + click Create → button is disabled, no action
- [ ] Duplicate name (case-insensitive) "My-Project" when "my-project" exists + Create → button disabled, inline error shows `A project with that name already exists.`
- [ ] Cancel → modal closes, no project created

### Rename Project
- [ ] Enter new name "updated-name" + click Rename → project name updates in Sidebar
- [ ] Renamed project keeps all its terminals
- [ ] Rename to existing name (case-insensitive) → inline error shows, Rename disabled
- [ ] Rename "General" project → rename succeeds (General can be renamed, cannot be deleted)
- [ ] Cancel → modal closes, name unchanged

### Delete Project
- [ ] Delete project with 0 terminals → project removed from Sidebar, next project (if any) becomes active
- [ ] Delete project with 3 running terminals → modal shows "...along with 3 running terminals", Confirm → all 3 terminals are killed, project removed
- [ ] Delete non-General project → Delete button is visible on row
- [ ] Delete General project → Delete button is NOT visible on row (cannot delete General)
- [ ] If active project is deleted → active_project switches to projects[0] (General or next available)
- [ ] Cancel → modal closes, project and terminals unchanged

### Active Project Switching
- [ ] Click a project row in Sidebar → project becomes active (highlighted)
- [ ] Active project's terminals appear in preview carousel and main container
- [ ] Switch to another project → that project's terminals appear, previous project is no longer active
- [ ] After delete of active project → active switches to next available project

### Cascade Delete Behavior
- [ ] Delete project with N terminals → all N terminals are terminated (ConPTY child processes killed)
- [ ] workspace.toml is updated after cascade delete (confirmed in QA-6 via persistence check)

---

## QA-4: Delete Confirmations

### Close Terminal Confirmation
- [ ] Click ✕ on preview card (or main container close button) → Close Terminal modal appears
- [ ] Confirm → terminal is killed, modal closes
- [ ] Cancel → modal closes, terminal remains alive and running

### Exit App Confirmation
- [ ] With 0 running terminals: Alt+F4 / window ✕ → no modal, app exits cleanly
- [ ] With 1 running terminal: Alt+F4 → Exit App modal appears showing "You have 1 running terminal"
- [ ] With 5 running terminals: Alt+F4 → Exit App modal appears showing "You have 5 running terminals"
- [ ] Confirm → all terminals are terminated, workspace.toml is flushed, app exits
- [ ] Cancel → modal closes, terminals remain alive, app continues running

---

## QA-5: Input Exclusion (Modal Blocks Background)

### Keyboard Input Isolation
- [ ] Modal open → typing text does NOT appear in background terminal (TextField captures input)
- [ ] Modal open → pressing arrow keys does NOT scroll sidebar or move active terminal
- [ ] Modal open → Ctrl+C does NOT send SIGINT to terminal (TextField or modal buttons handle it)
- [ ] Modal open → Ctrl+V correctly pastes into TextField (not sent to terminal)

### Mouse Input Isolation
- [ ] Modal open → clicking Sidebar does NOT highlight a different project
- [ ] Modal open → clicking preview card does NOT switch active terminal
- [ ] Modal open → clicking Scrim (dark area outside modal) does NOT trigger Sidebar actions (if non-destructive modal, Scrim click closes it; if destructive, Scrim click is no-op)
- [ ] Modal open → clicking area behind modal does NOT activate anything in background

### Cursor Blink
- [ ] Modal open with active terminal in background → terminal cursor blink is off (frozen in one state)
- [ ] Modal closes → terminal cursor blink resumes

---

## QA-6: Foundation Quality

### Session Pump Continuation
- [ ] Create a project with one terminal
- [ ] Modal open (e.g., New Project) → type `echo "test"` in the background terminal → no PTY output appears yet
- [ ] Modal closes → PTY output is flushed and appears in terminal (pump was queued, released on modal close)
- [ ] No PTY loss during modal lifecycle

### Workspace Persistence
- [ ] Create project "proj1" with one terminal → close app via Exit modal Confirm
- [ ] Re-open app → "proj1" exists in workspace
- [ ] Rename project to "proj1-renamed" → close app via Exit modal Confirm
- [ ] Re-open app → project is named "proj1-renamed"
- [ ] Delete project → close app via Exit modal Confirm
- [ ] Re-open app → deleted project is gone

### DPI Change During Modal
- [ ] Open New Project modal on a 100% DPI display
- [ ] Switch display to 150% DPI (or use Windows DPI settings to simulate)
- [ ] Modal repositions and rescales correctly (centered, readable)
- [ ] TextField and buttons remain interactive

### Panic Safety
- [ ] Deliberately trigger a panic in the app (e.g., via a debug shortcut, if available, or by reaching an unreachable!() path during testing)
- [ ] Panic hook catches it and shows MessageBoxW with error details
- [ ] App exits cleanly (exit code 1, no black window left behind)

### Focus and Input State
- [ ] Open Rename modal, type text, press Escape → modal closes, focus returns to Sidebar or MainTerminal as before
- [ ] Open Delete modal, press Tab repeatedly → focus cycles through Cancel button → Delete button → back to Cancel (no escape to background)
- [ ] Open New Project, press Tab from TextField → focus moves to Create button, press Tab again → focus moves to Cancel, press Tab again → focus cycles back to TextField

### Animation Responsiveness
- [ ] Open modal → animation is smooth, no stuttering or frame drops
- [ ] Close modal → animation is smooth
- [ ] While modal is animating, press Escape → modal closes immediately (animation may interrupt, but modal is gone)

### General Stability
- [ ] Open and close modals repeatedly (5+ cycles) → no crashes, no memory leaks apparent
- [ ] Create/rename/delete projects in sequence → AppState remains consistent, no orphaned data
- [ ] Switch between projects while modals are open and closed → Sidebar state is correct, active project is correct

---

## Summary

**Total checkboxes:** ~110 across 6 categories

- **QA-1 (Modal basics):** 35 checkboxes
- **QA-2 (TextField/IME):** 25 checkboxes
- **QA-3 (Project CRUD):** 15 checkboxes
- **QA-4 (Delete confirmations):** 8 checkboxes
- **QA-5 (Input exclusion):** 8 checkboxes
- **QA-6 (Foundation):** 14 checkboxes

**Pass criteria:** All checkboxes must be ticked. Any `blocked:` entry requires a fix and re-test before proceeding to release.
