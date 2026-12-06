---
id: TASK-4f3e1a9890cd
type: task
slug: re-point-every-citation-of-adr-89c1e7146fe5-ahea
title: Re-point every citation of ADR-89c1e7146fe5 ahead of its supersession
created: 2026-12-06T11:51:48Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/**
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/verbs.rs
blocked_by: []
done_criteria: |
  No tracked file outside .ank/ cites ADR-89c1e7146fe5 in any form: git grep finds neither the full identifier nor a shortened one (ADR-89c1 followed by zero to eight further hex digits) outside .ank/. Every former site names ADR-eae4a2a41862 where the sentence still holds under the successor, and drops the citation where it does not. ank check reports no stale citation of ADR-89c1e7146fe5, and ank accept ADR-eae4a2a41862 run by a human is no longer refused for a citation.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
proof:
  - type: test
    ref: local/e3b0c44298fc@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: fmt-check@695ca51e4ab9
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/3e78448a8c18@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/762774ce356c@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/2f4aa8a55de9@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/074e4f80eacb@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/4a2c3c38fd5c@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
    reused: local
    by: haksolot@vmi3223161
  - type: test
    ref: local/fae3e8adada9@fce12f2
    tree: scope/1fac2fca10dd
    criteria: 47b893446326
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 4
---

30 sites in 13 files on 2026-12-06 (crates/ank-contract/src/verbs.rs holds 10, crates/ank-cli/src/context.rs 5). ADR-3b6ba766a42e refuses the accept until this is done; TASK-1601a5 is the same sweep one supersession earlier. The hot files cite several retired ids at once: sweep by file.
