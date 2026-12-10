---
id: TASK-fc3adf7ab70d
type: task
slug: new-adr-supersedes-id-peer-retires-a-peer-s-deci
title: new adr --supersedes <id>@<peer> retires a peer's decision, which the peer then reads as superseded
created: 2026-12-10T05:59:25Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/repo.rs
  - crates/ank-cli/src/context.rs
  - crates/ank-cli/src/archive.rs
  - crates/ank-cli/tests/peer_ids.rs
  - crates/ank-cli/tests/peer_scope.rs
  - docs/peers.md
blocked_by: []
done_criteria: |
  Through the binary, with gov and svc declaring each other and svc holding an accepted ADR scoped api/**: in gov, ank new adr --supersedes <id>@svc with scope svc:api/** is created, and the same with a scope that does not cover api/** or naming an undeclared peer exits 7 and writes nothing; while the successor is proposed, ank scope api/a.proto in svc lists the local ADR as binding; once it is accepted in gov, ank scope and ank context in svc list the successor as <id>@gov and no longer the local ADR, ank show of the local ADR says superseded by <id>@gov, and ank archive --dry-run lists it; no file and no ref of svc was written by any verb run in gov; and with svc no longer declaring gov, the local ADR binds again and ank check --peers in gov reports the half-declared supersession.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-51403463f47b, under ADR-67f7abf3657e; both must be ratified first. Issue #855.
