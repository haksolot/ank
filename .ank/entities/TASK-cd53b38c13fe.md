---
id: TASK-cd53b38c13fe
type: task
slug: a-verifier-declaring-task-true-is-keyed-on-its-t
title: "A verifier declaring task: true is keyed on its task, and every other verifier receives ANK_TASK, ANK_SCOPE and ANK_BASE empty"
created: 2026-12-10T05:55:54Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/src/done.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-core/src/config.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/verifier_env.rs
  - crates/ank-cli/tests/verifier_reuse.rs
  - docs/proof.md
  - docs/environment.md
  - docs/config-keys.md
blocked_by: []
done_criteria: |
  Through the binary: with a verifier declaring task: true whose command tests ANK_SCOPE against a2/** and whose inputs are unchanged, a task scoped a2/** closes on a real run, and a second task scoped b2/** then runs the verifier itself and is refused at exit 5, never printing reused; a second task with the same scope, on the same base, is still not served the first task's pass; a verifier that does not declare task receives ANK_TASK, ANK_SCOPE and ANK_BASE empty under ank done and under ank verify, counted by a verifier that prints its environment, and its pass for one task is reused for another as today; ANK_VERIFIER is set in every run; adding or removing task changes the verifier's hash; ank config verifiers.<name>.task writes the key and refuses a value that is not a boolean; docs/proof.md, docs/environment.md and docs/config-keys.md state the rule.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-61a549390063, which must be ratified first. Issue #868. The registry under <git-common-dir>/ank/runs/ gains what the key gains; an entry written before the change must never be read as a pass for a task verifier.
