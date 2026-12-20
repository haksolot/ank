---
id: LOG-ce3d46f9b210
type: log
title: "Cause of the earlier link failure: nixpkgs exports LIBSQLITE3_SYS_USE_PKG_CONFIG=1 (seen in run"
created: 2026-12-20T22:50:58Z
author: claude-code/opus-5.5+task-21e4-flake
scope:
  - flake.nix
  - flake.lock
  - .github/workflows/probe-flake.yml
  - docs/install.md
about: TASK-21e49da0dd41
seq: 3
schema: 4
version: 1
---

 50690005437 with -vv), which makes libsqlite3-sys take its linked path whatever the bundled feature says; flake.nix unsets it in preBuild so the Nix build bundles SQLite with FTS5 like every other route. Probe run 50690520492 on head a3e80649 (Nix 2.36.1), green on both runners. ubuntu-latest job 156416499856: nix flake check passed (cargo build 1m 36s, x86_64-linux); nix flake metadata github:haksolot/ank/task/21e4-flake resolved revision a3e80649 = the run's head; nix run github:haksolot/ank/task/21e4-flake -- --version printed 'ank 0.9.5 (unknown, skill 56f07b7dad23)', 0.9.5 being crates/ank-cli/Cargo.toml's version; commit shows unknown because the sandbox has no .git. macos-latest job 156416500083 (aarch64-darwin): the same, flake check passed (1m 48s), nix run printed the same line. On both, nix profile install github:haksolot/ank/task/21e4-flake names the element 'ank' (attribute packages.<system>.default), the binary sits at /nix/store/<hash>-ank-0.9.5/bin/ank, and nix profile upgrade ank exits 0: the command update.rs names is right. Nix 2.36 warns that profile install is a deprecated alias for profile add; both work. mise use github:haksolot/ank (mise 2026.12.14, linux) installed github:haksolot/ank@0.9.5 from ank-0.9.5-x86_64-unknown-linux-musl.tar.gz and mise x -- ank --version printed 'ank 0.9.5 (b428426, skill 56f07b7dad23)'. flake.nix carries no hash: dependencies come from Cargo.lock through importCargoLock (no git dependency, so no outputHashes), Rust from rust-toolchain.toml through rust-overlay; flake.lock pins nixpkgs 23bf3288 and rust-overlay 61811966. Not measured: x86_64-darwin and aarch64-linux builds (declared systems, no runner).
