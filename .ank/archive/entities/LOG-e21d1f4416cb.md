---
id: LOG-e21d1f4416cb
type: log
title: "Red: 7 new/rewritten tests in tests/update.rs fail on main (brew/scoop run the installer, nix/npm"
created: 2026-12-20T19:25:34Z
author: claude-code/opus-5.5+task-c42e-update-routes
scope:
  - crates/ank-cli/src/update.rs
  - crates/ank-cli/tests/update.rs
  - docs/install.md
about: TASK-c42e2480ebb7
seq: 2
schema: 4
version: 1
---

 run curl+sh/npm). Choices: nix and npm refuse at 7 (Prerequisite, the cargo-target refusal's code) before any ls-remote; brew/scoop refuse --version at 1 (Generic, as other flag misuse) since a formula/manifest installs only its own release; after brew/scoop exit 0 the binary asked --version is <prefix>/opt/ank/bin/ank and <root>/apps/ank/current/ank, the old keg path being the old version's. Route read from the canonicalized exe (a brew/nix symlink on macOS), no process started.
