# Unified terminal status marks (#158) — design

Date: 2026-10-30 · Issue: #158 · Branch: `feat/unified-status-marks`

## 1. Why

The marks noriba puts next to a terminal do not read as one design. 洋一郎さん's own observations
(2026-10-30, after looking at a reproduction of every surface):

- The rail's colored dots are **very easy to read**. Its animations (breathe, ripple) are barely
  visible, so they mean nothing.
- The ripple on Done does not fit the ✅ icon, and ✅ is a **green square** unlike every other mark.
- A mix of terminals in different states shows icons that do not look like one family.
- The sidebar row's left bar repeats what the row's background tint already says.
- The preview card's colored border for a wait makes it **hard to tell which card is active**.
- The main terminal header's color coding is good, but its emoji do not match.
- The Windows tray and the macOS menu bar dot raise the question "why is this not the same as
  the rail?"
- The ⚡ msg join emoji clashes with the status marks and with the theme backgrounds.
- Emoji are not needed; status can be told by color.

The recon behind this spec (all surfaces, file:line) found the root cause: each surface grew its own
rule. Status is drawn as OS color emoji (Segoe UI Emoji / Apple Color Emoji) that no theme can
recolor; "waiting" is drawn four different ways (row bar + tint, card border, rail count disc, rail
dot); motion differs per surface (spin, breathe, ripple, none); the tray counts Done / Error as
"needs you" in red-orange (Windows, hard-coded) or Sky-Light amber (macOS, whatever the theme)
while the rail shows them as green / red dots.

The approved direction (mockup `status-visuals-v2`, 洋一郎さん: "かなり良いですね！LGTM"):
**one status mark — the rail's colored dot — on every surface, monochrome icons for everything
that is not a status, and a bounce as the only motion.**

## 2. Goals, non-goals, anti-goals

Goals

1. One status vocabulary on the sidebar row, the rail, the preview card, the main terminal header,
   the tray / menu bar and its popup, and the completion toast.
2. Every non-status mark is a monochrome glyph in the surface's foreground color.
3. Waits that want the user bounce, visibly; nothing else moves.
4. The tray / menu bar shows the same color and the same priority as the rail.

Non-goals

- Changing which states exist, how they are detected (OSC 7501, OSC 9, bell, exit codes), or when
  a wait clears.
- OS notification text (toasts from the OS notification center keep their text).

Anti-goals (a failure even if it works)

- Any surface still showing a color emoji for a status or a badge.
- A motion the user cannot see at a glance (the reason the breathe and the ripple failed).
- A colored decoration that competes with the active-terminal / active-card highlight.
- The tray / menu bar telling a different story (color, count, priority) than the rail.
- Noticeably more idle CPU than v0.5.31 while marks bounce (#148 halved it; do not give that back).

## 3. The vocabulary

### 3.1 Status = an 8 px dot

| State (source) | Dot color | Bounces when appealing |
|---|---|---|
| Wait: Permission / Question / Auth | `attention` (theme) | yes |
| Wait: Done | `status_success` | yes |
| Wait: Error | `status_failed` | yes |
| Failed (unread non-zero exit, no wait) | `status_failed` | no |
| Running (agent) | `status_running` | no (static) |
| Process (plain running process) | `on_surface_variant` on sidebar surfaces; `terminal_fg` at α 0.55 on the always-dark card / main headers (author's call: `on_surface_variant` is dark ink in Light themes and would vanish there) | no (static) |
| None of the above | no dot | — |

- "Appealing" keeps today's rule: `row_appeals` = waiting and not (active terminal and window
  focused) (`noriba-gui/src/app/badges.rs`). A rail tile appeals when any of its waits does.
- Permission, Question and Auth share one dot; which one it is is read in the header text (§4.4)
  and the popup detail. (Decided in the mockup review.)
- The rail priority stays Waiting(n) > Error > Done > Running > Process, and its amber count disc
  stays (14 px, `attention`, digits in `on_primary`).

### 3.1a Status colors are per theme

**Decision (洋一郎さん, 2026-10-30): the status colors change per theme**, like `attention` already
does. Today `status_running` #3B82F6, `status_success` #22C55E and `status_failed` #EF4444 are the
same in all 24 themes (`tokens/themes/mod.rs`) and are contrast-tested only against
`terminal_header`; #22C55E on Sky Light's `surface` #DCF0FF is about 2 : 1, below the 3 : 1 that a
small UI mark needs, so a green dot fades on Light themes.

- `ThemeCore` gains `status_running`, `status_success` and `status_failed`, set per theme in every
  `tokens/themes/<concept>.rs` (Light and Dark), chosen to fit the concept (e.g. phosphor hues for
  the CRT themes, the 8-bit primaries for EightBit) while staying recognisable as blue / green / red.
  `Palette` keeps its field names, so callers do not change.
- The contrast test in `tokens/themes/mod.rs` requires ≥ 3 : 1 for each status color and for
  `attention` against every surface a dot sits on: `surface`, the row's hover and active
  backgrounds (`surface_subtle`, `surface_secondary_subtle`), its own wait tint (`attention_soft`, or the color at α 0.15 over `surface`), and
  `terminal_header` (cards and the main header are always dark). On Light themes this leaves a
  mid-tone band (roughly relative luminance 0.15–0.25 on Sky Light); if a theme cannot meet both
  sides with one value, the builder may add a `_on_dark` variant used only on the dark headers and
  says so in the plan.
- The tray / menu bar keeps two variants only (Light / Dark by the OS appearance, §4.5), using the
  Sky palette's values for all four colors, not only `attention`.
- `docs/guide/en/themes.md` and `docs/guide/ja/themes.md` list the new tokens: the per-theme
  swatch SVGs (`docs/guide/{en,ja}/themes/gui-<concept>-<mode>.svg`, 24 × 2) gain swatches for
  `status_running`, `status_success` and `status_failed`, and their UI previews show the new dots
  instead of emoji. The SVGs were generated for #110 (spec
  `2026-10-24-noriba-issue110-themes-guide-and-retro-palettes-design.md` §6.6); regenerate them the
  same way (the generator is not in the tree, so the builder rebuilds it or edits the SVGs
  consistently) and keep the en / ja sets identical. `gui-active-comparison.svg` is updated if its
  rows show status marks.

### 3.2 Everything else = a monochrome glyph

Drawn in the surface's foreground color: `on_surface` on sidebar surfaces (white in Dark themes,
the theme's dark ink in Light themes — a pure white would vanish on a Light surface), `terminal_fg`
on the always-dark preview card header and main terminal header. 16 px slot as today.

| Mark | Today | New glyph | Font |
|---|---|---|---|
| msg auto-enter | ⚡ | bolt | Material Symbols Rounded |
| msg paste-only | ⏸️ | pause | Material Symbols Rounded |
| Dead (exited) | 👻 | power settings (power off) | Material Symbols Rounded |
| Bell | 🔊 | notifications (bell, `IconName::Bell` exists) | Material Symbols Rounded |
| Viewer opened | 📄 | description (document) | Material Symbols Rounded |
| Remote stale | 🔌 | link off (or wifi off) | Material Symbols Rounded |
| Remote macOS | Apple logo | unchanged (already this style) | Noriba Brand Glyphs |
| Remote Windows | Windows logo in #0078D4 | Windows logo, **monochrome** | Noriba Brand Glyphs |
| Remote Linux | 🐧 | Linux logo (Font Awesome Brands U+F17C) | Noriba Brand Glyphs (re-subset) |
| Remote other | 🖥️ | computer / desktop | Material Symbols Rounded |

- Material Symbols Rounded is already bundled (`assets/MaterialSymbolsRounded-VariableFont.ttf`,
  `primitives/icon.rs`), so no new font. New `IconName` variants carry their codepoints as today.
- The Linux logo needs the brand subset regenerated with U+F17C added (same `pyftsubset` recipe,
  same renaming, `NOTICES.md` updated, the trademark sentence extended to "the Linux Tux logo").
- The mockup used Font Awesome Solid for the non-brand glyphs; Material Symbols is the builder's
  substitute because it is the app's existing icon language. Exact symbol choice per row is left to
  the builder as long as it reads as the meaning in the table.

### 3.3 Motion = one bounce

- Only appealing waits bounce (row dot, card dot, rail Error / Done dot, rail count disc).
- Running is static. The spinner (`draw_spin_badge`), `breathe`, every `ripple*` function,
  `RIPPLE_*`, `BREATHE_*`, `SPIN_*` and their callers are removed.
- The shape of one bounce (from the approved mockup): squash (scaleX 1.15 / scaleY 0.85) → hop up
  7 px with a slight stretch → land with a squash → a small 2 px rebound → rest. The hop is about
  0.65 s; the mockup cycle was 1.4 s, the built cycle is about 2.4 s (§6); the rest is still. The rail's corner dot and count disc may use a smaller
  hop if 7 px leaves the 48 px rail column (builder's call, keep it clearly visible).
- The motion setting (`settings.sidebar.motion`) keeps switching it off; off means a static dot.
- The tray and the menu bar never move.
- Frame cost and cycle length: §6 (option A).

## 4. Per surface

### 4.1 Sidebar terminal row (`widgets/terminal_list_item.rs`)

- Remove the 3 px left bar. Keep the row tint, but from one token family: `attention_soft` for the
  amber waits as today, and `status_success` / `status_failed` at α 0.15 for Done / Error (as today).
  The active row keeps hiding the tint.
- The status dot sits in a fixed slot **left of the name** (the name moves right by the slot width).
  The mockup used a 10 px slot with a 10 px gap; the builder may adjust to the 4 px grid.
- The right-hand stack keeps its order but holds only monochrome glyphs (remote OS, stale, msg,
  dead, bell, viewer). The wait badge, ⏳, ⚙️ and 🔺 leave the stack (they are now the dot).
- Failed (unread exit ≠ 0) shows a red dot without a tint (the rail already counts it as Error).

### 4.2 Project rail (`widgets/project_rail.rs`)

- Shapes and colors unchanged. Waiting count disc, Error dot and Done dot bounce when the tile
  appeals; Running and Process dots are static.
- Fix the stale "teal" doc comments (the running dot is `status_running`, blue).

### 4.3 Preview card (`widgets/preview_card.rs`)

- Remove the wait border (`resolve_border` returns only the active border). The active card keeps
  its 2 px `secondary` border and gradient bar, now the only colored frame.
- The status dot sits left of the card name in the header; the glyphs stay right, before the close
  button.
- Cards bounce like rows (they had no motion before). The gui adapter (`draw/preview.rs`) passes the
  phase the same way the sidebar adapter does.
- Fix the fallback color issue: glyphs on the dark header use `terminal_fg`, not `on_surface`.

### 4.4 Main terminal header (`widgets/main_terminal_container.rs`, `state/session_status.rs`,
`messaging/header.rs`)

- The status label keeps its text and its tone color; its leading emoji becomes a static dot of the
  same color: "● Action Required — 12s", "● Question — 40s", "● Sign-in required", "● Turn complete
  — 2m", "● Error — 5s", "● Running — 8s", "● exit 101 in 34s", "● exit 0 in 21s",
  "● Waiting for input — Nm". The dot is drawn as a shape, not as a "●" character.
- A plain process shows the grey Process dot with "Running — Ns" (today it says "⏳ Running" for both;
  the label must use `RunBy` like every other surface).
- " · ⚡ role" / " · ⏸️ role" become " · [bolt] role" / " · [pause] role" with the glyph in
  `terminal_fg`.
- The remote label "{os emoji} host · name · updated Ns ago" uses the brand / Material glyph from
  §3.2 instead of the emoji. This also resolves #92.
- The header does not bounce.

### 4.5 Tray (Windows), menu bar (macOS) and the status popup (`status_item/*`)

- `TrayState` mirrors the rail: Calm / Running / Done / Error / Waiting(n), chosen with the rail's
  priority over all projects (Waiting counts Permission / Question / Auth only; Error includes
  unread failures; Done and Error are no longer counted as "needs you").
- The tooltip, the popup and the macOS count tell the rail's story (author's call, from "why is it
  not the same as the rail?"): the popup has one section per state in rail order — Waiting, Error,
  Done, Agent working, Other (dead / bell / stale / process) — and each terminal is listed once in
  the first section that applies. Unread failures move from Other to Error. The menu bar count and
  the popup's Waiting header both count Waiting only. Tooltip: "noriba — n waiting · e error ·
  d done · m agent working", zero parts dropped. The #144 QA rows that name the old sections are
  updated.
- Colors are the rail's: Waiting `attention`, Error `status_failed`, Done `status_success`, Running
  `status_running`. The same colors on Windows and macOS. The hard-coded #2F80ED / #F2542D go away.
- The tray is drawn over OS chrome, not the app theme, so all four colors are taken from the Sky
  palette variant that matches the OS appearance (e.g. `attention` Light #9E5E00, Dark #FBBF24;
  the status colors from §3.1a's Sky values), not from the user's app theme. Windows: the taskbar's light / dark mode; macOS: the menu bar's effective appearance.
  (Builder's call on how the appearance is read; re-compose the icon when it changes.)
- Windows keeps the dot without digits (#144 D20); one radius for every state is fine.
- macOS menu bar title: a dot (drawn, or the "●" glyph in the state color) plus the count for
  Waiting(n), as today.
- The tooltip and popup sections follow the new states. The popup rows use the dot and the glyphs of
  §3, in the app's current palette as today.
- Process stays out of the tray icon (it was "other" before and stays non-signalling).

### 4.6 Completion toast (`widgets/toast.rs`)

- "✓" / "❌" become the Done green / Error red dot.

### 4.7 Gallery showcase

- The `noriba-gallery` showcase shows the new dot states, the glyph set and the bounce, replacing
  the emoji badge samples.

## 5. Code shape (guidance, not a mandate)

- `status_badges.rs` becomes the single source: a `StatusDot` enum (Waiting, Done, Error, Failed,
  Running, Process) with `color(&Palette)` and `bounces()`, a `Mark` (or slimmer `BadgeKind`) for the
  glyphs with `glyph()` + font, and one `draw_status_dot(canvas, rect, dot, palette, phase)` used by
  every widget. The three duplicated wait-kind → color matches (`terminal_list_item.rs`,
  `preview_card.rs`, `status_motion.rs`) collapse into it.
- `status_motion.rs` keeps only the bounce: `BOUNCE_PERIOD`, `bounce(phase) -> (dy, sx, sy)`, and
  the motion phase containers.
- `TerminalBadges::stack()` returns glyph marks only; a separate accessor returns the status dot.
- Tests that pin emoji (`glyphs_are_the_agreed_emoji`, `badge_kinds_render_correct_glyphs`,
  `osc7501_badge_glyphs_match_spec`, popup / summary tests, attention pipeline tests that read badge
  kinds) are rewritten to the new marks; the QA manifests rows that name emoji
  (`attention.toml`, `messaging.toml`, `notifications.toml`, `session-lifecycle.toml`, the #144
  rows) are updated in the same change. Pixel baselines are re-blessed.
- Files near the 1,000-line guideline (`terminal_list_item.rs` is 1,132 today) are split
  behavior-neutrally if the change grows them (Directive 4).

## 6. Decided: how smooth the bounce is vs. idle CPU

**Decision (洋一郎さん, 2026-10-30): option A** — burst frames at ~30 fps during the ~0.65 s hop,
no frames for the rest, a ~2.4 s cycle. §3.3's 1.4 s cycle is superseded by this. The options as
they were weighed:

Today every sidebar motion is drawn at 10 fps (`MOTION_FRAME_MS` = 100 ms; 250 ms in the background
on battery), which is part of why the ripple and the breathe "do not look animated". A 7 px hop at
10 fps would show as two or three jumps, not a bounce. A smooth hop needs display-rate frames, but
one full frame costs about 4 ms (#148), and a Done wait can stay appealing for hours.

Constraint: sidebar motion rides the #148 shared ambient grid (`arm_ambient_deadline` snaps
`DeadlineKind::SidebarMotion` to `origin + k * interval`, 100 ms; every motion frame is full). A
~30 fps hop cannot ride that grid, so options A and B add a non-ambient hop deadline that wakes
frames off-grid during the hop only, and take the bounce phase from the ambient grid origin so the
hop windows line up with the frames spent on them. In the background on battery (250 ms deferral)
the hop is stepped in every option; "smooth" holds in the foreground or on AC power.

Options:

- **A. Burst frames, slower cycle.** ~30 fps only during the ~0.65 s hop, no frames for the rest,
  cycle lengthened from the mockup's 1.4 s to about 2.4 s. Average ≈ 8 fps, below today's 10 fps.
  Smooth hop, lower cost, bounces less often than the approved mockup.
- **B. Burst frames, mockup cycle.** Same as A with the mockup's 1.4 s cycle: ≈ 14 fps average,
  ~1.4× today's motion frames.
- **C. Keep the 10 fps grid.** No extra cost and no off-grid wakeups; the hop looks stepped.

In every option the background / battery deferral and the motion setting still apply.

## 7. Left to the builder

- Exact Material Symbols per glyph, the dot slot width and gaps on the 4 px grid, the rail hop
  height, how the OS appearance is observed for the tray color, and the internal type names.
- Whether the macOS menu bar dot is a drawn image or a colored "●" title.
- The per-theme status color values (§3.1a), within the contrast rule and the concept of each theme;
  洋一郎さん reviews them in the gallery and the theme guide.

## 8. Verification

- Palette test: every theme's status colors and `attention` meet 3 : 1 against the surfaces in §3.1a.
- `docs/guide/{en,ja}/themes.md` and their SVGs show the status swatches for all 24 themes.
- Unit tests: dot color and bounce per state; glyph per mark; `TrayState` priority and colors per
  appearance; header label text per state including Process; the bounce curve.
- Recording-canvas tests per widget: no emoji text runs remain in the row, card, header, popup and
  toast; the row has no bar; the card has no wait border.
- Frame policy test: the motion deadline follows the chosen option in §6.
- Pixel baselines re-blessed on both OSes; a manual look on both OSes in a Light and a Dark theme
  (row, rail, card, header, tray / menu bar).
- `cargo check-win`, `cargo check-mac`, the Gate 1 QA run on both OSes, Gate 2 review.
