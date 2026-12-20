---
id: ADR-35a57bfe4cde
type: adr
slug: ank-update-delegates-to-the-route-that-placed-th
title: "ank update delegates to the route that placed the binary: install.sh, install.ps1, brew or scoop; nix and the last npm build name the command"
created: 2026-12-20T16:48:14Z
author: haksolot@vmi3223161
status: accepted
scope:
  - crates/ank-cli/src/**
  - install.sh
  - install.ps1
  - docs/**
constraint: |
  ank update installs a published release by delegating to the route that placed the running binary, and never downloads or unpacks an archive itself: a binary under a Homebrew prefix runs brew upgrade haksolot/ank/ank; a binary under a Scoop apps directory runs scoop update ank; any other released binary runs install.sh on Linux and macOS, or install.ps1 on Windows, with the directory of the running executable and no questions asked, so the checksum is verified where it already is. A binary under /nix/store installs nothing and names the nix command that does, the store being immutable. A binary inside the npm package installs nothing, says that npm no longer carries ank, and names the routes ADR-87138375d899 fixes and how to remove the npm install. The latest version is read with git ls-remote --tags against the repository, and only ank update reaches the network: no other verb checks for, or announces, a newer release. ank update --check reports the running and the latest version and installs nothing. update never installs the skills; when the release it installed carries skill revisions other than the running binary, it names ank skills --install. A binary running from a cargo target directory is refused, since no route placed it.
supersedes: ADR-64f32c74a0f9
ratified: "226985738224"
anchor: 65434ba6f030b0fdd04d6b4911b2fb4371748e8f
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-20T18:41:41Z
schema: 4
version: 2
---

## Context

ADR-64f32c74a0f9 made update delegate to the official route that placed the binary, with npm as one of them. ADR-87138375d899 retires npm and adds a Homebrew formula, a Scoop manifest and a Nix flake. Sean chose, on 2026-12-20, delegation to the package manager over a refusal that only names the command.

## The decision

Each new route is recognised by where the running executable lives, as npm is today: a Homebrew prefix (Cellar), a Scoop apps directory, the Nix store. Delegating keeps the package manager's own record true: an `install.sh` run over a brew-placed binary would leave brew believing in a version that is no longer there.

The npm clause changes meaning rather than disappearing: the last npm build ships this refusal, so every npm install ends on a binary that tells its user where ank lives now, before @haksolot/ank is deprecated.

## Rejected

Refusing on every package-manager route and printing the command: simpler, but update is the verb people run, and brew and scoop do exactly what update promises.
