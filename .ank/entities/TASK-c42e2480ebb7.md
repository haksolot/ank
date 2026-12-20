---
id: TASK-c42e2480ebb7
type: task
slug: ank-update-delegates-to-brew-and-scoop-and-names
title: ank update delegates to brew and scoop, and names the command under nix and inside the npm package
created: 2026-12-20T16:48:38Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - crates/ank-cli/src/update.rs
  - crates/ank-cli/tests/update.rs
  - docs/install.md
blocked_by: []
done_criteria: |
  Through the binary, with the running executable placed by the test under a fake Homebrew prefix (a Cellar path), a fake Scoop apps directory, a fake /nix/store path and a fake npm package layout, and brew, scoop and npm stubs on PATH that record their argv: ank update runs brew upgrade haksolot/ank/ank under the Homebrew prefix and scoop update ank under the Scoop directory, each exactly once and nothing else; under the Nix store and inside the npm package it installs nothing, starts no brew, scoop, npm, install.sh or install.ps1, exits non-zero with the code the contract gives a refusal, and prints the command that does the work (nix) or the routes ADR-87138375d899 fixes and the command that removes the npm install (npm); a binary placed by install.sh still runs install.sh as before, and one in a cargo target directory is still refused. ank update --check installs nothing on every route. The documentation of update names each route and what update does there. No test reaches the network.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 3
---

Implements ADR-35a57bfe4cde, which supersedes ADR-64f32c74a0f9: land it after Sean ratifies that ADR. Its npm clause is what the last npm release ships (see the retirement task).
