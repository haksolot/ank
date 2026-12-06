---
id: ADR-eae4a2a41862
type: adr
slug: ank-is-one-executable-with-a-frozen-surface-the
title: Ank is one executable with a frozen surface, the surface gains recall, and the terminal reader leaves
created: 2026-12-06T11:48:50Z
author: haksolot@vmi3223161
status: proposed
scope:
  - Cargo.toml
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/cli.rs
constraint: |
  The surface of ank is one executable, the verbs ank help prints at the commit that ratifies this decision, ank hooks with install, remove, run and status, ank reject, ank recall, and the flag --peers on status, find, context and check. A verb, a workspace crate, a protocol, a reader, a background process, or a mechanism that reads or writes across corpora is added by a supersession of this decision and never beside it, and the superseding document names which of the four properties the addition serves: a perimeter that is a path confronted with the tree, a rule that is an entity anchored by hash and served by scope, a close the tool measures by running the declared verifiers, and a corpus that lives whole in the clone with no service, token or network between an agent and it. ank hooks serves the second: it installs, removes and runs the entries an agent harness calls at its own events, and status says which are installed and which guard levels are in force, writing nothing. ank reject serves the second: a proposal that will never bind ends anchored like one that does. --peers serves the second too: status, find and context add each declared peer's answer, read-only at its default branch and addressed <id>@<peer>, claims included; check --peers makes a declared peer that cannot be read a fault rather than a signal. ank recall serves the fourth: it ranks what the corpus already holds for a question put in words, from the derived index and from nothing else, and writes nothing. The terminal reader leaves: this workspace holds no verb tui and no crate ank-tui, and a reader is a separate product that reaches a corpus by running this binary with --json. What exists today (mcp, watch, peers, update, hooks) stays as its own decisions state it and gains no verb, subcommand or crate without that supersession.
supersedes: ADR-89c1e7146fe5
schema: 4
version: 1
---

Supersedes ADR-89c1e7146fe5, whose text is carried forward whole; two things change, each named as that decision requires.

ank recall is added, and serves the fourth property: a corpus that lives whole in the clone, with no service between an agent and it, has to be searchable in the agent's own words from the clone alone. Measured on this corpus on 2026-12-06 (4309 entities, a replica of find checked against the binary on 8 queries): find, an AND of prefixes, returned nothing for 88 of 90 natural-language questions and for all 90 paraphrases; an OR ranked by bm25 over the same FTS5 table reached recall@10 0.92 on the questions, and 0.86 on the paraphrases once three reformulations written blind by an agent were fused by rank. The best hybrid with local embeddings reached 0.59 on those paraphrases, after 7 to 23 minutes of cold encoding against under one second for the FTS5 index, so the third level of search stays out of scope. What recall does and does not bind is its own decision, proposed beside this one.

ank tui and the crate ank-tui leave. Measured the same day: 48474 lines of source and 13939 of tests in the crate, 3104 more in ank-cli's suite, 93 of 690 tasks touching it, and the terminal libraries behind most of the lockfile's 201 entries. It is not a speed argument: on CI run 45011230729 the crate's tests were 1% of the summed test time on Windows, the job that sets the wall, 22% on Linux and 33% on macOS. It is a perimeter argument: the reader already reaches the corpus only by running the binary with --json, so it is a product of its own that this repository was maintaining. The decision that shipped it here is superseded beside this one.

ADR-3b6ba766a42e holds accept until no file outside .ank/ cites ADR-89c1e7146fe5; the sweep is its own task.
