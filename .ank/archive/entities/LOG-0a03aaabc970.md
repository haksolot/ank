---
id: LOG-0a03aaabc970
type: log
title: "measured: 'bash .github/scripts/check-version.sh 0.9.5' prints 'version 0.9.5 agrees with all 12"
created: 2026-12-20T15:46:09Z
author: claude-code/opus-5.5+task-9f7c-release-counts
scope:
  - docs/releasing.md
  - .github/scripts/check-version.sh
  - npm/ank/README.md
  - .claude-plugin/marketplace.json
  - crates/ank-cli/tests/release_counts.rs
  - crates/ank-cli/tests/main.rs
about: TASK-9f7caf7e8530
seq: 5
schema: 4
version: 1
---

 version literals' (exit 0); 'check-version.sh 0.9.6' and '0.8.1' print 'disagrees with 12 of 12', listing 12 literals in 8 files (2 Cargo.toml, npm/ank/package.json x5 incl 4 pins, 4 platform package.json, .claude-plugin/plugin.json). The page showed 10 of 10, the header said ten across seven.
