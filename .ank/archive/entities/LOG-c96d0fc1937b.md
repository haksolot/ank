---
id: LOG-c96d0fc1937b
type: log
title: "Fix: reject takes the ref back when store.write fails, CAS-deleting it on origin (lease = this tag)"
created: 2026-12-20T12:44:19Z
author: claude-code/opus-5.5+task-62a6-reject-write
scope:
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/tests/reject.rs
about: TASK-62a6758a7c1b
seq: 2
schema: 4
version: 1
---

 then locally, and returns the write's error (exit 3); if the origin delete fails it exits 9 naming the push that removes it. Measured with $TMPDIR/repro/run.sh, GIT_TRACE at an absolute path, before (e0c726de) vs after: failure path first reject exit 3 both; ref local+origin before, none after; second reject exit 7 before, exit 0 after; git processes 18 -> 23, pushes 1 -> 2 (the CAS delete). Success path (no hook) 18 -> 18 git processes. Regression test reject::a_write_that_fails_after_the_push_keeps_no_ref_and_a_retry_rejects seen red on the unfixed code (local ref fb8bd243 left), green after; all 10 reject tests green. Run on Linux only; the failure is a version conflict made by a sh pre-receive hook, so no permission semantics differ by platform, but macOS/Windows not run here. The origin-delete-fails branch has no test.
