---
id: LOG-c9aa4a9e2d97
type: log
title: "Scope widened to crates/ank-tui/src/view.rs on the orchestrator's instruction: the"
created: 2026-12-20T13:44:28Z
author: claude-code/opus-5.5+task-a510-recall
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/tests/**
  - docs/**
  - crates/ank-tui/src/view.rs
about: TASK-a510c7672b73
seq: 4
schema: 4
version: 1
---

 SPEC-6d686a1a24b0 successor SPEC-49a0cb7a7bea (adds recall to §4) can only be accepted once no tracked file outside .ank/ cites the retired id (ADR-3b6ba766a42e), and view.rs holds seven test-fixture citations of it.
