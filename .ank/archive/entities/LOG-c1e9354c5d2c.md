---
id: LOG-c1e9354c5d2c
type: log
title: "design: manifests.sh <version> <sums-dir> [root] writes Formula/ank.rb and bucket/ank.json whole"
created: 2026-12-20T20:40:18Z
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
seq: 2
schema: 4
version: 1
---

 from templates, reads all five .sha256 first (text and binary '*' forms, archive name compared) and refuses writing anything if one is missing, malformed or for another archive; identical output is left untouched and reported 'unchanged'. release.yml: new read-only job 'manifests' (needs build, runs on dispatch too) runs it and uploads the pair as an artifact; 'publish' (tag only, the one contents: write job, ADR-24e3) pushes it after gh release create to manifests/v<version> with github.token, opens no PR, skips a prerelease, and on a rerun accepts an existing branch carrying the same files. check-version.sh is left unchanged on purpose: the pair lags the tag by one release until the bump PR merges, so counting its literals would refuse every tag. Tests live in crates/ank-cli/tests/manifests.rs, declared by #[path] from release_rows.rs so tests/main.rs (out of scope) is untouched. Initial committed pair generated from the v0.9.5 .sha256 assets.
