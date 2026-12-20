---
id: TASK-52cdbd02ba03
type: task
slug: npm-is-retired-haksolot-ank-is-deprecated-nothin
title: "npm is retired: @haksolot/ank is deprecated, nothing publishes it, and nothing in the tree names it as a route"
created: 2026-12-20T16:49:16Z
author: haksolot@vmi3223161
status: open
scope:
  - npm/**
  - .github/scripts/npm-assemble.sh
  - .github/scripts/npm-dist-tag.sh
  - .github/scripts/check-version.sh
  - .github/scripts/check-version-fixtures.sh
  - .github/workflows/release.yml
  - .github/workflows/install.yml
  - .gitignore
  - README.md
  - SECURITY.md
  - crates/ank-cli/src/**
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/env.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-daemon/src/declare.rs
  - docs/**
blocked_by: [TASK-c42e2480ebb7, TASK-733b9c3b636a, TASK-7ebd951e783a, TASK-44c27a5c7d03]
done_criteria: |
  A release carrying TASK-c42e2480ebb7 (update inside the npm package names the new routes) has been published to npm, and its version is in the task's log. Then npm deprecate @haksolot/ank and each platform package carry a message naming docs/install.md, run by a human with the registry's answer in the log. After that, no workflow publishes or smoke-tests an npm package, npm/, npm-assemble.sh and npm-dist-tag.sh are gone, check-version.sh counts no npm literal and its count matches docs/releasing.md, and git grep -i npm outside .ank/ finds only sentences that say npm was retired or that describe skills --install's npx call (ADR-e1d750884b82), each listed in the log. ank's messages, help and goldens name no npm install as a route; the install job in install.yml tests the routes ADR-87138375d899 fixes. cargo test --workspace and ank check are green, and no accepted ADR keeps a scope entry that matches nothing because npm/ is gone, or the log names the supersession it needs.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 2
---

Implements ADR-87138375d899 (proposed): land it after Sean ratifies. Runs last: it waits for a published release that carries the npm refusal of update, and for the formula and attestation tasks that edit release.yml first. npm deprecate is a human's act on the registry.
