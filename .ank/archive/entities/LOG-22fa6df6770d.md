---
id: LOG-22fa6df6770d
type: log
title: "Red before the fix, through the binary (cargo test -p ank-cli --test integration watch_remote): the"
created: 2026-12-20T10:57:42Z
author: claude-code/opus-5.5+task-d0f5-fetch-bounded
scope:
  - crates/ank-daemon/src/fetch.rs
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/watch_remote.rs
about: TASK-d0f572625502
seq: 2
schema: 4
version: 1
---

 stalled-remote test was killed by its 180s ceiling with ank watch --once still running (git:// listener that accepts and never answers, declared first; the second corpus never reached). The env test, a 401 Basic http remote whose credential helper writes env to a file, once under ank update --check (ANK_UPDATE_REPOSITORY) and once under ank watch --once: the two environments differ by exactly one variable, GIT_TERMINAL_PROMPT=0, present for the CLI's git and absent for the daemon's. No git process left after the runs (ps).
