---
id: LOG-66e3ba4d5d79
type: log
title: "Attestation moved into build (id-token: write + attestations: write on build alone; publish-npm"
created: 2026-12-20T22:39:46Z
author: claude-code/opus-5.5+task-7ebd-attest
scope:
  - .github/workflows/release.yml
  - docs/install.md
  - docs/releasing.md
  - crates/ank-cli/tests/release_rows.rs
about: TASK-7ebd951e783a
seq: 2
schema: 4
version: 1
---

 keeps its id-token for npm OIDC until TASK-52cdbd0bbd3c), subjects dist/*.tar.gz, dist/*.zip, dist/*.sha256, action pinned 4d101475d8b2 (v4.2.2, wraps actions/attest 508db95d, which throws only when zero subjects match in total, so the empty *.zip glob on unix rows is fine). Each row verifies its 2 files. Rehearsal dispatched: run 50689801301 on 77669d65.
