---
id: TASK-21e49da0dd41
type: task
slug: a-flake-nix-builds-ank-from-source-at-any-tag-an
title: "A flake.nix builds ank from source at any tag, and the install page names it and mise github:"
created: 2026-12-20T16:48:57Z
author: haksolot@vmi3223161
status: done
scope:
  - flake.nix
  - flake.lock
  - docs/install.md
blocked_by: [TASK-733b9c3b636a]
done_criteria: |
  flake.nix at the root exposes a package and an app that build ank-cli from this tree's sources with the Rust that rust-toolchain.toml pins and the dependencies Cargo.lock locks, with no hash that must change on a release that does not change Cargo.lock; flake.lock is committed. Measured on a pull request by a probe workflow removed before the task closes, on a Linux runner with Nix installed: nix run github:haksolot/ank/<the task branch> -- --version prints the version of the tree, and nix flake check passes; the run is named in the task's log, and so is whether a macOS runner does the same. docs/install.md gives nix run and nix profile install for the flake, and mise use github:haksolot/ank, each command as a reader can paste it, and says the flake builds from source.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
proof:
  - type: test
    ref: local/e3b0c44298fc@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/d2b5bd8075c5@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/7de11893d1af@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/763c3da39050@d29b061
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8d3c-touch-rehash
  - type: test
    ref: local/a9a3f4654585@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/9acf02299cf3@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/97f4f0fda7f2@85c1397
    tree: scope/2b5c09b2e56d
    criteria: 7441b2f5d113
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 5
---

Implements ADR-87138375d899 (proposed): land it after Sean ratifies. Blocked by the manifests task only because both edit docs/install.md.
