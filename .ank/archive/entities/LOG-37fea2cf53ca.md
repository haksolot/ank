---
id: LOG-37fea2cf53ca
type: log
title: "Linux, a4ee0fc0 (test only, no fix): the stalled-remote test, now asking the silent listener what"
created: 2026-12-20T18:00:23Z
author: claude-code/opus-5.5+task-44c2-release-windows-hang
scope:
  - .github/workflows/release.yml
  - crates/ank-cli/tests/**
  - crates/ank-daemon/src/**
  - crates/ank-cli/src/**
  - .config/nextest.toml
about: TASK-44c27a5c7d03
seq: 4
schema: 4
version: 1
---

 is still connected 5s after ank exits and reading stderr with a bound, with git behind a non-exec sh launcher on PATH: FAILED in 16.12s, 'ank watch --once exited and left 1 connection(s) to the remote that never answers open 5s later'; pgrep finds no git fetch left after the test (the listener's drop ends it). The same 3 other watch_remote tests pass. So the orphan is the binary's on every platform once git is a launcher; Linux hides it only because its git is not one. Fix to follow in ank-daemon/src/fetch.rs: kill the fetch's whole tree (process group on Unix, job object on Windows, as verify.rs does for verifiers since TASK-35b2c8095410).
