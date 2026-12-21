---
id: TASK-b0f279b3de88
type: task
slug: a-read-verb-reads-refs-ank-head-and-origin-head
title: A read verb reads refs/ank, HEAD and origin/HEAD from git's ref files, and asks git on reftable or any name it does not resolve itself
created: 2026-12-21T09:03:45Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-032a158c2010]
done_criteria: |
  Through the binary, on a warm repository, GIT_TRACE at an absolute path counts, against the commit the task's log names as base, one git process fewer on show <id>, four on status and two on context and find <word>, and those verbs print the same bytes and exit the same as before on this repository, on a worktree of it, and on repositories the tests build with: every ref under refs/ank/ packed, every one loose, both at once with the loose one newer, an unborn HEAD, a detached HEAD, origin/HEAD absent. A repository using reftable or extensions.refStorage, and any name carrying ^, ~ or :, or matching a tag, is answered by git exactly as before, each case a test counting the git process it starts. No write path changes.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@f6807bc
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/891c41ff8854@48780d3
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-032a-git-cache
  - type: test
    ref: local/86e3b436c747@48780d3
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-032a-git-cache
  - type: test
    ref: local/bf427afa6f4e@48780d3
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-032a-git-cache
  - type: test
    ref: local/3460ad584a80@f6807bc
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: test-ank-mcp@648ee2a9122f
    via: verifier
  - type: test
    ref: local/20ab3fd12dc7@f6807bc
    tree: scope/8a0b7792d085
    criteria: 3c65db5a5e95
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Implements the ref half of ADR-f51124ed593d (proposed: land after Sean ratifies). Blocked by TASK-032a158c2010 because both edit git.rs. Prototype numbers in LOG-40c2937484f7; the prototype's fallbacks (reftable, unborn HEAD, worktrees) were not exercised there, which is why the criterion names each.
