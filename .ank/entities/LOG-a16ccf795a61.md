---
id: LOG-a16ccf795a61
type: log
title: "dispatch run 50678536573 (head 1fc910b1) went red on build / windows-latest (job 156378689535): 3"
created: 2026-12-20T21:16:13Z
author: claude-code/opus-5.5+task-733b-manifests
scope:
  - Formula/**
  - bucket/**
  - .github/scripts/manifests.sh
  - .github/workflows/release.yml
  - .github/workflows/probe-manifests.yml
  - crates/ank-cli/tests/release_rows.rs
  - crates/ank-cli/tests/manifests.rs
  - docs/install.md
  - docs/releasing.md
  - .github/scripts/check-version.sh
  - .github/scripts/check-version-fixtures.sh
about: TASK-733b9c3b636a
seq: 4
schema: 4
version: 1
---

 manifests tests failed because Command::new("bash") resolved to WSL's launcher ('Windows Subsystem for Linux has no installed distributions'), and the refusal test passed there only because WSL failed too. manifests/refs: none before, none after. Fix: on Windows the test runs Git for Windows' bash (git --exec-path, three levels up, bin/bash.exe); the refusal test now also requires the script's own 'manifests.sh: nothing written' on stderr. manifests job was skipped in that run (needs build), so the dispatch is rerun.
