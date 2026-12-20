---
id: LOG-ee25a3a1578d
type: log
title: "Windows, PR #905 run 50622311295 (test-only commit d1610c73, no fix, temporary step: both tests"
created: 2026-12-20T12:22:41Z
author: claude-code/opus-5.5+task-35b2-verifier-tree
scope:
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/src/done.rs
  - crates/ank-cli/tests/cli.rs
about: TASK-35b2c8095410
seq: 2
schema: 4
version: 1
---

 alone x20 on windows-latest): failed 4 of 20 iterations, every failure in the old test a_failing_verifier_answers_as_it_would_sequentially_and_leaves_nothing_running, 'ank exited (exit code: 5) but its pipes stayed open' after 120s (iteration 5: case 'sleep 0.3; exit 3'; iterations 6, 16, 19: case 'sleep 30' timeout 1s). The new orphan test passed 20 of 20. Refuted: an orphan whose parent exited is not what taskkill /T misses on Windows (it was killed every time, the stop landing after the tree had settled). Surviving hypothesis: the stop lands within ~1s of the heartbeat starting, while the MSYS shell is still forking, and a process created during or after taskkill's snapshot escapes the walk and keeps ank's inherited std handles; a job object takes a process at its creation. Fix bc7fa1d3 pushed next to measure it on the same x20 step.
