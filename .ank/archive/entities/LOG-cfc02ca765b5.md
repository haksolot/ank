---
id: LOG-cfc02ca765b5
type: log
title: "CI before: run 50694896615 (pull_request, task/d39a-indent, green), nextest summed test seconds /"
created: 2026-12-21T00:42:27Z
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
about: TASK-e2bc8b2b2c03
seq: 8
schema: 4
version: 1
---

 job wall: ubuntu-latest 2085 tests 1155.3s / 434s; macos-latest 2084 tests 2229.9s / 982s; windows-latest 1934 tests 5020.4s / 1409s. Summed from the PASS/FAIL/LEAK [Ns] lines of each job log (gh api actions/jobs/<id>/logs); job time is completedAt - startedAt.
