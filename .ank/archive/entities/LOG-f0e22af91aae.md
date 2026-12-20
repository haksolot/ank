---
id: LOG-f0e22af91aae
type: log
title: Measured. Git processes of recall, GIT_TRACE at an absolute path, before (main 5194d174) and after,
created: 2026-12-20T15:30:42Z
author: claude-code/opus-5.5+task-8f92-index-links
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/**
about: TASK-8f92c1fc9a86
seq: 2
schema: 4
version: 1
---

 warm index: this repo 6 and 6 plain, 6 and 6 with --peers (no peer declared); a fixture declaring one peer, 3 and 3 plain, 4 and 4 with --peers, twice each in alternating order (a first cold run of the old binary counted 5, not repeated). Links are read from the indexes already open, the peer's in-memory one kept for the verb, so no process is added. SQLite steps of a cold rebuild through ANK_INDEX_STEPS: with two edges per task (blocked_by and a prose cite), 218925 at 1000 tasks and 437925 at 2000, ratio 2.000, two runs at 1000 equal; the existing cli.rs test, 253500 at 1500 and 507000 at 3000, ratio 2.000. This corpus, cold find: 181260 steps before, 273166 after, for 1140 rows and 2722 edges (cites 1972 of which 1387 resolve to an indexed row, blocked_by 317, about 268, references 79, supersedes 44, amends 42). Goldens reblessed: recall.json gained results[].retired and related, help.json gained 13 recall fields and 2 notes, nothing lost or renamed, checked by parsed JSON.
