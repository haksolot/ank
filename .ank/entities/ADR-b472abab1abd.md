---
id: ADR-b472abab1abd
type: adr
slug: a-reader-is-a-separate-product-and-this-reposito
title: A reader is a separate product, and this repository ships none
created: 2026-12-06T11:49:15Z
author: haksolot@vmi3223161
status: accepted
scope:
  - crates/ank-cli/**
  - docs/**
constraint: |
  What ADR-894defc26f3d withdrew stays withdrawn: no browser reader in this repository, nothing under a viewer/ directory, no HTML page, and no task that would produce one. No terminal reader ships here either: no verb that draws a screen, no crate that does, and no dependency on a terminal library. The contract a reader rests on -- ank help --json, the exit codes, the contract version, the corpus identity, the golden suites, and the event stream ank watch serves -- stays public, documented in docs/integrating.md and permissively licensed, and it is all this repository owes a reader: one lives in a repository of its own, reaches a corpus only by running a released ank with --json or by reading what ank watch serves, and learns of a change to that contract from the contract version. The terminal reader this repository used to ship is rethought from scratch as lazyank, in the repository haksolot/lazyank, under these terms.
supersedes: ADR-8bd76e8d7c4e
ratified: ac070c40b4be
anchor: 9622f677bd33e5ace3e833d2fd7afde977027bbe
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-21T09:00:31Z
schema: 4
version: 3
---

Supersedes ADR-8bd76e8d7c4e, which shipped the terminal reader here as the verb ank tui on the argument that a separate executable is invisible to the people it exists for. That argument is given up, and what is kept is the half of that decision that made the move cheap: the reader never linked ank-core, never read .ank/ and never touched refs/ank/*, so it was already a client of the public contract.

What it cost to carry, measured 2026-12-06: a quarter of the workspace's source (48474 lines, 13939 of tests, 3104 more in ank-cli's suite), 93 of 690 tasks, the terminal libraries, and pseudo-terminal suites that are the flaky ones under load. What it did not cost is CI wall time: 1% of summed test time on Windows, the job that sets it.

The reader's own decisions (the dashboard layout, the drawn blocked_by graph) are retired here by two successors proposed beside this one, since a rule whose whole scope leaves the tree would otherwise be a dead scope.
