---
id: LOG-2dc6f4d480bd
type: log
title: Byte for byte, the two release binaries (e339f89c before, 860d75a2 after) on one clone of this
created: 2026-12-20T20:22:36Z
author: claude-code/opus-5.5+task-f2bc-hot-rows
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
about: TASK-f2bc939dad7d
seq: 4
schema: 4
version: 1
---

 repository at e339f89c, each with its own index after a check: 22 invocations (status plain/--json/--quiet, context plain/--json/<path>, find <word> with and without --all, find --json with and without --all, find --status open, find --quiet, show and show --json, log and log --json, scope, graph plain/--all/--json, review, recall) compared stdout+stderr+exit: 0 differ. clippy --workspace --all-targets -D warnings and fmt --check clean.
