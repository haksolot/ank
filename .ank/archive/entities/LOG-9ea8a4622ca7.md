---
id: LOG-9ea8a4622ca7
type: log
title: "Clause list: (1) read syscalls of status/context/find/show/log/scope/graph flat in hot count, by"
created: 2026-12-20T18:20:59Z
author: claude-code/opus-5.5+task-af4c-schema-from-index
scope:
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/src/repo.rs
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
about: TASK-af4c904627be
seq: 1
schema: 4
version: 1
---

 bench/index-cost before/after; (2) warning on every verb for an ahead file present at last refresh and written after it, cold and warm; (3) --quiet silences; (4) --json byte-identical; (5) same files named; (6) an index of the previous schema rebuilt, through the binary. Tests in crates/ank-cli/tests/schema_ahead_index.rs: 5 of 6 green on the base (the old startup scan already satisfies the behaviour, they are guards); the discriminating one, a_warm_index_warns_without_reading_the_file (ahead file chmod 000 after the index holds it under a vouching stat), is red on the base: status printed no warning, because the startup scan could not read the head. Design: files gains a schema column written by the refresh from the bytes it already reads, index schema 16->17; the warning is asked of the index at its first refresh of the startup corpus, with a fallback open at the end of verbs that never open it.
