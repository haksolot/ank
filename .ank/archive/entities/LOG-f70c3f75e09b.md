---
id: LOG-f70c3f75e09b
type: log
title: Scope widened, on the orchestrator's decision, to crates/ank-contract/src/env.rs,
created: 2026-12-20T21:03:21Z
author: claude-code/opus-5.5+task-46ca-answer-rows
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/status.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/env.rs
  - crates/ank-contract/tests/environment_page.rs
  - docs/environment.md
about: TASK-46cab6290288
seq: 3
schema: 4
version: 1
---

 crates/ank-contract/tests/environment_page.rs and docs/environment.md: the criterion requires the row-count variable to be declared interface: false where ANK_INDEX_STEPS is, which is the contract table in env.rs, and that table is mirrored by the literal list in environment_page.rs and by the generated docs/environment.md the same test compares. Name chosen: ANK_INDEX_ROWS.
