# SDD Unattended Answers
- privacy_mode: non-work
- engine: claude
- stale_catalog: abort
- scratch_ignore: abort
- stall_retries: 1
- finish: pr

<!--
Fixed answers for noriba, passed to noriba-subagent-driven-development with --unattended.
noriba is open source, so non-work. The engine is claude because a run on agy alone ran out of quota in the middle of a review (2026-11-30).
A stale Model Catalog aborts: refresh the catalog in its own change, then start the autopilot again.
-->
