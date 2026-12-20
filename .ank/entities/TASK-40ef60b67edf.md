---
id: TASK-40ef60b67edf
type: task
slug: an-argument-that-is-not-valid-unicode-is-refused
title: An argument that is not valid Unicode is refused with a documented exit code, and never a panic
created: 2026-12-10T05:51:08Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/main.rs
  - crates/ank-cli/tests/main.rs
blocked_by: []
done_criteria: |
  On Linux and macOS, a test through the binary passes an argument holding the byte 0xff to a verb and sees a documented exit code and a one-line refusal on stderr, never exit 101 and never a panic message; the log of this task records what the binary did before the change, measured by invoking the built binary directly and not through a shim.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
proof:
  - type: test
    ref: local/e3b0c44298fc@8fedb11
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/efd897f5c7b4@eb63bd8
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8b46-find-revision
  - type: test
    ref: local/40314aa0b3db@eb63bd8
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8b46-find-revision
  - type: test
    ref: local/97126211deff@eb63bd8
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8b46-find-revision
  - type: test
    ref: local/4fe0a7be136a@8fedb11
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/40137434ae80@8fedb11
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/302709b26048@8fedb11
    tree: scope/30ff28516473
    criteria: a4e626ea5936
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

First half of #873, found by reading: crates/ank-cli/src/main.rs:58 collects std::env::args(), which panics on an argument that is not Unicode. Not reproduced on 2026-12-10: ank context $'\xff' through the mise shim on Linux exited 0 on 0.9.5, so either the shim rewrites the argument or the report is wrong. Measure on the binary itself first.
