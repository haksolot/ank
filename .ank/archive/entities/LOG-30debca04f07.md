---
id: LOG-30debca04f07
type: log
title: "Scope takes crates/ank-mcp/tests/dependencies.rs (orchestrator OK): it now allows exactly"
created: 2026-12-20T11:53:57Z
author: claude-code/opus-5.5+task-180d-mcp-bound
scope:
  - crates/ank-mcp/src/call.rs
  - crates/ank-mcp/src/lib.rs
  - crates/ank-mcp/tests/withheld.rs
  - crates/ank-cli/tests/mcp.rs
  - crates/ank-contract/src/env.rs
  - docs/environment.md
  - crates/ank-contract/tests/environment_page.rs
  - crates/ank-mcp/tests/dependencies.rs
about: TASK-180d4fba4cc5
seq: 8
schema: 4
version: 1
---

 Command::new("kill") and Command::new("taskkill") inside call.rs fn end_tree, since ending a tree runs no verb and is not the second dispatch path ADR-fd98 forbids. Mutation-checked: an extra Command::new("ls") in end_tree -> red 'end_tree spawns something other than kill or taskkill'; Command::new("kill") outside it -> red '2 call(s), 1 of them the binary'. Citation fixed: ADR-ac6be is the reader's layout and its no-FFI clause binds the reader only; no decision bars libc here, the comment now says the spawn avoids spending a dependency. end_tree takes a pid alone, for TASK-35b2c8095410.
