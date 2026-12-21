---
id: LOG-61ba8ef7807f
type: log
title: "CI after: run 50704267307 (pull_request #955, head 876499a1, green), nextest summed test seconds /"
created: 2026-12-21T01:22:06Z
author: claude-code/opus-5.5+task-e2bc-drop-tui
scope:
  - Cargo.toml
  - Cargo.lock
  - crates/**
  - docs/**
  - .config/nextest.toml
  - skill/**
  - README.md
  - .github/workflows/**
  - .ank/config.yml
  - .ank/entities/SPEC-734add150ae2.md
about: TASK-e2bc8b2b2c03
seq: 12
schema: 4
version: 1
---

 job wall: ubuntu-latest 1659 tests 1035.8s / 352s; macos-latest 1659 tests 1717.7s / 667s; windows-latest 1643 tests 4975.3s / 1372s. Against before (run 50694896615): ubuntu 1155.3s/434s -> 1035.8s/352s (-10% summed), macos 2229.9s/982s -> 1717.7s/667s (-23% summed, -32% job), windows 5020.4s/1409s -> 4975.3s/1372s (-1% summed). Same method: PASS/FAIL/LEAK [Ns] lines of each job log, job time completedAt - startedAt.
