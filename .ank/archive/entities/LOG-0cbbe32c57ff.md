---
id: LOG-0cbbe32c57ff
type: log
title: "Linux, target/debug at 3b12e11d: the stalled-remote test alone under cargo test passes in 11.17s;"
created: 2026-12-20T17:45:54Z
author: claude-code/opus-5.5+task-44c2-release-windows-hang
scope:
  - .github/workflows/release.yml
  - crates/ank-cli/tests/**
  - crates/ank-daemon/src/**
  - crates/ank-cli/src/**
  - .config/nextest.toml
about: TASK-44c27a5c7d03
seq: 2
schema: 4
version: 1
---

 with PATH led by a git launcher that runs the real git as a child instead of exec'ing it (the shape of Git for Windows' bin\git.exe), it still passes, 12.42s. So on Linux an orphaned git left by the 10s kill does not hold the test's stderr: ank gives git a pipe of its own for stderr, and its own fd 2 is not inherited past the stdio it names. Windows inherits every inheritable handle, so the hypothesis to measure there is an orphan git, still connected to the silent listener, holding the test's pipe. Probe run 50658178922 (b3a9330f) is on windows-latest.
