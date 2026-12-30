---
id: TASK-c03316c68cbd
type: task
slug: an-orchestrator-runs-beside-the-workers-receives
title: An orchestrator runs beside the workers, receives what they find, and adds work inside the mandate
created: 2026-12-30T18:33:28Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/src/run.rs
  - crates/ank-cli/src/mandate.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/orchestrator.rs
  - docs/multi-agent.md
blocked_by: [TASK-e64d548f270b, TASK-188e24066af1]
done_criteria: |
  Through the binary with a stub orchestrator and stub workers: the runtime launches the configured orchestrator under its own identity and restarts it once if it dies, after which corrections applies and the report says so; a worker's finding reaches it with the task, the text and the state of the work, and wakes it with no polling process, counted; a task it adds inside the perimeter is launched, and one outside it, over the count, or from a worker's identity is written but not launched, each naming the limit; the added task records who added it and from which finding, and ank show, ank project and the report list it apart; the identity that wrote its criterion is refused as its executor; autonomy.discovered at corrections and at none behave as ADR-1b741d7fa89f states; an orchestrator can neither accept, nor sign or widen a mandate, nor finish a task whose verifiers fail.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 2
---

Carries out the second half of ADR-1b741d7fa89f, to be ratified first. The form of a finding is shared with the report (#969) and the questions (#970), not decided yet. What the orchestrator should judge, and how, belongs to a skill written once the mechanics exist.
