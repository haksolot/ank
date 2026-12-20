---
id: LOG-123c44baebad
type: log
title: Scope widened to crates/ank-cli/src/index.rs and tests/golden-json/help.json. The index already
created: 2026-12-20T11:07:13Z
author: claude-code/opus-5.5+task-8b46-find-revision
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/tests/cli.rs
  - crates/ank-cli/tests/golden-json/find*.json
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/golden-json/help.json
about: TASK-8b46b41ff47b
seq: 2
schema: 4
version: 1
---

 holds a sha256 per .ank file (files.hash), kept fresh by the stat-gated refresh, but exposes no per-file hash; the revision is one Index function over files joined to entities, so find reads no extra file and starts no git process. help.json follows verbs.rs. Readings taken: (1) revision = sha256 over the entity file's hash then each entry's file hash in identifier order, NUL-separated -- a digest of the bytes through their per-file digests, not a re-read of the bytes; (2) the entries are those the listing reads: without --all the archived entries of a done task are outside it, as they are outside the listing, because walking the archive on a plain find is the cost ADR-467c removes.
