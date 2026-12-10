---
id: TASK-7206be3e1c3e
type: task
slug: check-faults-on-an-accepted-document-whose-ratif
title: check faults on an accepted document whose ratification commit the repository does not hold, and not where history is cut
created: 2026-12-10T06:03:50Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/git.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/legacy_anchor.rs
  - crates/ank-cli/tests/ratify_ref.rs
  - crates/ank-cli/tests/golden-json/check.json
  - docs/check.md
blocked_by: []
done_criteria: |
  Through the binary: a repository whose first commit is a git archive of another corpus holding accepted ADRs gets one fault per kind, reported once for the corpus and naming the entities, and exit 8 from a plain ank check; the same corpus in its own repository gets none; a shallow clone of the original at depth 1 and a partial clone get no fault of this kind and keep today's signal; a ratification by signed ref (ADR-5e47) and one by a ratify commit made before it are both held and both pass; and on a fresh full clone of this repository and on a fetch-depth 1 checkout as CI makes it, the number of faults of this kind is zero, counted and recorded in the task's log before the change lands.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-d372e44c6280, which must be ratified first. Third point of issue #860. Establish first what the ratified field holds for each of the two ratification forms and whether that commit is always reachable in a full clone: if it is not, the decision does not hold as written and goes back to Sean before any code.
