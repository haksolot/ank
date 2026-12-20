---
id: LOG-2ffa2a4594a2
type: log
title: "Windows after the fix, PR #905 run 50624587763 (commit 8e9eca74, fix bc7fa1d3: job object assigned"
created: 2026-12-20T12:52:28Z
author: claude-code/opus-5.5+task-35b2-verifier-tree
scope:
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/src/done.rs
  - crates/ank-cli/tests/cli.rs
about: TASK-35b2c8095410
seq: 3
schema: 4
version: 1
---

 at spawn, TerminateJobObject on stop or timeout, taskkill /T only as the fallback), windows-latest job 156209632707, temporary step 'verifier tree x20': a_failing_verifier_answers_as_it_would_sequentially_and_leaves_nothing_running run alone 20 times in a row, 20 PASS, 0 FAIL (14.2s to 16.0s each), against 4 failures of 20 on run 50622311295 before the fix; a_stopped_verifier_takes_the_child_that_outlived_its_shell_with_it 20 PASS (3.2s to 4.1s). Same run, full suite on windows-latest: 1849 tests run, 1849 passed. ubuntu-latest and macos-latest legs green on the same run, new test included. Temporary CI step reverted in the next commit.
