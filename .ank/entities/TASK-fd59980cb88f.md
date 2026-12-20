---
id: TASK-fd59980cb88f
type: task
slug: contributing-md-says-what-a-fork-contributor-s-a
title: CONTRIBUTING.md says what a fork contributor's ank claim does, and which road is open to them
created: 2026-12-10T05:51:12Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - CONTRIBUTING.md
blocked_by: []
done_criteria: |
  The section Working from a fork states that ank claim from a clone without push access to refs/ank/* exits 9 and leaves no local claim, citing the decisions that make it so, describes the road a contributor takes instead from task to merged pull request, and states what a remote named ank pointed at the contributor's own fork gives them, as measured from a clone without push access to origin and recorded in the task's log; no sentence of the page promises a local claim the binary does not leave.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
schema: 4
version: 2
---

Issue #883: the page says a contributor without push access keeps a local claim at level 0, while ADR-aaee and ADR-92bb make the refused push a refusal that leaves none, so ank log and ank done are closed to them and a maintainer closes their tasks (as for #800 and #808). Whether ADR-b6fe's ank remote gives a fork contributor a working claim is untested; that measurement is part of the task.
