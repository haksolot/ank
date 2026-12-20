---
id: TASK-9f7caf7e8530
type: task
slug: the-counts-and-platform-lists-the-release-page-t
title: The counts and platform lists the release page, the version script, the npm README and the marketplace entry state are the ones the binary and the registry give
created: 2026-12-10T05:51:11Z
author: haksolot@vmi3223161
status: in_progress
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
schema: 4
version: 4
---

Issue #881: 10 of 10 against the 12 the script prints, 'Ten literals across seven files' in its header, linux arm64 missing from the npm README, six skills where the binary lists seven, and a marketplace description saying the plugin carries six skills while docs/install.md says it carries the stub.
