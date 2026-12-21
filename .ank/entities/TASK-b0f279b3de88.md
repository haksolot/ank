---
id: TASK-b0f279b3de88
type: task
slug: a-read-verb-reads-refs-ank-head-and-origin-head
title: A read verb reads refs/ank, HEAD and origin/HEAD from git's ref files, and asks git on reftable or any name it does not resolve itself
created: 2026-12-21T09:03:45Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-032a158c2010]
done_criteria: |
  Through the binary, on a warm repository, GIT_TRACE at an absolute path counts, against the commit the task's log names as base, one git process fewer on show <id>, four on status and two on context and find <word>, and those verbs print the same bytes and exit the same as before on this repository, on a worktree of it, and on repositories the tests build with: every ref under refs/ank/ packed, every one loose, both at once with the loose one newer, an unborn HEAD, a detached HEAD, origin/HEAD absent. A repository using reftable or extensions.refStorage, and any name carrying ^, ~ or :, or matching a tag, is answered by git exactly as before, each case a test counting the git process it starts. No write path changes.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 2
---

Implements the ref half of ADR-f51124ed593d (proposed: land after Sean ratifies). Blocked by TASK-032a158c2010 because both edit git.rs. Prototype numbers in LOG-40c2937484f7; the prototype's fallbacks (reftable, unborn HEAD, worktrees) were not exercised there, which is why the criterion names each.
