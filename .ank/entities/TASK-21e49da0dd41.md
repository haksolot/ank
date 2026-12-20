---
id: TASK-21e49da0dd41
type: task
slug: a-flake-nix-builds-ank-from-source-at-any-tag-an
title: "A flake.nix builds ank from source at any tag, and the install page names it and mise github:"
created: 2026-12-20T16:48:57Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - flake.nix
  - flake.lock
  - .github/workflows/probe-flake.yml
  - docs/install.md
blocked_by: [TASK-733b9c3b636a]
done_criteria: |
  flake.nix at the root exposes a package and an app that build ank-cli from this tree's sources with the Rust that rust-toolchain.toml pins and the dependencies Cargo.lock locks, with no hash that must change on a release that does not change Cargo.lock; flake.lock is committed. Measured on a pull request by a probe workflow removed before the task closes, on a Linux runner with Nix installed: nix run github:haksolot/ank/<the task branch> -- --version prints the version of the tree, and nix flake check passes; the run is named in the task's log, and so is whether a macOS runner does the same. docs/install.md gives nix run and nix profile install for the flake, and mise use github:haksolot/ank, each command as a reader can paste it, and says the flake builds from source.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 3
---

Implements ADR-87138375d899 (proposed): land it after Sean ratifies. Blocked by the manifests task only because both edit docs/install.md.
