---
id: LOG-fce680f58a6f
type: log
title: Windows, probe run 50658178922 release-step job 156314791025 (b3a9330f, no fix, cargo test --locked
created: 2026-12-20T19:03:45Z
author: claude-code/opus-5.5+task-44c2-release-windows-hang
scope:
  - .github/workflows/release.yml
  - crates/ank-cli/tests/**
  - crates/ank-daemon/src/**
  - crates/ank-cli/src/**
  - .config/nextest.toml
about: TASK-44c27a5c7d03
seq: 8
schema: 4
version: 1
---

 --workspace --target x86_64-pc-windows-msvc as release.yml ran it): reproduced run 50643397035, the integration binary flagged cli::concurrent_readers_of_a_cold_corpus_of_this_size_all_answer and watch_remote::a_remote_that_never_answers_... as running over 60s, and the step was still running at the 70m bound.
