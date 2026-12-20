---
id: TASK-c42e2480ebb7
type: task
slug: ank-update-delegates-to-brew-and-scoop-and-names
title: ank update delegates to brew and scoop, and names the command under nix and inside the npm package
created: 2026-12-20T16:48:38Z
author: haksolot@vmi3223161
status: done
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
proof:
  - type: test
    ref: local/e3b0c44298fc@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/7e0a8fc1f1bd@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/83f42090adeb@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/e40707347516@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
  - type: test
    ref: local/5b594d53feb1@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/5dd50193b819@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/a3b8324f8907@1aa1e51
    tree: scope/27de5b58b2b6
    criteria: a8bddcfbfdb7
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 4
---

Implements ADR-35a57bfe4cde, which supersedes ADR-64f32c74a0f9: land it after Sean ratifies that ADR. Its npm clause is what the last npm release ships (see the retirement task).
