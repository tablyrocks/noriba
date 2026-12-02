# SDD Unattended Answers
- privacy_mode: non-work
- engine: <engine>
- stale_catalog: abort
- scratch_ignore: abort
- stall_retries: 1
- finish: pr

<!--
Fixed answers for noriba, passed to noriba-subagent-driven-development with --unattended.
noriba is open source, so non-work. `<engine>` is filled in by the autopilot for each run (`--engine`, or the CLI the run was started from). Choosing agy: a run on agy alone ran out of quota in the middle of a review (2026-11-30); when the engine's quota runs out, SDD aborts and the run stops as case C, and nothing switches to another engine.
A stale Model Catalog aborts: refresh the catalog in its own change, then start the autopilot again.
-->
