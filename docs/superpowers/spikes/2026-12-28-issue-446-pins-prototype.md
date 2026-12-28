# Spike: pins that survive closed tabs and restarts

- **Date**: 2026-12-28
- **Related Issue**: #446
- **Status**: In progress (prototype built, not yet used in real work)

## 1. Hypothesis & Objective

Things the person must do or decide scroll away in the chats of several agents. The prototype tests two questions in real work:

1. Is selecting text and pinning it light enough that the person keeps doing it?
2. Does one list of pins for all projects reduce what is missed?

Trial: one week of real work. The feature goes on to a design spec only when both hold:

- the person pins at least one thing a day themselves;
- of the things noticed too late or almost missed, those a pin did save outnumber those a pin would have saved but nobody made.

Note each such case here when it happens (section 5).

## 2. Experiment & Methodology

The code is throwaway: it is not to be merged. It is built into noriba because the selection, the terminals and the sidebar are only reachable there.

| Part | In the prototype |
|---|---|
| Pin | Edit > Pin Selection, `Cmd+S` (macOS) / `Ctrl+Shift+S` (Windows) |
| List | The lower part of the sidebar: `PINS` and the count, newest first, all projects |
| Row click | Goes to the terminal tab. When the tab is gone, shows the copy. Shift+click always shows the copy. Terminal IDs are saved, so this also works after a restart |
| Check button | Marks the pin done. It leaves the list and stays in the file |
| Rail button | A pin with the count of open pins, shown whenever there is one, also with the sidebar collapsed. Shows or folds the list |
| Long copy | Opens whole in the viewer of the active terminal, through `pin-view.txt` beside `pins.json`. A short one is shown in a dialog |
| Limits | 4,000 characters a pin, 200 open pins. A longer text is cut, and the person or the CLI caller is told |
| Agent | `noriba-cli pin add <TEXT>`; no command lists, finishes or deletes a pin |
| Storage | `pins.json` beside `workspace.toml`, plain text, mode 0600 on macOS. One file for the whole app, so deleting a project deletes no pin. When the file cannot be read, adding a pin fails and the file is left alone |

How to try it beside an installed noriba:

```sh
NORIBA_DEV_PROFILE=<absolute dir> cargo run -p noriba-gui
```

Text in an app that takes the mouse (such as Claude Code) is selected with Shift+drag.

## 3. Left out of the prototype

- The optional note on a pin and deleting a pin (Issue items 1 and 2).
- A view of finished pins, and undo for the check button.
- The list slot is shared with `noriba-cli list set` (#298): unfolded pins hide that list until they are folded.
- Showing a long copy replaces the file open in that terminal's viewer.
- In an app that takes the mouse (Claude Code in full screen, vim) the app gets the drag and noriba has no selection. Pin Selection then takes the screen text between press and release, whole rows in between. Text the app scrolled past during the drag, and a double-click selection, are not covered; Shift+drag works for text on the screen. With nothing to pin, a dialog says so.
- The file is written on the UI thread.
- `skills/`, `docs/security/threat-model.md` and `.agents/rules/invariants.md` are not updated.

## 4. Points for the design spec

- Pinned text can contain secrets and is stored in plain text. Retention of finished pins is not decided: the prototype keeps them forever.
- A pin added by an agent is data from another program. It is cleaned of control and hidden characters and is never typed into a terminal.
- `noriba-cli pin add` is a new request on the IPC endpoint, so the threat model needs an entry.
- Two noriba processes writing `pins.json` at the same time can lose a pin. The single-instance lock makes this rare.
- An older noriba answers `pin add` with a generic error; the CLI should say that noriba needs an update.

## 5. Findings

- 2026-12-29: Cmd+S did nothing, without a word, on text selected in Claude Code in full screen. The app had taken the drag, so noriba had no selection. Fixed as described in section 3.

More to be filled in during the trial.
