---
id: TASK-505bf37add4f
type: task
slug: the-process-that-starts-the-agent-releases-its-c
title: The process that starts the agent releases its claim when the agent ends without closing
created: 2026-12-30T18:11:55Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/run.rs
  - crates/ank-cli/src/claim.rs
  - crates/ank-cli/tests/run_release.rs
blocked_by: [TASK-6524f1cbb163]
done_criteria: |
  Through the binary with a stub agent: an agent that exits holding its claim, whatever its exit code, leaves the task open, with a log entry by the worker's identity giving the exit code and the branch where the work is; one that ran ank done or ank release first is left alone; one whose claim lapsed and was taken by another identity leaves that claim untouched; uncommitted files stay in the worktree and are named in the entry; and an agent still running never has its claim renewed by its parent, shown by reading the expiry before and after a wait.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-6690be9065d3. The case where another identity took the claim is the one of #863; PR #882 proposes a fix for done and should be read first.
