---
id: LOG-35c44fbf7ef7
type: log
title: "Red then green, measured: tests/recall_scoped_logs.rs, 5 tests through the binary; red run: 4"
created: 2026-12-20T17:46:49Z
author: ZeDKouill3@claude
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/**
about: TASK-ace613a2e9e9
seq: 5
schema: 4
version: 1
---

 failed for the missing section and the missing scoped_logs key, 1 (no section without --task) passed as the tree already behaved. Green: all 32 tests matching recall pass (5 new, plus recall.rs and recall_links.rs). One assertion fixed in the test, not the code: the budget case looked for the sixth title on the whole page, where RELATED names the same entry by its own rule; it now looks within the section, which showed '6 in this scope, 1 shown' under context_budget 300.
