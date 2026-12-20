---
id: LOG-d8545a0fc3f7
type: log
title: "Probe run 50689510274 (draft PR #949): nix flake lock generated flake.lock on ubuntu and macos"
created: 2026-12-20T22:41:49Z
author: claude-code/opus-5.5+task-21e4-flake
scope:
  - flake.nix
  - flake.lock
  - .github/workflows/probe-flake.yml
  - docs/install.md
about: TASK-21e49da0dd41
seq: 2
schema: 4
version: 1
---

 (identical, committed); nix flake check failed on both at the final link of ank: '-lsqlite3' not found, i.e. libsqlite3-sys did not provide its bundled static lib under buildRustPackage although cargo tree shows feature bundled on. Run 50690005437 rebuilds with -vv to see the build script's directives.
