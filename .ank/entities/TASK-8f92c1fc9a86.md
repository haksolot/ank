---
id: TASK-8f92c1fc9a86
type: task
slug: the-index-holds-the-links-somebody-wrote-recall
title: The index holds the links somebody wrote, recall never serves a superseded document alone, and neighbours are listed apart
created: 2026-12-06T11:51:48Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-a510c7672b73]
done_criteria: |
  The index schema moves by one and gains a table of edges (source, target, kind) written in the transaction that writes an entity's row: supersedes, amends, blocked_by, about, references, and cites, a citation being a full minted identifier in the prose check_prose_identifiers already reads, resolved only when exactly one entity carries it. A cold rebuild stays linear in the corpus, shown by the SQLite step count through ANK_INDEX_STEPS at two corpus sizes and never by a wall clock. ank recall replaces a superseded document by the accepted head of its succession, once, and the card says which retired document the query found. After the cards it prints a section RELATED: entities one edge away from the first five cards that are not themselves cards, ordered by how many cards name them then by identifier, each with the kind of edge and the card it hangs from; --json carries the same under related. A related entity never appears among the ranked rows because of an edge. Tests through the binary: a query matching only a retired ADR returns its successor and names the retired one; an entity sharing no term with the query and cited by a card appears under RELATED and not in the ranking; deleting the index file and rerunning prints the same bytes.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 2
---

Step 3 of the plan. No inferred relation: an edge is a field or an identifier an author wrote. Measured: with the archive read, a retired predecessor was in the top ten for 19 of 45 queries aimed at its successor and above it for 12; neighbours mixed into the ranking cost MRR 0.53 to 0.47 and, listed apart, took recall@20 from 0.63 to 0.71 on what 533 tasks cite. Tasks carry no references field, so 4803 prose citations are the only link from a task to what explains it.
