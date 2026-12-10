---
id: ADR-da3f5759da0a
type: adr
slug: the-scope-prefix-peers-names-every-declared-peer
title: "The scope prefix peers: names every declared peer, and no peer may be called peers"
created: 2026-12-10T05:59:23Z
author: haksolot@vmi3223161
status: accepted
scope:
  - crates/ank-cli/src/repo.rs
  - docs/peers.md
constraint: |
  A scope entry peers:<glob> stands for <name>:<glob> for every peer the corpus declares, expanded when it is read and never stored expanded; a local glob still reaches no peer; ank config refuses to declare a peer named peers; and check reports the prefix in a corpus that declares no peer.
amends: [ADR-a1de673043b4]
ratified: 42ab7aef967c
anchor: 594f3fc493e8bac2ef85ed7644608ad59e320ece
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-10T07:13:49Z
schema: 4
version: 2
---

Issue #857: a shared ADR names every governed repository in its scope, so adding a service to N shared ADRs takes N amends, and a forgotten one leaves that service unbound without a word.

Decided on 2026-12-10: the reserved word peers:. The prefix *: was considered and left: it reopens globs in the prefix, which #507 closed by reading the prefix literally. The set of governed repositories then lives once, in config.yml. Both ends must still declare each other for a binding to hold, as today.
