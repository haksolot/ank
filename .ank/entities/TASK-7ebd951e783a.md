---
id: TASK-7ebd951e783a
type: task
slug: every-release-asset-carries-a-build-provenance-a
title: Every release asset carries a build-provenance attestation, and the install page says how to verify it
created: 2026-12-20T16:49:03Z
author: haksolot@vmi3223161
status: done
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
proof:
  - type: test
    ref: local/e3b0c44298fc@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/87e099883cf0@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/90a517ad41dc@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/763c3da39050@d29b061
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8d3c-touch-rehash
  - type: test
    ref: local/3e2ac38e5165@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/1911af12ecb2@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/e1dec3849a3d@dc5b8ef
    tree: scope/6bcc33811732
    criteria: 75eb01f8482e
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 4
---

Implements ADR-87138375d899 (proposed): land it after Sean ratifies. Turning immutable releases on is Sean's act in the repository settings, not this task's.
