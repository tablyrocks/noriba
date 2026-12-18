# ADR 0020: Notices outside the window are OS-native notifications (decided by one OS-independent planner); in-app toasts are removed and notices inside the window go in the header

**Status:** Accepted (partly narrowed by [ADR 0044](0044-windows-msix-distribution.md); see "Later changes")
**Date:** 2026-10-09 (toasts removed on 2026-11-12)
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code, Antigravity (#213)
**Supersedes:** The non-goal in the v0.4.2 design spec [`2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`](../superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md) §1.2, "do not send OS-native toasts to the Windows notification area (Action Center) (only a Direct2D overlay inside the noriba window)", and the in-app toasts built in §3.1 / §3.3 of the same spec. It also reverses the toasts later put on the same mechanism: the v0.4.6 completion toast ([`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) §1.3), the v0.4.8 previous-crash toast ([`2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md`](../superpowers/specs/2026-09-24-noriba-v0.4.8-crash-diagnostics-design.md) §1.1 item 6), and the v0.5.19 link-refused toast ([`2026-10-23-noriba-issue3-clickable-links-design.md`](../superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md) §5.2 / §6.1)

## Context

Up to v0.5.1, noriba's only ways to get attention were in-app toasts inside the window (abnormal shell exit, completion of a long command) and taskbar flashing / Dock bouncing. The body of notifications that agents send with OSC 9 / 777 / 99 was parsed but shown nowhere (discussion memo [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../superpowers/specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §1).

In v0.5.2, Yoichiro had three problems: he could not notice a wait for input, he wanted to read the agent's message body, and he wanted a click on the notification to move to that terminal (discussion memo §2 Q1, design spec [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](../superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md) §0, D1).

After v0.5.2, in-app toasts remained for 4 uses. The #213 design spec listed 3 problems: the cards stacked at the bottom right hide terminal output and the scroll bar. The completion toast cannot be seen when noriba is behind other windows, so it fails as a notice. `toast.rs` alone is about 850 lines, and an independent overlay pass and dispatch must be maintained ([`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) §1).

## Decision

**Everything that notifies outside the window goes through OS-native notifications only. One OS-independent planner decides what to show and when. Notices inside the window go in the header, and no floating toasts are made** (v0.5.2 design spec D4 / D10, #213 design spec §2 / §3).

- **Method (D4)**: on Windows, WinRT `ToastNotificationManager` with the HKCU AUMID `rocks.tably.noriba`; on macOS, `UNUserNotificationCenter`.
- **Decision logic (D10, §3)**: only `os_notify::OsNotifyPlanner` decides to show, replace or remove terminal notices. The OS layer only relays "show, remove, clicked". Since #357 two project-scoped passcode notices (keys `pm:` / `pp:`, click = bring the window forward) are posted by the UI thread outside the planner; see invariants.md.
- **Windows (§4.1)**: the AUMID is written at every launch, because without the registration notifications are dropped without an error, and whether it is registered cannot be detected (spike). The process is not given an AUMID, and COM is not initialized for notifications.
- **macOS (§5.1)**: `UNUserNotificationCenter` is touched only when there is a bundle ID, because it aborts outside a bundle (spike). Under `cargo run`, only the Dock bounce happens.
- **Remove only this instance's notifications (D7, §4.2 / §5.3)**: Windows removes only the `noriba-<instance key>` group, and macOS removes only its own identifiers, so that notifications from another noriba with the same AUMID / bundle ID are not removed.
- **Settings (D3)**: an on / off switch for OS notifications (on by default) and "hide the body". Taskbar flashing / Dock bouncing stay.
- **Removing toasts (#213 §2 / §5)**: completion of a long command and detection of a previous crash move to OS notifications. A dead shell is shown as `[ Reconnect ]` / `[ Close ]` in the header, and the link-refused notice as a label in the header for 4 seconds. The whole toast mechanism, such as `WidgetNode::ToastOverlay`, is removed.

## Alternatives considered

- **A general-purpose crate (`notify-rust` and so on, option B)**: rejected. On macOS it uses the deprecated `NSUserNotification` and shows the sender as Terminal.app, so a click cannot return to noriba (it cannot satisfy item 3 of Q1). On Windows too, by default it posts under PowerShell's AUMID. Injecting test doubles is also hard (discussion memo §4).
- **A tray icon balloon on Windows (`Shell_NotifyIcon`, option C)**: rejected. A noriba icon is always in the system tray. It looks old and does not stay cleanly in the notification list (discussion memo §4).
- **Give the process an AUMID**: option A in the discussion memo included `SetCurrentProcessExplicitAppUserModelID`, but the design spec removed it, because it changes the ID for taskbar pinning and grouping. The spike also showed it is not needed (design spec §0, §4.1).
- **Use `removeAllDeliveredNotifications` on macOS**: rejected. It also removes notifications from another noriba with the same bundle ID (design spec §5.3).
- **Keep toasts and send the same thing to OS notifications too (#213 Approach 1)**: rejected. The code does not shrink, the processing is doubled, and output stays hidden. Two notification paths would have to be maintained (#213 §3).
- **Build a new one-line snackbar at the bottom edge of the screen (#213 Approach 3)**: rejected. The overlay layer stays, and it cannot be seen when the window is hidden (#213 §3).

## Consequences

- **Good**: waits and completions are noticed even when noriba is in the background, and even for a terminal in the background. A click returns to that terminal. Floating cards no longer hide output, and the toast drawing layer and its maintenance are gone.
- **The scope grew**: v0.5.2 covered only waiting for input, and completion of long commands was out of scope (D1). In #213 (v0.5.38), the planner also came to handle completion and the previous crash. The OS keeps one notification per terminal, so a completion replaces the wait notification, and the wait is not shown again unless a new body arrives (#213 §5.1, whole-branch review M3). Waits for input on remote terminals are also notified locally by the same planner ([ADR 0003](0003-gui-shows-remote-terminals.md)).
- **The premises are tied to the OS**: on Windows, the registry is written at every launch. On macOS, it works only as a `.app`, and once permission is denied it cannot be asked again under the same bundle ID (design spec §0, §12).
- **The #144 tray / menu bar display is not a notification path**: it is a persistent status display and adds no new notifications (#144 design spec D1). The reason for rejecting option C, "an icon is always in the tray", no longer applies, because #144 put an icon in the tray. Even so, balloons are not used.
- The current invariants are in `.agents/rules/invariants.md` §11 Notifications and OS Notifications.

## References

- Discussion memo [`2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../superpowers/specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) (§1, §2, §4, §8)
- Design spec [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](../superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md) (§0, §1 D1 / D3 / D4 / D7 / D10, §3, §4, §5)
- Spikes [`2026-10-09-os-notifications-windows-spike.md`](../superpowers/spikes/2026-10-09-os-notifications-windows-spike.md), [`2026-10-09-os-notifications-macos-spike.md`](../superpowers/spikes/2026-10-09-os-notifications-macos-spike.md)
- #213 design spec [`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) (§1, §2, §3, §5)
- #144 design spec [`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) (D1)
- v0.4.2 design spec [`2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md`](../superpowers/specs/2026-09-19-noriba-v0.4.2-session-crash-recovery-design.md) (§1.2, §3.1, §3.3)
- [ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md) (OS-independent core + thin OS layer), [ADR 0014](0014-local-in-process-crash-diagnostics.md) (how the previous crash is reported), [ADR 0019](0019-links-deny-by-default.md) (the notice when a link is refused)

## Later changes (added 2026-12-18, Issue #399)

[ADR 0044](0044-windows-msix-distribution.md) narrows D4 / §4.1 for a packaged (MSIX) Windows process: toasts are posted under the package AUMID `<PackageFamilyName>!noriba` and the HKCU AUMID `rocks.tably.noriba` is not written (`platform::toast_identity`). An unpackaged process is unchanged.
