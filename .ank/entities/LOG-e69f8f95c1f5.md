---
id: LOG-e69f8f95c1f5
type: log
title: "Windows, fix d2b075b2, probe run 50660635673 attempts 1 to 3: the stalled-remote test green 9 of 9"
created: 2026-12-20T18:37:19Z
author: claude-code/opus-5.5+task-44c2-release-windows-hang
scope:
  - .github/workflows/release.yml
  - crates/ank-cli/tests/**
  - crates/ank-daemon/src/**
  - crates/ank-cli/src/**
  - .config/nextest.toml
about: TASK-44c27a5c7d03
seq: 7
schema: 4
version: 1
---

 (alone-cargo 13.98s, 14.86s, 13.10s; module-cargo with the 3 others 16.26s, 17.61s, 16.18s; alone-nextest 21.77s, 15.03s, 13.96s), against red 3 of 3 without the fix in run 50660186207 and hung 2 of 2 under the old test in 50658178922. Not a timing race: without the fix the orphan formed every time it was run. Probe removed in f620ff66; .github differs from main only in release.yml.
