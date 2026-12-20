---
id: TASK-9f7caf7e8530
type: task
slug: the-counts-and-platform-lists-the-release-page-t
title: The counts and platform lists the release page, the version script, the npm README and the marketplace entry state are the ones the binary and the registry give
created: 2026-12-10T05:51:11Z
author: haksolot@vmi3223161
status: done
scope:
  - docs/releasing.md
  - .github/scripts/check-version.sh
  - npm/ank/README.md
  - .claude-plugin/marketplace.json
  - crates/ank-cli/tests/release_counts.rs
  - crates/ank-cli/tests/main.rs
blocked_by: []
done_criteria: |
  docs/releasing.md shows the lines check-version.sh prints today and the script's header comment states the same count; npm/ank/README.md lists every platform package the release publishes, linux arm64 included, and the number of skills ank skills lists; .claude-plugin/marketplace.json describes what the plugin carries the way docs/install.md does; each number was taken by running the script and the binary, and is recorded in the task's log.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
proof:
  - type: test
    ref: local/e3b0c44298fc@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/484d8adbc8f7@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/a4beeebf6e0c@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/4c47545f5805@10ab925
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-a510-recall
  - type: test
    ref: local/e652b6aaccf7@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/fdfb244b0357@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/8e431e59640a@d811e5c
    tree: scope/9b0474e3cc8c
    criteria: 0f967b81d0ed
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 5
---

Issue #881: 10 of 10 against the 12 the script prints, 'Ten literals across seven files' in its header, linux arm64 missing from the npm README, six skills where the binary lists seven, and a marketplace description saying the plugin carries six skills while docs/install.md says it carries the stub.
