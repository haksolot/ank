---
id: LOG-b5ae88ab1b69
type: log
title: "Reading taken of 'No write path changes': no write goes anything but through git, unchanged"
created: 2026-12-21T14:13:34Z
author: claude-code/opus-5.5+task-b0f2-refs-direct
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/**
about: TASK-b0f279b3de88
seq: 4
schema: 4
version: 1
---

 (update-ref, push, hash-object -w, the compare-and-swap all as before); the reads of refs/ank, HEAD and origin/HEAD are taken from the files in every verb, as TASK-032a158c2010's cache is, since ADR-f51124ed593d names those reads and not the verb. So write verbs start fewer processes too, every network call the same (claims_remote, measured): claim 11->8, log and release 6->5, done 14->11, attest 9->8, accept 10->9, status --remote --json 23->17. A compare-and-swap reading a stale value fails as it would against git: update-ref decides. Nine existing tests pinned a removed call; each keeps what it measured (counts updated with their history; two trace guards re-run with the cache off when a warm verb starts no git, as git_cache does). Not verified: macOS and Windows (CI will run the suite; ExitStatus built per platform); a git without --ref-format=reftable skips that one test with a message.
