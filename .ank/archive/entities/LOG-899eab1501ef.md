---
id: LOG-899eab1501ef
type: log
title: "Scope widened to crates/ank-cli/tests/fixture/mod.rs. Measured: two blesses of the golden corpus"
created: 2026-12-20T11:14:04Z
author: claude-code/opus-5.5+task-8b46-find-revision
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/tests/cli.rs
  - crates/ank-cli/tests/golden-json/find*.json
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/golden-json/help.json
  - crates/ank-cli/tests/fixture/mod.rs
about: TASK-8b46b41ff47b
seq: 4
schema: 4
version: 1
---

 give the same revision on five rows of find.json and a different one on ADR-0000000000ab, the ADR accept ratifies per run, so its file bytes differ run to run. The golden pins the shape; the redaction every golden goes through now masks a whole 64-hex word as <SHA256>. No golden carried one before (grep over golden-json/ found none), so nothing else moves. Values are pinned by the binary tests instead. Mutation: dropping the entries from the digest turns the log clause red (an ank log must change the revision). GIT_TRACE built-in starts on the count fixture, binary at ddc88345 before the field: find --json 4, find --json --peers 8; after: 4 and 8.
