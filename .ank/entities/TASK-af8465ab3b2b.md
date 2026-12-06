---
id: TASK-af8465ab3b2b
type: task
slug: under-a-claim-context-names-ank-recall-task-and
title: Under a claim, context names ank recall --task and carries none of its result
created: 2026-12-06T11:51:49Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/context.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-a510c7672b73]
done_criteria: |
  With a claim held, ank context prints after the METHOD line, or where it would stand, one line naming the command ank recall --task <the claimed id>, never cut by the budget, and context --json carries it under a key of its own. No entity recall would return appears on the page because of it. Tests through the binary: the line is present under a claim and absent in orientation; the constraints hash of the claim is the same with and without the line; the page still fits context_budget on the fixture that fits today.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Step 4 of the plan. The pointer follows the METHOD line's precedent: the command, not its output. Injecting cards at claim time is deferred until a bench campaign shows agents do not follow the pointer.
