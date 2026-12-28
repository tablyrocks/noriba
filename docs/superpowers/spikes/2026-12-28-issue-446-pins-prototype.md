# Spike: pins that survive closed tabs and restarts

- **Date**: 2026-12-28
- **Related Issue**: #446
- **Status**: In progress (prototype built, not yet used in real work)

## 1. Hypothesis & Objective

Things the person must do or decide scroll away in the chats of several agents. The prototype tests two questions in real work:

1. Is selecting text and pinning it light enough that the person keeps doing it?
2. Does one list of pins for all projects reduce what is missed?

If the answer to either is no, the feature should not go to a design spec in this form.

## 2. Experiment & Methodology

The code is throwaway: it is not to be merged. It is built into noriba because the selection, the terminals and the sidebar are only reachable there.

| Part | In the prototype |
|---|---|
| Pin | Edit > Pin Selection, `Cmd+S` (macOS) / `Ctrl+Shift+S` (Windows) |
| List | The lower part of the sidebar: `PINS` and the count, newest first, all projects |
| Row click | Goes to the terminal tab. When the tab is gone, shows the copy. Shift+click always shows the copy |
| Check button | Marks the pin done. It leaves the list and stays in the file |
| Heading button | Folds the list to its heading and count |
| Agent | `noriba-cli pin add <TEXT>`; no command lists, finishes or deletes a pin |
| Storage | `pins.json` beside `workspace.toml`, plain text, mode 0600 on macOS |

How to try it beside an installed noriba:

```sh
NORIBA_DEV_PROFILE=<absolute dir> cargo run -p noriba-gui
```

Text in an app that takes the mouse (such as Claude Code) is selected with Shift+drag.

## 3. Left out of the prototype

- The optional note on a pin and deleting a pin (Issue items 1 and 2).
- A view of finished pins, and undo for the check button.
- With the sidebar collapsed, neither the list nor the count is shown.
- The list slot is shared with `noriba-cli list set` (#298): unfolded pins hide that list. Folded, the list comes back, its heading carries the pin count, and the pins can be unfolded only after that list is closed.
- The file is written on the UI thread.
- `skills/`, `docs/security/threat-model.md` and `.agents/rules/invariants.md` are not updated.

## 4. Points for the design spec

- Pinned text can contain secrets and is stored in plain text. Retention of finished pins is not decided: the prototype keeps them forever.
- A pin added by an agent is data from another program. It is cleaned of control and hidden characters and is never typed into a terminal.
- `noriba-cli pin add` is a new request on the IPC endpoint, so the threat model needs an entry.

## 5. Findings

To be filled in after use in real work.
