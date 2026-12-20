---
id: LOG-a726f8ee2f77
type: log
title: "Rehearsal run 50689801301 (workflow_dispatch on task/7ebd-attest, 77669d65): attest and 'the"
created: 2026-12-20T23:04:20Z
author: claude-code/opus-5.5+task-7ebd-attest
scope:
  - .github/workflows/release.yml
  - docs/install.md
  - docs/releasing.md
  - crates/ank-cli/tests/release_rows.rs
about: TASK-7ebd951e783a
seq: 3
schema: 4
version: 1
---

 archive and its checksum verify' steps green on all 5 build rows (ubuntu-latest, ubuntu-24.04-arm, macos-latest, macos-15-intel, windows-latest), 2 files verified per row; manifests green; publish skipped, nothing published. Downloaded artifact x86_64-unknown-linux-musl locally: gh attestation verify ank-0.0.0-dispatch+77669d6-x86_64-unknown-linux-musl.tar.gz --repo haksolot/ank exit 0 (sha256 6795c2539af8...), certificate names run 50689801301/attempts/1 and release.yml@refs/heads/task/7ebd-attest; its .sha256 also verifies, exit 0. immutable-releases read 2026-12-21: {enabled:true,enforced_by_owner:false}.
