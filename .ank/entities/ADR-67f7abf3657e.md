---
id: ADR-67f7abf3657e
type: adr
slug: ank-is-one-executable-with-a-frozen-surface-and
title: Ank is one executable with a frozen surface, and the surface gains three readings of a peer
created: 2026-12-10T05:59:23Z
author: haksolot@vmi3223161
status: accepted
scope:
  - Cargo.toml
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/cli.rs
constraint: |
  The surface of ank is one executable, the verbs ank help prints at the commit that ratifies this decision, ank hooks with install, remove, run and status, ank reject, ank recall, the flag --peers on status, find, context and check, and three readings of a declared peer: what check --peers confronts with the peer's tree and ratification refs, the scope prefix peers:, and --supersedes <id>@<peer>. A verb, a workspace crate, a protocol, a reader, a background process, or a mechanism that reads or writes across corpora is added by a supersession of this decision and never beside it, and the superseding document names which of the four properties the addition serves: a perimeter that is a path confronted with the tree, a rule that is an entity anchored by hash and served by scope, a close the tool measures by running the declared verifiers, and a corpus that lives whole in the clone with no service, token or network between an agent and it. ank hooks serves the second: it installs, removes and runs the entries an agent harness calls at its own events, and status says which are installed and which guard levels are in force, writing nothing. ank reject serves the second: a proposal that will never bind ends anchored like one that does. --peers serves the second too: status, find and context add each declared peer's answer, read-only at its default branch and addressed <id>@<peer>, claims included; check --peers makes a declared peer that cannot be read a fault rather than a signal. The three readings of a peer write nothing to it and serve the first and the second: a peer-qualified scope is confronted with the peer's tree, a peer's rule is checked against its anchor before it is taken as ratified, peers: binds every declared peer in one entry, and a rule that moved to a governing peer stops binding where it used to live. ank recall serves the fourth: it ranks what the corpus already holds for a question put in words, from the derived index and from nothing else, and writes nothing. What exists today (mcp, tui, watch, peers, update, hooks) stays as its own decisions state it and gains no verb, subcommand or crate without that supersession.
supersedes: ADR-eae4a2a41862
ratified: b20db7c5bf4b
anchor: fa2e2008b4de7af1e7cd39af37da7b1d16fe1411
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-10T07:13:28Z
schema: 4
version: 3
---

Supersedes ADR-eae4a2a41862 word for word, and adds three mechanisms that read across corpora, which that decision requires to come through a supersession. Each has a decision of its own, written with this one. Issues #855, #857, #859 and #861, all measured by their reporter on 0.9.5 in a multi-repository setup: a governing repository of shared ADRs and the services it binds.

No verb, no flag on a verb that did not have it, no crate, no protocol: check already takes --peers, a scope already takes a peer prefix, and new adr already takes --supersedes.

## Ordering

Every tracked file citing ADR-eae4a2a41862 must name this decision before accept, or accept refuses and main turns red; a sweep task is written with this plan. If ADR-b472abab1abd (no reader ships here) is accepted first, the last sentence's list loses tui when this text is next superseded; nothing here depends on it.
