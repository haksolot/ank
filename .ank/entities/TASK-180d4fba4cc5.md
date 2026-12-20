---
id: TASK-180d4fba4cc5
type: task
slug: an-ank-mcp-session-answers-every-call-within-a-b
title: An ank mcp session answers every call within a bound and survives a line that is not UTF-8
created: 2026-12-10T05:51:10Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-mcp/src/call.rs
  - crates/ank-mcp/src/lib.rs
  - crates/ank-mcp/tests/withheld.rs
  - crates/ank-cli/tests/mcp.rs
  - crates/ank-contract/src/env.rs
  - docs/environment.md
  - crates/ank-contract/tests/environment_page.rs
  - crates/ank-mcp/tests/dependencies.rs
blocked_by: []
done_criteria: |
  Through the binary, an ank mcp session that receives a tools/call whose child would not end (ank_watch with no arguments, ank_edit with no field flag under an EDITOR that blocks) answers that call with a refusal within a bound the session states, leaves no child process behind, and answers the next call; a line that is not valid UTF-8 is answered with a -32700 parse error and the session goes on; and the surface still exposes every verb the CLI dispatches.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
proof:
  - type: test
    ref: local/e3b0c44298fc@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/0e24f5a05e18@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/29528fef5244@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/d90d85c44f3a@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
  - type: test
    ref: local/95b29629eb62@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/4f76e2b70553@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/2cbd6adce822@4243184
    tree: scope/9860948c40ea
    criteria: 7d9675f59a02
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 6
---

Issue #877, found by reading and not reproduced: run waits on output() with no timeout and serve handles one message at a time, and serve treats the InvalidData of a non-UTF-8 line as end of input. The issue proposes withholding watch and the editor forms of edit; ADR-fd98 says the surface exposes every verb and no curated subset, so the criterion asks for a bound and not for a removal.
