# Task 1 Report
- Added `LogicalLine { cells, fill_bg }` and `is_fill_blank` in ops.rs; reflow_screen_to_cols now trims trailing uniform-bg blanks into `fill_bg`; cursor clamp uses `cells.len()`.
- reflow_lines now takes `&[LogicalLine]`. To satisfy `-D warnings` (dead `fill_bg`) without allow(dead_code), the empty-line branch already pads the blank row with `fill_bg` (pulled forward from Task 2 step 3).
- Consequently updated `bce::reflow_keeps_coloured_blanks`: cols 10..20 now expect Indexed(4) (the Task 2 expectation).
- Tests (TDD, red first): 3 new in tests/reflow.rs (trim, mid-line coloured blank kept, styled blank not fill).
- Verification: cargo test -p noriba-terminal 469 pass; cargo check-win and check-mac clean.
- Task 2 remaining: pad last chunk of non-empty lines with fill_bg.
