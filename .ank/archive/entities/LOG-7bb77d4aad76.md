---
id: LOG-7bb77d4aad76
type: log
title: Red then green. New cli.rs test help_update_names_every_route_and_the_codes_each_refuses_with
created: 2026-12-20T20:23:26Z
author: claude-code/opus-5.5+task-e364-update-contract
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-contract/src/env.rs
  - crates/ank-cli/tests/golden-json/help.json
  - crates/ank-cli/tests/cli.rs
  - docs/**
about: TASK-e364e28087d1
seq: 1
schema: 4
version: 1
---

 failed on 67549320 (help update named no brew/scoop/nix route, said npm install -g, refuses had no 7 for nix/npm and no 1 for --version under brew/scoop). After: verbs.rs update gains 3 refuses (7 nix, 7 npm, 1 --version brew/scoop; codes read from update.rs refused_route and install), the npm-install note is replaced by 4 notes (route read from path; brew/scoop; nix/npm install nothing; installer), the 9-refusal names brew/scoop not npm; env.rs PATH names brew, scoop. help.json golden: key paths identical, every other verb identical, update differs only in notes (2 removed, 5 added) and refuses (1 reworded, 3 added). docs/environment.md regenerated (1 line); docs/exit-codes.md regenerates byte-identical. Actual exit codes are measured through placed binaries in tests/update.rs (7 nix, 7 npm, 1 brew/scoop --version), unchanged. Not in scope and left: SPEC-49a0 and other entities still say npm install -g; cli.rs schema-ahead test accepts 'npm install -g @haksolot/ank' as one road (another message, TASK-52cd's).
