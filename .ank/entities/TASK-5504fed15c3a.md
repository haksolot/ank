---
id: TASK-5504fed15c3a
type: task
slug: a-task-says-which-requirements-it-satisfies-and
title: A task says which requirements it satisfies, and check reports those not covered
created: 2026-12-30T18:12:23Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-core/src/model.rs
  - crates/ank-core/src/parse.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/requirements_coverage.rs
  - docs/check.md
blocked_by: [TASK-f1388ade8fe3]
done_criteria: |
  Through the binary: ank new task and ank amend take --satisfies <id>, refuse an id no live spec declares, and accept <id>@<peer> for a declared peer; ank show on the spec lists each requirement with its tasks and their status; check signals, once per spec, the requirements no task names and those whose tasks are not finished, and is silent on one a finished task satisfies; an id carried into a superseding spec keeps its tasks, and one dropped there is signalled on the tasks that name it.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-19e0430362eb, to be ratified first. Issue #886, points 3 and 4.
