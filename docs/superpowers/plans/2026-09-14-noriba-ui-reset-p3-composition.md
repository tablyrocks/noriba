# noriba UI Reset — Phase 3 (App Composition) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rewrite `noriba-gui` end-to-end so the running app renders the same 3-zone layout (Sidebar / PreviewCarousel / MainTerminal) the P1+P2 gallery shows, with real Project + TerminalSpec state, real N-session bookkeeping, real 3-way active sync, real splitter drag, and real terminal CRUD — all in memory. Persistence (P4) and cwd tracking (P5) stay out of scope.

**Architecture:** `noriba-gui` grows a top-level `AppState` (projects → terminal specs, active IDs, sessions `HashMap`, sidebar width, expanded projects, hit-test map, animations). Each `WM_PAINT` runs one pass: pump every session's PTY → run taffy layout over the widget tree → walk it in Z-order drawing widgets from `noriba-gallery::widgets` (P1+P2 output, consumed as a library dep) → rebuild the hit-test map for the next frame → present. Mouse and keyboard events go through the hit-test map to a `WidgetId`-typed dispatch inside `App`. `MainTerminalContainer` bounds the terminal grid, so the terminal grid resizes to fit its content rect on every frame — the pre-P3 fixed-grid model is retired (see Design Decision 1). IME routing keeps `focused_widget == WidgetId::MainTerminal` throughout P3.

**Tech Stack:** Rust 1.98.1 / edition 2024 / workspace `resolver = "3"` / `windows = =0.62.2` / `windows-numerics = 0.3` / Direct2D + DirectWrite + DirectComposition / taffy (already a `noriba-gui` dep from P0) / `noriba-gallery` library half (adds as new path dep).

**Spec:** [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](../specs/2026-09-11-noriba-ui-reset-design.md) — the plan implements §2 (workspace addition already done in P1), §3.2 (13 widgets consumed here), §4.1 (taffy layout tree), §4.2 (WM_PAINT pipeline), §4.3 (PreviewCarousel mechanics), §4.4 (Splitter drag), §4.5 (animation tick — reused from P0 scaffold), §5 (state model + interaction), §6 (design tokens, already consumed by P1+P2), §7.1 P3 row (branch, deliverable, acceptance), §8 Open Items #3 + #5 (resolved below).

**Upstream design doc:** [`docs/superpowers/specs/2026-09-05-noriba-design.md`](../specs/2026-09-05-noriba-design.md)

**Related plans (context):** P1 primitives, P2 widgets, P2.5 render prep — all completed and merged. P3 is the "big-bang" phase: after Task 5 (first light) the old fixed-grid single-session UI is gone and can only come back via `git revert`.

---

## Global Constraints

Copied verbatim from the spec + `CLAUDE.md` + `MEMORY.md` — every task's requirements implicitly include this section.

- **Rust toolchain:** 1.98.1 (`rust-toolchain.toml`, workspace edition 2024, `resolver = "3"`). Do not bump the pin as part of P3.
- **`windows` crate:** `=0.62.2` workspace pin. `windows-numerics = "0.3"` for `Matrix3x2` / `Vector2` (already a dep of `noriba-render` and `noriba-gallery`).
- **Windows-only D2D code:** every module that pulls in `windows::Win32::Graphics::Direct2D::*` stays behind `#[cfg(target_os = "windows")]` at the module level.
- **`noriba-terminal` / `noriba-input` carry NO `windows` crate dep** (`CLAUDE.md` §Workspace layout). P3 does not change that.
- **All colors go through `noriba_gallery::tokens::Palette`** — never hard-code hex codes in `noriba-gui`. Add tokens to the palette (P1 module) only if genuinely missing.
- **All text goes through `noriba_gallery::tokens::TextStyle` + `noriba_gallery::fonts::FontLoader`** — never construct `IDWriteTextFormat` directly in `noriba-gui`.
- **All corner radii go through `noriba_gallery::tokens::Radius`** — never pass raw `f32` corner radii to `RoundedRect`.
- **Widget files never own D2D device state** — brushes are minted per-draw from `Palette` colors (matches P1+P2 primitive pattern; brush-cache optimisation stays a post-P3 concern per spec §4.2).
- **`ElevationShadow` baking still requires no active `BeginDraw` on the shared context** — `App` bakes shadows once at startup (and once per DPI change) and lends `&ElevationShadow` to widget draw calls.
- **`WakeFn` pattern is preserved** (`CLAUDE.md` §Runtime data flow) — every session's PTY reader thread posts `WM_NORIBA_WAKE`, `wnd_proc` invalidates, next `WM_PAINT` drains. `HWND` still crosses the `Send` boundary as `isize` and is reconstituted inside the closure.
- **`WindowHandler` dispatch stays monomorphised** (`CLAUDE.md` §Runtime data flow) — new handler methods extend `DispatchOp` and the `dispatch<H>` shim in `window.rs` together.
- **Animation state machine** already exists as a P0 scaffold (`crates/noriba-gui/src/animation.rs`) — P3 grows it, never sidesteps it. Tick thread + `WM_NORIBA_ANIM_TICK` are already wired end-to-end.
- **`WidgetId` enum** already exists as a P0 scaffold (`crates/noriba-gui/src/widget_id.rs`) — P3 extends it, keeps `Copy`, `Eq`, `Hash`.
- **`LayoutEngine`** already exists as a P0 scaffold (`crates/noriba-gui/src/layout.rs`) — P3 fills it in, keeps the retained taffy tree.
- **DPI lives in Direct2D** (P2.5 outcome) — `App::rescale` still updates `RenderSurface::set_dpi` + `GridPainter::set_dpi`; new widget draw calls do not carry a `dpi_scale` argument.
- **Feature branch:** `feature/ui-reset-p3-composition`. Never commit to `main` directly. Task-level commits accumulate on the branch. **`git push` is forbidden without explicit 洋一郎さん approval** (memory: `feature_feature_branch_workflow`). After all tasks are green and manual QA passes, the branch is merged locally into `main`; the merge is what tags `v0.3.0` per spec §7.1.
- **Comments in code are English only** (`CLAUDE.md` §Programming). Doc-comments should be brief — "why" not "what".
- **Commit messages are English single-line** (`CLAUDE.md` §Programming). Use `feat(gui):` / `refactor(gui):` / `docs:` prefixes established in earlier phases. **Do NOT add a `Claude-Session:` trailer unless 洋一郎さん asks — the P2 and P2.5 pattern was to add them only when 洋一郎さん requested the trailer explicitly for that phase.**
- **CI green throughout:** `cargo test --workspace`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo build --workspace` all pass at the end of every task. Clippy warnings are errors.
- **Manual QA at Task 17 must pass before merging** — `docs/manual-qa-v0.3.0.md` covers the mockup-vs-app pixel parity check, the 3-way sync sanity walk, splitter drag, and terminal CRUD.

---

## Design Decisions Locked (for reviewer sign-off)

Two open items from spec §8 land in this plan. Both need 洋一郎さん confirmation before Task 1. If either is rejected, the plan updates before branch cut.

1. **Grid sizing model — window-authoritative (retiring fixed-grid).** Pre-P3 `noriba-gui` snaps the OS window to `cols * rows * cell` on every frame; the mockup instead lets the user resize the window freely and expects the terminal grid inside `MainTerminalContainer` to reflow. P3 adopts the mockup model: on every layout pass, each `Session` is resized (`ConPTY.resize` + `Terminal::resize`) to match the container rect the taffy pass produced. `--cols` and `--rows` CLI flags become the *initial suggested* size for the very first terminal only. Once the window is drawn, no code path re-snaps the window to the grid. This is a real behaviour change (regression risk: TUIs that assumed the grid never changed will now see `SIGWINCH`-equivalent notifications), but it is the only way §4.1's layout tree (`flex-grow 1` MainTerminalContainer) is compatible with a user-draggable splitter.

2. **Default project display name — `"General"` (confirmed 2026-09-14).** Spec §8 Open Item #5 listed `Default` / `General` / `Sandbox` as candidates. 洋一郎さん picked `General` at plan review — friendlier than `Default` (which reads as system chrome) and less narrow than `Sandbox`. Value lives as a single `pub const DEFAULT_PROJECT_NAME: &str = "General"` in `crates/noriba-gui/src/state/project.rs`. The `is_default: bool` field still guards rename/delete regardless of the display string, so future rename is a one-line change.

---

## File Structure

### New files (P3 creates all of these)

```
crates/noriba-gui/src/
├── state/
│   ├── mod.rs                                   — module wiring (Task 1)
│   ├── ids.rs                                   — ProjectId, TerminalId newtypes (Task 1)
│   ├── project.rs                               — Project, TerminalSpec, DEFAULT_PROJECT_NAME (Task 1)
│   ├── app_state.rs                             — AppState struct + accessors (Task 2)
│   └── shell_choice.rs                          — ShellChoice moved out of app.rs, extended (Task 1)
├── widget_tree/
│   ├── mod.rs                                   — module wiring (Task 3)
│   ├── node.rs                                  — WidgetNode enum + WidgetTree (Task 3)
│   ├── build.rs                                 — build_widget_tree(&AppState) → WidgetTree (Task 3)
│   └── draw.rs                                  — walk_and_draw(...) — the paint pass (Task 4)
├── hit_test.rs                                  — HitTestMap struct + query (Task 6)
├── dispatch.rs                                  — WidgetAction enum + App::dispatch (Task 7)
└── shadows.rs                                   — ElevationShadow bake helpers, App-owned (Task 4)

crates/noriba-gui/tests/
├── state_semantics.rs                           — AppState invariants (Task 2)
├── layout_tree.rs                               — taffy tree shape + rects (Task 3)
├── hit_test.rs                                  — Z-order + rect coverage (Task 6)
└── dispatch_matrix.rs                           — WidgetAction × AppState transitions (Task 7)

docs/
├── manual-qa-v0.3.0.md                          — P3 manual QA sheet (Task 17)
```

### Modifications

- `crates/noriba-gui/Cargo.toml` — Task 1: add `noriba-gallery = { path = "../noriba-gallery" }`. No other new deps.
- `crates/noriba-gui/src/lib.rs` (new file if missing, else extended) — Task 1: `pub mod state; pub mod widget_tree; pub mod hit_test; pub mod dispatch;`. If `noriba-gui` is bin-only today (no `lib.rs`), Task 1 creates it so tests can share types with `main.rs`.
- `crates/noriba-gui/src/app.rs` — the biggest churn. Task 2: swap the single-`session` field for `sessions: HashMap<TerminalId, Session>` + `state: AppState`. Task 5: rewrite `App::render` end-to-end to run the layout → paint → hit-test pipeline. Tasks 8–15: replace every method that used the single session with an `active_terminal`-aware version. Task 16: drop `ShellChoice` (moved out in Task 1), `cols`/`rows` fields (grid is now container-derived), `desired_client_size` (window is user-sized).
- `crates/noriba-gui/src/main.rs` — Tasks 5, 15, 16: shell/session bootstrap moves out of `main.rs` and into `App::new` via the new `AppState::seed_default_project(shell)` helper; `warn_if_larger_than_screen` and the `set_client_size` call after `App::new` are dropped once first light lands (window opens at user-friendly default size, doesn't snap).
- `crates/noriba-gui/src/window.rs` — Tasks 6, 11, 13: extend `DispatchOp` to carry `WidgetHitReport` (which widget got clicked, in what mode) so `Runner::on_mouse_down` can dispatch to a widget instead of only to the selection/terminal. Add `WM_NORIBA_TERMINAL_EXITED(TerminalId)` for reader-thread EOF notifications. Add mouse-cursor override support so Splitter can display col-resize.
- `crates/noriba-gui/src/cli.rs` — Task 16: mark `--cols` / `--rows` as "initial size hint only, no longer authoritative" in the help text; behaviour change documented in `HELP_TEXT`.
- `crates/noriba-gui/src/animation.rs` — Task 13: extend to hold `SplitterDrag` and `HoverAnim` variants (still uses the P0-wired tick thread).
- `crates/noriba-gui/src/widget_id.rs` — Task 1: extend the enum with `Sidebar` / `SidebarProject(ProjectId)` / `TerminalListItem(TerminalId)` / `PreviewCard(TerminalId)` / `MainTerminal` (already present) / `Splitter` / `IconButton(IconButtonKind, DispatchTarget)` variants. Kept `Copy` — every new payload is a `Copy` newtype ID.
- `crates/noriba-gui/src/composition.rs` — no code change, but Task 14 verifies IME still ends up at `active_terminal`'s session (routing key changes from "the one session" to "`state.active_terminal.map(|id| sessions.get(&id))`").
- `crates/noriba-gui/src/session.rs` — Task 15: add `Session::observed_title()` accessor for the per-frame name-auto-update pass. No breaking change to existing callers.
- `crates/noriba-gallery/src/lib.rs` — Task 1: ensure the `widgets` module is `pub` (it already is per P1 audit — re-verified in Task 1) and re-export the small set of hit-test enums P3 imports so `noriba-gui` does not reach into internal module paths.
- `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — Task 18: mark the P3 row `完了 (2026-MM-DD)` in the §7.1 implementation-status table, link `docs/manual-qa-v0.3.0.md`, resolve Open Items #3 (splitter feel) and #5 (default project name = `"General"`) in §8.
- `CLAUDE.md` — Task 18: update the "Runtime data flow" section to describe the new pipeline (widget-tree walk, hit-test map, N sessions), the "When adding a shell backend" section to point at the new `ShellChoice` location and the `NewTerminal` action pathway, and the version line at the top (`v0.0.1 skeleton PoC` → `v0.3.0`, along with a `noriba` mission update if warranted).
- `docs/superpowers/specs/2026-09-05-noriba-design.md` — Task 18: §11 roadmap gets the "v0.3.0 shipped" mark and the P4 / P5 rows carried forward.

### No changes to

- `crates/noriba-terminal/` (OS-independent, no P3 need)
- `crates/noriba-input/` (OS-independent, no P3 need)
- `crates/noriba-pty/` (ConPTY wrapper unchanged; `WindowsPty::spawn_with_wake` is what a new session calls)
- `crates/noriba-render/` (P2.5 finished the render layer; the grid painter is called per-session inside the widget draw walk)
- `crates/noriba-gallery/src/{widgets,primitives,tokens,fonts,text_layout,sample_terminal}/*` (P1+P2 output stays exactly as-is — P3 imports it wholesale)
- `crates/noriba-gallery/src/{viewer,main.rs}` (gallery bin keeps working; P3 does not touch it)

### Task ↔ file map (skim view)

```
Task 1  state/ids.rs, state/project.rs, state/shell_choice.rs, state/mod.rs, widget_id.rs, Cargo.toml, lib.rs, noriba-gallery/lib.rs
Task 2  state/app_state.rs, app.rs (sessions HashMap swap), tests/state_semantics.rs
Task 3  widget_tree/{mod,node,build}.rs, layout.rs (fill in), tests/layout_tree.rs
Task 4  widget_tree/draw.rs, shadows.rs, app.rs (bake shadows in ::new)
Task 5  app.rs (render cutover — FIRST LIGHT), main.rs (drop set_client_size loop)
Task 6  hit_test.rs, widget_tree/draw.rs (emit hit rects), app.rs (per-frame rebuild), tests/hit_test.rs
Task 7  dispatch.rs, app.rs (dispatch method), window.rs (WidgetHitReport in DispatchOp), main.rs (Runner routes), tests/dispatch_matrix.rs
Task 8  app.rs (set_active_terminal 3-way sync)
Task 9  app.rs (add_terminal, close_terminal, WM_NORIBA_TERMINAL_EXITED)
Task 10 app.rs (MRU project reorder, ProjectNode expand toggle)
Task 11 animation.rs (SplitterDrag), app.rs (splitter mouse handlers), window.rs (col-resize cursor)
Task 12 app.rs (preview_scroll_offset carousel actions + ensure_preview_visible + N-session preview rendering)
Task 13 animation.rs (HoverAnim + GradientBarAnim), app.rs (hover state, gradient bar activation)
Task 14 app.rs (IME + keyboard + wheel route via active_terminal), main.rs (Runner keyboard passthrough)
Task 15 app.rs (per-frame observed_title copy-into-spec), session.rs (observed_title accessor)
Task 16 app.rs (drop fixed-grid remnants), main.rs (drop desired_client_size call), cli.rs (help text)
Task 17 docs/manual-qa-v0.3.0.md
Task 18 spec §7.1 + §8, design doc §11, CLAUDE.md
```

---

## Branch bootstrap (before Task 1, once)

```powershell
git switch main
git pull
git switch -c feature/ui-reset-p3-composition
```

Then stage this plan doc as the branch's first commit:

```powershell
git add docs/superpowers/plans/2026-09-14-noriba-ui-reset-p3-composition.md
git commit -m "docs(plan): add UI Reset Phase 3 app composition implementation plan"
```

**Do not push.** The whole branch stays local until 洋一郎さん explicitly asks (memory: `feature_feature_branch_workflow`).

---

## Task overview (one-paragraph intent per task)

The tasks below are grouped into six phases. Between-phase acceptance gates are named so a reviewer knows exactly when the app is expected to still work vs. deliberately mid-cutover.

### Phase A — Data model (Tasks 1–2, compile-only, no visible change)

- **Task 1: Types + module wiring.** Introduce `state::ids::{ProjectId, TerminalId}` (opaque UUID v4 newtypes, `Copy` where possible), `state::project::{Project, TerminalSpec, DEFAULT_PROJECT_NAME}`, and move `ShellChoice` out of `app.rs` into `state::shell_choice`. Extend `WidgetId` with the six new variants named in File Structure while keeping the enum `Copy + Eq + Hash`. Add `noriba-gallery` as a path dep in `Cargo.toml` and make `noriba-gui` a lib+bin (if not already) so tests can share types with `main.rs`.
- **Task 2: `AppState` + sessions `HashMap`.** Create `state::app_state::AppState` with the exact field set from spec §5.1. Swap `App::session: Session` for `App::sessions: HashMap<TerminalId, Session>` and add `App::state: AppState`. Keep the render path working by treating "the one existing session" as the active one — auto-created inside `App::new` under a Default project and set as active. Tests in `tests/state_semantics.rs` prove the invariants (active_terminal always resolves to a spec inside active_project, MRU keeps Default project reorderable, close-terminal transfers active right→left→None).

**Gate A:** `cargo build --workspace` green, `cargo test --workspace` green, `cargo run -p noriba-gui` opens the same visible UI it did before Task 1 (single terminal filling the window). No mockup layout yet.

### Phase B — Layout tree (Task 3, unit-tested only, no visible change)

- **Task 3: `LayoutEngine::build_widget_tree(&AppState) -> WidgetTree`.** Fill in the P0 taffy scaffold with the exact tree shape from spec §4.1: Root (row) → Sidebar (fixed w=state.sidebar_width) + Splitter (6dip) + RightSide (col) → ProjectHeaderBar (fixed h) + PreviewCarousel (fixed h=140) + MainTerminalContainer (flex-grow). Every node produces a `WidgetNode` variant carrying its `WidgetId`, computed rect, and any per-widget layout inputs (e.g. `CarouselTrack::translate_x`). Unit tests in `tests/layout_tree.rs` assert rect arithmetic for the reference layout (1280×720 viewport, sidebar_width=288, 1 project + 1 terminal).

**Gate B:** Tests green, still no visible change (the tree is built but not walked).

### Phase C — First light (Tasks 4–6, CUTOVER — after Task 5 the old UI is gone)

- **Task 4: Draw walk skeleton + shadow bake helper.** Implement `widget_tree::draw::walk_and_draw(tree, ctx, palette, fonts, shadows, animations)` that iterates the tree in Z-order and dispatches each `WidgetNode` to the matching `noriba_gallery::widgets::*::draw` call. Pre-baked shadows (`Level1`, `Level2`, `TerminalGlow`, all at Radius::Default) live in `App::shadows: [ElevationShadow; 3]`, built in `App::new` and rebuilt in `App::rescale`. This task adds the machinery but does *not* wire it into `App::render` yet — verified by adding a `#[cfg(test)]` bench that walks a fixture tree without a live ctx (or a lightweight offscreen render test if easy).
- **Task 5: FIRST LIGHT — cut `App::render` over to the widget-tree pipeline.** Replace the body of `App::render` with: (1) pump every session, (2) run `LayoutEngine::build_widget_tree` on the current viewport size, (3) resize every session's grid to match its `MainTerminalContainer` rect (spec §5 grid-sizing model — Decision 1), (4) `surface.begin_frame`, clear, `walk_and_draw`, present. Drop `main.rs` `set_client_size` call — the window opens at a friendly default (1280×800) and stays user-sized. **After this task runs successfully once, there is no going back on the branch except via `git revert`.** The app opens looking like the mockup at rest: sidebar with the "General" project (spec §1.2 default-project role) + one auto-created terminal, PreviewCarousel with one card, MainTerminalContainer running the shell. Nothing is interactive yet.
- **Task 6: Hit-test map rebuild per frame.** In the draw walk, emit each hit-testable widget's rect + `WidgetId` into a `HitTestMap` that `App` swaps in at frame end. `HitTestMap::query(x, y) -> Option<WidgetId>` walks the emitted list in reverse Z-order and returns the topmost containing widget. Tests in `tests/hit_test.rs` cover overlapping rects, off-canvas coordinates, and the rounded-rect edge cases where the primitive's `HitTest::contains` diverges from an AABB check.

**Gate C:** `cargo run -p noriba-gui` opens the mockup layout. Typing lands in the visible terminal (unchanged from Phase A because keyboard routes to the single active terminal). Nothing else is interactive — clicks are ignored.

### Phase D — Interaction (Tasks 7–13, progressive)

- **Task 7: `WidgetAction` dispatch.** Define `dispatch::WidgetAction` (spec §5.3's expansion of `WidgetId → action`) and implement `App::dispatch(action, click_ctx)`. Wire it: `Runner::on_mouse_down` queries the hit-test map, translates `WidgetId + button + click_count` into a `WidgetAction`, calls `App::dispatch`. Behavior for actions Task 7 does *not* yet implement (NewTerminal, Splitter drag, CarouselNext, …) is a no-op with a `tracing::debug!` line — later tasks flip each on. `tests/dispatch_matrix.rs` covers the WidgetId → WidgetAction translation table.
- **Task 8: `set_active_terminal` + 3-way sync.** Implement the transitions spec §5.2 lists: find the project owning the terminal, set `active_project` + `active_terminal`, MRU-move the project to sidebar front, mark the preview strip dirty so `ensure_preview_visible` runs on the next layout pass. With one terminal this is a no-op path; the test proves the invariant `active_project.contains(active_terminal)`.
- **Task 9: `NewTerminal(shell)` + `CloseTerminal(id)`.** ProjectHeader's three `[+ PS5] [+ PS7] [+ WSL]` buttons spawn new sessions via the existing `WindowsPty::spawn_with_wake` path, add `TerminalSpec` to the active project's `terminals`, and set active. PreviewCard's `✕` closes: `sessions.remove` (drops PTY + joins reader thread), removes the spec, transfers active right→left→None. Reader thread posts `WM_NORIBA_TERMINAL_EXITED` on shell EOF; `Runner` calls `App::terminal_exited(id)` which routes to the same close path. Verified by manual QA (creating and closing terminals in the running app is easier to eyeball than to unit-test).
- **Task 10: MRU project reorder + `ProjectNode` expand/collapse.** Clicking a project row (not one of its children) toggles that project in `expanded_projects: HashSet<ProjectId>` AND MRU-moves it to sidebar front. Default project can be re-clicked to expand/collapse but stays reorderable per spec §1.3. `AppState::move_project_to_front(pid)` is the primitive both here and Task 8 share.
- **Task 11: Splitter drag state machine.** `on_mouse_down(Splitter)` starts drag, records `drag_start_x` + `drag_start_width`. Mouse move updates `sidebar_width = clamp(...)` and invalidates. Mouse up ends drag. Hover over splitter sets `IDC_SIZEWE` cursor via a new `DispatchOp::SetCursor(CursorId)` message on `WindowHandler`. `SplitterDrag` variant added to `AnimationState` — the drag itself is continuous-repaint, so it activates the tick thread through the existing `is_active()` route.
- **Task 12: `PreviewCarousel` mechanics — scroll offset + auto-scroll + N-card render.** Implement `CarouselPrev` / `CarouselNext` actions (increment/decrement `preview_scroll_offset` by 1, clamped to `[0, sessions.len() - visible_count]`). `ensure_preview_visible(tid)` runs on every `set_active_terminal` and adjusts `preview_scroll_offset` so the active card is visible. The draw walk now iterates every terminal in the active project (not just the active one), invoking `PreviewCard::draw` with each session's `Terminal` piped through `ScaledTerminalRenderer`. Buttons enable/disable per spec §4.3.
- **Task 13: Animations — hover fade + gradient bar.** `AnimationState` grows `hovers: HashMap<WidgetId, HoverAnim>` (fade in on `WidgetActionCtx::HoverEnter`, out on `HoverLeave`, 100ms ease-in) and `gradient_bars: HashMap<TerminalId, GradientBarAnim>` (activate when the preview becomes the active terminal, fade out otherwise). Widgets read the current anim value via a `&AnimationState` passed to their draw call and render the overlay/border/gradient accordingly. Tick thread + `WM_NORIBA_ANIM_TICK` are already wired from P0 — this task fills in the state machine.

**Gate D:** Full mockup interactivity: create/close/switch terminals via clicks; project reorder; splitter drag; preview scroll; visible hover/active animations.

### Phase E — Preserve existing behaviour (Tasks 14–15)

- **Task 14: Route keyboard / IME / wheel to `active_terminal`.** `Runner::on_key_down`, `on_char`, `on_wheel`, and every `on_ime_*` handler now looks up `App::state.active_terminal` and gets `sessions.get_mut(&id)` before calling the same App methods that used to reach `self.session` directly. When `active_terminal == None` (empty state), all these are no-ops. `focused_widget` stays `WidgetId::MainTerminal` per spec §5.4. Mouse selection inside `MainTerminalContainer`'s rect still uses `pixel_to_cell`, but the origin is the container's top-left, not the window's (0, 0).
- **Task 15: Name auto-update via `Terminal::title` observation.** After Task 5's pump-all-sessions loop, walk every session, call `session.terminal().title()`, and if it differs from the current `TerminalSpec.name` **and** is non-empty, update the spec in-place. This is what makes OSC 0/2 changes flow into the sidebar list + preview card labels without polling from the UI layer. `Session::observed_title() -> Option<&str>` is added as the accessor so the app.rs code stays readable.

**Gate E:** Full mockup interactivity + full v0.2.1 keyboard / IME / clipboard / scrollback / selection behaviour preserved. The app is functionally complete for spec §7.1's P3 acceptance criteria.

### Phase F — Cleanup + docs + PR (Tasks 16–18)

- **Task 16: Drop fixed-grid remnants + dead code sweep.** Remove `App::cols`, `App::rows`, `App::desired_client_size`, `resize_decision`, `warn_if_larger_than_screen`. Rewrite `App::resize` (WM_SIZE handler) to just call `RenderSurface::resize` — the widget tree handles the rest on the next frame. Delete `resize_semantics_tests` (its invariant no longer applies). Update `cli.rs` `HELP_TEXT` so `--cols` / `--rows` describe the new "initial hint only" semantics. Run `cargo clippy --workspace --all-targets -- -D warnings` and clean up any dead-code warnings the refactor exposed. Update inline module docs where they refer to the old model.
- **Task 17: Manual QA doc `docs/manual-qa-v0.3.0.md`.** New QA sheet following the P0 / P1 / P2 / P2.5 pattern: cold-start pixel comparison against `~/Desktop/noriba-stitch/screen.png`, 3-way sync walk (click each of the 3 zones and verify active moves), splitter drag min/max/persist-within-session, terminal CRUD (create each shell kind, close each, verify EOF handling), preview strip scroll + auto-scroll, MRU reorder, IME regression (ATOK / MS-IME preedit + commit), keyboard shortcuts (Ctrl+Shift+V / C, Shift+PgUp / PgDn), zoom + DPI (150% monitor drag). Every check gets a pass/fail box and a note field. Marked "v0.3.0 rc" until 洋一郎さん signs off, then flipped to "v0.3.0" at the merge.
- **Task 18: Update spec §7.1 + §8, design doc §11, `CLAUDE.md`, and prepare the local merge.** Spec table row P3 → 完了 (YYYY-MM-DD), link `docs/manual-qa-v0.3.0.md`. Resolve §8 Open Items #3 (splitter min/max/initial verified during Task 11 — record the final numbers if they moved from 200/500/288) and #5 (default project name = `"Default"`). Design doc §11 roadmap gets P3 marked done. `CLAUDE.md` "Runtime data flow" and "When adding a shell backend" sections are rewritten to describe the new pipeline. Then merge locally: `git switch main && git merge --no-ff feature/ui-reset-p3-composition && git tag -a v0.3.0 -m "Phase 3 complete: mockup UI live"`. **Do not push** without 洋一郎さん's explicit go.

**Gate F (= Phase 3 acceptance):** Manual QA green, docs consistent, `main` carries v0.3.0.

---

## Task detail (step-by-step, TDD, bite-sized)

洋一郎さん sign-off on Decisions 1 (Window-authoritative) and 2 (default project = `"General"`) is banked (2026-09-14). Each task below is self-contained — a reviewer can approve or reject one without blocking its neighbours. Tests use TDD where the deliverable is a pure function; UI-facing tasks lean on the manual QA sheet in Task 17.

**Interpreting "Files:"** — `Create:` files do not yet exist and the task creates them. `Modify:` files exist; the line range hints where the change goes but is not authoritative because P3 rewrites large sections of `app.rs`. **Interpreting "Interfaces:"** — `Consumes:` lists types + functions from earlier tasks used here; `Produces:` lists what later tasks will consume.

---

### Task 1: New-type IDs, project types, `WidgetId` expansion, `noriba-gallery` dep

**Files:**
- Create: `crates/noriba-gui/src/lib.rs`
- Create: `crates/noriba-gui/src/state/mod.rs`
- Create: `crates/noriba-gui/src/state/ids.rs`
- Create: `crates/noriba-gui/src/state/project.rs`
- Create: `crates/noriba-gui/src/state/shell_choice.rs`
- Modify: `crates/noriba-gui/Cargo.toml` — add `noriba-gallery` path dep + `uuid = { version = "1", features = ["v4"] }`
- Modify: `crates/noriba-gui/src/widget_id.rs` — extend the enum
- Modify: `crates/noriba-gui/src/app.rs:100-158` — remove `ShellChoice` + `from_config` + `to_pty_spec` + `powershell_args` (moved to `state::shell_choice`), keep just a `use crate::state::shell_choice::*;`
- Modify: `crates/noriba-gui/src/main.rs:1-14` — `mod app; mod cli; ...` list stays; add `mod state;` next to `mod widget_id;`

**Interfaces produced:**
- `noriba_gui::state::ids::{ProjectId, TerminalId}` — opaque newtype wrappers around `uuid::Uuid`, `#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]`. Constructors: `ProjectId::new() -> Self` (fresh UUID v4), `TerminalId::new()`, plus a `fn as_u128()` for tests.
- `noriba_gui::state::project::{Project, TerminalSpec, DEFAULT_PROJECT_NAME}`:
  ```rust
  pub const DEFAULT_PROJECT_NAME: &str = "General";
  pub struct Project { pub id: ProjectId, pub name: String, pub is_default: bool, pub terminals: Vec<TerminalSpec> }
  pub struct TerminalSpec { pub id: TerminalId, pub shell: ShellChoice, pub name: String, pub cwd: Option<PathBuf> }
  impl Project { pub fn default_seed() -> Self { … name: DEFAULT_PROJECT_NAME.into(), is_default: true, terminals: vec![] } }
  ```
- `noriba_gui::state::shell_choice::{ShellChoice, powershell_args}` — verbatim move of the current `app.rs` enum + `to_pty_spec` + `powershell_args` (the two `#[cfg(test)] mod powershell_args_tests` tests move with them).
- `noriba_gui::widget_id::WidgetId`:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub enum WidgetId {
      Sidebar,
      SidebarHeader,
      NewProjectButton,
      SidebarProject(ProjectId),
      TerminalListItem(TerminalId),
      Splitter,
      ProjectHeader,
      EditProjectButton(ProjectId),
      DeleteProjectButton(ProjectId),
      NewTerminalButton(NewTerminalShell),  // enum { PS5, PS7, Wsl }
      PreviewCarousel,
      CarouselPrev,
      CarouselNext,
      PreviewCard(TerminalId),
      CloseTerminalButton(TerminalId),
      MainTerminal,
      MainTerminalClose,
  }
  ```
  Every payload is a `Copy` newtype so the enum stays `Copy + Eq + Hash`. A `NewTerminalShell` sub-enum lives next to `WidgetId` so we don't reach into `state::shell_choice::ShellChoice` (which carries a `String` for the WSL distro and isn't `Copy`).

- [ ] **Step 1: create `crates/noriba-gui/src/lib.rs` so tests can share types with `main.rs`.**

`crates/noriba-gui/src/lib.rs`:
```rust
//! noriba-gui library surface — the shared module set that both
//! `main.rs` (the bin) and `tests/*.rs` (integration tests) pull from.
//! The bin file wires up the event loop; everything referenced from
//! tests must go through this file.

#![cfg(target_os = "windows")]

pub mod state;
pub mod widget_id;
```

Later tasks extend this list (`widget_tree`, `hit_test`, `dispatch`). `main.rs` no longer needs `mod state;` (`lib.rs` owns it now) — leave the file alone for this task.

- [ ] **Step 2: add deps to `Cargo.toml`.**

Add under `[dependencies]` (alphabetical):
```toml
noriba-gallery = { path = "../noriba-gallery" }
uuid = { version = "1", features = ["v4"] }
```

No new `windows` features required.

- [ ] **Step 3: scaffold `state/mod.rs` + `state/ids.rs` + failing test.**

`state/mod.rs`:
```rust
pub mod ids;
pub mod project;
pub mod shell_choice;
```

`state/ids.rs`:
```rust
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProjectId(Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TerminalId(Uuid);

impl ProjectId {
    pub fn new() -> Self { Self(Uuid::new_v4()) }
    pub fn as_u128(self) -> u128 { self.0.as_u128() }
}
impl TerminalId {
    pub fn new() -> Self { Self(Uuid::new_v4()) }
    pub fn as_u128(self) -> u128 { self.0.as_u128() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn fresh_ids_are_distinct() {
        assert_ne!(ProjectId::new().as_u128(), ProjectId::new().as_u128());
        assert_ne!(TerminalId::new().as_u128(), TerminalId::new().as_u128());
    }
    #[test] fn ids_are_copy() { let a = ProjectId::new(); let _b = a; let _c = a; }
}
```

- [ ] **Step 4: run test, verify green.**

```powershell
cargo test -p noriba-gui state::ids
```
Expected: 2 tests pass.

- [ ] **Step 5: move `ShellChoice` out of `app.rs`.**

Cut `ShellChoice`, `impl ShellChoice`, `powershell_args`, and `mod powershell_args_tests` from `crates/noriba-gui/src/app.rs` (currently lines ~100-180 + the test module at the bottom). Paste into `crates/noriba-gui/src/state/shell_choice.rs`; wrap the pasted module in a top-of-file doc-comment noting the move. Change `pub(crate)` to `pub` on `ShellChoice`.

`app.rs` gains `use crate::state::shell_choice::ShellChoice;` at the top; `App::new` continues to call `ShellChoice::from_config(config)`.

- [ ] **Step 6: verify workspace builds after the move.**

```powershell
cargo build --workspace
cargo test -p noriba-gui powershell_args
```
Expected: build green, the three `powershell_args_*` tests still pass (they moved with the code and now run from `state::shell_choice::powershell_args_tests`).

- [ ] **Step 7: `state/project.rs` with `Project` / `TerminalSpec` / `DEFAULT_PROJECT_NAME` + tests.**

Write the struct + `default_seed()` per the Interfaces block. Tests: `default_seed_uses_general_and_marks_default`, `default_seed_starts_with_no_terminals`, `terminal_spec_is_not_copy_but_is_clone` (compile-time). Run: `cargo test -p noriba-gui state::project`.

- [ ] **Step 8: extend `widget_id.rs` with the P3 enum shape.**

Replace the P0 body per the Interfaces block. Add a `NewTerminalShell` enum in the same file:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NewTerminalShell { Ps5, Ps7, Wsl }
```
Update the P0 tests (`main_terminal_equals_itself` etc.) to also cover the new variants — assert `Copy` still holds for a payload-carrying variant like `SidebarProject(ProjectId::new())`.

- [ ] **Step 9: run the full verification suite.**

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```
Expected: all four green. `cargo run -p noriba-gui` still opens the same visible UI it did before (no runtime change — Task 1 only reshaped modules).

- [ ] **Step 10: commit.**

```powershell
git add crates/noriba-gui/Cargo.toml crates/noriba-gui/src/lib.rs crates/noriba-gui/src/state crates/noriba-gui/src/widget_id.rs crates/noriba-gui/src/app.rs crates/noriba-gui/src/main.rs
git commit -m "refactor(gui): scaffold state module and expand WidgetId for P3"
```

---

### Task 2: `AppState` + sessions `HashMap` swap

**Files:**
- Create: `crates/noriba-gui/src/state/app_state.rs`
- Create: `crates/noriba-gui/tests/state_semantics.rs`
- Modify: `crates/noriba-gui/src/state/mod.rs` — add `pub mod app_state;`
- Modify: `crates/noriba-gui/src/lib.rs` — no change (the module is under `state` already)
- Modify: `crates/noriba-gui/src/app.rs` — swap `session: Session` for `sessions: HashMap<TerminalId, Session>` + add `state: AppState`; every `self.session.foo()` becomes `self.sessions.get_mut(&self.state.active_terminal.unwrap()).foo()` behind a small helper `active_session_mut` / `active_session`. Also drop `cols` / `rows` from `App` (moved to a per-Session concept in later tasks; keep them on `App::new`'s call to `Session::new` but stop reading them elsewhere).

**Interfaces produced:**
- `noriba_gui::state::app_state::AppState`:
  ```rust
  pub struct AppState {
      pub projects: Vec<Project>,
      pub active_project: Option<ProjectId>,
      pub active_terminal: Option<TerminalId>,
      pub sidebar_width: f32,
      pub expanded_projects: HashSet<ProjectId>,
      pub preview_scroll_offset: usize,
      pub hover_widget: Option<WidgetId>,
      pub focused_widget: WidgetId,
  }
  impl AppState {
      pub fn seeded() -> (Self, ProjectId);
      pub fn find_project_of(&self, tid: TerminalId) -> Option<ProjectId>;
      pub fn move_project_to_front(&mut self, pid: ProjectId);
      pub fn set_active_terminal(&mut self, tid: TerminalId);
      pub fn close_terminal(&mut self, tid: TerminalId) -> Option<TerminalId>; // returns the new active tid
  }
  ```
- `App::active_session(&self) -> Option<&Session>`, `App::active_session_mut(&mut self) -> Option<&mut Session>`.

- [ ] **Step 1: write the failing invariant tests (TDD).**

`crates/noriba-gui/tests/state_semantics.rs`:
```rust
#![cfg(target_os = "windows")]

use noriba_gui::state::app_state::AppState;
use noriba_gui::state::project::DEFAULT_PROJECT_NAME;

#[test]
fn seeded_produces_a_default_project_with_the_general_name() {
    let (s, pid) = AppState::seeded();
    assert_eq!(s.projects.len(), 1);
    assert_eq!(s.projects[0].id, pid);
    assert_eq!(s.projects[0].name, DEFAULT_PROJECT_NAME);
    assert!(s.projects[0].is_default);
    assert_eq!(s.active_project, Some(pid));
    assert!(s.active_terminal.is_none());
}

#[test]
fn find_project_of_returns_the_owner() { /* seed 2 projects, add terminal to one, assert find */ }

#[test]
fn move_project_to_front_makes_pid_index_0() { /* … */ }

#[test]
fn move_project_to_front_is_a_noop_when_already_at_front() { /* … */ }

#[test]
fn close_terminal_transfers_active_right_first() { /* 3 terminals, close middle, active moves right */ }

#[test]
fn close_terminal_falls_back_to_left_when_no_right() { /* close last, active moves left */ }

#[test]
fn close_terminal_returns_none_when_last_terminal_closed() { /* single terminal, close, empty */ }
```

- [ ] **Step 2: run the tests, watch them fail with "cannot find `AppState`".**

- [ ] **Step 3: implement `state/app_state.rs` to pass the tests.** Add helper methods only as needed by the tests — no speculative API.

- [ ] **Step 4: green the tests.** `cargo test -p noriba-gui --test state_semantics`.

- [ ] **Step 5: swap `App::session` for `App::sessions: HashMap<TerminalId, Session>` + `App::state: AppState`.**

In `App::new`, after `session` is built, generate `TerminalId::new()`, seed the `AppState`, add the terminal spec to the seeded project, insert `(tid, session)` into `sessions`, set `state.active_terminal = Some(tid)`. Delete the standalone `session: Session` field.

Add `App::active_session(&self) -> Option<&Session>` and `active_session_mut` that read `state.active_terminal` and look up in `sessions`.

- [ ] **Step 6: route every `self.session.foo()` call site through `active_session*`.** Every existing method (`handle_key`, `paste`, `scroll_by`, `pump`, `pixel_to_cell`, `render`) becomes:
```rust
let Some(session) = self.active_session_mut() else { return /* or Ok(()) */; };
session.foo();
```
Do NOT change render behavior yet — the widget-tree pipeline lands in Task 5. This step is a mechanical refactor that preserves the "there's one active session, render it fullscreen" behavior.

- [ ] **Step 7: verify.**

```powershell
cargo test --workspace
cargo run -p noriba-gui
```
Expected: `cargo test` green (existing tests still exercise the single-active path). Running the GUI opens the same visible terminal as before Task 1.

- [ ] **Step 8: commit.**

```powershell
git add crates/noriba-gui/src/state/app_state.rs crates/noriba-gui/tests/state_semantics.rs crates/noriba-gui/src/state/mod.rs crates/noriba-gui/src/app.rs
git commit -m "feat(gui): introduce AppState + sessions HashMap alongside existing render path"
```

**Gate A** verified here: build + test green, GUI runs and looks identical to Task 0.

---

### Task 3: `LayoutEngine::build_widget_tree(&AppState) -> WidgetTree`

**Files:**
- Create: `crates/noriba-gui/src/widget_tree/mod.rs`
- Create: `crates/noriba-gui/src/widget_tree/node.rs`
- Create: `crates/noriba-gui/src/widget_tree/build.rs`
- Create: `crates/noriba-gui/tests/layout_tree.rs`
- Modify: `crates/noriba-gui/src/lib.rs` — add `pub mod widget_tree;`
- Modify: `crates/noriba-gui/src/layout.rs` — flesh out `LayoutEngine` per spec §4.1

**Interfaces produced:**
- `widget_tree::node::WidgetNode` — one variant per drawable node in spec §4.1:
  ```rust
  pub enum WidgetNode {
      Sidebar { rect: Rect, project_rows: Vec<ProjectRow> },
      Splitter { rect: Rect },
      ProjectHeaderBar { rect: Rect, project_name: Option<String>, is_default: bool },
      PreviewCarousel { rect: Rect, viewport_rect: Rect, prev_rect: Rect, next_rect: Rect,
                        cards: Vec<PreviewCardLayout>, prev_enabled: bool, next_enabled: bool },
      MainTerminalContainer { rect: Rect, active_terminal: Option<TerminalId>, session_name: Option<String> },
      Empty { rect: Rect }, // shown when active_project has no terminals
  }
  pub struct ProjectRow { pub pid: ProjectId, pub rect: Rect, pub name: String,
                          pub terminal_count: usize, pub expanded: bool,
                          pub terminals: Vec<TerminalRow> }
  pub struct TerminalRow { pub tid: TerminalId, pub rect: Rect, pub name: String, pub active: bool }
  pub struct PreviewCardLayout { pub tid: TerminalId, pub rect: Rect, pub name: String,
                                 pub active: bool }
  ```
- `widget_tree::WidgetTree { root_rect: Rect, nodes: Vec<WidgetNode> }` — nodes in draw order (Z-order back-to-front).
- `widget_tree::build::build_widget_tree(state: &AppState, viewport: Rect, cell_metrics: (f32, f32)) -> WidgetTree` — runs a taffy pass and returns the flat node list.

- [ ] **Step 1: write the failing layout tests (TDD).**

`crates/noriba-gui/tests/layout_tree.rs`:
```rust
#![cfg(target_os = "windows")]

use noriba_gui::state::app_state::AppState;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::node::WidgetNode;
// Primitive::Rect comes via the re-exported gallery Rect.
use noriba_gallery::primitives::Rect;

fn seeded_viewport() -> (AppState, Rect) {
    let (mut s, _pid) = AppState::seeded();
    s.sidebar_width = 288.0;
    (s, Rect::new(0.0, 0.0, 1280.0, 720.0))
}

#[test]
fn root_row_is_sidebar_splitter_rightside() {
    let (state, vp) = seeded_viewport();
    let tree = build_widget_tree(&state, vp, (8.0, 16.0));
    let sidebar = tree.nodes.iter().find_map(|n| match n { WidgetNode::Sidebar { rect, .. } => Some(*rect), _ => None }).unwrap();
    let splitter = tree.nodes.iter().find_map(|n| match n { WidgetNode::Splitter { rect } => Some(*rect), _ => None }).unwrap();
    assert_eq!(sidebar.width, 288.0);
    assert_eq!(splitter.x, sidebar.right());
    assert_eq!(splitter.width, 6.0);
}

#[test]
fn preview_carousel_has_fixed_140_height_below_project_header() { /* … */ }

#[test]
fn main_terminal_container_takes_remaining_vertical() { /* … */ }

#[test]
fn empty_state_replaces_all_right_side_when_no_terminals() { /* … */ }

#[test]
fn sidebar_width_change_moves_only_the_split() { /* run twice with 200 vs 500 */ }
```

- [ ] **Step 2: run the tests, watch them fail with "cannot find `build_widget_tree`".**

- [ ] **Step 3: scaffold the module + node enum + WidgetTree struct.** Empty implementations that make the tests compile but fail at runtime.

- [ ] **Step 4: fill in `layout.rs` `LayoutEngine` with the taffy tree.** Structure per spec §4.1. `LayoutEngine::compute(state, viewport)` runs `compute_layout` and returns a map from an internal `NodeId` symbol enum (`enum LayoutSlot { Sidebar, Splitter, RightSide, ProjectHeaderBar, PreviewCarousel, MainTerminalContainer }`) to a `Rect`. This keeps `layout.rs` decoupled from `widget_tree::node`.

- [ ] **Step 5: build.rs consumes `LayoutEngine::compute` and shapes each `WidgetNode` variant.** Where the layout tree needs data from `AppState` (project rows list, active terminal, preview cards, carousel visibility), read straight from state.

- [ ] **Step 6: green the tests.** `cargo test -p noriba-gui --test layout_tree`.

- [ ] **Step 7: verification suite green.**

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

- [ ] **Step 8: commit.**

```powershell
git add crates/noriba-gui/src/widget_tree crates/noriba-gui/src/layout.rs crates/noriba-gui/tests/layout_tree.rs crates/noriba-gui/src/lib.rs
git commit -m "feat(gui): build the P3 widget-tree layout via taffy per spec §4.1"
```

**Gate B** verified: tests green, no visible change.

---

### Task 4: Draw walk skeleton + shadow bake helper

**Files:**
- Create: `crates/noriba-gui/src/widget_tree/draw.rs`
- Create: `crates/noriba-gui/src/shadows.rs`
- Modify: `crates/noriba-gui/src/widget_tree/mod.rs` — add `pub mod draw;`
- Modify: `crates/noriba-gui/src/lib.rs` — add `pub mod shadows;`
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs` — split `draw` into `draw_below_body(ctx, fonts, palette, glow)` + `draw_above_body(ctx, fonts, palette)`; keep the current `draw` as a thin caller of both that inserts the `TerminalBackdrop` fake grid in between (gallery still uses it). See design note below.
- Modify: `crates/noriba-gallery/src/widgets/preview_card.rs` — same split for the same reason.
- Modify: `crates/noriba-gui/src/app.rs` — `App::new` calls `shadows::bake_all(&device)` and stores `shadows: PhaseShadows` on `App`; `App::rescale` re-bakes.

**Design note (widget chrome ↔ real-grid delegation):** P2 widgets `MainTerminalContainer::draw` and `PreviewCard::draw` internally paint `TerminalBackdrop` (a fake grid) between the header band and the border. P3 needs the *real* grid painted by `noriba_render::GridPainter`. To keep chrome invariants inside `noriba-gallery` while letting `noriba-gui` inject the real grid, we split each `draw` method into a "below-body pass" (shadow + card fill + header band) and an "above-body pass" (name pill + close button + border). The old `draw` becomes a convenience method that calls below, then `TerminalBackdrop::draw`, then above — gallery bin keeps compiling. The P3 draw walk instead calls below → `GridPainter::paint(body_rect)` → above.

**Interfaces produced:**
- `noriba_gui::shadows::PhaseShadows { level1: ElevationShadow, level2: ElevationShadow, terminal_glow: ElevationShadow }` — all baked at `Radius::Default`, sized to the widest expected rect (a `bake_default_for_rect(kind, rect)` helper handles size adjustments on rebake).
- `noriba_gui::shadows::bake_all(device: &GraphicsDevice) -> Result<PhaseShadows, DrawError>`.
- `widget_tree::draw::walk_and_draw(tree: &WidgetTree, ctx: &ID2D1DeviceContext, palette: &Palette, fonts: &FontLoader, shadows: &PhaseShadows, animations: &AnimationState, active_grid: Option<&mut GridDrawContext>) -> Result<(), DrawError>` — walks `tree.nodes` in order and dispatches each variant.
- `widget_tree::draw::GridDrawContext { painter: &mut GridPainter, session: &Session, blink_visible: bool, composition: Option<...> }` — the App-owned bundle passed into MainTerminalContainer and PreviewCard body draws.
- `noriba_gallery::widgets::main_terminal_container::MainTerminalContainer::{draw_below_body, draw_above_body}` — new public methods.
- `noriba_gallery::widgets::preview_card::PreviewCard::{draw_below_body, draw_above_body}` — new public methods.

- [ ] **Step 1: split `MainTerminalContainer::draw` in `noriba-gallery`.**

Refactor `win_impl::MainTerminalContainer::draw` into three functions:
```rust
pub fn draw_below_body(&self, ctx, fonts, palette, glow) -> Result<(), DrawError> {
    glow.draw(ctx, self.rect)?;
    RoundedRect { rect: self.rect, radius: Self::RADIUS, fill: Some((palette.terminal_bg, 1.0)), stroke: None }.draw(ctx)?;
    // header band
    crate::widgets::draw_clipped_header_band(ctx, self.rect, self.header_rect(), Self::RADIUS, palette.terminal_header)?;
    Ok(())
}
pub fn draw_above_body(&self, ctx, fonts, palette) -> Result<(), DrawError> {
    // name pill + close button + border
    …
}
pub fn draw(&self, ctx, fonts, palette, glow) -> Result<(), DrawError> {
    self.draw_below_body(ctx, fonts, palette, glow)?;
    self.backdrop().draw(ctx, fonts, palette)?;
    self.draw_above_body(ctx, fonts, palette)
}
```
Run `cargo run -p noriba-gallery` — the gallery viewer must render identically. Then `cargo test --workspace` green.

- [ ] **Step 2: same split for `PreviewCard::draw`.** Same three-function shape.

- [ ] **Step 3: `shadows.rs` module + `bake_all`.**

```rust
pub struct PhaseShadows { pub level1: ElevationShadow, pub level2: ElevationShadow, pub terminal_glow: ElevationShadow }
pub fn bake_all(device: &GraphicsDevice) -> Result<PhaseShadows, DrawError> {
    Ok(PhaseShadows {
        level1: ElevationShadow::bake(device, Elevation::Level1, Radius::Default, DEFAULT_BAKE_SIZE)?,
        level2: ElevationShadow::bake(device, Elevation::Level2, Radius::Default, DEFAULT_BAKE_SIZE)?,
        terminal_glow: ElevationShadow::bake(device, Elevation::TerminalGlow, Radius::Default, DEFAULT_BAKE_SIZE)?,
    })
}
```
Cross-check the exact P2 `ElevationShadow::bake` signature — if it takes a `&ID2D1DeviceContext` instead of `&GraphicsDevice`, borrow one via `device.create_immediate_context()` or similar (`noriba-render::GraphicsDevice` API from P2.5).

- [ ] **Step 4: wire `App::new` to bake shadows once + `App::rescale` to rebake.** Store as `App::shadows: PhaseShadows`.

- [ ] **Step 5: `widget_tree/draw.rs` — `walk_and_draw` skeleton.**

```rust
pub fn walk_and_draw(
    tree: &WidgetTree,
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    fonts: &FontLoader,
    shadows: &PhaseShadows,
    animations: &AnimationState,
    grid: Option<&mut GridDrawContext>,
) -> Result<(), DrawError> {
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { rect, project_rows } => draw_sidebar(ctx, fonts, palette, shadows, animations, *rect, project_rows)?,
            WidgetNode::Splitter { rect } => draw_splitter(ctx, palette, *rect)?,
            WidgetNode::ProjectHeaderBar { rect, project_name, is_default } => draw_project_header_bar(ctx, fonts, palette, animations, *rect, project_name.as_deref(), *is_default)?,
            WidgetNode::PreviewCarousel { rect, viewport_rect, prev_rect, next_rect, cards, prev_enabled, next_enabled } => draw_preview_carousel(ctx, fonts, palette, shadows, animations, grid.as_deref_mut(), /* … */)?,
            WidgetNode::MainTerminalContainer { rect, active_terminal, session_name } => draw_main_terminal_container(ctx, fonts, palette, shadows, animations, grid.as_deref_mut(), *rect, session_name.as_deref())?,
            WidgetNode::Empty { rect } => draw_empty_state(ctx, palette, *rect)?,
        }
    }
    Ok(())
}
```
Each `draw_<node>` helper constructs the P2 widget struct with the node's rect/name/state and calls `.draw(ctx, fonts, palette, ...)` (or `draw_below_body` + grid paint + `draw_above_body` for the two body-delegating variants).

- [ ] **Step 6: bench-style test.** Not offscreen render — just verify that a fixture `WidgetTree` walks without panic and reports its node count. `#[cfg(test)] fn walks_1_node_per_variant()` in `draw.rs`.

- [ ] **Step 7: verification suite green.**

- [ ] **Step 8: commit.**

```powershell
git add crates/noriba-gallery/src/widgets/main_terminal_container.rs crates/noriba-gallery/src/widgets/preview_card.rs crates/noriba-gui/src/shadows.rs crates/noriba-gui/src/widget_tree/draw.rs crates/noriba-gui/src/app.rs crates/noriba-gui/src/lib.rs
git commit -m "feat(gui): widget-tree draw walk + shared shadow bake, no cutover yet"
```

---

### Task 5: FIRST LIGHT — cut `App::render` over to the widget-tree pipeline

**Files:**
- Modify: `crates/noriba-gui/src/app.rs:488-573` — replace `App::render` body wholesale
- Modify: `crates/noriba-gui/src/main.rs:562-572` — drop the `warn_if_larger_than_screen` + `set_client_size` + `app.resize` bootstrap loop; window opens at a fixed friendly default and stays there
- Modify: `crates/noriba-gui/src/window.rs` — change the initial `Window::create` size to (1280, 800), plumbed via a `INITIAL_CLIENT_SIZE` constant

**Interfaces:**
- App keeps `render(&mut self) -> Result<(), AppError>` — signature unchanged.
- New: `App::resize_active_grid_to_container(&mut self, main_container_rect: Rect)` — called inside `render` to reflow the active session's grid + PTY to match the container body rect. Uses cell metrics from `self.painter.cell_size()`.

- [ ] **Step 1: read the layout, plan the new `render` body.** Sketch on paper (or a scratchpad file) the sequence: pump all → compute layout → for each session in active project, resize grid to its rect → begin frame → clear → walk_and_draw → present → swap hit-test map (Task 6 fills that).

- [ ] **Step 2: rewrite `App::render`.**

```rust
pub fn render(&mut self) -> Result<(), AppError> {
    for session in self.sessions.values_mut() { session.pump(); }
    // Sync-output gate (kept from pre-P3) — check ACTIVE session.
    if let Some(s) = self.active_session() { if s.terminal().sync_output().started_at().is_some() && !s.terminal().sync_output().watchdog_expired_at(Instant::now(), Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS)) { return Err(AppError::SyncPending); } }
    // Forward any queued host responses on the active session (DSR/CPR replies).
    if let Some(s) = self.active_session_mut() { let resp = s.drain_terminal_out(); if !resp.is_empty() { let _ = s.send(&resp); } }
    let viewport = self.viewport_rect();
    let tree = build_widget_tree(&self.state, viewport, self.painter.cell_size());
    // Resize every session in active project so its next-frame grid matches its PreviewCard's expected size — or, for the active session, matches MainTerminalContainer.
    self.resize_all_project_sessions_to_layout(&tree)?;
    let frame = self.surface.begin_frame(&self.device);
    let ctx = frame.context();
    unsafe { ctx.Clear(Some(&self.palette.canvas_bg.into())) };
    let grid_ctx = self.active_session().map(|s| GridDrawContext { painter: &mut self.painter, session: s, blink_visible: self.blink_visible, composition: self.composition.as_ref() });
    walk_and_draw(&tree, ctx, &self.palette, &self.fonts, &self.shadows, &self.animations, grid_ctx.as_mut())?;
    frame.present()?;
    self.last_tree = Some(tree); // Task 6 uses this
    Ok(())
}
```
Adjust field names (`palette`, `fonts`) — `App::new` now needs to construct a `Palette` and `FontLoader` (both from `noriba-gallery`) alongside the existing painter. If `noriba-gallery::fonts::FontLoader::new(&device)` shares the same DirectWrite factory as `GridPainter`, wire it via the shared `GraphicsDevice`; otherwise construct a second `IDWriteFactory` (documented in the fonts module).

- [ ] **Step 3: `resize_all_project_sessions_to_layout`.**

Walk `tree.nodes` for `MainTerminalContainer` (active session) + `PreviewCard`s (project sessions). For each, compute `(cols, rows)` from the body rect divided by cell metrics, and if it differs from the session's current dims call `session.resize(cols, rows)`. Debouncing: for the active session, only resize if the delta is ≥ 1 cell (avoid per-pixel spam during splitter drag; Task 11 tightens further).

- [ ] **Step 4: drop `main.rs` bootstrap loop.**

Remove:
```rust
let (client_w, client_h) = app.desired_client_size();
warn_if_larger_than_screen(client_w, client_h);
window.set_client_size(client_w, client_h);
app.resize(client_w, client_h);
```
Leave `Window::create(&format!(...), 1280, 800)` at the top. The first `WM_SIZE` (fired synchronously by CreateWindowExW) already reaches `App::resize` via `Runner::on_resize` and sizes the swap chain.

- [ ] **Step 5: run the app.**

```powershell
cargo run -p noriba-gui
```
Expected: window opens at 1280×800, sidebar visible on the left with "General" project + one auto-created terminal, PreviewCarousel visible at top with one card, MainTerminalContainer running the shell. Layout matches `~/Desktop/noriba-stitch/screen.png` at rest.

If pixels are OFF: check Palette background, shadow rendering, header-band clip. Compare against `cargo run -p noriba-gallery` (which uses the same widgets).

- [ ] **Step 6: type into the terminal, verify PTY echo works.** Keyboard still routes to the single active session via the pre-P3 path — Task 14 will wire it through `active_terminal` explicitly but for one session that path already works.

- [ ] **Step 7: verification suite.**

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- [ ] **Step 8: commit.**

```powershell
git add crates/noriba-gui/src/app.rs crates/noriba-gui/src/main.rs crates/noriba-gui/src/window.rs
git commit -m "feat(gui): first light — App::render cut over to widget-tree pipeline"
```

**⚠️ POINT OF NO RETURN.** After this commit, `git revert` is the only way back to the fixed-grid single-session UI.

---

### Task 6: Hit-test map rebuild per frame

**Files:**
- Create: `crates/noriba-gui/src/hit_test.rs`
- Create: `crates/noriba-gui/tests/hit_test.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw.rs` — each `draw_<node>` helper now emits its hit-testable sub-rects into a `HitTestMap` accumulator
- Modify: `crates/noriba-gui/src/app.rs` — `render` builds a fresh `HitTestMap`, stores it on `App`; new `App::hit_test(x, y) -> Option<WidgetId>`
- Modify: `crates/noriba-gui/src/lib.rs` — `pub mod hit_test;`

**Interfaces produced:**
- `hit_test::HitTestMap`:
  ```rust
  pub struct HitTestMap { entries: Vec<HitEntry> }
  pub struct HitEntry { pub rect: Rect, pub radius_px: f32, pub widget: WidgetId }
  impl HitTestMap {
      pub fn new() -> Self;
      pub fn push(&mut self, rect: Rect, radius_px: f32, widget: WidgetId);
      pub fn query(&self, x: f32, y: f32) -> Option<WidgetId>; // reverse-order, rounded-rect aware
      pub fn len(&self) -> usize;
  }
  ```
- Draw helpers get an extra `hits: &mut HitTestMap` param that they push into as they go.

- [ ] **Step 1: failing tests.**

`crates/noriba-gui/tests/hit_test.rs`:
```rust
#![cfg(target_os = "windows")]
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::widget_id::WidgetId;
use noriba_gallery::primitives::Rect;

#[test]
fn later_pushed_widget_wins_on_overlap() {
    let mut m = HitTestMap::new();
    m.push(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, WidgetId::Sidebar);
    m.push(Rect::new(50.0, 50.0, 100.0, 100.0), 0.0, WidgetId::MainTerminal);
    assert_eq!(m.query(75.0, 75.0), Some(WidgetId::MainTerminal));
}

#[test]
fn misses_return_none() { /* … */ }

#[test]
fn rounded_corner_rejects_corner_click_when_radius_full() { /* pill button, 40x40, radius 20 */ }

#[test]
fn rounded_corner_accepts_click_inside_the_pill_body() { /* … */ }
```

- [ ] **Step 2: implement `HitTestMap` with `hit_test_rounded_rect` from `noriba-gallery::primitives`.** `query` walks in reverse.

- [ ] **Step 3: green the unit tests.** `cargo test -p noriba-gui --test hit_test`.

- [ ] **Step 4: extend draw helpers to push hit entries.**

Every hit-testable rect goes in — Sidebar background (WidgetId::Sidebar), each ProjectRow (SidebarProject), each TerminalListItem row (TerminalListItem), Splitter, ProjectHeaderBar buttons (EditProjectButton, DeleteProjectButton, NewTerminalButton×3), PreviewCarousel prev/next, each PreviewCard + its Close, MainTerminalContainer body (MainTerminal) + close (MainTerminalClose). Order matters: parents pushed first, children later, so `query` finds the child first.

- [ ] **Step 5: `App` stores `hits: HitTestMap`, rebuilt each frame at end of `render`.** Add `App::hit_test_at(x, y) -> Option<WidgetId>`.

- [ ] **Step 6: sanity-run + verification suite.** Nothing interactive yet — `App::hit_test_at` returns values but no dispatch consumes them. Manual verification: add a debug-mode `tracing::trace!("hit: {:?}", hit)` in `Runner::on_mouse_move` (guarded behind an env var) and observe the log during motion.

- [ ] **Step 7: commit.**

```powershell
git add crates/noriba-gui/src/hit_test.rs crates/noriba-gui/tests/hit_test.rs crates/noriba-gui/src/widget_tree/draw.rs crates/noriba-gui/src/app.rs crates/noriba-gui/src/lib.rs
git commit -m "feat(gui): rebuild HitTestMap per frame during the paint walk"
```

**Gate C** verified: mockup layout on screen, typing works in the active terminal, no other interactivity.

---

### Task 7: `WidgetAction` dispatch

**Files:**
- Create: `crates/noriba-gui/src/dispatch.rs`
- Create: `crates/noriba-gui/tests/dispatch_matrix.rs`
- Modify: `crates/noriba-gui/src/lib.rs` — add `pub mod dispatch;`
- Modify: `crates/noriba-gui/src/window.rs` — add `WidgetHitReport` payload to `DispatchOp`, extend `WindowHandler` trait with `on_widget_click(&mut self, hit: WidgetHitReport)` (default: no-op) so `dispatch<H>` still monomorphises
- Modify: `crates/noriba-gui/src/main.rs` (`Runner`) — implement `on_widget_click` by querying `App::hit_test_at`, translating to `WidgetAction`, calling `App::dispatch`

**Interfaces produced:**
- `dispatch::WidgetAction` (Copy):
  ```rust
  pub enum WidgetAction {
      NewProject,
      SelectProject(ProjectId),
      ToggleProject(ProjectId),
      EditProject(ProjectId),
      DeleteProject(ProjectId),
      NewTerminal(NewTerminalShell),
      SelectTerminal(TerminalId),
      CloseTerminal(TerminalId),
      CarouselPrev,
      CarouselNext,
      StartSplitterDrag { at_x: f32 },
      MainTerminalBody { x_in_body: f32, y_in_body: f32, button: MouseButton, click_count: u32 },
  }
  pub fn widget_id_to_action(widget: WidgetId, click_ctx: &ClickCtx) -> Option<WidgetAction>;
  ```
- `App::dispatch(&mut self, action: WidgetAction)` — implements each variant. Tasks 8–13 flesh out the currently-`tracing::debug!("unimplemented: {:?}", action)` bodies.

- [ ] **Step 1: failing dispatch matrix tests.** Each row asserts one `(WidgetId, MouseButton, click_count) -> WidgetAction`. Cover every WidgetId variant.

- [ ] **Step 2: implement `widget_id_to_action` per the matrix + tests green.**

- [ ] **Step 3: extend `DispatchOp` in `window.rs`.**

Add `WidgetClick(WidgetHitReport)` variant carrying `{ x, y, button, click_count, mods, widget: WidgetId }`. Extend `WindowHandler` with `fn on_widget_click(&mut self, hit: WidgetHitReport) {}` (default empty). `dispatch<H>` shim gets a new match arm.

- [ ] **Step 4: `App::dispatch(action)` skeleton.**

`match action` with every arm calling into helpers that Tasks 8–13 will implement; for now each arm is `tracing::debug!("dispatch: {action:?} — not yet implemented")`.

- [ ] **Step 5: `Runner` wires it up.**

In `on_mouse_down`, before the existing selection path, run:
```rust
if let Some(wid) = self.app.hit_test_at(x as f32, y as f32) {
    if let Some(action) = widget_id_to_action(wid, &ClickCtx { button, click_count: self.click_count, mods }) {
        self.app.dispatch(action);
        self.invalidate();
        // MainTerminalBody still needs the selection state machine to fire —
        // pass through instead of returning.
        if !matches!(action, WidgetAction::MainTerminalBody { .. }) { return; }
    }
}
```
The MainTerminalBody exception is because selection UI still lives in the pre-P3 path; Task 14 will fold it inside `dispatch`.

- [ ] **Step 6: verification + commit.**

```powershell
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings
git add crates/noriba-gui/src/dispatch.rs crates/noriba-gui/tests/dispatch_matrix.rs crates/noriba-gui/src/window.rs crates/noriba-gui/src/main.rs crates/noriba-gui/src/app.rs crates/noriba-gui/src/lib.rs
git commit -m "feat(gui): WidgetAction dispatch skeleton wired end-to-end"
```

Runtime behaviour is still Task 6's — clicks are logged but not acted on except for the MainTerminal selection passthrough.

---

### Task 8: `set_active_terminal` + 3-way sync

**Files:**
- Modify: `crates/noriba-gui/src/state/app_state.rs` — flesh out `set_active_terminal(tid)`
- Modify: `crates/noriba-gui/src/app.rs` — implement `dispatch(SelectTerminal(tid))` + `dispatch(SelectProject(pid))`

**Interfaces produced:**
- `AppState::set_active_terminal(tid: TerminalId)` — per spec §5.2: sets `active_project` + `active_terminal`, calls `move_project_to_front`, calls `ensure_preview_visible(tid)` (added here as a stub that Task 12 will make real).
- `AppState::set_active_project(pid: ProjectId)` — MRU-front + updates `active_project`, does NOT touch `active_terminal` if the current one still belongs to `pid`.

- [ ] **Step 1: extend `state_semantics.rs` tests.**

```rust
#[test] fn set_active_terminal_updates_both_ids_and_mrus_the_owner_project() { … }
#[test] fn set_active_terminal_is_idempotent_when_already_active() { … }
#[test] fn set_active_project_leaves_terminal_active_if_still_owned() { … }
```

- [ ] **Step 2: implement `set_active_terminal` + `set_active_project`.** Green the tests.

- [ ] **Step 3: `App::dispatch(SelectTerminal(tid))` calls `self.state.set_active_terminal(tid)` + invalidate.** Same for `SelectProject`.

- [ ] **Step 4: manual smoke.** Only one terminal exists at this point — click the sidebar list item on it → nothing visible changes (already active). Click the PreviewCard → same. This proves the wiring without needing multi-terminal.

- [ ] **Step 5: commit.**

```powershell
git commit -am "feat(gui): 3-way active sync via set_active_terminal / set_active_project"
```

---

### Task 9: `NewTerminal(shell)` + `CloseTerminal(id)` + shell EOF notification

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` — new methods `spawn_terminal(shell) -> TerminalId` + `close_terminal(tid)` + `terminal_exited(tid)`
- Modify: `crates/noriba-gui/src/window.rs` — add `WM_NORIBA_TERMINAL_EXITED` (`WM_APP + 3`), extend `DispatchOp::TerminalExited(TerminalId)`, `WindowHandler::on_terminal_exited(tid)`
- Modify: `crates/noriba-gui/src/session.rs` — accept a per-terminal wake-fn variant that also posts `WM_NORIBA_TERMINAL_EXITED` on shell EOF (reader thread already knows when the read returned 0 or errored)
- Modify: `crates/noriba-gui/src/state/app_state.rs` — `close_terminal` already returns the new active tid from Task 2's tests; expose it publicly

**Interfaces produced:**
- `App::spawn_terminal(shell: NewTerminalShell) -> Result<TerminalId, AppError>` — builds `ShellChoice`, spawns via `WindowsPty::spawn_with_wake`, generates `TerminalId::new()`, pushes `TerminalSpec` into the active project, inserts `Session`, calls `set_active_terminal(new_tid)`.
- `App::close_terminal(tid)` — removes session (drops PTY, joins reader), calls `state.close_terminal(tid)` (which returns the new active tid), updates `active_terminal`.
- `App::terminal_exited(tid)` — routed from `WM_NORIBA_TERMINAL_EXITED`; same body as `close_terminal` (idempotent when already removed).

- [ ] **Step 1: TerminalId-tagged wake-fn refactor.**

`session::Session::with_wake_and_exit(pty, cols, rows, defaults, on_wake, on_exit)` where both closures take a `TerminalId` and post the right `WM_*` message. `App::spawn_terminal` builds them.

- [ ] **Step 2: implement `spawn_terminal`.** Call flow: `ShellChoice::from_new(shell)` (a new helper in `state::shell_choice`) → `PtySpec` → `WindowsPty::spawn_with_wake(..., Some(wake))` → `Session::with_defaults(...)` → insert. Assert (in debug) that a fresh `TerminalId` is unique.

- [ ] **Step 3: implement `close_terminal` + `terminal_exited`.**

- [ ] **Step 4: `App::dispatch(NewTerminal(shell))` + `dispatch(CloseTerminal(tid))`.**

- [ ] **Step 5: `Runner::on_terminal_exited(tid) { self.app.terminal_exited(tid); self.invalidate(); }`.**

- [ ] **Step 6: manual smoke.** Click `[+ PS7]` → new terminal appears + becomes active. Click a PreviewCard's `✕` → session closes, active moves. Exit the shell (`exit` in PowerShell) → terminal is culled automatically. Verify with 3 terminals across PS5 / PS7 / WSL.

- [ ] **Step 7: commit.**

```powershell
git commit -am "feat(gui): terminal CRUD — spawn, close, and reap on shell EOF"
```

---

### Task 10: MRU project reorder + `ProjectNode` expand/collapse

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` — `dispatch(ToggleProject(pid))` implementation

**Interfaces:**
- `AppState::toggle_expanded(pid: ProjectId)` — flips `pid` in `expanded_projects`.

- [ ] **Step 1: test on `AppState::toggle_expanded`.** Simple set/unset assertion.

- [ ] **Step 2: `dispatch(ToggleProject(pid))` implementation:**
```rust
self.state.toggle_expanded(pid);
self.state.set_active_project(pid); // MRU + activate
```

- [ ] **Step 3: manual smoke.** Click a project row → project moves to sidebar front + toggles expanded/collapsed. Verify Default project (General) also reorders — spec §1.3 explicitly allows it.

- [ ] **Step 4: commit.**

```powershell
git commit -am "feat(gui): project MRU reorder + expand/collapse on click"
```

---

### Task 11: Splitter drag state machine

**Files:**
- Modify: `crates/noriba-gui/src/animation.rs` — extend `AnimationState` with `splitter_drag: Option<SplitterDrag>`; `is_active` returns true while dragging
- Modify: `crates/noriba-gui/src/app.rs` — `dispatch(StartSplitterDrag { at_x })` + `on_mouse_move` + `on_mouse_up` splitter branches
- Modify: `crates/noriba-gui/src/window.rs` — new `DispatchOp::SetCursor(CursorId)` (default arrow) + `WindowHandler::on_set_cursor` (default no-op); Runner calls `SetCursor(IDC_SIZEWE)` when hovering Splitter

**Interfaces produced:**
- `animation::SplitterDrag { drag_start_x: f32, drag_start_width: f32 }`
- Splitter drag min/max/initial constants live at `AppState::SIDEBAR_MIN_PX = 200.0`, `SIDEBAR_MAX_PX = 500.0`, `SIDEBAR_INITIAL_PX = 288.0` (spec §4.4; final values recorded in Task 18 if manual QA moves them).

- [ ] **Step 1: `SplitterDrag` variant + `is_active` reflect it.** Test.

- [ ] **Step 2: `dispatch(StartSplitterDrag)` + on-move handler.**

`on_mouse_move` (in `main.rs`) checks `if self.app.is_splitter_dragging() { self.app.drag_splitter_to(x); self.invalidate(); }` before the existing selection-drag branch.

- [ ] **Step 3: `on_mouse_up` clears the drag.**

- [ ] **Step 4: cursor override.**

`Runner::on_mouse_move`: if not dragging and `App::hit_test_at(x, y) == Some(WidgetId::Splitter)`, `SetCursor(IDC_SIZEWE)`. Reset to arrow when leaving Splitter.

- [ ] **Step 5: manual smoke.** Drag splitter left / right — sidebar_width follows clamped to 200-500. Cursor changes over the splitter. Preview + Main resize accordingly (Task 5's resize-to-container loop already reacts to sidebar_width changes).

- [ ] **Step 6: record final values in an inline comment referencing spec §8 #3** if 200/500/288 turn out unusable during smoke.

- [ ] **Step 7: commit.**

```powershell
git commit -am "feat(gui): splitter drag state machine with cursor + min/max clamp"
```

---

### Task 12: `PreviewCarousel` — scroll offset + auto-scroll + N-card render

**Files:**
- Modify: `crates/noriba-gui/src/state/app_state.rs` — `ensure_preview_visible(tid)` real body, `carousel_prev` / `carousel_next` primitives
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` — emit one `PreviewCardLayout` per terminal in active project, compute `visible_count` via spec §4.3 formula, set `prev_enabled` / `next_enabled`
- Modify: `crates/noriba-gui/src/widget_tree/draw.rs` — for each `PreviewCardLayout` call `PreviewCard::draw_below_body` → `GridPainter::paint` on the body rect scaled via `SetTransform` → `PreviewCard::draw_above_body`; skip cards whose rect is outside the carousel viewport clip
- Modify: `crates/noriba-gui/src/app.rs` — `dispatch(CarouselPrev|Next)` implementations

**Interfaces produced:**
- `AppState::ensure_preview_visible(&mut self, tid: TerminalId)` — computes visible_count from cached `preview_visible_count: usize` (set by build.rs each frame), adjusts `preview_scroll_offset` so `tid`'s index is in `[offset, offset + visible_count)`.
- `AppState::preview_visible_count` field added, mutated by `build_widget_tree` before layout consumers read it.

- [ ] **Step 1: `state_semantics.rs` tests for `ensure_preview_visible`.** Cover: active already visible (no-op), active off right (shift right), active off left (shift left), fewer terminals than visible_count (offset clamps to 0).

- [ ] **Step 2: implement `ensure_preview_visible` + `carousel_prev` / `carousel_next`.** Green tests.

- [ ] **Step 3: `build.rs` computes `visible_count` per spec §4.3.**

```rust
let card_w = main.width * (card_h - card_header) / (main.height - main_header);
let visible_count = ((viewport_w + gap) / (card_w + gap)).floor() as usize;
```
Also sets `prev_enabled = offset > 0`, `next_enabled = offset + visible_count < sessions.len()`.

- [ ] **Step 4: draw.rs — draw every visible card with real scaled grid.**

Iterate `PreviewCardLayout`s whose rect intersects the carousel viewport. For each: `PreviewCard::draw_below_body(ctx, ...)`, then `GridPainter::paint` with a `PushTransform(scale)` at (card.body.x, card.body.y), then `PreviewCard::draw_above_body`. The active card also draws the gradient bar (Task 13 activates the fade animation).

- [ ] **Step 5: `App::dispatch(CarouselPrev)` = `self.state.carousel_prev()` + invalidate.** Same for Next.

- [ ] **Step 6: manual smoke.** Spawn 6-8 terminals. Verify only `visible_count` cards fit. Click `>` to scroll. Auto-scroll: click a PreviewCard that's off-screen via the sidebar (with active-sync). Verify buttons disable at edges.

- [ ] **Step 7: commit.**

```powershell
git commit -am "feat(gui): preview carousel — offset, auto-scroll, N-card scaled render"
```

---

### Task 13: Animations — hover fade + gradient bar

**Files:**
- Modify: `crates/noriba-gui/src/animation.rs` — extend `AnimationState` with `hovers: HashMap<WidgetId, HoverFade>` and `gradient_bars: HashMap<TerminalId, GradientBarAnim>`; `is_active` OR them together; `tick(now)` interpolates all
- Modify: `crates/noriba-gui/src/widget_tree/draw.rs` — each widget's draw reads its animation value (`animations.hover(wid).map(|h| h.value()).unwrap_or(0.0)`) and applies it (e.g. blending the hover overlay)
- Modify: `crates/noriba-gui/src/main.rs` — `Runner::on_mouse_move` computes `hover_widget = App::hit_test_at`, and if it changed, calls `App::on_hover_change(prev, next)` which starts fades in `AnimationState`
- Modify: `crates/noriba-gui/src/app.rs` — `on_hover_change`, `set_active_terminal` also starts a GradientBarAnim for the new active + fades out the old

**Interfaces produced:**
- `animation::HoverFade` — already exists in `noriba_gallery::primitives::interaction_state`. Reuse as `HoverFade { started_at: Instant, dir: FadeDir }` + `value(now) -> f32` (0..1, 100ms ease-in).
- `animation::GradientBarAnim { started_at: Instant, dir: FadeDir }`.

- [ ] **Step 1: `AnimationState` grows the two maps; `is_active` returns true when any entry is still animating.**

- [ ] **Step 2: `Runner::on_mouse_move` calls `App::on_hover_change(prev, next)`.**

`App::on_hover_change(prev: Option<WidgetId>, next: Option<WidgetId>)`:
- If prev != next: start fade-out on prev, fade-in on next.
- `AnimationState::tick_wake()` (a new method that posts `WM_NORIBA_ANIM_TICK` from wnd_proc thread) if `is_active` transitioned false → true.

- [ ] **Step 3: draw helpers read hover value.** `PillButton::with_state(state.with_hover_value(v))` — the `noriba_gallery::primitives::interaction_state::InteractionState` already carries a `HoverFade` sub-state, so P3 just passes the interpolated value in.

- [ ] **Step 4: gradient bar on active preview.** `set_active_terminal(new)` starts GradientBarAnim on `new` and fade-out on `old` (if any). Draw helper reads the value and modulates the bar's alpha.

- [ ] **Step 5: manual smoke.** Hover a button → 100ms fade in. Move away → fade out. Click a different preview → old bar fades out, new bar fades in.

- [ ] **Step 6: verification + commit.**

```powershell
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings
git commit -am "feat(gui): hover fade + gradient bar animations via AnimationState"
```

**Gate D** verified: full mockup interactivity.

---

### Task 14: Route keyboard / IME / wheel to `active_terminal`

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` — every `handle_key` / `paste` / `handle_mouse_*` / `on_ime_*` explicitly routes through `active_session_mut()` (already true after Task 2 refactor, but this task validates the empty-state no-op semantics and folds MainTerminalBody selection into `dispatch`)
- Modify: `crates/noriba-gui/src/main.rs` — `Runner::on_mouse_down` drops the special MainTerminalBody passthrough — the selection state machine moves into `App::dispatch(MainTerminalBody { … })`

- [ ] **Step 1: fold selection UI into `dispatch`.**

`App::dispatch(MainTerminalBody { x_in_body, y_in_body, button, click_count })` runs:
```rust
if let Some(session) = self.active_session_mut() {
    // route (selection vs pty mouse tracking) — reuse route_mouse_pure
    // begin_selection with mode_for_click_count for left-button selection path
}
```

- [ ] **Step 2: empty-state guard.**

`if self.state.active_terminal.is_none() { return; }` at the top of `handle_key`, `paste`, wheel, IME start/composition/end/result. Prevents crashes when the last terminal is closed and the user keeps typing.

- [ ] **Step 3: manual smoke.** Type in each of 3 terminals, switching active between keystrokes. Copy/paste (Ctrl+Shift+C / V) between them. IME preedit + commit in the active terminal only. Close all terminals, type — nothing crashes.

- [ ] **Step 4: verification + commit.**

```powershell
cargo test --workspace
git commit -am "feat(gui): route all input through active_terminal, empty-state guarded"
```

---

### Task 15: Name auto-update via `Terminal::title` observation

**Files:**
- Modify: `crates/noriba-gui/src/session.rs` — add `observed_title(&self) -> Option<&str>` (thin wrapper on `Terminal::title`)
- Modify: `crates/noriba-gui/src/app.rs` — after the pump loop in `render`, walk `sessions.iter()` × `state.projects[*].terminals.iter_mut()` and copy any changed title into `TerminalSpec.name`

**Interfaces produced:**
- `Session::observed_title(&self) -> Option<&str>`

- [ ] **Step 1: `observed_title` method + trivial test in `session.rs`.**

- [ ] **Step 2: `App::sync_terminal_names(&mut self)` helper.**

Walks the two vectors carefully (`self.sessions` borrow vs `self.state.projects` mutable borrow — use split-borrow: iterate projects with `&mut self.state`, session lookup via `&self.sessions`).

- [ ] **Step 3: call it at the end of `render`, after pump.**

- [ ] **Step 4: manual smoke.** Run `title myshell` in PowerShell (which emits OSC 0). Sidebar terminal list item + PreviewCard label + MainTerminalContainer name pill all update within one frame.

- [ ] **Step 5: commit.**

```powershell
git commit -am "feat(gui): copy live Terminal::title into TerminalSpec.name each frame"
```

**Gate E** verified: full mockup interactivity + full v0.2.1 preserved behaviour.

---

### Task 16: Drop fixed-grid remnants + dead code sweep

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` — delete `App::cols`, `App::rows`, `App::desired_client_size`, `resize_decision`, `resize_semantics_tests`, `pixel_to_cell_math` (now lives inside MainTerminalContainer body dispatch)
- Modify: `crates/noriba-gui/src/main.rs` — delete `warn_if_larger_than_screen`, keep `SetProcessDpiAwarenessContext` and panic hook
- Modify: `crates/noriba-gui/src/cli.rs` — rewrite HELP_TEXT for `--cols` / `--rows` to describe "initial size hint" semantics
- Modify: `crates/noriba-gui/src/session.rs` — `Session::resize` is now on the hot path (called from `resize_all_project_sessions_to_layout`) — remove the `#[allow(dead_code)]` and ensure the debounce (Task 5) prevents thrash

- [ ] **Step 1: mechanical delete.** Follow the compiler — remove everything the workspace no longer references. Every `#[allow(dead_code)]` in `app.rs` re-evaluated: if the reason string mentions "P3", it's likely resolved now.

- [ ] **Step 2: update `cli.rs` HELP_TEXT.**

```
--cols N        Initial suggested grid columns for the first terminal.
                After that, terminals resize to fit their container.
--rows N        Initial suggested grid rows for the first terminal.
                After that, terminals resize to fit their container.
```

- [ ] **Step 3: full clippy sweep.** `cargo clippy --workspace --all-targets -- -D warnings`. Fix everything.

- [ ] **Step 4: update module-level docs.** `app.rs` header block: describe the new pipeline succinctly (`AppState` + widget tree + hit-test + dispatch). `session.rs` doc: note it's now one of N.

- [ ] **Step 5: commit.**

```powershell
git commit -am "refactor(gui): drop fixed-grid remnants after P3 cutover"
```

---

### Task 17: Manual QA sheet `docs/manual-qa-v0.3.0.md`

**Files:**
- Create: `docs/manual-qa-v0.3.0.md`

Follow the P0 / P1 / P2 / P2.5 QA sheet style (bulleted pass/fail with a notes column). Sections:

1. **Cold-start pixel check** — open the app, snapshot with Win+PrintScreen, diff visually against `~/Desktop/noriba-stitch/screen.png`. Verify: canvas bg, sidebar shadow (Level 1 teal ambient), pill button shape, terminal card 20px radius, MainTerminalContainer glow.
2. **3-way active sync walk** — click each of the three zones (sidebar row, preview card, main terminal body → focus stays main because that's spec §5.4); active state updates in all three.
3. **Terminal CRUD** — spawn one PS5, one PS7, one WSL terminal. Verify all 3 run their shell prompts. Close each via PreviewCard `✕`. Close via shell `exit`. All eight combinations green.
4. **Project MRU** — with 3 projects populated, click each project row in succession, verify sidebar reorders to front. Default project (General) reorders too.
5. **Splitter drag** — drag left to 200px, right to 500px, verify clamp. Cursor becomes col-resize when hovering. Preview + Main reflow live during drag.
6. **PreviewCarousel** — with 8+ terminals, verify `visible_count` matches spec §4.3 for the current window size. Click `>` scrolls one card. Auto-scroll: click a sidebar list item for an off-screen preview → carousel scrolls to it. `<` / `>` disable at edges.
7. **Hover fade + gradient bar** — hover PillButtons, IconButtons; verify 100ms fade in / out. Switch active preview and verify the gradient bar smoothly transfers.
8. **IME regression (ATOK / MS-IME / Google IME)** — preedit visible at cursor, commit works, candidate popup anchored, ATOK's `IMR_QUERYCHARPOSITION` + `IMR_DOCUMENTFEED` (推測変換) still produce sensible predictions. Test in each of PS5 / PS7 / WSL.
9. **Keyboard** — Ctrl+Shift+V paste, Ctrl+Shift+C copy, Shift+PageUp / PageDown scrollback all still work on the active terminal.
10. **Mouse selection** — character / word / line select via 1/2/3 clicks. Selection copy path works.
11. **Zoom + DPI** — CLI `--zoom 1.5`, verify layout scales. Drag window between 100% and 150% monitors, verify smooth transition with no rendering artefacts (P2.5 outcome preserved).
12. **Empty state** — close every terminal in every project. Right side shows empty state (canvas bg only). Type — no crash.

Each section: pass / fail box, notes field, screenshot placeholder.

Also add a "Known deferrals" list at the bottom referencing spec §11.2 backlog + Open Item #7 (preview N > 10 performance).

- [ ] **Step 1: write the doc.**

- [ ] **Step 2: walk it against the running app.** Fill in every check. Any red → open a fix task on the same branch, iterate. Do not proceed to Task 18 until every check is green.

- [ ] **Step 3: commit.**

```powershell
git commit -am "docs(qa): P3 (v0.3.0) manual QA sheet"
```

---

### Task 18: Spec + docs + `CLAUDE.md`; local merge; `v0.3.0` tag

**Files:**
- Modify: `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — §7.1 P3 row → 完了 + link QA doc; §8 #3 record final splitter values; §8 #5 record `"General"`
- Modify: `docs/superpowers/specs/2026-09-05-noriba-design.md` — §11 roadmap: v0.3.0 done, v0.3.1 / v0.3.2 carried forward
- Modify: `CLAUDE.md` — rewrite "Runtime data flow" section for the new pipeline; update "When adding a shell backend" to point at `state::shell_choice` + `dispatch::NewTerminal(shell)`; bump the version line at the top to v0.3.0 with a one-sentence mission update if warranted

- [ ] **Step 1: spec + roadmap edits.** Cross-check by reading both files end-to-end after editing.

- [ ] **Step 2: `CLAUDE.md` rewrite.** Keep the file lean — describe the actual current pipeline (which is now widget-tree based), not the P0 scaffold intermediary.

- [ ] **Step 3: verification suite one more time.**

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
cargo run -p noriba-gui   # smoke — opens, works
cargo run -p noriba-gallery  # smoke — gallery still works
```

- [ ] **Step 4: local merge.**

```powershell
git switch main
git merge --no-ff feature/ui-reset-p3-composition -m "Merge branch 'feature/ui-reset-p3-composition' — Phase 3 app composition complete (v0.3.0)"
git tag -a v0.3.0 -m "Phase 3: mockup UI live — Sidebar + PreviewCarousel + MainTerminal, N sessions, 3-way sync, splitter, animations"
```

- [ ] **Step 5: DO NOT PUSH.** Report the merge + tag to 洋一郎さん; wait for the explicit "push please" before any `git push` (memory: `feature_feature_branch_workflow`).

**Gate F (= P3 acceptance):** Manual QA green, spec + `CLAUDE.md` current, `main` carries an annotated `v0.3.0` tag, branch merged, no remote push. Phase 3 done. 🎉

---

## Self-review checklist

Run before opening the plan for review.

- [ ] Spec §3.2 (13 widgets) — all consumed via `noriba_gallery::widgets` in Tasks 4, 5, 12, 13
- [ ] Spec §4.1 (taffy tree) — Task 3
- [ ] Spec §4.2 (WM_PAINT pipeline) — Task 5 (main cutover) + Task 6 (hit-test) + Task 12 (per-session pump + N-card render) + Task 13 (animations tick)
- [ ] Spec §4.3 (PreviewCarousel mechanics) — Task 12
- [ ] Spec §4.4 (Splitter drag) — Task 11
- [ ] Spec §4.5 (animation tick thread) — Task 13 (reuses P0 scaffold)
- [ ] Spec §5.1 (data model) — Tasks 1, 2
- [ ] Spec §5.2 (single active state, 3-way sync) — Task 8
- [ ] Spec §5.3 (mouse event routing) — Task 7
- [ ] Spec §5.4 (IME routing) — Task 14
- [ ] Spec §5.5 (Terminal lifecycle) — Task 9
- [ ] Spec §5.6 (name/cwd auto-update) — Task 15 (name only; cwd is P5)
- [ ] Spec §5.7 (animation state) — Task 13
- [ ] Spec §6 (design tokens) — enforced globally, no P3 change (P1+P2 already own tokens)
- [ ] Spec §7.1 P3 row (branch + deliverable + acceptance) — Tasks 17, 18
- [ ] Spec §8 Open Items #3 (splitter feel) + #5 (default project name) — Task 18 records resolutions
- [ ] Design Decision 1 (grid sizing model) — Task 5 + Task 16
- [ ] Design Decision 2 (default project name = `"General"`) — Task 1 + Task 18
- [ ] Placeholder scan — no TBD / TODO / "similar to Task N" strings in the detail blocks (filled in post-review)
- [ ] Type consistency — WidgetId / WidgetAction / ProjectId / TerminalId names identical across tasks

---

