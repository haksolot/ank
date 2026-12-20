---
id: LOG-1c8e33bee519
type: log
title: "Red before the lock, 3 runs of 3 with the gate instrument in place and no lock: every run arranged"
created: 2026-12-20T16:12:46Z
author: claude-code/opus-5.5+task-1828-watch-concurrent
scope:
  - crates/ank-daemon/src/declare.rs
  - crates/ank-cli/tests/watch_declare.rs
  - crates/ank-contract/src/env.rs
  - docs/environment.md
about: TASK-18280642110f
seq: 3
schema: 4
version: 1
---

 4 inits inside the read-edit-rename window at once (0 waiting), and every run lost 3 of 4 declarations. The kill test stalled at 'the second init to wait for the first: stopped at 0 of 1' each time (nothing made it wait). No ank init left running after the reds (pgrep).
