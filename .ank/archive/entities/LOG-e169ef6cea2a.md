---
id: LOG-e169ef6cea2a
type: log
title: Measurement 2, scenario C, same lab and method as the entry before (ank 0.9.5 8005c4e0, before the
created: 2026-12-20T23:17:33Z
author: claude-code/opus-5.5+task-5733-verifier-order
scope:
  - crates/ank-cli/src/done.rs
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/tests/cli.rs
  - docs/proof.md
  - docs/splitting-verifiers.md
about: TASK-5733fc48b9b5
seq: 5
schema: 4
version: 1
---

 run loop changes), the base target/ warmed further with cargo build -p ank-cli --bin ank and the ank-mcp suite (100 rustc), verify: of fmt-check, test-ank-core, test-ank-mcp, the failure a 'mod  x' in crates/ank-core/src/lib.rs, which both test verifiers read. kill = [fmt-check, test-ank-core, test-ank-mcp]: failing done exit 5, 5.5s, 2 rustc (both test verifiers killed while building, nothing recorded for them); fixed done exit 0, 50.0s, 10 rustc (7 test-ank-core, 3 test-ank-mcp; core 47.0s, mcp 48.2s): total 55.5s, 12 rustc. let-run = [test-ank-core, test-ank-mcp, fmt-check]: failing done exit 5, 45.7s, 10 rustc (core 44.0s and mcp 44.7s ran to completion and were recorded); fixed done exit 0, 11.8s, 10 rustc (neither reused, the fix moved both keys, both rebuilt): total 57.5s, 20 rustc. Load 6-7 from other agents; walls are a ratio only, let/kill 1.04 here, 1.08 in A. Decision: KILL. It has the lower total on rustc in every scenario that separates the policies (A 10 vs 16, C 12 vs 20) and on wall in all three (A, B, C), and it returns the failure in 4-6s where let-run took 8-46s. Let-run only pays back when the fix leaves the other verifiers' keys unmoved, and in B, the one scenario where it did, those verifiers had already finished before the failure under either policy. The binary implements kill: at the first failure in time nothing more starts and every running verifier is killed with its process tree, recorded as nothing.
