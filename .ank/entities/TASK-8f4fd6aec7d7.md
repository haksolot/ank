---
id: TASK-8f4fd6aec7d7
type: task
slug: a-verifier-s-key-covers-the-platform-and-ank-say
title: A verifier's key covers the platform, and ank says which verifiers have no pass for this content
created: 2026-12-30T18:12:26Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/src/done.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/verifier_reuse.rs
  - crates/ank-cli/tests/verify_verb.rs
  - docs/proof.md
blocked_by: [TASK-3d59e667a31d, TASK-cd53b38c13fe]
done_criteria: |
  Through the binary: the run key covers the operating system and architecture, and an entry written before the change is never read as a pass; ank verify --missing runs nothing, lists each declared verifier with no reusable pass for the content on disk, and exits 0 with a --json form; two branches with the same content and different commits share a pass, before and after a merge commit that changes no input; changing one input makes exactly the verifiers that read it missing; a failure and an expired pass are listed as missing.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out the first step of ADR-ebb937fa6fe0, to be ratified first. It waits on TASK-cd53b38c13fe (#868), which changes the same key.
