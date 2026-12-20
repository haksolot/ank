---
id: TASK-8b46b41ff47b
type: task
slug: every-row-of-find-json-carries-a-revision-that-c
title: Every row of find --json carries a revision that changes when the entity or one of its log entries changes, and only then
created: 2026-12-20T00:58:46Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/tests/cli.rs
  - crates/ank-cli/tests/golden-json/find*.json
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/golden-json/help.json
  - crates/ank-cli/tests/fixture/mod.rs
  - docs/mcp.md
blocked_by: []
done_criteria: |
  Every row of find --json, with or without --all and --peers, carries revision: a hex digest of the bytes of the entity's file and of the files of the log entries about it, taken in identifier order. It changes when that file or one of those log entries changes, and only then. The coordination state, already in state, and the fields derived from other entities, such as unblocks, are outside it, and help --json says so. The number of git processes find --json starts on the same fixture is the same before and after the change, with and without --peers, counted with GIT_TRACE at an absolute path (ADR-cc65f1388a71). The golden of find moves with the field and help --json describes it. Tests through the binary: an edit of one entity changes its revision and no other row's; an ank log about a task changes that task's revision; a claim changes the row's state and not its revision; two runs over one tree print the same revisions.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/efd897f5c7b4@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/40314aa0b3db@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/97126211deff@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
  - type: test
    ref: local/654fe625eb7a@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/0f6d4c253ab5@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/d5d31033e227@eb63bd8
    tree: scope/db1acbc7b344
    criteria: 9e071cd7df76
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 6
---

Issue #893, point 3. With a revision per row, a client refreshes with one find and one show of the ids whose revision moved, instead of one show per entity. The corpus-wide hash find already prints says that something changed, not what. ADR-6fd69efb629c: a row gains a field, the version does not move.
