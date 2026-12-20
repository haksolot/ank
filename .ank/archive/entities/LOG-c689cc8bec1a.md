---
id: LOG-c689cc8bec1a
type: log
title: "Scope widened to crates/ank-contract/src/env.rs and docs/environment.md: arranging the overlap"
created: 2026-12-20T16:07:25Z
author: claude-code/opus-5.5+task-1828-watch-concurrent
scope:
  - crates/ank-daemon/src/declare.rs
  - crates/ank-cli/tests/watch_declare.rs
  - crates/ank-contract/src/env.rs
  - docs/environment.md
about: TASK-18280642110f
seq: 2
schema: 4
version: 1
---

 through the binary without retrying needs a gate inside add's read-edit-rename window, which is a new instrument variable (interface: false, like ANK_INDEX_STEPS); every variable the binary reads is a row of env.rs and the generated table in docs/environment.md. Lock primitive: std::fs::File::lock on a sibling watch.yml.lock (flock on Linux/macOS, LockFileEx on Windows, released by the OS when the holder dies; the lock cannot be on watch.yml itself, the rename replaces that inode).
