---
id: TASK-f1388ade8fe3
type: task
slug: a-spec-declares-requirements-and-find-and-recall
title: A spec declares requirements, and find and recall reach them by id and by words
created: 2026-12-30T18:12:00Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-core/src/model.rs
  - crates/ank-core/src/parse.rs
  - crates/ank-core/src/freeze.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/edit.rs
  - crates/ank-cli/tests/requirements.rs
  - docs/format.md
  - docs/entity-fields.md
blocked_by: [TASK-3d59e667a31d]
done_criteria: |
  Through the binary: ank new spec, and ank need add on a proposed spec, write requirements with id, sentence, priority, success and origin; accept refuses a spec holding a must without success, naming it, and requirements.success changes that; ank show lists the requirements proposed by an agent first and apart; an id repeated in the spec is refused, and one repeated among live specs is a fault; find <id> and recall on words of a sentence return the requirement with its spec; the file round-trips; a spec without the field keeps its bytes and its anchor, checked on every spec of this corpus; on an accepted spec that has it, ank edit --body succeeds and leaves the ratification verified, while a changed requirement or scope is refused and names the supersession; an older binary reading the field answers as ADR-756e8b0fe416 states.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 2
---

Carries out ADR-19e0430362eb, to be ratified first. Issue #886, points 1 and 5.
