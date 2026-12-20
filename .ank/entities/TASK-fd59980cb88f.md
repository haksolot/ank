---
id: TASK-fd59980cb88f
type: task
slug: contributing-md-says-what-a-fork-contributor-s-a
title: CONTRIBUTING.md says what a fork contributor's ank claim does, and which road is open to them
created: 2026-12-10T05:51:12Z
author: haksolot@vmi3223161
status: done
scope:
  - CONTRIBUTING.md
blocked_by: []
done_criteria: |
  The section Working from a fork states that ank claim from a clone without push access to refs/ank/* exits 9 and leaves no local claim, citing the decisions that make it so, describes the road a contributor takes instead from task to merged pull request, and states what a remote named ank pointed at the contributor's own fork gives them, as measured from a clone without push access to origin and recorded in the task's log; no sentence of the page promises a local claim the binary does not leave.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
proof:
  - type: test
    ref: local/e3b0c44298fc@83bdfcc
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: fmt-check@695ca51e4ab9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-b21c-specs
  - type: test
    ref: local/6c2838c1ea08@8b58302
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-bc77-find-fields
  - type: test
    ref: local/f94c8b62f683@8b58302
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-bc77-find-fields
  - type: test
    ref: local/1d735d593a4f@8b58302
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-bc77-find-fields
  - type: test
    ref: local/f56bdb94e79b@83bdfcc
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-b21c-specs
  - type: test
    ref: local/82ae54639208@83bdfcc
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-b21c-specs
  - type: test
    ref: local/18e8eb739dd9@2bbeab4
    tree: scope/764e55b48cdd
    criteria: 40bef6de08db
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Issue #883: the page says a contributor without push access keeps a local claim at level 0, while ADR-aaee and ADR-92bb make the refused push a refusal that leaves none, so ank log and ank done are closed to them and a maintainer closes their tasks (as for #800 and #808). Whether ADR-b6fe's ank remote gives a fork contributor a working claim is untested; that measurement is part of the task.
