---
id: TASK-6b65688e0ffe
type: task
slug: context-serves-the-requirements-that-cover-a-pat
title: context serves the requirements that cover a path, within the budget
created: 2026-12-30T18:12:22Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/context.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/requirements_context.rs
  - crates/ank-cli/tests/golden-json/**
blocked_by: [TASK-f1388ade8fe3]
done_criteria: |
  Through the binary: with an accepted spec scoped api/** and two requirements, ank context api/x and a claim on a task scoped there print both ids and sentences, and a path outside prints neither; a proposed spec serves none; under a claim no sentence is truncated, and in orientation a cut is announced with its count; --json carries them under a key of their own. On a spec of 60 requirements the characters added to the page are measured and logged beside context_budget; if they leave less than half of it to constraints and tasks, the task is released with the number instead of being closed.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-19e0430362eb, to be ratified first. Issue #886, point 2.
