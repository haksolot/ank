---
id: TASK-4f3e1a9890cd
type: task
slug: re-point-every-citation-of-adr-89c1e7146fe5-ahea
title: Re-point every citation of ADR-89c1e7146fe5 ahead of its supersession
created: 2026-12-06T11:51:48Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/**
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/verbs.rs
blocked_by: []
done_criteria: |
  No tracked file outside .ank/ cites ADR-89c1e7146fe5 in any form: git grep finds neither the full identifier nor a shortened one (ADR-89c1 followed by zero to eight further hex digits) outside .ank/. Every former site names ADR-eae4a2a41862 where the sentence still holds under the successor, and drops the citation where it does not (a sentence about ank tui being part of the surface is rewritten or removed, never re-pointed). ank check reports no stale citation of ADR-89c1e7146fe5, and ank accept ADR-eae4a2a41862 run by a human is no longer refused for a citation.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 1
---

30 sites in 13 files on 2026-12-06 (crates/ank-contract/src/verbs.rs holds 10, crates/ank-cli/src/context.rs 5). ADR-3b6ba766a42e refuses the accept until this is done; TASK-1601a5 is the same sweep one supersession earlier. The hot files cite several retired ids at once: sweep by file.
