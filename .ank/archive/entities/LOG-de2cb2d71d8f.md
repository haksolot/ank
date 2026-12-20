---
id: LOG-de2cb2d71d8f
type: log
title: "crates/ank-mcp/tests/dependencies.rs#the_sources_reach_for_nothing_but_the_binary goes red: call.rs"
created: 2026-12-20T11:50:52Z
author: claude-code/opus-5.5+task-180d-mcp-bound
scope:
  - crates/ank-mcp/src/call.rs
  - crates/ank-mcp/src/lib.rs
  - crates/ank-mcp/tests/withheld.rs
  - crates/ank-cli/tests/mcp.rs
  - crates/ank-contract/src/env.rs
  - docs/environment.md
  - crates/ank-contract/tests/environment_page.rs
about: TASK-180d4fba4cc5
seq: 6
schema: 4
version: 1
---

 now has 3 Command::new, 1 of them the binary; the other two are kill -KILL -- -<pgid> (unix) and taskkill /T /F (windows) in end_tree, run only after a call outran the bound. Child::kill alone would end ank and leave the editor's sh and sleep holding the pipes; libc is barred by ADR-ac6be. Waiting on the orchestrator.
