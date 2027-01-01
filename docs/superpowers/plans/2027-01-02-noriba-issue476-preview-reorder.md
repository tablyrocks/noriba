# Preview Card Reorder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users reorder the terminals of a project by dragging their preview cards, or with View > Move Terminal Left / Right.

**Architecture:** `AppState::move_terminal` is the only writer of a new terminal order. `App` holds a `PreviewDrag` while the button is down; nothing saved changes until the drop. The gallery's `PreviewRow` is the only source of the card, slot and floating card geometry; the widget tree carries it, so the draw and the drop use the same row.

**Tech Stack:** Rust; `noriba-gallery` (geometry, drawing), `noriba-gui` (state, input, menus).

**Spec:** [`docs/superpowers/specs/2027-01-02-noriba-issue476-preview-reorder-design.md`](../specs/2027-01-02-noriba-issue476-preview-reorder-design.md)

**Security Review:** Not Required

## Global Constraints

- Windows 10/11 and macOS Apple Silicon: `cargo check-win` and `cargo check-mac` pass without warnings.
- Single-line English commit messages and English comments; files stay near 1,000 lines (#77). `app/input/router.rs` (989) gets call sites only.
- Hermetic tests only. No shortcut is added.
- Pushing and the pull request wait for the maintainer's word, so no draft PR is opened at Task 1.

## Tasks

- [ ] **1. Gallery.** New `widgets/preview_row.rs` (`PreviewRow`, `PreviewDragView`: `card_rect`, `drop_slot`, `drop_moves`, `line_rect`, `floating_x`, drawing of the veil and the line). `PreviewCarousel::row`, `with_movable`, `with_drag`. Tests in `preview_row.rs`; a sample in `viewer/widget_sections.rs`.
- [ ] **2. State.** `move_terminal`, `move_terminal_by`, `can_move_terminal_by` in `state/app_state_order.rs`; `App::move_terminal`, `App::move_active_terminal` in `app/project_order.rs`. Tests for both ends, unknown ids, the untouched active terminal, MRU and `display_order_rev`, and a workspace round trip.
- [ ] **3. Tree and drawing.** `row` and `drag` on `WidgetNode::PreviewCarousel`, `WidgetTree::set_preview_drag`, badges and the card image plan include the floating card, drawing in `draw/preview.rs`.
- [ ] **4. Input.** New `app/input/preview_drag.rs`: press, move, release, cancel, view and auto-scroll (`DeadlineKind::PreviewAutoScroll`). Call sites in the router, `push_modal`, `toggle_sidebar`, `toggle_previews`, `set_window_focus`, the tooltip and `render`. Tests in `app/tests/preview_drag.rs`.
- [ ] **5. Menu.** `MoveTerminalLeft` (17) and `MoveTerminalRight` (18) after Next Terminal on Windows and macOS.
- [ ] **6. Documents.** README, `.agents/rules/invariants.md`, `docs/qa/*.toml`; `cargo xtask qa lint`.
- [ ] **7. Verification.** `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`, `cargo test --workspace`. Look task for a person: run with `NORIBA_DEV_PROFILE=<absolute folder>`, open five terminals, drag a card to another place, to each edge and back, press Esc during a drag, and click a card; expect the line, the dimmed source, the scrolling, the unchanged active terminal, and a plain selection on a click.
