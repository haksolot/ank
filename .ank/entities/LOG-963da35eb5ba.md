---
id: LOG-963da35eb5ba
type: log
title: Measured, GIT_TRACE at an absolute path, warm, bench/git-cost/measure.py --rev 451431ed on a clone
created: 2026-12-21T12:55:15Z
author: claude-code/opus-5.5+task-032a-git-cache
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/env.rs
  - crates/ank-contract/tests/environment_page.rs
  - docs/environment.md
about: TASK-032a158c2010
seq: 5
schema: 4
version: 1
---

 of this repository, base binary built at 451431ed against this branch's binary; then the same nine verbs in a worktree of that clone (git worktree add), counted by one traced run after a warming one. Git processes, base -> new, clone | worktree: status 8->6 | 8->6, context 5->3 | 5->3, context <path> 5->3, show <id> 4->2 | 4->2, show <id> <id> 6->4, find <word> 6->4 | 6->4, recall 4->2 | 4->2, log <id> 2->0 | 2->0, scope <path> 5->3 | 5->3, graph 4->2 | 4->2, check 24->22 | 24->22. Every verb removes exactly git version and rev-parse --path-format=absolute --git-dir --git-common-dir --show-toplevel. Bytes: 15 invocations (the nine verbs, context <path>, show <id> <id>, status --json, find --json, check --json, status --quiet) run by the base binary, then the new one cold, then warm, in the clone and in the worktree: stdout, stderr and exit identical in all 30, 0 differences. Git children's summed peak RSS on show <id> 18884 -> 10592 KB.
