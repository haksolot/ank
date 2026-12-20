---
id: TASK-7ebd951e783a
type: task
slug: every-release-asset-carries-a-build-provenance-a
title: Every release asset carries a build-provenance attestation, and the install page says how to verify it
created: 2026-12-20T16:49:03Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - .github/workflows/release.yml
  - docs/install.md
  - docs/releasing.md
  - crates/ank-cli/tests/release_rows.rs
blocked_by: [TASK-733b9c3b636a]
done_criteria: |
  release.yml attests every archive and checksum file it publishes with actions/attest-build-provenance pinned by commit, in the job that builds them, with id-token: write and attestations: write granted to that job alone; a release rehearsal (workflow_dispatch on the task branch, publishing nothing) shows the attestation step green for every row and gh attestation verify <archive> --repo haksolot/ank passing on one downloaded artifact, both named in the task's log. docs/install.md shows the gh attestation verify command for a downloaded archive, and docs/releasing.md states that immutable releases are a repository setting a human turns on, and whether it is on, read from the repository's settings at the time the task closes.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 3
---

Implements ADR-87138375d899 (proposed): land it after Sean ratifies. Turning immutable releases on is Sean's act in the repository settings, not this task's.
