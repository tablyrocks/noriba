# Remote terminal view: always show the latest screen, and clear a wait once it is seen (#154, #155)

- Date: 2026-10-30
- Release: v0.5.31 (both Issues ship together)
- Branch: `feat/remote-fresh-and-seen`
- Issues: #154 (latest screen), #155 (clear a wait once seen)
- Prior work: spike `docs/superpowers/spikes/2026-10-30-remote-preview-stale.md` (branch `spike/remote-preview-stale`, commit 363872f3), the remote-input spec (v0.5.17, ADR 0004), wait kinds on the wire (v0.5.25)

## 1. Intent

When 洋一郎さん looks at another machine's terminal in noriba, two things should hold:

1. **What is shown is the latest state.** Today a remote preview or main view can keep showing an old screen for a long time.
2. **Looking at a terminal counts as having seen it, as it does locally.** Today a remote Done (green ring) stays after the remote terminal is activated. The only way to clear it was to send an Enter through the "⌨ Type" panel. That adds a blank line to the prompt, and to Claude Code it can be an unintended confirmation.

Here is how 洋一郎さん described it. On Windows, a Mac terminal was in the preview carousel while he worked in a Windows terminal. The Mac preview turned Done (green), so he activated the Mac terminal, and the Done stayed. He cleared it by sending Enter from the Type panel.

He said these two fixes together would improve the experience a lot.

## 2. Goals, non-goals, anti-goals

**Goals**

- G1 (#154): a viewer gets the publisher's current screen and terminal list promptly when it starts (or restarts) wanting a terminal, also when the publishing window is unfocused or minimized and the terminal is idle.
- G2 (#154): on Windows, a minimized publisher still sends the screen that the 100 ms throttle held back.
- G3 (#155): activating a remote terminal with the viewer window focused acknowledges its wait on the publisher, with exactly the local rules. The publisher's own sidebar, tray and every viewer then show the cleared state.
- G4 (#155): the viewer's own ring clears at once, without waiting for the round trip.

**Non-goals**

- Performance work from #149 (separate publish deadline, Phase-A-only frames, measurement). #149 stays open.
- The spike's other candidate causes C (an old replay overtaking a newer screen) and D (a screen dropped on a full queue). They are follow-up Issues, see §7.
- Any change to how local waits are acknowledged.

**Anti-goals** (a failure even if it technically works)

- Clearing a Permission / Question / Auth wait by looking. Locally these stay until the user types (`AttentionTracker::acknowledge`). A viewer must never be able to make an agent's approval prompt look handled.
- Clearing a wait that started while the viewer was already looking at that terminal. 洋一郎さん chose "the same as local": it stays green.
- Breaking a connection to an older noriba (≤ 0.5.30) by sending it a frame it cannot decode.
- Sending anything to the remote PTY. Acknowledging is not input.

## 3. #154 design: the latest screen

### 3.1 Wake the publisher's UI thread (spike fix A)

`messaging/mirror_publish.rs` `read_loop` calls `(publishers.wake)()` in two places:

- once right after `register` (a new subscriber or a reconnect). The terminal list replayed by `register` is the one last published while anyone watched, so a frame publishes the current one;
- after a `Wants` that adds at least one terminal, once that `Wants` is stored. The `latest` replay is kept, so the first paint is fast. The UI thread's next Phase A (`sync_mirror_publish`) then sees that the generation moved and publishes the current screen.

Cost: one Phase-A-only frame per `Wants` change. #148 defers its Phase B. There are at most `MAX_MIRROR_PEERS` (8) subscribers.

"Promptly" needs no special wake. `sync_mirror_publish` runs in Phase A (`render.rs:406`), before the hidden gate and before the #148 ambient deferral (`render.rs:489`). A wake-only frame therefore publishes at once, even when its drawing waits for the tick.

The spike branch has this patch and the test `spike_a_new_want_wakes_the_ui_thread`, which counts wakes. Redo both test-first on the feature branch. Do not cherry-pick the spike.

### 3.2 A due deadline on a hidden window runs Phase A (spike fix B)

On a hidden window, `InputRouter::on_deadline` (`app/frame_deadlines.rs`) only calls `window().invalidate()`, and a minimized Windows window gets no `WM_PAINT`. #144 worked around this for `StatusItemAge` only (`wake_hidden_for_status_item_age`).

Extend the workaround to `DeadlineKind::Mirror`, the publish throttle's held-back screen. When the window is hidden and the `Mirror` deadline is due, run Phase A through the wake path (`request_frame_after_render`, as the tray age does), and keep a still-pending deadline asked for. While hidden, Phase B is skipped anyway (render Gate 1), so this costs no drawing.

The deadline kinds that exist only for drawing are left as they are: `EchoFallback`, `PreviewRefresh`, `SidebarMotion`, `SidebarAge`, `AmbientOutput` and `PageRequest`. A hidden window does not need them, and waking for them while minimized would bring back the background frames that #148 removed. `PageRequest` is the viewer's page-request deadline; extend the workaround to it only if its work turns out to happen in Phase A.

- Builder's call: the shape. Either extend `wake_hidden_for_status_item_age` into a general "hidden and due" branch, or add one next to it. Either is fine if `StatusItemAge` behaves exactly as before.
- Watch for the note in `status_item.rs`: "while the window is hidden a past deadline of another kind stays armed (only Phase B clears it)". A past deadline of another kind must not turn into a wake loop while hidden. Clear or re-arm a deadline once its Phase-A-only frame ran, so a due deadline wakes the hidden window at most once.
- macOS: the review found that `invalidate` → `render_now` does not depend on visibility. Keep the same code path on both OSes unless that proves wrong.

## 4. #155 design: looking clears the wait

### 4.1 When the viewer acknowledges

Viewer side: `App::acknowledge_newly_seen_wait` (`app/attention.rs`) already finds the terminal that has newly been looked at: it became active with the window focused, or the window came back with it active. Today it calls `acknowledge_wait(tid)`, which does nothing for a remote tid (no `Session`). For a remote tid, it instead calls a new `acknowledge_remote_wait(tid)`.

`acknowledge_remote_wait` acts only when the `RemoteTerminal` has a current wait (`wait_epoch: Some(e)`). The publisher has the final say on what looking clears: it holds the tracker, and `AttentionTracker::acknowledge` keeps Permission / Question / Auth, and also keeps a legacy wait (title / notification / bell, sent with `wait_kind: None`) on a terminal that has run an OSC 7501 agent (`osc7501_active`). The viewer cannot see `osc7501_active`. So:

1. **Send.** If the peer supports it (§4.2), send `Seen { terminal, epoch: e }` for any wait kind. The publisher decides.
2. **Clear locally at once (G4)**, only when the kind is explicitly `Done` or `Error`, which looking always clears. For `None` (legacy, or a publisher older than 0.5.25), the viewer waits for the publisher's next list, which takes about one LAN round trip. On a publisher too old for `Seen`, such a wait stays, as today.
3. **The ring comes back if the wait goes on.** In `apply_terminals`, if a list for the same epoch still carries the wait with a kind that looking does not clear, and the viewer has no `state.attention` entry for that tid (it cleared it locally), put the attention back with the existing `since`. This happens when Done turns into Permission under the same epoch (`ProgramState::Blocked` keeps `since`), or when the `Seen` was lost. This keeps the anti-goal: a viewer never hides an approval prompt.

"A wait that starts while viewed stays" follows from using the newly-seen transition. Nothing is sent while the terminal simply stays active.

"A wait that starts while viewed stays" follows from using the newly-seen transition. Nothing is sent while the terminal simply stays active.

### 4.2 Wire

- New last variant of `MirrorFrame`: `Seen { terminal: TerminalUuid, epoch: u64 }`, viewer → publisher. `MIRROR_VERSION` stays 1 and `Hello` is unchanged, as with `Input` / `TerminalsV2`.
- New gate `SEEN_MIN_VERSION = (0, 5, 31)` with `supports_seen(app_version)`, the same rules as `supports_input`. The viewer sends `Seen` only to a peer whose `Hello.app_version` passes it. An older publisher would fail to decode the frame and drop the connection.
- There is no reply frame: acknowledging has no outcome the viewer needs. The result shows up as the next `Terminals` / `TerminalsV2` without the wait.
- Builder's call: the transport on the viewer side. The `Outbox` (`mirror_outbox.rs`) carries `Input` today, and `Seen` can share its queue as a second item kind or travel on its own small slot. It is dropped with the connection like inputs and never replayed.

### 4.3 What the publisher does

The reader thread (`messaging/mirror_publish.rs` `read_loop`) does the cheap checks itself, like `Input`:

- the terminal must be in this subscriber's `Wants`, otherwise the frame is ignored;
- a rate limit, either a shared `InputRateLimit` or its own small one (builder's call);

Then it queues the frame for the UI thread and wakes it. In Phase A (next to `sync_remote_input`) the publisher applies a queued `Seen` only when all of these hold:

- the terminal is joined to this host, shares its screen, and is alive (same checks as `apply_remote_input`);
- its current wait epoch `mirror_wait_epochs[tid]` equals the frame's `epoch`. A `Seen` for an older wait never clears a newer one that started in between;

and then calls the existing `acknowledge_wait(tid)`. That function already applies the local rule: Done / Error / legacy cleared, interactive kinds kept, so the publisher stays the authority even if a viewer misjudges the kind. The next `sync_mirror_publish` publishes the list without the wait to every viewer. A `Seen` that does not apply is dropped silently. Log the host, short terminal id and whether it applied, never more.

`noriba-cli` / IPC never sends `Seen`. Only the GUI's activation path does, in the spirit of ADR 0004, although `Seen` cannot approve anything.

## 5. Constraints

- Directives: both OSes compile (`cargo check-win`, `cargo check-mac`). The ~1,000-line file guideline matters because `messaging/mirror_publish.rs` (875), `messaging/mirror_watch.rs` (990) and `messaging/host.rs` (998) are near it. Put new code in new files where a file would pass ~1,000 lines.
- Invariants to update in `.agents/rules/invariants.md` §13:
  - Remote Terminal View: the `Seen` frame, its gate, the epoch match, and "looking never clears interactive kinds";
  - the wake on register / `Wants`;
  - the hidden-deadline rule.
- QA manifest rows (`docs/qa/*.toml`) for: the wake on `Wants`, the hidden due deadline, `Seen` applied or ignored (wrong epoch, interactive kind, not wanted, old peer gate), and the viewer's immediate clear.
- Tests never touch user data, and mirror tests use the existing `TestMirrorClient` / `new_test_app` fixtures.

## 6. Verification

- Unit / integration tests for every rule in §3–4, written first. The spike's `spike_a_terminal_wanted_again_waits_for_a_ui_frame` only describes the gap, because a test app has no event loop. Keep it out of the product branch, or rewrite it as a test of the wake.
- Gate 1 on both OSes. Gate 2 whole-branch review.
- A manual check (optional, dogfooding): Windows viewing Mac. On the Mac, an agent finishes (Done); on Windows, activating the Mac terminal clears the ring on both machines. Also: with the Mac noriba minimized, switch projects back and forth on Windows and confirm the preview is current.

## 7. Follow-ups (to file as Issues when this ships)

- Spike C: an old `latest` replay can overtake a newer screen, because `coalesce_screens` keeps the last one queued and `apply_screen_update` does not compare generations.
- Spike D: a screen dropped when the subscriber queue is full, with `mirror_last_screen` already recording it as sent.

## 8. Calls made without asking

- #149 stays out of scope. B uses the minimal tray-age-style workaround, for `Mirror` only.
- The viewer clears its own ring at once only for Done / Error. A legacy wait waits for the publisher's verdict, and an interactive kind under the same epoch brings the ring back.
- Against a publisher older than 0.5.31, a Done / Error ring is still cleared locally. The two machines then disagree until that wait ends, which beats keeping the Enter workaround.
- No reply frame for `Seen`.
- The epoch match on the publisher, so a late `Seen` cannot clear a newer wait.
