---
id: TASK-ced536d1f9eb
type: task
slug: a-retrieval-bench-replays-recall-through-the-bin
title: A retrieval bench replays recall through the binary on this corpus, and the body-indexing question is answered by its numbers
created: 2026-12-06T11:51:49Z
author: haksolot@vmi3223161
status: open
scope:
  - bench/**
blocked_by: [TASK-a510c7672b73, TASK-8f92c1fc9a86]
done_criteria: |
  bench/ holds a committed script, standard library only and never run in CI, that takes a repository path and a file of queries with their expected identifiers, runs ank find and ank recall --json through the binary for each, and prints recall@5, @10, @20, MRR and the share of empty answers per query style. The query file for this corpus is committed: the 90 entities by 4 styles of the 2026-12-06 study, the three blind reformulations per paraphrase, and at least 30 queries taken from what agents actually typed, each with where it was read. Run at a commit the log names, the task's log carries the table for find, recall with one formulation, and recall with reformulations; the same table with reformulations written by the smallest model the virgin-agent bench uses; and for task and ADR bodies added to the searched text in a build made for the measurement, the difference on every style. The log states the decision the numbers give: bodies are proposed for indexing only if recall@10 gains more than 0.05 on the non-synthetic queries and loses nothing on keywords.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 1
---

Step 5 of the plan. The 2026-12-06 numbers came from a Python replica and synthetic queries; this is the replay through the binary that CLAUDE.md asks for before the deferred questions are reopened. The study's files are under ~/.cache/ank-recall-lab/lab/ on the machine that ran it.
