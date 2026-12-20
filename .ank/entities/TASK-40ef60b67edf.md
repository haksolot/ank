---
id: TASK-40ef60b67edf
type: task
slug: an-argument-that-is-not-valid-unicode-is-refused
title: An argument that is not valid Unicode is refused with a documented exit code, and never a panic
created: 2026-12-10T05:51:08Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - crates/ank-cli/src/main.rs
  - crates/ank-cli/tests/main.rs
blocked_by: []
done_criteria: |
  On Linux and macOS, a test through the binary passes an argument holding the byte 0xff to a verb and sees a documented exit code and a one-line refusal on stderr, never exit 101 and never a panic message; the log of this task records what the binary did before the change, measured by invoking the built binary directly and not through a shim.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
schema: 4
version: 2
---

First half of #873, found by reading: crates/ank-cli/src/main.rs:58 collects std::env::args(), which panics on an argument that is not Unicode. Not reproduced on 2026-12-10: ank context $'\xff' through the mise shim on Linux exited 0 on 0.9.5, so either the shim rewrites the argument or the report is wrong. Measure on the binary itself first.
