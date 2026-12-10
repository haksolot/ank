---
id: ADR-eae4a2a41862
type: adr
slug: ank-is-one-executable-with-a-frozen-surface-the
title: Ank is one executable with a frozen surface, and the surface gains recall
created: 2026-12-06T11:48:50Z
author: haksolot@vmi3223161
status: superseded
scope:
  - Cargo.toml
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/cli.rs
constraint: |
  The surface of ank is one executable, the verbs ank help prints at the commit that ratifies this decision, ank hooks with install, remove, run and status, ank reject, ank recall, and the flag --peers on status, find, context and check. A verb, a workspace crate, a protocol, a reader, a background process, or a mechanism that reads or writes across corpora is added by a supersession of this decision and never beside it, and the superseding document names which of the four properties the addition serves: a perimeter that is a path confronted with the tree, a rule that is an entity anchored by hash and served by scope, a close the tool measures by running the declared verifiers, and a corpus that lives whole in the clone with no service, token or network between an agent and it. ank hooks serves the second: it installs, removes and runs the entries an agent harness calls at its own events, and status says which are installed and which guard levels are in force, writing nothing. ank reject serves the second: a proposal that will never bind ends anchored like one that does. --peers serves the second too: status, find and context add each declared peer's answer, read-only at its default branch and addressed <id>@<peer>, claims included; check --peers makes a declared peer that cannot be read a fault rather than a signal. ank recall serves the fourth: it ranks what the corpus already holds for a question put in words, from the derived index and from nothing else, and writes nothing. What exists today (mcp, tui, watch, peers, update, hooks) stays as its own decisions state it and gains no verb, subcommand or crate without that supersession.
supersedes: ADR-89c1e7146fe5
ratified: fc03d759bb4e
anchor: 376df3267373dc41e7cb0d7a2a09d8aa8426d4f1
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-06T13:53:08Z
schema: 4
version: 5
---

Supersedes ADR-89c1e7146fe5, whose text is carried forward whole; one thing changes, named as that decision requires.

ank recall is added, and serves the fourth property: a corpus that lives whole in the clone, with no service between an agent and it, has to be searchable in the agent's own words from the clone alone. Measured on this corpus on 2026-12-06 (4309 entities, a replica of find checked against the binary on 8 queries): find, an AND of prefixes, returned nothing for 88 of 90 natural-language questions and for all 90 paraphrases; an OR ranked by bm25 over the same FTS5 table reached recall@10 0.92 on the questions, and 0.86 on the paraphrases once three reformulations written blind by an agent were fused by rank. The best hybrid with local embeddings reached 0.59 on those paraphrases, after 7 to 23 minutes of cold encoding against under one second for the FTS5 index, so the third level of search stays out of scope. What recall does and does not bind is ADR-62243a3a8ab5.

The terminal reader is not decided here. This document first carried its removal as well; the two were split on 2026-12-06 so that recall is not held behind a crate that is still in the tree. This decision governs what is added to the surface and says nothing against a removal: ank tui leaving is ADR-b472abab1abd's to decide, and TASK-e2bc8b2b2c03's to carry out.

ADR-3b6ba766a42e holds accept until no file outside .ank/ cites ADR-89c1e7146fe5; the sweep is TASK-4f3e1a9890cd.
