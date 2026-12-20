---
id: LOG-ce7bcf628450
type: log
title: Reproduced both through target/debug/ank at ddc88345, scratch corpus, fresh XDG_CONFIG_HOME. (1)
created: 2026-12-20T11:38:22Z
author: claude-code/opus-5.5+task-180d-mcp-bound
scope:
  - crates/ank-mcp/src/call.rs
  - crates/ank-mcp/src/lib.rs
  - crates/ank-mcp/tests/withheld.rs
  - crates/ank-cli/tests/mcp.rs
about: TASK-180d4fba4cc5
seq: 1
schema: 4
version: 1
---

 printf '\xe9\n{ping id 2}\n' | ank mcp --repo . -> 0 reply lines, exit 0: the ping after the bad byte is never answered. (2) tools/call ank_watch {} then ping, under timeout 6 -> 0 reply lines, exit 124, and watch.yml was written into the reader home. (3) tools/call ank_edit [id] with EDITOR=a script running sleep 300, then ping, timeout 6 -> 0 reply lines, exit 124. With ANK_WATCH_DECLARE=off watch refuses at once (code 9), so the watch hang needs a declarable home.
